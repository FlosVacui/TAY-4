"""Сверка `tay4_core::response` с mpmath (М-K-082, М-K-083).

Два эталона, оба по точным f64 коэффициентам:
- корни того же многочлена в 80 знаков и вычеты по определению — пока полюсы
  дальше 10⁻³ друг от друга;
- экспонента сопровождающей матрицы — для кратных, почти кратных и нулевых
  полюсов (`--multiple`): о корнях она не знает.

Проверяется, что |значение − эталон| не больше заявленной ошибки, сама ошибка не
раздута без причины, отказов нет, а предел есть только у системы без правых и
осевых полюсов.

    cargo build --release -p tay4-core --example response_dump
    python crates/core/scripts/response_check.py target/release/examples/response_dump [--count N] [--seed S] [--multiple]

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


def multiple(r):
    """Кратные, почти кратные полюсы и интеграторы, сокращения с числителем."""
    factors, num = [], [1.0]
    for _ in range(r.randint(1, 3)):
        m = r.choice([2, 2, 3, 3, 4, 5, 6])
        # короткие двоичные числа: произведение точное, полюс кратный точно
        a = r.choice([r.randint(1, 24) / 8, 10 ** r.uniform(-1, 1)])
        if r.random() < .6:
            one = [1.0, a]
        else:
            one = [1.0, r.choice([0, 1, 2, 4]) / 8, a]
        gap = r.choice([0, 0, 10 ** r.uniform(-14, -1)])
        factors += [[*one[:-1], one[-1] * (1 + gap * k)] for k in range(m)]
        if r.random() < .3:
            num = product([num] + [one] * r.randint(1, m - 1))
    if r.random() < .3:
        factors += [[1.0, 0.0]] * r.randint(1, 3)
    if r.random() < .3:
        factors.append([1.0, 10 ** r.uniform(-1, 1)])
    den = product(factors)
    if r.random() < .3 and len(num) < len(den) - 1:
        num = product([num, [r.uniform(-2, 2), 1.0]])
    return [x * r.uniform(.5, 2) for x in num] if r.random() < .5 else num, den


def exponential(num, den, times):
    """(h, w) по экспоненте сопровождающей матрицы; время в масштабе полюсов."""
    n = len(den) - 1
    d = [mp.mpf(x) / mp.mpf(den[0]) for x in den]
    b = [mp.mpf(0)] * (n - len(num)) + [mp.mpf(x) / mp.mpf(den[0]) for x in num]
    size = max([abs(x) ** (mp.mpf(1) / i) for i, x in enumerate(d) if i and x] + [mp.mpf(0)]) or mp.mpf(1)
    # состояния ξ, ξ′/s, …; последняя строка — уравнение; ещё одно — ∫ выхода
    a = mp.zeros(n + 1)
    for i in range(n - 1):
        a[i, i + 1] = 1
    for i in range(n):
        a[n - 1, i] = -d[n - i] / size ** (n - i)
    out = [b[n - 1 - i] * size ** (i + 1 - n) for i in range(n)]
    for i in range(n):
        a[n, i] = out[i]
    answer = []
    for t in times:
        x = mp.mpf(t) * size
        # |A| ≤ n: делений вдвое столько, чтобы ряд сходился быстро
        halves = max(0, int(mp.ceil(mp.log(x * (n + 1) + 1, 2))) + 2) if x else 0
        e = term = mp.eye(n + 1)
        # выход появляется только с члена порядка n: обрывать раньше нельзя, иначе
        # малые значения (t → 0) верны лишь абсолютно, а не относительно
        for k in range(1, 400):
            term = term * a * (x / mp.mpf(2) ** halves / k)
            e = e + term
            if k > 3 * n + 60 and mp.mnorm(term, 1) < mp.mpf(10) ** -mp.mp.dps:
                break
        for _ in range(halves):
            e = e * e
        state = [e[i, n - 1] for i in range(n + 1)]
        answer.append((state[n] / size, mp.fsum(out[i] * state[i] for i in range(n))))
    return answer


def reference(num, den):
    """Наименьшее относительное расстояние полюсов, Φ(0) и вычеты."""
    n, d = [mp.mpf(x) for x in num], [mp.mpf(x) for x in den]
    if d[-1] == 0:
        return mp.mpf(0), None, []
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
    ap.add_argument("--multiple", action="store_true")
    o = ap.parse_args()
    r = random.Random(o.seed)
    cases = []
    for _ in range(o.count):
        num, den = multiple(r) if o.multiple else system(r)
        t = [0.0] + [10 ** r.uniform(-3, 2) for _ in range(5)]
        cases.append((num, den, t))
    text = "\n".join(" ".join(map(repr, [len(n), *n, len(d), *d, *t])) for n, d, t in cases) + "\n"
    run = subprocess.run([str(Path(o.program).resolve())], input=text, capture_output=True, text=True, check=True)
    bad, count, worst, loose, wide, refused = 0, 0, 0.0, 0.0, 0, {}
    for (num, den, times), line in zip(cases, run.stdout.splitlines()):
        x = json.loads(line)
        if "error" in x:
            refused[x["error"]] = refused.get(x["error"], 0) + 1
            bad += 1
            print("ОТКАЗ", x["error"], num, den)
            continue
        near, dc, terms = (mp.mpf(0), None, []) if o.multiple else reference(num, den)
        by_roots = near > 0.999999e-3
        if by_roots:
            # у самой оси программа вправе не обещать предела, но не наоборот
            left = max(p.real / abs(p) for p, _ in terms)
            if x["settles"] and left >= 0 or not x["settles"] and left < -1e-9:
                bad += 1
                print("ПРЕДЕЛ", den)
        else:
            exact = exponential(num, den, times)
        for i, (t, node) in enumerate(zip(times, x["nodes"])):
            if node is None:
                continue
            if by_roots:
                e = [mp.exp(p * mp.mpf(t)) for p, _ in terms]
                h = (dc + mp.fsum(c / p * k for (p, c), k in zip(terms, e))).real
                w = mp.fsum(c * k for (p, c), k in zip(terms, e)).real
                size = [abs(dc) + mp.fsum(abs(c / p * k) for (p, c), k in zip(terms, e)),
                        mp.fsum(abs(c * k) for (p, c), k in zip(terms, e))]
            else:
                h, w = exact[i]
                # раздута ли граница, видно по самому значению
                size = [abs(h), abs(w)]
            for want, (value, error), s in zip((h, w), node, size):
                far = abs(mp.mpf(value) - want)
                # у самого эталона 80 знаков от суммы модулей
                far = mp.mpf(0) if far < mp.mpf(10) ** -70 * s else far
                ratio = float(far / error) if error else (0.0 if far == 0 else 9e9)
                worst, count = max(worst, ratio), count + 1
                if s > 1e-290:
                    spread = float(error / (s * 2.0**-53))
                    loose = max(loose, spread)
                    wide += spread > 1e4
                if ratio > 1:
                    bad += 1
                    print("ОШИБКА", t, value, mp.nstr(want, 20), error, num, den)
    print(f"систем {len(cases)}, чисел {count}, отношение к границе {worst:.3f}, "
          f"граница / (u·размер) до {loose:.1e}, больше 10⁴ у {wide}, отказы {refused}, расхождений {bad}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
