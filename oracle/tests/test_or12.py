"""Ошибки оракула ОР-1 и ОР-2, найденные сверкой 1.4 (fixtures/DISCREPANCIES.md, §4).

ОР-1: `peak` при полюсе Φ в нуле падал с ZeroDivisionError.
ОР-2: `peak` для канала с несколькими запаздываниями вызывал несуществующую
функцию freq.peak_numeric.

Ожидания считаются здесь же по формулам mpmath (прямая подстановка p = jω,
mp.diff, mp.findroot, плотная сетка), без модулей оракула.
"""
from __future__ import annotations

import json
import subprocess
import sys
from fractions import Fraction as F
from pathlib import Path

from mpmath import mp, mpf, mpc

from oracle import freq as Fq
from oracle.cli import run
from oracle.scheme import QuasiRational

ROOT = Path(__file__).resolve().parents[2]


def _cli(cmd, arg):
    p = subprocess.run([sys.executable, "-m", "oracle", cmd, arg], cwd=ROOT,
                       stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf-8", timeout=600)
    return p.returncode, json.loads(p.stdout)


def _covered(value, exact, err):
    """|value − exact| ≤ err (числа из ответа CLI — строки)."""
    return abs(mpf(value) - exact) <= mpf(err)


# =================================================================== ОР-1

def test_or1_cli_command():
    """Команда из DISCREPANCIES.md: W = −1/(p + 1), H = 1, Φ = −1/p."""
    code, r = _cli("peak", '{"scheme":{"W":{"num":["-1"],"den":["1","1"]}}}')
    assert code == 0, r
    assert r["A0"] == "+inf" and r["Amax"] == "+inf"
    assert r["err_A0"] == "0.0" or mpf(r["err_A0"]) == 0
    assert r["M"] is None and r["omega_r"] is None
    assert r["bandwidth"] is None and r["bandwidth_all"] == []
    assert r["local_maxima"] == []          # |Φ| = 1/ω монотонна
    assert r["status"] == "neutral"
    assert "полюс в нуле" in r["message"]


def test_or1_integrator_first_order():
    """Φ = 1/(p(p + 1)): |Φ|² = 1/(u(u + 1)) убывает, A0 = ∞, M не определён."""
    with mp.workdps(40):
        r = Fq.peak(Fq.RationalDelay([1], [1, 1, 0]), 30)
    assert r["A0"] == mp.inf and r["Amax"] == mp.inf
    assert r["M"] is None and r["omega_r"] is None and r["bandwidth"] is None
    assert r["local_maxima"] == []
    assert r["status"] == "neutral"


def test_or1_local_maximum_after_integrator():
    """Φ = 1/(p(p² + 0,2p + 1)): |Φ|⁻² = u((1 − u)² + 0,04u), производная
    3u² − 3,92u + 1. Её больший корень — минимум |Φ|⁻², то есть локальный
    максимум |Φ| при ω > 0."""
    r = run("peak", {"dps": 40, "channel": "h", "num": [1], "den": [1, "0.2", 1, 0]})
    assert r["A0"] == "+inf" and r["M"] is None
    assert len(r["local_maxima"]) == 1
    lm = r["local_maxima"][0]
    with mp.workdps(70):
        u = (mpf("3.92") + mp.sqrt(mpf("3.92") ** 2 - 12)) / 6
        w = mp.sqrt(u)
        A = 1 / mp.sqrt(u * ((1 - u) ** 2 + mpf("0.04") * u))
        assert _covered(lm["omega"], w, lm["err_omega"])
        assert _covered(lm["A"], A, lm["err_A"])


def test_or1_common_factor_cancelled():
    """Φ = p/(p(p + 1)) = 1/(p + 1): общий множитель сокращается, A0 = 1."""
    r = run("peak", {"dps": 30, "channel": "h", "num": [1, 0], "den": [1, 1, 0]})
    assert r["status"] == "stable"
    assert mpf(r["A0"]) == 1 and mpf(r["M"]) == 1 and mpf(r["omega_r"]) == 0
    with mp.workdps(50):
        assert _covered(r["bandwidth"], mpf(1), r["err_bandwidth"])


def test_or1_unstable_with_pole_at_zero():
    """Φ = 1/(p(p − 1)): полюс в нуле и справа — статус unstable, без исключения."""
    r = run("peak", {"dps": 20, "channel": "h", "num": [1], "den": [1, -1, 0]})
    assert r["status"] == "unstable" and r["A0"] == "+inf" and r["M"] is None


# =================================================================== ОР-2

def _phi_direct(terms_num, terms_den):
    """Φ(jω) по прямой подстановке: термы (коэффициенты, τ) как строки."""
    def f(w):
        s = mpc(0, w)

        def qv(terms):
            return sum(mp.polyval([mpf(c) for c in p], s) * mp.exp(-mpf(t) * s) for p, t in terms)
        return qv(terms_num) / qv(terms_den)
    return f


# Φ = e^{−0,3p}/(p + 1 + e^{−0,5p}) — команда из DISCREPANCIES.md
OR2_REQ = '{"scheme":{"W":{"num":["1"],"den":["1","1"],"tau":"0.3"},"H":{"num":["1"],"den":["1"],"tau":"0.2"}}}'
OR2_PHI = _phi_direct([(["1"], "0.3")], [(["1", "1"], "0"), (["1"], "0.5")])


def test_or2_cli_command():
    code, r = _cli("peak", OR2_REQ)
    assert code == 0, r
    assert r["status"] == "stable" and r["n_right"] == 0
    assert r["complete"] is True and r["bandwidth_complete"] is True and r["grid_check"] is True
    assert mpf(r["A0"]) == mpf("0.5")                       # Φ(0) = 1/2 точно
    assert r["omega_r"] is not None and r["M"] is not None


def test_or2_self_check_by_grid():
    """Самопроверка: плотная сетка 40 001 точка на [0, 20] и прямой счёт
    производной |Φ|² (mp.diff), корня полосы (mp.findroot)."""
    r = run("peak", dict(json.loads(OR2_REQ), dps=30))
    with mp.workdps(50):
        A = lambda w: abs(OR2_PHI(w))
        grid = [A(mpf(i) / 2000) for i in range(40001)]
        gmax = max(grid)
        Amax = mpf(r["Amax"])
        # максимум сетки не больше найденного и близок к нему
        assert gmax <= Amax + mpf(r["err_Amax"])
        assert Amax - gmax < mpf(10) ** -6
        # в ωр производная |Φ|² равна нулю, значение — Amax
        wr = mpf(r["omega_r"])
        assert abs(mp.diff(lambda x: A(x) ** 2, wr)) < mpf(10) ** -25
        assert _covered(r["Amax"], A(wr), r["err_Amax"])
        wr_ind = mp.findroot(lambda x: mp.diff(lambda y: A(y) ** 2, x), wr + mpf("0.01"))
        assert _covered(r["omega_r"], wr_ind, r["err_omega_r"])
        assert _covered(r["M"], A(wr_ind) / mpf("0.5"), r["err_M"])
        # полоса: |Φ| = A0/√2, одна точка на [0, 20]; дальше |Φ| ≤ 1/(ω − 2)
        assert len(r["bandwidth_all"]) == 1
        i = next(k for k in range(1, 40001) if grid[k] ** 2 < mpf(1) / 8)
        wb = mp.findroot(lambda x: A(x) ** 2 - mpf(1) / 8, (mpf(i - 1) / 2000, mpf(i) / 2000),
                         solver="anderson")
        assert _covered(r["bandwidth"], wb, r["err_bandwidth"])
        assert all(g ** 2 < mpf(1) / 8 for g in grid[i:])


def test_or2_analytic_two_delays():
    """W = 0,5e^{−0,6p}, H = e^{−0,4p}: Φ = 0,5e^{−0,6p}/(1 + 0,5e^{−p}),
    |Φ|² = 0,25/(1,25 + cos ω). A0 = 1/3, максимум при cos ω = −1:
    ωр = π, Amax = 1, M = 3. |Φ| ≥ 1/3 > A0/√2 — полосы нет."""
    r = run("peak", {"dps": 30, "scheme": {"W": {"num": ["0.5"], "den": ["1"], "tau": "0.6"},
                                           "H": {"num": ["1"], "den": ["1"], "tau": "0.4"}}})
    with mp.workdps(60):
        assert _covered(r["A0"], mpf(1) / 3, r["err_A0"])
        assert _covered(r["Amax"], mpf(1), r["err_Amax"])
        assert _covered(r["M"], mpf(3), r["err_M"])
        assert _covered(r["omega_r"], +mp.pi, r["err_omega_r"])
    assert r["bandwidth"] is None and r["bandwidth_all"] == []
    assert r["complete"] is True and r["bandwidth_complete"] is True
    # корни 1 + 0,5e^{−s}: e^{−s} = −2, Re s = −ln 2 < 0 — устойчив
    assert r["status"] == "stable"


def test_or2_analytic_error_channel():
    """Канал ошибки при W = 0,5e^{−p}: E = 1/(1 + 0,5e^{−p}), A0 = 2/3,
    Amax = 2 при ω = π, M = 3; повторяющиеся максимумы 3π, 5π… равны."""
    r = run("peak", {"dps": 25, "channel": "err",
                     "scheme": {"W": {"num": ["0.5"], "den": ["1"], "tau": "1"}}})
    with mp.workdps(50):
        assert _covered(r["A0"], mpf(2) / 3, r["err_A0"])
        assert _covered(r["Amax"], mpf(2), r["err_Amax"])
        assert _covered(r["omega_r"], +mp.pi, r["err_omega_r"])
        assert _covered(r["M"], mpf(3), r["err_M"])
        ws = [mpf(x["omega"]) for x in r["local_maxima"]]
        assert len(ws) == 3   # π, 3π, 5π на [0, 20]
        for k, w in zip((1, 3, 5), ws):
            assert abs(w - k * mp.pi) < mpf(10) ** -20


def test_or2_stability_by_critical_gain():
    """K e^{−0,5p}/(p + 1) в контуре: граница при ω + 2 arctg ω = 2π,
    Kкр = √(1 + ω²) ≈ 3,8. K = 2 — устойчиво, K = 5 — пара корней справа
    (второе пересечение ω + 2 arctg ω = 6π даёт K ≈ 17)."""
    with mp.workdps(30):
        w = mp.findroot(lambda x: x / 2 + mp.atan(x) - mp.pi, 3)
        kcr = mp.sqrt(1 + w ** 2)
    assert 2 < kcr < 5
    for K, st, nr in (("2", "stable", 0), ("5", "unstable", 2)):
        r = run("peak", {"dps": 20, "scheme": {"W": {"num": [K], "den": ["1", "1"], "tau": "0.3"},
                                               "H": {"num": ["1"], "den": ["1"], "tau": "0.2"}}})
        assert r["status"] == st and r["n_right"] == nr
        if st == "unstable":
            assert "формален" in r["message"]


def test_or2_lightly_damped_grid():
    """Слабое затухание: W = e^{−0,1p}/(p² + 0,1p + 1), H = 0,5e^{−0,05p}.
    Ширина пика порядка 0,1; плотная сетка на всём [0, 20] с шагом 0,002
    (R-1.5-16) и уточнение независимого максимума mp.findroot по mp.diff."""
    r = run("peak", {"dps": 25, "scheme": {"W": {"num": ["1"], "den": ["1", "0.1", "1"], "tau": "0.1"},
                                           "H": {"num": ["0.5"], "den": ["1"], "tau": "0.05"}}})
    phi = _phi_direct([(["1"], "0.1")], [(["1", "0.1", "1"], "0"), (["0.5"], "0.15")])
    with mp.workdps(30):
        F2 = lambda x: abs(phi(x)) ** 2
        h = mpf(1) / 500
        vals = [F2(h * i) for i in range(10001)]
        ib = max(range(10001), key=lambda i: vals[i])
        w_ind = mp.findroot(lambda x: mp.diff(F2, x), (h * (ib - 1), h * (ib + 1)), solver="anderson")
        A_ind = mp.sqrt(F2(w_ind))
        assert _covered(r["Amax"], A_ind, r["err_Amax"])
        assert _covered(r["omega_r"], w_ind, r["err_omega_r"])
        assert _covered(r["A0"], mpf(1) / mpf("1.5"), r["err_A0"])
        # других максимумов выше A0 на [0, 20] нет: локальные максимумы сетки
        loc = [h * i for i in range(1, 10000) if vals[i - 1] < vals[i] >= vals[i + 1]]
        assert len(r["local_maxima"]) == len(loc)
    assert r["status"] == "stable" and r["complete"] is True


def test_or2_pole_at_zero():
    """W = −e^{−0,3p}/(p + 1), H = e^{−0,2p}: знаменатель Φ равен нулю при p = 0."""
    r = run("peak", {"dps": 20, "scheme": {"W": {"num": ["-1"], "den": ["1", "1"], "tau": "0.3"},
                                           "H": {"num": ["1"], "den": ["1"], "tau": "0.2"}}})
    assert r["A0"] == "+inf" and r["Amax"] == "+inf"
    assert r["M"] is None and r["omega_r"] is None and r["bandwidth"] is None
    assert "полюс в нуле" in r["message"]


def test_or2_advanced_type_unstable():
    """Запаздывающий член старше главного: 1/((p + 1) + p² e^{−0,1p}) —
    опережающий тип, корней справа бесконечно много."""
    q = QuasiRational([([F(1)], F(0))], [([F(1), F(1)], F(0)), ([F(1), F(0), F(0)], F(1, 10))])
    r = Fq.peak_numeric(q, F(20), 15)
    assert r["status"] == "unstable" and r["n_right"] is None
    # |den| ≥ ω² − ω − 1: строгая оценка хвоста есть, максимум найден целиком
    assert r["complete"] is True and r["tail_bound"] is not None


def test_or2_wmax_and_err_cover():
    """wmax задаёт начало сетки; при dps = 50 значения покрыты err относительно
    независимого расчёта при 70 знаках (R-1.5-16)."""
    r = run("peak", dict(json.loads(OR2_REQ), dps=50, wmax="10"))
    assert mpf(r["wmax_used"]["value"]) == 10
    with mp.workdps(70):
        F2 = lambda x: abs(OR2_PHI(x)) ** 2
        w_ind = mp.findroot(lambda x: mp.diff(F2, x), (mpf("1.6"), mpf("1.75")), solver="anderson")
        wb = mp.findroot(lambda x: F2(x) - mpf(1) / 8, (mpf("3.6"), mpf("3.8")), solver="anderson")
        assert _covered(r["omega_r"], w_ind, r["err_omega_r"])
        assert _covered(r["Amax"], mp.sqrt(F2(w_ind)), r["err_Amax"])
        assert _covered(r["M"], 2 * mp.sqrt(F2(w_ind)), r["err_M"])
        assert _covered(r["bandwidth"], wb, r["err_bandwidth"])


# ================================================== ревью RV-1.5-3

def _bisect_root(g, a, b, n=200):
    ga = g(a)
    for _ in range(n):
        m = (a + b) / 2
        gm = g(m)
        if (gm > 0) == (ga > 0):
            a, ga = m, gm
        else:
            b = m
    return (a + b) / 2


def test_r11_maximum_in_first_grid_step():
    """R-1.5-11. W = k e^{−0,3p}/(p(Tp + 1)), H = e^{−0,2p}: резонанс внутри
    первого шага сетки (ω < h/2). Раньше M = 1, ωр = 0 при complete = true.
    Ожидание — плотная сетка у нуля и корень d|Φ|²/dω (mp.diff, бисекция)."""
    for k, T, wmax, hh in (("0.01", "400", None, "1e-5"), ("0.05", "20", "200", "1e-4")):
        req = {"dps": 20, "scheme": {"W": {"num": [k], "den": [T, "1", "0"], "tau": "0.3"},
                                     "H": {"num": ["1"], "den": ["1"], "tau": "0.2"}}}
        if wmax:
            req["wmax"] = wmax
        r = run("peak", req)
        phi = _phi_direct([([k], "0.3")], [([T, "1", "0"], "0"), ([k], "0.5")])
        with mp.workdps(40):
            F2 = lambda x: abs(phi(x)) ** 2
            assert mp.diff(F2, mpf("1e-8")) > 0        # |Φ| растёт от нуля
            h = mpf(hh)
            w0 = mpf("1e-6")
            ib = max(range(2000), key=lambda i: F2(w0 + h * i))
            wr = _bisect_root(lambda x: mp.diff(F2, x), w0 + h * (ib - 1), w0 + h * (ib + 1))
            A = mp.sqrt(F2(wr))
            assert mpf(r["omega_r"]) > 0
            assert abs(mpf(r["omega_r"]) - wr) < mpf(10) ** -18
            assert _covered(r["Amax"], A, r["err_Amax"])
            assert _covered(r["M"], A, r["err_M"])          # A0 = 1
        assert mpf(r["M"]) > 1 and r["complete"] is True


def _quartic(d1, d2):
    a, b = [mpf(x) for x in d1], [mpf(x) for x in d2]
    D = [mpf(0)] * 5
    for i, x in enumerate(a):
        for j, y in enumerate(b):
            D[i + j] += x * y
    return D


def test_r12_two_pairs_in_one_mikhailov_step():
    """R-1.5-12. W = 10⁻⁴e^{−0,3p}/((p² + 0,002p + 25,1)(p² + 0,002p + 25,3)),
    H = e^{−0,2p}: две пары корней у оси в одном шаге старой сетки Михайлова.
    Раньше — unstable, 2 корня справа. Ожидание: корни Ньютоном из корней
    многочлена (все Re < 0) и независимое приращение аргумента на мелкой
    сетке (шаг 10⁻⁵ у ω = 5, 10⁻³ в остальном, хвост — по старшему члену)."""
    cases = ((["1", "0.002", "25.1"], ["1", "0.002", "25.3"], 0),
             (["1", "-0.002", "25.1"], ["1", "0.002", "25.3"], 2),
             (["1", "-0.002", "25.1"], ["1", "-0.002", "25.3"], 4))
    for d1, d2, n_right in cases:
        with mp.workdps(40):
            D = _quartic(d1, d2)
            Ds = [mp.nstr(x, 40) for x in D]
            f = lambda s: mp.polyval(D, s) + mpf("1e-4") * mp.exp(-mpf("0.5") * s)
            roots = [mp.findroot(f, z0) for z0 in mp.polyroots(D, maxsteps=200, extraprec=200)]
            assert all(abs(f(z)) < mpf(10) ** -30 for z in roots)
            assert sum(1 for z in roots if z.real > 0) == n_right
        r = run("peak", {"dps": 20, "scheme": {"W": {"num": ["0.0001"], "den": Ds, "tau": "0.3"},
                                               "H": {"num": ["1"], "den": ["1"], "tau": "0.2"}}})
        assert r["n_right"] == n_right
        assert r["status"] == ("stable" if n_right == 0 else "unstable")
    # независимое приращение аргумента для устойчивого случая
    with mp.workdps(20):
        D = _quartic(*cases[0][:2])
        f = lambda w: mp.polyval(D, mpc(0, w)) + mpf("1e-4") * mp.exp(-mpf("0.5") * mpc(0, w))
        ws = [mpf(i) / 1000 for i in range(4900)] + \
             [mpf("4.9") + mpf(i) / 100000 for i in range(20000)] + \
             [mpf("5.1") + mpf(i) / 1000 for i in range(14901)]       # до ω = 20
        delta, prev = mpf(0), f(ws[0])
        for w in ws[1:]:
            cur = f(w)
            inc = mp.arg(cur / prev)
            assert abs(inc) < 1          # шаг мельче расстояния до корней
            delta += inc
            prev = cur
        # при ω ≥ 20 |D(jω)/(jω)⁴ − 1| < 0,2: остаток аргумента — arg этого отношения
        delta -= mp.arg(prev / mpc(0, ws[-1]) ** 4)
        assert abs(2 - delta / mp.pi) < mpf("1e-6")      # N = n/2 − Δ/π = 0


def test_r13_common_factor_in_all_terms():
    """R-1.5-13. W = p e^{−0,3p}/(p + 1), H = e^{−0,2p}/p: у всех членов Φ и E
    общий множитель p. E = (p + 1)/(p + 1 + e^{−0,5p}), A0 = 1/2;
    Φ = p e^{−0,3p}/(p + 1 + e^{−0,5p}), A0 = 0. Раньше A0 = +inf."""
    sch = {"W": {"num": ["1", "0"], "den": ["1", "1"], "tau": "0.3"},
           "H": {"num": ["1"], "den": ["1", "0"], "tau": "0.2"}}
    E = _phi_direct([(["1", "1"], "0")], [(["1", "1"], "0"), (["1"], "0.5")])
    PH = _phi_direct([(["1", "0"], "0.3")], [(["1", "1"], "0"), (["1"], "0.5")])
    for ch, fun, A0 in (("err", E, mpf(1) / 2), ("phi", PH, mpf(0))):
        r = run("peak", {"dps": 20, "channel": ch, "scheme": sch})
        assert r["status"] == "stable"
        with mp.workdps(40):
            F2 = lambda x: abs(fun(x)) ** 2
            assert mpf(r["A0"]) == A0
            h = mpf(1) / 200
            ib = max(range(1, 4001), key=lambda i: F2(h * i))
            wr = mp.findroot(lambda x: mp.diff(F2, x), (h * (ib - 1), h * (ib + 1)), solver="anderson")
            assert _covered(r["Amax"], mp.sqrt(F2(wr)), r["err_Amax"])
            assert _covered(r["omega_r"], wr, r["err_omega_r"])
        if A0 == 0:
            assert r["M"] is None


def test_r14_pole_at_zero_status():
    """R-1.5-14. W = −e^{−0,3p}/(p + 1), H = e^{−0,2p}: D̃ = p + 1 − e^{−0,5p},
    D̃(0) = 0, D̃′(0) = 1,5 — простой корень в нуле. При Re s ≥ 0, s ≠ 0:
    |s + 1| > 1 ≥ |e^{−0,5s}|, других корней справа и на оси нет: neutral."""
    with mp.workdps(30):
        f = lambda s: s + 1 - mp.exp(-s / 2)
        assert f(mpf(0)) == 0 and abs(mp.diff(f, mpf(0)) - mpf("1.5")) < mpf(10) ** -20
    r = run("peak", {"dps": 20, "scheme": {"W": {"num": ["-1"], "den": ["1", "1"], "tau": "0.3"},
                                           "H": {"num": ["1"], "den": ["1"], "tau": "0.2"}}})
    assert r["status"] == "neutral" and r["n_right"] == 0
    assert "кратности 1" in r["status_note"]
    assert r["A0"] == "+inf" and r["M"] is None


def test_r15_sup_at_infinity():
    """R-1.5-15, R-1.5-18. W = 0,5p e^{−0,5p}/(p + 1), H = e^{−0,2p}, канал
    ошибки: E = (p + 1)/((p + 1) + 0,5p e^{−0,7p}), limsup |E| = 1/(1 − 0,5) = 2
    при ω → ∞. Оценка хвоста (1 + 1/W)/(0,5 − 1/W) > 2 не доказывает, что за W
    нет значений больше 2, поэтому sup_at_infinity = null, complete = false.
    Для 1/(1 + 0,5e^{−p}) sup = 2 достигается при ω = π: false."""
    r = run("peak", {"dps": 20, "channel": "err", "wmax": "5",
                     "scheme": {"W": {"num": ["0.5", "0"], "den": ["1", "1"], "tau": "0.5"},
                                "H": {"num": ["1"], "den": ["1"], "tau": "0.2"}}})
    assert r["sup_at_infinity"] is None and mpf(r["A_inf"]) == 2
    assert mpf(r["Amax"]) < 2 and r["complete"] is False
    assert "sup |Φ| ≥ A_inf" in r["message"]
    E = _phi_direct([(["1", "1"], "0")], [(["1", "1"], "0"), (["0.5", "0"], "0.7")])
    with mp.workdps(30):
        W = mpf(r["wmax_used"]["value"])
        h = mpf(1) / 500
        gmax = max(abs(E(h * i)) for i in range(int(W / h) + 1))
        assert gmax <= mpf(r["Amax"]) + mpf(r["err_Amax"])
        assert mpf(r["Amax"]) - gmax < mpf(10) ** -5
    r2 = run("peak", {"dps": 20, "channel": "err",
                      "scheme": {"W": {"num": ["0.5"], "den": ["1"], "tau": "1"}}})
    assert r2["sup_at_infinity"] is False and mpf(r2["A_inf"]) == 2


# ================================================== ревью RV-1.5-4

def _grid_max(F2, a, h, n):
    """Независимый максимум: плотная сетка и бисекция производной (mp.diff)."""
    ib = max(range(n + 1), key=lambda i: F2(a + h * i))
    lo, hi = a + h * max(ib - 1, 0), a + h * (ib + 1)
    return _bisect_root(lambda x: mp.diff(F2, x), lo, hi)


def test_r17_axis_pole_from_common_factor():
    """R-1.5-17. W = e^{−0,3p}/(p² + c), H = (p² + c)e^{−0,2p}/(p + 1)²:
    Φ = (p + 1)²e^{−0,3p}/((p² + c)((p + 1)² + e^{−0,5p})) — полюсы ±j√c.
    Раньше ZeroDivisionError. Ответ как в рациональном peak."""
    for c in ("1", "1.0002"):
        code, r = _cli("peak", json.dumps({"dps": 20, "scheme": {
            "W": {"num": ["1"], "den": ["1", "0", c], "tau": "0.3"},
            "H": {"num": ["1", "0", c], "den": ["1", "2", "1"], "tau": "0.2"}}}))
        assert code == 0, r
        assert r["Amax"] == "+inf" and r["M"] is None and r["omega_r"] is None
        assert r["status"] == "neutral" and "мнимой оси" in r["message"]
        with mp.workdps(40):
            assert _covered(r["omega_poles"][0], mp.sqrt(mpf(c)), r["err_omega_poles"][0])
            assert _covered(r["A0"], mpf(1) / (2 * mpf(c)), r["err_A0"])    # Φ(0) = 1/(2c)
    # то же напрямую: 1/((s² + 1)(1 + 0,5e^{−s})), A0 = 2/3
    q = QuasiRational([([F(1)], F(0))], [([F(1), F(0), F(1)], F(0)), ([F(1, 2), F(0), F(1, 2)], F(1))])
    r = Fq.peak_numeric(q, F(20), 20)
    assert r["Amax"] == mp.inf and r["status"] == "neutral"
    with mp.workdps(40):
        assert abs(r["A0"] - mpf(2) / 3) <= r["err_A0"]


def test_r18_maximum_above_limsup():
    """R-1.5-18. Φ = (p + 1 + 0,5p e^{−p})/(p + 2 + 0,1e^{−0,3p}): limsup при
    ω → ∞ равен 1,5, но глобальный максимум 1,50159… при ω ≈ 25,17 — за
    начальным W = 20. Раньше рост W обрывался, Amax = 1,4879 и «sup = A_inf
    только при ω → ∞». Ожидание — плотная сетка на [0, 40] и бисекция."""
    q = QuasiRational([([F(1), F(1)], F(0)), ([F(1, 2), F(0)], F(1))],
                      [([F(1), F(2)], F(0)), ([F(1, 10)], F(3, 10))])
    r = Fq.peak_numeric(q, F(20), 20)
    phi = _phi_direct([(["1", "1"], "0"), (["0.5", "0"], "1")], [(["1", "2"], "0"), (["0.1"], "0.3")])
    with mp.workdps(30):
        F2 = lambda x: abs(phi(x)) ** 2
        wr = _grid_max(F2, mpf(0), mpf(1) / 500, 20000)
        assert abs(r["omega_r"] - wr) < mpf(10) ** -15
        assert abs(r["Amax"] - mp.sqrt(F2(wr))) <= r["err_Amax"]
        assert r["Amax"] > mpf("1.5")
    assert r["A_inf"] == mpf("1.5") and r["sup_at_infinity"] is False
    # (1,5ω + 1)/(ω − 2,1) > Amax при любом W ≤ 320: хвост не доказан
    assert r["complete"] is False and "только при ω → ∞" not in r["message"]


def test_r20_tail_bound_appears_later():
    """R-1.5-20. Φ = 1/((p + 1) + 0,99p e^{−p}): при W = 20 оценки хвоста нет
    (0,01 − 1/W < 0), при W ≥ 101 есть, при W = 320 она решает и максимум, и
    полосу. Ожидание Amax — плотная сетка на [0, 30] и бисекция; полоса —
    |Φ|² = 1/2 в ответе и |Φ| < 1/√2 сразу за ней."""
    q = QuasiRational([([F(1)], F(0))], [([F(1), F(1)], F(0)), ([F(99, 100), F(0)], F(1))])
    r = Fq.peak_numeric(q, F(20), 15)
    assert r["complete"] is True and r["bandwidth_complete"] is True
    assert r["wmax_used"] > 100
    phi = _phi_direct([(["1"], "0")], [(["1", "1"], "0"), (["0.99", "0"], "1")])
    with mp.workdps(30):
        F2 = lambda x: abs(phi(x)) ** 2
        wr = _grid_max(F2, mpf(0), mpf(1) / 500, 15000)
        assert abs(r["omega_r"] - wr) < mpf(10) ** -12
        assert abs(r["Amax"] - mp.sqrt(F2(wr))) <= r["err_Amax"]
        wb = r["bandwidth"]
        assert abs(F2(wb) - mpf(1) / 2) < mpf(10) ** -12
        assert all(F2(wb + mpf(i) / 100) < mpf(1) / 2 for i in range(1, 501))


def test_r21_dip_and_peak_inside_first_step():
    """R-1.5-21. Φ = 100(s² + 0,01s + 0,01)/((16s² + 2,4s + 1)³ + 10⁻³e^{−0,1s}),
    wmax = 2000 (шаг h/2 = 0,5): провал у 0,1 и резонанс у 0,245 внутри
    первого шага, |Φ(0,5)| < A0. Раньше M = 1. Ожидание — сетка 0,0005 и
    бисекция."""
    N = [F(100), F(1), F(1)]
    d1 = [F(16), F(12, 5), F(1)]
    D = [F(1)]
    for _ in range(3):
        D = [sum(D[i] * d1[k - i] for i in range(len(D)) if 0 <= k - i < 3) for k in range(len(D) + 2)]
    q = QuasiRational([(N, F(0))], [(D, F(0)), ([F(1, 1000)], F(1, 10))])
    r = Fq.peak_numeric(q, F(2000), 20)
    Ds = [str(x) for x in D]
    phi = _phi_direct([(["100", "1", "1"], "0")], [(Ds, "0"), (["0.001"], "0.1")])
    with mp.workdps(30):
        F2 = lambda x: abs(phi(x)) ** 2
        assert mp.diff(F2, mpf("1e-6")) < 0          # у нуля |Φ| убывает
        wr = _grid_max(F2, mpf("0.0005"), mpf("0.0005"), 2000)
        A0 = mp.sqrt(F2(mpf(0)))
        assert abs(r["omega_r"] - wr) < mpf(10) ** -15
        assert abs(r["M"] - mp.sqrt(F2(wr)) / A0) <= r["err_M"] + mpf(10) ** -18
    assert r["M"] > 20 and r["complete"] is True
