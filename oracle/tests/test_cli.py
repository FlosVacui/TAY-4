"""Интерфейс командной строки: python -m oracle <команда> <json>."""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

import pytest

from fractions import Fraction as F

from mpmath import mp, mpf, mpc

from oracle.cli import run

ROOT = Path(__file__).resolve().parents[2]
STATIC = {"W": {"num": ["A"], "den_factors": [["0.73", 1], ["0.37", 1]]}, "R": {"den": ["1.17", 1]}}


def _cli(cmd, req):
    p = subprocess.run([sys.executable, "-m", "oracle", cmd, json.dumps(req)], cwd=ROOT,
                       capture_output=True, text=True, encoding="utf-8",
                       stdin=subprocess.DEVNULL)
    assert p.returncode == 0, p.stdout + p.stderr
    return json.loads(p.stdout)


def test_cli_critical_gain():
    r = _cli("critical_gain", {"dps": 20, "scheme": STATIC})
    assert r["k_cr"]["exact"] == "3218600/316017"
    assert r["omega_cr"][0].startswith("2.680141389570590")


def test_cli_error_json():
    p = subprocess.run([sys.executable, "-m", "oracle", "nosuch", "{}"], cwd=ROOT,
                       capture_output=True, text=True, encoding="utf-8",
                       stdin=subprocess.DEVNULL)
    assert p.returncode == 2 and "error" in json.loads(p.stdout)


# Независимые ожидания для команд: прямой расчёт в mpmath по формулам,
# без модулей оракула. STATIC при A: W = A/((0,73p+1)(0,37p+1)), R = 1/(1,17p+1).

def _D_static(A):
    """(1,17p+1)(0,73p+1)(0,37p+1) + A по убыванию, дроби (вручную)."""
    a, b, c = F("1.17"), F("0.73"), F("0.37")
    return [a * b * c, a * b + a * c + b * c, a + b + c, 1 + F(A)]


def _W_static(A, w):
    s = mpc(0, w)
    return mpf(A) / ((mpf("1.17") * s + 1) * (mpf("0.73") * s + 1) * (mpf("0.37") * s + 1))


def _deg(z):
    return mp.arg(z) * 180 / mp.pi


def _phi_step_expm(A):
    """h(t) и h'(t) для Φ = A/D(p) в пространстве состояний (своё):
    e^{At} = V e^{Λt} V⁻¹ по собственным числам mp.eig (корни у D простые)."""
    d = [mpf(x.numerator) / x.denominator for x in _D_static(A)]
    d = [x / d[0] for x in d]
    Am = mp.matrix([[0, 1, 0], [0, 0, 1], [-d[3], -d[2], -d[1]]])
    k = mpf(A) / (mpf("1.17") * mpf("0.73") * mpf("0.37"))
    E, V = mp.eig(Am)
    Vi = mp.inverse(V)
    # x1(t) от единичного входа: sum_i V[0,i] Vi[i,2] (e^{λt} − 1)/λ; h' — без деления
    c = [V[0, i] * Vi[i, 2] for i in range(3)]

    def h(t):
        return k * sum(ci * (mp.exp(l * t) - 1) / l for ci, l in zip(c, E)).real

    def w(t):
        return k * sum(ci * mp.exp(l * t) for ci, l in zip(c, E)).real
    return h, w


def test_cmd_scheme_D():
    r = run("scheme", {"scheme": STATIC, "params": {"A": "2"}})
    assert r["D"] == [str(c) for c in _D_static(2)]


def test_cmd_roots_triple():
    r = run("roots", {"dps": 20, "poly": [1, 3, 3, 1]})
    assert len(r["roots"]) == 1 and r["roots"][0]["mult"] == 3
    assert mpf(r["roots"][0]["z"]["re"]) == -1 and mpf(r["roots"][0]["z"]["im"]) == 0
    assert r["stable"] is True and mpf(r["eta"]) == 1 and mpf(r["mu"]) == 0


def test_cmd_routh_values():
    # s⁴ + 2s³ + 3s² + 4s + 5: первый столбец 1, 2, 1, −6, 5 — два правых корня
    r = run("routh", {"poly": [1, 2, 3, 4, 5]})
    assert [row[0]["exact"] for row in r["rows"]] == ["1", "2", "1", "-6", "5"]
    assert (r["n_right"], r["n_imag"], r["n_left"]) == (2, 0, 2)
    assert [h["exact"] for h in r["hurwitz"]] == ["2", "2", "-12", "-60"]


def test_cmd_freq_point():
    r = run("freq", {"dps": 20, "link": {"num": [2], "den": ["2.9", "0.85", 1]}, "omega": ["0.5"]})
    p = r["points"][0]
    with mp.workdps(30):
        W = 2 / (1 - mpf("2.9") * mpf("0.25") + mpc(0, mpf("0.85") * mpf("0.5")))
        assert abs(mpf(p["U"]) - W.real) < mpf(10) ** -18
        assert abs(mpf(p["V"]) - W.imag) < mpf(10) ** -18
        assert abs(mpf(p["A"]) - abs(W)) < mpf(10) ** -18
        assert abs(mpf(p["phi_deg"]) - _deg(W)) < mpf(10) ** -16


def test_cmd_margins_values():
    r = run("margins", {"dps": 20, "scheme": STATIC, "params": {"A": "4"}})
    with mp.workdps(30):
        wc = mpf(r["crossover"][0]["omega"])
        assert abs(abs(_W_static(4, wc)) - 1) < mpf(10) ** -18
        gm = 180 + _deg(_W_static(4, wc))
        assert abs(mpf(r["crossover"][0]["phase_margin_deg"]) - gm) < mpf(10) ** -16
        w180 = mpf(r["phase_crossover"][0]["omega"])
        assert abs(_W_static(4, w180).imag) < mpf(10) ** -18 and _W_static(4, w180).real < 0
        assert abs(mpf(r["phase_crossover"][0]["gain_margin"]) - 1 / abs(_W_static(4, w180))) < mpf(10) ** -17


def test_cmd_peak_values():
    r = run("peak", {"dps": 20, "scheme": STATIC, "params": {"A": "2"}})
    with mp.workdps(30):
        d = [mpf(x.numerator) / x.denominator for x in _D_static(2)]
        phi = lambda w: abs(2 / mp.polyval(d, mpc(0, w)))
        # независимый максимум: сетка и уточнение по производной
        grid = [mpf(i) / 200 for i in range(1, 2000)]
        w0 = max(grid, key=phi)
        wr = mp.findroot(lambda w: mp.diff(phi, w), w0)
        assert abs(mpf(r["omega_r"]) - wr) < mpf(10) ** -15
        assert abs(mpf(r["Amax"]) - phi(wr)) < mpf(10) ** -18
        assert abs(mpf(r["M"]) - phi(wr) / phi(mpf(0))) < mpf(10) ** -18
        wb = mpf(r["bandwidth"])
        assert abs(phi(wb) - phi(mpf(0)) / mp.sqrt(2)) < mpf(10) ** -18


def test_cmd_step_values():
    r = run("step", {"dps": 15, "scheme": STATIC, "params": {"A": "2"}, "times": ["1"]})
    with mp.workdps(25):
        h, w = _phi_step_expm(2)
        yinf = mpf(2) / 3
        assert abs(mpf(r["y_inf"]) - yinf) < mpf(10) ** -14
        tm = mpf(r["t_max"])
        assert abs(w(tm)) < mpf(10) ** -12
        assert abs(mpf(r["h_max"]) - h(tm)) < mpf(10) ** -13
        # глобальный максимум: на сетке нет большего значения
        assert all(h(mpf(i) / 20) <= h(tm) + mpf(10) ** -13 for i in range(0, 400))
        assert abs(mpf(r["sigma"]) - (h(tm) - yinf) / yinf * 100) < mpf(10) ** -11
        tr = mpf(r["t_r"])
        assert abs(abs(h(tr) - yinf) - mpf("0.05") * yinf) < mpf(10) ** -13
        assert all(abs(h(tr + mpf(i) / 10) - yinf) < mpf("0.05") * yinf for i in range(1, 150))
        assert abs(mpf(r["curve"][0]["h"]) - h(mpf(1))) < mpf(10) ** -13


def test_cmd_integral_values():
    r = run("integral", {"dps": 15, "scheme": STATIC, "params": {"A": "2"}})
    with mp.workdps(20):
        h, _ = _phi_step_expm(2)
        eps = lambda t: mpf(2) / 3 - h(t)        # ε = e − e∞ = (1 − h) − 1/3
        T = mpf(60)
        I2 = mp.quad(lambda t: eps(t) ** 2, mp.linspace(0, T, 31))
        assert abs(mpf(r["I2"]) - I2) < mpf(10) ** -12
        # I₁: нули ε на сетке 0,05 и квадратура |ε| по участкам
        g = [mpf(i) / 20 for i in range(0, 1201)]
        zs = [mp.findroot(eps, (a, b), solver="anderson") for a, b in zip(g[:-1], g[1:])
              if eps(a) * eps(b) < 0]
        pts = [mpf(0)] + zs + [T]
        I1 = sum(abs(mp.quad(eps, [a, b])) for a, b in zip(pts[:-1], pts[1:]))
        assert abs(mpf(r["I1"]) - I1) < mpf(10) ** -12


def test_cmd_describing_value():
    r = run("describing", {"dps": 20, "relay": {"type": "deadzone", "b": "2.1", "c": "1.8"}, "a": ["3"]})
    with mp.workdps(30):
        q = 4 * mpf("2.1") / (mp.pi * 3) * mp.sqrt(1 - mpf("1.8") ** 2 / 9)
        assert abs(mpf(r["N"][0]["re"]) - q) < mpf(10) ** -19
        assert mpf(r["N"][0]["im"]) == 0


def test_run_routh_uc03():
    # UC-03 при Kкр-подобном A = 10: многочлен устойчив; Гурвиц Δ₂ > 0
    r = run("routh", {"poly": ["0.316017", "1.5571", "2.27", "11.18"]})
    assert (r["n_right"], r["n_imag"], r["n_left"]) == (0, 0, 3)
    d2 = F("1.5571") * F("2.27") - F("0.316017") * F("11.18")
    assert r["hurwitz"][1]["exact"] == str(d2)


def test_numpy_f64_crosscheck():
    """Вспомогательная сверка в f64: корни numpy против оракула (UC-09)."""
    np = pytest.importorskip("numpy")
    from fractions import Fraction as F
    from mpmath import mp
    from oracle import poly as P, roots as Rt
    from oracle.scheme import Scheme, Link
    W = Link([F(1)], P.prod([P.frac(["0.33", 1]), P.frac(["0.68", 1]), P.frac(["1.41", 1])]))
    D = Scheme(W, Link(P.frac(["0.762", "0.56485"]), P.frac([1, 0]))).D()
    ref = sorted(np.roots([float(c) for c in D]), key=lambda z: (z.real, z.imag))
    with mp.workdps(40):
        ora = sorted(Rt.expand(Rt.roots(D, 30)), key=lambda z: (float(z.real), float(z.imag)))
        for a, b in zip(ref, ora):
            assert abs(complex(a) - complex(b)) < 1e-12
