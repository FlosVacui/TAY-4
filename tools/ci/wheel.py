"""Колесо модуля Python tay4 и проверка установленного колеса. В PyPI не публикуется.

    python tools/ci/wheel.py build ПАПКА     собрать модуль (crates/py/build_ext.py) и колесо
    python tools/ci/wheel.py test ПАПКА      поставить колесо в чистое окружение этого Python и прогнать crates/py/tests

Модуль собран с abi3 (PyO3), поэтому одно колесо служит всем обычным Python от 3.13: метка cp313-abi3. Сам крейт
допускает и 3.9, но проверяются 3.13 и новее. Сборки Python без GIL (3.13t, 3.14t) abi3 не загружают.
"""
import argparse
import base64
import hashlib
import os
import platform
import re
import subprocess
import sys
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PYTHON = "cp313-abi3"
# Библиотеки, которые PEP 600 разрешает брать из системы
SYSTEM = {b"libc.so.6", b"libm.so.6", b"libpthread.so.0", b"libdl.so.2", b"librt.so.1", b"libgcc_s.so.1",
          b"ld-linux-x86-64.so.2", b"ld-linux-aarch64.so.1"}


def linux_tag(library: bytes, machine: str) -> str:
    """Метка manylinux по самой новой версии glibc, которую просит библиотека."""
    foreign = set(re.findall(rb"(?<=\0)(?:lib|ld-)[\w+.-]*\.so[\w.]*(?=\0)", library)) - SYSTEM
    if foreign:
        raise SystemExit(f"библиотеки вне manylinux: {sorted(foreign)}")
    versions = [tuple(map(int, v)) for v in re.findall(rb"\0GLIBC_(\d+)\.(\d+)", library)]
    if not versions:
        raise SystemExit("в библиотеке нет версий glibc: метку определить нельзя")
    return "manylinux_{}_{}_{}".format(*max(max(versions), (2, 17)), machine)


def platform_tag(library: bytes) -> str:
    machine = platform.machine().lower()
    if sys.platform == "win32":
        return {"amd64": "win_amd64", "arm64": "win_arm64"}[machine]
    if sys.platform == "darwin":
        # Самая старая macOS, которую поддерживает Rust на этой архитектуре
        oldest = os.environ.get("MACOSX_DEPLOYMENT_TARGET", {"arm64": "11.0", "x86_64": "10.12"}[machine])
        return f"macosx_{oldest.replace('.', '_')}_{machine}"
    return linux_tag(library, machine)


def pack(module: Path, version: str, tag: str, out: Path) -> Path:
    info = f"tay4-{version}.dist-info"
    # Имя без метки: при abi3 такой файл находит любой Python от 3.13
    files = {
        module.name: module.read_bytes(),
        f"{info}/licenses/LICENSE": (ROOT / "LICENSE").read_bytes(),
        f"{info}/licenses/NOTICE": (ROOT / "NOTICE").read_bytes(),
        f"{info}/WHEEL": f"Wheel-Version: 1.0\nGenerator: tay4-ci\nRoot-Is-Purelib: false\nTag: {PYTHON}-{tag}\n".encode(),
        f"{info}/METADATA": (
            f"Metadata-Version: 2.4\nName: tay4\nVersion: {version}\nSummary: ТАУ-4: расчёты CONTROL из Python\n"
            "License-Expression: Apache-2.0\nLicense-File: LICENSE\nLicense-File: NOTICE\nRequires-Python: >=3.13\n").encode(),
    }
    record = ""
    for name, data in files.items():
        digest = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()
        record += f"{name},sha256={digest},{len(data)}\n"
    files[f"{info}/RECORD"] = f"{record}{info}/RECORD,,\n".encode()
    out.mkdir(parents=True, exist_ok=True)
    wheel = out / f"tay4-{version}-{PYTHON}-{tag}.whl"
    with zipfile.ZipFile(wheel, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, data in files.items():
            archive.writestr(name, data)
    return wheel


def build(out: Path) -> int:
    staged = out / "module"
    subprocess.run([sys.executable, str(ROOT / "crates/py/build_ext.py"), str(staged)], check=True)
    module = next(staged.glob("tay4.*"))
    if module.suffix == ".so":
        module = module.rename(module.with_name("tay4.abi3.so"))
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    wheel = pack(module, version, platform_tag(module.read_bytes()), out)
    module.unlink()
    staged.rmdir()
    print(f"колесо: {wheel.name}, {wheel.stat().st_size // 1024} КБ")
    return 0


def test(out: Path) -> int:
    wheels = list(out.glob("tay4-*.whl"))
    if len(wheels) != 1:
        raise SystemExit(f"нужно одно колесо, найдено: {[w.name for w in wheels]}")
    venv = out / f"venv-{sys.version_info.major}.{sys.version_info.minor}"
    subprocess.run([sys.executable, "-m", "venv", "--clear", str(venv)], check=True)
    python = venv / ("Scripts/python.exe" if sys.platform == "win32" else "bin/python")
    subprocess.run([str(python), "-m", "pip", "install", "-q", "--disable-pip-version-check", str(wheels[0]), "pytest",
                    "-c", str(ROOT / "tools/ci/requirements.txt")],
                   check=True)
    site = subprocess.run([str(python), "-c", "import tay4, os; print(os.path.dirname(tay4.__file__))"], cwd=out,
                          env=dict(os.environ, PYTHONUTF8="1"), check=True, stdout=subprocess.PIPE,
                          encoding="utf-8").stdout.strip()
    print(f"Python {sys.version.split()[0]}: {wheels[0].name}", flush=True)
    return subprocess.run([str(python), "-m", "pytest", "crates/py/tests", "-q", "-p", "no:cacheprovider"], cwd=ROOT,
                          env=dict(os.environ, TAY4_PYEXT=site)).returncode


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("what", choices=["build", "test"])
    ap.add_argument("folder", type=Path)
    a = ap.parse_args()
    return (build if a.what == "build" else test)(a.folder.resolve())


if __name__ == "__main__":
    sys.exit(main())
