"""Многочлены. Коэффициенты — по убыванию степеней: [a_n, ..., a_1, a_0].

Функции работают с точными дробями (fractions.Fraction) и с числами
mpmath. Точные функции (gcd, squarefree, sturm) — только для дробей.
"""
from __future__ import annotations

from fractions import Fraction
from math import comb

from mpmath import mp, mpf, mpc

from .common import to_frac, frac_to_mp


def trim(p):
    """Убрать старшие нули; нулевой многочлен — [0]."""
    i = 0
    while i < len(p) - 1 and p[i] == 0:
        i += 1
    return list(p[i:]) if p else [0]


def deg(p) -> int:
    p = trim(p)
    return -1 if (len(p) == 1 and p[0] == 0) else len(p) - 1


def is_zero(p) -> bool:
    return deg(p) < 0


def frac(p, params=None):
    return trim([to_frac(c, params) for c in p])


def to_mp(p):
    return [frac_to_mp(c) for c in p]


def add(a, b):
    n = max(len(a), len(b))
    a = [0] * (n - len(a)) + list(a)
    b = [0] * (n - len(b)) + list(b)
    return trim([x + y for x, y in zip(a, b)])


def neg(a):
    return [-x for x in a]


def sub(a, b):
    return add(a, neg(b))


def scale(a, c):
    return trim([x * c for x in a])


def mul(a, b):
    if is_zero(a) or is_zero(b):
        return [0 * (a[0] if a else 0)]
    r = [0] * (len(a) + len(b) - 1)
    for i, x in enumerate(a):
        if x == 0:
            continue
        for j, y in enumerate(b):
            r[i + j] += x * y
    return trim(r)


def prod(polys, one=None):
    r = [one if one is not None else Fraction(1)]
    for p in polys:
        r = mul(r, p)
    return r


def power(a, k: int):
    r = [Fraction(1)]
    for _ in range(k):
        r = mul(r, a)
    return r


def evalp(p, x):
    """Значение по схеме Горнера."""
    r = 0
    for c in p:
        r = r * x + c
    return r


def deriv(p):
    n = len(p) - 1
    if n <= 0:
        return [0 * p[0]] if p else [0]
    return trim([c * (n - i) for i, c in enumerate(p[:-1])])


def divmod_(a, b):
    """Деление с остатком (точно для дробей)."""
    a, b = trim(a), trim(b)
    if is_zero(b):
        raise ZeroDivisionError("деление на нулевой многочлен")
    if deg(a) < deg(b):
        return [0 * b[0]], a
    q = [0] * (deg(a) - deg(b) + 1)
    r = list(a)
    lb = b[0]
    for i in range(len(q)):
        c = r[i] / lb
        q[i] = c
        for j, bj in enumerate(b):
            r[i + j] -= c * bj
    rem = trim(r[len(q):]) if len(r) > len(q) else [0 * lb]
    return trim(q), rem


def exact_div(a, b):
    q, r = divmod_(a, b)
    if not is_zero(r):
        raise ValueError("деление не нацело")
    return q


def monic(p):
    p = trim(p)
    return [c / p[0] for c in p]


def gcd(a, b):
    """НОД двух многочленов с точными коэффициентами, приведённый."""
    a, b = trim(a), trim(b)
    while not is_zero(b):
        _, r = divmod_(a, b)
        a, b = b, r
    if is_zero(a):
        return a
    return monic(a)


def squarefree(p):
    """Разложение Юна: p = lead * prod f_k^k, f_k свободны от квадратов.

    Возвращает список (f_k, k) только для deg f_k > 0 и старший коэффициент.
    """
    p = trim(p)
    lead = p[0]
    a = monic(p)
    if deg(a) <= 0:
        return [], lead
    out = []
    b = deriv(a)
    c = gcd(a, b)
    w = exact_div(a, c)
    y = exact_div(b, c)
    z = sub(y, deriv(w))
    k = 1
    while deg(w) > 0:
        g = gcd(w, z)
        if deg(g) > 0:
            out.append((g, k))
        w = exact_div(w, g)
        y = exact_div(z, g)
        z = sub(y, deriv(w))
        k += 1
    return out, lead


def taylor_shift(p, c, order=None):
    """Коэффициенты разложения p(c + u) по возрастанию степеней u.

    Возвращает [p(c), p'(c), p''(c)/2!, ...] до степени order.
    Синтетическое деление (схема Горнера, повторённая).
    """
    a = list(p)
    n = len(a) - 1
    m = n if order is None else min(order, n)
    out = []
    for _ in range(m + 1):
        r = 0
        b = []
        for coef in a:
            r = r * c + coef
            b.append(r)
        out.append(b[-1])
        a = b[:-1]
        if not a:
            break
    while len(out) < (m + 1):
        out.append(0 * c)
    return out


def compose_linear(p, alpha, beta):
    """p(alpha*s + beta) — коэффициенты по убыванию."""
    n = len(p) - 1
    res = [0] * (n + 1)
    # p(x) = sum c_k x^k, x = alpha s + beta
    asc = list(reversed(p))
    for k, ck in enumerate(asc):
        if ck == 0:
            continue
        for j in range(k + 1):
            # x^k = sum_j C(k,j) alpha^j beta^(k-j) s^j
            res[n - j] += ck * comb(k, j) * alpha ** j * beta ** (k - j)
    return trim(res)


def reflect(p):
    """p(-s)."""
    n = len(p) - 1
    return [c * (-1) ** (n - i) for i, c in enumerate(p)]


def mag2_u(p):
    """|p(jw)|^2 как многочлен от u = w^2 (по убыванию степеней u).

    p(s) p(-s) — чётный многочлен sum c_k s^(2k); при s = jw это
    sum c_k (-1)^k w^(2k).
    """
    q = mul(p, reflect(p))
    asc = list(reversed(q))
    out = []
    for k in range(0, len(asc), 2):
        out.append(asc[k] * (-1) ** (k // 2))
    return trim(list(reversed(out)))


def cross_im_u(a, b):
    """Мнимая часть a(jw) * b(-jw), делённая на w, как многочлен от u = w^2.

    a(s) b(-s) = E(s^2) + s O(s^2). При s = jw мнимая часть равна w*O(-w^2).
    """
    q = mul(a, reflect(b))
    asc = list(reversed(q))
    odd = [asc[k] for k in range(1, len(asc), 2)]
    out = [c * (-1) ** j for j, c in enumerate(odd)]
    return trim(list(reversed(out))) if out else [0 * (asc[0] if asc else 0)]


def cross_re_u(a, b):
    """Вещественная часть a(jw) * b(-jw) как многочлен от u = w^2."""
    q = mul(a, reflect(b))
    asc = list(reversed(q))
    even = [asc[k] for k in range(0, len(asc), 2)]
    out = [c * (-1) ** j for j, c in enumerate(even)]
    return trim(list(reversed(out)))


def even_odd(p):
    """p(s) = E(s^2) + s*O(s^2). Возвращает (E, O) как многочлены от v = s^2."""
    asc = list(reversed(trim(p)))
    e = [asc[k] for k in range(0, len(asc), 2)]
    o = [asc[k] for k in range(1, len(asc), 2)]
    z = 0 * asc[0]
    return (trim(list(reversed(e))) if e else [z],
            trim(list(reversed(o))) if o else [z])


def sturm_sequence(p):
    """Последовательность Штурма точного многочлена."""
    p = trim(p)
    seq = [p, deriv(p)]
    while not is_zero(seq[-1]):
        _, r = divmod_(seq[-2], seq[-1])
        if is_zero(r):
            break
        seq.append(neg(r))
    return seq


def sturm_changes(seq, x):
    """Число перемен знака последовательности в точке x (None — +∞,
    ('-inf',) — −∞)."""
    vals = []
    for q in seq:
        d = deg(q)
        if d < 0:
            continue
        if x is None or x == "-inf":
            s = q[0] > 0
            if x == "-inf" and d % 2 == 1:
                s = not s
            vals.append(s)
            continue
        v = evalp(q, x)
        if v != 0:
            vals.append(v > 0)
    return sum(1 for i in range(1, len(vals)) if vals[i] != vals[i - 1])


def sturm_count(p, lo, hi, seq=None):
    """Число различных вещественных корней точного многочлена в (lo, hi].

    lo, hi — дроби или None (минус и плюс бесконечность).
    """
    p = trim(p)
    if deg(p) <= 0:
        return 0
    seq = seq or sturm_sequence(p)
    vlo = sturm_changes(seq, "-inf" if lo is None else lo)
    vhi = sturm_changes(seq, None if hi is None else hi)
    return vlo - vhi


def squarefree_part(p):
    """Приведённый многочлен с теми же корнями, все простые (точно)."""
    p = trim(p)
    if deg(p) <= 0:
        return [Fraction(1)]
    return monic(exact_div(p, gcd(p, deriv(p))))


def isolate_real_roots(p):
    """Изоляция вещественных корней точного многочлена делением отрезка
    по Штурму. Возвращает отсортированный список (lo, hi) дробей: в (lo, hi)
    ровно один корень и p(lo), p(hi) ≠ 0, либо lo = hi — рациональный корень.
    """
    f = squarefree_part(p)
    if deg(f) <= 0:
        return []
    seq = sturm_sequence(f)
    B = 1 + max(abs(c / f[0]) for c in f[1:])
    out = []
    stack = [(-B, B)]

    def cnt(lo, hi):
        return sturm_changes(seq, lo) - sturm_changes(seq, hi)

    while stack:
        lo, hi = stack.pop()
        c = cnt(lo, hi)
        if c == 0:
            continue
        if c > 1:
            mid = (lo + hi) / 2
            stack.append((lo, mid))
            stack.append((mid, hi))
            continue
        # один корень в (lo, hi]
        while True:
            if evalp(f, hi) == 0:
                out.append((hi, hi))
                break
            if evalp(f, lo) != 0:
                out.append((lo, hi))
                break
            mid = (lo + hi) / 2
            if cnt(lo, mid) == 1:
                hi = mid
            else:
                lo = mid
    out.sort()
    return out


def interpolate(xs, ys):
    """Многочлен Лагранжа (по убыванию) через точки (точно для дробей)."""
    n = len(xs)
    res = [Fraction(0)]
    for i in range(n):
        term = [Fraction(1)]
        den = Fraction(1)
        for j in range(n):
            if i == j:
                continue
            term = mul(term, [Fraction(1), -xs[j]])
            den *= xs[i] - xs[j]
        res = add(res, scale(term, ys[i] / den))
    return trim(res)


def fmt(p):
    """Строковая запись коэффициентов (дроби как 'p/q')."""
    return [str(c) for c in p]
