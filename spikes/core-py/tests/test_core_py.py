"""Тест модуля PyO3 (п. 8 ADR-0001): pytest вызывает ядро напрямую и
сверяет с оракулом mpmath (1.5) по ПД-17 политики допусков.

Перед запуском: python spikes/core-py/build_ext.py
    python -m pytest spikes/core-py/tests -q
"""
import sys
from fractions import Fraction
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]                 # корень TAY-4
sys.path.insert(0, str(HERE.parents[1] / "target" / "pyext"))
sys.path.insert(0, str(ROOT))

tay4_core = pytest.importorskip("tay4_core")
from oracle.cli import run as oracle_run   # noqa: E402

U = 2.0 ** -53
UD = 2.0 ** -104          # u_d «с запасом», tolerances.md, раздел 2

POLYS = {
    "W10": [1.0, -55.0, 1320.0, -18150.0, 157773.0, -902055.0, 3416930.0, -8409500.0, 12753576.0, -10628640.0, 3628800.0],
    "uc03_A1": [0.316017, 1.5571, 2.27, 2.0],
    "rhp": [1.0, 4.3, 5.4, 41.8, 18.2, -22.5],
}


def oracle_roots(coef):
    out = oracle_run("roots", {"dps": 30, "poly": [str(Fraction(c)) for c in coef]})
    zs = []
    for r in out["roots"]:
        z = complex(float(r["z"]["re"]), float(r["z"]["im"]))
        zs += [z] * int(r["mult"])
    return zs


@pytest.mark.parametrize("name", sorted(POLYS))
def test_roots_vs_oracle(name):
    coef = POLYS[name]
    got, stage = tay4_core.roots(coef)
    ref = oracle_roots(coef)
    assert len(got) == len(ref)
    n = len(coef) - 1
    for z in ref:
        g = min((complex(*w) for w in got), key=lambda w: abs(w - z))
        prod = 1.0
        for w in ref:
            if w is not z:
                prod *= abs(z - w)
        bm = 0.0
        for c in coef:
            bm = bm * abs(z) + abs(c)
        c_n = 8 * (n + 1)          # tolerances.md, раздел 2
        tol = 4 * U * abs(z) + c_n * UD * bm / (abs(coef[0]) * prod)   # ПД-17, пара А
        assert abs(g - z) <= tol, (name, z, g, tol, stage)


def test_routh_vs_oracle():
    for coef in ([1.0, 0, 0, 0, -1.0], [1.0, 0, 6, 20, -256, 0, -1536, -5120], [0.316017, 1.5571, 2.27, 13.0]):
        o = oracle_run("routh", {"poly": [str(Fraction(c)) for c in coef]})
        assert tay4_core.routh_pair(coef) == (o["n_right"], o["n_imag"])
