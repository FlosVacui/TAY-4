"""Контрпримеры внешней проверки ВН-02 (docs/external/ВН-02.md, раздел 2).

Каждая найденная ошибка — отдельный тест. Ожидания считаются здесь же
по формулам (mpmath, функция Ламберта, аналитические решения), без
модулей оракула. Скрипты проверяющего — локальные, в репозиторий не входят.
"""
from __future__ import annotations

import json
import subprocess
import sys
import time
from fractions import Fraction as F
from pathlib import Path

import pytest
from mpmath import mp, mpf, mpc

from oracle.cli import run
from oracle.common import print_half_ulp, to_frac, floor_err

ROOT = Path(__file__).resolve().parents[2]


def _v(x):
    """Число из ответа CLI."""
    if isinstance(x, dict) and "re" in x:
        return mpc(mpf(x["re"]), mpf(x["im"]))
    if isinstance(x, dict) and "exact" in x:
        p, _, q = x["exact"].partition("/")
        return mpf(int(p)) / (int(q) if q else 1)
    return mpf(x)


def _cli(cmd, req, timeout=300):
    p = subprocess.run([sys.executable, "-m", "oracle", cmd, "-"], input=json.dumps(req),
                       cwd=ROOT, capture_output=True, text=True, encoding="utf-8",
                       timeout=timeout)
    return p.returncode, json.loads(p.stdout)


def _covered(val, true, err):
    """Напечатанное значение отличается от истины не больше чем на err."""
    with mp.workdps(120):
        return abs(_v(val) - true) <= mpf(err)


# ------------------------------------- ошибка 1: входные числа при 15 знаках

@pytest.mark.parametrize("band", ["0.05", 0.05, "1/20"])
def test_step_band_ln20(band):
    """tр для 1/(s+1) при Δ = 0,05 равно ln 20 с точностью dps.
    Раньше Δ переводилась в mpf при 15 знаках: ошибка 5,55·10⁻¹⁷."""
    r = run("step", {"dps": 50, "num": [1], "den": [1, 1], "band": band})
    with mp.workdps(120):
        assert _covered(r["t_r"], mp.log(20), r["err_t_r"])
        assert mpf(r["err_t_r"]) <= 6 * mp.log(20) * mpf(10) ** -50


def test_step_band_002_json_number():
    r = run("step", {"dps": 50, "num": [1], "den": [1, 1], "band": 0.02})
    with mp.workdps(120):
        assert _covered(r["t_r"], mp.log(50), r["err_t_r"])


@pytest.mark.parametrize("w", ["0.1", 0.1])
def test_freq_omega_01(w):
    """freq при ω = 0,1: U = 1/1,01 для 1/(p+1). Раньше ошибка 1,1·10⁻¹⁸."""
    r = run("freq", {"dps": 30, "link": {"num": [1], "den": [1, 1]}, "omega": [w]})
    p = r["points"][0]
    with mp.workdps(120):
        w0 = mpf(1) / 10
        assert _covered(p["U"], 1 / (1 + w0 ** 2), p["err"]["U"])
        assert _covered(p["V"], -w0 / (1 + w0 ** 2), p["err"]["V"])
        assert _covered(p["phi_deg"], -mp.atan(w0) * 180 / mp.pi, p["err"]["phi_deg"])


@pytest.mark.parametrize("T", ["0.7", 0.7])
def test_integral_T07(T):
    """integral на [0; 0,7] для ε = e^{−t} (W = 1/s). Раньше ошибка 1–2·10⁻¹⁷."""
    r = run("integral", {"dps": 30, "scheme": {"W": {"num": [1], "den": [1, 0]}}, "T": T})
    with mp.workdps(120):
        t = mpf(7) / 10
        assert _covered(r["I2"], (1 - mp.exp(-2 * t)) / 2, r["err_I2"])
        assert _covered(r["I1"], 1 - mp.exp(-t), r["err_I1"])


@pytest.mark.parametrize("f", ["1.1", 1.1, "11/10"])
def test_relay_jump_11_10(f):
    """relay_process при f = 11/10: t₁ = 0,5 + ln(2/0,9). Идеальное реле,
    W = 2e^{−0,5p}/(p+1): выход y = 2(1 − e^{−(t−0,5)}) доходит до 1,1."""
    r = run("relay_process", {"dps": 30, "scheme": {"W": {"num": [2], "den": [1, 1], "tau": "0.5"}},
                              "relay": {"type": "ideal", "b": 1}, "f": [[0, f]], "t_end": 3})
    with mp.workdps(120):
        t1 = mpf("0.5") + mp.log(2 / (mpf(9) / 10))
        assert _covered(r["switches"][1][0], t1, r["err_switches"][1])
        assert mpf(r["err_switches"][1]) <= 6 * t1 * mpf(10) ** -30


def test_curve_times_json_number():
    """Момент времени — число JSON 0.1: h(0,1) = 1 − e^{−0,1} с точностью dps."""
    r = run("step", {"dps": 30, "num": [1], "den": [1, 1], "times": [0.1, "0.1"]})
    with mp.workdps(120):
        for c in r["curve"]:
            assert _covered(c["h"], 1 - mp.exp(-mpf(1) / 10), c["err_h"])


def test_to_frac_json_float_is_shortest_decimal():
    """Соглашение README: число JSON читается по кратчайшей десятичной записи."""
    assert to_frac(0.1) == F(1, 10)
    assert to_frac(1.17) == F(117, 100)
    assert to_frac(1e-7) == F(1, 10 ** 7)


# ------------------------------------------ ошибка 2: CLI relay_process

def test_cli_relay_process_exact_cycle():
    """python -m oracle relay_process работает (раньше всегда TypeError: mpf из
    Fraction). Точный цикл: t₁ = 0,5 + ln 2, полупериоды 0,5 + ln((4 − q)/3)
    и 0,5 + ln(4 − 3q), q = e^{−0,5}; амплитуда 2 − q."""
    code, r = _cli("relay_process", {"dps": 25, "scheme": {"W": {"num": [2], "den": [1, 1], "tau": "0.5"}},
                                     "relay": {"type": "ideal", "b": 1}, "t_end": 12, "window": [3, 12]})
    assert code == 0, r
    with mp.workdps(80):
        q = mp.exp(-mpf("0.5"))
        P1 = mpf("0.5") + mp.log((4 - q) / 3)
        P2 = mpf("0.5") + mp.log(4 - 3 * q)
        ts = [mpf("0.5") + mp.log(2)]
        for k in range(4):
            ts.append(ts[-1] + (P1 if k % 2 == 0 else P2))
        for k, t in enumerate(ts, start=1):
            assert _covered(r["switches"][k][0], t, r["err_switches"][k])
        assert _covered(r["period"], P1 + P2, r["err_period"])
        assert _covered(r["amplitude"], 2 - q, r["err_amplitude"])


# ------------------------------ ошибка 3: err и округление напечатанного числа

def test_print_half_ulp():
    with mp.workdps(60):
        assert print_half_ulp(mpf("1.2345"), 3) == mpf("0.005")
        assert print_half_ulp(mpf("0.0012345"), 2) == mpf("0.00005")
        # округление 9,996 → 10,0 при 3 цифрах: единица знака у напечатанного
        assert print_half_ulp(mpf("9.996"), 3) == mpf("0.05")
        assert print_half_ulp(mpc(1, mpf("0.01")), 2) == mpf("0.05") + mpf("0.0005")
        assert print_half_ulp(mpf(0), 5) == 0
        assert floor_err(mpf("1.5"), 0, 10) >= mpf(10) ** -9 / 2


def test_margins_tau_cr_rounding():
    """ВН-02, задача 7г: τкр при dps = 50 отличался на 2,14·10⁻⁵¹ при err 1,81·10⁻⁵¹
    (вывод округлён до 50 знаков). Теперь err ≥ половины единицы последнего знака."""
    r = run("margins", {"dps": 50, "link": {"num": [10], "den_factors": [[1, 0], [1, 1], [1, 5]]}})
    with mp.workdps(120):
        wc = mp.findroot(lambda w: 10 / (w * mp.sqrt(w ** 2 + 1) * mp.sqrt(w ** 2 + 25)) - 1, mpf("1.2"))
        pm = 90 - mp.degrees(mp.atan(wc)) - mp.degrees(mp.atan(wc / 5))
        assert _covered(r["phase_margin_deg"], pm, r["err_phase_margin_deg"])
        assert _covered(r["tau_cr"], pm * mp.pi / 180 / wc, r["err_tau_cr"])
        assert _covered(r["crossover"][0]["omega"], wc, r["crossover"][0]["err_omega"])
        for k in ("phase_margin_deg", "tau_cr"):
            assert mpf(r["err_" + k]) >= print_half_ulp(_v(r[k]), 50)


def test_roots_err_lower_bound():
    """У корней та же нижняя граница: err ≥ округления печати Re и Im."""
    r = run("roots", {"dps": 30, "poly": ["1", "2.5", "6", "2.5"]})
    exact = [mpc(-0.5), mpc(-1, 2), mpc(-1, -2)]
    with mp.workdps(80):
        for d in r["roots"]:
            z = _v(d["z"])
            assert mpf(d["err"]) >= print_half_ulp(z, 30)
            assert min(abs(z - e) for e in exact) <= mpf(d["err"])
            assert abs(z.real - min(exact, key=lambda e: abs(e - z)).real) <= mpf(d["err_re"])


@pytest.mark.parametrize("cmd,req,keys", [
    ("peak", {"dps": 50, "scheme": {"W": {"num": [1], "den": [1, "0.6", 0]}}}, ("M", "omega_r")),
    ("step", {"dps": 50, "num": [1], "den": [1, "0.6", 1]}, ("sigma", "t_max", "t_r")),
    ("integral", {"dps": 50, "scheme": {"W": {"num": [1], "den": [1, 1, 0]}}}, ("I1", "I2")),
])
def test_err_not_below_print_rounding(cmd, req, keys):
    r = run(cmd, req)
    with mp.workdps(80):
        for k in keys:
            assert mpf(r["err_" + k]) >= print_half_ulp(_v(r[k]), req["dps"])


def test_peak_sigma_analytic_dps50():
    """ВН-02, задачи 8, 9: M, σ, tмакс колебательного звена ξ = 0,3 при dps = 50 —
    истинная ошибка теперь покрыта err."""
    xi = mpf("0.3")
    r = run("peak", {"dps": 50, "scheme": {"W": {"num": [1], "den": [1, "0.6", 0]}}})
    s = run("step", {"dps": 50, "num": [1], "den": [1, "0.6", 1]})
    with mp.workdps(100):
        xi = mpf(3) / 10
        wd = mp.sqrt(1 - xi ** 2)
        assert _covered(r["M"], 1 / (2 * xi * wd), r["err_M"])
        assert _covered(s["sigma"], 100 * mp.exp(-mp.pi * xi / wd), s["err_sigma"])
        assert _covered(s["t_max"], mp.pi / wd, s["err_t_max"])


# -------------------------------- ошибка 4: quasi_roots через слияние корней

def _lambert_roots(tau):
    """Корни s + e^{−τs} = 0: s = W_k(−τ)/τ (и сопряжённые)."""
    out = []
    for k in (0, -1, 1):
        z = mp.lambertw(-tau, k) / tau
        out += [z, mp.conj(z)]
    return out


@pytest.mark.parametrize("val", ["0.3", "0.36788", "1", "3"])
def test_quasi_roots_through_merge(val):
    """s + e^{−τs}: при τ = 1/e два вещественных корня сливаются и уходят в
    комплексную пару. Раньше при τ > 1/e — ошибка findroot. Теперь путь
    обходит точку слияния в комплексной плоскости τ; err — круг Руше."""
    r = run("quasi_roots", {"dps": 30, "scheme": {"W": {"num": [1], "den": [1, 0], "tau": "A"}},
                            "value": val, "count": 1})
    item = r["roots"][0]
    assert item["status"] == "ok" and item["err"] is not None
    with mp.workdps(80):
        z = _v(item["root"])
        tau = mpf(to_frac(val).numerator) / to_frac(val).denominator
        assert min(abs(z - c) for c in _lambert_roots(tau)) <= mpf(item["err"])
        assert mpf(item["err"]) <= 10 * abs(z) * mpf(10) ** -30
        # главная ветвь W0: самый правый корень
        w0 = mp.lambertw(-tau, 0) / tau
        assert min(abs(z - w0), abs(z - mp.conj(w0))) <= mpf(item["err"])
    if to_frac(val) > F(3679, 10000):
        assert item["path"] == "complex"


def test_quasi_roots_nonlinear_parameter_message():
    with pytest.raises(ValueError, match="только в запаздывания"):
        run("quasi_roots", {"dps": 20, "scheme": {"W": {"num": ["A"], "den": [1, 1], "tau": "A"}},
                            "value": "1"})


# -------------------------------- ошибка 5: peak на границе устойчивости

def test_peak_on_stability_boundary():
    """K = Kкр = 6 для 6/(s(s+1)(s+2)): полюсы Φ при ±j√2. Раньше M = 6,9·10³²."""
    r = run("peak", {"dps": 30, "scheme": {"W": {"num": [6], "den_factors": [[1, 0], [1, 1], [1, 2]]}}})
    assert r["status"] == "neutral"
    assert r["M"] is None and r["Amax"] == "+inf"
    assert "мнимой оси" in r["message"]
    with mp.workdps(60):
        assert _covered(r["omega_poles"][0], mp.sqrt(2), r["err_omega_poles"][0])


def test_peak_unstable_status():
    r = run("peak", {"dps": 20, "scheme": {"W": {"num": [10], "den_factors": [[1, 0], [1, 1], [1, 2]]}}})
    assert r["status"] == "unstable" and "неустойчив" in r["message"]


def test_peak_stable_status():
    r = run("peak", {"dps": 20, "scheme": {"W": {"num": [2], "den_factors": [[1, 0], [1, 1], [1, 2]]}}})
    assert r["status"] == "stable" and r["M"] is not None


# ----------------------------- ошибка 6: harmonic вне [wmin, wmax]

W_SLOW = {"num": [1], "den_factors": [[1, 0], [1000, 1], [2000, 1]]}


def _slow_expect():
    """1/(s(T1 s+1)(T2 s+1)), идеальное реле b = 1: ω = 1/√(T1T2),
    a = 4/π·T1T2/(T1+T2)."""
    return 1 / mp.sqrt(mpf(2 * 10 ** 6)), 4 / mp.pi * mpf(2 * 10 ** 6) / 3000


def test_harmonic_auto_range():
    """Раньше диапазон [0,01; 100] по умолчанию терял решение ω ≈ 7·10⁻⁴."""
    r = run("harmonic", {"dps": 20, "scheme": {"W": W_SLOW}, "relay": {"type": "ideal", "b": 1}})
    assert len(r["solutions"]) == 1 and r["solutions"][0]["in_range"]
    with mp.workdps(50):
        w, a = _slow_expect()
        s = r["solutions"][0]
        assert _covered(s["omega"], w, s["err_omega"]) and _covered(s["a"], a, s["err_a"])
    assert not r["warnings"]


def test_harmonic_outside_user_range_warning():
    r = run("harmonic", {"dps": 20, "scheme": {"W": W_SLOW}, "relay": {"type": "ideal", "b": 1},
                         "wmin": "0.01", "wmax": "100"})
    assert len(r["solutions"]) == 1 and r["solutions"][0]["in_range"] is False
    assert any("вне заданного диапазона" in w for w in r["warnings"])


def test_harmonic_delay_dense_grid():
    """С запаздыванием фаза вращается: сетка ω не реже π/(8τ), решения не
    пропускаются. W = 2e^{−0,5p}/(p+1), идеальное реле: решения — ω_k, где
    ω_k·0,5 + arctg ω_k = π(2k+1), k = 0, 1, …"""
    r = run("harmonic", {"dps": 20, "scheme": {"W": {"num": [2], "den": [1, 1], "tau": "0.5"}},
                         "relay": {"type": "ideal", "b": 1}})
    ws = sorted(_v(s["omega"]) for s in r["solutions"])
    with mp.workdps(40):
        expect = []
        k = 0
        while True:
            w = mp.findroot(lambda x: x / 2 + mp.atan(x) - mp.pi * (2 * k + 1), 2 * mp.pi * (2 * k + 1))
            if w > _v(r["range"]["wmax"]):
                break
            expect.append(w)
            k += 1
    assert len(ws) == len(expect)
    assert all(abs(a - b) < mpf(10) ** -15 * b for a, b in zip(ws, expect))
    assert any("запаздыванием" in w for w in r["warnings"])


# --------------------------------------------- ошибка 7: проверка входа

@pytest.mark.parametrize("dps", [0, -5, "abc", 1e9, 2001, 4, 30.5, True])
def test_dps_limits(dps):
    code, r = _cli("roots", {"dps": dps, "poly": [1, 2, 1]}, timeout=60)
    assert code == 2 and r["type"] == "ValueError" and "dps" in r["error"]


@pytest.mark.parametrize("x", ["1e100000000", "1e-5000", "nan", "inf", "1/0", "2**100000",
                               "9" * 5000, 1e308 * 10])
def test_number_limits(x):
    t0 = time.time()
    code, r = _cli("roots", {"dps": 20, "poly": [1, x]}, timeout=60)
    assert code == 2 and r["type"] in ("ValueError", "OverflowError") and r["error"]
    assert time.time() - t0 < 30


@pytest.mark.parametrize("cmd,req,word", [
    ("step", {"num": [1]}, "den"),
    ("integral", {}, "scheme"),
    ("relay_process", {"scheme": {"W": {"num": [1], "den": [1, 1]}}}, "relay"),
    ("relay_process", {"scheme": {"W": {"num": [1], "den": [1, 1]}}, "relay": {"type": "deadzone", "b": 1}}, "'c'"),
    ("describing", {"relay": {"type": "ideal", "b": 1}}, "«a»"),
    ("freq", {"link": {"num": [1], "den": [1, 1]}}, "omega"),
    ("quasi_roots", {"scheme": {"W": {"num": [1], "den": [1, 0], "tau": "A"}}}, "value"),
    ("roots", {}, "poly"),
    ("roots", {"scheme": {"X": {}}}, "W"),
    ("harmonic", {"scheme": {"W": {"num": [1], "den": [1, 1]}}, "relay": {"type": "magic", "b": 1}}, "magic"),
    ("step", {"num": [1], "den": [1, 1], "band": "2"}, "band"),
    ("relay_process", {"scheme": {"W": {"num": [1], "den": [1, 1]}}, "relay": {"type": "ideal", "b": 1},
                       "t_end": "1e12"}, "t_end"),
    ("roots", {"poly": list(range(1, 150))}, "больше 101"),
])
def test_clear_messages(cmd, req, word):
    """Понятные сообщения вместо KeyError."""
    req = dict(req, dps=req.get("dps", 20))
    code, r = _cli(cmd, req, timeout=60)
    assert code == 2 and r["type"] != "KeyError", r
    assert word in r["error"], r


def test_timeout():
    """Предел времени счёта: поле timeout, ответ — ошибка JSON."""
    t0 = time.time()
    # I₁ при ξ = 10⁻⁴ требует ~10⁵ нулей ε: заведомо дольше 0,5 с
    code, r = _cli("integral", {"dps": 30, "timeout": 0.5,
                                "scheme": {"W": {"num": [1], "den": [1, "2e-4", 0]}}}, timeout=120)
    assert code == 2 and r["type"] == "TimeoutError" and "timeout" in r["error"]
    assert time.time() - t0 < 60


# ------------------------------------------------ ошибка 8: step при малом ξ

@pytest.mark.parametrize("xi", ["1e-2", "1e-3", "1e-4"])
def test_step_small_xi_fast(xi):
    """Раньше время росло как 1/ξ (ξ = 10⁻³ — 63 с, 10⁻⁴ — не дождались).
    Теперь tр ищется окнами от конца назад: время почти не зависит от ξ."""
    x = to_frac(xi)
    t0 = time.time()
    r = run("step", {"dps": 30, "num": [1], "den": [1, str(2 * x), 1]})
    assert time.time() - t0 < 30
    with mp.workdps(80):
        xm = mpf(x.numerator) / x.denominator
        wd = mp.sqrt(1 - xm ** 2)
        assert _covered(r["sigma"], 100 * mp.exp(-mp.pi * xm / wd), r["err_sigma"])
        h = lambda t: 1 - mp.exp(-xm * t) * (mp.cos(wd * t) + xm / wd * mp.sin(wd * t))
        # последний экстремум за трубкой: |h − 1| = e^{−ξkπ/ωd}/... > 0,05
        k = int(mp.floor(mp.log(20 / wd) * wd / (xm * mp.pi)))
        while abs(h((k + 1) * mp.pi / wd) - 1) > mpf("0.05"):
            k += 1
        while abs(h(k * mp.pi / wd) - 1) <= mpf("0.05"):
            k -= 1
        sg = 1 if k % 2 == 1 else -1
        tr = mp.findroot(lambda t: h(t) - 1 - sg * mpf("0.05"), (k * mp.pi / wd, (k + 1) * mp.pi / wd),
                         solver="anderson")
        assert _covered(r["t_r"], tr, r["err_t_r"])


# ------------------------------------------------ ошибка 9: смысл tau_cr

def test_tau_cr_is_additional_delay():
    """τкр — запас запаздывания сверх уже имеющегося в W: при добавке τкр
    фаза на частоте среза равна −180°. tau_cr_total = τ + τкр."""
    r = run("margins", {"dps": 30, "link": {"num": [1], "den_factors": [[1, 0], [1, 1]], "tau": "0.2"}})
    with mp.workdps(60):
        tau = mpf(1) / 5
        wc = _v(r["crossover"][0]["omega"])
        tcr = _v(r["tau_cr"])
        W = lambda w: mp.exp(-mpc(0, w) * (tau + tcr)) / (mpc(0, w) * (mpc(0, w) + 1))
        assert abs(abs(W(wc)) - 1) < mpf(10) ** -25
        assert abs(W(wc) + 1) < mpf(10) ** -25
        assert abs(_v(r["tau_cr_total"]) - (tau + tcr)) < mpf(10) ** -25
