"""Правила CI (docs/architecture/ci.md) и скрипты tools/ci.

  python -m pytest tools/tests/test_ci.py -q
"""
import base64
import csv
import hashlib
import io
import re
import sys
import zipfile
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
# Каждый коммит; остальное — по расписанию, вручную или по вызову
ON_COMMIT = {"check.yml", "macos.yml"}


def on(flow):
    """Ключ `on` YAML 1.1 читает как «да»."""
    events = flow[True]
    return {events: None} if isinstance(events, str) else events


def jobs():
    return [(name, key, job) for name, flow in FLOWS.items() for key, job in flow["jobs"].items()]


@pytest.mark.parametrize("file", FILES, ids=lambda f: f.name)
def test_actions_are_pinned_by_commit(file):
    for line in file.read_text(encoding="utf-8").splitlines():
        if (used := re.search(r"\buses:\s*(\S+)(.*)", line)) and not used[1].startswith("./"):
            assert re.fullmatch(r"[\w./-]+@[0-9a-f]{40}", used[1]), line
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
    for name, key, job in jobs():
        assert set(job.get("permissions", {}).values()) <= {"read"}, (name, key)
    for file in FILES:
        assert "secrets." not in file.read_text(encoding="utf-8"), file.name


def test_what_runs_on_a_commit():
    for name, flow in FLOWS.items():
        assert bool({"push", "pull_request"} & set(on(flow))) == (name in ON_COMMIT), name
    for name in ON_COMMIT:
        events = on(FLOWS[name])
        # Ветка с запросом проверяется один раз: push — только main. Отбора по путям нет
        assert events["push"] == {"branches": ["main"]} and events["pull_request"] is None
        group = FLOWS[name]["concurrency"]
        assert group["cancel-in-progress"] is True
        assert "github.ref == 'refs/heads/main' && github.run_id || github.ref" in group["group"]


def test_references_exist():
    """Опечатку в needs.x и steps.x GitHub не замечает: значение просто пустое, и условие молча ложно."""
    for name, key, job in jobs():
        text = yaml.safe_dump(job, allow_unicode=True, width=10_000)
        needs = job.get("needs", [])
        needs = [needs] if isinstance(needs, str) else needs
        ids = {step.get("id") for step in job.get("steps", [])}
        assert set(re.findall(r"\bneeds\.([\w-]+)", text)) <= set(needs), (name, key)
        assert set(re.findall(r"\bsteps\.([\w-]+)\.", text)) <= ids, (name, key)
        for other in needs:
            assert other in FLOWS[name]["jobs"], (name, key)
        if "with" in job:
            inputs = on(FLOWS[Path(job["uses"]).name])["workflow_call"]["inputs"]
            assert set(job["with"]) <= set(inputs), (name, key)


def test_every_job_has_a_limit():
    for name, key, job in jobs():
        assert "uses" in job or job["timeout-minutes"] <= 340, (name, key)


def test_verdict_waits_for_every_job():
    for name in ("check.yml", "macos.yml", "nightly.yml"):
        flow = FLOWS[name]["jobs"]
        assert set(flow["verdict"]["needs"]) == set(flow) - {"verdict", "status"}, name
        assert "always()" in flow["verdict"]["if"]


def test_local_commands_are_the_ci_commands():
    text = "\n".join(f.read_text(encoding="utf-8") for f in FILES)
    for _, name, line, _, _ in check.STEPS:
        assert line in text, name


def job(name="ядро", conclusion="success", runner="GitHub Actions 1", steps=(("Тесты", "success"),)):
    return {"name": name, "conclusion": conclusion, "runner_name": runner,
            "steps": [{"name": n, "conclusion": c} for n, c in steps]}


NO_MACHINE = job("macos", "cancelled", "", ())


@pytest.mark.parametrize("jobs, spare, code, line", [
    ([job()], False, 0, "проверено"),
    ([job(), NO_MACHINE], True, 0, "не проверено, нет машины: macos"),
    ([job(), NO_MACHINE], False, 1, "не проверено, нет машины: macos"),
    # GitHub может назвать нехватку машины и ошибкой: шагов и машины всё равно нет
    ([job("macos", "failure", "", ())], True, 0, "не проверено, нет машины: macos"),
    # continue-on-error красит задание в зелёный, упавший шаг остаётся
    ([job(steps=[("Тесты", "failure")])], True, 1, "ошибка: ядро"),
    ([job(conclusion="failure", steps=[("Тесты", "failure")]), NO_MACHINE], True, 1, "ошибка: ядро"),
    ([job(conclusion="failure", steps=[])], True, 1, "ошибка: ядро"),
    ([job(conclusion="skipped", runner=None, steps=())], True, 1, "не проверено: ядро"),
    ([job(conclusion="cancelled")], True, 1, "не проверено: ядро"),
    ([], True, 1, "ошибка: заданий нет"),
    ([job("итог", None), job("macOS: ", None)], True, 1, "ошибка: заданий нет"),
])
def test_verdict(jobs, spare, code, line):
    assert verdict.verdict(jobs, spare)[:2] == (code, line)


def test_verdict_shows_notes():
    name = "Отличия: снимки не совпали"
    assert f"| снимки | проверено | {name} |" in verdict.verdict([job("снимки", steps=[(name, "success")])], False)[2]
    assert name not in verdict.verdict([job("снимки", steps=[(name, "skipped")])], False)[2]


@pytest.mark.parametrize("names, due", [
    ([], True), (["итог", "macOS: "], True), (["macOS: не проверено, нет машины: ядро"], True),
    (["macOS: не проверено, нет машины: ядро", "macOS: проверено"], False), (["macOS: ошибка: ядро"], False)])
def test_macos_repeats_until_answered(names, due):
    assert verdict.macos_due([{"name": n} for n in names]) is due


def hashes(folder, label, value="a"):
    for kind in ("native", "wasm"):
        (folder / f"hashes-{label}-{kind}.txt").write_text(f"М-A {value * 64}\n", encoding="utf-8")


def test_bits(tmp_path, capfd):
    hashes(tmp_path, "linux-x64")
    assert bits.compare(tmp_path, ["windows", "linux"], [], 4) == 1
    assert "нет хешей Windows" in capfd.readouterr().out
    hashes(tmp_path, "windows-x64")
    assert bits.compare(tmp_path, ["windows", "linux"], ["macos"], 4) == 0
    assert "Не проверено: macOS" in capfd.readouterr().out
    hashes(tmp_path, "macos-arm64", "b")
    assert bits.compare(tmp_path, ["windows", "linux"], ["macos"], 4) == 1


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
