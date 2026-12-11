"""Сравнение хешей SVG/PDF диаграмм из ядра с трёх ОС (2.4, п. 3 ADR).

python compare_diagram.py <папка с артефактами>
Файлы diagram-<ОС>-<native|wasm>.txt: строки «имя размер sha256».
Код 1, если хоть один файл различается или наборов меньше --min-runs.
PDF из Electron printToPDF (electron-print-*.pdf) — только для сведения: хеш
сырой и без дат и /ID (CreationDate, ModDate меняются при каждом запуске).
"""

from __future__ import annotations

import argparse
import sys
import hashlib
import re
from collections import defaultdict
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("dir")
    ap.add_argument("--min-runs", type=int, default=6)
    a = ap.parse_args()
    files = sorted(Path(a.dir).rglob("diagram-*.txt"))
    table: dict[str, dict[str, str]] = defaultdict(dict)
    for f in files:
        for line in f.read_text(encoding="utf-8").splitlines():
            parts = line.split()
            if len(parts) == 3 and parts[0].endswith((".svg", ".pdf")):
                table[parts[0]][f.stem] = parts[2]
    print(f"наборов: {len(files)}")
    ok = len(files) >= a.min_runs
    for name, runs in sorted(table.items()):
        uniq = set(runs.values())
        mark = "совпадают" if len(uniq) == 1 else "РАЗЛИЧАЮТСЯ"
        print(f"{name:<12} {mark}: {len(runs)} наборов, {len(uniq)} разных хешей")
        if len(uniq) != 1:
            ok = False
            for run, h in sorted(runs.items()):
                print(f"    {run}: {h}")
    pr = sorted(Path(a.dir).rglob("electron-print-*.pdf"))
    if pr:
        print("printToPDF Electron (для сведения): сырой хеш / без дат и /ID")
        raw, norm = set(), set()
        for f in pr:
            b = f.read_bytes()
            n = re.sub(rb"/(CreationDate|ModDate)\s*\([^)]*\)", b"", b)
            n = re.sub(rb"/ID\s*\[[^\]]*\]", b"", n)
            h1, h2 = hashlib.sha256(b).hexdigest(), hashlib.sha256(n).hexdigest()
            raw.add(h1)
            norm.add(h2)
            print(f"    {f.stem}: {len(b)} байт, {h1[:16]} / {h2[:16]}")
        print(f"    разных: сырых {len(raw)}, без дат {len(norm)} из {len(pr)}")
    print("итог:", "одинаковы" if ok else "ЕСТЬ РАЗЛИЧИЯ или не хватает наборов")
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
