"""Проверка логики launch.py без запуска оболочек (R-2.4-14, R-2.4-17).

python -m pytest spikes/ui/bench/test_launch.py -q
"""

import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import launch  # noqa: E402


def ns(**kw):
    d = dict(flags="", env=[], display2=False, wait_report=None, require_fps=False)
    d.update(kw)
    return argparse.Namespace(**d)


def test_display2_only_with_key():
    base = {"TAY4_DISPLAY2": "1", "PATH": "x"}
    assert "TAY4_DISPLAY2" not in launch.make_env(ns(), Path("o"), base)
    assert launch.make_env(ns(display2=True), Path("o"), base)["TAY4_DISPLAY2"] == "1"
    assert launch.make_env(ns(), Path("o"), base)["TAY4_BENCH"] == "1"


def test_missing_report_is_error():
    a = ns(wait_report="bench")
    assert launch.check(a, [{"report": None, "exit_code": 3}])
    assert not launch.check(a, [{"report": {"fps": []}}])


def test_require_fps():
    a = ns(wait_report="bench", require_fps=True)
    assert launch.check(a, [{"report": {"fps": [], "transfer": [1]}}])
    assert not launch.check(a, [{"report": {"fps": [{"fps_med": 60}]}}])


def test_first_frame_needed_without_report():
    a = ns()
    assert launch.check(a, [{"exit_code": 101}])
    assert launch.check(a, [{"first_frame_error": "кадр не пришёл"}])
    assert not launch.check(a, [{"first_frame_ms": 900.0}])
