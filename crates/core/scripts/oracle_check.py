"""Сверка основы ядра с оракулом mpmath (`oracle/`) — пара А `tolerances.md`.

    cargo run --release --example control > control.txt
    python crates/core/scripts/oracle_check.py control.txt

Входы — биты f64, эталон считает по точным дробям (Э-5). Проверки:
- poly — коэффициенты K₁∏(Tp+1)·Q_ν(τp) + K₂∏(Tp+1)·Q_ν(−τp), многочлены —
  `oracle.poly`, Q_ν — из формулы с факториалами; допуск c_n·u_d·M_k (ПД-1);
- jw — значения в jω; допуск c_n·u_d·B_P(ω);
- phase — ошибка фазы Паде: прямая формула через аргументы корней, 60 знаков;
- decade — сплайн: система на вторые производные решена в mpmath;
- ticks — деления и подписи: свой счёт в точных дробях.
Код 1 — есть расхождение сверх допуска.
"""
import struct
import sys
from fractions import Fraction as F
from math import ceil, factorial, floor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))
from mpmath import mp, mpf                           # noqa: E402

from oracle import poly as P                         # noqa: E402

U, UD = F(1, 2**53), F(1, 2**104)


def floats(s):
    return [struct.unpack(">d", bytes.fromhex(w))[0] for w in s.split(",")] if s else []


def pairs(s):
    v = [F(x) for x in floats(s)]
    return [a + b for a, b in zip(v[::2], v[1::2])]


def pade(nu, tau, sign):
    c = [F(factorial(2 * nu - k), factorial(k) * factorial(nu - k)) * (sign * tau) ** k
         for k in range(nu + 1)]
    return c[::-1]


class Check:
    def __init__(self):
        self.count, self.bad, self.worst = {}, [], {}

    def add(self, kind, err, tol, where):
        self.count[kind] = self.count.get(kind, 0) + 1
        ratio = float(err / tol) if tol else (0.0 if err == 0 else float("inf"))
        self.worst[kind] = max(self.worst.get(kind, 0.0), ratio)
        if ratio > 1:
            self.bad.append((kind, where, ratio))

    def same(self, kind, got, want, where):
        self.add(kind, 0 if got == want else 1, 1 if got == want else F(1, 2), where)


def phase_reference(nu, x):
    mp.dps = 60
    a = [mpf(factorial(2 * nu - k)) / (factorial(k) * factorial(nu - k)) for k in range(nu + 1)]
    roots = mp.polyroots(a[::-1], maxsteps=500, extraprec=400)
    # arg Q(jx) = Σ arg(jx − z); корни слева, при x = 0 сумма равна нулю
    return x - 2 * mp.fsum(mp.atan((x - mp.im(z)) / -mp.re(z)) for z in roots)


def decade_reference(q):
    mp.dps = 40
    x = [int(mp.nint(mp.log10(i) * q)) for i in range(1, 11)]
    n = 10
    a, b = mp.zeros(n), mp.zeros(n, 1)
    a[0, 0] = a[n - 1, n - 1] = 1
    for i in range(1, n - 1):
        h0, h1 = x[i] - x[i - 1], x[i + 1] - x[i]
        a[i, i - 1], a[i, i], a[i, i + 1] = h0, 2 * (h0 + h1), h1
        b[i] = 6 * (mpf(1) / h1 - mpf(1) / h0)
    m = mp.lu_solve(a, b)
    out = []
    for p in range(q):
        k = max(i for i in range(n - 1) if x[i] <= p)
        h, s = x[k + 1] - x[k], p - x[k]
        # кубика через значение, наклон и вторые производные левого узла
        slope = mpf(1) / h - h * (2 * m[k] + m[k + 1]) / 6
        out.append(k + 1 + s * (slope + s * (m[k] / 2 + s * (m[k + 1] - m[k]) / (6 * h))))
    return out + [mpf(10)]


def decade_of(x):
    """Наибольшее e: 10^e ≤ x."""
    e = len(str(x.numerator)) - len(str(x.denominator))
    while F(10) ** e > x:
        e -= 1
    while F(10) ** (e + 1) <= x:
        e += 1
    return e


def half_up(x):
    return floor(abs(x) + F(1, 2))


def label(v, place):
    """Fmt из М-H-003 в точных дробях; place — десятичный разряд шага."""
    if v == 0:
        return "0"
    sign = "-" if v < 0 else ""
    if F(1e-4) <= abs(v) < 10**6:
        d = max(0, -place)
        s = str(half_up(v * 10**d)).rjust(d + 1, "0")
        return sign + (s[:-d] + "." + s[-d:] if d else s)
    e = decade_of(abs(v))
    p = min(17, max(4, e - place + 1))
    s = str(half_up(v * F(10) ** (p - 1 - e)))
    e += len(s) - p
    s = s.rstrip("0")
    return sign + s[0] + ("." + s[1:] if s[1:] else "") + f"E{e}"


def check_ticks(c, f):
    a, b = (F(x) for x in floats(f[0]))
    n, step, first = int(f[1]), floats(f[2])[0], int(f[3])
    got = f[4].split(",")
    # М-H-002, п. 3–6: наименьшее s ряда, при котором (b − a) − 2⁻⁵⁰·max ≤ n·s;
    # меньше двух делений — предыдущее. Счёт точный, числа ряда — десятичные.
    slack = max(abs(a), abs(b)) / 2**50
    e = decade_of(b - a)
    series = [m * F(10) ** k for k in range(e - 5, e + 2) for m in (1, 2, 5)]
    at = next(i for i, s in enumerate(series) if b - a - slack <= n * s)
    while True:
        want = series[at]
        eps = F(1, 10**9) + slack / want
        lo, hi = ceil(a / want - eps), floor(b / want + eps)
        if hi - lo + 1 >= 2:
            break
        at -= 1
    c.same("шаг", step, float(want), f)
    c.same("номера делений", (first, len(got)), (lo, hi - lo + 1), f)
    # подпись — округление того f64, которое показано: i·step
    place = decade_of(want)
    for i, text in enumerate(got):
        c.same("подписи", text, label(F(float(first + i) * step), place), (f, i))


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    c, d, cn = Check(), None, 0
    for line in Path(sys.argv[1]).read_text(encoding="utf-8").splitlines():
        kind, *f = line.split(" ")
        if kind == "poly":
            k = [F(x) for x in floats(f[0])]
            nu, tau = int(f[3]), F(floats(f[4])[0])
            part = [P.mul(P.prod([[F(t), F(1)] for t in floats(s)]), [g])
                    for g, s in zip(k, f[1:3])]
            d = P.add(P.mul(part[0], pade(nu, tau, 1)), P.mul(part[1], pade(nu, tau, -1)))
            got, major = pairs(f[5]), [F(x) for x in floats(f[6])]
            cn = 8 * len(d)
            c.same("степень", len(got), len(d), line[:60])
            for i, (g, w, m) in enumerate(zip(got, d, major)):
                c.add("коэффициенты", abs(g - w), cn * UD * m, (line[:60], i))
            bound = major
        elif kind == "jw":
            w = F(floats(f[0])[0])
            re = im = b = F(0)
            for a, m in zip(d, bound):
                re, im, b = a - w * im, w * re, b * w + m
            got = [x * F(2) ** int(f[2]) for x in pairs(f[1])]
            for g, x in zip(got, (re, im)):
                c.add("значения в jω", abs(g - x), cn * UD * b, line)
        elif kind == "phase":
            nu, x, y = int(f[0]), mpf(floats(f[1])[0]), mpf(floats(f[2])[0])
            ref = phase_reference(nu, x)
            # tolerances.md, таблица 5.1: S_c = |δφ|, n = ν, u_w = u
            c.add("фаза Паде", abs(y - ref), 8 * (nu + 1) * mpf(2) ** -53 * abs(ref), line)
        elif kind == "decade":
            for p, (y, ref) in enumerate(zip(floats(f[1]), decade_reference(int(f[0])), strict=True)):
                # строка LahT: c_n = 32 при n = 3
                c.add("сплайн декады", abs(mpf(y) - ref), 32 * mpf(2) ** -53 * ref, (f[0], p))
        elif kind == "ticks":
            check_ticks(c, f)
    print("| Величина | Число | Худшее отношение к допуску |\n|---|---|---|")
    for k, n in c.count.items():
        print(f"| {k} | {n} | {c.worst[k]:.3f} |")
    for b in c.bad[:20]:
        print("НЕ ПРОШЛО:", *b)
    print(f"Не прошло: {len(c.bad)} из {sum(c.count.values())}")
    return 1 if c.bad or not c.count else 0


if __name__ == "__main__":
    sys.exit(main())
