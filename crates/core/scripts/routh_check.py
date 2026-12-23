"""Раус, Гурвиц и узлы сеток против точных дробей, mpmath и оракула.

    cargo build --release --example routh_eval
    python crates/core/scripts/routh_check.py target/release/examples/routh_eval[.exe]

Эталоны (`docs/math/d_routh.md`, раздел 7; `docs/testing/tolerances.md`):
- пара (R₊, R₀) — `oracle.routh` в дробях по тем же f64 (ПД-27: Д-Т);
- определители — `oracle.routh.hurwitz` и свой Барейс в целых: знак точно, модуль —
  одно округление; окно `routh.hurwitz` из `fixtures/delphi` — пара Б на общих
  битах P1584, допуск ПД-1 с S_c = Σ|H_ij|·|adj H_ji|;
- близость к оси — корни mpmath, М-C-019;
- узлы сеток — точные дроби от десятичного текста (Д-Т).
Серии раздела 7 воспроизводятся тем же генератором, их счётчики сверяются.
Ключ `--groups ФАЙЛ` записывает группы корней восьми контрольных входов для
теста `tests/routh_fixtures.rs`. Код 1 — есть расхождение.
"""
import argparse
import json
import random
import struct
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor
from fractions import Fraction as F
from math import factorial
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))
from mpmath import mp, mpc, mpf                      # noqa: E402

from oracle import poly as P                         # noqa: E402
from oracle import routh as R                        # noqa: E402

U, UD, UE = F(1, 2**53), F(1, 2**104), F(1, 2**64)


def bits(x):
    return struct.pack(">d", x).hex()


def unbits(w):
    return struct.unpack(">d", bytes.fromhex(w))[0]


def rounded(p):
    return [float(F(c)) for c in p]


# ------------------------------------------------------------ входы раздела 7

def lag(t):
    return [F(t), F(1)]


def pade(tau, sign, nu=10):
    c = [F(factorial(2 * nu - k), factorial(k) * factorial(nu - k)) * (sign * F(tau)) ** k
         for k in range(nu + 1)]
    return c[::-1]


def pade_system(t, tau_w, tau_h, k):
    """D и мажоранта схемы раздела 7: G = 0, оба слагаемых без сокращений."""
    den = P.prod([lag(x) for x in t] + [pade(tau_w, 1), pade(tau_h, 1)])
    num = P.scale(P.mul(pade(tau_w, -1), pade(tau_h, -1)), F(k))
    size = P.scale(P.mul(pade(tau_w, 1), pade(tau_h, 1)), F(k))
    return P.add(den, num), P.add(den, size)


def order_60():
    """Система порядка 60 из М-B-040, параметры — биты f64."""
    def link(num, den, tau=None):
        n, d = P.prod(num), P.prod(den)
        return (P.mul(n, pade(tau, -1)), P.mul(d, pade(tau, 1))) if tau else (n, d)
    one = [[F(1)]]
    nw, dw = link(one, [lag(0.5)] * 9, 0.8)
    nh, dh = link(one, [lag(0.2)] * 9, 0.3)
    ng, dg = link([[F(0.3)]], [lag(0.1)] * 3, 0.1)
    nr, dr = link([[F(5)]] + [lag(0.3)] * 9, [lag(0.05)] * 9)
    return P.add(P.add(P.prod([dr, dw, dh, dg]), P.prod([nr, ng, dh, dw])), P.prod([nr, nw, nh, dg]))


def butterworth():
    mp.prec = 400
    c = [mpf(1)]
    for j in range(10):
        b = 2 * mp.sin((2 * j + 1) * mp.pi / 40)
        a = c + [mpf(0)] * 2
        for i, x in enumerate(c):
            a[i + 1] += b * x
            a[i + 2] += x
        c = a
    return [F(int(mp.nint(x * mpf(2)**300)), 2**300) for x in c]


def mixed(r, n, axis):
    """Смешанные множители: многочлен и пара (R₊, R₀) по построению."""
    p, right, on = [F(1)], 0, 0
    while n:
        t, k = r.randint(0, 3), r.randint(1, 8)
        if t == 0 and axis and n >= 2:
            f, on = [F(1), F(0), F(k)], on + 2
        elif t == 1 and n >= 2:
            f, right = [F(1), F(0), F(-k)], right + 1
        else:
            s = r.choice((-1, 1))
            f, right = [F(1), F(s * k)], right + (s < 0)
        p = P.mul(p, f)
        n -= len(f) - 1
    return p, (right, on)


def double_pair(sign):
    return P.power([F(1), F(sign * 2, 10**7), F(1)], 2)


def named():
    """Восемь отдельных входов: имя, D, мажоранта, пара, корней в полосе."""
    fixed = pade_system((1.89, 1.33, 1.81, 0.32, 0.99), 0.45, 0.86, 1.76)
    v2 = [1, 0, 6, 20, -256, 0, -1536, -5120]
    large = [F(1e15), F(1e15), F(909999999999999.9), F(7e14), F(1.47e14)]
    rows = [
        ("(p + 1)^25", P.power(lag(1), 25), None, (0, 0), 0),
        ("Баттерворт 20", butterworth(), None, (0, 0), 0),
        ("Паде 10, степень 25", fixed[0], fixed[1], (0, 0), 0),
        ("двойная пара, ζ = 1e-7", double_pair(1), None, (0, 0), 0),
        ("двойная пара, ζ = -1e-7", double_pair(-1), None, (4, 0), 0),
        ("контрпример V2", [F(c) for c in v2], None, (3, 2), 2),
        ("схема Б, A = 0", [F(0.73) * F(0.37), F(0.73) + F(0.37), F(1), F(0)], None, (0, 1), 1),
        ("большой масштаб", large, None, (2, 0), 2),
    ]
    out = []
    for name, d, m, pair, near in rows:
        d = rounded(d)
        out.append((name, d, rounded(m) if m else [abs(x) for x in d], pair, near))
    return out


# ------------------------------------------------------- корни и полоса шума

def square_free_roots(f):
    """Простые корни точного множителя: f64 от NumPy, Аберт при 700 битах."""
    import numpy as np
    n = len(f) - 1
    c = [mpf(x.numerator) / x.denominator for x in P.frac(f)]
    # масштаб корней к единице, чтобы матрица-компаньон не переполнялась
    s = mp.exp(mp.log(abs(c[-1] / c[0])) / n)
    b = [x * s**(n - k) / c[0] / s**n for k, x in enumerate(c)]
    # сдвиг нарушает симметрию: иначе сопряжённая пара не разойдётся в два
    # вещественных корня
    z = [mpc(complex(v)) * (1 + mpc(3, 7) * (i + 1) / 10**7)
         for i, v in enumerate(np.roots([float(x) for x in b]))]
    for _ in range(400):
        step = mpf(0)
        for i, zi in enumerate(z):
            p, d = mpc(0), mpc(0)
            for x in b:
                d = d * zi + p
                p = p * zi + x
            q = p / d if d else mpc(0)
            w = q / (1 - q * mp.fsum(1 / (zi - x) for j, x in enumerate(z) if j != i))
            z[i] = zi - w
            step = max(step, abs(w))
        if step < mpf(2)**-450:
            return [v * s for v in z]
    raise ArithmeticError("корни не сошлись")


def groups(d, m):
    """Группы М-C-018, 019 точного многочлена: (c, μ, r, s)."""
    mp.prec = 700
    zero = 0
    while d[-1] == 0:
        d, m, zero = d[:-1], m[:-1], zero + 1
    exact = [F(x) for x in d]
    found = []
    for f, mult in P.squarefree(exact)[0]:
        if len(f) > 1:
            found += [(z, mult) for z in square_free_roots(f)]
    rho = mpf(2)**-53
    out = [(mpc(0), zero, mpf(0), mpf(0))] if zero else []
    for i, (c, mult) in enumerate(found):
        size = mp.fsum(mpf(x) * abs(c)**(len(m) - 1 - k) for k, x in enumerate(m))
        gap = mp.fprod(abs(c - z)**mu for j, (z, mu) in enumerate(found) if j != i)
        s = (rho * size / (abs(mpf(d[0])) * gap)) ** (mpf(1) / mult)
        out.append((c, mult, rho * abs(c), s))
    assert sum(g[1] for g in out) == len(d) - 1 + zero
    return out


def analysed(job):
    """Пара по корням, число корней в полосе и строка запроса `axis`."""
    d, m = job
    g = groups(d, m)
    tiny = mpf(2)**-300
    on = sum(mu for c, mu, _, _ in g if abs(c.real) < tiny * max(1, abs(c)))
    right = sum(mu for c, mu, _, _ in g if c.real >= tiny * max(1, abs(c)))
    near = sum(mu for c, mu, _, s in g if abs(c.real) <= s)
    # r берётся точным нулём: центры посчитаны с 700 битами
    line = " ".join(f"{bits(float(c.real))}:{mu}:{bits(0.0)}:{bits(float(s))}" for c, mu, _, s in g)
    return right, on, near, f"axis {right} {on} {line}"


def truth(d):
    t = R.routh_table([F(x) for x in d])
    return t["n_right"], t["n_imag"]


# --------------------------------------------------------------- определители

def sensitivity(a, k, singular):
    """S_c(Δ_k) = Σ|H_ij|·|adj H_ji|, две верные цифры (таблица 5.1)."""
    # Подстановка p = q/t выравнивает коэффициенты; каждый член определителя
    # получает один и тот же множитель t^(k(k+1)/2), и S_c вместе с ним.
    a = [mpf(x.numerator) / x.denominator for x in a]
    last = max(i for i, x in enumerate(a) if x)
    t = abs(a[0] / a[last]) ** (mpf(1) / last) if last else mpf(1)
    b = [x * t**i for i, x in enumerate(a)]
    h = mp.matrix(k, k)
    for i in range(k):
        for j in range(k):
            x = 2 * j - i + 1
            if 0 <= x < len(b):
                h[i, j] = b[x]
    m = h
    if singular:
        # У вырожденной матрицы нет обратной, а S_c непрерывна: малый сдвиг.
        r, size = random.Random(k), max(abs(x) for x in b)
        m = h.copy()
        for i in range(k):
            for j in range(k):
                m[i, j] += size * mpf(10)**-40 * r.random()
    det, inv = mp.det(m), m**-1
    s = mp.fsum(abs(h[i, j] * det * inv[j, i]) for i in range(k) for j in range(k))
    return s / t ** (mpf(k * (k + 1)) / 2)


def bareiss(d):
    """Все Δ_k за один проход в целых; None — встретился нулевой минор."""
    scale = 1
    for x in d:
        scale = max(scale, x.denominator)            # двоичные дроби
    a = [int(x * scale) for x in d]
    n = len(a) - 1
    w = [[a[2 * j - i + 1] if 0 <= 2 * j - i + 1 <= n else 0 for j in range(n)] for i in range(n)]
    out, last = [], 1
    for c in range(n):
        p = w[c][c]
        if p == 0:
            return None
        out.append(F(p, scale ** (c + 1)))
        for row in w[c + 1:]:
            f = row[c]
            for j in range(c + 1, n):
                row[j] = (row[j] * p - f * w[c][j]) // last
        last = p
    return out


def minors_reference(job):
    """Точные Δ_k и, если просят, S_c по точным коэффициентам."""
    d, sensitive = job
    mp.dps = 250
    d = P.trim(d)
    if d[0] < 0:
        d = P.neg(d)
    exact = (bareiss(d) if len(d) > 31 else None) or R.hurwitz(d)
    return [(x, sensitivity(d, k, not x) if sensitive else None) for k, x in enumerate(exact, 1)]


def words(x):
    hi = float(x)
    lo = float(x - F(hi))
    return hi, lo


def hex80(s):
    head, m = int(s[:4], 16), int(s[4:], 16)
    v = F(m) * F(2) ** ((head & 0x7FFF) - 16383 - 63)
    return -v if head & 0x8000 else v


def delphi_minors():
    """Вход и определители окна routh.hurwitz, на общих битах P1584."""
    out = []
    for f in sorted((ROOT / "fixtures/delphi").glob("*.json")):
        rows = {(r["window"], r["quantity"]): r
                for r in json.loads(f.read_text(encoding="utf-8"))["values"]}
        h = rows.get(("routh", "hurwitz"))
        if h:
            d = [hex80(x) for x in rows["scheme", "P1584"]["hex80"]]
            out.append((f.stem, d, [hex80(x) for x in h["hex80"]]))
    return out


# --------------------------------------------------------------------- запуск

class Report:
    def __init__(self):
        self.rows, self.failed = [], 0

    def add(self, what, count, bad, note=""):
        self.rows.append(f"| {what} | {count} | {bad} | {note} |")
        self.failed += bad

    def expect(self, what, got, want):
        self.add(what, 1, int(got != want), f"{got}" + ("" if got == want else f", ждали {want}"))


def evaluate(program, lines):
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "in.txt"
        path.write_text("\n".join(lines) + "\n", encoding="ascii")
        run = subprocess.run([program, str(path)], capture_output=True, text=True, check=True)
    answers = run.stdout.splitlines()
    assert len(answers) == len(lines)
    return answers


def counts(program, polys):
    lines = ["routh " + ",".join(bits(x) for x in d) for d in polys]
    out = []
    for a in evaluate(program, lines):
        right, axis, row = map(int, a.split())
        out.append(((right, axis), row))
    return out


def series(rep, program, pool):
    # Паде 10, зерно 1901
    r = random.Random(1901)
    exact = []
    for _ in range(120):
        v = [r.randint(20, 200) / 100 for _ in range(8)]
        exact.append(pade_system(v[:5], v[5], v[6], v[7])[0])
    polys = [rounded(d) for d in exact]
    got = counts(program, polys)
    want = list(pool.map(truth, polys, chunksize=4))
    before = list(pool.map(truth, exact, chunksize=4))
    rep.add("Паде 10, зерно 1901: пара", 120, sum(g[0] != w for g, w in zip(got, want)))
    rep.expect("— запросов пересчёта", sum(g[1] >= 0 for g in got), 110)
    rep.expect("— пар (0, 0) и (2, 0)", tuple(sum(w == x for w in want) for x in ((0, 0), (2, 0))), (112, 8))
    rep.expect("— совпали со сборкой до округления", sum(a == b for a, b in zip(want, before)), 120)

    # смешанные множители, зерно 2702
    r = random.Random(2702)
    made = [mixed(r, r.randint(2, 12), True) for _ in range(20000)]
    got = counts(program, [rounded(p) for p, _ in made])
    rep.add("Смешанные, зерно 2702: пара по множителям", 20000, sum(g[0] != w for g, (_, w) in zip(got, made)))

    # масштабы, зерно 1902
    r = random.Random(1902)
    tens, twos, formal = [], [], []
    for _ in range(1000):
        p, pair = mixed(r, r.randint(2, 12), True)
        h, j = r.randint(-15, 15), r.randint(-48, 48)
        c = [float(F(10) ** h * x) for x in p]
        tens.append(c)
        twos.append([x * 2.0**j for x in c])
        formal.append(pair)
    a, b = counts(program, tens), counts(program, twos)
    want = list(pool.map(truth, tens, chunksize=20))
    rep.add("Масштаб 10^h, зерно 1902: пара", 1000, sum(g[0] != w for g, w in zip(a, want)))
    rep.add("— масштаб 2^j: пара и строка запроса те же", 1000, sum(x != y for x, y in zip(a, b)))
    rep.expect("— отличаются от формального произведения, из них R₊",
               (sum(w != f for w, f in zip(want, formal)), sum(w[0] != f[0] for w, f in zip(want, formal))),
               (235, 176))

    # большие степени, зерно 1903
    r = random.Random(1903)
    made = []
    for n, count in [(16, 60), (20, 60), (24, 60), (28, 60), (32, 60), (40, 15), (50, 15), (60, 15)]:
        for _ in range(count):
            if n == 24:
                made.append((n, P.prod([[F(1), F(r.randint(1, 8))] for _ in range(n)]), (0, 0)))
            else:
                made.append((n, *mixed(r, n, False)))
    got = counts(program, [rounded(p) for _, p, _ in made])
    rep.add("Без оси, n = 16…60, зерно 1903: пара по множителям", 345,
            sum(g[0] != w for g, (_, _, w) in zip(got, made)))
    asked = [sum(g[1] >= 0 for g, m in zip(got, made) if (m[0] == 24) == flag) for flag in (True, False)]
    rep.expect("— запросов при n = 24 и в остальных", tuple(asked), (17, 285))

    # пары на оси, зерно 2401
    r = random.Random(2401)
    made = []
    for n, count in [(28, 60), (40, 15), (50, 15), (60, 15)]:
        for _ in range(count):
            h = r.randint(2, 7)
            p = P.prod([[F(1), F(0), F(r.randint(1, 8))] for _ in range(h)])
            p = P.mul(p, P.prod([[F(1), F(r.randint(1, 5))] for _ in range(n - 2 * h)]))
            made.append((n, p, (0, 2 * h)))
    polys = [rounded(p) for _, p, _ in made]
    got, want = counts(program, polys), list(pool.map(truth, polys, chunksize=2))
    rep.add("Ось, n = 28…60, зерно 2401: пара", 105, sum(g[0] != w for g, w in zip(got, want)))
    rep.expect("— изменились округлением по степеням",
               tuple(sum(w != m[2] for w, m in zip(want, made) if m[0] == n) for n in (28, 40, 50, 60)),
               (0, 15, 15, 15))
    rep.expect("— запросов", sum(g[1] >= 0 for g in got), 105)

    # граница с шумом параметра, тот же поток
    polys = []
    for low, high in [(14, 22), (22, 32)]:
        for _ in range(40):
            polys.append(rounded(noisy_border(r, r.randint(low, high))))
    got, want = counts(program, polys), list(pool.map(truth, polys, chunksize=4))
    rep.add("Граница с шумом параметра, поток 2401: пара", 80, sum(g[0] != w for g, w in zip(got, want)))
    split = tuple(sum(w == x for w in part) for part in (want[:40], want[40:]) for x in ((2, 0), (0, 0)))
    rep.expect("— (2, 0) и (0, 0) в двух группах", split, (27, 13, 17, 23))
    rep.expect("— запросов", sum(g[1] >= 0 for g in got), 80)

    # простая пара у оси, зерно 2301
    r = random.Random(2301)
    polys = []
    for s in (F(3, 10**12), F(1, 10**12), F(1, 10**13)):
        for _ in range(300):
            n = r.randint(3, 10)
            p = [F(1), 2 * s, s * s + 1]
            polys.append(rounded(P.prod([p] + [[F(1), F(r.randint(50, 300), 100)] for _ in range(n - 2)])))
    got = counts(program, polys)
    rep.add("Простая пара у оси, зерно 2301: пара (0, 0)", 900, sum(g[0] != (0, 0) for g in got))


def noisy_border(r, extra):
    cube = P.power([F(0.2), F(1)], 3)
    cube[-1] += 8 * (1 + F(16, 2**53))
    return P.prod([cube] + [[F(1), F(r.randint(1, 5))] for _ in range(extra)])


def axis_series(rep, program, pool):
    """Независимая сверка по корням, зерно 1904, и восемь отдельных входов."""
    r = random.Random(1904)
    families = []
    polys = []
    for _ in range(25):
        v = [r.randint(20, 200) / 100 for _ in range(8)]
        polys.append(pade_system(v[:5], v[5], v[6], v[7])[0])
    families.append(("Паде 10, степень 25", polys, 0))
    polys = []
    for _ in range(300):
        p, _ = mixed(r, r.randint(2, 12), True)
        polys.append(P.scale(p, F(10) ** r.randint(-15, 15)))
    families.append(("смешанные, n = 2…12", polys, 206))
    families.append(("граница с шумом", [noisy_border(r, r.randint(22, 32)) for _ in range(12)], 12))
    for n in (24, 32, 40):
        families.append((f"смешанные, n = {n}", [mixed(r, n, True)[0] for _ in range(12)], 12))
    for name, polys, near in families:
        polys = [rounded(p) for p in polys]
        jobs = [(d, [abs(x) for x in d]) for d in polys]
        found = list(pool.map(analysed, jobs))
        got = counts(program, polys)
        rep.add(f"Корни mpmath, зерно 1904, {name}: пара", len(polys),
                sum(g[0] != f[:2] for g, f in zip(got, found)))
        answers = [tuple(map(int, a.split())) for a in evaluate(program, [f[3] for f in found])]
        rep.add("— звезда и число корней в полосе", len(polys),
                sum(a != (int(f[1] > 0 or f[2] > 0), f[2]) for a, f in zip(answers, found)))
        rep.expect("— многочленов с корнем в полосе", sum(f[2] > 0 for f in found), near)


def hurwitz_checks(rep, program, pool):
    jobs = [(name, d, theirs) for name, d, theirs in delphi_minors()]
    r = random.Random(53)
    extra = [("случайные", [F(r.randint(-99, 99), r.choice((1, 3, 7, 10))) or F(1)
                            for _ in range(r.randint(2, 21))], None) for _ in range(300)]
    extra += [(f"(p²+1)(p+1)^{n - 2}", P.mul([F(1), F(0), F(1)], P.power(lag(1), n - 2)), None)
              for n in (12, 30, 60)]
    extra.append(("система порядка 60", order_60(), None))
    for _ in range(4):
        v = [r.randint(20, 200) / 100 for _ in range(8)]
        d = pade_system(v[:5], v[5], v[6], v[7])[0]
        extra.append(("порядок 45, два запаздывания", P.mul(d, P.power(lag(v[0]), 20)), None))
    for n in (40, 60):
        d = P.prod([[F(1), F(r.randint(-9, 99), 1000), F(r.randint(1, 900), 100)] for _ in range(n // 2)])
        extra.append(("слабое затухание, порядки 16…60", d, None))
    for n in (16, 20, 24, 30):
        for _ in range(40):
            d = P.prod([[F(1), F(r.randint(1, 9), 100), F(r.randint(15, 30), 10)] for _ in range(n // 2)])
            extra.append(("слабое затухание, порядки 16…60", d, None))
    dd = [[sum(map(F, words(x))) for x in d] for _, d, _ in jobs + extra]
    lines = ["minors " + ",".join(bits(words(x)[0]) for x in d) + " " + ",".join(bits(words(x)[1]) for x in d)
             for d in dd]
    refs = list(pool.map(minors_reference, [(d, j[2] is not None) for d, j in zip(dd, jobs + extra)]))
    stats, zeros = {}, []
    for (name, _, theirs), ref, line in zip(jobs + extra, refs, evaluate(program, lines)):
        for k, (cell, (x, s)) in enumerate(zip(line.split()[1:], ref, strict=True), 1):
            hi, lo, e = cell.split(",")
            mine = (F(unbits(hi)) + F(unbits(lo))) * F(2) ** int(e)
            kind = "окно routh" if theirs else "(p²+1)(p+1)ⁿ" if name[0] == "(" else name
            # Счёт точный: знак и ноль — Д-Т, модуль — одно округление до double-double
            c = stats.setdefault(kind, [0, 0, F(0)])
            c[0] += 1
            c[1] += abs(mine - x) > abs(x) / 2**105 or (mine > 0) != (x > 0)
            c[2] = max(c[2], abs(mine - x) / abs(x) if x else F(0))
            if theirs:
                # Пара Б на общих битах P1584: 4u|Δ| + c_n·(u_d + u_E)·S_c
                y = theirs[k - 1]
                error = mpf((y - mine).numerator) / (y - mine).denominator
                bound = 8 * (k + 1) * mpf((UD + UE).numerator) / (UD + UE).denominator * s
                t = 4 * mpf(2)**-53 * abs(mpf(x.numerator) / x.denominator) + bound
                c = stats.setdefault("окно routh, ядро против Delphi", [0, 0, F(0)])
                c[0] += 1
                c[1] += abs(error) > t
                if y == 0 and x != 0:
                    zeros.append(f"{name} Δ{k}")
    for kind, (n, bad, worst) in stats.items():
        note = "" if "Delphi" in kind else f"худшая относительная ошибка — {float(worst):.2g}"
        rep.add(f"Δ, {kind}", n, bad, note)
    rep.expect("— нулей Delphi при ненулевом точном определителе", zeros, [])


def grids(rep, program):
    r = random.Random(16)
    lines, want = [], []
    for i in range(20000):
        digits = r.randint(0, 4)
        num = [F(r.randint(-3000, 3000), 10**r.randint(0, digits)) for _ in range(3)]
        if i % 3 == 0:                                   # ровно половина
            num[1] = num[0] + num[2] * F(2 * r.randint(-3, 25) + 1, 2)
        last = 10000 if i % 50 == 0 else 19
        text = [f"{x.numerator * 10**6 // x.denominator}e-6" for x in num]
        lines.append(f"grid {' '.join(text)} {last}")
        a, b, h = num
        n = 0 if abs(h) <= F(1, 10**10) else min(max(round((b - a) / h), 0), last)
        want.append([n] + [float(a + k * h) for k in range(n + 1)])
    bad = 0
    for a, w in zip(evaluate(program, lines), want):
        f = a.split()
        bad += [int(f[0])] + [unbits(x) for x in f[1:]] != w
    rep.add("Узлы сеток О-16", sum(len(w) - 1 for w in want), bad)


def write_groups(path):
    rows = []
    for name, d, m, pair, near in named():
        g = groups(d, m)
        rows.append({
            "name": name, "d": [bits(x) for x in d], "majorant": [bits(x) for x in m],
            "right": pair[0], "axis": pair[1], "near": near,
            # Re c, Im c, кратность, r, s
            "groups": [[bits(float(c.real)), bits(float(c.imag)), mu, bits(float(q)), bits(float(s))]
                       for c, mu, q, s in g]})
        print(f"{name}: min|Re| = {mp.nstr(min(abs(x[0].real) for x in g), 5)}, "
              f"max s = {mp.nstr(max(x[3] for x in g), 5)}, в полосе "
              f"{sum(x[1] for x in g if abs(x[0].real) <= x[3])}")
    text = ",\n".join("  " + json.dumps(r, ensure_ascii=False) for r in rows)
    Path(path).write_text(f"[\n{text}\n]\n", encoding="utf-8", newline="\n")


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser()
    parser.add_argument("program", nargs="?")
    parser.add_argument("--groups")
    parser.add_argument("--jobs", type=int, default=4)
    args = parser.parse_args()
    if args.groups:
        write_groups(args.groups)
        return 0
    args.program = str(Path(args.program).resolve())
    rep = Report()
    with ProcessPoolExecutor(args.jobs) as pool:
        grids(rep, args.program)
        series(rep, args.program, pool)
        axis_series(rep, args.program, pool)
        hurwitz_checks(rep, args.program, pool)
    print("| Проверка | Число | Не прошло | Замечание |\n|---|---|---|---|")
    print("\n".join(rep.rows))
    print(f"Не прошло: {rep.failed}")
    return 1 if rep.failed else 0


if __name__ == "__main__":
    sys.exit(main())
