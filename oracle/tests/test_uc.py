"""Числа UC-01…UC-09: оракул против «Ожидаемого результата» use-cases.md.

Совпадение — округление значения оракула до знаков ожидания. Известные
расхождения не подгоняются: они перечислены в KNOWN с выводом, кто прав,
и для каждого есть отдельный тест с доказательством.
"""
from __future__ import annotations

from fractions import Fraction as F

import pytest
from mpmath import mp, mpf

from oracle import step as St, poly as P
from oracle.tests import uc_cases as U

KNOWN = {
    ("UC-02", "ξ=0.2 tmax"):
        "tmax = πT/√(1−ξ²) = 3,84764949…; правильно 3,8476. В UC 3,8477 — двойное округление (3,84765).",
    ("UC-09", "K₂=0,56485: σ, %"):
        "При K₂ = 0,56485 (как вводится в схему) σ = 8,09132 %; 8,0912 % из UC получено при "
        "K₂ = 0,0466/0,0825 = 0,564848… без округления (см. вариант K₂=0,0466/0,0825).",
    ("UC-09", "K₂=0,56485: η·T₀"):
        "η·T₀ = 0,0429615 при K₂ = 0,56485; 0,042962 в UC — от неокруглённого K₂ "
        "(η = 0,5207471) или от округлённого η = 0,52075.",
}


def _cases(fn):
    return [pytest.param(c, id=f"{c[0]}:{c[1]}") for c in fn()]


LINEAR = [U.uc01, U.uc02, U.uc03, U.uc04, U.uc05, U.uc06, U.uc07, U.uc08, U.uc09]


@pytest.mark.parametrize("case", [c for fn in LINEAR for c in _cases(fn)])
def test_uc_number(case):
    uc, name, expected, value = case
    if (uc, name) in KNOWN:
        assert not U.agree(expected, value), "расхождение исчезло — обновить KNOWN"
        assert abs(U.last_digit_diff(expected, value)) < 2
        return
    assert U.agree(expected, value), (uc, name, expected, mp.nstr(mpf(value), 12))


@pytest.mark.parametrize("row", U.PROCESS_TABLE, ids=[r[0] for r in U.PROCESS_TABLE])
@pytest.mark.parametrize("delta", ["1e-4", "0"])
def test_uc07_process(row, delta):
    """Колонки «процесс» UC-07: амплитуда, ω, период на 300…500 с."""
    t, As, ws, Ts, ws0, Ts0 = row
    r = U.uc07_process(t, F(1, 10000) if delta == "1e-4" else F(0))
    exp = (As, ws, Ts) if delta == "1e-4" else (As, ws0, Ts0)
    for e, v in zip(exp, (r["amplitude"], r["omega"], r["period"])):
        assert U.agree(e, v), (t, delta, e, mp.nstr(v, 10))


def test_known_uc02_tmax():
    with mp.workdps(40):
        t = mp.pi * mpf("1.2") / mp.sqrt(1 - mpf("0.04"))
        assert mp.nstr(t, 9) == "3.84764949"
        r = St.indicators([F("4.2")], [F("1.44"), F("0.48"), 1], "0.05", 30)
        assert abs(r["t_max"] - t) < mpf(10) ** -25


def test_known_uc09_variants():
    rows = {name: (exp, val) for uc, name, exp, val in U.uc09()}
    # вариант с точным K₂ совпадает с UC во всех числах
    for name, (exp, val) in rows.items():
        if name.startswith("K₂=0,0466/0,0825:"):
            assert U.agree(exp, val), name
    # независимый расчёт ревьюера (RV-1.5-1, .scratch/rv-1.5/indep2.py ->
    # indep_part2.json, без кода оракула)
    with mp.workdps(60):
        assert abs(rows["K₂=0,56485: σ, %"][1]
                   - mpf("8.091323762302800689740645385912720347052")) < mpf("1e-25")
        assert abs(rows["K₂=0,0466/0,0825: σ, %"][1]
                   - mpf("8.091214497884990918024505389561518921802")) < mpf("1e-25")
        assert abs(rows["K₂=0,56485: η·T₀"][1]
                   - mpf("0.04296148373170688177251154075100956578309")) < mpf("1e-25")
