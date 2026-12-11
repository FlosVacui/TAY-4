"""Сборка модуля Python `tay4_core` без maturin: cargo build + копия
библиотеки под именем модуля расширения в spikes/target/pyext/.

    python spikes/core-py/build_ext.py

Интерпретатор для PyO3 — тот, что запускает скрипт (PYO3_PYTHON).
"""
import os
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
WS = HERE.parent


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    env = dict(os.environ)
    env["PYO3_PYTHON"] = sys.executable
    subprocess.run(["cargo", "build", "--release", "-p", "tay4-core-py"], cwd=WS, env=env, check=True)
    rel = WS / "target" / "release"
    if sys.platform == "win32":
        src, dst = rel / "tay4_core.dll", "tay4_core.pyd"
    elif sys.platform == "darwin":
        src, dst = rel / "libtay4_core.dylib", "tay4_core.so"
    else:
        src, dst = rel / "libtay4_core.so", "tay4_core.so"
    out = WS / "target" / "pyext"   # каталог target/ в .gitignore
    out.mkdir(exist_ok=True)
    shutil.copy2(src, out / dst)
    print(f"собрано: {out / dst}")


if __name__ == "__main__":
    main()
