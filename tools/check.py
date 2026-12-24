"""Быстрый набор проверок одной командой — то же, что CI проверяет на каждый коммит, но на своей машине.

    python tools/check.py                 всё, что можно проверить здесь
    python tools/check.py --only ядро     одна часть: ядро, программа, служебное
    python tools/check.py --list          какие команды будут запущены

Код под другие ОС только собирается, и то если их цели Rust установлены (rustup target add …). Нет цели — так и
сказано: ошибку под cfg(unix) на Windows без неё не увидеть.

Не входит (это делает CI, docs/architecture/ci.md): запуск на других ОС, биты отладки и потоков, FMA, оракул, покрытие,
витрина в Chromium, Electron, снимки. Вывод команд — в .scratch/check. Окон не открывает.
Код возврата: 0 — всё прошло, 1 — есть ошибки, 2 — ошибок нет, но часть не проверена. Без целей чужих ОС код 0, а
строка «не проверено» остаётся; с ключом --strict и это — код 2.
"""
import argparse
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "app"
LOGS = ROOT / ".scratch/check"
WASM = APP / "contract/tay4.wasm"
PYTHON = [sys.executable, "-X", "utf8"]

# Цели чужих ОС: ошибка под их cfg видна только при сборке под них. tay4-py не входит: PyO3 для чужой ОС просит её Python
TRIPLES = {"win32": ("Windows", "x86_64-pc-windows-msvc"), "linux": ("Linux", "x86_64-unknown-linux-gnu"),
           "darwin": ("macOS", "aarch64-apple-darwin")}
FOREIGN = dict(pair for system, pair in TRIPLES.items() if system != sys.platform)

# Часть, название, команда, папка, чего требует
STEPS = [
    ("ядро", "Формат Rust", "cargo fmt --all --check", ROOT, "cargo"),
    ("ядро", "Clippy без предупреждений",
     "cargo clippy --locked --workspace --all-targets --all-features -- -D warnings", ROOT, "cargo"),
    ("ядро", "Тесты ядра, модели и командной строки", "cargo test --locked --workspace", ROOT, "cargo"),
    ("ядро", "Типы контракта и образцы свежие",
     "cargo test --locked -p tay4-api -p tay4-wasm --features tay4-api/ts", ROOT, "cargo"),
    *(("ядро", f"Сборка под {name}", f"cargo check --locked --workspace --exclude tay4-py --tests --target {triple}", ROOT,
       triple) for name, triple in FOREIGN.items()),
    ("программа", "Модуль N-API", "npm run core:probe", APP, "packages"),
    ("программа", "Свежий WASM", "npm run core:wasm", APP, "packages"),
    ("программа", "Линтер", "npm run lint", APP, "packages"),
    ("программа", "Типы TypeScript и Svelte", "npm run types", APP, "packages"),
    ("программа", "Тесты модулей, N-API и WASM", "npm test", APP, "packages"),
    ("служебное", "Тесты tools", "python -m pytest tools/tests -q -p no:cacheprovider", ROOT, "pytest"),
    ("служебное", "Лицензии крейтов", "python tools/ci/crates.py --licenses", ROOT, "cargo"),
    ("служебное", "Ссылки в документах", "python tools/check_links.py", ROOT, None),
]


def missing(need: str | None) -> str | None:
    """Чего не хватает для шага."""
    if need in ("cargo", "packages", *FOREIGN.values()) and not shutil.which("cargo"):
        return "не установлен Rust"
    if need in FOREIGN.values():
        if not shutil.which("rustup"):
            return f"нет rustup, а с ним и цели {need}"
        targets = subprocess.run(["rustup", "target", "list", "--installed"], cwd=ROOT, capture_output=True, text=True)
        return None if need in targets.stdout.split() else f"нет цели Rust: rustup target add {need}"
    if need == "packages" and not shutil.which("npm"):
        return "не установлен Node"
    if need == "packages" and not (APP / "node_modules").is_dir():
        return "нет пакетов: npm ci в папке app"
    if need == "pytest" and subprocess.run([*PYTHON, "-c", "import pytest, yaml, mpmath"], capture_output=True).returncode:
        return "нет пакетов Python: pip install -r tools/requirements.txt"
    return None


def command(line: str) -> list[str]:
    first, *rest = line.split()
    if first == "python":
        return [*PYTHON, *rest]
    if first == "cargo" and rest[0] != "fmt":
        rest[1:1] = ["-j", "4"]
    return [shutil.which(first) or first, *rest]


def run(steps, strict: bool = False) -> list[tuple[str, str, str]]:
    LOGS.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, CARGO_TERM_COLOR="never", NO_COLOR="1", PYTHONIOENCODING="utf-8")
    env.pop("FORCE_COLOR", None)
    result, stop = [], ""
    for number, (part, name, line, folder, need) in enumerate(steps, 1):
        print(f"[{number}/{len(steps)}] {name} … ", end="", flush=True)
        reason = missing(need) or (stop if part == "программа" else "")
        if reason:
            print(f"не проверено: {reason}")
            usual = need in FOREIGN.values() and not strict
            result.append((name, "нет цели" if usual else "не проверено", reason))
            continue
        log = LOGS / f"{number:02}.txt"
        start = time.monotonic()
        with log.open("wb") as out:
            try:
                code = subprocess.run(command(line), cwd=folder, env=env, stdin=subprocess.DEVNULL, stdout=out,
                                      stderr=subprocess.STDOUT).returncode
            except OSError as error:
                out.write(f"не запускается: {error}".encode())
                code = -1
        took = f"{time.monotonic() - start:.0f} с"
        print(f"{'прошло' if code == 0 else 'ОШИБКА'}, {took}")
        if code:
            tail = log.read_text(encoding="utf-8", errors="replace").splitlines()[-15:]
            print("\n".join(f"    {text}" for text in tail))
            if line.startswith("npm run core:"):
                stop = "не собралось ядро для программы"
        result.append((name, "прошло" if code == 0 else "ОШИБКА", f"{line} — {log.relative_to(ROOT).as_posix()}"))
    return result


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8", line_buffering=True)
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--only", choices=sorted({step[0] for step in STEPS}))
    ap.add_argument("--list", action="store_true")
    ap.add_argument("--strict", action="store_true", help="чужие ОС не собрать — код 2")
    a = ap.parse_args()
    steps = [step for step in STEPS if a.only in (None, step[0])]
    if a.list:
        for part, name, line, folder, _ in steps:
            print(f"{part:10} {name:40} {'app> ' if folder == APP else ''}{line}")
        return 0
    # Ветка WASM не коммитит (dev-setup, раздел 4): проверяем свежий и возвращаем прежний
    stored = WASM.read_bytes() if WASM.is_file() else None
    start = time.monotonic()
    try:
        result = run(steps, a.strict)
    finally:
        if stored is not None and (not WASM.is_file() or WASM.read_bytes() != stored):
            WASM.write_bytes(stored)
    broken = [r for r in result if r[1] == "ОШИБКА"]
    unseen = [r for r in result if r[1] in ("не проверено", "нет цели")]
    skipped = [r for r in unseen if r[1] == "не проверено"]
    print(f"\nИтог за {time.monotonic() - start:.0f} с: прошло {len(result) - len(broken) - len(unseen)}, "
          f"ошибок {len(broken)}, не проверено {len(unseen)}")
    for name, _, detail in broken:
        print(f"  ОШИБКА: {name} ({detail})")
    for name, _, reason in unseen:
        print(f"  не проверено: {name} — {reason}")
    if not broken and not skipped:
        print("Быстрый набор прошёл." + (f" Проверена только часть «{a.only}»." if a.only else ""))
    return 1 if broken else 2 if skipped else 0


if __name__ == "__main__":
    sys.exit(main())
