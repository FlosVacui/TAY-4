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
import warnings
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


def test_losses_of_old_formats():
    """Старый формат хранит не всё: об этом говорят до записи и при ней."""
    plain = tay4.Variant()
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        assert uc05().losses("v3") == [] and uc05().dumps()
        assert plain.losses("vrt") == plain.losses("control2") == [] and plain.dumps("vrt") and plain.dumps("control2")
    v = uc05()
    v.title, v.seed = "Реле", 7
    want = ["название варианта", "порядок блоков R и N", "значения букв: A = 2.037", "зерно случайного воздействия 7"]
    for name, file in (("vrt", "x.vrt"), ("control2", "x.json")):
        assert v.losses(name) == want
        with pytest.warns(UserWarning, match="MSG-059. .*Не сохранится: название варианта; .*A = 2.037; ") as seen:
            old = tay4.Variant.loads(v.dumps(name), file)
        assert len(seen) == 1 and seen[0].filename == __file__
        assert old.get("W") == v.get("W") and old.letters["A"] == ""
    with pytest.raises(ValueError, match="v4"):
        v.losses("v4")
    v.set("H", 1, ["1.23456789"])
    with pytest.raises(tay4.Error, match="MSG-029"):
        v.losses("vrt")


def test_floats_are_taken_as_they_are():
    """Для счёта годится любое число, для записи в вариант — до 16 знаков."""
    v = uc05()
    with pytest.raises(ValueError, match=r"round\(x, 10\)"):
        v.set_letter("A", 1 / 3)
    v.set_letter("A", round(1 / 3, 10))
    v = tay4.Variant()
    v.set("R", 1, [1])
    v.set("W", 3, ["A", 1])
    for a in [1 / 3, 0.1 + 0.2, math.pi, 1e-9 / 7, *(i * 0.1 for i in range(1, 31))]:
        assert tay4.System(v, letters={"A": a}).nyquist([1e-30])["re"][0] == a
    assert v.letters["A"] == ""                                                 # вариант прежний
    # Буквы варианта действуют, если их не заменили
    v.set_letter("A", 5)
    v.set("H", 1, ["B"])
    s = tay4.System(v, letters={"B": "0.1"})
    assert list(s.characteristic) == [1, 1.5]
    p = s.step(tmax=math.pi, tpoints=10)
    assert p["t"][-1] == math.pi and p["t"][5] == math.pi / 2
    assert s.quality(tmax=40 / 3)["y_inf"] == pytest.approx(5 / 1.5)
    for bad in ({"A": math.nan}, {"A": math.inf}, {"A": "B"}, {"A": "x"}, {"E": 1}):
        with pytest.raises(ValueError):
            tay4.System(v, letters=bad)


def test_float_is_the_number_python_prints():
    """0.1 — это 1/10, как у строки и у ключа командной строки, а не ближайшее двоичное."""
    s = tay4.System(uc05())
    for t in (0.1, 0.3, 12.3, 1e-3, 40, 7.25):
        a, b = s.step(t, 100), s.step(repr(t), 100)
        assert all(list(a[k]) == list(b[k]) for k in ("t", "y", "dy_dt")), t
        assert a["t"][-1] == t
    assert s.step(0.1)["t"][600] == 0.03                                        # у двоичного 0.1 — 0.030000000000000002
    # Число длиннее 16 знаков — тоже то, что печатает Python: 0.1 + 0.2 = 0.30000000000000004
    p = s.step(0.1 + 0.2, 10)
    assert p["t"][-1] == 0.1 + 0.2 and p["t"][5] == 0.15000000000000002
    v = uc05()
    v.set("H", 1, ["B"])
    for x in (0.1, 2.3, 1e-30, -0.7):
        a, b = tay4.System(v, letters={"A": x, "B": x}), tay4.System(v, letters={"A": repr(x), "B": repr(x)})
        assert list(a.characteristic) == list(b.characteristic) and a.roots() == b.roots(), x
    for x in (1e-300, "1e-300"):                                               # меньше допустимого — отказ с номером
        with pytest.raises(tay4.Error, match="MSG-042. Числа вне допустимого диапазона"):
            tay4.System(v, letters={"B": x})
    # −0.0 — это 0
    assert list(tay4.System(v, letters={"B": -0.0}).characteristic) == list(tay4.System(v, letters={"B": 0}).characteristic)
    for bad, word in ((math.nan, "NaN"), (math.inf, "inf"), (-math.inf, "-inf")):
        with pytest.raises(ValueError, match=f"tmax = {word}: нужно число"):
            s.step(bad)
        with pytest.raises(ValueError, match=f"A = {word}: нужно число"):
            tay4.System(v, letters={"A": bad})
    for bad in (-0.0, -1e-300):
        with pytest.raises(ValueError, match="tmax: нужно число больше нуля"):
            s.step(bad)
    with pytest.raises(tay4.Error, match="MSG-065"):
        s.step(1e-300)


def test_limits_are_errors_not_crashes():
    """Большие числа точек и списки: исключение, а не конец всего процесса."""
    s = tay4.System(uc05())
    for call in (s.bode, s.nyquist, s.ach):
        for n in (1, 0, -1, 1_000_001, 10**10, 2**63, 2**100):
            with pytest.raises(ValueError, match="points = .*нужно от 2 до 1000000"):
                call(points=n)
        with pytest.raises(MemoryError):
            call(range(1, 2**62))
        with pytest.raises(MemoryError):
            call(range(1, 10**14))
    for call in (s.step, s.quality):
        for n in (9, 2_000_001, 2**63):
            with pytest.raises(ValueError, match="tpoints = .*нужно от 10 до 2000000"):
                call(tpoints=n)
        for t in (0, -1, math.nan, math.inf, "0", "x"):
            with pytest.raises(ValueError):
                call(tmax=t)
    with pytest.raises(ValueError, match="параметров больше 20"):
        tay4.Variant().set("W", 21, range(2**62))
    # Длина своего списка частот не ограничена
    assert len(s.nyquist(range(1, 1_100_001))["re"]) == 1_100_000
    assert len(s.nyquist(points=1_000_000)["re"]) == 1_000_000


def test_quality_without_a_process():
    """Процесс не начался: частотные показатели и корни есть, причина — в missing."""
    v = tay4.Variant()
    v.set("R", 1, [1])
    v.set_formula("W", "2*exp(-1000p)/(p+1)")
    s = tay4.System(v)
    with pytest.raises(tay4.Error, match="MSG-014"):
        s.step(tmax=0.001, tpoints=10)
    q = s.quality(tmax=0.001, tpoints=10, wmax=10)
    assert q["wc"] == pytest.approx(3**0.5) and q["eta"] is not None
    assert q["sigma"] is q["t_settle"] is None and q["missing"]["sigma"].startswith("MSG-014.")


def test_own_exception_of_a_signal_handler():
    class Stop(Exception):
        pass

    def handler(*_):
        raise Stop("свой")
    old = signal.signal(signal.SIGINT, handler)
    timer = threading.Timer(0.2, signal.raise_signal, (signal.SIGINT,))
    try:
        timer.start()
        with pytest.raises(Stop, match="свой"):
            tay4.System(uc05()).step(tpoints=2_000_000)
    finally:
        timer.join()
        signal.signal(signal.SIGINT, old)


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


def test_sensitive_process_is_reported():
    """Осциллятор с кубической силой: ошибка растёт сама. Замечание не теряется и рядом с отказом."""
    v = tay4.Variant()
    v.order = "N"
    v.set("R", 1, [1])
    v.set("H", 1, [0])
    v.set("v", 3, ["0.5", "3.6"])
    v.set_formula("W", "1/(p+1)")
    v.set_formula("G", "9/(p^2+0.9p)")
    v.set("N", 7, [-1, 0, 1])
    v.set("f", 1, [0])
    assert tay4.System(v).step(tmax=5, tpoints=50)["notes"] == []
    note = tay4.System(v).step(tmax=41, tpoints=410)["notes"]
    assert len(note) == 1 and note[0].startswith("sensitive after t=8.")
    v.set("N", 7, [-1, 0, 1, 0, "-0.00000001"])
    v.set("f", 6, [20000, 40])
    p = tay4.System(v).step(tmax=45, tpoints=450)
    kind, after, at, apart = p["notes"][0].split()
    assert (p["stop"].reason, kind, after) == ("overflow", "sensitive", "after")
    assert 8 < float(at.removeprefix("t=")) < 10 and float(apart.removeprefix("apart=")) > 1e-3
    # Проверка не дошла до конца: скорости быстрее наименьшего шага
    v = tay4.Variant()
    v.order = "N"
    for place, kind, values in (("W", 15, ["2.5", "2.66", "2.73", "0.054"]), ("R", 19, ["0.088", "0.081"]), ("H", 1, ["0.28"]),
                                ("G", 3, ["0.065", "2.12"]), ("N", 7, ["1.81", "0.067", "0.009", "2.13", "1.5"]),
                                ("f", 7, ["0.23", "-0.84", "0.059", "0.3", "0.53"]), ("g", 9, ["-197", "0.01", "0.008"]),
                                ("v", 4, ["-0.5", "0"]), ("z", 6, ["0", "0.016"])):
        v.set(place, kind, values)
    note = tay4.System(v).step(tmax="1.5", tpoints=50)["notes"]
    assert len(note) == 1 and note[0].startswith("unverified after t=0.0")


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
            tay4.System(v).step(tpoints=2_000_000)
    finally:
        done.set()
        thread.join()
    assert len(ticks) >= 20                                                     # счёт не держал интерпретатор


def test_minimum():
    s = tay4.System(tay4.Variant.load(EXAMPLES / "uc-05.json"))
    m = s.minimum(a=(0.5, 12, 0.5), curves=True)
    names = ("A", "B", "I1", "I2", "treg", "T")
    assert all(memoryview(m[k]).format == "d" and len(m[k]) == 24 for k in names) and len(m["code"]) == 24
    assert (m["total"], m["count"], m["skipped"], m["only_among_counted"], m["stop"]) == (24, 19, {"unstable": 5}, False, None)
    assert list(m["A"]) == [0.5 * (i + 1) for i in range(24)] and set(m["B"]) == {0}
    for name in ("I1", "I2", "treg"):
        good = [(x, i) for i, x in enumerate(m[name]) if not math.isnan(x)]
        assert len(good) == 19 and m["code"][19:] == ["unstable"] * 5 and m["code"][:19] == [None] * 19
        best = m["best"][name]
        assert (best[name], best["n"]) == min(good) and best["A"] == m["A"][best["n"]] and best["T"] == 50
        curve = m["curves"][name]
        assert curve["t"][-1] == 50 and len(curve["t"]) == len(curve["e"])
    assert m["best"]["treg"]["edge"] == {"A": "first", "B": None}
    assert (m["slowest"]["n"], m["slowest"]["A"], m["slowest"]["T"]) == (18, 9.5, 50)
    # I1 лучшего — интеграл его же кривой
    t, e = m["curves"]["I1"]["t"], list(map(abs, m["curves"]["I1"]["e"]))
    area = sum((t[i + 1] - t[i]) * (e[i + 1] + e[i]) / 2 for i in range(len(t) - 1))
    assert area == pytest.approx(m["best"]["I1"]["I1"], rel=1e-4)


def same(x, y):
    """Ответы поиска совпали до бита."""
    return all((list(map(repr, x[k])) == list(map(repr, y[k]))) for k in ("A", "B", "I1", "I2", "treg", "T", "code")) and x["best"] == y["best"]


def test_minimum_numbers_and_threads():
    v = tay4.Variant()
    v.set("R", 6, [1, "B"])
    v.set_formula("W", "A/((p+1)*(0.5p+1))")
    s = tay4.System(v, letters={"A": 1, "B": 1 / 3})
    # 0.1 и '0.1' — одно и то же; число длиннее 16 знаков не режется
    a = s.minimum((0.1, 0.7, 0.2), (0.5, 1.5, 0.5), settling=7.3)
    assert same(a, s.minimum(("0.1", "0.7", "0.2"), ["0.5", "1.5", "0.5"], settling="7.3"))
    assert list(a["A"][:4]) == [0.1, 0.3, 0.5, 0.7] and list(a["B"][::4]) == [0.5, 1, 1.5]
    assert a["best"].keys() == {"I1", "I2"} and set(a["treg"]) == {7.3} and a["slowest"] is None and a["curves"] == {}
    # Буква без диапазона — на значении системы
    b = s.minimum(a=(1, 2, 1))
    assert set(b["B"]) == {1 / 3} and same(b, s.minimum((1, 2, 1), (1 / 3, 1 / 3, 0)))
    for n in (1, 2, 5, 16):
        assert same(a, s.minimum((0.1, 0.7, 0.2), (0.5, 1.5, 0.5), 7.3, threads=n))


def test_minimum_in_mode_1_1_warns():
    s = tay4.System(uc05(), mode="1.1")
    with pytest.warns(UserWarning, match="на своём отрезке") as seen:
        m = s.minimum(a=(1, 3, 1))
    assert len(seen) == 1 and seen[0].filename == __file__ and len(set(m["T"])) == 3 and m["slowest"] is None
    with pytest.warns(UserWarning):
        m = s.minimum(a=(0.5, 12, 0.5))
    # Соседи 4 и 4,5 по I2 различаются меньше ошибки прямоугольников
    assert (m["best"]["I2"]["n"], m["best"]["I2"]["close"], m["best"]["I1"]["close"]) == (8, 7, None)
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        s.minimum(a=(1, 3, 1), settling=10)
        tay4.System(uc05()).minimum(a=(1, 3, 1))


def test_minimum_says_what_it_changed():
    s = tay4.System(uc05())
    with pytest.warns(UserWarning, match="время регулирования 60 с заменено на 50 с") as seen:
        m = s.minimum(a=(1, 3, 1), settling=60)
    assert len(seen) == 1 and seen[0].filename == __file__ and set(m["treg"]) == {50}
    with pytest.warns(UserWarning, match="шаг не укладывается в диапазон: последнее A — 3.2, а не 3") as seen:
        m = s.minimum(a=(0.8, 3, 0.4), settling=0.7)
    assert len(seen) == 1 and m["A"][-1] == 3.2 and set(m["T"]) == {0.7}
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        s.minimum(a=(0.1, 0.7, 0.2), settling=50)


def test_minimum_without_an_answer():
    s = tay4.System(uc05())
    m = s.minimum(a=(20, 30, 5), curves=True)
    assert (m["count"], m["best"], m["curves"], m["skipped"]) == (0, {}, {}, {"unstable": 3})
    assert m["stop"].msg == "MSG-015" and all(map(math.isnan, m["I1"]))
    # Ошибка посередине перебора: до неё посчитано
    v = uc05()
    v.set("f", 8, [1, "A"])
    m = tay4.System(v).minimum((2, -3, -1), settling=5)
    assert m["code"] == [None, None] + ["notCounted"] * 4 and m["stop"].msg == "MSG-007"
    assert m["only_among_counted"] and m["best"]["I1"]["n"] in (0, 1)
    for wrong, text in [
        (dict(), "Не задан диапазон"), (dict(a=(0, 1)), "a: нужно три числа"), (dict(a=(0, 1, 0)), "Диапазон A: шаг"),
        (dict(a=(3, 0.5, 0.5)), "Диапазон A: от 3 до 0.5 шаг должен быть отрицательным, -0.5"), (dict(a=(0, 1, 1e-6)), "больше 10001"), (dict(b=(0, 1, 1)), "буквы B в схеме нет"),
        (dict(a=(0, 1, math.nan)), "a = NaN"), (dict(a=(0, 1, "x")), "a = 'x'|a = \"x\""), (dict(a=("", 1, 1)), "пустая строка"),
        (dict(a=(1, 2, 1), settling=0), "settling"), (dict(a=(1, 2, 1), settling=-1), "settling"),
        (dict(a=(1, 2, 1), settling=math.inf), "settling"), (dict(a=(1, 2, 1), threads=0), "threads = 0"),
        (dict(a=(1, 2, 1), threads=10**30), "threads = "), (dict(a=range(2**62)), "a: нужно три числа"),
        (dict(a="131"), "a: нужно три числа — от, до, шаг"), (dict(a=b"131"), "a: нужно три числа"), (dict(a=(1, 2, 1e-11)), "шаг слишком мал"),
    ]:
        with pytest.raises(ValueError, match=text):
            s.minimum(**wrong)
    with pytest.raises(TypeError):
        s.minimum(a=(0, 1, None))
    with pytest.raises(tay4.Error, match="MSG-015.*Система нелинейна"):
        tay4.System(tay4.Variant.load(EXAMPLES / "uc-07.json")).minimum(a=(1, 2, 1))
    with pytest.raises(tay4.Error, match="MSG-006") as e:
        tay4.System(tay4.Variant.load(EXAMPLES / "uc-01.json")).minimum(a=(1, 2, 1))
    assert e.value.msg == "MSG-006"


def test_minimum_stops_on_ctrl_c_and_lets_others_run():
    s = tay4.System(tay4.Variant.load(EXAMPLES / "uc-04.json"))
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
            s.minimum(a=(0, 1, 0.0001), settling=50)
        assert time.perf_counter() - ticks[19] < 2
    finally:
        done.set()
        thread.join()
    assert len(ticks) >= 20
    assert s.minimum(a=(0, 0.2, 0.1))["count"] == 3                             # система цела
