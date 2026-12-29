"""Правила CI (docs/architecture/ci.md) и скрипты tools/ci.

  python -m pytest tools/tests/test_ci.py -q
"""
import base64
import csv
import hashlib
import io
import json
import os
import re
import subprocess
import sys
import urllib.error
import zipfile
from datetime import datetime, timedelta, timezone
from pathlib import Path

import pytest

yaml = pytest.importorskip("yaml")
ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "tools"), str(ROOT / "tools/ci")]
import bits  # noqa: E402
import check  # noqa: E402
import crates  # noqa: E402
import verdict  # noqa: E402
import wheel  # noqa: E402

FILES = sorted((ROOT / ".github").rglob("*.yml"))


class Strict(yaml.SafeLoader):
    """Повтор ключа PyYAML молча терпит, а задание при этом пропадает."""

    def construct_mapping(self, node, deep=False):
        keys = [self.construct_object(key, deep=True) for key, _ in node.value]
        assert len(keys) == len(set(keys)), f"повтор ключа: {node.start_mark}"
        return super().construct_mapping(node, deep)


FLOWS = {f.name: yaml.load(f.read_text(encoding="utf-8"), Strict) for f in FILES if f.parent.name == "workflows"}
SETUP = yaml.load((ROOT / ".github/actions/setup/action.yml").read_text(encoding="utf-8"), Strict)
OURS = {name: flow for name, flow in FLOWS.items() if not name.startswith("spike-")}
TWO = '["windows-latest", "ubuntu-latest"]'
MAIN = {"branches": ["main"]}
# Скорость меряют, когда меняется то, от чего она зависит. Обязательная проверка отбора по путям не знает
SPEED = {"paths": ["crates/core/**", "crates/control/**", "fixtures/speed.json", "Cargo.toml", "Cargo.lock",
                   "rust-toolchain.toml", "tools/ci/speed.py", ".github/workflows/speed.yml"]}
# Когда что запускается: файл — события. Новое событие вписывают сюда осознанно
EVENTS = {
    "check.yml": {"push": MAIN, "pull_request": None, "workflow_dispatch": None},
    "macos.yml": {"push": MAIN, "pull_request": None, "schedule": [{"cron": "17 */4 * * *"}], "workflow_dispatch": None},
    "nightly.yml": {"schedule": [{"cron": "23 1 * * *"}], "workflow_dispatch": None},
    "mutants.yml": {"schedule": [{"cron": "23 3 * * 6"}], "workflow_dispatch": ...},
    "speed.yml": {"schedule": [{"cron": "47 0 * * *"}], "push": {**MAIN, **SPEED}, "pull_request": SPEED,
                  "workflow_dispatch": None},
    "core.yml": {"workflow_call": ...}, "app.yml": {"workflow_call": ...}, "tools.yml": {"workflow_call": None},
    "core-once.yml": {"workflow_call": None}, "app-once.yml": {"workflow_call": None},
    "spike-core.yml": {"workflow_dispatch": None}, "spike-ui.yml": {"workflow_dispatch": None},
}
CALLED = ("core.yml", "core-once.yml", "app.yml", "app-once.yml", "tools.yml")
# Все условия, какие есть. Опечатка в условии шага пропускает его навсегда, и итог этого не видит
AFTER = "${{ !cancelled() && steps.%s.outcome == 'success' }}"
CONDITIONS = {
    None, "always()", "failure()", "${{ !cancelled() }}", AFTER % "setup", AFTER % "core", AFTER % "wheel",
    "${{ !cancelled() && steps.setup.outcome == 'success' && matrix.os == 'ubuntu-latest' }}",
    "${{ !cancelled() && steps.core.outcome == 'success' && matrix.os == 'windows-latest' }}",
    "${{ !cancelled() && steps.bits.outcome != 'skipped' }}",
    "steps.shots.outputs.count == '0'", "steps.shots.outputs.count != '0'", "steps.visual.outputs.answer == 'different'",
    "steps.compare.outputs.lost != ''", "github.event_name == 'schedule'", "needs.due.outputs.due == 'true'",
    "always() && needs.due.outputs.due == 'true'", "always() && needs.verdict.outputs.kind != 'no-machine'",
    "always() && needs.due.outputs.due == 'true' && needs.verdict.outputs.kind != 'no-machine'",
    *("${{ !cancelled() && steps.norm.outputs.%s == 'true' }}" % case for case in ("es1", "es1_check", "es1_window", "es2", "es3")),
    "inputs.rust == 'true'", "inputs.packages == 'true'", "inputs.node == 'true' || inputs.packages == 'true'",
}
# Где «|| …» не прячет сбой сверки
FORGIVEN = {
    "count=$(find app/tests/visual/shots/win32 -name '*.png' 2>/dev/null | wc -l || true)",
    "-e 'crates/core/src/error.rs' -e 'crates/core/src/math/mod.rs' || code=$?",
    "{ echo '```'; cat mutants.out/missed.txt 2>/dev/null || true; echo '```'; } >> \"$GITHUB_STEP_SUMMARY\"",
}
# Проверки, которые обязаны остаться: убрать строку отсюда — решение, а не случайность
REQUIRED = {
    "core.yml": """
        cargo test --locked --workspace
        cargo test --locked -p tay4-core --features parallel
        cargo test --locked -p tay4-control --features parallel --test minimum --test minimum_table
        python tools/ci/bits.py make out
        python tools/ci/bits.py compare out --min-runs 4
        python crates/core/scripts/check_fma.py
        python crates/core/scripts/check_fma.py --cpu native
        python crates/core/scripts/check_fma.py --cpu native --contract
        cargo run --locked --release -p tay4-core --features parallel --example es3 -- 1 4""",
    "core-once.yml": """
        cargo fmt --all --check
        cargo clippy --locked --workspace --all-targets -- -D warnings
        cargo clippy --locked -p tay4-core -p tay4-control --all-targets --features tay4-control/parallel -- -D warnings
        cargo doc --locked --workspace --no-deps
        python crates/core/scripts/oracle_check.py control.txt | tee -a "$GITHUB_STEP_SUMMARY"
        python crates/core/scripts/roots_check.py random --count 80 | tee -a "$GITHUB_STEP_SUMMARY"
        python crates/core/scripts/roots_check.py axis | tee -a "$GITHUB_STEP_SUMMARY"
        python crates/core/scripts/roots_check.py fixtures --only 'R2[5-9]*' | tee -a "$GITHUB_STEP_SUMMARY"
        python crates/core/scripts/routh_check.py target/release/examples/routh_eval | tee -a "$GITHUB_STEP_SUMMARY"
        python crates/core/scripts/ode_check.py ode.json | tee -a "$GITHUB_STEP_SUMMARY"
        cargo run --locked --release --example ode_sweep | tee -a "$GITHUB_STEP_SUMMARY"
        for mode in '--count 60' '--count 60 --touch' '--count 12 --oracle'; do
        python crates/core/scripts/harmonic_check.py target/release/examples/harmonic_dump $mode | tail -5 | tee -a "$GITHUB_STEP_SUMMARY"
        python crates/core/scripts/response_check.py target/release/examples/response_dump | tee -a "$GITHUB_STEP_SUMMARY"
        python crates/core/scripts/ulp_check.py --points 200000 --other 50000 --hard 10000 --jobs 4 | tee -a "$GITHUB_STEP_SUMMARY"
        python crates/control/scripts/scheme_check.py | tee -a "$GITHUB_STEP_SUMMARY"
        python crates/control/scripts/freq_check.py --random 60 | tee -a "$GITHUB_STEP_SUMMARY"
        python crates/control/scripts/files_check.py target/release/examples/variant_files | tee -a "$GITHUB_STEP_SUMMARY"
        python crates/control/scripts/quality_check.py target/release/examples/quality_eval | tee -a "$GITHUB_STEP_SUMMARY"
        python crates/control/scripts/process_check.py target/release/examples/process_dump | tee -a "$GITHUB_STEP_SUMMARY"
        python crates/control/scripts/minimum_check.py target/release/examples/minimum_dump | tee -a "$GITHUB_STEP_SUMMARY"
        python crates/cli/scripts/cli_check.py target/release/control-cli --module target/pyext | tee -a "$GITHUB_STEP_SUMMARY"
        python -m pytest crates/py/tests -q -p no:cacheprovider
        FUZZ_ITER=250000 cargo test --locked --release -p tay4-control --test fuzz_files
        cargo test --locked --release -p tay4-control --test fuzz_formula
        cargo test --locked --release -p tay4-core --test freq
        cargo test --locked --release -p tay4-core --test harmonic
        cargo test --locked --release -p tay4-control --test tables
        cargo llvm-cov --locked --workspace --exclude tay4-py --lib --tests --summary-only --fail-under-lines 90 | tee cov.txt""",
    "app.yml": """
        cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
        cargo test --locked -p tay4-api -p tay4-wasm --features tay4-api/ts
        python crates/api/scripts/staged_oracle.py --check
        python tools/ci/wheel.py build wheel
        python tools/ci/wheel.py test wheel
        npm run core:probe
        npm run core:wasm
        npm run lint
        npm run types
        npm test
        npm run test:e2e
        xvfb-run -a npm run test:electron
        npm run test:electron
        node scripts/check-wasm.mjs native/stored.wasm contract/tay4.wasm""",
    "app-once.yml": """
        if npm run test:visual; then answer=same; else answer=different; fi
        npm run core:native
        if (names !== 'CancelFlag,start,sync,version') throw new Error(names);""",
    "mutants.yml": """
        shard=$(( part * 8 + ${{ matrix.job }} - 1 ))
        cargo mutants -p tay4-core -p tay4-control -j 2 --timeout 120 --shard "$shard/64" \\
        case $code in 0|2|3) ;; *) exit $code ;; esac""",
    "tools.yml": """
        python -m pytest tools/tests -q -p no:cacheprovider
        python tools/ci/crates.py --licenses
        python tools/check_links.py""",
    "check.yml": """
        python tools/ci/bits.py compare all --must windows linux --min-runs 8 | tee -a "$GITHUB_STEP_SUMMARY"
        python tools/ci/verdict.py check""",
    "macos.yml": """
        python tools/ci/verdict.py macos-due
        python tools/ci/bits.py make out --quick
        python tools/ci/bits.py compare all --must linux --want macos --min-runs 2 | tee -a "$GITHUB_STEP_SUMMARY"
        python tools/ci/verdict.py macos --need ядро программа
        test "$ANSWER" = 'ok success'""",
    "nightly.yml": """
        python tools/ci/bits.py compare all --must linux --want macos --min-runs 4 | tee -a "$GITHUB_STEP_SUMMARY"
        cargo test --locked --release -p tay4-core -p tay4-control
        FUZZ_ITER=20000000 cargo test --locked --release -p tay4-control --test fuzz_formula
        FUZZ_ITER=5000000 cargo test --locked --release -p tay4-control --test fuzz_files
        cargo test --locked --release -p tay4-control --test process_properties
        python crates/core/scripts/roots_check.py random --count 800
        python crates/core/scripts/roots_check.py fixtures
        python crates/control/scripts/scheme_check.py --random 3000 --seed "$SEED"
        python crates/control/scripts/freq_check.py --random 300 --seed "$SEED"
        python crates/core/scripts/harmonic_check.py target/release/examples/harmonic_dump --count 600 --seed "$SEED"
        python crates/core/scripts/harmonic_check.py target/release/examples/harmonic_dump --count 600 --touch --seed "$SEED"
        python crates/core/scripts/harmonic_check.py target/release/examples/harmonic_dump --count 120 --oracle --seed "$SEED"
        python crates/core/scripts/response_check.py target/release/examples/response_dump --count 3000 --seed "$SEED"
        python crates/control/scripts/quality_check.py target/release/examples/quality_eval --random 600
        python crates/control/scripts/files_check.py target/release/examples/variant_files --random 200000 --seed "$SEED"
        python crates/core/scripts/ulp_check.py --jobs 4
        python tools/ci/verdict.py spare --need ядро
        test "$ANSWER" = 'ok success'""",
    "speed.yml": """
        cargo run --locked --release -p tay4-control --features parallel --example speed -- speed.json
        python tools/ci/speed.py speed.json""",
}
# Объёмы, заданные через env
AMOUNTS = {
    "core-once.yml": {"PROPTEST_CASES": [1000, 500], "FUZZ_ITER": [1000000]},
    "nightly.yml": {"PROPTEST_CASES": [5000], "PROCESS_CASES": [8000]},
}


def on(flow):
    """Ключ `on` YAML 1.1 читает как «да»."""
    events = flow[True]
    return {events: None} if isinstance(events, str) else events


def jobs(flows=OURS):
    return [(name, key, job) for name, flow in flows.items() for key, job in flow["jobs"].items()]


def steps():
    """Файл, оболочка, шаг — вместе с общей подготовкой."""
    found = []
    for name, _, job in jobs():
        shells = [(at.get("defaults") or {}).get("run", {}).get("shell") for at in (job, OURS[name])]
        found += [(name, step.get("shell") or shells[0] or shells[1], step) for step in job.get("steps", [])]
    return found + [("action.yml", step.get("shell"), step) for step in SETUP["runs"]["steps"]]


def commands(name):
    """Строки, которые файл выполняет, вместе со вписанными через матрицу."""
    texts = [step.get("run", "") for file, _, step in steps() if file == name]
    for file, _, job in jobs():
        if file == name:
            texts += [row.get("run", "") for row in job.get("strategy", {}).get("matrix", {}).get("include", [])]
    lines = "\n".join(texts).splitlines()
    return [line.strip() for line in lines if line.strip() and not line.strip().startswith("#")]


@pytest.mark.parametrize("file", FILES, ids=lambda f: f.name)
def test_actions_are_pinned_by_commit(file):
    for line in file.read_text(encoding="utf-8").splitlines():
        if (used := re.search(r"\buses:\s*(\S+)(.*)", line)) and not used[1].startswith("./"):
            assert re.fullmatch(r"actions/[\w-]+@[0-9a-f]{40}", used[1]), line
            assert re.fullmatch(r" # v\d+\.\d+\.\d+", used[2]), line
        elif used:
            path = ROOT / used[1]
            assert path.is_file() or (path / "action.yml").is_file(), line


def test_one_action_one_version():
    used = {}
    for file in FILES:
        for name, rest in re.findall(r"uses: ([\w-]+/[\w-]+)@(.+)", file.read_text(encoding="utf-8")):
            used.setdefault(name, set()).add(rest)
    assert used and all(len(versions) == 1 for versions in used.values()), used


def test_token_only_reads():
    for name, flow in FLOWS.items():
        assert flow["permissions"] == {"contents": "read"}, name
    for name, key, job in jobs(FLOWS):
        assert set(job.get("permissions", {}).values()) <= {"read"}, (name, key)
    for file in FILES:
        assert "secrets." not in file.read_text(encoding="utf-8"), file.name


def test_events():
    assert set(FLOWS) == set(EVENTS)
    for name, flow in FLOWS.items():
        events, wanted = on(flow), EVENTS[name]
        assert set(events) == set(wanted), name
        for event, value in wanted.items():
            assert value is ... or events[event] == value, (name, event)


def test_main_is_never_cancelled():
    for name in ("check.yml", "macos.yml"):
        group = FLOWS[name]["concurrency"]
        assert group["cancel-in-progress"] is True
        assert group["group"].endswith("-${{ github.ref == 'refs/heads/main' && github.run_id || github.ref }}"), name
    for name in ("nightly.yml", "mutants.yml", "speed.yml"):
        assert FLOWS[name]["concurrency"]["cancel-in-progress"] is False
    assert "${{ inputs.part }}" in FLOWS["mutants.yml"]["concurrency"]["group"]


def test_a_failed_check_cannot_look_green():
    for name, shell, step in steps():
        run, label = step.get("run", ""), (name, step.get("name") or step.get("run"))
        # shell: bash включает pipefail: без него «сверка | tee» всегда успешна
        assert "run" not in step or shell == "bash", label
        assert "continue-on-error" not in step, label
        assert step.get("if") in CONDITIONS, label
        # failure() у сверки пропускал бы её всегда, кроме падения соседа
        assert step.get("if") != "failure()" or step.get("uses", "").startswith("actions/upload-artifact@"), label
        assert "exit 0" not in run, label
        # Другая ветка в checkout — проверка не того коммита
        assert not step.get("uses", "").startswith("actions/checkout@") or step["with"] == {"persist-credentials": False}, label
        for line in run.splitlines():
            forgiving = re.search(r"\|\||;\s*(true|:|exit 0)\s*$|^\s*set \+", line)
            assert not forgiving or line.strip() in FORGIVEN, label
        # Имя ветки и поля события пишет посторонний: в команду им нельзя
        assert not re.search(r"\$\{\{[^}]*(head_ref|github\.event|github\.ref_name|inputs\.(?!target))", run), label
    for name, key, job in jobs():
        spare = "${{ inputs.spare }}" if name in ("core.yml", "app.yml") else None
        assert job.get("continue-on-error") == spare, (name, key)
        assert job.get("if") in CONDITIONS, (name, key)
        # exclude убрал бы ОС незаметно
        matrix = job.get("strategy", {}).get("matrix", {"os": None})
        only = {("nightly.yml", "oracle"): {"include"}, ("mutants.yml", "mutants"): {"job"}}.get((name, key), {"os"})
        assert set(matrix) == only, (name, key)


def test_no_check_is_lost():
    for name, lines in REQUIRED.items():
        have = commands(name)
        for line in filter(None, map(str.strip, lines.splitlines())):
            assert line in have, (name, line)
    for name, amounts in AMOUNTS.items():
        for variable, values in amounts.items():
            have = [int(step["env"][variable]) for file, _, step in steps() if file == name and variable in step.get("env", {})]
            assert have == values, (name, variable)
    assert "python tools/ci/crates.py ~/.cargo/registry/cache" in commands("action.yml")
    doc = [step for _, _, step in steps() if "cargo doc" in step.get("run", "")]
    assert [step["env"] for step in doc] == [{"RUSTDOCFLAGS": "-D warnings"}]
    # Условия нет: пропущенное по условию задание итог считает непроверенным, и он не был бы зелёным никогда
    for name in CALLED:
        assert all("if" not in job for job in FLOWS[name]["jobs"].values()), name


def test_check_covers_both_systems_and_everything():
    flow = FLOWS["check.yml"]["jobs"]
    called = {Path(job["uses"]).name: job.get("with") for job in flow.values() if "uses" in job}
    assert called == {"core.yml": {"os": TWO}, "core-once.yml": None, "app.yml": {"os": TWO}, "app-once.yml": None,
                      "tools.yml": None}
    assert set(flow) == {"core", "core-once", "app", "app-once", "tools", "bits", "verdict"}
    assert flow["bits"]["if"] == flow["verdict"]["if"] == "always()"
    spare = {"os": '["macos-latest"]', "spare": True}
    assert [FLOWS["macos.yml"]["jobs"][key]["with"] for key in ("core", "app")] == [spare, spare]


@pytest.mark.parametrize("name, needs", [
    ("check.yml", ["core", "core-once", "app", "app-once", "tools", "bits"]),
    ("macos.yml", ["due", "sample", "bits"]), ("nightly.yml", ["bits", "oracle", "random"])])
def test_second_sign(name, needs):
    """Ответ API может быть неполным: задания на обычных машинах сверяются ещё и по needs."""
    flow = FLOWS[name]["jobs"]
    second = flow["verdict"]["steps"][-1]
    assert second["if"] == "always()"
    assert second["run"] == f"""test "$RESULTS" = '{' '.join(['success'] * len(needs))}'"""
    assert second["env"] == {"RESULTS": " ".join(f"${{{{ needs.{need}.result }}}}" for need in needs)}
    called = [job["name"] for job in flow.values() if "uses" in job]
    if name == "check.yml":
        assert set(needs) == set(flow["verdict"]["needs"])
        return
    # Остальное — задания на редких машинах: они обязаны быть в списке
    assert {flow[need]["name"] for need in set(flow["verdict"]["needs"]) - set(needs)} == set(called)
    assert flow["verdict"]["steps"][-2]["run"].endswith(f"--need {' '.join(called)}")
    assert flow["answer"]["steps"][-1]["env"] == {
        "ANSWER": "${{ needs.verdict.outputs.kind }} ${{ needs.verdict.result }}"}


def test_references_exist():
    """Опечатку в needs.x и steps.x GitHub не замечает: значение просто пустое, и условие молча ложно."""
    for name, key, job in jobs(FLOWS):
        text = yaml.safe_dump(job, allow_unicode=True, width=10_000)
        needs = job.get("needs", [])
        needs = [needs] if isinstance(needs, str) else needs
        ids = {step.get("id") for step in job.get("steps", [])}
        assert set(re.findall(r"\bneeds\.([\w-]+)", text)) <= set(needs), (name, key)
        assert set(re.findall(r"\bsteps\.([\w-]+)\.", text)) <= ids, (name, key)
        for other, output in re.findall(r"\bneeds\.([\w-]+)\.outputs\.([\w-]+)", text):
            assert output in FLOWS[name]["jobs"][other]["outputs"], (name, key, output)
        for other in needs:
            assert other in FLOWS[name]["jobs"], (name, key)
        if "with" in job:
            inputs = on(FLOWS[Path(job["uses"]).name])["workflow_call"]["inputs"]
            assert set(job["with"]) <= set(inputs), (name, key)


def test_every_job_has_a_limit():
    for name, key, job in jobs(FLOWS):
        assert "uses" in job or job["timeout-minutes"] <= 340, (name, key)


def test_verdict_waits_for_every_job():
    for name in ("check.yml", "macos.yml", "nightly.yml"):
        flow = FLOWS[name]["jobs"]
        assert set(flow["verdict"]["needs"]) == set(flow) - {"verdict", "answer"}, name
        assert flow["verdict"]["if"].startswith("always()")


def test_names_are_unique():
    """Обязательную проверку GitHub выбирает по имени задания, а не файла."""
    names = [job["name"] for name, _, job in jobs() if not set(on(FLOWS[name])) <= {"workflow_call"}]
    final = [name for name in names if name.startswith("итог")]
    assert sorted(final) == ["итог macOS", "итог ночи", "итог проверки"]
    # Имена на «итог» и «разбор» сам итог не считает: другим заданиям они запрещены
    assert {key for _, key, job in jobs() if job["name"].startswith(verdict.SELF)} == {"verdict", "answer"}
    commit = [job["name"] for name in ("check.yml", "macos.yml") for job in FLOWS[name]["jobs"].values() if "uses" not in job]
    assert len(commit) == len(set(commit)), commit


def expand(name):
    """Задания успешного запуска, какими их отдаёт API: вызванные файлы раскрыты, матрицы тоже."""
    found = []
    for caller in FLOWS[name]["jobs"].values():
        called = FLOWS[Path(caller["uses"]).name]["jobs"].values() if "uses" in caller else [caller]
        for one in called:
            matrix = one.get("strategy", {}).get("matrix", {})
            if "os" in matrix:
                rows = [{"os": label} for label in yaml.safe_load(caller["with"]["os"])]
            else:
                rows = matrix.get("include", [{}])
            for row in rows:
                title = re.sub(r"\$\{\{ matrix\.(\w+) \}\}", lambda m, row=row: row[m[1]], one["name"])
                found.append(job(f"{caller['name']} / {title}" if "uses" in caller else title))
    return found


@pytest.mark.parametrize("name, spare", [("check.yml", False), ("macos.yml", True), ("nightly.yml", True)])
def test_successful_run_is_green(name, spare):
    whole = expand(name)
    assert verdict.verdict(whole, spare)[:2] == ("ok", "проверено")
    # Любое одно пропущенное или упавшее задание итог замечает
    for at, one in enumerate(whole):
        if one["name"].startswith(verdict.SELF):
            continue
        for end in ("skipped", "failure", "cancelled"):
            changed = [*whole[:at], {**one, "conclusion": end}, *whole[at + 1:]]
            assert verdict.verdict(changed, spare)[0] == "broken", (one["name"], end)


def test_recorded_run():
    """Запуск 51453371906: macOS без машины, два задания пропущены."""
    names = {"формат и clippy": "success", "тесты и биты (windows-latest)": "success", "покрытие не ниже 90 %": "success",
             "оракул mpmath и ULP": "success", "тесты и биты (ubuntu-latest)": "success"}
    done = [job(name, end) for name, end in names.items()]
    lost = [job("тесты и биты (macos-latest)", "cancelled", "", ())]
    skipped = [job("мутационный прогон", "skipped", "", ()), job("биты совпали на трёх ОС и в WASM", "skipped", "", ())]
    assert verdict.verdict(done + lost + skipped, True)[:2] == (
        "broken", "не проверено: мутационный прогон, биты совпали на трёх ОС и в WASM, тесты и биты (macos-latest)")
    assert verdict.verdict(done + lost, True)[:2] == ("no-machine", "не проверено, нет машины: тесты и биты (macos-latest)")


def test_job_count_is_written_down():
    counts = [len(expand(name)) for name in ("check.yml", "macos.yml")]
    text = (ROOT / "docs/architecture/ci.md").read_text(encoding="utf-8")
    assert f"На коммит — {sum(counts)} заданий: {counts[0]} и {counts[1]}" in text


def test_packages_are_exact():
    lines = (ROOT / "tools/ci/requirements.txt").read_text(encoding="utf-8").splitlines()
    packages = [line for line in lines if line and not line.startswith("#")]
    assert packages and all(re.match(r"[\w-]+==[\d.]+( ;|$)", line) for line in packages)
    for name in OURS:
        for line in commands(name):
            assert "pip install" not in line or line == "python -m pip install -r tools/ci/requirements.txt", (name, line)
            assert "cargo install" not in line or re.search(r"@\d+\.\d+\.\d+$", line), (name, line)


def test_local_commands_are_the_ci_commands():
    text = "\n".join(f.read_text(encoding="utf-8") for f in FILES)
    for _, name, line, _, need in check.STEPS:
        # Сборку под чужие ОС CI заменяет настоящими машинами
        assert line in text or need in check.FOREIGN.values(), name


def job(name="ядро", conclusion="success", runner="GitHub Actions 1", steps=(("Тесты", "success"),)):
    return {"name": name, "conclusion": conclusion, "runner_name": runner,
            "steps": [{"name": n, "conclusion": c} for n, c in steps]}


MACOS, ARM = "ядро / тесты и биты (macos-latest)", "ядро / тесты и биты (ubuntu-24.04-arm)"
NO_MACHINE = job(MACOS, "cancelled", "", ())


@pytest.mark.parametrize("jobs, spare, kind, line", [
    ([job()], False, "ok", "проверено"),
    ([job(), NO_MACHINE], True, "no-machine", f"не проверено, нет машины: {MACOS}"),
    ([job(), NO_MACHINE], False, "broken", f"не проверено, нет машины: {MACOS}"),
    ([job(), job(ARM, "cancelled", "", ())], True, "no-machine", f"не проверено, нет машины: {ARM}"),
    # Обычных машин хватает всегда: без них — уже поломка
    ([job(), job("оракул", "cancelled", "", ())], True, "broken", "не проверено, нет машины: оракул"),
    # Ошибка описания или снятая метка тоже не даёт ни машины, ни шагов, но это failure
    ([job(MACOS, "failure", "", ())], True, "broken", f"ошибка: {MACOS}"),
    # continue-on-error красит задание в зелёный, упавший шаг остаётся
    ([job(steps=[("Тесты", "failure")])], True, "broken", "ошибка: ядро"),
    ([job(conclusion="failure", steps=[("Тесты", "failure")]), NO_MACHINE], True, "broken", "ошибка: ядро"),
    ([job(conclusion="failure", steps=[])], True, "broken", "ошибка: ядро"),
    ([job(conclusion="skipped", runner=None, steps=())], True, "broken", "не проверено: ядро"),
    ([job(conclusion="cancelled")], True, "broken", "не проверено: ядро"),
    ([job(conclusion=None)], True, "broken", "не проверено: ядро"),
    ([], True, "broken", "ошибка: заданий нет"),
    ([job("разбор macOS", None), job("итог macOS", None)], True, "broken", "ошибка: заданий нет"),
])
def test_verdict(jobs, spare, kind, line):
    assert verdict.verdict(jobs, spare)[:2] == (kind, line)


@pytest.mark.parametrize("name", ["Отличия: снимки не совпали", "Не проверено: эталонов нет"])
def test_verdict_names_what_was_not_checked(name):
    kind, line, table = verdict.verdict([job(), job("снимки", steps=[(name, "success")])], False)
    assert (kind, line) == ("ok", f"проверено, кроме: снимки — {name}")
    assert f"| снимки | проверено | {name} |" in table
    assert verdict.verdict([job("снимки", steps=[(name, "skipped")])], False)[1] == "проверено"


@pytest.mark.parametrize("runs, due", [
    ([], True), ([("итог проверки", "success")], True), ([("итог macOS", "skipped")], True), ([("итог macOS", None)], True),
    ([("итог macOS", "skipped"), ("итог macOS", "success")], False), ([("итог macOS", "failure")], False)])
def test_macos_repeats_until_answered(runs, due):
    assert verdict.macos_due([{"name": n, "conclusion": c} for n, c in runs]) is due


def ago(days):
    return (datetime.now(timezone.utc) - timedelta(days=days)).isoformat()


def answered(end):
    """Задания прошлого запуска macos.yml. `None` — macOS была не нужна: ответ уже есть."""
    if end is None:
        return [job("нужен ли запуск"), job("разбор macOS", "skipped"), job("итог macOS", "skipped")]
    return [job("нужен ли запуск"), job("разбор macOS"), job("итог macOS", end)]


def run_verdict(monkeypatch, tmp_path, what, jobs, event="push", past=()):
    """Код возврата и то, что ушло в GITHUB_OUTPUT."""
    runs = [{"id": n, "created_at": ago(days)} for n, (days, _) in enumerate(past, 1)]
    lists = {f"actions/runs/{n}/jobs": answered(end) for n, (_, end) in enumerate(past, 1)}
    monkeypatch.setattr(verdict, "pages", lambda path, key: lists.get(path, jobs))
    monkeypatch.setattr(verdict, "get", lambda path: {"workflow_runs": [{"id": 0, "created_at": ago(99)}, *runs]})
    monkeypatch.setattr(verdict.time, "sleep", lambda pause: None)
    monkeypatch.setattr(sys, "argv", ["verdict.py", what])
    output = tmp_path / f"{len(list(tmp_path.iterdir()))}.txt"
    for name, value in {"GITHUB_OUTPUT": str(output), "GITHUB_EVENT_NAME": event, "GITHUB_RUN_ID": "0"}.items():
        monkeypatch.setenv(name, value)
    monkeypatch.delenv("GITHUB_STEP_SUMMARY", raising=False)
    code = verdict.main()
    return code, output.read_text(encoding="utf-8").splitlines()[-1]


def test_verdict_exit_codes(monkeypatch, tmp_path):
    run = lambda *a, **k: run_verdict(monkeypatch, tmp_path, *a, **k)  # noqa: E731
    assert run("check", [job()]) == (0, "kind=ok")
    assert run("check", [job(), NO_MACHINE]) == (1, "kind=broken")
    assert run("macos", [job(), NO_MACHINE]) == (0, "kind=no-machine")
    assert run("macos", [job(conclusion="failure")]) == (1, "kind=broken")
    # Трое суток подряд без машины — запуск красный, но повторы идут дальше
    lost, silent = [job(), NO_MACHINE], "skipped"
    for past, code in [
        ([], 0), ([(1, silent)], 0), ([(1, silent), (4, silent)], 1),
        # Машина была между ними
        ([(1, silent), (2, "success"), (9, silent)], 0), ([(1, silent), (2, "failure"), (9, silent)], 0),
        # Коммит давний, но его проверили, и повторы были не нужны: молчат только сегодня
        ([(1, None), (5, None), (9, silent)], 0),
        # Отменённый запуск ничего не говорит
        ([(1, "cancelled"), (5, silent)], 1),
    ]:
        assert run("macos", lost, "schedule", past) == (code, "kind=no-machine"), past
    assert run("macos", lost, "push", [(4, silent)]) == (0, "kind=no-machine")
    assert run("spare", lost, "schedule", [(4, silent)]) == (0, "kind=no-machine")


def test_every_called_file_is_seen():
    done = [job("ядро / тесты"), job("образец битов (Linux)")]
    assert verdict.verdict(done, True, ("ядро",))[0] == "ok"
    assert verdict.verdict(done, True, ("ядро", "программа"))[:2] == ("broken", "ошибка: заданий нет: программа")


def test_partial_answer_is_not_an_answer(monkeypatch):
    pauses = []
    monkeypatch.setattr(verdict.time, "sleep", pauses.append)
    replies = [{"total_count": 3, "jobs": [1, 2]}, {"total_count": 3, "jobs": []}, {"total_count": 3, "jobs": [1, 2]},
               {"total_count": 3, "jobs": [3]}]
    monkeypatch.setattr(verdict, "get", lambda path: replies.pop(0))
    assert verdict.pages("x", "jobs") == [1, 2, 3] and len(pauses) == 1
    monkeypatch.setattr(verdict, "get", lambda path: {"total_count": 6, "jobs": [1] if path.endswith("page=1") else []})
    with pytest.raises(RuntimeError, match="1 из 6"):
        verdict.pages("x", "jobs")


def test_api_is_asked_again(monkeypatch):
    pauses = []
    monkeypatch.setattr(verdict.time, "sleep", pauses.append)
    monkeypatch.setenv("GITHUB_REPOSITORY", "a/b")
    monkeypatch.setenv("GITHUB_TOKEN", "x")
    answers = [urllib.error.URLError("сеть"), io.BytesIO(b"{"), io.BytesIO(b'{"ok": 1}')]

    def urlopen(request, timeout):
        answer = answers.pop(0)
        if isinstance(answer, Exception):
            raise answer
        return answer

    monkeypatch.setattr(verdict.urllib.request, "urlopen", urlopen)
    assert verdict.get("x") == {"ok": 1} and len(pauses) == 2
    # Список отстаёт: законченное задание ещё числится идущим
    lists = [[job(conclusion=None)], [job(), job("разбор macOS", None)]]
    assert verdict.finished(lambda: lists.pop(0))[0]["conclusion"] == "success"


def hashes(folder, label, value="a", groups=bits.GROUPS):
    for kind in ("native", "wasm"):
        lines = "".join(f"М-{n} {value * 64}\n" for n in range(groups))
        (folder / f"hashes-{label}-{kind}.txt").write_text(lines, encoding="utf-8")


def test_bits(tmp_path, capfd, monkeypatch):
    output = tmp_path / "output.txt"
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    hashes(tmp_path, "linux-x64")
    assert bits.compare(tmp_path, ["windows", "linux"], [], 4) == 1
    assert "нет хешей Windows" in capfd.readouterr().out
    hashes(tmp_path, "windows-x64")
    assert bits.compare(tmp_path, ["windows", "linux"], ["macos"], 4) == 0
    out = capfd.readouterr().out
    assert "Сравнены: Windows, Linux и WASM" in out and "Не проверено: macOS" in out
    assert output.read_text(encoding="utf-8") == "lost=macOS\n"
    hashes(tmp_path, "macos-arm64", "b")
    assert bits.compare(tmp_path, ["windows", "linux"], ["macos"], 4) == 1
    assert "Сравнены" not in capfd.readouterr().out
    assert bits.compare(tmp_path, ["windows", "linux"], ["macos"], 7) == 1


@pytest.mark.parametrize("groups", [0, 1, bits.GROUPS - 1])
def test_too_few_bits(tmp_path, capfd, groups):
    """Пустые файлы совпадают всегда — это не проверка."""
    for label in ("linux-x64", "windows-x64"):
        hashes(tmp_path, label, groups=groups)
    assert bits.compare(tmp_path, ["windows", "linux"], [], 4) == 1
    assert "биты не сравнены" in capfd.readouterr().out


def test_bits_are_made_four_ways(tmp_path, monkeypatch):
    calls = []
    monkeypatch.setattr(bits, "output", lambda *command: calls.append(command) or b"x\n")
    assert bits.make(tmp_path, quick=False) == 0
    assert {f.stem.split("-")[-1] for f in tmp_path.iterdir()} == {"native", "parallel", "debug", "wasm"}
    assert sum("tay4-control/parallel" in command for command in calls) == len(bits.EXAMPLES)
    assert sum("--release" not in command and command[0] == "cargo" for command in calls) == len(bits.EXAMPLES)


def test_crate_cache_is_verified(tmp_path):
    folder = tmp_path / "cache/index.crates.io-1"
    folder.mkdir(parents=True)
    for name, data in {"good-1.0.0": b"ok", "bad-1.0.0": b"spoiled", "stranger-1.0.0": b"ok"}.items():
        (folder / f"{name}.crate").write_bytes(data)
    lock = tmp_path / "Cargo.lock"
    lock.write_text("".join(f'[[package]]\nname = "{n}"\nversion = "1.0.0"\nchecksum = "{hashlib.sha256(b"ok").hexdigest()}"\n'
                            for n in ("good", "bad")), encoding="utf-8")
    assert crates.clean(tmp_path / "cache", lock) == (1, ["bad-1.0.0.crate", "stranger-1.0.0.crate"])
    assert [f.name for f in folder.iterdir()] == ["good-1.0.0.crate"]
    assert crates.clean(tmp_path / "нет", lock) == (0, [])


@pytest.mark.parametrize("text, ok", [
    ("MIT", True), ("MIT/Apache-2.0", True), ("GPL-3.0", False), ("GPL-3.0 OR MIT", True), ("GPL-3.0 AND MIT", False),
    ("(MIT OR GPL-3.0) AND Unicode-3.0", True), ("Apache-2.0 WITH LLVM-exception OR GPL-2.0", True), ("", False),
    ("MIT AND (", False)])
def test_licenses(text, ok):
    assert crates.allowed(text) is ok


def test_linux_tag():
    head = b"\x7fELF\0libc.so.6\0libm.so.6\0GLIBC_2.2.5\0"
    assert wheel.linux_tag(head + b"GLIBC_2.34\0", "x86_64") == "manylinux_2_34_x86_64"
    assert wheel.linux_tag(head, "x86_64") == "manylinux_2_17_x86_64"
    with pytest.raises(SystemExit):
        wheel.linux_tag(head + b"libssl.so.3\0", "x86_64")


def test_wheel_layout(tmp_path):
    module = tmp_path / "tay4.pyd"
    module.write_bytes(b"code")
    file = wheel.pack(module, "0.1.0", "win_amd64", tmp_path / "out")
    assert file.name == "tay4-0.1.0-cp313-abi3-win_amd64.whl"
    with zipfile.ZipFile(file) as archive:
        rows = list(csv.reader(io.StringIO(archive.read("tay4-0.1.0.dist-info/RECORD").decode())))
        assert [row[0] for row in rows] == archive.namelist()
        for name, digest, size in rows[:-1]:
            data = archive.read(name)
            assert size == str(len(data))
            assert digest == "sha256=" + base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()
        assert {"tay4-0.1.0.dist-info/licenses/LICENSE", "tay4-0.1.0.dist-info/licenses/NOTICE"} <= set(archive.namelist())


def result(code=0, stdout=""):
    return type("Result", (), {"returncode": code, "stdout": stdout})()


def test_exit_codes_are_not_lost(tmp_path, monkeypatch, capsys):
    """Каждый скрипт отвечает кодом: потерянный код — ложный зелёный."""
    (tmp_path / "tay4-0.1.0-cp313-abi3-win_amd64.whl").write_bytes(b"")
    monkeypatch.setattr(wheel.subprocess, "run", lambda command, **k: result(3 if "crates/py/tests" in command else 0))
    assert wheel.test(tmp_path) == 3
    for text, code in (("MIT", 0), ("GPL-3.0", 1), (None, 1)):
        meta = json.dumps({"packages": [{"name": "a", "version": "1", "license": text, "source": "x"}]})
        monkeypatch.setattr(crates.subprocess, "run", lambda *a, meta=meta, **k: result(stdout=meta))
        assert crates.licenses() == code, text


def test_scripts_answer_by_exit_code(tmp_path):
    """То же через запуск: main() без sys.exit вернул бы 0 всегда."""
    def code(script, *args):
        return subprocess.run([sys.executable, "-X", "utf8", str(ROOT / "tools" / script), *map(str, args)], cwd=ROOT,
                              stdin=subprocess.DEVNULL, capture_output=True, env={**os.environ, "GITHUB_OUTPUT": "", "GITHUB_STEP_SUMMARY": ""}).returncode

    good, bad = tmp_path / "good.json", tmp_path / "bad.json"
    good.write_text(json.dumps({"jobs": [job()]}), encoding="utf-8")
    bad.write_text(json.dumps({"jobs": [job(conclusion="failure")]}), encoding="utf-8")
    assert [code("ci/verdict.py", "check", "--file", file) for file in (good, bad)] == [0, 1]
    assert code("ci/verdict.py", "macos", "--file", good, "--need", "программа") == 1
    assert code("ci/bits.py", "compare", tmp_path, "--must", "linux") == 1
    assert code("ci/wheel.py", "test", tmp_path) == 1
    assert code("ci/crates.py") == 2
    assert code("check_links.py", tmp_path) == 0
    (tmp_path / "a.md").write_text("[нет](нет.md)", encoding="utf-8")
    assert code("check_links.py", tmp_path) == 1
    for script in ("ci/verdict.py", "ci/bits.py", "ci/wheel.py", "ci/crates.py", "ci/speed.py", "check.py", "check_links.py"):
        assert (ROOT / "tools" / script).read_text(encoding="utf-8").endswith("    sys.exit(main())\n"), script


FAR = next(iter(check.FOREIGN.values()))


def test_without_rustup(monkeypatch):
    monkeypatch.setattr(check.shutil, "which", lambda name: None if name == "rustup" else name)
    assert check.missing(FAR) == f"нет rustup, а с ним и цели {FAR}"


@pytest.mark.parametrize("codes, need, code, strict", [
    ((0, 0), None, 0, 0), ((0, 1), None, 1, 1), ((0, 0), "нет", 2, 2), ((1, 0), "нет", 1, 1),
    # Целей чужих ОС нет почти ни у кого: строка есть, а код обычный
    ((0, 0), FAR, 0, 2), ((1, 0), FAR, 1, 1)])
def test_local_check_exit_code(tmp_path, monkeypatch, capsys, codes, need, code, strict):
    line = "python -c raise(SystemExit({}))"
    parts = [("ядро", f"шаг {n}", line.format(end), ROOT, None) for n, end in enumerate(codes)]
    parts += [("ядро", "нет программы", "нет-такой", ROOT, need)] if need else []
    monkeypatch.setattr(check, "STEPS", parts)
    monkeypatch.setattr(check, "missing", lambda wanted: wanted)
    monkeypatch.setattr(check, "LOGS", ROOT / ".scratch/check-test")
    monkeypatch.setattr(check, "WASM", tmp_path / "нет.wasm")
    monkeypatch.setattr(sys, "argv", ["check.py", "--strict"])
    assert check.main() == strict
    monkeypatch.setattr(sys, "argv", ["check.py"])
    assert check.main() == code
    assert not need or f"не проверено: нет программы — {need}" in capsys.readouterr().out
    # Программа не запускается — это ошибка шага, а не трассировка
    monkeypatch.setattr(check, "STEPS", [("ядро", "нет программы", "нет-такой", ROOT, None)])
    assert check.main() == 1
