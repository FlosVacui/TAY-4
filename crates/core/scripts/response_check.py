"""Сверка `tay4_core::response` с mpmath (М-K-082, М-K-083).

Эталон: корни того же многочлена (точные f64) в 80 знаков, вычеты по
определению. Проверяется, что |значение − эталон| не больше заявленной ошибки,
сама ошибка не раздута без причины, отказы — по правилу М-K-083, а предел есть
только у системы без правых и осевых полюсов.

    cargo build --release -p tay4-core --example response_dump
    python crates/core/scripts/response_check.py target/release/examples/response_dump [--count N] [--seed S]

Код 0 — расхождений нет.
"""
import argparse
import json
import random
import subprocess
import sys
from pathlib import Path

import mpmath as mp

mp.mp.dps = 80


def product(factors):
    out = [1.0]
    for f in factors:
        out = [sum(out[i] * f[k - i] for i in range(len(out)) if 0 <= k - i < len(f))
               for k in range(len(out) + len(f) - 1)]
    return out


def system(r):
    den, base = [], 10 ** r.uniform(-1, 1)
    for _ in range(r.randint(1, r.choice([3, 6, 12]))):
        a, z = 10 ** r.uniform(-2, 2), r.random()
        if z < .45:
            den.append([1.0, a])
        elif z < .55:
            # рядом с порогом близости 10⁻³
            den.append([1.0, base * (1 + r.uniform(0, 6e-3))])
        elif z < .6:
            den.append([1.0, -a / 50])
        elif z < .65:
            den.append([1.0, 0.0, a * a])
        else:
            den.append([1.0, 2 * a * r.uniform(.005, .999), a * a])
    if r.random() < .03:
        den.append([1.0, 0.0])
    den = product(den)
    n = r.randint(1, len(den) - 1)
    num = [r.uniform(-3, 3) * 10 ** r.uniform(-1, 1) for _ in range(n)]
    return num, den


def reference(num, den):
    """Корни и вычеты; None — отказ по М-K-083."""
    n, d = [mp.mpf(x) for x in num], [mp.mpf(x) for x in den]
    if d[-1] == 0:
        return "CORE-081"
    roots = mp.polyroots(d, maxsteps=400, extraprec=600)
    near = min([abs(a - b) / max(abs(a), abs(b)) for i, a in enumerate(roots) for b in roots[:i]] + [mp.mpf(1)])
    slope = [c * (len(d) - 1 - i) for i, c in enumerate(d[:-1])]
    terms = [(p, mp.polyval(n, p) / mp.polyval(slope, p)) for p in roots]
    return near, n[-1] / d[-1], terms


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("program")
    ap.add_argument("--count", type=int, default=300)
    ap.add_argument("--seed", type=int, default=1)
    o = ap.parse_args()
    r = random.Random(o.seed)
    cases = []
    for _ in range(o.count):
        num, den = system(r)
        t = [0.0] + [10 ** r.uniform(-3, 2) for _ in range(5)]
        cases.append((num, den, t))
    text = "\n".join(" ".join(map(repr, [len(n), *n, len(d), *d, *t])) for n, d, t in cases) + "\n"
    run = subprocess.run([str(Path(o.program).resolve())], input=text, capture_output=True, text=True, check=True)
    bad, count, worst, loose, refused = 0, 0, 0.0, 0.0, {}
    for (num, den, times), line in zip(cases, run.stdout.splitlines()):
        x, ref = json.loads(line), reference(num, den)
        if "error" in x:
            refused[x["error"]] = refused.get(x["error"], 0) + 1
            good = ref == x["error"] if isinstance(ref, str) else x["error"] == "CORE-082" and ref[0] < 1.000001e-3
            if not good:
                bad += 1
                print("ОТКАЗ", x["error"], ref if isinstance(ref, str) else mp.nstr(ref[0], 8), num, den)
            continue
        if isinstance(ref, str) or ref[0] < 0.999999e-3:
            bad += 1
            print("НЕТ ОТКАЗА", num, den)
            continue
        _, dc, terms = ref
        # у самой оси программа вправе не обещать предела, но не наоборот
        left = max(p.real / abs(p) for p, _ in terms)
        if x["settles"] and left >= 0 or not x["settles"] and left < -1e-9:
            bad += 1
            print("ПРЕДЕЛ", den)
        for t, node in zip(times, x["nodes"]):
            if node is None:
                continue
            e = [mp.exp(p * mp.mpf(t)) for p, _ in terms]
            h = (dc + mp.fsum(c / p * k for (p, c), k in zip(terms, e))).real
            w = mp.fsum(c * k for (p, c), k in zip(terms, e)).real
            size = [abs(dc) + mp.fsum(abs(c / p * k) for (p, c), k in zip(terms, e)),
                    mp.fsum(abs(c * k) for (p, c), k in zip(terms, e))]
            for want, (value, error), s in zip((h, w), node, size):
                far = abs(mp.mpf(value) - want)
                ratio = float(far / error) if error else (0.0 if far == 0 else 9e9)
                worst, count = max(worst, ratio), count + 1
                if s > 1e-290:
                    loose = max(loose, float(error / (s * 2.0**-53)))
                if ratio > 1:
                    bad += 1
                    print("ОШИБКА", t, value, mp.nstr(want, 20), error, num, den)
    print(f"систем {len(cases)}, чисел {count}, отношение к границе {worst:.3f}, "
          f"граница / (u·Σ|слагаемых|) до {loose:.1f}, отказы {refused}, расхождений {bad}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
