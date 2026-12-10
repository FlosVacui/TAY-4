"""Обратное преобразование Лапласа дробно-рациональной функции (вычеты).

F(s) = num(s)/den(s), deg num < deg den, den — точный многочлен.
Корни den берутся с точной кратностью (разложение Юна, модуль roots).
Для корня λ кратности m:

    F(s) = sum_{j=0}^{m-1} g_j (s − λ)^{j−m} + (члены других корней),
    g(λ + u) = num(λ + u) / Q(λ + u),  den(λ + u) = u^m Q(λ + u),

коэффициенты Q(λ + u) — это коэффициенты Тейлора den в точке λ, начиная
с m-го (сдвиг Тейлора синтетическим делением, без деления корней).
Оригинал: f(t) = sum_λ e^{λt} sum_{j} g_j t^{m−1−j}/(m−1−j)!
(Дёч «Руководство к практическому применению преобразования Лапласа»;
Бесекерский, Попов, гл. 7, формула разложения).

Matrix exponential (mp.expm) служит независимой проверкой в тестах.
"""
from __future__ import annotations

from fractions import Fraction

from mpmath import mp, mpf, mpc

from . import poly as P
from . import roots as Rt


class Modal:
    """f(t) = L^{-1}[num/den](t) в виде sum e^{λt} * многочлен(t)."""

    def __init__(self, num, den):
        den = P.frac(den)
        num = P.trim(list(num))
        if P.deg(num) >= P.deg(den):
            raise ValueError("Modal: нужна строго правильная дробь")
        self.den = den
        self.terms = []  # (λ, [c_0, c_1, ...]) — коэффициенты при t^k
        self.roots = []
        if P.is_zero(num):
            return
        num_mp = [mpc(x) if not isinstance(x, Fraction) else mpc(mpf(x.numerator) / x.denominator)
                  for x in num]
        den_mp = P.to_mp(den)
        rs = Rt._roots_core(den)
        self.roots = rs
        for d in rs:
            lam, m = d["z"], d["mult"]
            dser = P.taylor_shift([mpc(c) for c in den_mp], lam, order=2 * m - 1)
            Q = [(dser[m + j] if m + j < len(dser) else mpc(0)) for j in range(m)]
            nser = P.taylor_shift(num_mp, lam, order=m - 1)
            nser = [(nser[j] if j < len(nser) else mpc(0)) for j in range(m)]
            g = _series_div(nser, Q, m)
            c = [mpc(0)] * m
            for j in range(m):
                k = m - 1 - j
                c[k] = g[j] / mp.factorial(k)
            self.terms.append((lam, c))

    def eval(self, t, order=0):
        """f^{(order)}(t) при t >= 0 (вещественная часть)."""
        t = mpf(t)
        s = mpc(0)
        for lam, c in self.terms:
            cc = c
            for _ in range(order):
                cc = _deriv_coeffs(lam, cc)
            poly = mpc(0)
            for k in range(len(cc) - 1, -1, -1):
                poly = poly * t + cc[k]
            s += mp.exp(lam * t) * poly
        return s.real

    def max_abs_lambda(self):
        return max((abs(l) for l, _ in self.terms), default=mpf(0))


def _deriv_coeffs(lam, c):
    """Коэффициенты производной e^{λt} sum c_k t^k."""
    n = len(c)
    out = []
    for k in range(n):
        v = lam * c[k]
        if k + 1 < n:
            v += (k + 1) * c[k + 1]
        out.append(v)
    return out


def _series_div(a, b, m):
    """(a/b) как ряд до степени m−1; a, b — по возрастанию."""
    out = []
    for k in range(m):
        s = a[k] if k < len(a) else mpc(0)
        for j in range(k):
            if k - j < len(b):
                s -= out[j] * b[k - j]
        out.append(s / b[0])
    return out


def companion(den):
    """Сопровождающая матрица монического den (по убыванию), mp."""
    d = P.to_mp(den)
    d = [x / d[0] for x in d]
    n = len(d) - 1
    A = mp.zeros(n, n)
    for i in range(n - 1):
        A[i, i + 1] = 1
    for j in range(n):
        A[n - 1, j] = -d[n - j]
    return A


def expm_response(num, den, t):
    """f(t) = c e^{At} b для строго правильной num/den (контроль через expm).

    Управляемая каноническая форма: x' = A x + e_n u, y = sum q_k x_k.
    """
    den = P.frac(den)
    lead = den[0]
    n = P.deg(den)
    A = companion(den)
    qa = list(reversed(P.to_mp(num)))
    q = [(qa[k] / (mpf(lead.numerator) / lead.denominator) if k < len(qa) else mpf(0))
         for k in range(n)]
    E = mp.expm(A * mpf(t))
    return sum(q[k] * E[k, n - 1] for k in range(n))
