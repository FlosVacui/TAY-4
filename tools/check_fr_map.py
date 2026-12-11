"""Сверяет таблицу «FR → место» (раздел 7 docs/design/3.2-ia.md) с заголовками docs/requirements/fr/*.md.

Номера FR берутся только из первого столбца строк таблиц раздела 7. Упоминание номера
в других столбцах или в тексте строкой таблицы не считается.

Запуск: python tools/check_fr_map.py [путь к 3.2-ia.md]
Код возврата: 0 — каждый FR ровно в одной строке, лишних нет; 1 — есть пропуски, лишние или повторы.
"""
import pathlib
import re
import sys

FR_ID = re.compile(r"(?<![A-Z])FR-[A-Z]+-\d{3}")


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    root = pathlib.Path(__file__).resolve().parents[1]
    ia_path = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else root / "docs/design/3.2-ia.md"

    fr: set[str] = set()
    for f in (root / "docs/requirements/fr").glob("*.md"):
        fr |= set(re.findall(r"^### (FR-[A-Z]+-\d{3})", f.read_text(encoding="utf-8"), re.M))

    ia = ia_path.read_text(encoding="utf-8")
    sec = ia.split("\n## 7. ", 1)[1].split("\n## 8. ", 1)[0]

    seen: dict[str, int] = {}
    for line in sec.splitlines():
        if not line.startswith("| FR-"):
            continue
        first = line.split("|")[1]
        for fid in FR_ID.findall(first):
            seen[fid] = seen.get(fid, 0) + 1

    mapped = set(seen)
    missing = sorted(fr - mapped)
    extra = sorted(mapped - fr)
    dup = sorted(k for k, v in seen.items() if v > 1)

    print(f"FR в требованиях: {len(fr)}; в первом столбце раздела 7: {len(mapped & fr)}")
    print("нет в таблице:", missing)
    print("лишние (нет в FR):", extra)
    print("в нескольких строках:", dup)
    return 1 if (missing or extra or dup) else 0


if __name__ == "__main__":
    sys.exit(main())
