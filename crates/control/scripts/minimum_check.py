"""Сверка поиска минимума CONTROL (`control::minimum`) — пары А, Б и В `tolerances.md`.

    cargo build --release -p tay4-control --example minimum_dump
    python crates/control/scripts/minimum_check.py target/release/examples/minimum_dump [раздел …] [--jobs 4]

Разделы (без имени — все):
- relay  — частое реле: поиск считает то же, что окно процесса;
- delphi — режим 1.1 против окна `min` в fixtures: сетка, число критериев, пропуски, tрег, T, Count, лучшие, I₁ и I₂.
           Delphi не доходит до T один-пять шагов (Q-006), поэтому наша сумма берётся по тем же шагам. Расхождение
           допустимо, только если у варианта есть причуда из §6 `f_process.md` и числа Delphi в этом узле дала
           модель метода с причудами, `tools/process_model.py`, режим `delphi`. Наши I₁ и I₂ у всех узлов сверяются
           с той же моделью без причуд, режим `spec`;
- spec   — режим 1.1 против той же модели: случайные схемы с буквами, N всех типов, запаздывания;
- exact  — основной режим против точного счёта (mpmath): tрег по корням, пропуски, общий отрезок [0; T], I₁ и I₂ по
           участкам между нулями e, лучший вариант — своим перебором.
Код 1 — есть необъяснённое расхождение.
"""
from __future__ import annotations

import argparse
import json
import os
import random
import sys
from concurrent.futures import ProcessPoolExecutor
from fractions import Fraction as Fr

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import process_check as pc                                   # noqa: E402

mp, pm, num, U = pc.mp, pc.pm, pc.num, pc.U


def dump(exe, cases, jobs):
    """Прогон программы: ответ на каждый случай, числа — f64."""
    import subprocess
    import tempfile
    os.makedirs(os.path.join(pc.ROOT, '.scratch'), exist_ok=True)
    running, out = [], {}
    for part in [cases[i::jobs] for i in range(jobs) if cases[i::jobs]]:
        fd, path = tempfile.mkstemp('.json', dir=os.path.join(pc.ROOT, '.scratch'))
        with os.fdopen(fd, 'w', encoding='utf-8') as fh:
            json.dump(part, fh, ensure_ascii=False)
        running.append((path, subprocess.Popen([exe, path], stdout=subprocess.PIPE, encoding='utf-8')))
    for path, p in running:
        text, _ = p.communicate()
        os.remove(path)
        if p.returncode:
            raise SystemExit(f'minimum_dump: код {p.returncode}')
        for line in text.splitlines():
            r = json.loads(line)
            for v in r.get('variants', []):
                for k in ('letters', 'scores', 'errors'):
                    v[k] = v[k] and [num(x) for x in v[k]]
                v['T'] = v['T'] and (v['T'] if isinstance(v['T'], float) else num(v['T']))
            out[r['id']] = r
    return out


def model_sums(job):
    """I₁ и I₂ по модели метода и доля допуска накопления: таблица 5.1, пара В."""
    v, letters, end, n, got = job
    s = pm.System(v, pm.Arith(), letters, stages='spec')
    h = Fr(end) / n
    c = pm.run(s, h, n, int(v.get('randseed', 0)))
    s1, s2 = pm.integrals(c, pm.Arith().num(h), pm.Arith())
    top, t1, t2, hh = 0.0, 0.0, 0.0, float(h)
    for k in range(1, n + 1):
        top = max(top, *(abs(float(x)) for x in c.sig[k]))
        ty = pc.compat_tol(k, top)
        t1, t2 = t1 + hh * ty, t2 + 2 * hh * abs(float(c.sig[k][1] - c.sig[k][0])) * ty
    gaps = [float(abs(mp.mpf(g) - r)) / (t + 2 * n * U * float(abs(r)) + 5e-324)
            for g, r, t in zip(got, (s1, s2), (t1, t2))]
    if max(gaps) > 1:
        # Округление воздействий и букв: S_в — тот же запас, что в разделе spec сверки процесса
        ks = [n // 4, n // 2, n]
        sv = pm.input_rounding(v, h, n, ks, letters=letters, stages='spec', seed=int(v.get('randseed', 0)),
                               stride=max(1, n // 40))
        extra = 4 * U * max(max(sv['y'][k], sv['u'][k]) for k in ks) * float(end)
        gaps = [float(abs(mp.mpf(g) - r)) / (t + extra * f + 2 * n * U * float(abs(r)) + 5e-324)
                for g, r, t, f in zip(got, (s1, s2), (t1, t2), (1, 2 * top))]
    return max(gaps)


def quirk_gap(job):
    """Delphi против модели с причудами 1.1 на его же шагах: доля допуска пары Б."""
    v, letters, hs, n, want = job
    c, _ = pm.run_as_program(v, pm.from_fraction_exact(hs), n, letters=letters, seed=int(v.get('randseed', 0)))
    e = [float(sig[1] - sig[0]) for sig in c.sig]
    return close_enough(want, e, float(hs), n)[0]


# ---------------------------------------------------------------- режим 1.1 против Delphi

def node_errors(curve):
    """e в узлах: у скачка в узле — правая точка пары."""
    t, e = ([num(x) for x in c] for c in curve)
    return [x for i, x in enumerate(e) if i + 1 == len(t) or t[i + 1] != t[i]]


def close_enough(want, e, h, n):
    """|Δ|/T для частичных сумм I₁, I₂: накопление и траектория пары Б."""
    s1, s2 = sum(abs(x) for x in e[1:n + 1]) * h, sum(x * x for x in e[1:n + 1]) * h
    top, t1, t2 = 0.0, 0.0, 0.0
    for k in range(1, n + 1):
        top = max(top, abs(e[k]) + 2.0)
        ty = (2 * k + pc.M_IN) * pc.RHO * top
        t1, t2 = t1 + h * ty, t2 + 2 * h * abs(e[k]) * ty
    return max(abs(s1 - float(want[0])) / (t1 + n * U * s1), abs(s2 - float(want[1])) / (t2 + n * U * s2)), (s1, s2)


def check_delphi(exe, jobs):
    import fixtures_check as fc
    folder = os.path.join(pc.ROOT, 'fixtures', 'delphi')
    cases, want = [], {}
    for name in sorted(os.listdir(folder)):
        with open(os.path.join(folder, name), encoding='utf-8') as fh:
            fx = json.load(fh)
        V, v, vid = fc.vals(fx), fx['input'], name[:-5]
        if ('min', 'ncrit') not in V:
            continue
        v.setdefault('randseed', 0)
        want[vid] = {q: d for (w, q), d in V.items() if w == 'min'}
        cases.append({'id': vid, 'variant': v, 'mode': 'compat', 'grid': v.get('grid', {}), 'treg': v.get('treg', ''),
                      'step': v['step'], 'curves': True})
    out = dump(exe, cases, jobs)
    bad, nodes, same, quirky, later, best_same, near, odd = 0, 0, 0, {}, [], 0, [], []

    def fail(vid, text):
        nonlocal bad
        bad += 1
        print(f'  {vid}: {text}')
    for case in cases:
        vid, v = case['id'], case['variant']
        W, r = want[vid], out[case['id']]
        if 'refusal' in r:
            if W['count']['-']:
                fail(vid, r['refusal'])
            continue
        if r['last'] != [W['na']['-'], W['nb']['-']] or r['criteria'] != W['ncrit']['-']:
            fail(vid, f'сетка {r["last"]} ≠ {W["na"]}, {W["nb"]}; критериев {r["criteria"]}')
            continue
        why = pc.quirks(v)
        ours = {f'{x["i"][0]},{x["i"][1]}': x for x in r['variants']}
        skip = {k for k, s in W.get('skip', {}).items() if s}
        for key, x in ours.items():
            nodes += 1
            if (x['skip'] is not None) != (key in skip):
                fail(vid, f'узел {key}: пропуск у нас {x["skip"]}, у Delphi {key in skip}')
                continue
            if x['skip'] is not None:
                continue
            for q, a in zip('AB', x['letters']):
                if abs(Fr(a) - W[q][key]) > 2 * U * abs(Fr(a)):
                    fail(vid, f'узел {key}: {q} = {a} ≠ {float(W[q][key])}')
            if abs(x['scores'][2] - float(W['tr'][key])) > 1e-12:
                fail(vid, f'узел {key}: tр {x["scores"][2]} ≠ {float(W["tr"][key])}')
                continue
            e = node_errors(x['curve'])
            t_end = num(x['curve'][0][-1])
            if abs(t_end - float(W['T'][key])) > 1e-12 * t_end or len(e) != 20 / float(v['step']) + 1:
                fail(vid, f'узел {key}: T = {t_end}, {len(e)} узлов')
                continue
            n = W['nsteps'][key]
            gap, part = close_enough((W['I1'][key], W['I2'][key]), e, t_end / (len(e) - 1), n)
            if gap <= 1:
                same += 1
            elif why:
                rel = abs(part[0] / float(W['I1'][key]) - 1)
                q = quirky.setdefault(' + '.join(why), [0, 0.0])
                q[0], q[1] = q[0] + 1, max(q[1], rel)
                odd.append((vid, key, (v, {b: W[b][key] for b in 'AB'}, W['Hs'][key], n,
                                       (W['I1'][key], W['I2'][key]))))
            else:
                fail(vid, f'узел {key}: I₁ и I₂ — {gap:.3g} допуска, {part} ≠ {float(W["I1"][key])}, причуд нет')
            letters = {'A': Fr(x['letters'][0]), 'B': Fr(x['letters'][1])}
            later.append((vid, key, (v, letters, t_end, len(e) - 1, x['scores'][:2])))
        if r['count'] != W['count']['-']:
            fail(vid, f'Count {r["count"]} ≠ {W["count"]["-"]}')
        for k in range(r['criteria']):
            b = r['best'][k]
            if not b:
                continue
            got = [num(x) for x in b['letters']]
            ref = [float(W[f'best.{q}'][str(k + 1)]) for q in 'AB']
            if max(abs(a - c) for a, c in zip(got, ref)) <= 1e-12 * max(1.0, *map(abs, ref)):
                best_same += 1
            elif b['close'] or why:
                near.append(f'{vid} критерий {k + 1}: {got} и {ref}' + ('' if b['close'] else ' — причуды'))
            else:
                fail(vid, f'лучший по критерию {k + 1}: {got} ≠ {ref}')
    worst = 0.0
    with ProcessPoolExecutor(jobs) as ex:
        for (vid, key, _), gap in zip(later, ex.map(model_sums, [j for *_, j in later], chunksize=4)):
            worst = max(worst, gap)
            if gap > 1:
                fail(vid, f'узел {key}: против модели метода {gap:.3g} допуска')
        proof = 0.0
        for (vid, key, _), gap in zip(odd, ex.map(quirk_gap, [j for *_, j in odd])):
            proof = max(proof, gap)
            if gap > 1:
                fail(vid, f'узел {key}: модель с причудами чисел Delphi не даёт, {gap:.3g} допуска')
    print(f'delphi: вариантов {len(cases)}, узлов {nodes}, посчитано {len(later)}; с Delphi в допуске пары Б — {same}, '
          f'с моделью spec — все, доля допуска до {worst:.2g}' if not bad else f'delphi: расхождений {bad}')
    for why, (n, rel) in sorted(quirky.items()):
        print(f'  другие I₁, I₂ у вариантов с причудой {why}: {n}, до {rel:.1e} отн.')
    print(f'  модель с причудами 1.1 даёт числа Delphi в {len(odd)} таких узлах из {len(odd)}, доля допуска до {proof:.2g}'
          if not bad else '  доказательство причуд неполно')
    print(f'  лучшие совпали: {best_same}; иные: {len(near)}' + ''.join(f'\n    {x}' for x in near))
    return bad


# ---------------------------------------------------------------- режим 1.1 против модели

def lettered(r, v):
    """Подставить буквы A и B вместо двух чисел схемы. Узлы сетки — кратные 1/8: они точны в f64."""
    grid = {}
    spots = [(k, i) for k in 'NfvW' for i in range(4)
             if k in v['elements'] and i < len(v['elements'][k]['params']) and v['elements'][k]['type'] in (1, 3, 6, 7, 8)]
    r.shuffle(spots)
    v['elements']['R'] = {'type': 21, 'params': [], 'formula': 'A*(0.5p+1)/(0.25p+1)'}
    grid['A'] = [r.choice(['0.25', '0.5', '0.125']), '1.5', '0.5']
    if spots:
        k, i = spots[0]
        v['elements'][k]['params'][i] = 'B'
        grid['B'] = ['0.5', '1.25', '0.75']
    return v, grid


def check_spec(exe, jobs, count=60):
    r, cases = random.Random(57), []
    while len(cases) < count:
        v, grid = lettered(r, pc.scheme(r, len(cases)))
        try:
            pm.System(v, pm.Arith(), {'A': Fr(1, 2), 'B': Fr(1, 2)}, stages='spec')
        except pm.ModelError:
            continue
        nl = v['elements'].get('N', {'type': 1})['type'] != 1
        cases.append({'id': len(cases), 'variant': v, 'mode': 'compat', 'grid': grid, 'step': '0.1',
                      'treg': r.choice(['3', '4.52']) if nl or r.random() < .5 else ''})
    out = dump(exe, cases, jobs)
    todo, skips, bad = [], {}, 0
    for c in cases:
        for x in out[c['id']]['variants']:
            if x['skip']:
                skips[x['skip']] = skips.get(x['skip'], 0) + 1
                continue
            end = 5.0 * float(pm.nice_axis(mp.mpf(0), mp.mpf(x['scores'][2]))[3])
            letters = {'A': Fr(x['letters'][0]), 'B': Fr(x['letters'][1])}
            todo.append((c['id'], (c['variant'], letters, end, 200, x['scores'][:2])))
    worst = 0.0
    with ProcessPoolExecutor(jobs) as ex:
        for (i, job), gap in zip(todo, ex.map(model_sums, [j for _, j in todo], chunksize=2)):
            worst = max(worst, gap)
            if gap > 1:
                bad += 1
                print(f'  схема {i}, {job[1]}: {gap:.3g} допуска; {json.dumps(job[0], ensure_ascii=False)}')
    failed = [c['id'] for c in cases if out[c['id']]['failure']]
    print(f'spec: {count} схем, посчитано {len(todo)} вариантов, сверх допуска {bad}, доля допуска до {worst:.2g}; '
          f'пропуски {skips}; прервано ошибкой {len(failed)}')
    return bad


# ---------------------------------------------------------------- основной режим против точного счёта

def exact_scheme(r):
    """Линейная схема без запаздывания: A — усиление, B — постоянная времени или нуль."""
    k = lambda lo, hi: pc.dec(r, lo, hi)  # noqa: E731
    f = lambda t: {'type': 21, 'params': [], 'formula': t}  # noqa: E731
    w = r.choice([f'A/(({k(.2, 2)}p+1)*({k(.2, 2)}p+1)*(B*p+1))', f'A/(p+{k(.3, 3)})', f'A/(p*(B*p+1))', f'A/((p+{k(.3, 3)})*(B*p+1))',
                  f'A*({k(.1, 1)}p+1)/(p*(p+{k(.3, 3)})*(B*p+1))', f'A/(B*p^2+{k(.1, 1)}p+1)',
                  f'A/((p+{k(.3, 2)})^2*(B*p+1))'])
    el = {'W': f(w), 'R': f(r.choice(['1', f'1+{k(.1, 1)}/p', f'({k(.1, 1)}p+1)/({k(.05, .3)}p+1)'])),
          'H': {'type': 1, 'params': [r.choice(['1', '1', k(.5, 1.5)])]}, 'f': {'type': 1, 'params': ['1']}}
    if r.random() < .3:
        el['G'] = f(f'{k(.1, .8)}/({k(.1, 1)}p+1)')
    return {'elements': el, 'letters': {}, 'pade': 4, 'order': 'R', 'openpt': 1, 'randseed': 0}


def closed(v, letters):
    """Многочлены замкнутой системы."""
    import fixtures_check as fc
    m = fc.build_model(v, letters=letters)
    return fc.trim(m['P1658']), fc.trim(m['P1584'])


def exact_time(job):
    """Точные tр и T или причина пропуска; третье — вариант у самого порога."""
    v, letters, treg = job
    mp.mp.dps = 30
    d = closed(v, letters)[1]
    roots = mp.polyroots([mp.mpf(c.numerator) / c.denominator for c in d], maxsteps=2000, extraprec=400)
    top = max(z.real for z in roots)
    if treg:
        tr = treg
    elif top > -0.03:
        return 'Unstable', None, abs(float(top) + 0.03) < 1e-9
    elif top >= -0.06:
        tr = 50.0
    else:
        x = 30 / abs(top)
        tr = min(50.0, float(mp.nint(x)) / 10 or 0.1)       # половина точно не встречается
        if abs(x - mp.floor(x) - 0.5) < 1e-9:
            return None, None, True
    return None, (tr, 5.0 * float(pm.nice_axis(mp.mpf(0), mp.mpf(tr))[3])), False


def exact_sums(job):
    """Точные I₁ и I₂ на [0; T]."""
    v, letters, end = job
    from oracle.integral import integrals
    mp.mp.dps = 30
    n, d = closed(v, letters)
    e = [a - b for a, b in zip(d, [Fr(0)] * (len(d) - len(n)) + n)]
    x = integrals(e, d, centered=False, T=Fr(end), dps=25)
    return float(x['I1']), float(x['I2'])


def check_exact(exe, jobs, count=60):
    r, cases = random.Random(75), []
    while len(cases) < count:
        v = exact_scheme(r)
        grid = {'A': [r.choice(['0.25', '0.5', '1']), r.choice(['2', '3.5']), '0.75']}
        if 'B' in json.dumps(v['elements']):
            grid['B'] = ['0.25', '1', r.choice(['0.25', '0.375'])]
        cases.append({'id': len(cases), 'variant': v, 'mode': 'main', 'grid': grid, 'step': '0.025',
                      'treg': r.choice(['', '', '5', '12.34'])})
    out = dump(exe, cases, jobs)
    jobs_, bad, worst, skipped, unsure = [], 0, 0.0, 0, 0
    for c in cases:
        for x in out[c['id']]['variants']:
            letters = {'A': Fr(x['letters'][0]), 'B': Fr(x['letters'][1])}
            jobs_.append((c['variant'], letters, float(c['treg'] or 0)))
    with ProcessPoolExecutor(jobs) as ex:
        times, k, common = list(ex.map(exact_time, jobs_, chunksize=2)), 0, []
        for c in cases:                                      # общий отрезок — наибольший из непропущенных
            part = times[k:k + len(out[c['id']]['variants'])]
            k += len(part)
            common += [max((t[1] for _, t, _ in part if t), default=None)] * len(part)
            c['sure'] = not any(edge for *_, edge in part)
        todo = [(v, letters, end) for (v, letters, _), (why, t, edge), end in zip(jobs_, times, common) if t]
        sums = iter(ex.map(exact_sums, todo, chunksize=2))
        answers = iter([(why, edge, t and (t[0], *next(sums)), end) for (why, t, edge), end in zip(times, common)])
        for c in cases:
            r_, table = out[c['id']], []
            for m, x in enumerate(r_['variants']):
                why, edge, ref, end = next(answers)
                if edge or not c['sure']:                    # T зависит от всех вариантов
                    unsure += 1
                    continue
                if (x['skip'] == 'Unstable') != (why == 'Unstable') or (x['skip'] and not why):
                    bad += 1
                    print(f'  схема {c["id"]}, {x["letters"]}: {x["skip"]} ≠ {why}')
                    continue
                if why:
                    skipped += 1
                    continue
                if abs(ref[0] - x['scores'][2]) > 1e-12 or abs(end - x['T']) > 1e-12:
                    bad += 1
                    print(f'  схема {c["id"]}, {x["letters"]}: tр {x["scores"][2]} ≠ {ref[0]} или T {x["T"]} ≠ {end}')
                    continue
                gap = max(abs(a - b) / t for a, b, t in zip(x['scores'][:2], ref[1:], x['errors'][:2]))
                worst = max(worst, gap)
                if gap > 1:
                    bad += 1
                    print(f'  схема {c["id"]}, {x["letters"]}: {x["scores"]} ≠ {ref}, {gap:.3g} допуска; '
                          + json.dumps(c['variant'], ensure_ascii=False))
                table.append((m, ref, x['errors']))
            if c['sure'] and not c['treg']:                  # кто задал отрезок: первый из самых медленных
                own = [5.0 * float(pm.nice_axis(mp.mpf(0), mp.mpf(x['scores'][2]))[3]) if x['scores'] else 0.0
                       for x in r_['variants']]
                if max(own) and r_['slowest'] != own.index(max(own)):
                    bad += 1
                    print(f'  схема {c["id"]}: отрезок задал {r_["slowest"]} ≠ {own.index(max(own))}')
            done = [x for x in r_['variants'] if x['scores']]
            if len(table) != len(done):
                continue
            for k, value in ((0, 1), (1, 2), (2, 0))[:r_['criteria']]:
                if not table:
                    break
                want = min(table, key=lambda q: (q[1][value], q[0]))
                got = r_['best'][k]
                if got['m'] != want[0] and not got['close']:
                    bad += 1
                    print(f'  схема {c["id"]}, критерий {k + 1}: лучший {got["m"]} ≠ {want[0]}')
            if r_['count'] != len(done):
                bad += 1
                print(f'  схема {c["id"]}: Count {r_["count"]} ≠ {len(done)}')
    print(f'exact: {count} схем, {len(jobs_)} узлов, неустойчивых {skipped}, у порога {unsure}, расхождений {bad}; '
          f'I₁ и I₂ на общем отрезке — до {worst:.2g} допуска ПД-25')
    return bad


# ---------------------------------------------------------------- пределы поиска — как у окна процесса

def check_relay(exe, _jobs):
    """Частое реле, больше 20 тысяч переключений на вариант: окно считает все восемь, и поиск тоже (R-5.7-2)."""
    v = {'elements': {'W': {'type': 21, 'params': [], 'formula': 'A/(p+1)*exp(-0.0005p)'},
                      'N': {'type': 3, 'params': ['1', '0.001']}, 'f': {'type': 1, 'params': ['1']}}}
    r = dump(exe, [{'id': 0, 'variant': v, 'mode': 'main', 'grid': {'A': ['1', '8', '1']}, 'treg': '50',
                    'step': '0.1'}], 1)[0]
    best = r['best'][0]
    a, i1 = num(best['letters'][0]), num(best['scores'][0])
    bad = int(r['count'] != 8 or a != 7 or abs(i1 - 0.1916) > 5e-5)
    print(f'relay: посчитано {r["count"]} из 8, лучший A = {a:g}, I₁ = {i1:.4f}')
    return bad


SECTIONS = {'relay': check_relay, 'delphi': check_delphi, 'spec': check_spec, 'exact': check_exact}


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
        sys.stdout.flush()
    print('итог: необъяснённых расхождений', bad)
    return int(bad > 0)


if __name__ == '__main__':
    sys.exit(main())
