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

# Расхождений нет. Прежние три (UC-02 tmax при ξ = 0,2; UC-09 σ и η·T₀ при
# K₂ = 0,56485) исправлены в use-cases.md (задание 1.6-2, 11.12.2026) и
# проверяются как совпадения; доказательства — test_known_uc02_tmax и
# test_known_uc09_variants.
KNOWN: dict = {}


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
    """UC-02, ξ = 0,2: tmax = πT/√(1−ξ²) = 3,84764949… → 3,8476 (одно округление)."""
    with mp.workdps(40):
        t = mp.pi * mpf("1.2") / mp.sqrt(1 - mpf("0.04"))
        assert mp.nstr(t, 9) == "3.84764949"
        r = St.indicators([F("4.2")], [F("1.44"), F("0.48"), 1], "0.05", 30)
        assert abs(r["t_max"] - t) < mpf(10) ** -25


def test_known_uc09_variants():
    rows = {name: (exp, val) for uc, name, exp, val in U.uc09()}
    # оба варианта K₂ совпадают с UC во всех числах: введённый 0,56485 —
    # с «Ожидаемым результатом», точный 0,0466/0,0825 — с отдельной строкой UC
    for name, (exp, val) in rows.items():
        assert U.agree(exp, val), name
    assert rows["K₂=0,56485: σ, %"][0] == "8.0913"
    assert rows["K₂=0,0466/0,0825: σ, %"][0] == "8.0912"
    assert rows["K₂=0,56485: η·T₀"][0] == "0.042961"
    assert rows["K₂=0,0466/0,0825: η·T₀"][0] == "0.042962"
    # независимый расчёт ревьюера RV-1.5-1, без кода оракула
    with mp.workdps(60):
        assert abs(rows["K₂=0,56485: σ, %"][1]
                   - mpf("8.091323762302800689740645385912720347052")) < mpf("1e-25")
        assert abs(rows["K₂=0,0466/0,0825: σ, %"][1]
                   - mpf("8.091214497884990918024505389561518921802")) < mpf("1e-25")
        assert abs(rows["K₂=0,56485: η·T₀"][1]
                   - mpf("0.04296148373170688177251154075100956578309")) < mpf("1e-25")
