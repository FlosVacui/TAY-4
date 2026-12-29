"""Сверка `tay4_core::freq` с независимым счётом и с Delphi (пары А, Б и В).

Модель системы — точные дроби `tools/fixtures_check.py`, написанные отдельно от
ядра. Проверяется:

* точки: U, V, ωV, |M|, L — прямая подстановка в mpmath (60 знаков);
* фаза без приведения по модулю 360° (ПД-11): сумма углов по корням mpmath, а у
  сумм с разными задержками — `python -m oracle freq` со строгим шагом;
* фаза по корням `core::roots` и продолжением — одно число до бита (М-E-005);
* полнота поиска. Рациональный канал: срезы и пересечения оси Re — вещественные
  корни точных многочленов от ω², их число даёт последовательность Штурма.
  Остальные: 60 000 узлов по lg ω в numpy, у каждой смены знака должна стоять
  найденная частота;
* скопления: слабо затухающие пары около одной частоты с разносом до 10⁻⁷, те
  же точные корни;
* таблица, запасы, максимум и полоса — выбор первого события по правилам
  М-E-011, М-K-101…103 из полного списка, найденного здесь;
* оракул `margins` и `freq` с ключом `sp`: сценарии, CORE и каждый десятый
  вариант; вход оракула — десятичный текст, поэтому в допуске есть u·S_p;
* пара Б: окна `lah`, `lah11`, `nyq`, `ach`, `freqq`, `freqqa`, `frqtab` против
  `fixtures/delphi`. Известные отличия Delphi — `fixtures/DISCREPANCIES.md`.

    python crates/control/scripts/freq_check.py [--random N] [--clusters N] [--seed S] [--part K/N] [--ids R005,…]

Код 0 — сверх допуска ничего нет.
"""
import argparse
import json
import math
import os
import random
import struct
import subprocess
import sys
from fractions import Fraction as F
from multiprocessing import Pool
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path[:0] = [str(ROOT), str(ROOT / "tools"), str(Path(__file__).parent)]

import mpmath as mp  # noqa: E402
import numpy as np  # noqa: E402

import fixtures_check as fc  # noqa: E402
import scheme_check as sc  # noqa: E402
from oracle import poly as P  # noqa: E402
from oracle.cli import run as oracle_run  # noqa: E402

U, UD, UE = 2.0**-53, 2.0**-104, 2.0**-64
RHO = U + UE
LO, HI = F(1, 10**4), F(10**4)
f64 = sc.f64
q2m = sc.q2m


class System:
    """Канал: слагаемые (многочлен, τ) числителя и знаменателя, точные дроби."""

    def __init__(self, model, kind, opening, pade):
        g = {}
        for k in "WRHG":
            if pade:
                n, d = model["padded"][k]
                g["n" + k], g["d" + k], g[k] = n, d, F(0)
            else:
                t = model["links"][k]
                g["n" + k], g["d" + k], g[k] = t["num"], t["den"], F(t["tau"])
        self.factors = g

        def term(names, tau):
            return P.prod([list(g[x]) for x in names]), tau, names
        t0 = term(("dH", "dW", "dR", "dG"), F(0))
        tg = term(("dH", "dW", "nR", "nG"), g["G"])
        th = term(("dG", "nR", "nW", "nH"), g["W"] + g["H"])
        tf = term(("dG", "nR", "nW", "dH"), g["W"])
        if kind == "phi":
            num, den = [tf], [t0, tg, th]
        elif opening == 1:
            num, den = [th], [t0, tg]
        else:
            num, den = [th, tg], [t0]
        self.num = [t for t in num if not P.is_zero(t[0])]
        self.den = [t for t in den if not P.is_zero(t[0])]
        self.order = model["order"]
        self.kind = kind
        self.rational = None
        one = lambda s: len({t for _, t, _ in s}) == 1  # noqa: E731
        if self.num and one(self.num) and one(self.den):
            add = lambda s: P.trim([sum(c) for c in zip(*self.pad([p for p, _, _ in s]))])  # noqa: E731
            n, d = add(self.num), add(self.den)
            if not P.is_zero(n) and not P.is_zero(d):
                c = gcd(n, d)
                n, d = P.exact_div(n, c), P.exact_div(d, c)
                self.rational = (n, d, self.num[0][1] - self.den[0][1])
        # точный счёт пересечений степени около 60 идёт минутами: такие каналы
        # проверяет сетка, а фазу — корни
        self.exact = self.rational and P.deg(self.rational[0]) + P.deg(self.rational[1]) <= 36
        self._roots = None

    @staticmethod
    def pad(polys):
        n = max(map(len, polys))
        return [[F(0)] * (n - len(p)) + list(p) for p in polys]

    def side(self, terms, w):
        """Значение суммы и Σ B: мажоранта по сомножителям (таблица 5.1)."""
        z, b = mp.mpc(0), mp.mpf(0)
        for _, tau, names in terms:
            t, k = mp.exp(mp.mpc(0, -w * q2m(tau))), mp.mpf(1)
            for x in names:
                v, m = sc.horner(self.factors[x], w)
                t, k = t * v, k * m
            z, b = z + t, b + k
        return z, b

    def value(self, w):
        (n, bn), (d, bd) = self.side(self.num, w), self.side(self.den, w)
        if d == 0:
            return None, mp.inf
        return n / d, (bn / abs(n) if n else mp.mpf(0)) + bd / abs(d)

    def roots(self):
        if self._roots is None:
            self._roots = [fraction_roots(p) for p in self.rational[:2]]
        return self._roots

    def start(self):
        """Предел фазы в [−180; 180) и опора панели, градусы. М-E-005, М-E-011."""
        (qn, cn), (qd, cd) = self.origin(self.num), self.origin(self.den)
        q, minus = qn - qd, (cn < 0) != (cd < 0)
        raw = 90 * q + (180 if minus else 0)
        return (raw + 180) % 360 - 180, 90 * q - (180 if minus else 0)

    @staticmethod
    def origin(terms):
        for k in range(80):
            c = F(0)
            for p, tau, _ in terms:
                a = list(reversed(p))
                c += sum(a[i] * (-tau)**(k - i) / math.factorial(k - i)
                         for i in range(min(k + 1, len(a))))
            if c != 0:
                return k, c
        raise ValueError("нуль высокого порядка в начале координат")

    def phase(self, w):
        """Развёрнутая фаза рационального канала, рад: сумма непрерывных углов."""
        total = mp.radians(self.start()[0]) - w * q2m(self.rational[2])
        for roots, sign in zip(self.roots(), (1, -1)):
            for r, m in roots:
                if r == 0:
                    continue
                if r.real == 0:
                    turn = mp.pi if r.imag > 0 and w > r.imag else mp.mpf(0)
                else:
                    turn = mp.arg((mp.mpc(0, w) - r) / (-r))
                    # приращение от 0 до ω: вектор не пересекает своей оси
                    raw = mp.atan2(-r.real * w, r.real**2 + r.imag * (r.imag - w))
                    assert abs(mp.expj(turn - raw) - 1) < mp.mpf(10)**-20
                    turn = raw
                total += sign * m * turn
        return total


def gcd(a, b):
    """НОД в целых числах: дроби `oracle.poly` на степени 40 идут минутами."""
    a, b = primitive(P.trim(a)), primitive(P.trim(b))
    if len(a) < len(b):
        a, b = b, a
    while b != [0]:
        a, b = b, remainder(a, b) if len(b) > 1 else [0]
    return [F(c) for c in a]


def squarefree(p):
    """Множители без кратных корней и их кратности (Юн)."""
    f = [F(c) for c in primitive(P.trim(p))]
    c = gcd(f, P.deriv(f))
    w, out, k = P.exact_div(f, c), [], 1
    while P.deg(w) > 0:
        y = gcd(w, c)
        z = P.exact_div(w, y)
        if P.deg(z) > 0:
            out.append((z, k))
        w, c, k = y, P.exact_div(c, y), k + 1
    return out


def fraction_roots(p):
    """Корни точного многочлена с кратностями; на оси — ровно Re = 0."""
    p, out = P.trim(p), []
    if P.deg(p) <= 0:
        return out
    for f, m in squarefree(p):
        for r in mp.polyroots([q2m(c) for c in f], maxsteps=400, extraprec=600):
            r = mp.mpc(r)
            if abs(r.real) < abs(r) * mp.mpf(10)**-45:
                r = mp.mpc(0, r.imag)
            out.append((r, m))
    return out


def primitive(p):
    """Тот же многочлен с целыми взаимно простыми коэффициентами, знак прежний."""
    k = math.lcm(*(F(c).denominator for c in p))
    a = [int(c * k) for c in p]
    g = math.gcd(*a) or 1
    return [c // g for c in a]


def remainder(a, b):
    """Остаток a mod b в целых числах с точностью до положительного множителя."""
    a = list(a)
    while len(a) >= len(b):
        q, lead = a[0], abs(b[0])
        s = q if b[0] > 0 else -q
        a = [x * lead - s * (b[i] if i < len(b) else 0) for i, x in enumerate(a)][1:]
    while len(a) > 1 and a[0] == 0:
        a = a[1:]
    return primitive(a)


def value_sign(p, x):
    """Знак p(x) в дроби x = n/d: целые числа."""
    n, d, s, k = x.numerator, x.denominator, 0, 1
    for c in p:
        s = s * n + c * k
        k *= d
    return (s > 0) - (s < 0)


def sturm_roots(p, lo, hi):
    """Вещественные корни точного многочлена на [lo; hi]: (значение, кратность)."""
    out = []
    if P.deg(p) <= 0:
        return out
    for f, m in squarefree(p):
        seq = [primitive(f), primitive(P.deriv(f))]
        while len(seq[-1]) > 1:
            r = [-c for c in remainder(seq[-2], seq[-1])]
            if r == [0]:
                break
            seq.append(r)

        def changes(x):
            s = [v for v in (value_sign(q, x) for q in seq) if v]
            return sum(a != b for a, b in zip(s, s[1:]))
        stack = [(lo, hi, changes(lo), changes(hi))]
        if P.evalp(f, lo) == 0:
            out.append((q2m(lo), m))
        while stack:
            a, b, ca, cb = stack.pop()
            n = ca - cb
            if n == 0:
                continue
            if n == 1:
                sb = P.evalp(f, b)
                if sb == 0:
                    out.append((q2m(b), m))
                    continue
                for _ in range(12):
                    c = short(a, b)
                    v = P.evalp(f, c)
                    if v == 0:
                        a = b = c
                        break
                    a, b = (a, c) if (v > 0) == (sb > 0) else (c, b)
                # у скопления многочлен степени 14 теряет до 110 цифр
                with mp.workdps(250):
                    g = [q2m(c) for c in f]
                    x, y = q2m(a), q2m(b)
                    if x != y:
                        x = bisect(lambda t: mp.polyval(g, t), x, y)
                out.append((x, m))
                continue
            c = short(a, b)
            cc = changes(c)
            stack += [(a, c, ca, cc), (c, b, cc, cb)]
    return sorted(out)


def short(a, b):
    """Середина [a; b], дробь с коротким знаменателем: иначе бисекция раздувает
    числа. Корни скопления ближе 10⁻⁹, поэтому знаменатель растёт с делением."""
    x = (a + b) / 2
    if x <= F(1, 10**5):
        return F(round(x * 10**30), 10**30)
    return x.limit_denominator(max(10**9, int(100 / (b - a))))


def bisect(f, a, b):
    """Корень со сменой знака: бисекция, затем секущие. Если секущие не сошлись
    (рядом другой корень), бисекция продолжается."""
    fa = f(a)
    for _ in range(4):
        for _ in range(40):
            c = (a + b) / 2
            v = f(c)
            if v == 0:
                return c
            if (v > 0) == (fa > 0):
                a = c
            else:
                b = c
        x, y = a, b
        fx, fy = f(x), f(y)
        for _ in range(12):
            if fx == fy:
                break
            z = y - fy * (y - x) / (fy - fx)
            if not a <= z <= b:
                break
            x, fx, y, fy = y, fy, z, f(z)
            if abs(y - x) <= abs(y) * mp.mpf(10)**-40:
                return y
    return (a + b) / 2


def slopes(s, w):
    """d ln|W|/dω и dφ/dω: центральная разность, 60 знаков."""
    h = w * mp.mpf(10)**-20
    a, b = s.value(w - h)[0], s.value(w + h)[0]
    d = mp.log(b / a) / (2 * h)
    return abs(d.real), abs(d.imag)


class Check(sc.Tally):
    def near(self, kind, got, want, tolerance, what):
        self.add(kind, abs(got - want), max(tolerance, mp.mpf(10)**-300), what)

    def same(self, kind, got, want, what):
        self.add(kind, 0 if got == want else 1, 0, f"{what}: {got} ≠ {want}")


def relative(s, kappa):
    """Относительная ошибка |W| и абсолютная ошибка угла: c_n·u_d·κ_c."""
    return 8 * (s.order + 1) * UD * kappa


def check_points(t, s, got, what):
    several = s.rational is None
    phases = {}
    if several:
        phases = oracle_phases(s, [f64(p["w"]) for p in got["points"]][::7])
    for p in got["points"]:
        w = mp.mpf(f64(p["w"]))
        z, kappa = s.value(w)
        here = f"{what} ω={mp.nstr(w, 6)}"
        if p["code"] != 0:
            # код ставится, если нуль или полюс ближе 2⁻⁴⁸·ω
            near = kappa > 2.0**44 or z == 0
            t.same("коды точек", near, True, here)
            continue
        e, a = relative(s, kappa), abs(z)
        t.near("А: U, V", f64(p["u"]), z.real, 4 * U * abs(z.real) + e * a, here)
        t.near("А: U, V", f64(p["v"]), z.imag, 4 * U * abs(z.imag) + e * a, here)
        t.near("А: Попов", f64(p["wv"]), w * z.imag, 4 * U * abs(w * z.imag) + e * a * w, here)
        t.near("А: |M|", f64(p["a"]), a, 4 * U * a + e * a, here)
        level = 20 * mp.log10(a)
        t.near("А: L", f64(p["l"]), level, 4 * U * abs(level) + 8.686 * (4 * U + e), here)
        if several:
            phi = phases.get(f64(p["w"]))
            if phi is None:
                continue
        else:
            phi = s.phase(w)
        bound = 180 / mp.pi * (4 * U * abs(phi) + e)
        t.near("А: φ без приведения", f64(p["phi"]), mp.degrees(phi), bound, here)
        t.same("признаки достоверности", p["sure"], True, here)


def oracle_phases(s, omegas):
    """Развёрнутая фаза канала с разными задержками — оракул 1.5."""
    r = oracle_run("freq", {"scheme": s.scheme, "channel": s.channel, "dps": 30,
                            "omega": [str(F(w)) for w in omegas]})
    start, panel = s.start()
    out = {}
    for w, p in zip(omegas, r["points"], strict=True):
        if p.get("phi_deg") is not None:
            # опора оракула — как у панели
            out[w] = mp.radians(fc.num(p["phi_deg"]) + start - panel)
    return out


def merge(events):
    out = []
    for w, m in sorted(events):
        if out and abs(out[-1][0] - w) < w * mp.mpf(10)**-25:
            out[-1] = (w, out[-1][1] + m)
        else:
            out.append((w, m))
    return out


def rational_events(s):
    """Полные списки: срезы с направлением, пересечения оси Re, стационарные
    точки |W|², падения уровня A₀/√2."""
    n, d, tau = s.rational
    n2, d2 = P.mag2_u(n), P.mag2_u(d)
    lo, hi = LO**2, HI**2
    root = lambda p, a=lo: [(mp.sqrt(u), m) for u, m in sturm_roots(p, a, hi)]  # noqa: E731
    cut = P.sub(n2, d2)
    ev = {"cut": None if P.is_zero(cut) else root(cut)}
    if tau == 0:
        im = P.cross_im_u(n, d)
        ev["axis"] = None if P.is_zero(im) else root(im, F(1, 10**8))
    crit = P.sub(P.mul(P.deriv(n2), d2), P.mul(n2, P.deriv(d2)))
    tiny = F(1, 10**24)
    ev["peak"] = [] if P.is_zero(crit) else root(crit, tiny)
    if n[-1] != 0 and d[-1] != 0:
        band = P.sub(P.scale(n2, 2 * d[-1]**2), P.scale(d2, n[-1]**2))
        ev["band"] = root(band, tiny)
    return ev


def grid_events(s):
    """Смены знака на густой сетке: ничего из этого поиск не должен потерять."""
    x = np.linspace(-4, 4, 60_001)
    w = 10**x
    p = 1j * w

    def total(terms):
        z = np.zeros_like(p)
        for c, tau, _ in terms:
            z = z + np.polyval([float(a) for a in c], p) * np.exp(-p * float(tau))
        return z
    with np.errstate(all="ignore"):
        v = total(s.num) / total(s.den)
        if s.rational is None and not np.all(np.isfinite(v)):
            return {}
        cut = np.abs(v) - 1

        def brackets(y, ok):
            i = np.nonzero((np.sign(y[:-1]) * np.sign(y[1:]) < 0) & ok[:-1] & ok[1:])[0]
            return [(w[k], w[k + 1], y[k] > 0) for k in i]
        safe = np.abs(cut) > 1e-9
        tau = max([float(t) for _, t, _ in s.num + s.den])
        slow = w * tau * math.log(10) * (x[1] - x[0]) < 0.3
        return {"cut": brackets(cut, safe),
                "axis": brackets(v.imag / np.abs(v), slow & (np.abs(v.imag) > 1e-9 * np.abs(v)))}


def tolerance_omega(s, w, slope):
    """T(ω): таблица 5.1, пара А."""
    _, kappa = s.value(w)
    return 6 * U * w + 2 * U * math.log(10) * abs(mp.log10(w)) * w \
        + (4 * U + relative(s, kappa)) / slope


def match(t, kind, s, got, want, which, what):
    """Списки частот совпадают по числу и значениям."""
    if len(got) != len(want):
        t.same(kind + ": число", [mp.nstr(mp.mpf(g), 9) for g in got],
               [mp.nstr(w, 9) for w, _ in want], what)
        return
    t.same(kind + ": число", len(got), len(want), what)
    for g, (w, m) in zip(got, want):
        if m > 1:
            # кратный корень: частота известна хуже, ПД-22
            t.near(kind + ": касания", g, w, w * 1e-12, what)
            continue
        slope = slopes(s, w)[which]
        t.near(kind, g, w, tolerance_omega(s, w, slope), f"{what} ω={mp.nstr(w, 8)}")


def found(o):
    return o["found"].get("at") if o else None


def stuck(t, s, got):
    """Путь фазы остановлен там, где значение ниже ошибки счёта: дальше фазы и
    частот нет по праву."""
    if not got["gap"] or s.rational is None:
        return False
    a = mp.mpf(f64(got["gap"][0][0]))
    if max(relative(s, s.value(a * (1 + k * mp.mpf(10)**-7))[1]) for k in range(9)) < 1e-10:
        return False
    kind = "путь фазы остановлен: значение ниже ошибки счёта"
    t.rows[kind] = (t.rows.get(kind, (0, 0))[0] + 1, 0.0)
    return True


def hidden(t, s, gaps, what):
    """Участки, где поиск вправе не ответить: у раскрытой суммы скопление теряет
    столько цифр, что ошибка счёта больше 10⁻¹⁰ значения. Остальные — отказ."""
    out = []
    for g in gaps:
        a, b = mp.mpf(f64(g[0])), mp.mpf(f64(g[1]))
        if relative(s, s.value((a + b) / 2)[1]) > 1e-10 and b - a < a * 1e-6:
            out.append((a, b))
    kind = "неразрешённый участок: значение ниже ошибки счёта"
    n = t.rows.get(kind, (0, 0))[0]
    if out:
        t.rows[kind] = (n + len(out), 0.0)
    t.same("поиск без неразрешённых участков", len(gaps) - len(out), 0, f"{what} {gaps}")
    return out


def check_roots(t, s, got, what):
    """М-E-005 на корнях ядра: та же фаза, что у продолжения, до бита. Отказ
    верен, если рядом с осью стоит корень или группа близких корней."""
    if got["roots"] is None or s.rational is None:
        return
    if got["roots"]:
        for p in got["points"]:
            t.same("фаза по корням и продолжением", p["phi_roots"], p["phi"], f"{what} ω={f64(p['w'])}")
        return
    roots = [(r, m) for side in s.roots() for r, m in side if r != 0]
    near = any(abs(r.real) < abs(r) * mp.mpf(10)**-12 for r, _ in roots)
    several = lambda r: sum(m for q, m in roots if abs(q - r) < abs(r) * 0.3)  # noqa: E731
    t.same("отказ пути по корням объясним", near or any(several(r) > 1 for r, _ in roots), True, what)


def check_events(t, s, got, what):
    cuts = [found(c) for c in got["cuts"] if found(c)]
    omegas = [f64(c["w"]) for c in cuts]
    for part in [*got["cuts"], got["axis"], *got["table"].values(), *got["panel"].values()]:
        # бюджет 50 000 подшагов кончается только у сумм, где задержка до
        # начала участка сделала больше тысячи оборотов (нейтральная цепочка)
        lag = max(abs(float(a[1] - b[1])) for q in (s.num, s.den) for a in q for b in q)
        spent = [g for g in part["gaps"] if g[2] == "Unresolved" and f64(g[0]) * lag > 6283]
        kind = "неполный поиск: бюджет, оборотов задержки больше 1000"
        n = t.rows.get(kind, (0, 0))[0]
        t.rows[kind] = (n + len(spent), 0.0)
        hidden(t, s, [g for g in part["gaps"] if g not in spent], what)
    # полюсы и нули на оси: в них оси пересекаются, но события нет
    on_axis = [f64(a[0]) for a in got["axis_points"]]
    regular = lambda w: all(abs(w - a) > 1e-9 * a for a in on_axis)  # noqa: E731
    axis = [(f64(w), f64(v), touch) for w, v, touch in got["axis"]["points"]]
    if not s.exact:
        grid = grid_events(s)
        for a, b, _ in grid.get("cut", []):
            t.same("полнота: срез на сетке найден", any(a <= w <= b for w in omegas), True,
                   f"{what} [{a:.6g}; {b:.6g}]")
        for a, b, _ in grid.get("axis", []):
            if b < 1e3:
                hit = any(a <= w <= b for w, _, _ in axis) or any(a <= w <= b for w in on_axis)
                t.same("полнота: ось Re на сетке найдена", hit, True, f"{what} [{a:.6g}; {b:.6g}]")
        # каждая найденная частота — корень
        for w in omegas:
            z, kappa = s.value(mp.mpf(w))
            slope, _ = slopes(s, mp.mpf(w))
            bound = 4 * U + relative(s, kappa) + slope * tolerance_omega(s, w, slope)
            t.near("А: невязка среза", abs(z), 1, bound, f"{what} ω={w:.8g}")
        for w, v, _ in axis:
            if w in on_axis:
                continue
            z, kappa = s.value(mp.mpf(w))
            slope = slopes(s, mp.mpf(w))[1]
            bound = abs(z) * (4 * U + relative(s, kappa) + slope * tolerance_omega(s, w, slope))
            t.near("А: невязка оси Re", z.imag, 0, bound, f"{what} ω={w:.8g}")
        events = None
    else:
        events = rational_events(s)
        if events["cut"] is None:
            t.same("совпадение на интервале", "interval" in got["cuts"][0]["found"], True, what)
        else:
            blind = [g for c in got["cuts"] for g in hidden(t, s, c["gaps"], what)]
            want = [e for e in merge(events["cut"]) if not any(a <= e[0] <= b for a, b in blind)]
            match(t, "А: срезы", s, omegas, want, 0, what)
            for c, (w, m) in zip(cuts, want):
                t.same("касание среза", c["touch"], m % 2 == 0, f"{what} {mp.nstr(w, 8)}")
        if "axis" in events:
            if events["axis"] is None:
                t.same("совпадение на интервале", got["axis"]["coincidence"], True, what)
            else:
                blind = hidden(t, s, got["axis"]["gaps"], what) if s.rational else []
                want = [e for e in merge(events["axis"]) if regular(e[0]) and e[0] < 1000
                        and not any(a <= e[0] <= b for a, b in blind)]
                mine = [w for w, _, _ in axis if regular(w)]
                match(t, "А: ось Re", s, mine, want, 1, what)
    check_choice(t, s, got, cuts, axis, what)
    if events:
        check_peak(t, s, got, events, what)


def check_choice(t, s, got, cuts, axis, what):
    """Таблица и панель выбирают первое событие полного списка. М-E-011."""
    start, panel = s.start()
    t.same("опоры фазы", (got["start"], got["shift"]), (start, panel - start), what)
    table = [c for c in cuts if 0.01 <= f64(c["w"]) <= 100]
    mine = found(got["table"]["cut"])
    t.same("таблица: первый срез", mine and mine["w"], table[0]["w"] if table else None, what)
    falling = None
    for c in cuts:
        w = mp.mpf(f64(c["w"]))
        if not c["touch"] and abs(s.value(w * (1 + mp.mpf(10)**-20))[0]) < abs(s.value(w)[0]):
            falling = c["w"]
            break
    mine = found(got["panel"]["cut"])
    if not (mine and f64(mine["w"]) == 1e-4):
        same(t, s, "панель: нисходящий срез", mine and f64(mine["w"]), falling and f64(falling), what, 0)
    if s.rational is None or got["axis"]["coincidence"]:
        return
    left = {180.0: None, -180.0: None}
    first = None
    for w, v, touch in axis:
        if v >= 0:
            continue
        turn = float(mp.nint(mp.degrees(s.phase(mp.mpf(w)))))
        t.same("отрицательная полуось — нечётный уровень", turn % 360, 180.0, f"{what} {w}")
        if 0.01 <= w <= 100 and turn in left and left[turn] is None:
            left[turn] = w
        if first is None and not touch:
            first = (w, turn)
    for key, turn in (("plus", 180.0), ("minus", -180.0)):
        mine = found(got["table"][key])
        same(t, s, "таблица: уровень ±180°", mine and f64(mine["w"]), left[turn], f"{what} {turn}")
        if mine:
            check_level(t, s, mine, what)
    mine = found(got["panel"]["critical"])
    if first or (mine and f64(mine["w"]) < 1e3):
        same(t, s, "панель: ω₁₈₀", mine and f64(mine["w"]), first and first[0], what)
        if mine and first:
            t.same("панель: номер уровня", mine["turn"], first[1] + panel - start, what)
            check_level(t, s, mine, what)
    for c in cuts[:3]:
        w = mp.mpf(f64(c["w"]))
        _, kappa = s.value(w)
        phi = s.phase(w)
        t.near("А: φ(ω_c)", f64(c["phi"]), mp.degrees(phi),
               180 / mp.pi * (4 * U * abs(phi) + relative(s, kappa)), what)


def same(t, s, kind, a, b, what, which=1):
    """Одна и та же частота, найденная двумя обходами: до двух ulp или до
    удвоенного допуска, если значение у корня теряет цифры."""
    ok = a == b or (a and b and abs(a - b) <= 4 * U * b) or (
        a and b and abs(a - b) <= 2 * tolerance_omega(s, b, slopes(s, mp.mpf(b))[which]))
    t.same(kind, bool(ok), True, f"{what}: {a} и {b}")


def check_level(t, s, c, what):
    w = mp.mpf(f64(c["w"]))
    z, kappa = s.value(w)
    level = 20 * mp.log10(abs(z))
    t.near("А: L(ω₁₈₀)", f64(c["L"]), level,
           4 * U * abs(level) + 8.686 * (4 * U + relative(s, kappa)), what)


def check_peak(t, s, got, events, what):
    n, d, _ = s.rational
    top, band = got["peak"], got["band"]
    if d[-1] == 0:
        t.same("максимум: полюс в нуле", top["found"], {"none": "PoleAtOrigin"}, what)
        return
    poles = [r.imag for r, _ in s.roots()[1] if r.real == 0 and 0 < r.imag <= 10**4]
    if poles:
        t.same("максимум: полюс на оси", top["found"], {"none": "Unbounded"}, what)
        return
    size = lambda w: abs(mp.polyval([q2m(c) for c in n], mp.mpc(0, w))  # noqa: E731
                         / mp.polyval([q2m(c) for c in d], mp.mpc(0, w)))
    best = (mp.mpf(0), size(0))
    for w, _ in [*events["peak"], (mp.mpf(10)**4, 1)]:
        if size(w) > best[1]:
            best = (w, size(w))
    mine = found(top)
    blind = hidden(t, s, top["gaps"], what)
    near = lambda a, b: a * (1 - mp.mpf(10)**-9) <= best[0] <= b * (1 + mp.mpf(10)**-9)  # noqa: E731
    if any(near(a, b) for a, b in blind):
        t.same("максимум в неразрешённом участке", f64(mine["a"]) <= best[1], True, what)
        return
    _, kappa = s.value(best[0]) if best[0] else (0, mp.mpf(4))
    e = 4 * U + relative(s, kappa)
    t.near("А: max|M|", f64(mine["a"]), best[1], e * best[1], what)
    if best[0] == 0 or best[0] == 10**4:
        t.near("А: ω_р", f64(mine["w"]), best[0], 0, what)
    else:
        h = best[0] * mp.mpf(10)**-12
        curve = abs(size(best[0] + h) - 2 * best[1] + size(best[0] - h)) / h**2
        t.near("А: ω_р", f64(mine["w"]), best[0],
               mp.sqrt(2 * e * best[1] / curve) + 4 * U * best[0], what)
    if n[-1] == 0:
        return
    if size(0) < 1e-9:
        t.same("M не определён при A₀ < 10⁻⁹", mine["m"], None, what)
        return
    t.near("А: M", f64(mine["m"]), best[1] / size(0), (2 * e + 4 * U) * best[1] / size(0), what)
    fall = next((w for w, m in merge(events["band"]) if m % 2 == 1
                 and size(w * (1 + mp.mpf(10)**-9)) < size(0) / mp.sqrt(2)), None)
    value = found(band)
    t.same("полоса: наличие", value is not None, fall is not None, what)
    if fall:
        t.near("А: ω_п", f64(value), fall, 2 * tolerance_omega(s, fall, slopes(s, fall)[0]), what)


# --- пара Б: окна Delphi ---------------------------------------------------

def pair_b(s, w, kappa, x, tau=0.0):
    """Относительная ошибка |W| в паре Б: грубая граница S_p, как в
    `tools/fixtures_check.py`."""
    sp = fc.MPAR + s.order * (1 + 2.31 * abs(x)) + w * tau
    return RHO * sp + 8 * (s.order + 1) * (UD + UE) * kappa


def check_delphi(t, v, row, fx, systems):
    values = fc.vals(fx)
    quirk = {(e["window"], e["quantity"]): e.get("quirk") or "" for e in fx["values"]}
    model = fc.build_model(v)
    exact = {k: f64_points(row["exact"][k]) for k in ("open", "phi")}
    pade = {k: f64_points(row["pade"][k]) for k in ("open", "phi")}
    tau = float(sum(F(model["links"][k]["tau"]) for k in "WRHG"))
    grid = {}
    for win, key, points, kind in (("lah", "lah", exact, "open"), ("lah11", "lah", pade, "open"),
                                   ("nyq", "nyq", exact, "open"), ("ach", "ach", exact, "phi")):
        xs = values.get((key, "x"))
        if not xs or points[kind] is None or not values.get((win, "code")):
            continue
        s = systems["pade" if win == "lah11" else "exact"][kind]
        delay = 0.0 if win == "lah11" else tau
        for a, x in xs.items():
            code = values[(win, "code")].get(a, 0)
            w = fc.omega_of(x)
            p = points[kind].get(float(mp.mpf(w)))
            assert p, (win, a)
            if code != 0 or p["code"] != 0:
                grid[win] = grid.get(win, 0) + 1
                continue
            z, kappa = s.value(mp.mpf(w))
            e = pair_b(s, float(mp.mpf(w)), kappa, float(x), delay)
            e += 2 * U * float(mp.mpf(w)) * (sum(slopes(s, mp.mpf(w))) + tau)
            here = f"{v['id']} {win}[{a}]"

            def one(q, mine, bound, shift=0):
                if (win, q) in values and a in values[(win, q)]:
                    t.near(f"Б: {win}.{q}", mine, q2m(values[(win, q)][a]) + shift, bound, here)
            if win in ("lah", "lah11"):
                level = abs(f64(p["l"]))
                one("L", f64(p["l"]), 4 * U * level + 8.686 * (4 * U + e))
                phi = f64(p["phi"])
                bound = 180 / math.pi * (4 * U * abs(math.radians(phi)) + e)
                if win == "lah11":
                    bound += bairstow(values, float(mp.mpf(w)))
                one("phi", phi, bound)
            elif win == "nyq":
                size = abs(z)
                one("re", f64(p["u"]), (4 * U + e) * size)
                one("im", f64(p["v"]), (4 * U + e) * size)
                one("pre", f64(p["u"]), (4 * U + e) * size)
                one("pim", f64(p["wv"]), (4 * U + e) * size * float(mp.mpf(w)))
            else:
                one("A", f64(p["a"]), (4 * U + e) * abs(z))
    for win, n in grid.items():
        t.rows[f"Б: {win}, точки без значения (не сверяются)"] = (
            t.rows.get(f"Б: {win}, точки без значения (не сверяются)", (0, 0))[0] + n, 0.0)
    check_delphi_panel(t, v, row, values, quirk, systems)


def bairstow(values, w):
    """Фаза 1.1 — по корням Бэрстоу: их ошибка около 10⁻¹² (tolerances.md, §6)."""
    total = 0.0
    for q in ("z", "p"):
        re_, im = values.get(("lah11", q + "re"), {}), values.get(("lah11", q + "im"), {})
        for k in re_:
            r = complex(float(re_[k]), float(im[k]))
            total += 2e-11 * max(1.0, abs(r)) / max(abs(complex(0, w) - r), 1e-300)
    return math.degrees(total)


def f64_points(channel):
    if "error" in channel:
        return None
    return {f64(p["w"]): p for p in channel["points"]}


def check_delphi_panel(t, v, row, values, quirk, systems):
    """Панель `freqq` и таблица частот `frqtab`. Помеченные причудой величины не
    эталон: считаются отдельно."""
    skip = 0
    opened, closed = row["exact"]["open"], row["exact"]["phi"]
    if "error" in opened:
        return
    s, phi = systems["exact"]["open"], systems["exact"]["phi"]
    cut, critical = found(opened["panel"]["cut"]), found(opened["panel"]["critical"])
    for win in ("freqq", "freqqa"):
        get = lambda q: values.get((win, q), {}).get("-")  # noqa: B023, E731
        here = f"{v['id']} {win}"

        def frequency(q, mine, slope):
            nonlocal skip
            theirs = get(q)  # noqa: B023
            if theirs is None:
                return
            if quirk.get((win, q)):  # noqa: B023
                skip += 1
                return
            t.same(f"Б: панель, есть {q}", mine is not None, True, here)  # noqa: B023
            if mine is not None:
                w = f64(mine["w"])
                bound = w * (8 * U + 2e-14) + (pair_b(s, w, s.value(mp.mpf(w))[1], 4) + slope[1]) / slope[0]
                t.near(f"Б: панель {q}", w, q2m(theirs), bound, here)  # noqa: B023
        if get("wcut") is not None:
            slope = slopes(s, mp.mpf(f64(cut["w"]))) if cut else (1, 1)
            frequency("wcut", cut, (slope[0], 0))
            if get("pm") is not None and cut and not quirk.get((win, "pm")):
                w = f64(cut["w"])
                bound = math.degrees(slope[1] / slope[0] * (pair_b(s, w, s.value(mp.mpf(w))[1], 4) + 1e-13)
                                     + slope[1] * w * 2e-14 + pair_b(s, w, s.value(mp.mpf(w))[1], 4)) + 1e-12
                t.near("Б: панель γ", 180 + f64(cut["phi"]), q2m(get("pm")), bound, here)
        if get("w180") is not None:
            # уровень −180° Delphi смещён на 10⁻⁹ рад (PhaseLevel)
            slope = slopes(s, mp.mpf(f64(critical["w"]))) if critical else (1, 1)
            frequency("w180", critical, (slope[1], 1.02e-9))
            if get("gm") is not None and critical and not quirk.get((win, "gm")):
                bound = 8.686 * slope[0] / slope[1] * 1.05e-9 + 1e-12
                t.near("Б: панель G_m", -f64(critical["L"]), q2m(get("gm")), bound, here)
        if "error" not in closed and get("A0") is not None:
            skip += sum(bool(quirk.get((win, q))) for q in ("A0", "M", "wres", "wband"))
    # таблица частот: останов регулы фальси по |Y| < 10⁻⁵ или ширине 0,001
    table = opened["table"]
    for q, mine, axis in (("wcut", [table["cut"]], 0), ("wcr", [table["plus"], table["minus"]], 1)):
        for a, theirs in values.get(("frqtab", q), {}).items():
            theirs = float(theirs)
            near = [f64(found(o)["w"]) for o in mine if found(o)]
            ok = any(abs(math.log10(theirs / w)) <= 1.01e-3 for w in near)
            t.same(f"Б: таблица {q}, скобка 0,001 декады", ok, True, f"{v['id']}[{a}] {theirs} {near}")
    n = t.rows.get("Б: величины с пометкой причуды (не сверяются)", (0, 0))[0]
    t.rows["Б: величины с пометкой причуды (не сверяются)"] = (n + skip, 0.0)
    del phi


def check_oracle(t, v, row, fx):
    """Оракул 1.5 на десятичном входе: `margins` и `freq` с точной S_p (ПД-4).
    У ядра вход — f64, поэтому к допуску добавляется u·S_p, у Delphi — (u + u_E)·S_p."""
    model = fc.build_model(v)
    got = row["exact"]["open"]
    if model["order"] > 12 or "error" in got:
        return
    s = System(model, "open", v["openpt"], False)
    if s.rational is None:
        return
    base = {"scheme": fc.oracle_scheme(model, False), "channel": "hx"[v["openpt"] - 1],
            "dps": 25, "sp": True}
    r = oracle_run("margins", base)
    number = lambda x: mp.mpf(fc.num(x))  # noqa: E731

    def nearest(items, w):
        return min(items, key=lambda c: abs(number(c["omega"]) - w), default=None)
    start, panel = s.start()
    for c in (found(c) for c in got["cuts"]):
        o = c and not c["touch"] and nearest(r["crossover"], f64(c["w"]))
        if not o:
            continue
        w, slope = number(o["omega"]), slopes(s, number(o["omega"]))
        bound = tolerance_omega(s, w, slope[0]) + U * number(o["sp_omega"])
        t.near("оракул margins: ω_c", f64(c["w"]), w, bound, v["id"])
        phi, k = number(o["phi_deg"]) + start - panel, s.value(w)[1]
        t.near("оракул margins: φ(ω_c)", f64(c["phi"]), phi,
               180 / mp.pi * (4 * U * abs(mp.radians(phi)) + relative(s, k)
                              + slope[1] * tolerance_omega(s, w, slope[0]))
               + U * number(o["sp_phi_deg"]), v["id"])
    c = found(got["panel"]["critical"])
    o = c and nearest(r["phase_crossover"], f64(c["w"]))
    if o:
        w, slope = number(o["omega"]), slopes(s, number(o["omega"]))
        own = tolerance_omega(s, w, slope[1])
        t.near("оракул margins: ω₁₈₀", f64(c["w"]), w, own + U * number(o["sp_omega"]), v["id"])
        gain, k = number(o["gain_margin_db"]), s.value(w)[1]
        t.near("оракул margins: G_m", -f64(c["L"]), gain,
               4 * U * abs(gain) + 8.686 * (4 * U + relative(s, k) + slope[0] * own)
               + U * number(o["sp_gain_margin_db"]), v["id"])
    # окно `lah` с точной S_p вместо грубой границы
    values = fc.vals(fx)
    xs = list(values.get(("lah", "x"), {}).items())[2::6]
    if not xs:
        return
    mine = f64_points(got)
    points = oracle_run("freq", {**base, "omega": [fc.omega_of(x) for _, x in xs]})["points"]
    for (a, x), o in zip(xs, points, strict=True):
        w = mp.mpf(fc.omega_of(x))
        if values[("lah", "code")][a] != 0 or o.get("L") is None:
            continue
        p, kappa = mine[float(w)], s.value(w)[1]
        e = 8 * (s.order + 1) * (UD + UE) * kappa
        # ω самого узла — ближайшее f64 к 10^x
        shift = U * w * slopes(s, w)[0]
        level = abs(number(o["L"]))
        t.near("Б: lah.L, точная S_p", f64(p["l"]), q2m(values[("lah", "L")][a]),
               4 * U * level + 8.686 * (4 * U + e + shift) + (U + UE) * number(o["sp"]["L"]),
               f"{v['id']} lah[{a}]")


def check(job):
    v, row, known = job
    mp.mp.dps = 60
    t = Check()
    if "error" in row:
        return t
    model = fc.build_model(sc.on_f64(sc.without_cd(v)))
    systems = {}
    for pade in (False, True):
        name = "pade" if pade else "exact"
        systems[name] = {}
        for kind in ("open", "phi"):
            s = System(model, kind, v["openpt"], pade)
            s.scheme = fc.oracle_scheme(model, pade)
            s.channel = "phi" if kind == "phi" else "hx"[v["openpt"] - 1]
            systems[name][kind] = s
            got = row[name][kind]
            what = f"{v['id']} {name} {kind}"
            if "error" in got:
                t.same("MSG-013", (got["error"], s.num), ("MSG-013", []), what)
                continue
            if pade and not model["delay"]:
                continue        # без запаздывания это та же система
            if stuck(t, s, got):
                continue
            check_roots(t, s, got, what)
            check_points(t, s, got, what)
            check_events(t, s, got, what)
    if known and v["id"] not in ("X031", "X032"):
        path = ROOT / f"fixtures/delphi/{v['id']}.json"
        fx = json.loads(path.read_text(encoding="utf-8"))
        check_delphi(t, v, row, fx, systems)
        if v["id"][:2] in ("UC", "CO") or v["id"][-1] == "5":
            check_oracle(t, v, row, fx)
    return t


def cluster_variant(r, i):
    """Скопление слабо затухающих пар около одной частоты, М-E-010: разнос от
    10⁻⁷ до 10⁻², 2–4 полюса, до двух нулей, усиление около уровня пика."""
    s, center = 10**r.uniform(-7, -2), 10**r.uniform(-1.5, 1.5)

    def quads(n):
        out = []
        for _ in range(n):
            w = center * (1 + s * r.uniform(-3, 3))
            out.append((2 * s * 10**r.uniform(-1.7, 0.5) * w, w * w))
        return out
    den = quads(r.randint(2, 4))
    num = quads(r.choice([0, 0, 1, 2]) if len(den) > 2 else 0)

    def size(w):
        a = math.prod(abs(complex(b - w * w, c * w)) for c, b in num)
        return a / math.prod(abs(complex(b - w * w, c * w)) for c, b in den)
    top = max(size(center * (1 + 4 * s * k / 200)) for k in range(-200, 201))
    text = lambda q: "*".join(f"(p^2+{c!r}*p+{b!r})" for c, b in q) or "1"  # noqa: E731
    # половина пар — в W, половина — в H; обратной связи G нет. Степень
    # числителя W ниже степени знаменателя
    link = lambda k: {"type": 21, "params": [],  # noqa: E731
                      "formula": f"{text(num[k::2])}/({text(den[k::2])})"}
    return {"id": f"K{i:04}", "elements": {
        "W": link(0),
        "R": {"type": 1, "params": [f"{10**r.uniform(-0.4, 0.4) / top:.5e}"]},
        "H": link(1),
        "G": {"type": 1, "params": ["0"]},
    }, "letters": {}, "pade": 2, "openpt": 1}


def grid_of(v):
    """Узлы Delphi и свои частоты: f64 от точного 10^x."""
    with mp.workdps(50):
        own = [10**(mp.mpf(k) / 5) for k in range(-15, 16)]
        path = ROOT / f"fixtures/delphi/{v['id']}.json"
        if path.exists():
            values = fc.vals(json.loads(path.read_text(encoding="utf-8")))
            for win in ("lah", "nyq", "ach"):
                own += [mp.mpf(fc.omega_of(x)) for x in values.get((win, "x"), {}).values()]
        return [struct.pack(">d", w).hex() for w in sorted({float(w) for w in own})]


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--random", type=int, default=150)
    ap.add_argument("--clusters", type=int, default=60, help="скоплений корней")
    ap.add_argument("--seed", type=int, default=55)
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--ids", default="")
    ap.add_argument("--part", default="1/1", help="часть набора: номер/число частей")
    ap.add_argument("--exe", default="", help="готовый freq_dump вместо cargo run")
    a = ap.parse_args()
    fixtures = json.loads((ROOT / "fixtures/variants.json").read_text(encoding="utf-8"))["variants"]
    r = random.Random(a.seed)
    variants = fixtures + [sc.random_variant(r, i) for i in range(a.random)]
    variants += [cluster_variant(r, i) for i in range(a.clusters)]
    if a.ids:
        variants = [v for v in variants if v["id"] in a.ids.split(",")]
    part, parts = map(int, a.part.split("/"))
    variants = variants[part - 1::parts]
    for v in variants:
        v["omega"] = grid_of(v)
    out = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "freq_check"
    out.mkdir(parents=True, exist_ok=True)
    source = out / f"variants-{a.seed}-{part}.json"
    source.write_text(json.dumps({"variants": variants}), encoding="utf-8")
    cmd = [str(Path(a.exe).resolve())] if a.exe else ["cargo", "run", "--locked", "--release", "-q", "-j", "4", "-p",
                                 "tay4-control", "--example", "freq_dump", "--"]
    dump = subprocess.run([*cmd, str(source)], cwd=ROOT, check=True, capture_output=True,
                          text=True, encoding="utf-8").stdout
    rows = [json.loads(line) for line in dump.splitlines()]
    known = {v["id"] for v in fixtures}
    t, refused = Check(), {}
    for v, row in zip(variants, rows, strict=True):
        if "error" in row:
            refused.setdefault(row["error"], []).append(v["id"])
    jobs = [(v, row, v["id"] in known) for v, row in zip(variants, rows, strict=True)]
    with Pool(a.jobs) as pool:
        for one in pool.imap(check, jobs, chunksize=2):
            t.merge(one)
    print("| Величина | Число | Худшее отношение к допуску |\n|---|---|---|")
    for kind, (n, worst) in sorted(t.rows.items()):
        print(f"| {kind} | {n} | {worst:.3f} |")
    print("\nОтказы сборки:", {k: (len(i), i[:6]) for k, i in refused.items()})
    for kind, what, ratio in t.bad[:40]:
        print(f"СВЕРХ ДОПУСКА {kind}: {what}, {ratio:.3g}")
    print(f"\nСверх допуска: {len(t.bad)} из {sum(n for n, _ in t.rows.values())}")
    return 1 if t.bad else 0


if __name__ == "__main__":
    sys.exit(main())
