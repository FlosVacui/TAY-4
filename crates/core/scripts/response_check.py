"""Сверка `tay4_core::response` с mpmath (М-K-082, М-K-083).

Три эталона, все по точным f64 коэффициентам:
- корни того же многочлена в 80 знаков и вычеты по определению — пока полюсы
  дальше 10⁻³ друг от друга. Свою ошибку эталон меряет в t = 0, где ответ известен
  точно, и при нехватке удваивает знаки (tolerances.md, Э-6);
- экспонента сопровождающей матрицы — для кратных, почти кратных и нулевых
  полюсов (`--multiple`): о корнях она не знает;
- неполные дроби в 400 знаков и больше по точным множителям — порядок до 60 (`--high`).
  Здесь отказ CORE-082 — законный ответ: верные цифры double-double кончаются;
- тот же эталон для растущих кривых (`--growing`): интеграторы и полюсы, разнесённые
  на порядки. Мера — наибольшее к этому моменту, и ошибка в её долях не больше 10⁻⁹:
  граница бывает честной и при этом огромной.

Проверяется, что |значение − эталон| не больше заявленной ошибки, сама ошибка не
раздута без причины, отказов (кроме `--high`) нет, а предел есть только у системы без правых и
осевых полюсов.

    cargo build --release -p tay4-core --example response_dump
    python crates/core/scripts/response_check.py target/release/examples/response_dump [--count N] [--seed S] [--multiple | --high | --growing]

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
# Полюсы ближе — эталон по корням не годится
NEAR = 0.999999e-3
# Найденное ночью, проверяется всегда: полюсы в 1,2…2,5·10⁻³ друг от друга, где 80 знаков
# эталону не хватало. Запуск 52482143736 (зерно 1) и три системы 52708408101 (зерно 2)
FOUND = [
    ([0.3293576181150745, -5.582061649144174, 0.24061953445983408, -0.23336831865528057, -16.23831339274484,
      0.3959191822092688, 0.09771083064497421, -3.693876099359411],
     [1.0, 35.51848041050729, 1800.8877190253663, 4058.5797986380385, 3820.9518756421494, 1951.2834850955624,
      588.3704877379807, 105.76187420876234, 10.686268405513147, 0.5017787017839238, 0.004831915064526654]),
    ([-8.398283010707638, -0.2644458821934912],
     [1.0, 65.86020816240998, 1158.940920416001, 11599.117332101436, 65286.97211608528, 159063.43870825542,
      209996.46871090747, 168408.14969758937, 85713.80497081422, 27513.319418061194, 5225.477224181454,
      491.2038489722992, 12.0551217200875]),
    ([1.41509242174523, 0.1409524868151382, 0.3029755316517303, -1.7370963940275297, 17.09986630601205,
      19.03702593976222, -4.387613664899568, 18.818579459209364, -3.394437589320128, -0.23622242891777237,
      -0.940733775549267],
     [1.0, 55.014030915471096, 420.0131992082219, 1592.9233839130534, 3635.852038661039, 5372.063857469597,
      5429.185185385761, 3925.277212371538, 2083.940715731521, 807.0283498916942, 216.12302652550494,
      35.43354183519939, 2.6464870384362515]),
    ([0.6615810789063058, 2.0327102535076933, -0.41027359142433073, -3.5328865814784165, -0.1221026727861747,
      -12.315387358711112, 0.4471995392148948, 2.10994612918817, 6.859188309132785, 8.026859220107221,
      -4.988246025992888, 7.053563939300237, -0.5378038935859926, -25.342908318905746, -1.784688749275411],
     [1.0, 62.0483515872397, 972.6126884092814, 16981.822925760214, 170916.9289567977, 807508.5818696745,
      1881857.9242738027, 2492347.116561674, 2040984.3640013598, 1080397.679301591, 377041.83140441065,
      86506.94341302075, 12447.27763844003, 947.0148036500167, 22.50616909614781, 0.7004335848670188]),
]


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


def high(r):
    """Скопления, пары и интеграторы общего порядка 20…60 — множителями."""
    order, factors = r.randint(20, 60), []
    spread = r.choice([0, 1, 2, 4])
    while sum(len(f) - 1 for f in factors) < order:
        m = r.choice([1, 2, 3, 4, 5, 6, 8, 10, 12])
        a = 10 ** r.uniform(-spread / 2, spread / 2) * r.uniform(.5, 2)
        gap = r.choice([0, 0, 0, 10 ** r.uniform(-16, -1)])
        z = r.choice([-.05, 0, .01, .1, .5, .9])
        pair = r.random() < .5
        for _ in range(m):
            q = 1 + gap * r.uniform(-1, 1)
            factors.append([1.0, 2 * z * a * q, a * a * q] if pair else [1.0, a * q])
    while sum(len(f) - 1 for f in factors) > 60:
        factors.pop()
    return [1.0], factors


def growing(r):
    """Интеграторы, медленные полюсы и быстрые вдали: кривая растёт на много порядков."""
    factors, base = [[1.0, 0.0]] * r.randint(0, 3), 10 ** r.uniform(-8, 2)
    for _ in range(r.randint(1, 4)):
        w, z = base * 10 ** r.uniform(-1, 1), r.choice([0, 1e-4, 1e-2, .3, .9])
        one = [1.0, w] if r.random() < .5 else [1.0, 2 * z * w, w * w]
        factors += [one] * r.choice([1, 1, 1, 2, 3])
    for _ in range(r.randint(0, 2)):
        factors.append([1.0, base * 10 ** r.uniform(2, 8)])
    if sum(len(f) - 1 for f in factors) < 2:
        factors.append([1.0, base])
    size = [abs(f[-1]) ** (1 / (len(f) - 1)) for f in factors if f[-1]]
    low, high = min(size), max(size)
    return factors, [.05 / high * (200 * high / low) ** (k / 40) for k in range(41)]


def fractions(factors, times, digits=400):
    """(h, w) для 1/∏ множителей: разложение на неполные дроби. У близких полюсов и
    малых t дроби уничтожаются почти целиком: если от разрядности осталось меньше
    30 знаков, счёт повторяется с удвоенной."""
    with mp.workdps(digits):
        poles, lost = {}, False
        for f in factors:
            f = [mp.mpf(x) for x in f]
            if len(f) == 2:
                roots = [-f[1]]
            else:
                d = mp.sqrt(mp.mpc(f[1] ** 2 - 4 * f[2]))
                roots = [(-f[1] + d) / 2, (-f[1] - d) / 2]
            for p in map(mp.mpc, roots):
                poles[p] = poles.get(p, 0) + 1

        def parts(poles):
            out = []
            for p, m in poles.items():
                s = [mp.mpc(1)] + [mp.mpc(0)] * (m - 1)
                for q, k in poles.items():
                    if q == p:
                        continue
                    # (s + p − q)^(−k) по степеням s
                    c = [(p - q) ** -k]
                    for i in range(1, m):
                        c.append(c[-1] * -(k + i - 1) / i / (p - q))
                    s = [mp.fsum(s[i] * c[j - i] for i in range(j + 1)) for j in range(m)]
                out.append((p, [s[m - 1 - k] / mp.factorial(k) for k in range(m)]))
            return out

        def at(parts, t):
            terms = [mp.exp(p * t) * mp.polyval(c[::-1], t) for p, c in parts]
            total = mp.fsum(x.real for x in terms)
            size = mp.fsum(mp.fsum(abs(x) * t ** k for k, x in enumerate(c)) * abs(mp.exp(p * t))
                           for p, c in parts)
            nonlocal lost
            lost = lost or abs(total) < size * mp.mpf(10) ** (30 - digits)
            return total

        w = parts(poles)
        h = parts({**poles, mp.mpc(0): poles.get(mp.mpc(0), 0) + 1})
        # в нуле — точный ноль: порядок больше единицы
        out = [(at(h, mp.mpf(t)), at(w, mp.mpf(t))) if t else (mp.mpf(0), mp.mpf(0)) for t in times]
    return fractions(factors, times, 2 * digits) if lost else out


# До какой доли суммы модулей эталон по корням обязан быть верен
OWN = mp.mpf(10) ** -70


def own_error(num, den, dc, terms):
    """Ошибка эталона по корням в долях суммы модулей. В t = 0 ответ известен без корней:
    h(0) = 0, w(0) — отношение старших коэффициентов или ноль. У сближенных полюсов вычеты
    велики и почти уничтожаются, поэтому потеря знаков видна именно здесь."""
    start = mp.mpf(num[0]) / mp.mpf(den[0]) if len(num) == len(den) - 1 else mp.mpf(0)
    h, w = [dc] + [c / p for p, c in terms], [c for _, c in terms]
    return max(abs(mp.fsum(x) - want) / mp.fsum(map(abs, x)) for x, want in ((h, 0), (w, start)))


def reference(num, den, digits=80):
    """Наименьшее относительное расстояние полюсов, Φ(0) и вычеты с ошибкой не больше OWN."""
    with mp.workdps(digits):
        near, dc, terms = by_definition(num, den)
        enough = near <= NEAR or own_error(num, den, dc, terms) <= OWN
    return (near, dc, terms) if enough else reference(num, den, 2 * digits)


def by_definition(num, den):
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
    ap.add_argument("--high", action="store_true")
    ap.add_argument("--growing", action="store_true")
    o = ap.parse_args()
    r = random.Random(o.seed)
    special = o.multiple or o.high or o.growing
    cases = [] if special else [(num, den, [0.0, 0.01, 1.0, 10.0]) for num, den in FOUND]
    for _ in range(o.count):
        num, den = high(r) if o.high else multiple(r) if o.multiple else system(r)
        t = [0.0] + [10 ** r.uniform(-3, 2) for _ in range(5)]
        if o.growing:
            num, (den, t) = [1.0], growing(r)
        cases.append((num, den, t))
    def show(p):
        if isinstance(p[0], list):
            return [0, len(p), *(x for f in p for x in show(f))]
        return [len(p), *p]

    text = "\n".join(" ".join(map(repr, [*show(n), *show(d), *t])) for n, d, t in cases) + "\n"
    run = subprocess.run([str(Path(o.program).resolve())], input=text, capture_output=True, text=True, check=True)
    bad, count, worst, loose, wide, refused = 0, 0, 0.0, 0.0, 0, {}
    for (num, den, times), line in zip(cases, run.stdout.splitlines()):
        x = json.loads(line)
        if "error" in x:
            refused[x["error"]] = refused.get(x["error"], 0) + 1
            if o.high and x["error"].startswith("CORE-082"):
                continue
            bad += 1
            print("ОТКАЗ", x["error"], num, den)
            continue
        near, dc, terms = (mp.mpf(0), None, []) if special else reference(num, den)
        by_roots = near > NEAR
        if by_roots:
            # у самой оси программа вправе не обещать предела, но не наоборот
            left = max(p.real / abs(p) for p, _ in terms)
            if x["settles"] and left >= 0 or not x["settles"] and left < -1e-9:
                bad += 1
                print("ПРЕДЕЛ", den)
        else:
            exact = fractions(den, times) if o.high or o.growing else exponential(num, den, times)
        top = [mp.mpf(0)] * 2
        for i, (t, node) in enumerate(zip(times, x["nodes"])):
            if node is None:
                # верные цифры у растущей кривой есть всегда
                if o.growing:
                    bad += 1
                    print("НЕТ ЧИСЛА", t, den)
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
            for k, (want, (value, error), s) in enumerate(zip((h, w), node, size)):
                far = abs(mp.mpf(value) - want)
                top[k] = max(top[k], abs(want))
                if o.growing and far > 1e-9 * top[k]:
                    bad += 1
                    print("НЕВЕРНО", t, value, mp.nstr(want, 20), den)
                # своя ошибка эталона: у корней её проверяет own_error
                far = mp.mpf(0) if far < OWN * s else far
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
