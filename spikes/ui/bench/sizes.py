"""Размеры сборок оболочек (2.4): файлы установщиков, переносных архивов и папок.

python sizes.py <корень spikes> [--json out.json]
Ищет артефакты Electron (electron-builder, spikes/shell-electron/dist) и Tauri
(spikes/target/release и bundle). Папки считает суммой файлов; exe Tauri
дополнительно сжимает в zip (переносная сборка без установщика).
"""

from __future__ import annotations

import argparse
import json
import sys
import zipfile
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")


def dir_size(p: Path) -> int:
    return sum(f.stat().st_size for f in p.rglob("*") if f.is_file())


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("root")
    ap.add_argument("--json")
    a = ap.parse_args()
    root = Path(a.root)
    rows: list[dict] = []

    def add(shell: str, kind: str, p: Path) -> None:
        if p.exists():
            size = dir_size(p) if p.is_dir() else p.stat().st_size
            rows.append({"shell": shell, "kind": kind, "path": str(p.relative_to(root)), "mb": round(size / 1e6, 1)})

    ed = root / "shell-electron" / "dist"
    for pat, kind in [("*.zip", "zip"), ("*portable*.exe", "portable"), ("*.AppImage", "AppImage"), ("*.dmg", "dmg")]:
        for f in sorted(ed.glob(pat)):
            add("electron", kind, f)
    for d in sorted(ed.glob("*-unpacked")) + sorted(ed.glob("mac*")):
        if d.is_dir():
            add("electron", "unpacked", d)

    rel = root / "target" / "release"
    for exe in [rel / "tay4-tauri.exe", rel / "tay4-tauri"]:
        if exe.exists():
            add("tauri", "exe", exe)
            z = rel / "tay4-tauri-portable.zip"
            with zipfile.ZipFile(z, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
                zf.write(exe, exe.name)
            add("tauri", "zip (exe)", z)
    bundle = rel / "bundle"
    for pat, kind in [("nsis/*.exe", "nsis"), ("msi/*.msi", "msi"), ("appimage/*.AppImage", "AppImage"), ("deb/*.deb", "deb"), ("dmg/*.dmg", "dmg")]:
        for f in sorted(bundle.glob(pat)):
            add("tauri", kind, f)
    for d in sorted(bundle.glob("macos/*.app")):
        add("tauri", "app", d)

    for r in rows:
        print(f"{r['shell']:<9} {r['kind']:<10} {r['mb']:>8.1f} МБ  {r['path']}")
    if a.json:
        Path(a.json).write_text(json.dumps(rows, ensure_ascii=False, indent=1), encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
