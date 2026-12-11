"""Счёт ядра нативно и в WASM на одном и том же ядре ЦП (R-2.4-3).

python core_bench.py --cpus 2 20 [--repeat 3]
Запускает `target/release/freqbench` и тот же код в WASM
(`target/wasm32-wasip1/release/freqbench.wasm` через core/wasm/run_wasi.mjs),
каждый процесс привязан к одному логическому ЦП. На гибридных процессорах
P- и E-ядра различаются в 1,4 раза: без привязки сравнение нечестно.
Перед запуском: cargo build --release -p tay4-ui-bridge --bin freqbench
и то же с --target wasm32-wasip1.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

import psutil

sys.stdout.reconfigure(encoding="utf-8")
SPIKES = Path(__file__).resolve().parents[2]


def no_throttling(pid: int) -> None:
    """Windows 11: снять EcoQoS (Power Throttling) с процесса без окна.

    Иначе система может держать фоновый процесс на пониженной частоте, и
    замер зависит от того, есть ли у процесса окно, а не от кода.
    """
    if sys.platform != "win32":
        return
    import ctypes

    class PPTS(ctypes.Structure):
        _fields_ = [("Version", ctypes.c_ulong), ("ControlMask", ctypes.c_ulong), ("StateMask", ctypes.c_ulong)]

    k = ctypes.windll.kernel32
    h = k.OpenProcess(0x0200, False, pid)  # PROCESS_SET_INFORMATION
    if h:
        st = PPTS(1, 1, 0)  # EXECUTION_SPEED: управлять, но не ограничивать
        k.SetProcessInformation(h, 4, ctypes.byref(st), ctypes.sizeof(st))  # ProcessPowerThrottling
        k.CloseHandle(h)


def run(cmd: list[str], cpu: int) -> float:
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, cwd=SPIKES)
    try:
        psutil.Process(p.pid).cpu_affinity([cpu])
    except psutil.Error:
        pass
    no_throttling(p.pid)
    out, _ = p.communicate()
    m = re.search(r"median_ms=([0-9.]+)", out)
    if not m:
        raise RuntimeError(out)
    return float(m.group(1))


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--cpus", type=int, nargs="+", default=[2])
    ap.add_argument("--repeat", type=int, default=3)
    a = ap.parse_args()
    exe = SPIKES / "target" / "release" / ("freqbench.exe" if sys.platform == "win32" else "freqbench")
    wasm = SPIKES / "target" / "wasm32-wasip1" / "release" / "freqbench.wasm"
    node = ["node", str(SPIKES / "core" / "wasm" / "run_wasi.mjs"), str(wasm)]
    print(f"загрузка ЦП: {psutil.cpu_percent(interval=1):.0f} %")
    for cpu in a.cpus:
        nat = [run([str(exe)], cpu) for _ in range(a.repeat)]
        was = [run(node, cpu) for _ in range(a.repeat)]
        r = min(was) / min(nat)
        print(f"ЦП {cpu}: нативно {' / '.join(f'{x:.1f}' for x in nat)} мс; WASM {' / '.join(f'{x:.1f}' for x in was)} мс; WASM/нативно по минимумам {r:.2f}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
