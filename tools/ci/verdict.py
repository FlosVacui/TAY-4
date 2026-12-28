"""Итог запуска GitHub Actions: что прошло, что сломано, что не проверялось.

    python tools/ci/verdict.py check       обязательный итог: любое непроверенное задание — код 1
    python tools/ci/verdict.py spare       нехватка машин macOS и arm64 — не ошибка и не успех: kind=no-machine
    python tools/ci/verdict.py macos       то же; машины нет больше трёх суток подряд — код 1
    python tools/ci/verdict.py macos-due   нужен ли повтор macOS для этого коммита (due=true/false)
    … --need ядро программа                у каждого вызванного файла в списке есть хотя бы одно задание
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
LONG = 3  # суток подряд без машины macOS — пора смотреть самим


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


def verdict(jobs: list[dict], spare: bool, need: tuple[str, ...] = ()) -> tuple[str, str, str]:
    """Вид итога (ok, broken, no-machine), строка и таблица. `spare` — нехватка редких машин не ошибка."""
    lost = [name for name in need if not any(job["name"].startswith(f"{name} / ") for job in jobs)]
    rows = [(job["name"], *state(job)) for job in ours(jobs)]
    by = lambda *kinds: [name for name, kind, _ in rows if kind in kinds]  # noqa: E731
    broken, none, rest = by(BROKEN), by(NO_MACHINE), by(STOPPED, SKIPPED)
    notes = [f"{name} — {note}" for name, kind, note in rows if kind == OK and note]
    if not rows or lost:
        kind, line = "broken", f"ошибка: заданий нет{': ' * bool(lost)}{', '.join(lost)}"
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
    """Все страницы ответа. Пришло меньше, чем обещано, — спросить снова, а потом упасть: по части итога не бывает."""
    for pause in (*PAUSES, None):
        items, page = [], 1
        while True:
            data = get(f"{path}?per_page=100&page={page}")
            items += data[key]
            if len(items) >= data["total_count"]:
                return items
            if not data[key]:
                break
            page += 1
        if pause is None:
            raise RuntimeError(f"ответ API неполный: {len(items)} из {data['total_count']}")
        time.sleep(pause)
    raise AssertionError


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


def silent_days(runs: list[dict], jobs_of) -> float:
    """Сколько суток подряд у macOS нет машины: от первого безответного запуска после последнего ответа.

    `runs` — запуски macos.yml в main, новые первыми. Запуск, которому macOS была не нужна, — тоже ответ: он уже был.
    """
    days = 0.0
    for run in runs:
        ends = {job["name"]: job["conclusion"] for job in jobs_of(run)}
        if ends.get(MACOS) in ("success", "failure") or ends.get("разбор macOS") == "skipped":
            break
        if ends.get(MACOS) == "skipped":
            days = age(run["created_at"])
            if days > LONG:
                break
    return days


def write(variable: str, text: str) -> None:
    if path := os.environ.get(variable):
        with Path(path).open("a", encoding="utf-8") as file:
            file.write(text + "\n")


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    args = sys.argv[1:]
    what = args[0] if args else ""
    ready = json.loads(Path(args[2]).read_text(encoding="utf-8")) if args[1:2] == ["--file"] else None
    need = tuple(args[args.index("--need") + 1:]) if "--need" in args else ()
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
    kind, line, table = verdict(jobs, spare=what != "check", need=need)
    code = 1 if kind == "broken" else 0
    if what == "macos" and kind == "no-machine" and os.environ.get("GITHUB_EVENT_NAME") == "schedule" and not ready:
        runs = get("actions/workflows/macos.yml/runs?branch=main&per_page=100")["workflow_runs"]
        past = [run for run in runs if str(run["id"]) != os.environ.get("GITHUB_RUN_ID")]
        days = silent_days(past, lambda run: pages(f"actions/runs/{run['id']}/jobs", "jobs"))
        if days > LONG:
            # Вид прежний: повторы идут дальше. Красным становится сам запуск
            code, line = 1, f"{line}; машины нет {days:.0f} суток подряд"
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
