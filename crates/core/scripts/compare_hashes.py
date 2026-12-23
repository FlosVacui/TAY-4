"""Сравнение хешей примера `hashes` с разных ОС и из WASM (NFR-ACC-002).

Читает все файлы `hashes-*.txt` из каталога (имя после `hashes-` — метка
прогона: ОС, native/wasm). Печатает таблицу групп × прогонов и выходит с
кодом 1, если хотя бы одна группа различается или в каком-то файле нет
группы. Пустой каталог или один файл — тоже ошибка: сравнивать нечего.

    python crates/core/scripts/compare_hashes.py <каталог> [--min-runs N]
"""
import argparse
import sys
from pathlib import Path


def load(path):
    groups = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        parts = line.split()
        if len(parts) >= 2 and len(parts[1]) == 64:
            groups[parts[0]] = parts[1]
    return groups


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("dir")
    ap.add_argument("--min-runs", type=int, default=2)
    a = ap.parse_args()
    files = sorted(Path(a.dir).rglob("hashes-*.txt"))
    runs = {f.stem[len("hashes-"):]: load(f) for f in files}
    if len(runs) < a.min_runs:
        print(f"прогонов {len(runs)}, нужно не меньше {a.min_runs}")
        return 1
    names = []
    for g in runs.values():
        for k in g:
            if k not in names:
                names.append(k)
    labels = list(runs)
    bad = []
    print("| Группа | " + " | ".join(labels) + " | Итог |")
    print("|---|" + "---|" * len(labels) + "---|")
    for k in names:
        vals = [runs[l].get(k) for l in labels]
        same = None not in vals and len(set(vals)) == 1
        if not same:
            bad.append(k)
        cells = [(v[:12] if v else "нет") for v in vals]
        print(f"| {k} | " + " | ".join(cells) + f" | {'совпадает' if same else 'РАЗЛИЧИЕ'} |")
    if bad:
        print(f"\nРасхождение в группах: {', '.join(bad)}")
        return 1
    print(f"\nВсе {len(names)} групп совпадают в {len(labels)} прогонах.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
