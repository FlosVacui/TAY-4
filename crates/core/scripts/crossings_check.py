"""Пересечения мнимой оси (М-K-022) против точного ответа.

    cargo build --release --example roots
    python crates/core/scripts/crossings_check.py

Корень P + K·Q лежит на оси в точках, где Im(P(jω)·conj Q(jω)) = 0; это многочлен от ω²
с точными дробями. K = −P(jω)/Q(jω). Число правых корней между соседними K постоянно и
считается по корням в середине промежутка.

Три сетки: М-K-020 (402 значения), шаг 1 от 0 до 12, шесть редких узлов. Проверки:
- ложных событий нет: каждое отвечает точному K с ω и направлением, подпись верна;
- потерянные пересечения законны, только если они встречные: вместе они не меняют числа
  правых корней в промежутке между узлами. Остальные обязаны быть найдены или названы
  неопределёнными.
Код 1 — есть нарушение.
"""
import argparse
import random
import struct
import subprocess
import sys
from collections import Counter
from fractions import Fraction as F
from pathlib import Path

import numpy as np
from mpmath import mp

ROOT = Path(__file__).resolve().parents[3]
mp.dps = 60


def bits(v):
    return ",".join(struct.pack(">d", x).hex() for x in v)


def number(w):
    return struct.unpack(">d", bytes.fromhex(w))[0]


def mul(a, b):
    r = [F(0)] * (len(a) + len(b) - 1)
    for i, x in enumerate(a):
        for j, y in enumerate(b):
            r[i + j] += x * y
    return r


def on_axis(c):
    """Re и Im многочлена в jω — многочлены от ω (по убыванию)."""
    n = len(c) - 1
    re, im = [F(0)] * (n + 1), [F(0)] * (n + 1)
    for i, x in enumerate(c):
        k = (n - i) % 4
        (im if k % 2 else re)[i] = F(x) * (1 if k < 2 else -1)
    return re, im


def exact(p, q):
    """[(K, ω)] — все положения корней на оси, ω ≥ 0."""
    (pr, pi), (qr, qi) = on_axis(p), on_axis(q)
    h = [a - b for a, b in zip(mul(pi, qr), mul(pr, qi))]
    n = len(h) - 1
    # нечётный многочлен: ω·h(ω²)
    even = [mp.mpf(x.numerator) / x.denominator for i, x in enumerate(h) if (n - i) % 2]
    while even and even[0] == 0:
        even.pop(0)
    roots = mp.polyroots(even, maxsteps=500, extraprec=400) if len(even) > 1 else []
    omega = [mp.sqrt(mp.re(v)) for v in roots if mp.re(v) > 0 and abs(mp.im(v)) < 1e-30 * abs(v)]
    out = []
    for w in [mp.mpf(0), *omega]:
        z = mp.mpc(0, w)
        den = mp.polyval([mp.mpf(x) for x in q], z)
        if abs(den) > 1e-30:
            out.append((-mp.re(mp.polyval([mp.mpf(x) for x in p], z) / den), w))
    return sorted(out)


def right_count(p, q, k):
    c = np.array(p, float)
    c[len(p) - len(q):] += float(k) * np.array(q, float)
    return sum(z.real > 0 for z in np.roots(c))


def systems(rnd, count):
    for _ in range(count):
        p = np.array([1.0])
        for _ in range(rnd.randint(2, 6)):
            f = [1, rnd.uniform(-1, 4)] if rnd.random() < 0.6 else [1, rnd.uniform(-0.3, 2), rnd.uniform(0.1, 9)]
            p = np.polymul(p, f)
        q = np.array([rnd.choice([1, 1, -1]) * 10 ** rnd.uniform(-1, 1)])
        for _ in range(rnd.randint(0, min(3, len(p) - 2))):
            q = np.polymul(q, [1, rnd.uniform(-1, 4)])
        yield [float(x) for x in p], [float(x) for x in q]


GRIDS = {
    "М-K-020": sorted([0.0, 1.0] + [10 ** (-3 + 6 * j / 399) for j in range(400)]),
    "шаг 1": [float(k) for k in range(13)],
    "редкие узлы": [0.0, 5.0, 10.0, 50.0, 100.0, 1000.0],
}


def check(p, q, grid, line, stat, bad):
    events, unresolved = [], []
    for w in line.split(" ") if line else []:
        if w.startswith("?:"):
            unresolved.append(tuple(map(int, w[2:].split(","))))
        else:
            *v, d, before, after, stable = w.split(",")
            events.append((*map(number, v), d, int(before), int(after), stable == "1"))
    truth = [(k, w) for k, w in exact(p, q) if grid[0] < k < grid[-1]]
    stat["точных"] += len(truth)
    stat["неопределённых"] += len(unresolved)
    # число правых корней по обе стороны каждого точного K
    ks = [mp.mpf(grid[0]), *[k for k, _ in truth], mp.mpf(grid[-1])]
    sides = [right_count(p, q, (a + b) / 2) for a, b in zip(ks, ks[1:])]
    left = list(range(len(truth)))
    for e in events:
        k, re, im, _, d, before, after, stable = e
        if d == "Touch":
            stat["касаний"] += 1
            continue
        stat["событий"] += 1
        near = [i for i, (x, w) in enumerate(truth)
                if abs(x - k) <= 1e-9 * max(1, abs(x)) and abs(abs(im) - w) <= 1e-6 * (1 + w)]
        ok = bool(near) and abs(re) <= 1e-9 * (1 + abs(im))
        if ok:
            i = near[0]
            step = 1 if truth[i][1] == 0 else 2
            ok = (before, after) == (sides[i], sides[i + 1])
            ok &= after - before == (step if d == "Right" else -step)
            ok &= stable == (after == 0 and before > 0)
            left = [j for j in left if j != i]
        if not ok:
            stat["ложных"] += 1
            bad.append(("ложное", p, q, e, [(float(a), float(b)) for a, b in truth]))
    for i in left:
        k = truth[i][0]
        a = max(j for j, x in enumerate(grid) if x <= k)
        # все потерянные в этом промежутке вместе числа правых корней не меняют
        lost = [j for j in left if grid[a] < truth[j][0] < grid[a + 1]]
        paired = sum(sides[j + 1] - sides[j] for j in lost) == 0
        named = any(x <= a and a + 1 <= y for x, y in unresolved)
        touch = sides[i] == sides[i + 1]
        kind = ("касание между узлами" if touch else "встречная пара" if paired
                else "названо неопределённым" if named else "потеряно")
        stat[kind] += 1
        if kind == "потеряно":
            bad.append((kind, p, q, float(k), float(truth[i][1])))


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", default=str(ROOT / "target/release/examples/roots"))
    ap.add_argument("--count", type=int, default=1500)
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()
    names, jobs = list(GRIDS), []
    for i, (p, q) in enumerate(systems(random.Random(args.seed), args.count)):
        jobs.append((p, q, names[i % 3]))
    text = "\n".join(f"locus {bits(p)} {bits(q)} {bits(GRIDS[g])}" for p, q, g in jobs)
    out = subprocess.run([args.exe], input=text + "\n", capture_output=True, encoding="utf-8",
                         check=True).stdout.splitlines()
    assert len(out) == len(jobs)
    stat, bad = {n: Counter() for n in names}, []
    for (p, q, g), line in zip(jobs, out):
        check(p, q, GRIDS[g], line, stat[g], bad)
    keys = ["точных", "событий", "ложных", "потеряно", "встречная пара", "касание между узлами",
            "названо неопределённым", "касаний", "неопределённых"]
    print("| Сетка | " + " | ".join(keys) + " |\n|" + "---|" * (len(keys) + 1))
    for n in names:
        print(f"| {n} | " + " | ".join(str(stat[n][k]) for k in keys) + " |")
    for b in bad[:20]:
        print("НАРУШЕНИЕ:", *b)
    print(f"Нарушений: {len(bad)}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
