"""Числа образцов стенда, которых нет в fixtures: считает оракул mpmath.

    python crates/api/scripts/staged_oracle.py          — пишет tests/staged/oracle.json
    python crates/api/scripts/staged_oracle.py --check  — файл свежий? (код 1 — нет)

Запуск из корня репозитория. Нужен mpmath (tools/requirements.txt).

Файл повторяет устройство fixtures/delphi: окно, величина, аргументы, значения.
- systems — системы use-cases.md, которых в fixtures нет или которые там другие:
  UC-02 с H = 1 (шаги 4–6), UC-06 (R = 1/p, K = 0,92058; в fixtures — BUG-001),
  UC-07 и UC-08 при τ из UC-07, окно 50 с.
- overlay — поправки к fixtures: показатели процесса с опорой на точный предел
  вместо хвоста окна 10 с и Kкр, который Delphi у UC03B не нашёл
  (DISCREPANCIES.md, раздел о годографе).
"""
import json
import sys
from fractions import Fraction
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))
from mpmath import exp, mp, mpf, nstr, pi  # noqa: E402

from oracle import cli  # noqa: E402

OUT = ROOT / 'crates/api/tests/staged/oracle.json'
DPS = 20


def ask(command, **request):
    return getattr(cli, f'cmd_{command}')(request, DPS)


def text(v):
    """17 значащих цифр: ближайшее f64 читается однозначно."""
    if not isinstance(v, mpf):
        q = Fraction(v)
        v = mpf(q.numerator) / q.denominator
    return nstr(v, 17, min_fixed=-5, max_fixed=16)


class Values(list):
    def num(self, window, quantity, values, args=None):
        values = values if isinstance(values, list) else [values]
        self.append({'window': window, 'quantity': quantity,
                     'args': args or [str(i) for i in range(len(values))],
                     'dec': [text(v) for v in values]})

    def int(self, window, quantity, values):
        values = values if isinstance(values, list) else [values]
        self.append({'window': window, 'quantity': quantity,
                     'args': [str(i) for i in range(len(values))], 'int': values})


def roots(poly):
    """Корни с кратностями; пара сопряжённых — плюс, затем минус."""
    answer = ask('roots', poly=poly)
    out = []
    for r in answer['roots']:
        out += [r['z']] * r['mult']
    out.sort(key=lambda z: (-z.real, abs(z.imag), -z.imag))
    return out, answer


def step_values(out, closed):
    """Показатели переходной функции: опора — точный предел Φ(0)."""
    s = ask('step', num=closed[0], den=closed[1])
    if s['status'] != 'stable':
        return
    out.int('stepq', 'exact', 1)
    out.num('stepq', 'yinf', s['y_inf'])
    out.num('stepq', 'ymax', s['h_max'])
    out.num('stepq', 'sigma', s['sigma'])
    out.int('stepq', 'settled', 1)
    out.num('stepq', 'tsettle', s['t_r'])
    # Без перерегулирования максимума нет: h подходит к пределу снизу
    out.int('stepq', 'haspeak', int(s['t_max'] is not None and s['sigma'] > 0))
    if s['t_max'] is not None and s['sigma'] > 0:
        out.num('stepq', 'tpeak', s['t_max'])


def frequency_values(out, open_, closed):
    m = ask('margins', num=open_[0], den=open_[1])
    cut, turn = m['crossover'], m['phase_crossover']
    out.int('freqq', 'hascut', int(bool(cut)))
    if cut:
        out.num('freqq', 'wcut', cut[0]['omega'])
        out.num('freqq', 'pm', cut[0]['phase_margin_deg'])
    out.int('freqq', 'has180', int(bool(turn)))
    if turn:
        out.num('freqq', 'w180', turn[0]['omega'])
        out.num('freqq', 'gm', turn[0]['gain_margin_db'])


def closed_values(out, closed):
    p = ask('peak', num=closed[0], den=closed[1])
    out.num('freqqa', 'A0', p['A0'])
    out.num('freqqa', 'M', p['M'])
    out.int('freqqa', 'hasres', int(bool(p['omega_r'])))
    if p['omega_r']:
        out.num('freqqa', 'wres', p['omega_r'])
    out.int('freqqa', 'hasband', int(p['bandwidth'] is not None))
    if p['bandwidth'] is not None:
        out.num('freqqa', 'wband', p['bandwidth'])


def common(out, order, nonlinear, open_, closed, closed_zeros):
    out.int('input', 'NL', int(nonlinear))
    out.int('cls', 'order', order)
    for tau in ('TauW', 'TauH', 'TauG'):
        out.num('cls', tau, '0')
    out.num('scheme', 'P13DC', open_[0])
    out.num('scheme', 'P14B0', open_[1])
    out.num('scheme', 'P1658', closed[0])
    out.num('scheme', 'P1584', closed[1])
    poles, answer = roots(closed[1])
    out.num('roots', 're', [z.real for z in poles])
    out.num('roottab', 'cden.re', [z.real for z in poles])
    out.num('roottab', 'cden.im', [z.imag for z in poles])
    if closed_zeros:
        zeros, _ = roots(closed[0])
        out.num('roottab', 'cnum.re', [z.real for z in zeros])
        out.num('roottab', 'cnum.im', [z.imag for z in zeros])
    opened, _ = roots(open_[1])
    out.num('roottab', 'oden.re', [z.real for z in opened])
    out.num('roottab', 'oden.im', [z.imag for z in opened])
    stable = answer['stable']
    out.int('rootq', 'stable', int(stable))
    if stable:
        eta, mu = answer['eta'], answer['mu']
        out.num('rootq', 'eta', eta)
        out.num('rootq', 'mu', mu)
        out.num('rootq', 'psi', 1 - exp(-2 * pi / mu) if mu else mpf(1))
    out.num('routh', 'hurwitz', ask('routh', poly=closed[1])['hurwitz'])


def sweep(out, letters, closed_den, critical):
    """Годограф и Раус по A; critical — пара Kкр, ωкр."""
    re, im, count, zero = [], [], [], []
    for a in letters:
        poly = closed_den(a)
        for z in roots(poly)[0]:
            re.append(z.real)
            im.append(z.imag)
        r = ask('routh', poly=poly)
        count.append(r['n_right'])
        zero.append(r['n_imag'] + r['zero_roots'])
    out.num('god', 'na', str(len(letters)))
    out.num('god', 'A', letters)
    out.num('god', 're', re)
    out.num('god', 'im', im)
    if critical:
        out.num('god', 'Acr', critical[0])
        out.num('god', 'wcr', critical[1])
    out.num('rthgrid', 'A', letters)
    out.int('rthgrid', 'count', count)
    out.int('rthgrid', 'zero', zero)


def system(title, elements, a, order, values, grid=None):
    data = {'title': title, 'input': {'elements': elements, 'letters': {'A': a}, 'order': order},
            'values': values}
    if grid:
        data['input']['grid'] = {'A': grid}
    return data


def el(kind, *params):
    return {'type': kind, 'params': list(params)}


def product(*polys):
    """Произведение многочленов в точных дробях."""
    out = [Fraction(1)]
    for p in polys:
        p = [Fraction(c) for c in p]
        out = [sum(out[i] * p[k - i] for i in range(len(out)) if 0 <= k - i < len(p))
               for k in range(len(out) + len(p) - 1)]
    return [str(c) for c in out]


def plus(p, c):
    return [*p[:-1], str(Fraction(p[-1]) + Fraction(c))]


def uc02(xi):
    """K = 4,2, T = 1,2, H = 1."""
    out = Values()
    den = ['1.44', str(2 * Fraction(xi) * Fraction('1.2')), '1']
    closed = [['4.2'], plus(den, '4.2')]
    common(out, 2, False, [['4.2'], den], closed, False)
    frequency_values(out, [['4.2'], den], closed)
    closed_values(out, closed)
    step_values(out, closed)
    elements = {'W': el(9, '4.2', '0', '0', '0', '0', '1.2', 'A'), 'R': el(1, '1'), 'H': el(1, '1')}
    return system(f'UC-02 колебательное звено, ξ = A = {xi}, H = 1', elements, xi, 'R', out)


def uc06(a):
    """R = 1/p, W = A/((0,73p + 1)(0,37p + 1))."""
    out = Values()
    den = product(['0.73', '1'], ['0.37', '1'], ['1', '0'])
    common(out, 3, False, [[a], den], [[a], plus(den, a)], False)
    frequency_values(out, [[a], den], None)
    closed_values(out, [[a], plus(den, a)])
    step_values(out, [[a], plus(den, a)])
    k = ask('critical_gain', scheme={'W': {'num': ['A'], 'den_factors': [['0.73', 1], ['0.37', 1]]},
                                     'R': {'num': ['1'], 'den': [1, 0]}})
    grid = ['0', '6', '0.5']
    letters = [f'{i / 2:g}' for i in range(13)]
    sweep(out, letters, lambda v: plus(den, v), (k['k_cr_mp'], k['omega_cr'][0]))
    elements = {'W': el(5, 'A', '0', '0.73', '0.37'), 'R': el(6, '1', '0'), 'H': el(1, '1')}
    return system('UC-06 астатическая САР при M статической', elements, a, 'R', out, grid)


def relay(tau, window, times=None):
    return ask('relay_process',
               scheme={'W': {'num': ['15'], 'den_factors': [['2.2', 1], ['1.5', 1]]},
                       'R': {'num': ['1'], 'den': [tau, 1]}},
               order='N', relay={'type': 'deadzone', 'b': '2.1', 'c': '1.8', 'delta': '0.0001'},
               f=[['0', '9'], ['0.000001', '0'], ['10', '-9']], t_end='50', window=window,
               sample=times or ['0'], full=True)


def uc07(tau):
    """Реле с зоной, N → R → W, f — импульс 9 до t = 10 с."""
    out = Values()
    den = product(['2.2', '1'], ['1.5', '1'], [tau, '1'])
    common(out, 3, True, [['15'], den], [['15'], plus(den, '15')], False)
    frequency_values(out, [['15'], den], None)
    closed_values(out, [['15'], plus(den, '15')])
    # Точки — через 0,1 с. Пустой скачок в самом начале обходит ошибку оракула:
    # до первого события sample возвращает 0.
    times = [f'{i / 10:g}' for i in range(501)]
    r = relay(tau, ['30', '50'], times)
    y = [v for _, v in r['sample']]
    out.num('cls', 't', times)
    out.num('cls', 'y', y)
    # Выход реле: моменты и состояния −1, 0, 1
    out.num('relay', 't', [t for t, _ in r['switches']])
    out.int('relay', 'state', [s for _, s in r['switches']])
    out.num('cls', 'T', '50')
    # Амплитуда UC-07 — наибольшее y на 40…50 с, включая концы
    late = [v for t, v in r['maxima'] if t >= 40] + [y[400], y[500]]
    out.num('cycle', 'amplitude', max(late))
    whole = relay(tau, ['0', '50'])['maxima']
    top = max((v, t) for t, v in whole)
    out.num('stepq', 'ymax', top[0])
    out.num('stepq', 'tpeak', top[1])
    out.num('cycle', 'omega', r['omega'])
    sweep(out, ['1', '1.5', '2', '2.5', '3'],
          lambda v: plus(product(['2.2', '1'], ['1.5', '1'], [v, '1']), '15'), None)
    elements = {'W': el(5, '15', '0', '2.2', '1.5'), 'R': el(3, '1', 'A'), 'H': el(1, '1'),
                'N': el(2, '2.1', '1.8', '1.8', '0'), 'f': el(4, '10', '9')}
    return system(f'UC-07 реле с зоной, τ = A = {tau}, порядок N', elements, tau, 'N', out,
                  ['1', '3', '0.5'])


def overlay(name):
    """Поправки к fixtures/delphi/<name>.json: система та же, опора точная."""
    data = json.loads((ROOT / f'fixtures/delphi/{name}.json').read_text(encoding='utf-8'))
    poly = {v['quantity']: v['dec'] for v in data['values'] if v['window'] == 'scheme' and 'dec' in v}
    # 21 цифра Extended — это само десятичное число входа с шумом в 20-й цифре
    clean = {k: [nstr(mpf(c), 15) for c in v] for k, v in poly.items()}
    closed = []
    for key in ('P1658', 'P1584'):
        p = clean[key]
        while mpf(p[0]) == 0:
            p = p[1:]
        closed.append(p)
    out = Values()
    step_values(out, closed)
    if name == 'UC03B':
        k = ask('critical_gain', scheme={
            'W': {'num': ['A'], 'den_factors': [['0.73', 1], ['0.37', 1]]},
            'R': {'num': ['1'], 'den': [1, 0]}})
        out.num('god', 'Acr', k['k_cr_mp'])
        out.num('god', 'wcr', k['omega_cr'][0])
    if name == 'UC03A':
        k = ask('critical_gain', scheme={
            'W': {'num': ['A'], 'den_factors': [['0.73', 1], ['0.37', 1]]},
            'R': {'num': ['1'], 'den': ['1.17', 1]}})
        out.num('god', 'Acr', k['k_cr_mp'])
        out.num('god', 'wcr', k['omega_cr'][0])
    return out


SMOOTH = ['UC01', 'UC02_1', 'UC02_2', 'UC02_3', 'UC02_4', 'UC03A', 'UC03B', 'UC04_0',
          *[f'UC05_{i}' for i in range(1, 8)], 'UC09']


def build():
    mp.dps = 40
    systems = {f'UC02H1_{i}': uc02(xi) for i, xi in enumerate(['0.2', '0.35', '0.55', '0.8'], 1)}
    systems['UC06K'] = uc06('0.92058')
    for i, tau in enumerate(['1', '1.6', '2.15', '3', '4'], 1):
        systems[f'UC07_{i}'] = uc07(tau)
    return {'source': 'crates/api/scripts/staged_oracle.py', 'systems': systems,
            'overlay': {name: overlay(name) for name in SMOOTH}}


def dump(data):
    """По записи в строке: дифф в git читаем."""
    lines = ['{', f'"source": {json.dumps(data["source"])},', '"systems": {']
    row = lambda v: json.dumps(v, ensure_ascii=False)  # noqa: E731
    blocks = []
    for name, s in data['systems'].items():
        head = {k: v for k, v in s.items() if k != 'values'}
        blocks.append(f'"{name}": {row(head)[:-1]}, "values": [\n' + ',\n'.join(map(row, s['values'])) + '\n]}')
    lines += [',\n'.join(blocks), '},', '"overlay": {']
    lines += [',\n'.join(f'"{n}": [\n' + ',\n'.join(map(row, v)) + '\n]' for n, v in data['overlay'].items())]
    return '\n'.join(lines) + '\n}}\n'


if __name__ == '__main__':
    fresh = dump(build())
    if '--check' in sys.argv:
        same = OUT.exists() and OUT.read_text(encoding='utf-8') == fresh
        print('свежий' if same else 'устарел: запустите без --check')
        sys.exit(0 if same else 1)
    OUT.write_text(fresh, encoding='utf-8', newline='\n')
    print(OUT, len(fresh))
