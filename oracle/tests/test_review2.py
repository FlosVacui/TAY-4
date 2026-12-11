"""Контрпримеры ревью RV-1.5-2 (R-1.5-9, R-1.5-10) как тесты.

Ожидаемые числа получены без модулей оракула: h(t) = 1 + Σ a_j x^j,
x = e^{−t}, с w ∝ x·q(x) и известными корнями q; σ, I₁ и нули считаются
в дробях или прямо по формулам. Скрипты ревьюера (multi_zero.py, zf_stress.py,
multi_zero_I1.py, near_axis2.py) — локальные, в репозиторий не входят.
"""
from __future__ import annotations

from collections import Counter
from fractions import Fraction as F

import pytest
from mpmath import mp, mpf

from oracle import poly as P, roots as Rt, step as St, integral as In
from oracle.expsum import ExpSum, ZeroFinder


@pytest.fixture(autouse=True)
def _prec():
    with mp.workdps(50):
        yield


def _fr(x):
    return mpf(x.numerator) / x.denominator


def _pmul(a, b):  # по возрастанию степеней
    r = [F(0)] * (len(a) + len(b) - 1)
    for i, x in enumerate(a):
        for j, y in enumerate(b):
            r[i + j] += x * y
    return r


def _build(qroots):
    """Как multi_zero.py: q = Π(x − r), a_j = k·q_{j−1}/j, h(0) = 0
    (k = 1, если Σ q_{j−1}/j = 0). Возвращает a, N, D (по убыванию)."""
    q = [F(1)]
    for r in qroots:
        q = _pmul(q, [-r, F(1)])
    base = [q[j - 1] / j for j in range(1, len(q) + 1)]
    k = F(-1) / sum(base) if sum(base) != 0 else F(1)
    a = [k * b for b in base]
    n = len(a)
    D = P.prod([P.frac([1, j]) for j in range(1, n + 1)])
    N = list(D)
    for j in range(1, n + 1):
        other = P.prod([P.frac([1, i]) for i in range(1, n + 1) if i != j])
        N = P.add(N, P.scale(P.mul([F(1), F(0)], other), a[j - 1]))
    return a, N, D


def _sigma_true(a, qroots):
    """σ = max(h(x) − 1)·100 % по корням q нечётной кратности (смена знака w)."""
    hv = [1 + sum(c * x ** (j + 1) for j, c in enumerate(a))
          for x, m in Counter(qroots).items() if m % 2 == 1]
    return max([(v - 1) * 100 for v in hv] + [F(0)])


# ------------------------------------- R-1.5-9: кратные нули w(t) и ε(t)

def test_sigma_reviewer_quadruple_zero():
    """Пример ревьюера: w ∝ x(x − 1/2)⁴(x − 1/5). Раньше — RuntimeError
    за 425 с. σ = 22604/1125 % при t = ln 5; h(ln 2) = 43/36 — перегиб."""
    N = P.frac([0, "40/3", "430/3", "2260/3", "5090/3", "6580/3", 720])
    D = P.prod([P.frac([1, j]) for j in range(1, 7)])
    a, N2, D2 = _build([F(1, 2)] * 4 + [F(1, 5)])
    assert P.trim(N) == P.trim(N2) and D == D2
    assert 1 + sum(c * F(1, 2) ** (j + 1) for j, c in enumerate(a)) == F(43, 36)
    sigma = F(22604, 1125)
    assert _sigma_true(a, [F(1, 2)] * 4 + [F(1, 5)]) == sigma
    r = St.indicators(N, D, "0.05", 30)
    assert abs(r["sigma"] - _fr(sigma)) <= r["err_sigma"]
    assert abs(r["sigma"] - _fr(sigma)) < mpf(10) ** -28
    assert abs(r["t_max"] - mp.log(5)) <= r["err_t_max"]
    assert abs(r["t_max"] - mp.log(5)) < mpf(10) ** -28


@pytest.mark.parametrize("qroots", [
    [F(1, 2)] * 2 + [F(1, 5)],
    [F(1, 2)] * 3,
    [F(1, 2)] * 3 + [F(1, 5)],
    [F(1, 2)] * 5,              # раньше — RuntimeError за 398 с
])
def test_sigma_reviewer_multiple_zeros(qroots):
    """multi_zero.py: остальные случаи (кратность 2, 3, 5)."""
    a, N, D = _build(qroots)
    sigma = _sigma_true(a, qroots)
    r = St.indicators(N, D, "0.05", 30)
    assert abs(r["sigma"] - _fr(sigma)) <= r["err_sigma"]
    assert abs(r["sigma"] - _fr(sigma)) < mpf(10) ** -28


@pytest.mark.parametrize("m", [2, 3, 4])
def test_extrema_count_multiple_zero(m):
    """Экстремумы h (нули w) при w ∝ x(x − 1/2)^m(x − 1/5): ровно два
    кандидата — у ln 2 (касание при чётной m, нуль при нечётной) и ln 5."""
    a, N, D = _build([F(1, 2)] * m + [F(1, 5)])
    sr = St.StepResponse(N, D)
    with mp.workdps(45):
        ext = sorted(St._extrema(sr, mpf(0), mpf(20), sr.scales()[0]))
        assert len(ext) == 2
        assert abs(ext[0] - mp.log(2)) < mpf(10) ** (-40 // m + 2)
        assert abs(ext[1] - mp.log(5)) < mpf(10) ** -35


def _poly_in_x(roots_x, lam=-1):
    """f(t) = Π(x − r), x = e^{λt}: сумма e^{jλt}."""
    c = [mpf(1)]
    for r in roots_x:
        nc = [mpf(0)] * (len(c) + 1)
        for i, a in enumerate(c):
            nc[i + 1] += a
            nc[i] -= a * r
        c = nc
    return ExpSum([(j * lam, [cj], 0) for j, cj in enumerate(c)])


def _split(zs):
    return [z for z in zs if z[1] != 0], [z for z in zs if z[1] == 0]


@pytest.mark.parametrize("m", [2, 3, 4, 5, 6, 7, 8])
def test_zero_finder_multiplicity(m):
    """zf_stress.py: (x − 1/2)^m (x − 0,1). Нечётная m — нуль у ln 2 и ln 10,
    чётная — касание у ln 2 и нуль у ln 10. Раньше при m = 3 — 675
    пересечений и 1220 касаний, при m ≥ 4 — RuntimeError."""
    f = _poly_in_x([mpf("0.5")] * m + [mpf("0.1")])
    zs = ZeroFinder(f).scan(mpf(0), mpf(6), mpf("0.25"))
    cr, tg = _split(zs)
    if m % 2:
        assert len(cr) == 2 and not tg
        assert [d for _, d in cr] == [-1, 1]
        t2 = cr[0][0]
    else:
        assert len(cr) == 1 and len(tg) == 1
        t2 = tg[0][0]
    # кратный нуль известен лишь до ширины полосы шума ~ (10^-45)^(1/m)
    assert abs(t2 - mp.log(2)) < mpf(10) ** (-45 // m + 2)
    assert abs(cr[-1][0] - mp.log(10)) < mpf(10) ** -40


def test_zero_finder_noise_band_rules():
    """zf_stress.py: нули внутри одной полосы шума сливаются, чётность
    смен знака сохраняется; нули дальше полосы различаются."""
    L = mp.log
    scan = lambda f, b: _split(ZeroFinder(f).scan(mpf(0), mpf(b), mpf("0.25")))
    # двойной нуль и простой на 10⁻¹⁰: касание + нуль
    x3 = mpf("0.5") * (1 + mpf("1e-10"))
    cr, tg = scan(_poly_in_x([mpf("0.5"), mpf("0.5"), x3]), 5)
    assert len(cr) == 1 and len(tg) == 1
    assert abs(cr[0][0] + L(x3)) < mpf(10) ** -30 and abs(tg[0][0] - L(2)) < mpf(10) ** -15
    # три нуля с шагом 10⁻²⁰ — в одной полосе: один нуль
    xs = [mpf("0.5") * (1 + k * mpf("1e-20")) for k in range(3)]
    cr, tg = scan(_poly_in_x(xs), 5)
    assert len(cr) == 1 and not tg and abs(cr[0][0] + L(xs[1])) < mpf(10) ** -14
    # три нуля с шагом 10⁻¹² — различаются
    xs = [mpf("0.5") * (1 + k * mpf("1e-12")) for k in range(3)]
    cr, tg = scan(_poly_in_x(xs), 5)
    assert len(cr) == 3 and not tg
    assert all(abs(t + L(x)) < mpf(10) ** -25 for (t, _), x in zip(cr, sorted(xs, reverse=True)))
    # e^{−t}(t − 1)²(t − 1 − 10⁻²⁰): один нуль у 1
    q = [mpf(1)]
    for r in (1, 1, 1 + mpf("1e-20")):
        nq = [mpf(0)] * (len(q) + 1)
        for i, a in enumerate(q):
            nq[i + 1] += a
            nq[i] -= a * r
        q = nq
    cr, tg = scan(ExpSum([(mpf(-1), q, 0)]), 5)
    assert len(cr) == 1 and not tg and abs(cr[0][0] - 1) < mpf(10) ** -14
    # пара на 10⁻³⁰: касание (нулей ближе полосы шума не различить)
    cr, tg = scan(_poly_in_x([mpf("0.5"), mpf("0.5") * (1 + mpf("1e-30"))]), 5)
    assert not cr and len(tg) == 1 and abs(tg[0][0] - L(2)) < mpf(10) ** -22


@pytest.mark.parametrize("m", [2, 3, 4])
def test_I1_multiple_zero(m):
    """multi_zero_I1.py: ε = x(x − 1/2)^m(x − 1/5); число нулей со сменой
    знака — 1 при чётной m и 2 при нечётной (раньше при m = 2 — 3)."""
    q = [F(1)]
    for r in [F(1, 2)] * m + [F(1, 5)]:
        q = _pmul(q, [-r, F(1)])
    al = q                                  # ε = Σ al_{j−1} x^j, j = 1..n
    N, den = _phi_eps(al)
    E = lambda a, b: sum(_fr(c) * (mp.exp(-j * a) - mp.exp(-j * b)) / j
                         for j, c in zip(range(1, len(al) + 1), al))
    pts = [0, mp.log(5), mp.inf] if m % 2 == 0 else [0, mp.log(2), mp.log(5), mp.inf]
    I1 = sum(abs(E(a, b)) for a, b in zip(pts[:-1], pts[1:]))
    r = In.integrals(N, den, dps=30)
    assert r["zeros"] == len(pts) - 2
    assert abs(r["I1"] - I1) <= r["err_I1"]
    assert abs(r["I1"] - I1) < mpf(10) ** -30


def _phi_eps(al):
    """Сигнал num/(den·s) с y∞ = 1 и y − y∞ = Σ al_{j−1} e^{−jt}."""
    n = len(al)
    den = P.prod([P.frac([1, j]) for j in range(1, n + 1)])
    N = list(den)
    for j in range(1, n + 1):
        other = P.prod([P.frac([1, i]) for i in range(1, n + 1) if i != j])
        N = P.add(N, P.scale(P.mul([F(1), F(0)], other), al[j - 1]))
    return N, den


# --------------------------------------- R-1.5-10: погрешность η и μ

@pytest.mark.parametrize("e", [60, 400])
def test_cli_roots_eta_err_near_axis(e):
    """near_axis2.py: (s+1)((s+10^−e)²+1), dps = 30. Раньше η давалась без
    погрешности и верными были 6 знаков из 30. Теперь точность корней
    поднимается до err ≤ 10^−dps·|Re z|, и выдаются err_eta, err_mu."""
    from oracle.cli import run
    a = F(1, 10 ** e)
    p = [F(1), 1 + 2 * a, a * a + 1 + 2 * a, a * a + 1]
    r = run("roots", {"dps": 30, "poly": [str(c) for c in p]})
    with mp.workdps(e + 80):
        eta, ee = mpf(r["eta"]), mpf(r["err_eta"])
        mu, em = mpf(r["mu"]), mpf(r["err_mu"])
        eta_t = mpf(10) ** -e
        mu_t = mpf(10) ** e          # |Im/Re| = 1/a
        # ВН-02: err включает половину единицы последнего напечатанного
        # знака (до 5·10^−dps относительно), поэтому граница — 6·10^−dps
        assert abs(eta - eta_t) <= ee and ee <= 6 * eta_t * mpf(10) ** -30
        assert abs(mu - mu_t) <= em and em <= mu_t * mpf(10) ** -29
        # в ответе — уточнённые корни: Re у пары верна до dps знаков (err_re;
        # общий err круга вокруг z определяется округлением печати Im ≈ 1)
        for d in r["roots"]:
            re, er = mpf(d["z"]["re"]), mpf(d["err_re"])
            true_re = -1 if re < mpf("-0.5") else -eta_t
            assert abs(re - true_re) <= er and er <= 6 * abs(true_re) * mpf(10) ** -30
    assert r["status"] == "stable"


def test_roots_indices_err_bounds():
    """Оценки err_eta, err_mu строгие: истина внутри при грубых кругах.
    (s+1)(s²+2s+5): η = 1, μ = 2; при погрешности корней 10⁻³ истина
    должна лежать внутри."""
    p = P.mul(P.frac([1, 1]), P.frac([1, 2, 5]))
    rs = Rt.roots(p, 30)
    # ВН-02: радиусы кругов берутся из err_method (без округления печати)
    for d in rs:
        d["err"] = d["err_method"] = mpf("1e-3")
    eta, mu, ee, em = Rt.stability_indices_err(rs, True)
    assert abs(eta - 1) <= ee and abs(mu - 2) <= em
    assert ee == mpf("1e-3") and em < mpf("0.01")
    # круг задевает ось — μ не ограничена
    for d in rs:
        d["err"] = d["err_method"] = mpf(2)
    assert Rt.stability_indices_err(rs, True)[3] == mp.inf


def test_cli_roots_neutral_no_err():
    from oracle.cli import run
    r = run("roots", {"dps": 15, "poly": [1, 1, 1, 1]})
    assert r["eta"] is None and r["err_eta"] is None and r["err_mu"] is None
