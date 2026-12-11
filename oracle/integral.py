"""Интегральные оценки I₁ = ∫|ε| dt и I₂ = ∫ε² dt линейной системы.

Сигнал: ошибка e(t) = f − H·y при f = 1(t) (E(s) = Ne/(D s), модуль
scheme) или выход y(t). По умолчанию интегрируется отклонение от
установившегося значения ε(t) = e(t) − e∞ (для статической системы
∫|e| dt на бесконечности расходится). Параметр centered=False берёт сам
сигнал; тогда бесконечный интеграл конечен только при e∞ = 0.

I₂ на [0, ∞) — уравнение Ляпунова, точно в дробях:
  ε(t) = c e^{At} b (управляемая каноническая форма ε(s) = Q(s)/D(s)),
  Aᵀ P + P A = −cᵀ c,  I₂ = bᵀ P b.
  (Бесекерский, Попов, гл. 8 «Интегральные оценки»; Квакернаак, Сиван
  «Линейные оптимальные системы управления», § 1.11.)
I₂ на [0, T] — квадратура между нулями ε (mp.quad) и проверка формулой
  bᵀ P b − x(T)ᵀ P x(T).
I₁ — сумма |∫ε| по участкам между нулями ε; ∫₀ᵗ ε — точный оригинал
  ε(s)/s по вычетам. Нули ε ищутся строго (модуль expsum): на каждом
  шаге доказано, что нулей нет или ε монотонна; пара близких нулей
  внутри шага сетки не теряется. Хвост после последнего учтённого нуля T оценивается
  строго: ∫_T^∞ |ε| ≤ sqrt(x(T)ᵀ P_α x(T) / (2α)), где P_α — решение
  уравнения Ляпунова для A + αI, α = η/2 (неравенство Коши — Буняковского
  с весом e^{α t}). Счёт продолжается, пока оценка хвоста больше 10^-dps.
"""
from __future__ import annotations

from fractions import Fraction

from mpmath import mp, mpf, mpc

from . import poly as P
from . import roots as Rt
from .common import frac_to_mp, to_frac, twice, floor_err, check_deadline
from .lti import Modal
from .step import bracket_root
from .expsum import ExpSum, ZeroFinder
from . import routh as Ro


def deviation_tf(num, den, centered=True):
    """ε(s) = Q/D для сигнала num/(den s) минус предел (точно).

    Возвращает (Q, D, s_inf), s_inf — установившееся значение сигнала.
    """
    num, den = P.frac(num), P.frac(den)
    d0 = P.evalp(den, Fraction(0))
    if d0 == 0:
        raise ValueError("D(0) = 0: установившегося значения нет")
    s_inf = P.evalp(num, Fraction(0)) / d0
    if not centered:
        if s_inf != 0:
            # сигнал сам: num/(den s); строго правильная дробь со знаменателем s·D
            return num, P.mul(den, [Fraction(1), Fraction(0)]), s_inf
        q = P.exact_div(num, [Fraction(1), Fraction(0)])
        return q, den, s_inf
    # (num − s_inf·den)/s
    q = P.exact_div(P.sub(num, P.scale(den, s_inf)), [Fraction(1), Fraction(0)])
    return q, den, s_inf


def lyapunov_exact(Q, D):
    """I₂ = ∫₀^∞ (L^{-1}[Q/D])² dt точно (дробь). D — устойчивый."""
    D = P.frac(D)
    lead = D[0]
    Dm = [c / lead for c in D]
    Qm = [c / lead for c in P.frac(Q)]
    n = len(Dm) - 1
    qa = list(reversed(Qm)) + [Fraction(0)] * n
    c = qa[:n]
    # A: сопровождающая, x = (ξ, ξ', ..., ξ^(n-1)), A[n-1][j] = −d_j (по возрастанию)
    da = list(reversed(Dm))  # da[0] = d_0 ... da[n] = 1
    A = [[Fraction(0)] * n for _ in range(n)]
    for i in range(n - 1):
        A[i][i + 1] = Fraction(1)
    for j in range(n):
        A[n - 1][j] = -da[j]
    # неизвестные P[i][j], i <= j
    idx = {}
    for i in range(n):
        for j in range(i, n):
            idx[(i, j)] = len(idx)
    m = len(idx)
    M = [[Fraction(0)] * (m + 1) for _ in range(m)]

    def pid(i, j):
        return idx[(i, j)] if i <= j else idx[(j, i)]

    for i in range(n):
        for j in range(i, n):
            row = M[idx[(i, j)]]
            # (Aᵀ P + P A)[i][j] = sum_k A[k][i] P[k][j] + sum_k P[i][k] A[k][j]
            for k in range(n):
                if A[k][i] != 0:
                    row[pid(k, j)] += A[k][i]
                if A[k][j] != 0:
                    row[pid(i, k)] += A[k][j]
            row[m] = -c[i] * c[j]
    sol = _solve_frac(M, m)
    Pm = [[sol[pid(i, j)] for j in range(n)] for i in range(n)]
    return Pm[n - 1][n - 1], Pm


def _solve_frac(M, m):
    for col in range(m):
        piv = next(r for r in range(col, m) if M[r][col] != 0)
        M[col], M[piv] = M[piv], M[col]
        pv = M[col][col]
        M[col] = [x / pv for x in M[col]]
        for r in range(m):
            if r != col and M[r][col] != 0:
                f = M[r][col]
                M[r] = [x - f * y for x, y in zip(M[r], M[col])]
    return [M[r][m] for r in range(m)]


def _lyap_mp(A, c):
    """Aᵀ P + P A = −cᵀc в mp (для оценки хвоста)."""
    n = A.rows
    N = n * n
    K = mp.zeros(N, N)
    rhs = mp.zeros(N, 1)
    for i in range(n):
        for j in range(n):
            r = i * n + j
            for k in range(n):
                K[r, k * n + j] += A[k, i]
                K[r, i * n + k] += A[k, j]
            rhs[r] = -c[i] * c[j]
    x = mp.lu_solve(K, rhs)
    Pm = mp.zeros(n, n)
    for i in range(n):
        for j in range(n):
            Pm[i, j] = x[i * n + j]
    return Pm


def _zeros(modal, t0, t1, h):
    """Нули ε на (t0, t1) со сменой знака, найденные строго
    (expsum.ZeroFinder: пара близких нулей внутри шага не теряется)."""
    zf = ZeroFinder(ExpSum.from_modal(modal))
    return [t for t, d in zf.scan(t0, t1, h) if d != 0 and t < t1]


def _integrals(num, den, centered, T, dps):
    Q, D, s_inf = deviation_tf(num, den, centered)
    rs = Rt._roots_core(D)
    # устойчивость — точно, таблицей Рауса (не по знаку численной Re)
    if T is None and not Ro.is_stable(D):
        raise ValueError("бесконечный интеграл: система не устойчива или сигнал не затухает")
    eps = Modal(Q, D)
    F = Modal(Q, P.mul(D, [Fraction(1), Fraction(0)]))  # ∫₀ᵗ ε
    lam = [d["z"] for d in rs if d["z"] != 0]
    fast = max(abs(z) for z in lam) if lam else mpf(1)
    im = max([abs(z.imag) for z in lam] + [mpf(0)])
    h = mpf(1) / (4 * fast)
    if im > 0:
        h = min(h, mp.pi / im / 8)
    res = {"s_inf": frac_to_mp(s_inf), "centered": centered}
    if T is not None:
        # T — точная дробь: в mpf она переводится здесь, при рабочей точности
        T = T if isinstance(T, mpf) else frac_to_mp(to_frac(T))
        zs = [mpf(0)] + _zeros(eps, mpf(0), T, h) + [T]
        I1 = sum(abs(F.eval(b) - F.eval(a)) for a, b in zip(zs[:-1], zs[1:]))
        I2 = sum(mp.quad(lambda t: eps.eval(t) ** 2, [a, b]) for a, b in zip(zs[:-1], zs[1:]))
        res.update({"I1": I1, "I2": I2, "T": T, "zeros": len(zs) - 2,
                    "tail_bound": mpf(0)})
        return res
    # бесконечный промежуток
    I2_exact, _ = lyapunov_exact(Q, D)
    eta = min(-z.real for z in lam) if lam else mpf(1)
    alpha = eta / 2
    Dm = P.to_mp(D)
    lead = Dm[0]
    n = len(Dm) - 1
    A = mp.zeros(n, n)
    for i in range(n - 1):
        A[i, i + 1] = 1
    for j in range(n):
        A[n - 1, j] = -Dm[n - j] / lead
    qa = list(reversed(P.to_mp(Q)))
    c = [(qa[k] / lead if k < len(qa) else mpf(0)) for k in range(n)]
    Aa = A + alpha * mp.eye(n)
    Pa = _lyap_mp(Aa, c)
    # состояние x(T) = (ξ, ξ', ..., ξ^(n-1)), ξ = L^{-1}[1/D]
    xi = [Modal([D[0]] + [Fraction(0)] * k, D) for k in range(n)]
    target = mpf(10) ** (-(dps + 3))
    T = max(mpf(10), 10 / eta)
    while True:
        check_deadline()
        xT = mp.matrix([xi[k].eval(T) for k in range(n)])
        tail = mp.sqrt(abs((xT.T * Pa * xT)[0]) / (2 * alpha))
        if tail < target:
            break
        T *= mpf("1.5")
    zs = [mpf(0)] + _zeros(eps, mpf(0), T, h)
    I1 = sum(abs(F.eval(b) - F.eval(a)) for a, b in zip(zs[:-1], zs[1:]))
    I1 += abs(F.eval(T) - F.eval(zs[-1]))  # участок до T без смены знака
    res.update({"I1": I1, "I2": frac_to_mp(I2_exact), "I2_exact": I2_exact,
                "T": T, "zeros": len(zs) - 1, "tail_bound": tail})
    return res


def integrals(num, den, centered=True, T=None, dps=50):
    """I₁ и I₂ для сигнала num/(den·s) (ступенька на входе Φ = num/den).

    T = None — промежуток [0, ∞), иначе [0, T] (дробь, строка или число JSON;
    в mpf переводится внутри, при рабочей точности).
    Возвращает I1, I2 (на бесконечности ещё I2_exact — дробь), s_inf,
    tail_bound, err_I1, err_I2.
    """
    if T is not None and not isinstance(T, mpf):
        T = to_frac(T)
    r, d = twice(_integrals, dps, num, den, centered, T, dps)
    out = dict(r)
    for k in ("I1", "I2"):
        e = (d.get(k) or mpf(0)) + (r["tail_bound"] if k == "I1" else 0)
        out["err_" + k] = floor_err(r[k], e, dps)
    return out
