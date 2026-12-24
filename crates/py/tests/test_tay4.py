"""Тесты модуля Python `tay4`. Модуль собирает crates/py/build_ext.py; папку с ним называет TAY4_PYEXT.

  python crates/py/build_ext.py
  python -m pytest crates/py/tests -q

Совпадение с командной строкой до бита проверяет crates/cli/scripts/cli_check.py.
"""
import json
import math
import os
import signal
import sys
import threading
import time
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, os.environ.get("TAY4_PYEXT", str(ROOT / "target/pyext")))

import tay4  # noqa: E402

EXAMPLES = ROOT / "schemas/examples"


def uc05():
    v = tay4.Variant()
    v.set("W", 5, ["A", 0, 0.73, "0.37"])
    v.set("R", 10, [1.17])
    v.set_letter("A", 2.037)
    v.order = "R"
    return v


def test_variant_from_code_equals_file():
    v = uc05()
    file = tay4.Variant.load(EXAMPLES / "uc-05.json")
    assert file.warnings == [] and [file.get(p) for p in "WRHGNfgvz"] == [v.get(p) for p in "WRHGNfgvz"]
    v.title = "Реле \\ \"1\""
    assert tay4.Variant.loads(v.dumps()).dumps() == v.dumps() and json.loads(v.dumps())["title"] == v.title
    assert v.get("W") == (5, ["A", "0", "0.73", "0.37"], "") and v.letters["A"] == "2.037"
    assert (v.order, v.seed, repr(v)) == ("R", 0, "<tay4.Variant W5 R10 H1 G1 N1 f1 g1 v1 z1>")
    old = tay4.Variant.loads(v.dumps("vrt"), "x.vrt")
    assert old.get("W") == v.get("W") and old.letters["A"] == ""
    assert json.loads(v.dumps("control2"))["format"] == "CONTROL 2 variant"


def test_uc_05_numbers():
    s = tay4.System(uc05())
    q = s.quality(tmax=40)
    for name, want in {"M": 1.3248, "y_inf": 0.67073, "error": 32.927, "sigma": 24.206, "t_settle": 4.9975, "eta": 0.62073,
                       "w180": 2.6801, "stability": "stable"}.items():
        assert q[name] == (want if isinstance(want, str) else pytest.approx(want, rel=2e-5)), name
    assert q["missing"] == {}
    assert (s.order, s.routh()) == (3, (0, 0))
    assert list(s.characteristic) == pytest.approx([0.316017, 1.5571, 2.27, 3.037], rel=1e-15)
    roots = s.roots()
    assert [len(roots[k]) for k in ("closed", "open_pole", "open_zero")] == [3, 3, 0]
    assert roots["closed"][0] == roots["closed"][1].conjugate()


def test_series_are_buffers_with_codes():
    v = tay4.Variant()
    v.set("R", 1, [1])                                                          # по умолчанию R = 0
    v.set_formula("W", "1/(p^2+1)")
    s = tay4.System(v)
    b = s.bode([0.5, 1, 2])
    assert memoryview(b["L_dB"]).format == "d" and list(b["w"]) == [0.5, 1, 2]
    assert b["code"] == [None, "pole", None] and math.isnan(b["L_dB"][1]) and math.isnan(b["phi_deg"][1])
    assert s.nyquist([1])["code"] == ["pole"] and s.ach([1.0])["A"][0] == pytest.approx(1.0)
    assert len(s.nyquist(wmin=0.1, wmax=10, points=5)["re"]) == 5
    q = s.quality()
    assert q["sigma"] is None and q["missing"]["sigma"] == "unstable" and q["missing"]["psi"]


def test_process():
    v = tay4.Variant.load(EXAMPLES / "uc-07.json")
    p = tay4.System(v).step(tmax="50", tpoints=5000)
    assert len(p["t"]) == len(p["y"]) == len(p["dy_dt"]) == 5001 and p["stop"] is None and p["t"][-1] == 50
    assert max(p["y"][4000:]) == pytest.approx(4.451 * 1.0021, rel=3e-4)
    # y'' = 100·y переполняется: готовая часть есть, причина — исключение с кодами
    v = tay4.Variant()
    v.set("R", 1, [1])
    v.set_formula("W", "1/(1-0.01p^2)")
    v.set("H", 1, [0])
    p = tay4.System(v).step(tmax=100, tpoints=100)
    assert 40 < len(p["t"]) < 100 and all(map(math.isfinite, p["y"]))
    assert (p["stop"].msg, p["stop"].reason) == ("MSG-065", "overflow")


def test_errors_have_codes():
    with pytest.raises(tay4.Error, match="MSG-007. Неверно задан элемент системы. Звено: W") as e:
        tay4.System(tay4.Variant())
    assert (e.value.msg, e.value.reason) == ("MSG-007", None)
    with pytest.raises(tay4.Error, match="Строка 1, знак 1") as e:
        tay4.Variant.loads(b"[]")
    assert (e.value.msg, e.value.reason) == ("MSG-027", "not_json")
    v = uc05()
    with pytest.raises(tay4.Error) as e:
        v.set_formula("W", "1/(p+")
    assert e.value.msg == "MSG-012" and v == uc05()
    v.set("H", 1, ["1.23456789"])
    with pytest.raises(tay4.Error) as e:
        v.dumps("vrt")
    assert e.value.msg == "MSG-029"
    with pytest.raises(OSError):
        tay4.Variant.load(ROOT / "нет такого.json")


@pytest.mark.parametrize("change", [
    lambda v: v.set("Q", 1), lambda v: v.set("W", 22), lambda v: v.set("W", 1, ["1,5"]), lambda v: v.set("W", 1, [math.nan]),
    lambda v: v.set("W", 1, [1 / 3]), lambda v: v.set("W", 1, ["1"] * 21), lambda v: v.set_letter("E", 1),
    lambda v: v.set_letter("A", "B"), lambda v: setattr(v, "order", "x"), lambda v: v.dumps("v4"),
    lambda v: tay4.System(v, openpt="y"), lambda v: tay4.System(v, pade=3), lambda v: tay4.System(v, pade=6, mode="1.1"),
    lambda v: tay4.System(v).step(tmax=0), lambda v: tay4.System(v).quality(band=0),
])
def test_bad_values_are_refused_and_change_nothing(change):
    v = uc05()
    with pytest.raises(ValueError):
        change(v)
    assert v == uc05()


def test_system_does_not_follow_the_variant():
    v = uc05()
    s = tay4.System(v)
    before = list(s.characteristic)
    v.set_letter("A", 5)
    assert list(s.characteristic) == before and list(tay4.System(v).characteristic) != before


def test_ctrl_c_stops_the_count_and_other_threads_run():
    v = tay4.Variant.load(EXAMPLES / "uc-04.json")
    ticks, done = [], threading.Event()

    def clock():
        while not done.wait(0.01):
            ticks.append(time.perf_counter())
            if len(ticks) == 20:
                signal.raise_signal(signal.SIGINT)
    thread = threading.Thread(target=clock)
    thread.start()
    try:
        with pytest.raises(KeyboardInterrupt):
            tay4.System(v).nyquist(points=20_000_000)
    finally:
        done.set()
        thread.join()
    assert len(ticks) >= 20                                                     # счёт не держал интерпретатор
