"""Ошибка функций `tay4_core::math` в ULP против mpmath.

Готовит точки, считает их примером `ulp_eval` и сравнивает с mpmath при
260 битах. Ошибка — |y − f(x)| / ulp(f(x)), ulp — шаг f64 в двоичной декаде
точного значения (у субнормальных 2⁻¹⁰⁷⁴).

Для atan2 добавлены трудные случаи: y/x — подходящие дроби к tg(m), где m —
середина между соседними f64. Угол отличается от середины на ~2⁻¹⁰⁶, труднее
для округления двух аргументов f64 почти не бывает.

У pow область разделена. При |y| ≤ 2³¹ действует общий предел --limit, часть
точек стоит у самой границы. При |y| > 2³¹ libm ошибается сильнее; там
проверяется граница из описания функции: 1 + |y·ln x| ULP.

    python crates/core/scripts/ulp_check.py [--points 1000000] [--jobs 8]
        [--limit 1.0] [--only atan2] [--json итог.json] [--dir рабочая_папка]

Код 1 — ошибка какой-то функции больше предела.
"""
import argparse
import json
import math
import subprocess
import sys
from multiprocessing import Pool
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[3]
PREC = 260
WIDE_POW = "pow, y больше 2^31"
ALL = ["atan2", "sin", "cos", "tan", "exp", "expm1", "ln", "log1p", "log10", "exp10", "hypot", "pow"]


def log_uniform(r, n, e):
    return np.ldexp(r.uniform(1, 2, n), r.integers(-e, e + 1, n)) * r.choice([-1.0, 1.0], n)


def random_bits(r, n):
    x = r.integers(0, 2**64, n, dtype=np.uint64).view(np.float64)
    return np.where(np.isfinite(x), x, 1.0)


def hard_atan2(r, n):
    """(y, x) с углом у середины между соседними f64."""
    from mpmath import mp, mpf
    mp.prec = PREC
    out = []
    while len(out) < n:
        hi = float(np.ldexp(r.uniform(1, 2), int(r.integers(-12, 1))))
        if hi > 1.57:
            continue
        m = mpf(hi) + mp.ldexp(1, math.frexp(hi)[1] - 54)
        t = mp.tan(m)
        # подходящие дроби, пока числитель и знаменатель помещаются в 53 бита
        a, (p0, q0), (p1, q1), best = t, (0, 1), (1, 0), None
        for _ in range(80):
            k = int(mp.floor(a))
            p0, q0, p1, q1 = p1, q1, k * p1 + p0, k * q1 + q0
            if p1 >= 2**53 or q1 >= 2**53:
                break
            best = (p1, q1)
            if a == k:
                break
            a = 1 / (a - k)
        if best and best[0]:
            s, e = r.choice([-1.0, 1.0]), int(r.integers(-200, 201))
            out.append((s * math.ldexp(float(best[0]), e), math.ldexp(float(best[1]), e)))
    return np.array(out)


def pow_near_one(r, n, lo, hi):
    """x рядом с 1 и 2^lo ≤ |y| ≤ 2^hi: x^y от e⁻⁶⁹⁰ до e⁶⁹⁰."""
    y = 2.0 ** r.uniform(lo, hi, n) * r.choice([-1.0, 1.0], n)
    x = np.exp(r.uniform(1, 690, n) / np.abs(y) * r.choice([-1.0, 1.0], n))
    ok = np.abs(y * np.log(x)) < 690
    return np.stack([x, y], 1)[ok & (x != 1)]


def points(name, n):
    r = np.random.default_rng(51)
    k = n // 10
    if name == "atan2":
        t = (r.integers(0, 33, k) + r.choice([-0.5, 0, 0.5], k)) / 32
        x = r.uniform(1, 2, k)
        tiny = np.ldexp(r.uniform(1, 2, k), r.integers(-1080, -900, k))
        parts = [
            np.stack([r.uniform(-10, 10, 4 * k), r.uniform(-10, 10, 4 * k)], 1),
            np.stack([log_uniform(r, 2 * k, 40), log_uniform(r, 2 * k, 40)], 1),
            np.stack([random_bits(r, k), random_bits(r, k)], 1),
            # границы узлов таблицы i/32
            np.stack([t * x * (1 + r.integers(-3, 4, k) * 2.0**-52), x], 1),
            # субнормальные углы
            np.stack([tiny, r.uniform(1, 8, k)], 1),
            np.stack([r.integers(-99, 100, k), r.integers(1, 100, k)], 1).astype(float),
            np.array([[float.fromhex("0x1.27a9f4a155e70p+0"), float.fromhex("0x1.24af663bc6066p+2")]]),
        ]
        return np.concatenate(parts)
    if name == "hypot":
        return np.stack([log_uniform(r, n, 20), log_uniform(r, n, 20)], 1)
    if name == "pow":
        near = pow_near_one(r, n // 2, 25, 31)
        far = np.stack([np.abs(log_uniform(r, n - len(near), 20)), r.uniform(-30, 30, n - len(near))], 1)
        return np.concatenate([far, near])
    if name in ("ln", "log10"):
        x = np.concatenate([np.abs(random_bits(r, n // 2)), r.uniform(0.5, 2, n - n // 2)])
        return np.where(x > 0, x, 1.0)[:, None]
    if name == "exp10":
        return np.concatenate([r.uniform(-300, 300, n - 601), np.arange(-300, 301)])[:, None]
    if name == "log1p":
        x = np.concatenate([r.uniform(-0.999, 2, n // 2), log_uniform(r, n - n // 2, 60)])
        return np.where(x > -1, x, -x)[:, None]
    if name == "expm1":
        x = np.concatenate([r.uniform(-40, 700, n // 2), log_uniform(r, n - n // 2, 60)])
        return np.minimum(x, 700)[:, None]
    if name == "exp":
        return r.uniform(-700, 700, n)[:, None]
    near = r.integers(-2_000_000, 2_000_000, k) * (math.pi / 2)
    return np.concatenate([r.uniform(-10, 10, 5 * k), near, log_uniform(r, n - 6 * k, 60)])[:, None]


def reference(mp, name, a):
    x = [mp.mpf(float(v)) for v in a]
    return {
        "atan2": lambda: mp.atan2(x[0], x[1]),
        "sin": lambda: mp.sin(x[0]),
        "cos": lambda: mp.cos(x[0]),
        "tan": lambda: mp.tan(x[0]),
        "exp": lambda: mp.exp(x[0]),
        "expm1": lambda: mp.expm1(x[0]),
        "ln": lambda: mp.log(x[0]),
        "log1p": lambda: mp.log1p(x[0]),
        "log10": lambda: mp.log10(x[0]),
        "exp10": lambda: mp.power(10, x[0]),
        "hypot": lambda: mp.hypot(x[0], x[1]),
        "pow": lambda: mp.power(x[0], x[1]),
    }[name]()


def errors(job):
    from mpmath import mp
    mp.prec = PREC
    name, x, y = job
    out = np.empty(len(y))
    for i, (a, v) in enumerate(zip(x, y)):
        ref = reference(mp, name, a)
        if ref == 0 or not np.isfinite(v):
            out[i] = 0.0 if ref == 0 and v == 0 else math.inf
            continue
        ulp = mp.ldexp(1, max(mp.frexp(ref)[1] - 1, -1022) - 52)
        out[i] = float(abs(mp.mpf(float(v)) - ref) / ulp)
    return out


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("--points", type=int, default=1_000_000, help="точек у atan2")
    ap.add_argument("--other", type=int, default=100_000, help="точек у остальных функций")
    ap.add_argument("--hard", type=int, default=20_000, help="трудных случаев atan2")
    ap.add_argument("--jobs", type=int, default=8)
    ap.add_argument("--limit", type=float, default=1.0)
    ap.add_argument("--only")
    ap.add_argument("--json")
    ap.add_argument("--dir", default=str(ROOT / "target" / "ulp"))
    a = ap.parse_args()
    work = Path(a.dir)
    work.mkdir(parents=True, exist_ok=True)
    build = ["cargo", "build", "--release", "--example", "ulp_eval", "-p", "tay4-core",
             "--message-format=json"]
    log = subprocess.run(build, cwd=ROOT, check=True, capture_output=True, text=True, encoding="utf-8")
    exe = [m["executable"] for m in map(json.loads, log.stdout.splitlines())
           if m.get("executable")][-1]
    report, bad = {}, []
    print("| Функция | Точек | max ULP | Сверх 0,5 | Верно округлено, % | > 1 ULP | Худший аргумент |")
    print("|---|---|---|---|---|---|---|")
    with Pool(a.jobs) as pool:
        for name in [a.only] if a.only else ALL:
            sets = {name: points(name, a.points if name == "atan2" else a.other)}
            if name == "atan2":
                sets["atan2, трудные"] = hard_atan2(np.random.default_rng(7), a.hard)
            if name == "pow":
                sets[WIDE_POW] = pow_near_one(np.random.default_rng(8), a.other // 2, 31, 40)
            for label, x in sets.items():
                fin, fout = work / f"{name}.in", work / f"{name}.out"
                x.astype("<f8").tofile(fin)
                subprocess.run([exe, name, str(fin), str(fout)], check=True)
                y = np.fromfile(fout, "<f8")
                assert len(y) == len(x)
                step = 5000
                jobs = [(name, x[i:i + step], y[i:i + step]) for i in range(0, len(y), step)]
                err = np.concatenate(pool.map(errors, jobs))
                i = int(err.argmax())
                r = {"points": len(err), "max_ulp": float(err[i]),
                     "correct": float((err <= 0.5).mean()), "over_1": int((err > 1).sum()),
                     "worst": [float(v).hex() for v in x[i]]}
                report[label] = r
                print(f"| {label} | {r['points']} | {r['max_ulp']:.6f} | {max(0.0, r['max_ulp'] - 0.5):.1e} | {100 * r['correct']:.3f} | "
                      f"{r['over_1']} | {', '.join(r['worst'])} |", flush=True)
                limit = a.limit
                if label == WIDE_POW:
                    limit = 1 + np.abs(x[:, 1] * np.log(x[:, 0]))
                if (err > limit).any():
                    bad.append(label)
    if a.json:
        Path(a.json).write_text(json.dumps(report, ensure_ascii=False, indent=1), encoding="utf-8")
    if bad:
        print(f"Больше предела: {', '.join(bad)}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
