"""Сверка корней (`core::roots`) с оракулом mpmath и с Delphi.

    cargo build --release --example roots
    python crates/core/scripts/roots_check.py random      # свои многочлены, пара А
    python crates/core/scripts/roots_check.py axis        # кратные корни у мнимой оси, корни известны
    python crates/core/scripts/roots_check.py fixtures    # окна roots, roots11, roottab, rootq, god

Правила — `docs/testing/tolerances.md`, ПД-16…21, ПД-26, ПД-28. Вход обеих сторон — одни и
те же биты: многочлен берётся из выгрузки Delphi (hex80 точно ложится в double-double) или
собирается в точных дробях и один раз округляется до 106 бит (`god`). Поэтому ρ_вх = 0,
кроме `god` против Delphi. Эталон — `oracle roots`, 30 знаков.

Основной режим: число корней и состояние, ПД-17 и ПД-18, покрытие кругами r, ровно μ корней в
круге каждой группы и ошибка её центра, оценка s ±5 %, метка «?», сопряжённость до бита. Совместимость: с Delphi — пара Б, с mpmath — покрытие.
Код 1 — есть расхождение сверх допуска.
"""
import argparse
import json
import math
import random
import struct
import subprocess
import sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from fractions import Fraction as F
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path[:0] = [str(ROOT), str(ROOT / "tools")]
import numpy as np                                   # noqa: E402
from mpmath import mp                                # noqa: E402
from scipy.optimize import linear_sum_assignment     # noqa: E402

U, UD, UE = 2.0**-53, 2.0**-104, 2.0**-64
TAU = 1e-9


# ------------------------------------------------------------------ обмен с ядром
def bits(x):
    return struct.pack(">d", x).hex()


def split(x):
    """Дробь → два f64 (ближайшие, как Poly::to_dd)."""
    hi = float(x)
    return hi, float(x - F(hi))


class Case:
    """Многочлен (точные дроби, уже представимые в double-double) с мажорантой."""

    def __init__(self, name, poly, major=None, window="", mode="main"):
        self.name, self.window, self.mode = name, window, mode
        words = [split(F(c)) for c in poly]
        self.poly = [F(h) + F(lo) for h, lo in words]
        self.major = [max(float(m), abs(h)) for m, (h, _) in zip(major or [0] * len(poly), words)]
        self.line = " ".join([mode, ",".join(bits(w) for p in words for w in p),
                              ",".join(bits(m) for m in self.major)])


def solve(cases, exe):
    out = subprocess.run([exe], input="\n".join(c.line for c in cases) + "\n", check=True,
                         capture_output=True, encoding="utf-8").stdout.splitlines()
    assert len(out) == len(cases)
    for c, line in zip(cases, out):
        c.status, *rows = line.split(" ")
        c.roots, c.groups = [], []
        for r in rows:
            if r.startswith("g:"):               # центр, ошибка центра, радиус, кратность
                *w, mu = r[2:].split(",")
                re, im, err, rad = (struct.unpack(">d", bytes.fromhex(x))[0] for x in w)
                c.groups.append((complex(re, im), err, rad, int(mu)))
                continue
            *w, mu, q = r.split(",")
            re, im, rad, s = (struct.unpack(">d", bytes.fromhex(x))[0] for x in w)
            c.roots.append((complex(re, im), rad, s, int(mu), q == "1"))


# ------------------------------------------------------------------ эталон
def oracle(poly):
    """[(корень mpc, кратность)] — точный вход, 30 знаков."""
    from oracle import cli
    text = [str(c.numerator) if c.denominator == 1 else f"{c.numerator}/{c.denominator}" for c in poly]
    r = json.loads(json.dumps(cli.run("roots", {"poly": text, "dps": 30})))
    return [((z["z"]["re"], z["z"]["im"]), z["mult"]) for z in r["roots"]]


def horner(m, r):
    s = mp.mpf(0)
    for c in m:
        s = s * r + c
    return s


class Reference:
    """Корни эталона, допуски и группы (ПД-16…18) при уровне ошибки sigma."""

    def __init__(self, case, roots, sigma):
        mp.dps = 40
        self.z = [mp.mpc(*z) for z, _ in roots]
        self.mult = [m for _, m in roots]
        self.a0 = abs(mp.mpf(case.poly[0].numerator) / case.poly[0].denominator)
        self.m = case.major
        n = len(self.z)
        self.sc = [self.sensitivity(i) for i in range(n)]
        t = [4 * U * abs(z) + sigma * s if m == 1 else self.radius([i], sigma)
             for i, (z, m, s) in enumerate(zip(self.z, self.mult, self.sc))]
        group = list(range(n))
        changed = True
        while changed:                               # пересекающиеся круги — одна группа
            changed = False
            for i in range(n):
                for j in range(i):
                    if group[i] != group[j] and abs(self.z[i] - self.z[j]) <= t[i] + t[j]:
                        old, new = max(group[i], group[j]), min(group[i], group[j])
                        members = [k for k in range(n) if group[k] in (old, new)]
                        r = self.radius(members, sigma)
                        for k in members:
                            group[k], t[k] = new, r
                        changed = True
        self.groups = []                             # (центр, радиус, μ, S_c простого корня)
        for g in sorted(set(group)):
            k = [i for i in range(n) if group[i] == g]
            mu = sum(self.mult[i] for i in k)
            c = sum(self.z[i] * self.mult[i] for i in k) / mu
            self.groups.append((c, t[g], mu, self.sc[k[0]] if mu == 1 else None))

    def sensitivity(self, i):
        d = self.a0
        for j, (z, m) in enumerate(zip(self.z, self.mult)):
            if j != i:
                d *= abs(self.z[i] - z)**m
        return horner(self.m, abs(self.z[i])) / d

    def radius(self, members, sigma):
        """R_μ — корень уравнения ПД-18 (простая итерация снизу)."""
        mu = sum(self.mult[i] for i in members)
        c = sum(self.z[i] * self.mult[i] for i in members) / mu
        spread = max(abs(self.z[i] - c) for i in members)
        r = spread
        for _ in range(60):
            d = self.a0
            for j, (z, m) in enumerate(zip(self.z, self.mult)):
                if j not in members:
                    d *= max(abs(c - z) - r, mp.mpf(10)**-300)**m
            new = spread + (sigma * horner(self.m, abs(c) + r) / d)**(mp.mpf(1) / mu)
            if new > 1e6 * (abs(c) + 1) or abs(new - r) <= r * 1e-6:
                break
            r = new
        return r + 4 * U * abs(c)


def match(values, groups):
    """ПД-19: номер группы для каждого значения."""
    slots = [g for g, (_, _, mu, _) in enumerate(groups) for _ in range(mu)]
    cost = np.array([[min(float((abs(v - groups[g][0]) / groups[g][1])**2), 1e200) if groups[g][1]
                      else (0.0 if v == groups[g][0] else 1e200) for g in slots] for v in values])
    return [slots[j] for j in linear_sum_assignment(cost)[1]]


class Report:
    def __init__(self):
        self.count, self.worst, self.bad, self.notes = Counter(), {}, [], Counter()

    def add(self, kind, err, tol, where):
        self.count[kind] += 1
        ratio = float(err / tol) if tol else (0.0 if err == 0 else math.inf)
        self.worst[kind] = max(self.worst.get(kind, 0.0), ratio)
        if ratio > 1:
            self.bad.append((kind, where, ratio))

    def flag(self, kind, ok, where):
        self.add(kind, 0 if ok else 2, 1, where)

    def merge(self, o):
        self.count += o.count
        self.notes += o.notes
        self.bad += o.bad
        for k, v in o.worst.items():
            self.worst[k] = max(self.worst.get(k, 0.0), v)


def union(rep, kind, case, ref):
    """Компонента из k кругов содержит ровно k корней эталона; лишние корни вне кругов."""
    z, r = [mp.mpc(x[0]) for x in case.roots], [x[1] * (1 + 1e-9) for x in case.roots]
    comp = list(range(len(z)))
    for i in range(len(z)):
        for j in range(i):
            if comp[i] != comp[j] and abs(z[i] - z[j]) <= r[i] + r[j]:
                comp = [comp[j] if x == comp[i] else x for x in comp]
    for k in set(comp):
        own = [i for i in range(len(z)) if comp[i] == k]
        count = sum(m for w, m in zip(ref.z, ref.mult) if any(abs(w - z[i]) <= r[i] for i in own))
        rep.flag(kind, count == len(own), (case.name, complex(z[own[0]]), len(own), count))


def coverage(rep, kind, case, ref):
    """ПД-20: каждая компонента из k кругов содержит k корней эталона."""
    z = [mp.mpc(r[0]) for r in case.roots]
    # 1 + 10⁻⁹: сам радиус посчитан в f64
    r = [mp.mpf(x[1]) * (1 + mp.mpf(10)**-9) for x in case.roots]
    comp = list(range(len(z)))
    for i in range(len(z)):
        for j in range(i):
            if comp[i] != comp[j] and abs(z[i] - z[j]) <= r[i] + r[j]:
                old, new = comp[i], comp[j]
                comp = [new if x == old else x for x in comp]
    inside = Counter()
    for w, m in zip(ref.z, ref.mult):
        hit = {comp[i] for i in range(len(z)) if abs(w - z[i]) <= r[i]}
        if len(hit) != 1:
            rep.flag(kind, False, (case.name, mp.nstr(w, 17), "вне кругов" if not hit else "двояко"))
            return
        inside[hit.pop()] += m
    rep.flag(kind, inside == Counter(comp), (case.name, "число корней в компонентах"))


def check_groups(rep, kind, case, ref):
    """Круг каждой группы содержит ровно μ корней, а центр отстоит от их среднего не больше
    ошибки центра (М-C-018, М-D-009)."""
    for c, err, rad, mu in case.groups:
        inside = [(z, m) for z, m in zip(ref.z, ref.mult) if abs(z - mp.mpc(c)) <= rad * (1 + 1e-9)]
        count = sum(m for _, m in inside)
        rep.flag(f"{kind}: ровно μ корней в круге группы", count == mu, (case.name, c, rad, mu, count))
        if count == mu:
            mean = sum(z * m for z, m in inside) / mu
            rep.add(f"{kind}: ошибка центра", abs(mean - mp.mpc(c)), err * (1 + 1e-9), (case.name, c, mu))


def check_removed(rep, case, roots):
    """Сняты ненулевые коэффициенты: корней меньше, чем у полного многочлена, но каждый круг
    содержит ровно свои корни полного (R-5.4-1). Сторона оси не ложная."""
    w = case.window
    if case.status != "Ready":
        rep.notes[f"{w}: НетСходимости"] += 1
        rep.flag(f"{w}: метки при неудаче", all(r[4] for r in case.roots), case.name)
        return
    ref = Reference(case, roots, 8 * len(case.poly) * UD)
    if case.mode == "main":
        check_groups(rep, w, case, ref)
    else:                                            # круги близких корней здесь сливаются
        union(rep, f"{w}: число корней в компонентах", case, ref)
    for c, _, rad, mu in case.groups:
        if abs(c.real) > rad:
            sides = {mp.re(z) > 0 for z in ref.z if abs(z - mp.mpc(c)) <= rad * (1 + 1e-9)}
            rep.flag(f"{w}: сторона оси", sides == {c.real > 0}, (case.name, c, rad))
    for z, _, _, _, q in case.roots:
        off = min(abs(z - x) for x in ref.z)
        rep.flag(f"{w}: ошибка больше 10⁻⁹ помечена", q or off <= 1e-9 * abs(z), (case.name, z))


def check_main(rep, case, roots):
    w, name = case.window, case.name
    n = len(case.poly) - 1
    values = [r[0] for r in case.roots]
    rep.flag(f"{w}: число корней", len(values) == n, name)
    if len(values) != n or n == 0:
        return
    cn = 8 * (n + 1)
    ref = Reference(case, roots, cn * UD)
    coverage(rep, f"{w}: покрытие кругами r", case, ref)
    for v in values:                                 # М-C-020
        if v.imag:
            rep.flag(f"{w}: сопряжённость до бита", case.status == "NotConverged"
                     or values.count(v) == values.count(v.conjugate()), name)
    if case.status != "Ready":
        rep.notes[f"{w}: НетСходимости"] += 1
        return
    check_groups(rep, w, case, ref)
    to = match(values, ref.groups)
    # Группа программы шире группы эталона: круги М-C-017 больше допуска в n раз. Такие корни
    # проверены покрытием, а центр — кругом группы.
    for g, (c, t, mu, sc) in enumerate(ref.groups):
        mine = [case.roots[i] for i in range(n) if to[i] == g]
        if mu == 1:
            v, r, s, size, q = mine[0]
            if size > 1:
                rep.notes[f"{w}: корень эталона в группе программы"] += 1
                rep.flag(f"{w}: группа программы покрывает корень", abs(v - c) <= r, (name, v))
                continue
            rep.add(f"{w}: простой корень", abs(v - c), t, (name, v))
            want = U * sc
            if want == 0 or s == 0:
                rep.flag(f"{w}: s", s == want, (name, v))
                continue
            rep.add(f"{w}: s", abs(s / want - 1), 0.05, (name, v))
            edge = want / (TAU * abs(c)) if c else math.inf
            if abs(edge - 1) > 0.05:
                rep.flag(f"{w}: метка", q == (edge > 1), (name, v, float(edge)))
        else:
            rep.flag(f"{w}: число корней в круге группы",
                     all(abs(x[0] - c) <= t for x in mine), (name, mp.nstr(c, 17), mu))
            mean = sum(mp.mpc(x[0]) for x in mine) / mu
            # центр — простой корень T_{μ−1} (таблица 5.1)
            rep.add(f"{w}: центр группы", abs(mean - c), center_tolerance(case, c, mu, cn),
                    (name, mp.nstr(c, 17), mu))


def taylor(poly, c, k):
    s = mp.mpc(0) if isinstance(c, mp.mpc) else mp.mpf(0)
    n = len(poly) - 1
    for i in range(n - k + 1):
        a = poly[i]
        s = s * c + (mp.mpf(a.numerator) / a.denominator if isinstance(a, F) else a) * math.comb(n - i, k)
    return s


def center_tolerance(case, c, mu, cn):
    sc = taylor(case.major, abs(c), mu - 1) / (mu * abs(taylor(case.poly, c, mu)))
    return 4 * U * abs(c) + cn * UD * sc


def check_delphi(rep, case, roots, delphi, sigma, kind):
    """Ядро против Delphi: |Δ| ≤ допуск пары; у группы — оба набора в круге группы."""
    if len(case.roots) != len(delphi):
        rep.flag(kind, False, (case.name, "число корней", len(case.roots), len(delphi)))
        return
    ref = Reference(case, roots, sigma)
    mine, theirs = {}, {}
    for v, g in zip([r[0] for r in case.roots], match([r[0] for r in case.roots], ref.groups)):
        mine.setdefault(g, []).append(v)
    for v, g in zip(delphi, match(delphi, ref.groups)):
        theirs.setdefault(g, []).append(v)
    for g, (c, t, mu, _) in enumerate(ref.groups):
        a = sum(mp.mpc(x) for x in mine[g]) / mu
        b = sum(mp.mpc(x) for x in theirs[g]) / mu
        yield g, c, t, mu, a, b, mine[g], theirs[g]


# ------------------------------------------------------------------ наборы
def mul(a, b):
    r = [F(0)] * (len(a) + len(b) - 1)
    for i, x in enumerate(a):
        for j, y in enumerate(b):
            r[i + j] += x * y
    return r


def product(fs):
    r = [F(1)]
    for f in fs:
        r = mul(r, f)
    return r


def add(a, b):
    n = max(len(a), len(b))
    return [x + y for x, y in zip([F(0)] * (n - len(a)) + a, [F(0)] * (n - len(b)) + b)]


def random_cases(count):
    from oracle_check import pade
    rnd = random.Random(54)
    num = lambda lo, hi: F(rnd.randint(lo, hi), 1000)            # noqa: E731
    out = []
    for i in range(count):
        kind, major = i % 8, None
        if kind == 0:                                # замкнутая система с Паде и мажорантой
            nu, tau = rnd.choice([2, 4, 6, 8, 10]), num(10, 2000)
            lags = [[num(20, 3000), F(1)] for _ in range(rnd.randint(1, 9 if i % 3 else 40))]
            other = [[num(20, 3000), F(1)] for _ in range(rnd.randint(0, 4))]
            parts = [product(lags + [pade(nu, tau, 1)]),
                     product(other + [pade(nu, tau, -1), [num(10, 9000)]])]
            p = add(*parts)
            major = add(*[[abs(x) for x in q] for q in parts])
        elif kind == 1:                              # кратные корни
            p = product(f for _ in range(rnd.randint(1, 3)) for f in [quadratic(rnd)] * rnd.randint(1, 4))
        elif kind == 2:                              # близкие корни
            a = num(100, 5000)
            gap = F(1, 10**rnd.randint(3, 16))
            p = product([[F(1), a], [F(1), a + gap], [F(1), num(100, 9000)], quadratic(rnd)])
        elif kind == 3:                              # случайные коэффициенты
            p = [F(rnd.uniform(-1, 1)) for _ in range(rnd.randint(2, 40))]
        elif kind == 4:                              # широкий разброс порядков
            p = [F(rnd.uniform(1, 2) * 2.0**rnd.randint(-40, 40)) * rnd.choice([-1, 1])
                 for _ in range(rnd.randint(2, 20))]
        elif kind == 5:                              # пары у мнимой оси
            e = F(1, 10**rnd.randint(1, 18)) * rnd.choice([-1, 1])
            w = num(100, 5000)
            p = product([[F(1), 2 * e, e * e + w * w], [F(1), num(100, 5000)], [num(100, 900), F(1)]])
        elif kind == 6:                              # Уилкинсон со сдвигом и степень 1, 2
            p = (product([[F(1), F(k) + num(0, 10)] for k in range(1, rnd.randint(2, 21))]) if i % 3 else
                 [num(1, 9000) * rnd.choice([-1, 1]) for _ in range(rnd.randint(2, 3))])
        else:                                        # разные масштабы корней
            p = product([[F(1), F(rnd.uniform(1, 9)) * F(10)**rnd.randint(-12, 12)]
                         for _ in range(rnd.randint(3, 9))])
        for mode in ("main", "compat"):
            out.append(Case(f"{i}/{kind}", p, major, f"случайные, {KINDS[kind]}", mode))
    return out


def removed_cases(count):
    """Крайние коэффициенты у порога нуля ε₀M (М-B-003): половина снята, половина нет."""
    rnd, out = random.Random(541), []
    for i in range(count):
        p = product([quadratic(rnd) for _ in range(rnd.randint(2, 6))])
        if i % 3 == 0:                               # пара у мнимой оси
            p = mul(p, [F(1), F(rnd.randint(-9, 9), 10**7), F(rnd.randint(1, 9))])
        major = [abs(x) for x in p]
        for side in rnd.choice([(0,), (1,), (0, 1)]):
            for _ in range(rnd.randint(1, 2)):
                small = F(10.0 ** rnd.uniform(-14, -2)) * rnd.choice([-1, 1])
                bound = abs(small) * 2**49 * F(rnd.choice([0.6, 1.1, 3, 100]))
                p, major = ([small, *p], [bound, *major]) if side == 0 else ([*p, small], [*major, bound])
        for mode in ("main", "compat"):
            out.append(Case(f"снятые {i}", p, major, "снятые коэффициенты"
                            + (", совместимость" if mode == "compat" else ""), mode))
    return out


KINDS = ["контуры с Паде", "кратные", "близкие", "случайные коэффициенты", "разброс порядков",
         "у мнимой оси", "Уилкинсон и малые степени", "масштабы корней"]


def axis_cases(count):
    """Кратные и близкие корни у мнимой оси. Корни — двоичные дроби, коэффициенты точны в
    double-double, поэтому эталон известен без счёта (R-5.4-11)."""
    rnd, out = random.Random(542), []
    while len(out) < 2 * count:
        roots = []
        for _ in range(rnd.randint(1, 2)):           # кратные пары у оси
            e = F(rnd.choice([-1, 1]), 2 ** rnd.randint(4, 14)) * rnd.choice([0, 1, 1, 1, 1, 1])
            w, m = F(rnd.randint(1, 40), 8), rnd.randint(1, 5)
            roots += [((-e, w), m), ((-e, -w), m)]
            if e and rnd.random() < 0.3:             # зеркальная пара по другую сторону
                roots += [((e, w), m), ((e, -w), m)]
        for _ in range(rnd.randint(0, 3)):
            sign = 1 if rnd.random() < 0.2 else -1
            roots.append(((sign * F(rnd.randint(1, 40), 8), F(0)), rnd.randint(1, 2)))
        known = Counter()
        for z, m in roots:
            known[z] += m
        p = [F(1)]
        for (re, im), m in known.items():
            if im >= 0:
                p = product([p] + [[F(1), -re] if im == 0 else [F(1), -2 * re, re * re + im * im]] * m)
        cases = [Case(f"у оси {len(out) // 2}", p, None, f"кратные у оси, {name}", mode)
                 for mode, name in (("main", "основной"), ("compat", "совместимость"))]
        if len(p) > 13 or cases[0].poly != p:        # не поместился в 106 бит
            continue
        for c in cases:
            c.known = [((re, im), m) for (re, im), m in known.items()]
        out += cases
    return out


def check_axis(rep, case):
    """Сторона оси по каждой записи и счётчики; ровно свои корни в компонентах; непустые круги."""
    w, name = case.window, case.name
    exact = [(mp.mpc(mp.mpf(re.numerator) / re.denominator, mp.mpf(im.numerator) / im.denominator), m)
             for (re, im), m in case.known]
    rep.flag(f"{w}: число корней", len(case.roots) == len(case.poly) - 1, name)
    if case.status != "Ready":
        rep.notes[f"{w}: НетСходимости"] += 1
    ref = type("Known", (), {"z": [z for z, _ in exact], "mult": [m for _, m in exact]})
    union(rep, f"{w}: ровно свои корни в компонентах", case, ref)
    for z, r, _, _, _ in case.roots:
        inside = [x for x in ref.z if abs(x - mp.mpc(z)) <= r * (1 + 1e-9)]
        rep.flag(f"{w}: круг не пуст", bool(inside), (name, z, r))
        if abs(z.real) > r:
            rep.flag(f"{w}: сторона оси", bool(inside) and all((x.real > 0) == (z.real > 0) and x.real != 0
                                                             for x in inside), (name, z, r))
    count = lambda v, side: sum(m for x, m in v if side * x.real > 0)      # noqa: E731
    for side, text in ((-1, "слева"), (1, "справа")):
        mine = sum(1 for z, r, *_ in case.roots if side * z.real > r)
        rep.flag(f"{w}: не больше настоящих {text}", mine <= count(exact, side), (name, mine))
    if case.status == "Ready" and case.mode == "main":
        rep.notes[f"{w}: все корни отнесены к стороне"] += all(abs(z.real) > r for z, r, *_ in case.roots)


def quadratic(rnd):
    if rnd.random() < 0.5:
        return [F(1), F(rnd.randint(1, 50), 10)]
    a, b = F(rnd.randint(0, 30), 10), F(rnd.randint(1, 30), 10)
    return [F(1), 2 * a, a * a + b * b]


def random_pair(cases):
    """Оба режима на одном многочлене: эталон считается один раз."""
    rep = Report()
    if hasattr(cases[0], "known"):
        for case in cases:
            check_axis(rep, case)
        return rep
    roots = oracle(strip(cases[0].poly))
    for case in cases:
        rep.merge(random_one(case, roots))
    return rep


def random_one(case, roots):
    rep = Report()
    if not case.status.startswith("CORE"):
        if case.window.startswith("снятые"):
            check_removed(rep, case, roots)
        elif case.mode == "main":
            check_main(rep, case, roots)
        else:
            check_compat(rep, case, roots)
    else:
        rep.flag(f"{case.window}: отказ {case.status}", False, case.name)
    return rep


def strip(p):
    k = 0
    while k < len(p) - 1 and p[k] == 0:
        k += 1
    return p[k:]


def check_compat(rep, case, roots):
    w = case.window
    rep.flag(f"{w}, совместимость: число корней", len(case.roots) == len(strip(case.poly)) - 1, case.name)
    if case.status == "NotConverged":
        rep.notes[f"{w}, совместимость: НетСходимости"] += 1
    if case.roots:
        coverage(rep, f"{w}, совместимость: покрытие", case, Reference(case, roots, 8 * len(case.poly) * UD))


# ------------------------------------------------------------------ фикстуры
def load(path):
    from fixtures_check import vals
    fx = json.loads(path.read_text(encoding="utf-8"))
    quirk = {(r["window"], r["quantity"]): r["quirk"] for r in fx["values"]}
    return fx, vals(fx), quirk


def column(v, window, quantity, prefix=""):
    """Значения по номерам; prefix — «k,» для годографа."""
    d = v.get((window, quantity), {})
    keys = [k for k in d if k.startswith(prefix) and "," not in k[len(prefix):]]
    return [d[k] for k in sorted(keys, key=lambda k: int(k[len(prefix):]))]


def places(v, window, name="", prefix=""):
    re, im = column(v, window, name + "re", prefix), column(v, window, name + "im", prefix)
    return [mp.mpc(mp.mpf(a.numerator) / a.denominator, mp.mpf(b.numerator) / b.denominator)
            for a, b in zip(re, im)]


def fixture_cases(path):
    """Все многочлены варианта: [(Case, корни Delphi, σ пары, вид)]."""
    from fixtures_check import build_model, dec
    mp.dps = 40
    fx, v, quirk = load(path)
    name, jobs = path.stem, []

    def put(window, poly, delphi, major=None, mode="main", label=None, entry=0.0):
        poly = strip(poly)
        major = major[len(major) - len(poly):] if major else None
        jobs.append((Case(label or name, poly, major, window, mode), delphi, entry))

    d = column(v, "scheme", "P1584")
    if d and any(d):
        for window, mode in (("roots", "main"), ("roots11", "compat")):
            if (window, "re") in v:
                put(window, d, places(v, window), mode=mode)
    for half in ("cden", "cnum", "oden", "onum"):
        c = column(v, "roottab", f"{half}.c")
        if c and any(c) and (("roottab", f"{half}.re") in v or len(strip(c)) == 1):
            put("roottab", c, places(v, "roottab", f"{half}."), label=f"{name} {half}")
    model = {k: fx["input"][k] for k in fx["input"]}
    letters = {}
    if "B" in model.get("letters", {}):
        letters["B"] = dec(model["letters"]["B"])
    if "B" in model.get("grid", {}):
        letters["B"] = dec(model["grid"]["B"][0])
    for k, a in v.get(("god", "A"), {}).items():
        m = build_model(model, letters=dict(letters, A=a), pade=True)
        if m and any(m["P1584"]):
            put("god", m["P1584"], places(v, "god", prefix=f"{k},"), m["M1584"],
                label=f"{name} A[{k}]", entry=16 * (U + UE))
    return jobs, quirk, {k: v[("rootq", k)]["-"] for k in ("stable", "eta", "mu", "psi") if ("rootq", k) in v}


def indices(values):
    """RootQuality: η, μ и ψ по корням (порог Re = −10⁻¹⁰)."""
    top = max(z.real for z in values)
    mu = max((abs(z.imag / z.real) for z in values if z.real < -1e-10), default=0.0)
    psi = 1 - math.exp(-2 * math.pi / mu) if mu > 1e-12 and 2 * math.pi / mu < 1e4 else 0.0
    return int(top < -1e-10), -top, mu, psi


def check_rootq(rep, case, roots, want):
    ref = Reference(case, roots, 8 * len(case.poly) * (UD + UE))
    t = {i: float(ref.groups[g][1]) for i, g in enumerate(match([r[0] for r in case.roots], ref.groups))}
    z = [r[0] for r in case.roots]
    if any(abs(x.real + 1e-10) <= t[i] for i, x in enumerate(z)):
        rep.notes["rootq: корень у порога −10⁻¹⁰ (ПД-23)"] += 1
        return
    stable, eta, mu, psi = indices(z)
    rep.flag("rootq: stable", stable == want["stable"], case.name)
    top = max(range(len(z)), key=lambda i: z[i].real)
    if stable and "eta" in want:
        rep.add("rootq: η", abs(eta - float(want["eta"])), t[top] + 4 * U * abs(eta), case.name)
    tmu = max((abs(x.imag / x.real) * ((t[i] / abs(x.imag) if x.imag else 0) + t[i] / abs(x.real))
               for i, x in enumerate(z) if x.real < -1e-10), default=0.0) + 4 * U * mu
    if "mu" in want:
        rep.add("rootq: μ", abs(mu - float(want["mu"])), tmu, case.name)
    if "psi" in want:
        slope = 2 * math.pi / mu**2 * math.exp(-2 * math.pi / mu) if mu > 1e-12 else 0.0
        rep.add("rootq: ψ", abs(psi - float(want["psi"])), slope * tmu + 4 * U * psi, case.name)


def fixture_one(args):
    path, exe = args
    rep = Report()
    jobs, quirk, rootq = fixture_cases(Path(path))
    if not jobs:
        return rep
    solve([j[0] for j in jobs], exe)
    for case, delphi, entry in jobs:
        w = case.window
        if case.status.startswith("CORE"):
            rep.flag(f"{w}: отказ {case.status}", False, case.name)
            continue
        roots = oracle(case.poly) if len(case.poly) > 1 else []
        if not roots:
            rep.flag(f"{w}: число корней", not case.roots and not delphi, case.name)
            continue
        if case.mode == "main":
            check_main(rep, case, roots)
        else:
            check_compat(rep, case, roots)
        mark = quirk.get((w, "re"))
        if mark and w != "god" and "D₀" in mark:
            rep.notes[f"{w}: пометка {mark}"] += 1
            continue
        sigma = entry + 8 * len(case.poly) * (UD + UE)
        kind = f"{w}: против Delphi"
        for _, c, t, mu, a, b, mine, theirs in check_delphi(rep, case, roots, delphi, sigma, kind):
            if mu == 1 and abs(a - b) <= t:
                rep.add(kind, abs(a - b), t, (case.name, mp.nstr(c, 17)))
            elif case.mode == "main":
                ok = all(abs(x - c) <= t for x in mine + theirs)
                rep.flag(kind + ", группы" if mu > 1 else kind, ok, (case.name, mp.nstr(c, 17), mu))
            else:
                # Бэрстоу: другой ход итераций (Д-Р) — оба набора в границе DISCREPANCIES.md
                bound = mp.mpf(1e-9)**(mp.mpf(1) / mu) * max(1, abs(c))
                kind2 = kind + (", кратные: граница (10⁻⁹)^(1/μ)" if mu > 1 else ", другой ход (Д-Р)")
                far = max(abs(x - c) for x in mine + theirs)
                rep.add(kind2, far, bound, (case.name, mp.nstr(c, 17), mu))
        if w == "roots" and rootq and case.status == "Ready":
            check_rootq(rep, case, roots, rootq)
    return rep


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("set", choices=["random", "axis", "fixtures"])
    ap.add_argument("--exe", default=str(ROOT / "target/release/examples/roots"))
    ap.add_argument("--count", type=int, default=800)
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--only", default="*")
    args = ap.parse_args()
    if args.set == "axis":
        cases, run = axis_cases(max(args.count, 2400)), random_pair
        solve(cases, args.exe)
        jobs = list(zip(cases[::2], cases[1::2]))
    elif args.set == "random":
        cases, run = random_cases(args.count) + removed_cases(args.count // 2), random_pair
        solve(cases, args.exe)
        jobs = list(zip(cases[::2], cases[1::2]))
    else:
        files = sorted((ROOT / "fixtures/delphi").glob(args.only + ".json"))
        jobs, run = [(str(p), args.exe) for p in files], fixture_one
    rep = Report()
    with ProcessPoolExecutor(args.jobs) as pool:
        for r in pool.map(run, jobs, chunksize=1):
            rep.merge(r)
    print("| Проверка | Число | Худшее отношение к допуску |\n|---|---|---|")
    for k in sorted(rep.count):
        print(f"| {k} | {rep.count[k]} | {rep.worst[k]:.3g} |")
    for k in sorted(rep.notes):
        print(f"{k}: {rep.notes[k]}")
    for b in rep.bad[:60]:
        print("НЕ ПРОШЛО:", *b)
    print(f"Не прошло: {len(rep.bad)} из {sum(rep.count.values())}")
    return 1 if rep.bad or not rep.count else 0


if __name__ == "__main__":
    sys.exit(main())
