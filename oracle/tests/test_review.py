"""Контрпримеры ревью RV-1.5-1 (R-1.5-1…8) как тесты.

Ожидаемые числа получены независимо от оракула: по известным множителям
(Раус), по явным формулам (нули экспоненциальных сумм, I₁, σ) или прямым
расчётом в mpmath без модулей оракула.
"""
from __future__ import annotations

import json
import random
import subprocess
import sys
from fractions import Fraction as F
from pathlib import Path

import pytest
from mpmath import mp, mpf, mpc

from oracle import poly as P, roots as Rt, routh as Ro, step as St, integral as In
from oracle.expsum import ExpSum, ZeroFinder

ROOT = Path(__file__).resolve().parents[2]


@pytest.fixture(autouse=True)
def _prec():
    with mp.workdps(60):
        yield


def _fr(x):
    return mpf(x.numerator) / x.denominator


# ------------------------------------------------ R-1.5-1: Раус и пары ±s

@pytest.mark.parametrize("p,right,imag", [
    # (s+2)(s−3)(s²+1)(s²+s+4)
    ([1, 0, -2, -10, -27, -10, -24], 1, 2),
    # (s³ − 8s − 3)(s²+1)²
    ([1, 0, -6, -3, -15, -6, -8, -3], 1, 4),
    ([1, 0, 5, 4, 15, 8, 45, 36, 54, 72], 4, 2),
    # классика: нулевая строка; (s+1)(s²+1)²; метод ε без пар
    ([1, 2, 24, 48, -25, -50], 1, 2),
    ([1, 1, 2, 2, 1, 1], 0, 4),
    ([1, 2, 2, 4, 11, 10], 2, 0),
])
def test_routh_review_examples(p, right, imag):
    t = Ro.routh_table(p)
    assert (t["n_right"], t["n_imag"]) == (right, imag)
    assert t["n_left"] == len(p) - 1 - right - imag


def _factor(rng):
    """Множитель с известным числом правых корней и корней на оси."""
    k = rng.randint(0, 9)
    a = F(rng.randint(1, 4))
    b = F(rng.randint(1, 4))
    if k == 0:
        return [F(1), a], (0, 0)                       # s + a
    if k == 1:
        return [F(1), -a], (1, 0)                      # s − a
    if k == 2:
        return [F(1), F(0), a], (0, 2)                 # s² + a
    if k == 3:
        return [F(1), F(0), -a], (1, 0)                # s² − a
    if k == 4:
        return [F(1), b, a], (0, 0)                    # устойчивая пара
    if k == 5:
        return [F(1), -b, a], (2, 0)                   # неустойчивая пара
    if k == 6:
        return [F(1), F(0)], (0, 1)                    # s
    if k == 7:
        return [F(1), F(0), F(0), F(0), a * a], (2, 0)  # s⁴ + a²: ±(1±j)√(a/2)
    if k == 8:
        return [F(1), F(0), 2 * a, F(0), a * a], (0, 4)  # (s² + a)²
    return [F(1), F(0), a + b, F(0), a * b], (0, 4)  # (s²+a)(s²+b)


def test_routh_known_factors():
    """Многочлены из известных множителей (как routh_stress.py ревьюера),
    много корней на мнимой оси и пар ±s. Ожидание — по множителям, без
    численных корней."""
    rng = random.Random(2026)
    for _ in range(400):
        p, R_, I_ = [F(1)], 0, 0
        for _ in range(rng.randint(1, 4)):
            f, (r, i) = _factor(rng)
            p = P.mul(p, f)
            R_ += r
            I_ += i
        t = Ro.routh_table(p)
        assert (t["n_right"], t["n_imag"]) == (R_, I_), P.fmt(p)


def test_routh_reviewer_stress_seed():
    """Ровно генератор routh_stress.py (seed 2026): до правки 3 ошибки из 400."""
    random.seed(2026)

    def factor():
        k = random.randint(0, 7)
        a = F(random.randint(1, 4))
        b = F(random.randint(1, 4))
        if k == 0: return [F(1), a], (0, 0)
        if k == 1: return [F(1), -a], (1, 0)
        if k == 2: return [F(1), F(0), a], (0, 2)
        if k == 3: return [F(1), F(0), -a], (1, 0)
        if k == 4: return [F(1), b, a], (0, 0)
        if k == 5: return [F(1), -b, a], (2, 0)
        if k == 6: return [F(1), F(0)], (0, 1)
        return [F(1), F(0), F(0), F(0), a * a], (2, 0)
    bad = 0
    for _ in range(400):
        m = random.randint(1, 4)
        p, R_, I_ = [F(1)], 0, 0
        for _ in range(m):
            f, (r, i) = factor()
            p = P.mul(p, f)
            R_ += r
            I_ += i
        t = Ro.routh_table(p)
        bad += (t["n_right"], t["n_imag"]) != (R_, I_)
    assert bad == 0


def test_routh_classic_table_kept():
    """Таблица p/g законна, школьная таблица p выдаётся отдельно."""
    t = Ro.routh_table([1, 0, -2, -10, -27, -10, -24])
    assert t["sym_factor"] == P.frac([1, 0, 1])
    assert t["reduced"] == P.frac([1, 0, -3, -10, -24])
    assert t["classic"]["classic_changes"] == 3   # ложный ответ метода ε на p


# --------------------------------------- R-1.5-2: точная устойчивость

def test_roots_on_axis_exact():
    """(s+1)(s²+1): корни ±j с Re = 0 ровно; η и μ нет."""
    rs = Rt.roots([1, 1, 1, 1], 15)
    zs = sorted(Rt.expand(rs), key=lambda z: float(z.imag))
    assert zs[0].real == 0 and zs[2].real == 0
    assert abs(zs[0].imag + 1) < mpf(10) ** -15 and abs(zs[1] + 1) < mpf(10) ** -15
    assert Rt.stability_indices(rs) == (None, None)


@pytest.mark.parametrize("den", [
    [1, 1, 1, 1],                                   # (s+1)(s²+1)
    P.prod([P.frac([1, 2]), P.frac([1, 0, 4]), P.frac([1, 3])]),
    P.mul(P.frac([1, 1]), P.power(P.frac([1, 0, 1]), 2)),   # кратные ±j
])
def test_step_neutral_terminates(den):
    r = St.indicators([1], den, "0.05", 15)
    assert r["status"] == "neutral" and r["stable"] is False
    assert r["y_inf"] is None and r["eta"] is None and r["mu"] is None
    assert "sigma" not in r and "message" in r
    assert St.StepResponse([1], den).stable is False


def test_step_unstable_status():
    r = St.indicators([1], [1, 1, -1], "0.05", 15)
    assert r["status"] == "unstable" and "sigma" not in r


def test_integral_neutral_raises():
    with pytest.raises(ValueError):
        In.integrals([1], [1, 1, 1, 1], dps=15)


def test_cli_step_neutral():
    p = subprocess.run([sys.executable, "-m", "oracle", "step",
                        json.dumps({"dps": 15, "num": [1], "den": [1, 1, 1, 1]})],
                       cwd=ROOT, capture_output=True, text=True, encoding="utf-8",
                       stdin=subprocess.DEVNULL, timeout=60)
    r = json.loads(p.stdout)
    assert p.returncode == 0 and r["status"] == "neutral"


def test_cli_roots_neutral():
    from oracle.cli import run
    r = run("roots", {"dps": 15, "poly": [1, 1, 1, 1]})
    assert r["stable"] is False and r["status"] == "neutral"
    assert r["eta"] is None and r["mu"] is None


# ----------------------------------- R-1.5-3: близкие нули и экстремумы

def _phi_from_eps(alpha):
    """Φ = N/den, h = 1 + sum α_j e^{−jt} (j = 1..n)."""
    n = len(alpha)
    den = P.prod([P.frac([1, j]) for j in range(1, n + 1)])
    N = list(den)
    for j, a in zip(range(1, n + 1), alpha):
        other = P.prod([P.frac([1, i]) for i in range(1, n + 1) if i != j])
        N = P.add(N, P.scale(P.mul([F(1), F(0)], other), a))
    return N, den


def test_grid_miss_I1():
    """grid_miss.py: ε = k·x(x − 0,36)(x − 0,345), x = e^{−t}; нули при
    t = 1,0217 и 1,0642 внутри одного шага сетки 1/12."""
    x1, x2 = F(36, 100), F(345, 1000)
    k = F(-1) / ((1 - x1) * (1 - x2))
    al = [k * x1 * x2, -k * (x1 + x2), k]
    N, den = _phi_from_eps(al)
    assert N == P.frac(["8571/2096", "19905/2096", "6"])
    r = In.integrals(N, den, dps=30)
    # точно: ∫ε = sum α_j (e^{−j a} − e^{−j b})/j, нули — −ln x1, −ln x2
    eps_int = lambda a, b: sum(_fr(c) * (mp.exp(-j * a) - mp.exp(-j * b)) / j
                               for j, c in zip((1, 2, 3), al))
    t1, t2 = -mp.log(_fr(x1)), -mp.log(_fr(x2))
    I1 = abs(eps_int(0, t1)) + abs(eps_int(t1, t2)) + abs(eps_int(t2, mp.inf))
    assert mp.nstr(I1, 11) == "0.25055929946"
    assert r["zeros"] == 2
    assert abs(r["I1"] - I1) <= r["err_I1"]
    assert abs(r["I1"] - I1) < mpf(10) ** -29


def test_grid_miss_sigma_global_max():
    """grid_miss_sigma.py: экстремумы h при t = ln 2; 0,7340; 0,7550,
    глобальный максимум h(ln 2), σ = 326,8 % ровно."""
    X = (F(1, 2), F(48, 100), F(47, 100))
    cub = P.prod([P.frac([1, -x]) for x in X])
    asc = list(reversed(cub))
    base = [asc[j - 1] / j for j in range(1, 5)]
    k = F(-1) / sum(base)
    alpha = [k * b for b in base]
    N, den = _phi_from_eps(alpha)
    assert N == P.frac(["4134/125", "13188/125", "32358/125", "24"])
    h_ln2 = 1 + sum(a * F(1, 2 ** j) for j, a in zip(range(1, 5), alpha))
    sigma = (h_ln2 - 1) * 100
    assert sigma == F(3268, 10)
    r = St.indicators(N, den, "0.05", 30)
    assert abs(r["sigma"] - _fr(sigma)) <= r["err_sigma"]
    assert abs(r["sigma"] - _fr(sigma)) < mpf(10) ** -25
    assert abs(r["t_max"] - mp.log(2)) < mpf(10) ** -25


def test_grid_miss_sigma_second():
    """grid_miss.py, часть 2: три экстремума, два первых близко (0,5 и 0,48)."""
    X = (F(1, 2), F(48, 100), F(3, 10))
    cub = P.prod([P.frac([1, -x]) for x in X])
    asc = list(reversed(cub))
    base = [asc[j - 1] / j for j in range(1, 5)]
    k = F(-1) / sum(base)
    alpha = [k * b for b in base]
    N, den = _phi_from_eps(alpha)
    hv = [1 + sum(a * x ** j for j, a in zip(range(1, 5), alpha)) for x in X]
    sigma = (max(hv) - 1) * 100
    r = St.indicators(N, den, "0.05", 30)
    assert abs(r["sigma"] - _fr(sigma)) < mpf(10) ** -25
    # число экстремумов: 3 (ни один не потерян)
    sr = St.StepResponse(N, den)
    with mp.workdps(45):
        ext = St._extrema(sr, mpf(0), mpf(20), sr.scales()[0])
    assert len(ext) == 3
    for t, x in zip(sorted(ext), sorted(X, reverse=True)):
        assert abs(t + mp.log(_fr(x))) < mpf(10) ** -30


def test_zero_finder_close_pair_and_touch():
    """f = (e^{−t} − a)(e^{−t} − b): нули −ln a, −ln b на расстоянии 10⁻¹²;
    при a = b — касание (двойной нуль без смены знака)."""
    a = mpf("0.5")
    for b, n_expected in ((a * (1 + mpf(10) ** -12), 2), (a, 0)):
        f = ExpSum([(-2, [1], 0), (-1, [-(a + b)], 0), (0, [a * b], 0)])
        zs = ZeroFinder(f).scan(mpf(0), mpf(5), mpf("0.25"))
        crossings = [z for z in zs if z[1] != 0]
        if n_expected:
            assert len(crossings) == n_expected
            assert abs(crossings[0][0] + mp.log(b)) < mpf(10) ** -40
            assert abs(crossings[1][0] + mp.log(a)) < mpf(10) ** -40
            assert [d for _, d in crossings] == [-1, 1]
        else:
            # двойной нуль: на уровне шума округления знак f не определён,
            # поэтому допускаются касания или пара пересечений, но только у ln 2
            assert zs and all(abs(t - mp.log(2)) < mpf(10) ** -25 for t, _ in zs)


def test_zero_finder_complex_close_zeros():
    """Колебательная сумма с парой близких нулей: e^{−t}·(cos 3t − c), c близко к 1."""
    c = 1 - mpf(10) ** -16
    # cos 3t = Re e^{3jt}
    f = ExpSum([(mpc(-1, 3), [1], 0), (-1, [-c], 0)])
    zs = [z for z in ZeroFinder(f).scan(mpf("0.1"), mpf(4), mpf("0.3")) if z[1] != 0]
    # cos 3t = c: 3t = 2πk ± acos(c), k = 1
    d = mp.acos(c)
    exp = [(2 * mp.pi - d) / 3, (2 * mp.pi + d) / 3]
    assert len(zs) == 2
    for (t, _), e in zip(zs, exp):
        assert abs(t - e) < mpf(10) ** -40


# ------------------------------------------ R-1.5-4: близкие корни

@pytest.mark.parametrize("p,dps,true", [
    (P.prod([P.frac([1, -1]), P.frac([1, -1 - F(1, 10 ** 20)]), P.frac([1, -1 + F(1, 10 ** 20)])]),
     30, [1, 1 + F(1, 10 ** 20), 1 - F(1, 10 ** 20)]),
    (P.mul(P.frac([1, 1]), P.frac([1, 1 + F(1, 10 ** 40)])), 50, [-1, -1 - F(1, 10 ** 40)]),
])
def test_roots_close_accuracy(p, dps, true):
    rs = Rt.roots(p, dps)
    assert all(d["accurate"] for d in rs)
    for d in rs:
        e = min(abs(d["z"] - _fr(F(x))) for x in true)
        assert e <= d["err"]
        # ВН-02: err включает половину единицы последнего напечатанного знака
        assert d["err"] <= 6 * abs(d["z"]) * mpf(10) ** -dps


def test_roots_mpf_flag():
    """Приближённые коэффициенты (p+1)³: точность ограничена входом — признак."""
    rs = Rt.roots([mpf(1), mpf(3), mpf(3), mpf(1)], 30)
    assert not any(d["accurate"] for d in rs)


# --------------------------------------------- R-1.5-6: ошибки CLI

@pytest.mark.parametrize("arg", ["{bad", "[1, 2]", "@no_such_file.json"])
def test_cli_bad_input_json(arg):
    p = subprocess.run([sys.executable, "-m", "oracle", "roots", arg], cwd=ROOT,
                       capture_output=True, text=True, encoding="utf-8",
                       stdin=subprocess.DEVNULL)
    assert p.returncode == 2
    assert "error" in json.loads(p.stdout)
    assert "Traceback" not in p.stderr


def test_cli_type_error_json():
    p = subprocess.run([sys.executable, "-m", "oracle", "roots", json.dumps({"poly": [True, 1]})],
                       cwd=ROOT, capture_output=True, text=True, encoding="utf-8",
                       stdin=subprocess.DEVNULL)
    assert p.returncode == 2 and "error" in json.loads(p.stdout)


# ---------------------------------- R-1.5-8: близкие границы устойчивости

def test_critical_gain_close_boundaries():
    """D = s² + (K−1)(K−1−10⁻³⁰)(K−3)s + 1: устойчиво на (1; 1 + 10⁻³⁰) и K > 3.
    Две границы на расстоянии 10⁻³⁰ не сливаются."""
    e = F(1, 10 ** 30)
    D = lambda k: [F(1), (k - 1) * (k - 1 - e) * (k - 3), F(1)]
    r = Ro.critical_gain(D, 1 + e / 2)
    assert r["k_cr"] == 1 + e
    assert len(r["candidates"]) == 3
    assert len(r["intervals"]) == 2
    r = Ro.critical_gain(D, F(0))
    assert r["k_cr"] is None


def test_critical_gain_irrational_close():
    """Δ = (K − 2)² − 2·10⁻⁶⁰: границы 2 ± √2·10⁻³⁰ (иррациональные)."""
    e = F(1, 10 ** 30)
    D = lambda k: [F(1), (k - 2) ** 2 - 2 * e * e, F(1)]
    r = Ro.critical_gain(D, F(0), dps=50)
    with mp.workdps(80):
        exact = 2 - mp.sqrt(2) * _fr(e)
        assert abs(r["k_cr"] - exact) <= r["err"] + mpf(10) ** -50
        assert r["err"] < mpf(10) ** -50
