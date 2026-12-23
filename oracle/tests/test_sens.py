"""Чувствительность S_p (ключ «sp», модуль sens; ОД-2, ПД-4 tolerances.md).

Ожидания независимы от модулей оракула: аналитические производные и
конечные разности по формулам mpmath с другим шагом (10^-12 вместо 10^-20).
"""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

import pytest
from mpmath import mp, mpf, mpc

from oracle.cli import run

ROOT = Path(__file__).resolve().parents[2]
UC03 = {"W": {"num": ["A"], "den_factors": [["0.73", 1], ["0.37", 1]]}, "R": {"den": ["1.17", 1]}}
UC03_T = ("1.17", "0.73", "0.37")


@pytest.fixture(autouse=True)
def _prec():
    with mp.workdps(40):
        yield


def _run(cmd, **req):
    req.setdefault("dps", 20)
    req.setdefault("sp", True)
    return run(cmd, req)


def _close(got, want, tol="1e-8"):
    assert isinstance(got, str), got
    got, want = mpf(got), mpf(want)
    assert abs(got - want) <= mpf(tol) * max(abs(want), mpf("1e-15")), (got, want)


def _fd(f, *args, h=mpf("1e-12")):
    """Σ|∂f/∂ln p| центральной разностью с шагом 10^-12 (в оракуле 10^-20)."""
    ps = [mpf(a) for a in args]
    tot = mpf(0)
    for i, p in enumerate(ps):
        up, dn = list(ps), list(ps)
        up[i], dn[i] = p * (1 + h), p * (1 - h)
        tot += abs(f(*up) - f(*dn)) / (2 * h)
    return tot


def _undef(x, *codes):
    assert isinstance(x, dict) and x["undefined"] in codes and x["message"], x


# ------------------------------------------------ аналитические производные

def test_freq_aperiodic():
    """W = K/(Tp + 1): x = ωT, S(ln A) = 1 + 2x²/(1 + x²), S(φ) = 2x/(1 + x²)."""
    K, T, w = mpf("1.7"), mpf("0.3"), mpf("2.1")
    x = w * T
    A = K / mp.sqrt(1 + x * x)
    r = _run("freq", num=["1.7"], den=["0.3", 1], omega=["2.1"])
    p = r["points"][0]
    q = x * x / (1 + x * x)
    _close(p["sp"]["A"], A * (1 + 2 * q))
    _close(p["sp"]["L"], 20 / mp.ln(10) * (1 + 2 * q))
    _close(p["sp"]["phi_deg"], 2 * x / (1 + x * x) * 180 / mp.pi)
    _close(p["sp"]["U"], K / (1 + x * x) * (1 + 4 * q))
    # V = −Kx/(1 + x²), x·dV/dx = −Kx(1 − x²)/(1 + x²)²
    _close(p["sp"]["V"], K * x / (1 + x * x) * (1 + 2 * abs(1 - x * x) / (1 + x * x)))
    # доля ω: производная по ω = sp_by_omega/ω, остаток — S_p при фиксированной ω
    _close(p["sp_by_omega"]["A"], A * q)
    _close(p["sp_by_omega"]["phi_deg"], x / (1 + x * x) * 180 / mp.pi)
    assert r["sp_info"]["inputs"] == ["num[0]", "den[0]", "omega"]
    assert r["sp_info"]["excluded"] == ["den[1]"]


def test_freq_delay_phase():
    """Запаздывание вносит в S(φ) при фиксированной ω ровно ωτ (таблица 5.1)."""
    a = _run("freq", num=["1.7"], den=["0.3", 1], omega=["2.1"])["points"][0]
    b = _run("freq", num=["1.7"], den=["0.3", 1], tau="0.9", omega=["2.1"])["points"][0]
    fixed = [mpf(p["sp"]["phi_deg"]) - mpf(p["sp_by_omega"]["phi_deg"]) for p in (a, b)]
    _close(mp.nstr(fixed[1] - fixed[0], 15), mpf("2.1") * mpf("0.9") * 180 / mp.pi)
    _close(b["sp"]["A"], a["sp"]["A"])


def test_freq_points_are_separate():
    """Все ω возмущаются разом, но каждая точка — как посчитанная отдельно."""
    ws = ["0.1", "1", "2.7"]
    many = _run("freq", num=["1.7"], den=["0.3", 1], omega=ws)["points"]
    for w, p in zip(ws, many):
        assert p == _run("freq", num=["1.7"], den=["0.3", 1], omega=[w])["points"][0]


def test_margins_aperiodic():
    """W = K/(Tp + 1): ωс = x/T, x = √(K² − 1); γ = π − arctg x."""
    K, T = mpf("2.3"), mpf("0.7")
    x = mp.sqrt(K * K - 1)
    r = _run("margins", num=["2.3"], den=["0.7", 1])
    c = r["crossover"][0]
    _close(c["sp_omega"], x / T + K * K / (x * T))
    _close(c["sp_phi_deg"], 180 / mp.pi / x)
    _close(r["sp_phase_margin_deg"], 180 / mp.pi / x)
    _close(r["sp_tau_cr"], _fd(lambda k, t: (mp.pi - mp.atan(mp.sqrt(k * k - 1))) * t
                               / mp.sqrt(k * k - 1), K, T))


def test_margins_delay():
    """ω₁₈₀ при запаздывании: arctg(Tω) + ωτ = π, производные — по теореме о неявной функции."""
    K, T, tau = mpf("2.3"), mpf("0.7"), mpf("0.9")
    r = _run("margins", num=["2.3"], den=["0.7", 1], tau="0.9")
    pc = r["phase_crossover"][0]
    w = mpf(pc["omega"])
    a = T / (1 + (T * w) ** 2)
    dw_T, dw_tau = -a * w / (a + tau), -tau * w / (a + tau)
    _close(pc["sp_omega"], abs(dw_T) + abs(dw_tau))
    # ln(1/A) = ½ln(1 + (Tω)²) − ln K
    q = (T * w) ** 2 / (1 + (T * w) ** 2)
    S = 1 + abs(q * (1 + dw_T / w)) + abs(q * dw_tau / w)
    _close(r["sp_gain_margin"], S * mpf(r["gain_margin"]))
    _close(r["sp_gain_margin_db"], S * 20 / mp.ln(10))


def test_oscillator():
    """1/(T²p² + 2ξTp + 1), T и ξ — буквы: η, μ, M, ωр, σ, tмакс по формулам."""
    T, z = mpf("0.7"), mpf("0.3")
    den = ["T*T", "2*X*T", 1]
    par = {"T": "0.7", "X": "0.3"}
    s2 = 1 - z * z
    r = _run("roots", poly=den, params=par)
    _close(r["sp_eta"], 2 * z / T)
    _close(r["sp_mu"], 1 / (z * mp.sqrt(s2)))
    for d in r["roots"]:
        _close(d["sp_re"], 2 * z / T)
        _close(d["sp_im"], mp.sqrt(s2) / T + z * z / (T * mp.sqrt(s2)))
        # |z| = 1/T; dz/dlnξ = (−ξ ± jξ²/√(1−ξ²))/T
        _close(d["sp"], 1 / T + z / (T * mp.sqrt(s2)))
    r = _run("peak", num=[1], den=den, params=par)
    c2 = 1 - 2 * z * z
    _close(r["sp_omega_r"], mp.sqrt(c2) / T + 2 * z * z / (T * mp.sqrt(c2)))
    _close(r["sp_M"], 1 / (2 * z * mp.sqrt(s2)) * c2 / s2)
    assert mpf(r["sp_A0"]) == 0
    r = _run("step", num=[1], den=den, params=par, times=["0.9"])
    sg = 100 * mp.exp(-mp.pi * z / mp.sqrt(s2))
    _close(r["sp_sigma"], sg * mp.pi * z / s2 ** mpf("1.5"))
    _close(r["sp_h_max"], sg / 100 * mp.pi * z / s2 ** mpf("1.5"))
    _close(r["sp_t_max"], mp.pi * T / mp.sqrt(s2) * (1 + z * z / s2))
    _close(r["sp_eta"], 2 * z / T)
    assert mpf(r["sp_y_inf"]) == 0 and mpf(r["sp_h0"]) == 0

    def h(t, T, z, order=0):
        lam = mpc(-z, mp.sqrt(1 - z * z)) / T
        c = -mpc(0, 1) * lam.conjugate() / (2 * lam.imag)     # h = 1 + 2Re(c e^{λt})
        return (order == 0) + 2 * (c * lam ** order * mp.exp(lam * t)).real
    assert abs(h(mpf(0), T, z)) < mpf("1e-35")
    _close(r["curve"][0]["sp_h"], _fd(h, "0.9", T, z))
    _close(r["curve"][0]["sp_w"], _fd(lambda t, a, b: h(t, a, b, 1), "0.9", T, z))
    t_r = mpf(r["t_r"])
    side = 1 if h(t_r, T, z) > 1 else -1
    _close(r["sp_t_r"], _fd(lambda a, b, d: mp.findroot(
        lambda t: side * (h(t, a, b) - 1) - d, t_r), T, z, "0.05"))


def test_integral_second_order():
    """W = 1/(p(T²p + 2ξT)): I₂ = T/(4ξ) + Tξ."""
    T, z = mpf("0.7"), mpf("0.45")
    r = _run("integral", scheme={"W": {"num": [1], "den": ["T*T", "2*X*T", 0]}},
             params={"T": "0.7", "X": "0.45"}, T="3.3")
    fin = mpf(r["sp_I2"])
    assert fin > 0
    r = _run("integral", scheme={"W": {"num": [1], "den": ["T*T", "2*X*T", 0]}},
             params={"T": "0.7", "X": "0.45"})
    _close(r["sp_I2"], T / (4 * z) + T * z + abs(T * z - T / (4 * z)))


def test_integral_sign_change():
    """ε = [(c−a)e^{−at} − (c−b)e^{−bt}]/(b−a) меняет знак один раз: I₁, I₂ по формулам."""
    # W = (n1 p + n0)/(p(p + c)); полюса — корни p² + (n1 + c)p + n0
    def parts(n1, n0, c):
        s, d = n1 + c, mp.sqrt((n1 + c) ** 2 - 4 * n0)
        a, b = (s - d) / 2, (s + d) / 2
        return a, b, (c - a) / (b - a), -(c - b) / (b - a)

    def I1(n1, n0, c, Te=None):
        a, b, p, q = parts(n1, n0, c)
        F = lambda t: -p / a * mp.exp(-a * t) - q / b * mp.exp(-b * t)
        t0 = mp.ln(-q / p) / (b - a)
        end = F(Te) if Te is not None else mpf(0)
        return abs(F(t0) - F(mpf(0))) + abs(end - F(t0))

    def I2(n1, n0, c, Te=None):
        a, b, p, q = parts(n1, n0, c)
        F = lambda t: -(p * p / (2 * a) * mp.exp(-2 * a * t) + 2 * p * q / (a + b) * mp.exp(-(a + b) * t)
                        + q * q / (2 * b) * mp.exp(-2 * b * t))
        return (F(Te) if Te is not None else mpf(0)) - F(mpf(0))

    args = ("2.95", "2.53", "0.45")
    sch = {"W": {"num": [args[0], args[1]], "den": [1, args[2], 0]}}
    r = _run("integral", scheme=sch)
    _close(r["I1"], I1(*map(mpf, args)), "1e-18")
    _close(r["sp_I1"], _fd(I1, *args))
    _close(r["sp_I2"], _fd(I2, *args))
    r = _run("integral", scheme=sch, T="4.1")
    _close(r["I1"], I1(*map(mpf, args), mpf("4.1")), "1e-18")
    _close(r["sp_I1"], _fd(I1, *args, "4.1"))
    _close(r["sp_I2"], _fd(I2, *args, "4.1"))
    assert "T" in r["sp_info"]["inputs"]


# ------------------------------------- UC-03: разности с другим шагом

def _k_star(a, b, c):
    return (a + b) * (a + c) * (b + c) / (a * b * c)


def test_uc03_margins_and_critical_gain():
    """Числа примеров 2 и 5 tolerances.md (S_p(ωс) = 2,674; S_p(φ) при
    фиксированной ω = 1,343 рад; S_p(Kкр) = 8,62) и формулы Kкр, ω₁₈₀."""
    r = _run("critical_gain", scheme=UC03)
    _close(r["sp_k_cr"], _fd(_k_star, *UC03_T))
    _close(r["sp_k_cr"], "8.62", "1e-3")
    w180 = lambda a, b, c: mp.sqrt((a + b + c) / (a * b * c))
    _close(r["sp_omega_cr"][0], _fd(w180, *UC03_T))
    m = _run("margins", scheme=UC03, params={"A": "4.0740"})
    pc = m["phase_crossover"][0]
    _close(pc["sp_omega"], _fd(w180, *UC03_T))
    _close(pc["sp_gain_margin"], _fd(lambda a, b, c, k: _k_star(a, b, c) / k, *UC03_T, "4.0740"))
    _close(m["crossover"][0]["sp_omega"], "2.674", "2e-4")
    p = _run("freq", scheme=UC03, params={"A": "4.0740"}, omega=[m["crossover"][0]["omega"]])["points"][0]
    fixed = (mpf(p["sp"]["phi_deg"]) - mpf(p["sp_by_omega"]["phi_deg"])) * mp.pi / 180
    _close(mp.nstr(fixed, 15), "1.343", "4e-4")


def test_uc03_step_roots():
    """Корни, σ, tмакс, tр — своё разложение по корням mp.polyroots, шаг 10^-12."""
    r = _run("step", scheme=UC03, params={"A": "4.0740"})
    rr = _run("roots", scheme=UC03, params={"A": "4.0740"})

    def modal(a, b, c, k):
        d = [a * b * c, a * b + a * c + b * c, a + b + c, 1 + k]
        zs = mp.polyroots(d, maxsteps=200, extraprec=200)
        dd = lambda s: (3 * d[0] * s + 2 * d[1]) * s + d[2]
        return k, d[3], [(z, k / (z * dd(z))) for z in zs]

    def h(m, t, order=0):
        k, d3, ts = m
        v = sum(c * z ** order * mp.exp(z * t) for z, c in ts)
        return mp.re(v) + (k / d3 if order == 0 else 0)

    args = (*UC03_T, "4.0740")
    tm, tr = mpf(r["t_max"]), mpf(r["t_r"])

    def tmax(*p):
        m = modal(*p)
        return mp.findroot(lambda t: h(m, t, 1), tm)

    def sigma(*p):
        m = modal(*p)
        yi = p[3] / (1 + p[3])
        return 100 * (h(m, mp.findroot(lambda t: h(m, t, 1), tm)) - yi) / yi

    m0 = modal(*map(mpf, args))
    y0 = mpf(r["y_inf"])
    side = 1 if h(m0, tr) > y0 else -1

    def t_r(a, b, c, k, d):
        m = modal(a, b, c, k)
        yi = k / (1 + k)
        return mp.findroot(lambda t: side * (h(m, t) / yi - 1) - d, tr)

    _close(r["sp_t_max"], _fd(tmax, *args))
    _close(r["sp_sigma"], _fd(sigma, *args))
    _close(r["sp_t_r"], _fd(t_r, *args, "0.05"))
    _close(r["sp_y_inf"], y0 / (1 + mpf("4.0740")))
    for d in rr["roots"]:
        z0 = mpc(d["z"]["re"], d["z"]["im"])
        near = lambda *p: min((z for z, _c in modal(*p)[2]), key=lambda z: abs(z - z0))
        _close(d["sp"], _fd(near, *args))
        _close(d["sp_im"], _fd(lambda *p: mp.im(near(*p)), *args))


def test_peak_several_delays():
    """Φ = K/(Tp + K e^{−τp}): у вершины ∂|Φ|/∂ω = 0, поэтому S_p(Amax) — сумма
    частных производных при фиксированной ωр; ωр — корень производной."""
    args = ("1.3", "0.9", "0.4")
    r = _run("peak", scheme={"W": {"num": ["1.3"], "den": ["0.9", 0]}, "H": {"num": [1], "tau": "0.4"}},
             wmax=5)
    wr = mpf(r["omega_r"])
    A = lambda w, k, t, tau: abs(k / (mpc(0, w * t) + k * mp.expj(-w * tau)))
    _close(r["sp_Amax"], _fd(lambda *p: A(wr, *p), *args))
    _close(r["sp_omega_r"], _fd(lambda *p: mp.findroot(
        lambda w: mp.diff(lambda x: A(x, *p) ** 2, w), wr), *args), "1e-6")


# ----------------------------------------------- производной нет

def test_multiple_root():
    r = _run("roots", poly=["1", "2.2", "1.21"])
    d = r["roots"][0]
    assert d["mult"] == 2
    for k in ("sp", "sp_re", "sp_im"):
        _undef(d[k], "multiple_root")
    _undef(r["sp_eta"], "branch_point")
    # простой корень рядом с кратным остаётся с числом: (p + 1,1)²(p + 3)
    r = _run("roots", poly=["1", "5.2", "7.81", "3.63"])
    simple, = [d for d in r["roots"] if d["mult"] == 1]
    # |∂z/∂a_k| = |z|^k/|P'(z)|, P'(−3) = 1,9²
    want = (mpf("5.2") * 9 + mpf("7.81") * 3 + mpf("3.63")) / mpf("1.9") ** 2
    _close(simple["sp"], want)


def test_multiplicity_preserved():
    """(Ap + 1)² от буквы A: корень двойной при любом A, производная есть."""
    r = _run("roots", poly=["A**2", "2*A", 1], params={"A": "0.7"})
    assert r["roots"][0]["mult"] == 2
    _close(r["roots"][0]["sp"], 1 / mpf("0.7"))
    _close(r["sp_eta"], 1 / mpf("0.7"))
    # единицы тоже вход: корень распадается
    r = _run("roots", poly=["A**2", "2*A", 1], params={"A": "0.7"}, sp="all")
    _undef(r["roots"][0]["sp"], "multiple_root")


def test_close_simple_roots():
    """Корни −1 и −1 − 10^-15: производная есть, но шаг 10^-20 для неё велик:
    работает второй проход (10^-40). |∂z/∂a_k|·|a_k| = |a_k z^k|/|P'(z)|."""
    d = mpf(10) ** -15
    r = _run("roots", poly=["1.1", "2.2000000000000011", "1.1000000000000011"])
    for it in r["roots"]:
        z = mpf(it["z"]["re"])
        want = mpf("1.1") * (z * z + abs(z) * (2 + d) + 1 + d) / (mpf("1.1") * d)
        _close(it["sp"], want)


def test_eta_kink():
    """(p + 0,3)(p² + 0,6p + 1,3): Re корней равны, у η = min|Re| излом; сами
    корни простые, их S_p есть."""
    r = _run("roots", poly=["1", "0.9", "1.48", "0.39"])
    _undef(r["sp_eta"], "kink")
    assert all(mpf(d["sp"]) > 0 for d in r["roots"]) and mpf(r["sp_mu"]) > 0


def test_resonance_threshold():
    """0,98p² + 1,4p + 1: 1,4² = 2·0,98, ωр = 0 на границе появления резонанса;
    ωр ~ √δ. M там гладкая с нулевой производной."""
    r = _run("peak", num=[1], den=["0.98", "1.4", 1])
    assert mpf(r["omega_r"]) == 0
    _undef(r["sp_omega_r"], "branch_point")
    assert mpf(r["sp_M"]) == 0


def test_tangent_crossover():
    """0,96/(1,21p² + 1,32p + 1): max|W| = 1 точно (ξ = 0,6), АЧХ касается уровня 1."""
    r = _run("margins", num=["0.96"], den=["1.21", "1.32", 1])
    c, = r["crossover"]
    _undef(c["sp_omega"], "structure")
    _undef(r["sp_phase_margin_deg"], "structure")


def test_t_r_jump():
    """Δ равна первому провалу под y∞: tр при возмущении скачет на другое колебание."""
    with mp.workdps(80):
        band = mp.nstr(mp.exp(-2 * mp.pi * mpf("0.3") / mp.sqrt(1 - mpf("0.09"))), 70)
    r = _run("step", num=[1], den=[1, "0.6", 1], band=band)
    _undef(r["sp_t_r"], "jump")
    assert mpf(r["sp_sigma"]) > 0


def test_zero_and_infinity():
    """Ноль W при ω = 2: |W| — излом, φ — скачок, L = −∞; U и V гладкие."""
    p = _run("freq", num=["0.3", 0, "1.2"], den=["0.1", "0.7", 1], omega=["2"])["points"][0]
    _undef(p["sp"]["A"], "kink")
    _undef(p["sp"]["phi_deg"], "jump")
    _undef(p["sp"]["L"], "infinite")
    # W = n/d, при n = 0 dW = dn/d: вклады 1,2/|d| от каждого коэффициента
    d = 1 - mpf("0.4") + mpc(0, "1.4")
    _close(p["sp"]["U"], abs((mpf("2.4") / d).real))
    _close(p["sp"]["V"], abs((mpf("2.4") / d).imag))
    r = _run("peak", num=["1.3"], den=["0.9", "0.7", 0])
    _undef(r["sp_A0"], "infinite")


# ------------------------------------------------- ключ и прежние ответы

def test_modes_and_expressions():
    """true — без чисел, точных в f64; "all" — все. Числа выражения — входы."""
    base = dict(link={"num": ["0.4*A"], "den": ["B", 1]}, params={"A": "1.7", "B": 0.5}, omega=[2])
    a = _run("freq", **base)
    assert a["sp_info"]["inputs"] == ["link.num[0]: 0.4 в «0.4*A»", "params.A"]
    A = mpf("0.68") / mp.sqrt(2)
    _close(a["points"][0]["sp"]["A"], 2 * A)
    b = _run("freq", **{**base, "sp": "all"})
    assert b["sp_info"]["excluded"] == []
    # x = 1: ω, B и единица знаменателя дают по A/2
    _close(b["points"][0]["sp"]["A"], (2 + mpf(3) / 2) * A)
    # буква не из ASCII, запятая, минус
    e = _run("freq", num=["К*-0,4"], den=["B", 1], params={"К": "1.7", "B": 0.5}, omega=[2])
    assert e["sp_info"]["inputs"][0] == "num[0]: 0.4 в «К*-0.4»"
    _close(e["points"][0]["sp"]["A"], 2 * A)
    # звено, заданное числом
    c = _run("freq", scheme={"W": {"num": [1], "den": ["0.3", 1]}, "R": "1.7"}, omega=["2.1"])
    d = _run("freq", num=["1.7"], den=["0.3", 1], omega=["2.1"])
    assert c["points"] == d["points"]


def _strip(x):
    if isinstance(x, dict):
        return {k: _strip(v) for k, v in x.items() if k != "sp" and not k.startswith("sp_")}
    return [_strip(v) for v in x] if isinstance(x, list) else x


@pytest.mark.parametrize("cmd,req", [
    ("roots", {"scheme": UC03}), ("margins", {"scheme": UC03}), ("peak", {"scheme": UC03}),
    ("freq", {"scheme": UC03, "omega": ["0.1", 2]}), ("step", {"scheme": UC03, "times": ["0.5", 1]}),
    ("integral", {"scheme": UC03, "T": 2}), ("critical_gain", {"scheme": UC03}),
    ("scheme", {"scheme": UC03}), ("routh", {"scheme": UC03}),
])
def test_other_fields_unchanged(cmd, req):
    """Ключ sp только добавляет поля sp, sp_*; каждому err_* отвечает sp_*."""
    req = {**req, "params": {"A": "4.0740"}, "dps": 20}
    plain = run(cmd, req)
    assert run(cmd, {**req, "sp": False}) == plain and _strip(plain) == plain
    full = run(cmd, {**req, "sp": True})
    assert _strip(full) == plain
    for k in plain:
        if k.startswith("err_") and plain.get(k[4:]) is not None:
            assert "sp_" + k[4:] in full, k


def test_not_computed():
    """Равные запаздывания W и G дают в точке x вид N/D·e^{−τp}; у возмущённых
    запаздываний их два, команда margins такой канал не считает (R-1.5-26)."""
    sch = {"W": {"num": [2], "den": [1, 1], "tau": "0.3"}, "G": {"num": ["0.5"], "tau": "0.3"}}
    r = _run("margins", scheme=sch, channel="x")
    _undef(r["crossover"][0]["sp_omega"], "not_computed")
    assert "возмущённый вход" in r["sp_phase_margin_deg"]["message"]


# ------------------------------------------------- ревью RV-1.5-5

def _split(x):
    """Тот же запрос без общих объектов."""
    return json.loads(json.dumps(x))


def test_shared_objects():
    """R-1.5-22: один список или словарь Python в двух местах запроса — это
    разные входы. W = 1: S(U) = S(φ) не нуль, а сумма по четырём числам."""
    L = ["1.3", "0.7"]
    w = mpf("1.1")
    r = _run("freq", num=L, den=L, omega=["1.1"])
    a, b = mpc(0, mpf("1.3") * w), mpf("0.7")
    # dW = dn/n − dd/d; вклад ω в сумме числителя и знаменателя — ноль
    parts = [a / (a + b), b / (a + b)]
    p = r["points"][0]["sp"]
    _close(p["U"], 2 * sum(abs(x.real) for x in parts))
    _close(p["phi_deg"], 2 * sum(abs(x.imag) for x in parts) * 180 / mp.pi)
    fac, link = ["0.7", 1], {"num": ["1.3"], "den": ["0.4", 1]}
    for cmd, req in (
            ("margins", {"scheme": {"W": {"num": ["2.3"], "den_factors": [fac, fac, ["0.2", 1]]}}}),
            ("peak", {"scheme": {"W": {"num": [1], "den": ["0.9", 1]}, "R": link, "H": link}})):
        shared = _run(cmd, **req)
        assert shared == _run(cmd, **_split(req))
    # свой счёт: ωс от (T₁, T₂, T₃, K), T₁ = T₂, корень |W| = 1
    wc = mpf(_run("margins", scheme={"W": {"num": ["2.3"], "den_factors": [fac, fac, ["0.2", 1]]}})
             ["crossover"][0]["sp_omega"])
    f = lambda t1, t2, t3, k: mp.findroot(lambda x: (1 + (t1 * x) ** 2) * (1 + (t2 * x) ** 2)
                                          * (1 + (t3 * x) ** 2) - k * k, 1.2)
    _close(mp.nstr(wc, 12), _fd(f, "0.7", "0.7", "0.2", "2.3"))


def test_scheme_coefficients():
    """R-1.5-23: D = (T₁p + 1)(T₂p + 1)(T₃p + 1) + K, числа примера 1
    tolerances.md: 0,948; 3,11; 2,27. K = 1 точно в f64 — в режиме true вклада
    нет, в "all" 1·(единицы) + K = 4."""
    a, b, c = map(mpf, UC03_T)
    want = [3 * a * b * c, 2 * (a * b + a * c + b * c), a + b + c]
    r = _run("scheme", scheme=UC03, params={"A": 1})
    for got, x, doc in zip(r["sp_D"], want + [0], ("0.948", "3.11", "2.27", "0")):
        _close(got, x)
        _close(got, doc, "2e-3")
    for ch in ("phi", "err", "open_h", "open_x"):
        for part in ("num", "den"):
            for t in r[ch][part]:
                assert len(t["sp"]) == len(t["poly"]) and "sp_tau" in t
    # знаменатель разомкнутой системы — D без K: S_p та же, кроме свободного члена
    assert r["open_h"]["den"][0]["sp"][:3] == r["sp_D"][:3]
    al = _run("scheme", scheme=UC03, params={"A": 1}, sp="all")
    _close(al["sp_D"][3], 4)


def test_scheme_cancelled_coefficient():
    """Пример 1, Д-А: R = (K T₁ p + K)/(T₂ p + 1) с G = 1, W = 1/(p + 1):
    старший коэффициент D₀ = T₂ + K·T₁ = 0 точно, его S_p = 0,63."""
    r = _run("scheme", scheme={"R": {"num": ["-0.3*0.7", "-0.3"], "den": ["0.21", 1]},
                               "W": {"den": [1, 1]}, "G": 1})
    assert len(r["D"]) == 2
    assert set(r["sp_D_higher"]) == {"2"}
    _close(r["sp_D_higher"]["2"], "0.63")


def test_scheme_delays():
    """Запаздывания каналов: S_p(τ_W + τ_R) = τ_W + τ_R; разошедшиеся равные
    запаздывания — пометка, коэффициенты суммы — числа."""
    r = _run("scheme", scheme={"W": {"num": ["1.3"], "den": ["0.7", 1], "tau": "0.3"},
                               "R": {"num": [1], "tau": "0.4"}})
    late = r["char_terms"][1]
    _close(late["sp_tau"], "0.7")
    _close(late["sp"][0], "1.3")
    r = _run("scheme", scheme={"W": {"num": ["1.3"], "den": ["0.7", 1], "tau": "0.3"},
                               "G": {"num": ["0.4"], "tau": "0.3"}})
    t, = r["open_x"]["num"]        # 1,3 + 0,4(0,7p + 1)
    _undef(t["sp_tau"], "structure")
    _close(t["sp"][0], 2 * mpf("0.4") * mpf("0.7"))
    _close(t["sp"][1], "1.7")
    # HW + G = 0 точно: при возмущении появляется член с запаздыванием
    r = _run("scheme", scheme={"W": {"num": ["-0.4"], "tau": "0.3"}, "G": {"num": ["0.4"], "tau": "0.3"}})
    _undef(r["open_x"]["num"][0]["sp"][0], "structure")


def test_hurwitz():
    """R-1.5-23: Δ₁ = a₁, Δ₂ = a₁a₂ − a₀a₃, Δ₃ = a₃Δ₂ от T₁, T₂, T₃, K."""
    def D(k):
        def f(a, b, c, g):
            a0, a1, a2, a3 = a * b * c, a * b + a * c + b * c, a + b + c, 1 + g
            d2 = a1 * a2 - a0 * a3
            return (a1, d2, a3 * d2)[k]
        return f
    r = _run("routh", scheme=UC03, params={"A": "4.0740"})
    assert len(r["sp_hurwitz"]) == len(r["hurwitz"]) == 3
    for k in range(3):
        _close(r["sp_hurwitz"][k], _fd(D(k), *UC03_T, "4.0740"))
    # K = 1: число ревью RV-1.5-5
    _close(_run("routh", scheme=UC03, params={"A": 1})["sp_hurwitz"][1], "8.708", "1e-4")


def _phi_loop(w, k, t1, t2, tau):
    """Φ = L/(1 + L), L = k e^{−τp}/((t1 p + 1)(t2 p + 1))."""
    s = mpc(0, w)
    L = k * mp.exp(-tau * s) / ((t1 * s + 1) * (t2 * s + 1))
    return L / (1 + L)


def test_freq_delay_in_loop():
    """R-1.5-23: Φ(jω) с запаздыванием в контуре. Фаза — против непрерывного
    хода arg по мелкой сетке от ω = 0; S_p — разности по своей формуле."""
    args = ("2.3", "0.9", "0.4", "0.35")
    sch = {"W": {"num": ["2.3"], "den_factors": [["0.9", 1], ["0.4", 1]], "tau": "0.35"}}
    ws = ["0.3", "1.7", "9.1"]
    r = _run("freq", scheme=sch, channel="phi", omega=ws)
    ps = [mpf(a) for a in args]
    for w, p in zip(ws, r["points"]):
        n = 4000
        ph, prev = mpf(0), _phi_loop(mpf(0), *ps)
        for i in range(1, n + 1):
            cur = _phi_loop(mpf(w) * i / n, *ps)
            ph += mp.arg(cur / prev)
            prev = cur
        assert abs(mpf(p["phi_deg"]) - ph * 180 / mp.pi) < mpf("1e-15")
        for k, f in (("U", mp.re), ("V", mp.im), ("A", abs)):
            assert abs(mpf(p[k]) - f(prev)) < mpf("1e-18")
            _close(p["sp"][k], _fd(lambda x, *q: f(_phi_loop(x, *q)), w, *args))
            _close(p["sp_by_omega"][k], _fd(lambda x: f(_phi_loop(x, *ps)), w))
        turn = _fd(lambda x, *q: mp.arg(_phi_loop(x, *q) / prev), w, *args)
        _close(p["sp"]["phi_deg"], turn * 180 / mp.pi)
        _close(p["sp"]["L"], mpf(p["sp"]["A"]) / mpf(p["A"]) * 20 / mp.ln(10))


def _nyquist_stable(k, t1, t2, tau):
    """Запас по фазе L = k e^{−τp}/((t1 p + 1)(t2 p + 1)) больше нуля (срез один)."""
    w = mp.findroot(lambda x: (1 + (t1 * x) ** 2) * (1 + (t2 * x) ** 2) - k * k, (0.1, 5), solver="anderson")
    return mp.atan(t1 * w) + mp.atan(t2 * w) + tau * w < mp.pi


@pytest.mark.parametrize("K,end", [("1.1", -180), ("2.3", 180)])
def test_freq_delay_large_omega(K, end):
    """R-1.5-28: при больших ωτ возмущённые прогоны не ходят по фазе от нуля —
    хватает одного шага работы, а S_p(A) и S_p(φ) верны."""
    args = ("1000.3", K, "0.9", "0.4", "1.1")
    sch = {"W": {"num": [K], "den_factors": [["0.9", 1], ["0.4", 1]], "tau": "1.1"}}
    p = _run("freq", scheme=sch, channel="phi", omega=[args[0]], sp_steps=1)["points"][0]
    with mp.workdps(60):
        at = _phi_loop(*map(mpf, args))
        h = mpf("1e-18")
        _close(p["sp"]["A"], _fd(lambda *x: abs(_phi_loop(*x)), *args, h=h))
        _close(p["sp"]["phi_deg"], _fd(lambda *x: mp.arg(_phi_loop(*x) / at), *args, h=h) * 180 / mp.pi)
    # Φ = N/D: arg D растёт на (2 − 2r)·90°, r — число корней справа. При
    # K = 1,1 контур устойчив (r = 0), при 2,3 φ(ωс) < −180°, r = 2
    assert _nyquist_stable(*map(mpf, args[1:])) == (end < 0)
    assert abs(mpf(p["phi_deg"]) - end + mpf("1000.3") * mpf("1.1") * 180 / mp.pi) < 1


def test_freq_no_steps_message(monkeypatch):
    """R-1.5-29: кончился предел шагов — это не нуль на мнимой оси."""
    from oracle import freq
    sch = {"W": {"num": ["2.3"], "den_factors": [["0.9", 1], ["0.4", 1]], "tau": "1.1"}}
    monkeypatch.setattr(freq, "GRID_CAP", 300)
    a, b = _run("freq", scheme=sch, channel="phi", omega=["0.5", "500"])["points"]
    assert a["phi_deg"] is not None and "message" not in a
    assert b["phi_deg"] is None and "не хватило шагов" in b["message"] and "оси" not in b["message"]
    assert mpf(b["sp"]["A"]) > 0
    # настоящий нуль на оси: E = 1/(1 + W), W = 0,6e^{−0,3p}/(p² + 1)
    sch = {"W": {"num": ["0.6"], "den": [1, 0, 1], "tau": "0.3"}}
    p = _run("freq", scheme=sch, channel="err", omega=["1.5"], sp=False)["points"][0]
    assert p["phi_deg"] is None and "на мнимой оси" in p["message"]


def test_freq_zero_function():
    """R-1.5-31: W = 0 с запаздываниями в G и H — нули, как у рационального канала."""
    sch = {"W": {"num": [0], "den": [1, 1]}, "G": {"num": ["0.4"], "tau": "0.2"}, "H": {"tau": "0.1"}}
    p = _run("freq", scheme=sch, channel="h", omega=["1.1"])["points"][0]
    q = _run("freq", num=[0], den=[1, 1], omega=["1.1"])["points"][0]
    for k in ("U", "V", "A", "L"):
        assert p[k] == q[k]
    assert mpf(p["A"]) == 0 and p["L"] == "-inf" and p["phi_deg"] is None and p["message"]


def test_freq_delay_conventions():
    """Без запаздываний и с ними соглашение о фазе одно: интегратор даёт −90°
    при ω → 0, отрицательный коэффициент — ещё −180°. В ω = 0 ответ точный."""
    # E = 1/(1 + 0,5e^{−p}/p) = p/(p + 0,5e^{−p}): нуль в нуле, φ(0+) = +90°
    sch = {"W": {"num": ["0.5"], "den": [1, 0], "tau": 1}}
    p = _run("freq", scheme=sch, channel="err", omega=["1e-6"], sp=False)["points"][0]
    assert abs(mpf(p["phi_deg"]) - 90) < mpf("1e-3")
    # Φ(0) = −0,4/0,6 < 0
    p = _run("freq", scheme={"W": {"num": ["-0.4"], "den": ["0.3", 1], "tau": "0.2"}},
             channel="phi", omega=[0], sp=False)["points"][0]
    assert abs(mpf(p["phi_deg"]) + 180) < mpf("1e-15")
    assert abs(mpf(p["U"]) + mpf(2) / 3) < mpf("1e-18")


def test_work_limit():
    """R-1.5-24: двойной полюс с неточными числами — возмущение разводит полюса,
    поиск нулей дорог. Основной ответ выдаётся всегда, предел — в шагах."""
    req = dict(num=["1.3"], den=["0.49", "1.4", 1], sp_steps=1500)
    r = _run("step", **req)
    assert _strip(r) == run("step", {**{k: v for k, v in req.items() if k != "sp_steps"}, "dps": 20})
    _undef(r["sp_t_r"], "not_computed")
    assert "1500 шагов" in r["sp_t_r"]["message"] and r["sp_info"]["steps"] == 1500
    assert r == _run("step", **req)           # повтор — то же самое
    # обычной системе предела по умолчанию хватает с запасом
    r = _run("step", num=["1.3"], den=["0.4", "0.3", 1])
    assert isinstance(r["sp_t_r"], str) and r["sp_info"]["steps"] < 5000
    with pytest.raises(ValueError, match="sp_steps"):
        _run("roots", poly=["0.7", 1], sp_steps=0)


def test_timeout_keeps_answer(monkeypatch):
    """Время вышло на этапе S_p: ответ есть, S_p помечены."""
    from oracle import sens

    def late(*_a):
        raise TimeoutError("превышен предел времени счёта")
    monkeypatch.setattr(sens, "_accumulate", late)
    r = _run("roots", poly=["0.7", 1])
    assert r["roots"][0]["mult"] == 1
    _undef(r["roots"][0]["sp"], "not_computed")
    _undef(r["sp_eta"], "not_computed")


def test_curve_at_zero():
    """R-1.5-25: в t = 0 h и w — шум вычетов, но h(0) = w(0) = 0 при любых
    коэффициентах. У бисобственной Φ h(0) = b₀/a₀, у 1-го порядка w(0) = K/T."""
    r = _run("step", num=["1.7"], den=["0.3", "1.1", 1], times=["0"])
    c = r["curve"][0]
    assert mpf(c["sp_h"]) == 0 and mpf(c["sp_w"]) == 0
    c = _run("step", num=["1.7"], den=["0.3", 1], times=["0"])["curve"][0]
    _close(c["sp_w"], 2 * mpf("1.7") / mpf("0.3"))
    c = _run("step", num=["0.6", "1.7"], den=["0.3", 1], times=["0"])["curve"][0]
    _close(c["sp_h"], 4)


def test_errors():
    with pytest.raises(ValueError, match="S_p для команды harmonic"):
        run("harmonic", {"sp": True})
    with pytest.raises(ValueError, match="допустимо true"):
        run("roots", {"poly": [1, 2], "sp": "да"})


def test_cli():
    p = subprocess.run([sys.executable, "-m", "oracle", "roots",
                        json.dumps({"poly": ["0.7", 1], "sp": True, "dps": 20})], cwd=ROOT,
                       capture_output=True, text=True, encoding="utf-8", stdin=subprocess.DEVNULL)
    assert p.returncode == 0, p.stdout + p.stderr
    _close(json.loads(p.stdout)["roots"][0]["sp"], 1 / mpf("0.7"))


@pytest.mark.parametrize("w_tau,h_tau", [(None, None), ("0.3", None), ("0.3", "0.2")])
def test_zero_transfer_function_has_no_phase(w_tau, h_tau):
    w, h = {"num": ["0"], "den": ["1", "1"]}, {"num": ["1"], "den": ["1"]}
    if w_tau:
        w["tau"] = w_tau
    if h_tau:
        h["tau"] = h_tau
    got = run("freq", {"scheme": {"W": w, "H": h}, "channel": "phi", "omega": ["1"], "sp": True})["points"][0]
    assert float(got["A"]) == 0 and got["phi_deg"] is None and "message" in got
