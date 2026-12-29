"""Одинаковые биты (NFR-ACC-002): хеши результатов ядра на этой машине и сравнение хешей разных ОС.

    python tools/ci/bits.py make ПАПКА [--quick]
    python tools/ci/bits.py compare ПАПКА --must windows linux [--want macos] [--min-runs 8]

make пишет hashes-<ОС>-<архитектура>-<сборка>.txt: релиз, WASM в Node, с потоками и отладка; --quick — первые две.
compare сравнивает всё, что нашлось. Нет ОС из --must — ошибка. Нет ОС из --want — она названа непроверенной, а в
GITHUB_OUTPUT идёт lost. Меньше GROUPS групп в любом файле — ошибка: пустые файлы тоже «совпадают».
"""
import argparse
import os
import platform
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HASH = re.compile(r"\S+\s+[0-9a-f]{64}(\s.*)?")
EXAMPLES = ("hashes", "control_hashes")
# Групп хешей в обоих примерах вместе. Добавилась группа — поднять
GROUPS = 25
NAMES = {"windows": "Windows", "linux": "Linux", "macos": "macOS"}
OS = {"win32": "windows", "darwin": "macos"}.get(sys.platform, "linux")
ARCH = {"amd64": "x64", "x86_64": "x64", "aarch64": "arm64"}.get(platform.machine().lower(), platform.machine().lower())


def output(*command) -> bytes:
    return subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE).stdout


def make(out: Path, quick: bool) -> int:
    out.mkdir(parents=True, exist_ok=True)
    target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
    runs = {"native": ["--release"], "parallel": ["--release", "--features", "tay4-control/parallel"], "debug": []}
    if quick:
        runs = {"native": runs["native"]}
    text = {kind: b"" for kind in (*runs, "wasm")}
    for example in EXAMPLES:
        for kind, flags in runs.items():
            text[kind] += output("cargo", "run", "--locked", *flags, "--example", example)
        output("cargo", "build", "--locked", "--release", "--example", example, "--target", "wasm32-wasip1")
        text["wasm"] += output("node", "crates/core/scripts/run_wasi.mjs",
                               str(target / f"wasm32-wasip1/release/examples/{example}.wasm"))
    for kind, data in text.items():
        (out / f"hashes-{OS}-{ARCH}-{kind}.txt").write_bytes(data)
        print(f"{OS}-{ARCH}-{kind}: строк {len(data.splitlines())}")
    return 0


def compare(folder: Path, must: list[str], want: list[str], min_runs: int) -> int:
    found = {file.stem.split("-")[1] for file in folder.rglob("hashes-*-native.txt")}
    lost = [NAMES[name] for name in must if name not in found]
    if lost:
        print(f"**ОШИБКА: нет хешей {', '.join(lost)} — биты не сравнены.**")
        return 1
    for file in sorted(folder.rglob("hashes-*.txt")):
        groups = {line.split()[0] for line in file.read_text(encoding="utf-8").splitlines() if HASH.fullmatch(line.strip())}
        if len(groups) < GROUPS:
            print(f"**ОШИБКА: в {file.name} групп {len(groups)}, нужно не меньше {GROUPS} — биты не сравнены.**")
            return 1
    script = ROOT / "crates/core/scripts/compare_hashes.py"
    # Все потоки заданы явно: под pytest у Windows остаются закрытые дескрипторы, и процесс получил бы их
    done = subprocess.run([sys.executable, "-X", "utf8", str(script), str(folder), "--min-runs", str(min_runs)],
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8")
    print(done.stdout, end="")
    code = done.returncode
    if code == 0:
        print(f"\nСравнены: {', '.join(NAMES[name] for name in NAMES if name in found)} и WASM.")
    absent = [NAMES[name] for name in want if name not in found]
    if absent:
        print(f"\n**Не проверено: {', '.join(absent)} — хешей с этой ОС нет.**")
        if path := os.environ.get("GITHUB_OUTPUT"):
            with Path(path).open("a", encoding="utf-8") as output:
                output.write(f"lost={', '.join(absent)}\n")
    return code


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8", line_buffering=True)
    ap = argparse.ArgumentParser()
    ap.add_argument("what", choices=["make", "compare"])
    ap.add_argument("folder", type=Path)
    ap.add_argument("--quick", action="store_true")
    ap.add_argument("--must", nargs="+", choices=NAMES, default=[])
    ap.add_argument("--want", nargs="+", choices=NAMES, default=[])
    ap.add_argument("--min-runs", type=int, default=4)
    a = ap.parse_args()
    return make(a.folder, a.quick) if a.what == "make" else compare(a.folder, a.must, a.want, a.min_runs)


if __name__ == "__main__":
    sys.exit(main())
