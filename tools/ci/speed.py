"""Скорость программы (NFR-PRF-001): сводка и правило «норма превышена два запуска подряд».

    python tools/ci/speed.py speed.json

Вход — вывод crates/control/examples/speed.rs. GitHub даёт под одной меткой машины с разными процессорами, счёт на них
идёт в 1,7 раза дольше или быстрее. Поэтому с нормой сравнивается приведённое время: медиана, делённая на то, во сколько
раз этот процессор медленнее образца (processors в fixtures/speed.json). Незнакомый процессор приводится по эталонной
работе: она прощает меньше, чем нужно. Стало медленнее образца (sample_ms) больше чем в SLOWDOWN раз — предупреждение,
даже если до нормы далеко. Норма превышена один раз — предупреждение, код 0. Превышена у того же случая и в прошлом запуске — ошибка, код 1. Превышена, а прошлый запуск
узнать не удалось, — тоже код 1.

Прошлый запуск — последний до этого на той же ветке, где замер выполнен. Что в нём превышено, говорят выполненные шаги
«Норма превышена: …»: их видно через API, как в verdict.py, токену хватает actions: read. Не в GitHub Actions
прошлого запуска нет.
"""
import json
import os
import sys
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path(__file__).resolve().parent))
import verdict  # noqa: E402

PROCESSORS = json.loads((Path(__file__).resolve().parents[2] / "fixtures/speed.json").read_text(encoding="utf-8"))["processors"]
# На трёх процессорах приведённое время расходилось с образцом не больше чем в 1,21 раза
SLOWDOWN = 1.35
DONE = "Замер"
OVER = "Норма превышена: "


def number(x: float) -> str:
    return f"{x:.2f}".replace(".", ",")


def slower(report: dict) -> tuple[float, bool]:
    """Во сколько раз машина медленнее образца и знаком ли её процессор."""
    for cpu, times in PROCESSORS["slower"].items():
        # Пробел: «Model 1» — не «Model 17»
        if report["cpu"].startswith(f"{cpu} "):
            return times, True
    work = next(row["reference_min_ms"] for row in report["rows"] if row["threads"] == 1)
    return work / PROCESSORS["sample"]["reference_ms"], False


def over(row: dict) -> bool:
    return row["adjusted_ms"] > row.get("norm_ms", float("inf"))


def table(report: dict, times: float, known: bool) -> str:
    how = "по таблице" if known else "**по эталонной работе: процессора нет в таблице**"
    lines = [f"{report['cpu'] or report['os']}, логических процессоров {report['cores']}. Время — мс, прогонов {report['runs']}.",
             f"Медленнее образца в {number(times)} раза ({how}). С нормой сравнивается приведённое время.",
             "", "| Случай | Потоков | Норма | Приведённое | Медиана | Мин…макс | Эталонная работа | Отношение | Итог |",
             "|---|---|---|---|---|---|---|---|---|"]
    for row in report["rows"]:
        norm = row.get("norm_ms")
        answer = "справочно" if norm is None else "**дольше нормы**" if over(row) else "в норме"
        lines.append(f"| {row['name']} | {row['threads']} | {norm or '—'} | {number(row['adjusted_ms'])} | {number(row['median_ms'])} | "
                     f"{number(row['min_ms'])}…{number(row['max_ms'])} | {number(row['reference_ms'])} | "
                     f"{number(row['ratio'])} | {answer} |")
    return "\n".join([*lines, "", "Отношения сравнивать на одном процессоре: выросло — медленнее код."])


def exceeded(jobs: list[dict]) -> set[str] | None:
    """Случаи, где прошлый запуск превысил норму. `None` — замера в нём не было."""
    steps = [step["name"] for job in jobs for step in job.get("steps") or [] if step["conclusion"] == "success"]
    if DONE not in steps:
        return None
    return {name.removeprefix(OVER) for name in steps if name.startswith(OVER)}


def previous() -> set[str]:
    """Что превысил прошлый запуск. Повтор (Re-run) сравнивается с прежней попыткой того же запуска."""
    env = os.environ
    own, attempt = env["GITHUB_RUN_ID"], int(env["GITHUB_RUN_ATTEMPT"])
    home = env.get("HEAD_REPOSITORY") or env["GITHUB_REPOSITORY"]
    branch = quote(env.get("GITHUB_HEAD_REF") or env["GITHUB_REF_NAME"], safe="")
    paths = [f"actions/runs/{own}/attempts/{n}/jobs" for n in range(attempt - 1, 0, -1)]
    for run in verdict.get(f"actions/workflows/speed.yml/runs?branch={branch}&per_page=30")["workflow_runs"]:
        # Ветка с тем же именем бывает и в чужой копии репозитория: её запуски — не наши
        same = (run["event"] == "pull_request") == (env["GITHUB_EVENT_NAME"] == "pull_request")
        same = same and (run["head_repository"] or {}).get("full_name") == home
        if same and run["run_number"] < int(env["GITHUB_RUN_NUMBER"]):
            paths.append(f"actions/runs/{run['id']}/jobs")
    for path in paths:
        if (found := exceeded(verdict.pages(path, "jobs"))) is not None:
            return found
    return set()


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    report = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    times, known = slower(report)
    for row in report["rows"]:
        row["adjusted_ms"] = row["median_ms"] / times
    text = table(report, times, known)
    print(text)
    verdict.write("GITHUB_STEP_SUMMARY", f"## Скорость\n\n{text}")
    normed = [row for row in report["rows"] if "norm_ms" in row]
    # Раньше вопроса к API: шаги с превышением нужны следующему запуску, даже если API не ответит
    verdict.write("GITHUB_OUTPUT", "\n".join(f"{row['id']}={str(over(row)).lower()}" for row in normed))
    if not known:
        print("::notice::Процессора нет в таблице processors (fixtures/speed.json): " + report["cpu"])
    for row in normed:
        if (ratio := row["adjusted_ms"] / row["sample_ms"]) > SLOWDOWN and not over(row):
            print(f"::warning::Замедление: {row['name']} — в {number(ratio)} раза дольше образца, норма выдержана")
    slow = [row for row in normed if over(row)]
    before, lost = set(), ""
    if slow and os.environ.get("GITHUB_ACTIONS"):
        try:
            before = previous()
        except (OSError, RuntimeError, ValueError) as error:  # сеть и отказ API, неполный ответ, не JSON
            lost = f"прошлый запуск узнать не удалось ({error})"
    for row in slow:
        twice = row["name"] in before
        line = f"{row['name']}: приведённое {number(row['adjusted_ms'])} мс при норме {row['norm_ms']}, на этой машине {number(row['median_ms'])}"
        line = f"Норма превышена{', ' + lost if lost else ' два запуска подряд' if twice else ' один раз'}. {line}"
        print(f"::{'error' if twice or lost else 'warning'}::{line}")
        verdict.write("GITHUB_STEP_SUMMARY", f"\n{line}")
    return 1 if lost or any(row["name"] in before for row in slow) else 0


if __name__ == "__main__":
    sys.exit(main())
