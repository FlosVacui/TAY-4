"""Точность libm и функций ОС в ULP против mpmath (п. 3 ADR-0001, 2.3).

Читает файлы `<функция>.bin` программы libm_dump и для каждой точки
считает ошибку |y − f(x)| / ulp(f(x)), где f(x) — значение mpmath при
160 битах, ulp — шаг f64 в двоичной декаде точного значения (у субнормальных
2⁻¹⁰⁷⁴). Печатает таблицу: максимум, доля верно округлённых (≤ 0,5 ULP),
распределение, худший аргумент.

    python scripts/libm_ulp.py <каталог> [--json итог.json] [--jobs N]
"""
import argparse
import json
import os
import struct
import sys
from multiprocessing import Pool
from pathlib import Path

import numpy as np

PREC = 160
BINS = [0.5 + 1e-9, 1.0, 2.0, 10.0]  # ≤0,5 | (0,5;1] | (1;2] | (2;10] | >10


def _ref(name, args):
    from mpmath import mp, mpf
    x = [mpf(float(a)) for a in args]
    if name == "sin":
        return mp.sin(x[0])
    if name == "cos":
        return mp.cos(x[0])
    if name == "tan":
        return mp.tan(x[0])
    if name == "exp":
        return mp.exp(x[0])
    if name == "ln":
        return mp.log(x[0])
    if name == "log10":
        return mp.log10(x[0])
    if name == "sqrt":
        return mp.sqrt(x[0])
    if name == "atan2":
        # у mpf нет −0: atan2(−0, x) = −atan2(+0, x) по IEEE 754
        r = mp.atan2(x[0], x[1])
        if float(args[0]) == 0.0 and str(float(args[0])).startswith("-"):
            r = -r
        return r
    if name == "pow10":
        return mp.power(10, x[0])
    if name == "hypot":
        return mp.hypot(x[0], x[1])
    raise ValueError(name)


def _ulp_err(mp, y, ref):
    """Ошибка y относительно ref в ULP f64."""
    big = mp.ldexp(1, 1024) * (1 - mp.ldexp(1, -54))
    if not np.isfinite(y):
        if np.isinf(y) and abs(ref) >= big and (y > 0) == (ref > 0):
            return 0.0
        return float("inf")
    if ref == 0:
        return float(abs(mp.mpf(y)) / mp.ldexp(1, -1074))
    if abs(ref) >= big:
        return float("inf")
    _, e = mp.frexp(ref)           # ref = m·2^e, 0,5 ≤ |m| < 1
    ulp = mp.ldexp(1, max(e - 1, -1022) - 52)
    return float(abs(mp.mpf(y) - ref) / ulp)


def _work(job):
    name, k, rows = job
    from mpmath import mp
    mp.prec = PREC
    out = np.empty((len(rows), 2))
    for i, r in enumerate(rows):
        ref = _ref(name, r[:k])
        out[i, 0] = _ulp_err(mp, r[k], ref)
        out[i, 1] = _ulp_err(mp, r[k + 1], ref)
    return out


def load(path):
    with open(path, "rb") as f:
        k, n = struct.unpack("<IQ", f.read(12))
        data = np.frombuffer(f.read(), dtype="<f8").reshape(n, k + 2)
    return k, data


def stats(err):
    finite = err[np.isfinite(err)]
    h = np.histogram(np.where(np.isfinite(err), err, 1e300), bins=[-1] + BINS + [np.inf])[0]
    return {
        "max": float(err.max()) if len(err) else 0.0,
        "mean": float(finite.mean()) if len(finite) else 0.0,
        "correctly_rounded": float(h[0] / len(err)),
        "hist": [int(x) for x in h],
        "argmax": int(err.argmax()),
    }


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("dir")
    ap.add_argument("--json", default=None)
    ap.add_argument("--jobs", type=int, default=os.cpu_count())
    ap.add_argument("--only", default=None, help="одна функция")
    a = ap.parse_args()
    prev = {}
    if a.json and Path(a.json).exists():
        prev = json.loads(Path(a.json).read_text(encoding="utf-8"))
    files = sorted(Path(a.dir).glob("*.bin"))
    order = ["sin", "cos", "exp", "ln", "atan2", "sqrt", "log10", "pow10", "tan", "hypot"]
    files.sort(key=lambda p: order.index(p.stem) if p.stem in order else 99)
    result = dict(prev)
    with Pool(a.jobs) as pool:
        for p in files:
            name = p.stem
            if a.only and name != a.only:
                continue
            k, data = load(p)
            step = 2000
            jobs = [(name, k, data[i:i + step].tolist()) for i in range(0, len(data), step)]
            err = np.vstack(pool.map(_work, jobs))
            sl, ss = stats(err[:, 0]), stats(err[:, 1])
            worst = data[sl["argmax"], :k].tolist()
            worst_s = data[ss["argmax"], :k].tolist()
            result[name] = {"n": int(len(data)), "libm": sl, "std": ss,
                            "libm_worst_arg": [x.hex() for x in worst],
                            "std_worst_arg": [x.hex() for x in worst_s],
                            "libm_ne_std": int(np.sum(data[:, k].view("<u8") != data[:, k + 1].view("<u8")))}
            print(f"{name:6} n={len(data):8d}  libm: max {sl['max']:.3f} ULP, верно округлено "
                  f"{100 * sl['correctly_rounded']:.4f} %, гистограмма {sl['hist']}  |  "
                  f"ОС: max {ss['max']:.3f}, верно {100 * ss['correctly_rounded']:.4f} %", flush=True)
    if a.json:
        Path(a.json).write_text(json.dumps(result, ensure_ascii=False, indent=1), encoding="utf-8")


if __name__ == "__main__":
    main()
