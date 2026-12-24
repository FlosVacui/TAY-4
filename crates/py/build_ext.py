"""Сборка модуля Python `tay4` без maturin: cargo build и копия библиотеки под именем модуля.

    python crates/py/build_ext.py [ПАПКА]

Без аргумента модуль кладётся в <каталог сборки>/pyext. Интерпретатор для PyO3 — тот, что запускает скрипт. Колёса
собирает подэтап 4.4.
"""
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    env = dict(os.environ, PYO3_PYTHON=sys.executable)
    subprocess.run(["cargo", "build", "--locked", "--release", "-p", "tay4-py"], cwd=ROOT, env=env, check=True)
    meta = subprocess.run(["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT, env=env, check=True,
                          stdout=subprocess.PIPE).stdout
    target = Path(json.loads(meta)["target_directory"])
    src, dst = {"win32": ("tay4.dll", "tay4.pyd"), "darwin": ("libtay4.dylib", "tay4.so")}.get(sys.platform, ("libtay4.so", "tay4.so"))
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else target / "pyext"
    out.mkdir(parents=True, exist_ok=True)
    shutil.copy2(target / "release" / src, out / dst)
    print(f"собрано: {dst}")


if __name__ == "__main__":
    main()
