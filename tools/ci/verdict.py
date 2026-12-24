"""Итог запуска GitHub Actions: что прошло, что сломано, что не проверялось.

    python tools/ci/verdict.py check       обязательный итог: любое непроверенное задание — код 1
    python tools/ci/verdict.py spare       нехватка машин macOS и arm64 — не ошибка и не успех: kind=no-machine
    python tools/ci/verdict.py macos       то же; нет ответа больше трёх суток — код 1
    python tools/ci/verdict.py macos-due   нужен ли повтор macOS для этого коммита (due=true/false)
    … --file ответ.json                    взять готовый ответ API вместо запроса

В GITHUB_OUTPUT идут state (строка итога) и kind: ok, broken (упало или остановлено), no-machine (не выполнялось).

Список заданий читается через API: только там видно, что задание отменено, потому что GitHub не нашёл машину
(машины нет, шагов нет). Токену хватает прав actions: read, для macos-due — checks: read.
Шаги, чьё имя начинается с «Не проверено:» и «Отличия:», попадают в итог, если выполнились.
"""
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

NOTES = ("Не проверено:", "Отличия:")
OK, BROKEN, NO_MACHINE, STOPPED, SKIPPED = "проверено", "ОШИБКА", "нет машины", "остановлено", "не запускалось"
# Задания самого итога: они ещё идут, когда он считается
SELF = ("итог ", "разбор ")
# Каких машин может не найтись: остальных у GitHub хватает, их отсутствие — уже ошибка
SCARCE = re.compile(r"macos|-arm\b")
MACOS = "итог macOS"
PAUSES = (5, 15, 30)
LONG = 3  # суток без ответа macOS — пора смотреть самим


def state(job: dict) -> tuple[str, str]:
    """Состояние задания и подробность."""
    steps = job.get("steps") or []
    broken = [s["name"] for s in steps if s["conclusion"] in ("failure", "timed_out")]
    notes = [s["name"] for s in steps if s["conclusion"] == "success" and s["name"].startswith(NOTES)]
    end = job["conclusion"]
    if broken or end in ("failure", "timed_out"):
        return BROKEN, "; ".join(broken) or "задание не началось"
    if end == "success":
        return OK, "; ".join(notes)
    if end == "skipped":
        return SKIPPED, ""
    if end == "cancelled" and not job.get("runner_name") and not steps:
        return NO_MACHINE, "GitHub не нашёл свободную машину или задание отменили в очереди"
    return STOPPED, "отменено или вышло время" if end else "ещё идёт"


def ours(jobs: list[dict]) -> list[dict]:
    return [job for job in jobs if not job["name"].startswith(SELF)]


def verdict(jobs: list[dict], spare: bool) -> tuple[str, str, str]:
    """Вид итога (ok, broken, no-machine), строка и таблица. `spare` — нехватка редких машин не ошибка."""
    rows = [(job["name"], *state(job)) for job in ours(jobs)]
    by = lambda *kinds: [name for name, kind, _ in rows if kind in kinds]  # noqa: E731
    broken, none, rest = by(BROKEN), by(NO_MACHINE), by(STOPPED, SKIPPED)
    notes = [f"{name} — {note}" for name, kind, note in rows if kind == OK and note]
    if not rows:
        kind, line = "broken", "ошибка: заданий нет"
    elif broken:
        kind, line = "broken", f"ошибка: {', '.join(broken)}"
    elif rest:
        kind, line = "broken", f"не проверено: {', '.join(rest + none)}"
    elif none:
        scarce = spare and all(SCARCE.search(name) for name in none)
        kind, line = "no-machine" if scarce else "broken", f"не проверено, нет машины: {', '.join(none)}"
    else:
        kind, line = "ok", f"{OK}, кроме: {'; '.join(notes)}" if notes else OK
    table = ["| Задание | Итог | Подробно |", "|---|---|---|"]
    table += [f"| {name} | {state_} | {note.replace('|', '/')} |" for name, state_, note in rows]
    return kind, line, "\n".join(table)


def macos_due(runs: list[dict]) -> bool:
    """Повтор нужен, пока у коммита нет ответа. Пропущенный «итог macOS» — не ответ: машины не было."""
    return not any(run["name"] == MACOS and run["conclusion"] in ("success", "failure") for run in runs)


def get(path: str) -> dict:
    """Запрос к API. Сбой сети не должен ронять исправный коммит: ещё три попытки."""
    request = urllib.request.Request(
        f"{os.environ.get('GITHUB_API_URL', 'https://api.github.com')}/repos/{os.environ['GITHUB_REPOSITORY']}/{path}",
        headers={"Accept": "application/vnd.github+json", "Authorization": f"Bearer {os.environ['GITHUB_TOKEN']}"})
    for pause in (*PAUSES, None):
        try:
            with urllib.request.urlopen(request, timeout=60) as reply:
                return json.load(reply)
        except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as error:
            if pause is None:
                raise
            print(f"API не ответил ({error}), повтор через {pause} с")
            time.sleep(pause)
    raise AssertionError


def pages(path: str, key: str) -> list[dict]:
    items, page = [], 1
    while True:
        data = get(f"{path}{'&' if '?' in path else '?'}per_page=100&page={page}")
        items += data[key]
        if len(items) >= data["total_count"] or not data[key]:
            return items
        page += 1


def finished(read) -> list[dict]:
    """Список заданий. Он бывает и отстающим: законченное ещё числится идущим."""
    for pause in (*PAUSES, 0):
        jobs = read()
        if all(job["conclusion"] for job in ours(jobs)):
            break
        time.sleep(pause)
    return jobs


def age(date: str) -> float:
    return (datetime.now(timezone.utc) - datetime.fromisoformat(date)).total_seconds() / 86400


def write(variable: str, text: str) -> None:
    if path := os.environ.get(variable):
        with Path(path).open("a", encoding="utf-8") as file:
            file.write(text + "\n")


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    args = sys.argv[1:]
    what = args[0] if args else ""
    ready = json.loads(Path(args[2]).read_text(encoding="utf-8")) if args[1:2] == ["--file"] else None
    if what == "macos-due":
        runs = ready["check_runs"] if ready else pages(f"commits/{os.environ['GITHUB_SHA']}/check-runs", "check_runs")
        due = macos_due(runs)
        print("Повтор macOS:", "нужен" if due else "не нужен, ответ для этого коммита уже есть")
        write("GITHUB_OUTPUT", f"due={str(due).lower()}")
        return 0
    if what not in ("check", "spare", "macos"):
        print(__doc__)
        return 2
    run = f"actions/runs/{os.environ.get('GITHUB_RUN_ID')}/attempts/{os.environ.get('GITHUB_RUN_ATTEMPT')}/jobs"
    jobs = ready["jobs"] if ready else finished(lambda: pages(run, "jobs"))
    kind, line, table = verdict(jobs, spare=what != "check")
    code = 1 if kind == "broken" else 0
    if what == "macos" and kind == "no-machine" and os.environ.get("GITHUB_EVENT_NAME") == "schedule" and not ready:
        days = age(get(f"commits/{os.environ['GITHUB_SHA']}")["commit"]["committer"]["date"])
        if days > LONG:
            # Вид прежний: повторы идут дальше. Красным становится сам запуск
            code, line = 1, f"{line}; ответа нет {days:.0f} суток"
    print(f"{table}\n\nИтог: {line}")
    write("GITHUB_STEP_SUMMARY", f"## Итог: {line}\n\n{table}")
    write("GITHUB_OUTPUT", f"state={line}\nkind={kind}")
    if code:
        print(f"::error::{line}")
    elif line != OK:
        print(f"::warning::{line}")
    return code


if __name__ == "__main__":
    sys.exit(main())
