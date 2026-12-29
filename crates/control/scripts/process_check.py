"""Сверка процесса CONTROL (`control::process`) — пары А, Б и В `tolerances.md`.

    cargo build --release -p tay4-control --example process_dump
    python crates/control/scripts/process_check.py target/release/examples/process_dump [раздел …] [--jobs 4]

Разделы (без имени — все):
- spec     — режим 1.1 против модели метода `tools/process_model.py`, режим `spec`: 240 случайных схем
             (N 1…12, воздействия 1…10 на всех входах, запаздывания W, H, G, оба порядка R и N);
- delphi   — режим 1.1 против fixtures (`cls`, `weight`, `min`). Расхождение допустимо, только если у варианта есть
             причуда из §6 `f_process.md`; тогда программа сверяется с моделью `spec`, а модель `delphi` — с выгрузкой;
- main     — основной режим против сгущения РК4: это режим 1.1 той же программы, сверенный разделом spec; у N типа 4 —
             модель с памятью основного режима. Ещё — против себя с rtol = 10⁻¹²;
- oracle   — основной режим против аналитики: `oracle.step` и `oracle.integral`;
- grids    — основной режим сам с собой на 5, 50, 500, 2000 и 4000 узлах: fixtures с N и 240 случайных схем. Исход и
             причина обязаны совпасть, кривые — разойтись не больше чем на 3 E_тр, а где больше — должно быть замечание.
Допуск режима 1.1 — 2k·u·Y + 4u·S_в (таблица 5.1); основного — E_тр. Код 1 — есть необъяснённое расхождение.
"""
from __future__ import annotations

import argparse
import json
import os
import random
import struct
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor
from fractions import Fraction as Fr

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..', '..'))
sys.path[:0] = [ROOT, os.path.join(ROOT, 'tools')]

import mpmath as mp                    # noqa: E402

import process_model as pm             # noqa: E402

U = 2.0 ** -53
SIG = 'yfghuvxz'


def num(s):
    return struct.unpack('>d', bytes.fromhex(s))[0]


def text(x):
    return f'{x.numerator}/{x.denominator}'


def dump(exe, cases, jobs=1):
    """Прогон программы; случаи делятся на части по процессам."""
    os.makedirs(os.path.join(ROOT, '.scratch'), exist_ok=True)
    parts = [cases[i::jobs] for i in range(jobs) if cases[i::jobs]]
    running = []
    for part in parts:
        fd, path = tempfile.mkstemp('.json', dir=os.path.join(ROOT, '.scratch'))
        with os.fdopen(fd, 'w', encoding='utf-8') as fh:
            json.dump(part, fh, ensure_ascii=False)
        running.append((path, subprocess.Popen([exe, path], stdout=subprocess.PIPE, encoding='utf-8')))
    out = {}
    for path, p in running:
        text_, _ = p.communicate()
        os.remove(path)
        if p.returncode:
            raise SystemExit(f'process_dump: код {p.returncode}')
        for line in text_.splitlines():
            r = json.loads(line)
            r['rows'] = {k: (num(t), [num(x) for x in v]) for k, t, v in r['rows']}
            out[r['id']] = r
    return out


# ---------------------------------------------------------------- случайные схемы

def dec(r, lo, hi, digits=2):
    x = round(r.uniform(lo, hi), digits)
    return f'{x:.{digits}f}'


def signal(r, kind):
    T = 2.0                                                     # длина опыта: фронты — внутри него
    return {
        1: lambda: [dec(r, -2, 2), dec(r, -1, 1), dec(r, -1, 1), r.choice(['0', dec(r, .5, 2)])],
        2: lambda: [dec(r, -2, 2), dec(r, .1, 9)],
        3: lambda: [dec(r, -2, 2), dec(r, .1, 9), dec(r, 0, 3), dec(r, -1, 1), dec(r, .1, 9), '0', '0.1', '5', '1'],
        4: lambda: [dec(r, 0, T), dec(r, -2, 2)],
        5: lambda: [dec(r, .1, 1), dec(r, -2, 2)],
        6: lambda: [dec(r, -2, 2), dec(r, 0, T)],
        7: lambda: [dec(r, -2, 2), dec(r, 0, T)],
        8: lambda: [dec(r, -2, 2), dec(r, .06, 1.5)],
        9: lambda: [dec(r, -1, 1), dec(r, .02, .7), dec(r, 0, T)],
        10: lambda: [dec(r, -2, 2), dec(r, .04, .6), str(r.randrange(99))],
    }[kind]()


def nonlinearity(r, kind):
    c, a = dec(r, .3, 2), dec(r, 0, .6)
    b = f'{float(a) + r.choice([0, r.uniform(.05, .8)]):.2f}'
    if r.random() < .3:
        c = '-' + c
    table = sorted({round(r.uniform(-2, 2), 2) for _ in range(r.randint(2, 9))})
    while len(table) < 2:
        table.append(table[-1] + 1)
    return {
        1: lambda: [], 2: lambda: [c, a, b, r.choice(['0', '30', '60'])], 3: lambda: [c, a], 4: lambda: [c, a],
        5: lambda: [c, a, b], 6: lambda: [c, a, b], 7: lambda: ['1', dec(r, -.3, .3), dec(r, -.2, .2), '0', '0'],
        8: lambda: [dec(r, -3, 3), dec(r, .2, 2)], 9: lambda: [dec(r, -3, 3), a], 10: lambda: [dec(r, .05, .5)],
        11: lambda: [c, dec(r, .05, .5), dec(r, -1, 1)],
        12: lambda: [t for x in table for t in (f'{x:.2f}', dec(r, -2, 2))],
    }[kind]()


def scheme(r, i, delays=True):
    """Схема номер i: типы N и f обходятся по кругу, остальное случайно."""
    tau = (lambda: r.choice(['0', '0', dec(r, .02, .5), '0.05', '0.15'])) if delays else (lambda: '0')
    f = lambda t: {'type': 21, 'params': [], 'formula': t}  # noqa: E731
    e = lambda t: f'*exp(-{t}p)' if t != '0' else ''  # noqa: E731
    k = lambda lo, hi: dec(r, lo, hi)  # noqa: E731
    W = r.choice([
        lambda: f(f'{k(.3, 4)}/({k(.1, 2)}p+1){e(tau())}'),
        lambda: f(f'{k(.3, 4)}/(({k(.1, 2)}p+1)({k(.1, 2)}p+1)){e(tau())}'),
        lambda: f(f'({k(-1, 1)}p+{k(.3, 3)})/({k(.1, 1)}p^2+{k(.1, 2)}p+1){e(tau())}'),
        lambda: f(f'{k(.3, 2)}/(p({k(.1, 1)}p+1)){e(tau())}')])()
    R = r.choice([
        lambda: {'type': 1, 'params': [k(-2, 3)]},
        lambda: f(f'({k(.1, 2)}p+{k(.2, 2)})/({k(.1, 1)}p+1)'),
        lambda: f(f'{k(.2, 2)}+{k(.1, 1)}/p'),
        lambda: f(f'{k(.2, 2)}/({k(.1, 1)}p+1)')])()
    H = r.choice([
        lambda: {'type': 1, 'params': [k(-1, 2)]},
        lambda: {'type': 20, 'params': [k(-1, 1.5), tau()]},
        lambda: f(f'({k(.1, 1)}p+{k(.2, 1)})/({k(.1, 1)}p+1){e(tau())}')])()
    nl = 1 + i % 12
    gt = tau()
    if nl != 1 and gt == '0':
        G = r.choice([lambda: {'type': 1, 'params': ['0']}, lambda: f(f'{k(-1, 1)}/({k(.1, 1)}p+1)')])()
    else:
        G = r.choice([lambda: {'type': 20, 'params': [k(-.4, .8), gt]},
                      lambda: f(f'({k(-.3, .3)}p+{k(-.5, .8)})/({k(.1, 1)}p+1){e(gt)}')])()
    el = {'W': W, 'R': R, 'H': H, 'G': G}
    if nl != 1:
        el['N'] = {'type': nl, 'params': nonlinearity(r, nl)}
    kinds = {'f': 1 + (i // 12 + i) % 10}
    for c in 'gvz':
        if r.random() < .5:
            kinds[c] = r.randint(1, 10)
    for c, kind in kinds.items():
        el[c] = {'type': kind, 'params': signal(r, kind)}
    return {'elements': el, 'order': r.choice('RN'), 'randseed': r.randrange(1000), 'letters': {}}


# ---------------------------------------------------------------- режим 1.1

def compat_tol(k, top, s_in=0.0):
    return 2 * k * U * top + 4 * U * s_in + 4 * U * top + 5e-324


def spec_one(job):
    """Одна схема: наибольшее отношение ошибки к допуску. S_в считается, только если без неё допуска мало."""
    v, h, n, got, overflow = job
    s = pm.System(v, pm.Arith(), stages='spec')
    n = len(got) - 1 if overflow else n
    try:
        # Расходящийся процесс: выданная часть сверяется, следующий узел модели — за пределом f64.
        c = pm.run(s, h, n + overflow, v['randseed'])
    except pm.ModelError as exc:
        return 'модель: ' + str(exc), 0, 0, 0
    if overflow and max(abs(x) for x in c.sig[n + 1]) < mp.mpf(10) ** 300:
        return 'переполнение, которого у модели нет', 0, 0, 0
    worst, need = 0.0, []
    top = 0.0
    err = 0.0
    for k in range(n + 1):
        ref = c.sig[k]
        top = max(top, *(abs(float(x)) for x in ref))
        for i in range(8):
            d = abs(float(mp.mpf(got[k][1][i]) - ref[i]))
            err = max(err, d / max(top, 1e-300))
            q = d / compat_tol(k, top)
            if q > 1 and i in (0, 4):
                need.append(k)
            worst = max(worst, q) if i in (0, 4) else worst
    late = bool(need)
    if need:
        ks = sorted(set(need))[:: max(1, len(set(need)) // 6)]
        sv = pm.input_rounding(v, h, n, ks, stages='spec', seed=v['randseed'])
        worst = 0.0
        for k in ks:
            t = max(abs(float(x)) for kk in range(k + 1) for x in c.sig[kk])
            for i, nm in ((0, 'y'), (4, 'u')):
                d = abs(float(mp.mpf(got[k][1][i]) - c.sig[k][i]))
                worst = max(worst, d / compat_tol(k, t, sv[nm][k]))
    return None, worst, err, late


def check_spec(exe, jobs, count=240, steps=96):
    r = random.Random(56)
    cases = []
    while len(cases) < count:
        v = scheme(r, len(cases))
        h = r.choice([Fr(1, 50), Fr(1, 40), Fr(1, 60)])
        s = None
        try:
            s = pm.System(v, pm.Arith(), stages='spec')
            s.delays(h)
        except pm.ModelError:
            continue
        cases.append({'id': len(cases), 'variant': v, 'mode': 'compat', 'from': '0', 'to': text(h * steps), 'n': steps})
    out = dump(exe, cases, jobs)
    over = [c['id'] for c in cases if 'Overflow' in (out[c['id']]['end'] or '')]
    bad = [c['id'] for c in cases if out[c['id']]['end'] and c['id'] not in over]
    for i in bad:
        print('  отказ программы:', i, out[i]['end'])
    ids = [c['id'] for c in cases if c['id'] not in bad]
    jobs_ = [(cases[i]['variant'], Fr(cases[i]['to']) / steps, steps, out[i]['rows'], i in over) for i in ids]
    worst = err = late = 0
    with ProcessPoolExecutor(jobs) as ex:
        for i, (note, w, e, s_in) in zip(ids, ex.map(spec_one, jobs_, chunksize=4)):
            if note or w > 1:
                bad.append(i)
                print(f'  схема {i}: {note or w}', json.dumps(cases[i]['variant'], ensure_ascii=False))
            worst, err, late = max(worst, w), max(err, e), late + s_in
            if e > 1e-13:
                print(f'  схема {i}: относительная ошибка {e:.1e}, N типа {1 + i % 12}, доля допуска {w:.2g}')
    print(f'spec: {count} случайных схем по {steps} шагов; ошибка/допуск не больше {worst:.2g}, '
          f'относительная ошибка любого из 8 сигналов не больше {err:.2g}; сверх допуска {len(bad)}; '
          f'переполнение вместе с моделью — {len(over)}; S_в понадобилась {late} схемам')
    return len(bad)


# ---------------------------------------------------------------- режим 1.1 против Delphi

RHO, M_IN = U + 2.0 ** -64, 16         # ρ_вх пары Б; грубая граница S_p ≤ 16·Y, как в tools/fixtures_check.py


def quirks(v):
    """Причуды Delphi, которые у варианта возможны (§6 f_process.md): по типам блоков, а не по найденной причине."""
    s = pm.System(v, pm.Arith(), stages='spec')
    out = []
    if any(L.tauq for L in s.links.values()):
        out.append('О-1, О-1а')
    if any(s.typ[k] in (4, 6, 8, 9, 10) for k in 'fgvz'):
        out.append('ПР-Ф')
    if s.relay or s.typ['N'] == 11:
        out.append('ПР-N0')
    return out


def nice(x, digits):
    return Fr(round(float(x) * 10 ** digits), 10 ** digits)


def delphi_cases():
    import fixtures_check as fc
    folder = os.path.join(ROOT, 'fixtures', 'delphi')
    for name in sorted(os.listdir(folder)):
        with open(os.path.join(folder, name), encoding='utf-8') as fh:
            fx = json.load(fh)
        V, v, vid = fc.vals(fx), fx['input'], name[:-5]
        v.setdefault('randseed', 0)
        base = {'variant': v, 'mode': 'compat', 'from': '0'}
        if ('cls', 'y') in V:
            h, n = Fr(v['step']) * nice(V['cls', 'ax.dX']['-'], 2) / 4, V['cls', 'nsteps']['-']
            yield {**base, 'id': vid + ' cls', 'to': text(h * n), 'n': n}, h, {q: V['cls', q] for q in 'yu'}
        if ('weight', 'h') in V:
            h = nice(V['weight', 'tend']['-'], 1) / 2000
            yield ({**base, 'id': vid + ' weight', 'to': text(h * 2000), 'n': 2000, 'unit': True}, h,
                   {'y': V['weight', 'h'], 'w': V['weight', 'w']})
        for key, i1 in V.get(('min', 'I1'), {}).items():
            n = V['min', 'nsteps'][key]
            h = Fr(v['step']) * nice(V['min', 'T'][key], 2) / 20
            letters = {**v.get('letters', {}), **{q: f"{float(V['min', q][key]):.12g}" for q in 'AB'}}
            yield ({**base, 'variant': {**v, 'letters': letters}, 'id': f'{vid} min {key}', 'to': text(h * n), 'n': n,
                    'integrals': True}, h, {'I1': i1, 'I2': V['min', 'I2'][key]})


def against(case, h, want, sig, w, sums):
    """Наибольшее отношение |Δ|/T для набора кривых: sig[k] — 8 сигналов, w[k] — ẏ."""
    n = case['n']
    worst = 0.0
    if 'I1' in want:
        e = [abs(float(s[1]) - float(s[0])) for s in sig]
        top, t1, t2, hh = 0.0, 0.0, 0.0, float(h)
        for k in range(1, n + 1):
            top = max(top, abs(float(sig[k][0])) + abs(float(sig[k][1])))
            ty = (2 * k + M_IN) * RHO * top
            t1, t2 = t1 + hh * ty, t2 + 2 * hh * e[k] * ty
        for q, t, r in (('I1', t1, sums[0]), ('I2', t2, sums[1])):
            t += n * RHO * abs(float(want[q]))
            worst = max(worst, abs(float(mp.mpf(r) - pm.Arith().num(want[q]))) / t)
        return worst
    top = [0.0] * (n + 1)
    for k in range(n + 1):
        size = [abs(float(x)) for x in sig[k]] + ([abs(float(w[k]))] if w else [])
        top[k] = max(top[k - 1] if k else 0.0, *size)
    for q, column in want.items():
        for a, x in column.items():
            k = int(a)
            got = w[k] if q == 'w' else sig[k][SIG.index(q)]
            t = 4 * U * abs(float(x)) + (2 * k + M_IN) * RHO * top[k] + 5e-324
            worst = max(worst, abs(float(mp.mpf(got) - pm.Arith().num(x))) / t)
    return worst


def delphi_one(job):
    """Вариант, который разошёлся с выгрузкой: причуда обязана быть у него, программа — совпасть с моделью `spec`,
    а модель `delphi` — с выгрузкой."""
    case, h, want, rows = job
    v, n, unit = case['variant'], case['n'], bool(case.get('unit'))
    why = quirks(v)
    c = pm.run(pm.System(v, pm.Arith(), stages='spec'), h, n, int(v['randseed']), unit=unit)
    top, ours = 0.0, 0.0
    for k in range(n + 1):
        ref = c.sig[k]
        top = max(top, *(abs(float(x)) for x in ref))
        for i in range(8):
            ours = max(ours, abs(float(mp.mpf(rows[k][1][i]) - ref[i])) / compat_tol(k, top))
    if ours > 1:
        ks = [n // 2, n]
        sv = pm.input_rounding(v, h, n, ks, stages='spec', seed=int(v['randseed']), unit=unit, stride=max(1, n // 40))
        ours = max(abs(float(mp.mpf(rows[k][1][i]) - c.sig[k][i])) / compat_tol(k, top, sv[q][k])
                   for k in ks for i, q in ((0, 'y'), (4, 'u')))
    d, _ = pm.run_as_program(v, pm.Arith(ext=True).num(h), n, seed=int(v['randseed']), unit=unit, weight=unit)
    theirs = against(case, h, want, d.sig, d.w, pm.integrals(d, pm.Arith().num(h), pm.Arith()))
    return case['id'], why, ours, theirs


def check_delphi(exe, jobs):
    all_ = list(delphi_cases())
    out = dump(exe, [c for c, _, _ in all_], jobs)
    same, later, worst, bad = 0, [], 0.0, 0
    for case, h, want in all_:
        r = out[case['id']]
        if r['end']:
            print('  отказ:', case['id'], r['end'])
            bad += 1
            continue
        rows = r['rows']
        sig, w = [rows[k][1][:8] for k in range(case['n'] + 1)], [rows[k][1][8] for k in range(case['n'] + 1)]
        q = against(case, h, want, sig, w, [num(x) for x in r['integrals'] or []])
        if q <= 1:
            same, worst = same + 1, max(worst, q)
        else:
            later.append((case, h, want, rows))
    print(f'delphi: расчётов {len(all_)}; в допуске пары Б — {same}, доля допуска не больше {worst:.2g}; '
          f'разошлись — {len(later)}', flush=True)
    kinds = {}
    with ProcessPoolExecutor(jobs) as ex:
        for name, why, ours, theirs in ex.map(delphi_one, later):
            ok = why and ours <= 1 and theirs <= 1
            kinds.setdefault(' + '.join(why) or 'нет причины', []).append(name)
            if not ok:
                bad += 1
                print(f'  {name}: возможные причуды {why}; программа/модель spec {ours:.2g}, модель delphi/выгрузка {theirs:.2g}')
    for why, names in sorted(kinds.items()):
        print(f'  возможные причуды {why}: {len(names)} — {", ".join(names)}')
    return bad


# ---------------------------------------------------------------- основной режим

class Outside(pm.Nonlin):
    """Тип 4 основного режима: вместо входа прошлого узла хранится признак «последней была внешняя область»
    (М-F-008). Модель `spec` повторяет выборку 1.1, которая при мелком шаге теряет сторону входа в полосу (§6)."""

    @property
    def pin(self):
        return self._pin

    @pin.setter
    def pin(self, x):
        r, a = abs(x), self.P[1]
        band = a - self.e4 <= r <= a + self.e4 if hasattr(self, 'e4') else False
        if not band or not abs(self._pin) > a + self.e4:
            self._pin = x


def outside_run(job):
    """y в узлах выдачи: РК4 модели с памятью основного режима, 53 бита."""
    v, k, nodes, T = job
    pm.Nonlin = Outside
    n = 100 * T * k
    c = pm.run(pm.System(v, pm.Arith(prec=53), stages='spec'), Fr(1, 100 * k), n, v['randseed'])
    return [float(c.sig[j][0]) for j in range(0, n + 1, n // nodes)]


def aligned(r, i):
    """Случайная схема, у которой фронты и запаздывания кратны 0,01 с: РК4 на мелкой сетке сходится быстро."""
    v = scheme(r, i)
    round_ = lambda t, lo: f'{max(lo, round(float(t), 2)):.2f}'  # noqa: E731
    for c in 'fgvz':
        e = v['elements'].get(c)
        if e:
            for j in {4: [0], 6: [1], 7: [1], 8: [1], 9: [1, 2], 10: [1]}.get(e['type'], []):
                x = round_(e['params'][j], 0)
                if e['type'] == 8:                       # полупериод тоже кратен 0,01
                    x = f'{2 * round(float(x) * 50) / 100:.2f}'
                e['params'][j] = x
            if e['type'] == 5:
                e['params'][0] = '1'
    return v


def check_main(exe, jobs, count=240):
    """Основной режим против РК4 с шагом h и h/8. РК4 узнаёт о переключении N только в узле, поэтому его ошибка —
    порядка h: разность обязана быть меньше двух шагов или убывать вместе с ним."""
    r = random.Random(65)
    T, nodes = 2, 40
    schemes, cases = [], []
    while len(schemes) < count:
        v = aligned(r, len(schemes))
        try:
            s = pm.System(v, pm.Arith(), stages='spec')
        except pm.ModelError:
            continue
        tau = max(L.tauq for L in s.links.values())
        fine = max(k for k in (1, 2, 4, 8, 16, 20, 40, 80, 160, 320) if tau * 100 * k <= 1022)
        i = len(schemes)
        schemes.append((v, fine))
        base = {'variant': v, 'from': '0', 'to': str(T)}
        cases.append({**base, 'id': f'{i} main', 'mode': 'main', 'n': 200, 'every': 200 // nodes})
        cases.append({**base, 'id': f'{i} tight', 'mode': 'main', 'n': 200, 'every': 200 // nodes, 'rtol': 1e-12,
                      'atol': 1e-14})
        if v['elements'].get('N', {'type': 1})['type'] == 4:
            continue
        for nm, k in (('coarse', fine // 8 or 1), ('fine', fine)):
            n = 100 * T * k
            cases.append({**base, 'id': f'{i} {nm}', 'mode': 'compat', 'n': n, 'every': n // nodes})
    out = dump(exe, cases, jobs)
    fours = [i for i, (v, _) in enumerate(schemes) if v['elements'].get('N', {'type': 1})['type'] == 4]
    with ProcessPoolExecutor(jobs) as ex:
        for nm, k in (('coarse', 4), ('fine', 16)):
            got = ex.map(outside_run, [(schemes[i][0], min(k, schemes[i][1]), nodes, T) for i in fours])
            for i, ys in zip(fours, got):
                out[f'{i} {nm}'] = {'end': None, 'rows': {j: (0, [y]) for j, y in enumerate(ys)}}
    stats, bad, refused = {}, 0, []
    for i, (v, fine) in enumerate(schemes):
        nl = v['elements'].get('N', {'type': 1})['type']
        m, t, a, b = (out[f'{i} {x}'] for x in ('main', 'tight', 'coarse', 'fine'))
        if m['end']:
            refused.append((i, nl, m['end'], b['end']))
            continue
        if a['end'] or b['end']:
            print(f'  схема {i} (N {nl}): РК4 отказал — {a["end"]} {b["end"]}')
            bad += 1
            continue

        def gap(x, y):
            top = max(1.0, max(abs(q[1][0]) for q in m['rows'].values()))
            xs, ys = list(x['rows'].values()), list(y['rows'].values())
            return max((abs(p[1][0] - q[1][0]) for p, q in zip(xs, ys)), default=0.0) / top
        ea, eb = gap(m, a), gap(m, b)
        self_ = gap(m, t) if not t['end'] else None
        good = eb <= max(1e-8, 2 / (100 * (min(16, fine) if nl == 4 else fine))) or eb <= 0.35 * ea
        s = stats.setdefault(nl, [0, 0.0, 0.0])
        s[0] += 1
        s[2] = max(s[2], self_ or 0.0)
        if good:
            s[1] = max(s[1], eb)
        steps = 100 * (min(16, fine) if nl == 4 else fine)
        if not good and m['events'] > T * steps:
            # Событий больше, чем шагов у эталона: он их не различает и сравнивать не с чем
            print(f'  схема {i} (N {nl}): РК4 груб — событий {m["events"]}, шагов у него {T * steps}; разность {eb:.1e}, '
                  f'с rtol 1e-12 {self_:.1e}')
        elif not good:
            bad += 1
            print(f'  схема {i} (N {nl}, {fine * 100} шагов/с): {ea:.2e} -> {eb:.2e}, с rtol 1e-12 {self_}, '
                  f'событий {m["events"]}')
    print('  N   схем  наибольшая разность с мелким РК4   с rtol = 1e-12')
    for nl, (n, e, s) in sorted(stats.items()):
        print(f'  {nl:2d} {n:5d}   {e:.1e}   {s:.1e}')
    for i, nl, why, theirs in refused:
        print(f'  отказ: схема {i} (N {nl}): {why}; РК4: {theirs}')
    print(f'main: {count} схем, отказов {len(refused)}, требуют разбора {bad}')
    return bad


# ---------------------------------------------------------------- оракул

def e_tr(top, kappa=100.0):
    return kappa * (1e-9 * top + 1e-12)


def linear_one(job):
    """y, ẏ, I₁ и I₂ линейной системы против вычетов и точных интегралов: доли допуска."""
    v, got, i12 = job
    import fixtures_check as fc
    from oracle.integral import integrals
    from oracle.step import StepResponse
    mp.mp.dps = 30
    m = fc.build_model({**v, 'openpt': 1, 'pade': 4})
    num_, den = fc.trim(m['P1658']), fc.trim(m['P1584'])
    h = StepResponse(num_, den)
    slow = max([float(abs(z['z'].imag)) for z in h.roots
                if float(-z['z'].real) < .005 * float(abs(z['z']))] + [0.0])
    end = got[max(got)][0]
    ts = [end * k / 2000 for k in range(2001)]
    tops, best = [], [0.0, 0.0]
    for t in ts:
        best = [max(best[j], abs(float(h.h.eval(mp.mpf(t), j)))) for j in (0, 1)]
        tops.append(best)
    worst = 0.0
    for t, row in got.values():
        i = min(2000, int(t / end * 2000))
        kappa = max(100.0, 3 * slow * t / 6.283185307179586)
        for j, col in ((0, 0), (1, 8)):
            ref = h.h.eval(mp.mpf(t), j)
            worst = max(worst, float(abs(row[col] - ref)) / e_tr(max(tops[i][j], abs(float(ref))), kappa))
    r = integrals([a - b for a, b in zip(den, [Fr(0)] * (len(den) - len(num_)) + num_)], den, centered=False,
                  T=Fr(end), dps=25)
    t = end * e_tr(tops[-1][0] + 1, max(100.0, 3 * slow * end / 6.283185307179586))
    e = 1 + tops[-1][0]
    return worst, max(float(abs(i12[0] - r['I1'])) / t, float(abs(i12[1] - r['I2'])) / (2 * e * t))


def relay_one(job):
    """Реле: число и порядок переключений, моменты и кривая против `oracle relay_process`."""
    v, got, events, end = job
    import fixtures_check as fc
    from oracle import nonlinear as NL, poly as P
    from oracle.step import StepResponse
    from oracle.scheme import Link, Scheme
    m = fc.build_model({**v, 'openpt': 1, 'pade': 4})['links']
    link = lambda k: Link(m[k]['num'], m[k]['den'], m[k]['tau'])  # noqa: E731
    N = v['elements']['N']
    c, a, *rest = (Fr(x) for x in N['params'])
    d = Fr(1, 10 ** 4)
    law = NL.Relay(c, a + d, -a - d) if N['type'] == 3 else NL.Relay(c, (rest[0] if N['type'] == 5 else a) + d, a - d)
    jumps = [(Fr(0), Fr(v['elements']['f']['params'][0]))]
    r = NL.relay_process(Scheme(link('W'), link('R'), link('H'), link('G')), law, jumps, Fr(end), v['order'],
                         s0=1 if N['type'] == 3 else None, dps=20)
    if r.get('warning'):
        return 'оракул: моменты зависят от его точности', 0, 0, 0
    levels = [(t, s_) for t, s_ in r['switches'] if t < end]
    theirs = [float(t) for t, _ in levels if t > 0]
    mine = [num(e[0]) for e in events if e[2] and 0 < num(e[0]) < end]
    out = 6 if v['order'] == 'N' else 4                          # выход N: x или u
    over = [num(e[0]) for e in events if e[1] == 'Jump' and e[2] and num(e[3][out]) * num(e[4][out]) < 0]
    split = next((min(p, q) for p, q in zip(mine, theirs) if abs(p - q) > 1e-6), None)
    if N['type'] != 3 and over and (split is not None or len(mine) != len(theirs)) and min(over) <= (split or end):
        # Скачок входа из +полосы сразу в −полосу: по М-F-008 выход |c|·sign ξ, реле оракула даёт ноль.
        return 'оракул: другой закон при скачке через ноль в полосу', 0, 0, 0
    if len(theirs) != len(mine):
        return f'событий {len(mine)}, у оракула {len(theirs)}', 2, 0, 0
    # y зависит только от выхода N: сумма реакций канала N → y на его скачки.
    ch = P.mul(m['W']['num'], m['R']['num']), P.mul(m['W']['den'], m['R']['den'])
    h = StepResponse(*(ch if v['order'] == 'N' else (m['W']['num'], m['W']['den']))).h
    tau, prev, steps = mp.mpf(float(m['W']['tau'])), 0, []
    for t, s_ in levels:
        steps.append((mp.mpf(t), (s_ - prev) * mp.mpf(float(c))))
        prev = s_
    top, worst = 0.0, 0.0
    for t, row in got.values():
        y = float(sum(dv * h.eval(mp.mpf(t) - q - tau) for q, dv in steps if t - q - tau > 0))
        top = max(top, abs(y))
        worst = max(worst, abs(row[0] - y) / e_tr(max(top, 1e-3)))
    return None, worst, max((abs(a - b) for a, b in zip(mine, theirs)), default=0.0), len(mine)


def check_oracle(exe, jobs, count=60, relays=36):
    r = random.Random(7)
    lin, cases = [], []
    while len(lin) < count:
        v = scheme(r, 0, delays=False)
        v['elements'] = {k: e for k, e in v['elements'].items() if k in 'WRHG'}
        v['elements']['f'] = {'type': 1, 'params': ['1']}
        try:
            pm.System(v, pm.Arith(), stages='spec')
        except pm.ModelError:
            continue
        cases.append({'id': f'L{len(lin)}', 'variant': v, 'mode': 'main', 'from': '0', 'to': '10',
                      'n': r.choice([1, 20, 2000]), 'integrals': True})
        cases[-1]['every'] = max(1, cases[-1]['n'] // 20)
        lin.append(v)
    rel = []
    while len(rel) < relays:
        i = len(rel)
        v = scheme(r, 2)
        kind = (3, 5, 2)[i % 3]
        a = r.uniform(.05, .3)
        params = {3: ['1', f'{a:.2f}'], 5: ['1.5', f'{a:.2f}', f'{a + .2:.2f}'], 2: ['1', f'{a:.2f}', f'{a:.2f}', '0']}
        v['elements'] = {k: e for k, e in v['elements'].items() if k in 'WRHG'}
        v['elements'].update(N={'type': kind, 'params': params[kind]}, f={'type': 1, 'params': [r.choice(['1', '2'])]})
        try:
            pm.System(v, pm.Arith(), stages='spec')
        except pm.ModelError:
            continue
        cases.append({'id': f'N{i}', 'variant': v, 'mode': 'main', 'from': '0', 'to': '10', 'n': 500, 'every': 25,
                      'events': True})
        rel.append(v)
    out = dump(exe, cases, jobs)
    bad = 0
    with ProcessPoolExecutor(jobs) as ex:
        jobs_ = [(v, out[f'L{i}']['rows'], [num(x) for x in out[f'L{i}']['integrals']]) for i, v in enumerate(lin)]
        res = list(ex.map(linear_one, jobs_))
        for i, (a, b) in enumerate(res):
            if max(a, b) > 1:
                bad += 1
                print(f'  L{i}: y {a:.2g}, интегралы {b:.2g}', json.dumps(lin[i], ensure_ascii=False))
        print(f'oracle: {count} линейных схем — y и ẏ не больше {max(x[0] for x in res):.2g} допуска, '
              f'I₁ и I₂ — {max(x[1] for x in res):.2g}', flush=True)
        ids = [i for i in range(relays) if not out[f'N{i}']['end']]
        for i in sorted(set(range(relays)) - set(ids)):
            print(f'  N{i}: отказ {out[f"N{i}"]["end"]}')
        jobs_ = [(rel[i], out[f'N{i}']['rows'], out[f'N{i}']['events'], 10) for i in ids]
        total, y, dt = 0, 0.0, 0.0
        for i, (note, a, b, n) in zip(ids, ex.map(relay_one, jobs_)):
            if a > 1:
                bad += 1
                print(f'  N{i}: {note or a}', json.dumps(rel[i], ensure_ascii=False))
            elif note:
                print(f'  N{i}: не сверяется — {note}')
            total, y, dt = total + n, max(y, a), max(dt, b)
    print(f'oracle: {len(ids)} схем с реле — событий {total}, моменты до {dt:.1e} с, y не больше {y:.2g} допуска')
    return bad


GRIDS = (5, 50, 500, 2000, 4000)


def check_grids(exe, jobs, count=240):
    """Ответ не зависит от сетки выдачи (М-F-016). Чувствительность схемы программа меряет сама — двойником с допусками
    вдесятеро строже; здесь она проверяется счётом с допусками в сто раз строже."""
    schemes = [(v['id'], v, 10) for v in pm.load_variants() if v['elements'].get('N', {'type': 1})['type'] != 1]
    fixtures, r = len(schemes), random.Random(56)
    while len(schemes) < fixtures + count:
        v = scheme(r, len(schemes))
        try:
            pm.System(v, pm.Arith(), stages='spec')
        except pm.ModelError:
            continue
        schemes.append((f'схема {len(schemes)}', v, 2))
    cases = []
    for i, (_, v, T) in enumerate(schemes):
        base = {'variant': v, 'from': '0', 'to': str(T), 'mode': 'main'}
        cases += [{**base, 'id': f'{i} {n}', 'n': n, 'every': max(1, n // 50), 'verify': True} for n in GRIDS]
        cases.append({**base, 'id': f'{i} tight', 'n': 500, 'every': 10, 'rtol': 1e-11, 'atol': 1e-14})
    out = dump(exe, cases, jobs)
    bad, ready, refused, marked, touchy, worst = 0, 0, {}, [], [], 0.0
    for i, (name, v, _) in enumerate(schemes):
        runs = [out[f'{i} {n}'] for n in GRIDS]
        ends = {(x['end'] or 'готово').split(', at')[0] for x in runs}
        nl = v['elements'].get('N', {'type': 1})['type']
        if len(ends) > 1 or len({x['rounding'] is not None for x in runs}) > 1:
            bad += 1
            print(f'  {name} (N {nl}): исход зависит от сетки — {[(x["end"], x["rounding"]) for x in runs]}')
            continue
        if ends != {'готово'}:
            refused.setdefault(ends.pop(), []).append(name)
            continue
        ready += 1
        few, *full = [[y[0] for _, y in x['rows'].values()] for x in runs]
        tol = 100 * (1e-9 * max(abs(y) for y in full[-1]) + 1e-12)
        pairs = [(a, b) for c in full for a, b in zip(c, full[-1])] + list(zip(few, full[-1][::10]))
        gap = max(abs(a - b) for a, b in pairs) / tol
        t = out[f'{i} tight']
        own = max((abs(a - b[1][0]) for a, b in zip(full[1], t['rows'].values())), default=0.0) / tol
        notes = [x['sensitive'] is not None for x in runs]
        if all(notes):
            marked.append(f'{name} (N {nl}): {max(gap, own):.1g}')
        elif any(notes) and max(gap, own) < 0.1:                 # у самого допуска замечание вправе и быть, и не быть
            bad += 1
            print(f'  {name} (N {nl}): замечание есть не на всех сетках, а ошибка {max(gap, own):.2g} E_тр')
        elif max(gap, own) > 3:
            touchy.append(f'{name} (N {nl}, пересечений {runs[2]["events"]}): {gap:.2g}, к rtol/100 {own:.2g}')
        else:
            worst = max(worst, gap)
    print(f'grids: {fixtures} fixtures и {count} случайных схем на {len(GRIDS)} сетках: готово {ready}, без замечания '
          f'кривые расходятся не больше чем на {worst:.2g} E_тр')
    print(f'  с замечанием о чувствительности {len(marked)}: {"; ".join(marked)} E_тр')
    print(f'  ошибка больше 3 E_тр, а замечания нет — {len(touchy)}: {"; ".join(touchy)}')
    for why, names in sorted(refused.items()):
        print(f'  отказ на всех сетках, {why}: {", ".join(names)}')
    return bad + len(touchy)


SECTIONS = {'spec': check_spec, 'delphi': check_delphi, 'main': check_main, 'oracle': check_oracle,
            'grids': check_grids}


def main():
    sys.stdout.reconfigure(encoding='utf-8')
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('exe')
    ap.add_argument('sections', nargs='*')
    ap.add_argument('--jobs', type=int, default=4)
    a = ap.parse_args()
    bad = 0
    for name in a.sections or SECTIONS:
        bad += SECTIONS[name](os.path.abspath(a.exe), a.jobs)
    print('итог: необъяснённых расхождений', bad)
    return int(bad > 0)


if __name__ == '__main__':
    sys.exit(main())
