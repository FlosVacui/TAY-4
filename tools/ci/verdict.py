"""Итог запуска GitHub Actions: что прошло, что сломано, что не проверялось.

    python tools/ci/verdict.py check            обязательный итог: любое непроверенное задание — ошибка
    python tools/ci/verdict.py macos            нет машины — не ошибка; состояние пишется в GITHUB_OUTPUT
    python tools/ci/verdict.py macos-due        нужен ли повтор macOS для этого коммита (due=true/false)
    … --file ответ.json                         взять готовый ответ API вместо запроса

Список заданий читается через API: только там видно, что задание отменено, потому что GitHub не нашёл машину
(машины нет, шагов нет). Токену хватает прав actions: read, для macos-due — checks: read.
Шаги, чьё имя начинается с «Не проверено:» и «Отличия:», попадают в итог, если выполнились.
"""
import json
import os
import sys
import urllib.request
from pathlib import Path

NOTES = ("Не проверено:", "Отличия:")
OK, BROKEN, NO_MACHINE, STOPPED, SKIPPED = "проверено", "ОШИБКА", "нет машины", "остановлено", "не запускалось"
SELF = ("итог", "macOS")


def state(job: dict) -> tuple[str, str]:
    """Состояние задания и подробность."""
    steps = job.get("steps") or []
    broken = [s["name"] for s in steps if s["conclusion"] in ("failure", "timed_out")]
    notes = [s["name"] for s in steps if s["conclusion"] == "success" and s["name"].startswith(NOTES)]
    end = job["conclusion"]
    if broken or end in ("failure", "timed_out") and job.get("runner_name"):
        return BROKEN, "; ".join(broken)
    if end == "success":
        return OK, "; ".join(notes)
    if end == "skipped":
        return SKIPPED, ""
    if not job.get("runner_name") and not steps:
        return NO_MACHINE, "GitHub не нашёл свободную машину"
    return STOPPED, "отменено или вышло время"


def api(path: str, key: str) -> list[dict]:
    items, page = [], 1
    while True:
        request = urllib.request.Request(
            f"{os.environ.get('GITHUB_API_URL', 'https://api.github.com')}/repos/{os.environ['GITHUB_REPOSITORY']}/{path}"
            f"{'&' if '?' in path else '?'}per_page=100&page={page}",
            headers={"Accept": "application/vnd.github+json", "Authorization": f"Bearer {os.environ['GITHUB_TOKEN']}"})
        with urllib.request.urlopen(request, timeout=60) as reply:
            data = json.load(reply)
        items += data[key]
        if len(items) >= data["total_count"] or not data[key]:
            return items
        page += 1


def verdict(jobs: list[dict], spare: bool) -> tuple[int, str, str]:
    """Код возврата, состояние одной строкой и таблица. `spare` — нехватка машин не ошибка."""
    rows = [(job["name"], *state(job)) for job in jobs if not job["name"].startswith(SELF)]
    by = lambda *kinds: [name for name, kind, _ in rows if kind in kinds]  # noqa: E731
    broken, none, rest = by(BROKEN), by(NO_MACHINE), by(STOPPED, SKIPPED)
    if not rows:
        code, line = 1, "ошибка: заданий нет"
    elif broken:
        code, line = 1, f"ошибка: {', '.join(broken)}"
    elif rest:
        code, line = 1, f"не проверено: {', '.join(rest + none)}"
    elif none:
        code, line = 0 if spare else 1, f"не проверено, нет машины: {', '.join(none)}"
    else:
        code, line = 0, OK
    table = ["| Задание | Итог | Подробно |", "|---|---|---|"]
    table += [f"| {name} | {kind} | {note.replace('|', '/')} |" for name, kind, note in rows]
    return code, line, "\n".join(table)


def macos_due(runs: list[dict]) -> bool:
    """Повтор нужен, пока у коммита нет окончательного ответа: «macOS: проверено» или «macOS: ошибка…»."""
    return not any(run["name"].startswith(("macOS: проверено", "macOS: ошибка")) for run in runs)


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
        runs = ready["check_runs"] if ready else api(f"commits/{os.environ['GITHUB_SHA']}/check-runs", "check_runs")
        due = macos_due(runs)
        print("Повтор macOS:", "нужен" if due else "не нужен, ответ для этого коммита уже есть")
        write("GITHUB_OUTPUT", f"due={str(due).lower()}")
        return 0
    if what not in ("check", "macos"):
        print(__doc__)
        return 2
    run = f"actions/runs/{os.environ.get('GITHUB_RUN_ID')}/attempts/{os.environ.get('GITHUB_RUN_ATTEMPT')}/jobs"
    code, line, table = verdict(ready["jobs"] if ready else api(run, "jobs"), spare=what == "macos")
    print(f"{table}\n\nИтог: {line}")
    write("GITHUB_STEP_SUMMARY", f"## Итог: {line}\n\n{table}")
    write("GITHUB_OUTPUT", f"state={line}")
    if code:
        print(f"::error::{line}")
    elif line != OK:
        print(f"::warning::{line}")
    return code


if __name__ == "__main__":
    sys.exit(main())
