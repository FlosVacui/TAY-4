"""Архивы крейтов: сверка кэша с Cargo.lock и лицензии зависимостей.

    python tools/ci/crates.py ПАПКА      кэш registry/cache: лишнее и испорченное удаляется
    python tools/ci/crates.py --licenses лицензии всех крейтов — только разрешительные (NFR-MNT-002)

Cargo сверяет сумму архива при скачивании, но не тогда, когда архив уже лежит на диске. Поэтому после кэша суммы
проверяются здесь: чужой архив удаляется, и cargo скачивает его заново.
"""
import hashlib
import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
# Лицензии, с которыми код можно раздавать под Apache-2.0. Новую добавлять, прочитав её текст
ALLOWED = {"Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0", "CC0-1.0", "ISC",
           "MIT", "MIT-0", "Unicode-3.0", "Unlicense", "Zlib", "0BSD"}


def clean(cache: Path, lock: Path) -> tuple[int, list[str]]:
    """Сверить архивы с суммами замка. Возвращает число верных и имена удалённых."""
    packages = tomllib.loads(lock.read_text(encoding="utf-8"))["package"]
    sums = {f"{p['name']}-{p['version']}.crate": p["checksum"] for p in packages if "checksum" in p}
    good, gone = 0, []
    for file in sorted(cache.glob("*/*")):
        if file.is_file() and hashlib.sha256(file.read_bytes()).hexdigest() == sums.get(file.name):
            good += 1
        elif file.is_file():
            file.unlink()
            gone.append(file.name)
    return good, gone


def allowed(expression: str) -> bool:
    """Выражение SPDX: из каждого «и» годится хотя бы один вариант «или». Косая черта — старая запись «или»."""
    tokens = re.findall(r"[()]|[^\s()]+", expression.replace("/", " OR "))
    at = 0

    def take():
        nonlocal at
        at += 1
        return tokens[at - 1]

    def atom():
        if (word := take()) == "(":
            value = either()
            if take() != ")":
                raise ValueError(expression)
            return value
        if at < len(tokens) and tokens[at] == "WITH":
            word = f"{word} {take()} {take()}"
        return word in ALLOWED

    def both():
        value = atom()
        while at < len(tokens) and tokens[at] == "AND":
            take()
            value = atom() and value
        return value

    def either():
        value = both()
        while at < len(tokens) and tokens[at] == "OR":
            take()
            value = both() or value
        return value

    try:
        return either() and at == len(tokens)
    except (IndexError, ValueError):
        return False


def licenses() -> int:
    meta = json.loads(subprocess.run(["cargo", "metadata", "--locked", "--all-features", "--format-version", "1"], cwd=ROOT,
                                     check=True, stdout=subprocess.PIPE).stdout)
    outside = [p for p in meta["packages"] if p["source"]]
    bad = [p for p in outside if not allowed(p["license"] or "")]
    for p in bad:
        print(f"{p['name']} {p['version']}: лицензия {p['license'] or 'не указана'}")
    print(f"Крейтов {len(outside)}, с неразрешённой лицензией {len(bad)}")
    return 1 if bad or not outside else 0


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    if sys.argv[1] == "--licenses":
        return licenses()
    good, gone = clean(Path(sys.argv[1]).expanduser(), ROOT / "Cargo.lock")
    print(f"Архивы крейтов: верных {good}, удалено {len(gone)}")
    if gone:
        print("Удалены (нет в Cargo.lock или не та сумма):", ", ".join(gone))
    return 0


if __name__ == "__main__":
    sys.exit(main())
