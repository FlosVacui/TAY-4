"""Скорость (tools/ci/speed.py, .github/workflows/speed.yml): разбор замера и правило «два запуска подряд».

  python -m pytest tools/tests/test_speed.py -q
"""
import json
import sys
import urllib.error

import pytest
from test_ci import FLOWS, ROOT

import speed

CASES = json.loads((ROOT / "fixtures/speed.json").read_text(encoding="utf-8"))["rows"]
NORMS = {row["id"]: row for row in CASES if "norm_ms" in row}
ES1, ES2 = NORMS["es1"]["name"], NORMS["es2"]["name"]


def report(**medians):
    """Вывод примера speed: у каждого случая 1 мс, если не сказано иное."""
    rows = [{**row, "threads": 1, "median_ms": medians.get(row["id"], 1.0), "min_ms": 0.5, "max_ms": 2.0, "reference_ms": 8.0,
             "ratio": 0.125} for row in CASES]
    return {"os": "windows", "cpu": "ЦП", "cores": 4, "runs": 20, "rows": rows}


def steps(*names, end="success"):
    return [{"steps": [{"name": name, "conclusion": end} for name in names]}]


OK, SLOW = steps("Замер", "Норма"), steps("Замер", "Норма", speed.OVER + ES1)
BROKEN = [{"steps": [{"name": "Замер", "conclusion": "failure"}, {"name": speed.OVER + ES1, "conclusion": "skipped"}]}]
CANCELLED = [{"steps": []}]
# Отметка — только успешный шаг
FAILED_MARK = [{"steps": [{"name": "Замер", "conclusion": "success"}, {"name": speed.OVER + ES1, "conclusion": "failure"}]}]
HOME = "мы/tay4"


def run(monkeypatch, tmp_path, measured, past=(), attempts=(), event="push", number=100, home="",
        theirs=HOME):
    """Код и вывод. `past` — прошлые запуски, новые первыми: номер, событие, задания. `attempts` — прежние попытки.

    `home` — копия, откуда пришёл запрос, `theirs` — откуда прошлые запуски; `None` — копию удалили.
    """
    runs = [{"id": f"r{n}", "run_number": n, "event": kind, "head_repository": theirs and {"full_name": theirs}}
            for n, kind, _ in past]
    lists = {f"actions/runs/r{n}/jobs": jobs for n, _, jobs in past}
    lists |= {f"actions/runs/own/attempts/{n}/jobs": jobs for n, jobs in enumerate(attempts, 1)}
    asked = []
    monkeypatch.setattr(speed.verdict, "get", lambda path: asked.append(path) or {"workflow_runs": runs})
    monkeypatch.setattr(speed.verdict, "pages", lambda path, key: lists[path])
    file, output, summary = (tmp_path / name for name in ("speed.json", "output.txt", "summary.md"))
    file.write_text(json.dumps(measured), encoding="utf-8")
    output.unlink(missing_ok=True)
    for name, value in {"GITHUB_ACTIONS": "true", "GITHUB_RUN_ID": "own", "GITHUB_RUN_ATTEMPT": str(len(attempts) + 1),
                        "GITHUB_RUN_NUMBER": str(number), "GITHUB_EVENT_NAME": event, "GITHUB_REF_NAME": "main",
                        "GITHUB_HEAD_REF": "work/a" if event == "pull_request" else "", "GITHUB_OUTPUT": str(output),
                        "GITHUB_STEP_SUMMARY": str(summary), "GITHUB_REPOSITORY": HOME, "HEAD_REPOSITORY": home}.items():
        monkeypatch.setenv(name, value)
    monkeypatch.setattr(sys, "argv", ["speed.py", str(file)])
    return speed.main(), dict(line.split("=") for line in output.read_text(encoding="utf-8").splitlines()), asked


@pytest.mark.parametrize("past, code", [
    ([], 0),
    ([(99, "push", OK)], 0),
    ([(99, "push", SLOW)], 1),
    ([(99, "schedule", SLOW)], 1),
    # Подряд — значит, в последнем запуске, где замер был
    ([(99, "push", OK), (98, "push", SLOW)], 0),
    ([(99, "push", CANCELLED), (98, "push", BROKEN), (97, "push", SLOW)], 1),
    # Прошлый превысил у другого случая
    ([(99, "push", steps("Замер", speed.OVER + ES2))], 0),
    ([(99, "push", FAILED_MARK), (98, "push", SLOW)], 0),
    # Чужой запрос из ветки main и более новый запуск — не прошлые
    ([(101, "push", SLOW), (99, "pull_request", SLOW), (98, "push", OK)], 0),
])
def test_twice_in_a_row(monkeypatch, tmp_path, capsys, past, code):
    found, output, asked = run(monkeypatch, tmp_path, report(es1=20.01), past)
    text = capsys.readouterr().out
    assert found == code
    assert output == {name: str(name == "es1").lower() for name in NORMS}
    assert asked == ["actions/workflows/speed.yml/runs?branch=main&per_page=30"]
    word = "::error::Норма превышена два запуска подряд" if code else "::warning::Норма превышена один раз"
    assert f"{word}. {ES1}: 20,01 мс при норме 20" in text
    assert "**дольше нормы**" in (tmp_path / "summary.md").read_text(encoding="utf-8")


def test_rerun_is_compared_with_its_own_attempt(monkeypatch, tmp_path):
    slow, past = report(es1=25.0), [(99, "push", OK)]
    assert run(monkeypatch, tmp_path, slow, past, attempts=[SLOW])[0] == 1
    assert run(monkeypatch, tmp_path, slow, [(99, "push", SLOW)], attempts=[SLOW, OK])[0] == 0
    # В прежней попытке замера не было
    assert run(monkeypatch, tmp_path, slow, [(99, "push", SLOW)], attempts=[CANCELLED])[0] == 1


def test_pull_request_is_compared_with_its_branch(monkeypatch, tmp_path):
    code, _, asked = run(monkeypatch, tmp_path, report(es3=201.0), [(99, "pull_request", OK)], event="pull_request")
    assert code == 0 and "branch=work%2Fa&" in asked[0]


@pytest.mark.parametrize("home, theirs, code", [
    (HOME, HOME, 1), ("чужие/tay4", "чужие/tay4", 1), ("чужие/tay4", "другие/tay4", 0), ("чужие/tay4", None, 0)])
def test_forks_do_not_share_the_past(monkeypatch, tmp_path, home, theirs, code):
    past = [(99, "pull_request", SLOW)]
    assert run(monkeypatch, tmp_path, report(es1=25.0), past, event="pull_request", home=home, theirs=theirs)[0] == code


@pytest.mark.parametrize("error", [urllib.error.URLError("сеть"), TimeoutError("срок"), RuntimeError("ответ API неполный: 1 из 6"),
                                   json.JSONDecodeError("не JSON", "", 0)])
def test_unknown_past_is_said(monkeypatch, tmp_path, capsys, error):
    """Отметки записаны до вопроса к API: следующий запуск узнает о превышении."""
    def fail():
        raise error

    monkeypatch.setattr(speed, "previous", fail)
    code, output, _ = run(monkeypatch, tmp_path, report(es2=10.5))
    text = capsys.readouterr().out
    assert code == 1 and output["es2"] == "true"
    assert f"::error::Норма превышена, прошлый запуск узнать не удалось ({error}). {ES2}: 10,50 мс при норме 10" in text


def test_norm_is_kept(monkeypatch, tmp_path, capsys):
    """Ровно норма — ещё в норме; случаи без нормы не судятся; прошлое не спрашивается."""
    exact = {name: float(row["norm_ms"]) for name, row in NORMS.items()}
    code, output, asked = run(monkeypatch, tmp_path, report(**exact, es1_rk4=999.0, es3_one=999.0), [(99, "push", SLOW)])
    text = capsys.readouterr().out
    assert code == 0 and set(output.values()) == {"false"} and not asked
    assert "::" not in text and text.count("| в норме |") == 5 and text.count("| справочно |") == len(CASES) - 5


def test_own_machine_has_no_past(monkeypatch, tmp_path, capsys):
    file = tmp_path / "speed.json"
    file.write_text(json.dumps(report(es1=30.0)), encoding="utf-8")
    for name in ("GITHUB_ACTIONS", "GITHUB_OUTPUT", "GITHUB_STEP_SUMMARY"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setattr(sys, "argv", ["speed.py", str(file)])
    assert speed.main() == 0 and "один раз" in capsys.readouterr().out


def test_norms_are_those_of_srs():
    assert {name: row["norm_ms"] for name, row in NORMS.items()} == {"es1": 20, "es1_check": 20, "es1_window": 20, "es2": 10, "es3": 200}
    text = (ROOT / "docs/requirements/SRS.md").read_text(encoding="utf-8")
    assert "процесс ≤ 20 мс, ЛАЧХ ≤ 10 мс, корневой годограф на 10 000 точек ≤ 200 мс" in text
    assert "не дольше ещё 20 мс" in text


def test_workflow_remembers_every_norm():
    """Имена шагов — память правила: опечатка в имени отключила бы его молча."""
    (job,) = FLOWS["speed.yml"]["jobs"].values()
    names = [step.get("name") for step in job["steps"]]
    at = names.index("Норма")
    assert job["runs-on"] == "windows-latest" and job["permissions"]["actions"] == "read"
    assert names.index(speed.DONE) < at and "if" not in job["steps"][at]
    assert job["steps"][at]["env"] == {"GITHUB_TOKEN": "${{ github.token }}",
                                       "HEAD_REPOSITORY": "${{ github.event.pull_request.head.repo.full_name }}"}
    # Выгрузка последняя: упади она раньше, отметок не было бы
    *rest, upload = job["steps"][at + 1:]
    assert upload["uses"].startswith("actions/upload-artifact@") and upload["if"] == "${{ !cancelled() }}"
    assert not any("upload-artifact" in step.get("uses", "") for step in job["steps"][:at])
    marks = {step["name"]: step["if"] for step in rest}
    assert marks == {speed.OVER + row["name"]: "${{ !cancelled() && steps.%s.outputs.%s == 'true' }}" % (job["steps"][at]["id"], name)
                     for name, row in NORMS.items()}


def test_same_build_and_own_queue():
    """Другие флаги — другая сборка, чем в поставке. Общая очередь — ветки вытесняют запуски друг друга."""
    assert FLOWS["speed.yml"]["concurrency"]["group"] == "speed-${{ github.ref }}"
    text = (ROOT / ".github/workflows/speed.yml").read_text(encoding="utf-8")
    assert "RUSTFLAGS" not in text and "target-cpu" not in text and "--config" not in text
