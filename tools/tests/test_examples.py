"""Примеры моделей (FR-HLP-006): файлы app/examples и числа fixtures/examples.json.

  python -m pytest tools/tests/test_examples.py -q

Те же числа ядро сверяет в app/tests/unit/examples.test.ts.
"""
import json
import re
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "tools"), str(ROOT / "tools/tests")]
import examples_oracle as own  # noqa: E402
import variant_v3 as v3  # noqa: E402
from mini_schema import is_valid  # noqa: E402

FILES = sorted(own.FILES.glob("*.json"))
SCHEMA = json.loads((ROOT / "schemas/variant-v3.schema.json").read_text(encoding="utf-8"))


@pytest.mark.parametrize("path", FILES, ids=lambda p: p.stem)
def test_file_is_valid_and_stable(path):
    data = path.read_bytes().replace(b"\r\n", b"\n")
    assert is_valid(json.loads(data), SCHEMA)
    got = v3.read_bytes(data, path.name)
    assert got.source == "v3" and got.warnings == []
    assert v3.dumps_v3(got.doc) == data


def test_list_and_words():
    """Список программы, файлы и названия; номеров работ, вариантов и заданий в текстах нет."""
    listed = re.findall(r"^  '([\w-]+)',$", (ROOT / "app/session/examples.ts").read_text(encoding="utf-8"), re.M)
    assert sorted(listed) == [p.stem for p in FILES]
    books = {lang: json.loads((ROOT / f"app/i18n/{lang}.json").read_text(encoding="utf-8")) for lang in ("ru", "en")}
    for path in FILES:
        title = json.loads(path.read_text(encoding="utf-8"))["title"]
        assert title == books["ru"][f"example.{path.stem}"]
        for book in books.values():
            text = book[f"example.{path.stem}"] + " " + book[f"exampleNote.{path.stem}"]
            assert "\n" not in text and not re.search(r"лаборатор|задани|вариант|\bUC\b|№|laborator|assignment|variant", text, re.I)


def test_process_against_oracle():
    """Свой счёт процесса — против оракула там, где тот считает: линейная система и реле с запаздыванием."""
    model = own.example("pi-oscillatory")
    mine, theirs = own.Process(model, 6), own.ask("step", model, times=["1", "3", "5"])
    for time, value in zip((1, 3, 5), theirs["curve"]):
        [(start, _, y, *_)] = [p for p in mine.pieces if abs(p[0] - time) < own.TINY]
        assert abs(y[0] - own.mpf(value["h"] if isinstance(value, dict) else value)) < 1e-15
    relay = {**own.example("relay-delay"), "v": (1, []), "f": (1, [own.Fraction(5)])}
    mine = own.Process(relay, 4, "N").switches
    theirs = own.ask("relay_process", relay, t_end=4, order="N", s0=1, f=[[0, 5]],
                     relay={"type": "general", "b": "50", "c_on": "1.0001", "c_off": "-1.0001"})["switches"]
    assert len(mine) >= 3
    for a, b in zip(mine, [t for t, *_ in theirs if own.mpf(t) > 0], strict=True):
        assert abs(a - own.mpf(b)) < 1e-14


def test_numbers_are_up_to_date(monkeypatch):
    # Точность mpmath общая: от чужой числа не зависят
    monkeypatch.setattr(own.mp, "dps", 15)
    assert own.differences(json.loads(own.OUT.read_text(encoding="utf-8")), own.numbers()) == []
