"""Сверка `tay4_core::harmonic` с независимым счётом (М-K-040…М-K-043).

Эталон не пользуется ни формулами N(a) ядра, ни его поиском:

* закон N(x) написан здесь по f_process.md (М-F-008, М-F-009); N(a) — точный
  интеграл по прямолинейным кускам отклика на a·sin θ, которые находит
  моделирование закона с памятью;
* решения W(jω)·N(a) = −1 ищутся пересечением ломаных −1/W(jω) и N(a) на густой
  сетке (десятки тысяч частот, тысячи амплитуд), затем уточняются в mpmath;
* каждое решение ядра подставляется в уравнение: расстояние до корня mpmath не
  больше заявленной ошибки; каждое решение сетки обязано быть у ядра или
  лежать в неразобранной области;
* «касания»: усиление подогнано так, что две амплитуды почти сливаются
  (расстояние до касания 10⁻²…10⁻¹⁴) или решения только что исчезли;
* `--oracle` — оракул 1.5: `harmonic` (решения и устойчивость Δ_{n−1} по обе
  стороны) у реле с зоной и с гистерезисом, `relay_process` — сам процесс у
  систем UC-07: расхождение с ним и есть ошибка метода первой гармоники.

    cargo build --release -p tay4-core --example harmonic_dump
    python crates/core/scripts/harmonic_check.py target/release/examples/harmonic_dump [--count N] [--seed S] [--touch | --oracle]

Код 0 — потерь и выдуманных решений нет.
"""
import argparse
import json
import math
import random
import subprocess
import sys
from pathlib import Path

import mpmath as mp
import numpy as np

BAND, ETA = 1e-4, 1e-10


# ------------------------------------------------------------------ закон N(x)

class Law:
    """Закон с памятью, шаг за шагом: (выход, прежний |x|, была ли внешняя)."""

    def __init__(self, kind, p):
        self.kind, self.p = kind, list(p) + [0.0] * (20 - len(p))
        self.slope = math.tan(math.radians(self.p[3])) if kind == 2 else 0.0
        self.relay = kind in (3, 4, 5, 6) or (kind == 2 and self.p[2] <= self.p[1] + ETA)

    def start(self):
        y = self.p[0] if self.relay else self.p[2] if self.kind == 11 else 0.0
        return y, 0.0, False

    def step(self, x, m):
        y = self.value(x, m)
        r, a = abs(x), self.p[1]
        return y, (y, r, r > a + BAND or (m[2] and r >= a - BAND))

    def value(self, x, m):
        k, (c, a, b), r = self.kind, self.p[:3], abs(x)
        s = 0.0 if r < ETA else math.copysign(1.0, x)
        big = abs(c)
        held = big * s if abs(m[0]) > ETA and a > ETA else m[0]
        if k == 2 and not self.relay:
            if r < a:
                return 0.0
            return big * (x - a * s) / (b - a) if r <= b else s * (big + (r - b) * self.slope)
        if k == 2:
            if r > a + BAND:
                return s * (big + (r - a) * self.slope)
            return 0.0 if r < a - BAND else held
        if k == 3:
            return big * s if r > a + BAND else m[0]
        if k == 4:
            if r > a + BAND:
                return big * s
            return -m[0] if r < a - BAND and m[2] else m[0]
        if k in (5, 6):
            if r > b + BAND:
                return big * s
            if r < a - BAND:
                return 0.0
            if k == 6 and m[1] < a - BAND:
                return big * s
            if k == 6 and m[1] > b + BAND:
                return 0.0
            return held
        if k == 8:
            return max(-a, min(a, c * x))
        if k == 9:
            return c * (x - a) if x > a else c * (x + a) if x < -a else 0.0
        if k == 10:
            return math.copysign(math.floor(r / c + 0.5) * c, x)
        if k == 11:
            z = m[0] / c
            return c * (x + a) if z > x + a else c * (x - a) if z < x - a else m[0]
        if k == 12:
            q = self.table()
            if x <= q[0][0]:
                return q[0][1]
            for (x0, y0), (x1, y1) in zip(q, q[1:]):
                if x < x1:
                    return y0 + (y1 - y0) * (x - x0) / (x1 - x0)
            return q[-1][1]
        raise ValueError(k)

    def table(self):
        q = [(self.p[0], self.p[1])]
        for i in range(1, 10):
            if self.p[2 * i] <= q[-1][0]:
                break
            q.append((self.p[2 * i], self.p[2 * i + 1]))
        return q

    def levels(self, a):
        k, p = self.kind, self.p
        if k == 2 and not self.relay:
            v = [p[1], p[2]]
        elif self.relay:
            v = [(p[2] if k in (5, 6) else p[1]) + BAND, p[1] - BAND]
        elif k == 8:
            v = [p[1] / abs(p[0])]
        elif k == 9:
            v = [p[1]]
        elif k == 10:
            v = [(n + 0.5) * p[0] for n in range(int(a / p[0] + 1))]
        elif k == 11:
            v = [abs(a - 2 * p[1])]
        elif k == 12:
            v = [abs(x) for x, _ in self.table()]
        else:
            v = []
        return [x for x in v if 0 < x < a]


def segments(law, a):
    """Куски периода после прогрева: (номера границ, выход y = v + k·x)."""
    v = law.levels(a)
    cuts = [(0.0, None)]
    for x in v:
        t = math.asin(min(1.0, x / a))
        cuts += [(t, (0, x)), (math.pi - t, (1, x)), (math.pi + t, (2, x)), (2 * math.pi - t, (3, x))]
    # смена направления: у памяти это граница куска
    cuts += [(math.pi / 2, None), (3 * math.pi / 2, None), (math.pi, None), (2 * math.pi, None)]
    cuts.sort(key=lambda c: c[0])
    m = law.start()
    out = []
    for turn in range(2):
        for (t0, c0), (t1, c1) in zip(cuts, cuts[1:]):
            w = t1 - t0
            if w <= 0:
                continue
            ys = []
            # несколько шагов внутри: память обновляется, как у процесса
            for f in (1e-6, 0.3, 0.7, 1 - 1e-6):
                x = a * math.sin(t0 + f * w)
                y, m = law.step(x, m)
                ys.append((x, y))
            if turn:
                (x0, y0), (x1, y1) = ys[1], ys[2]
                k = (y1 - y0) / (x1 - x0) if abs(x1 - x0) > 1e-300 else 0.0
                out.append(((t0, c0), (t1, c1), x0, y0, k))
    return out


def gain(law, a, mpf=False):
    """N(a) точным интегралом кусков; mpf — в рабочей точности mpmath."""
    if law.kind == 7:
        p = law.p
        if mpf:
            return mp.mpc(p[0] + mp.mpf(3) / 4 * p[2] * a**2 + mp.mpf(5) / 8 * p[4] * a**4)
        return complex(p[0] + 0.75 * p[2] * a * a + 0.625 * p[4] * a**4)
    f = mp if mpf else math

    def angle(c):
        t, x = c
        if x is None:
            return round(2 * t / math.pi) * f.pi / 2
        q, x = x
        if law.kind == 11:
            x = abs(a - 2 * f.mpf(law.p[1])) if mpf else x
        elif law.kind == 8 and mpf:
            x = f.mpf(law.p[1]) / abs(f.mpf(law.p[0]))
        t = f.asin(f.mpf(x) / a) if mpf else math.asin(min(1.0, x / a))
        return [t, f.pi - t, f.pi + t, 2 * f.pi - t][q]
    b1 = a1 = 0
    for c0, c1, x0, y0, k in segments(law, float(a)):
        t0, t1 = angle(c0), angle(c1)
        if mpf:
            k, v = exact_line(law, x0, y0, k, a)
        else:
            v = y0 - k * x0
        s0, s1, k0, k1 = f.sin(t0), f.sin(t1), f.cos(t0), f.cos(t1)
        b1 += v * (k0 - k1) + k * a * ((t1 - t0) - (s1 * k1 - s0 * k0)) / 2
        a1 += v * (s1 - s0) + k * a * (s1 * s1 - s0 * s0) / 2
    z = (b1 + 1j * a1) / f.pi / a if not mpf else mp.mpc(b1, a1) / mp.pi / a
    return z


def exact_line(law, x0, y0, k, a):
    """Наклон и свободный член куска в точных числах закона."""
    p = [mp.mpf(x) for x in law.p]
    kind = law.kind
    if kind == 8 and abs(k) > 0:
        return p[0], mp.mpf(0)
    if kind == 9 and abs(y0) > 0:
        return p[0], -p[0] * p[1] * (1 if x0 > 0 else -1)
    if kind == 11:
        # уровень удержания — от вершины; на ходу x ∓ a_N
        top = p[0] * (a - p[1])
        if abs(k) < abs(law.p[0]) / 2:
            return mp.mpf(0), top if y0 * law.p[0] > 0 else -top
        side = -1 if (y0 / law.p[0]) < x0 else 1
        return p[0], side * p[0] * p[1]
    if kind == 12 and k != 0:
        q = law.table()
        for (xa, ya), (xb, yb) in zip(q, q[1:]):
            if xa <= x0 <= xb:
                s = (mp.mpf(yb) - mp.mpf(ya)) / (mp.mpf(xb) - mp.mpf(xa))
                return s, mp.mpf(ya) - s * mp.mpf(xa)
    if kind == 2 and k != 0:
        side = 1 if x0 > 0 else -1
        if law.relay or abs(x0) > law.p[2]:
            s = mp.tan(mp.pi * p[3] / 180)
            edge = p[1] if law.relay else p[2]
            return s, side * (abs(p[0]) - s * edge)
        s = abs(p[0]) / (p[2] - p[1])
        return s, -side * s * p[1]
    if k == 0:
        return mp.mpf(0), mp.mpf(y0)
    raise ValueError((kind, x0, y0, k))


# --------------------------------------------------------------- линейная часть

def side_np(terms, w):
    p = 1j * w
    return sum(np.prod([np.polyval(c, p) for c in fs], axis=0) * np.exp(-p * tau)
               for tau, fs in terms)


def side_mp(terms, w):
    p = mp.mpc(0, w)
    return mp.fsum(mp.fprod(mp.polyval([mp.mpf(x) for x in c], p) for c in fs)
                   * mp.exp(-p * mp.mpf(tau)) for tau, fs in terms)


class System:
    def __init__(self, kind, p, num, den, up_to=1000.0):
        self.law, self.num, self.den, self.up_to = Law(kind, p), num, den, up_to
        self.kind, self.p = kind, p

    def line(self):
        def side(terms):
            o = [str(len(terms))]
            for tau, fs in terms:
                o += [repr(float(tau)), str(len(fs))]
                for c in fs:
                    o += [str(len(c))] + [repr(float(x)) for x in c]
            return o
        head = [str(self.kind), str(len(self.p))] + [repr(float(x)) for x in self.p]
        return " ".join(head + [repr(self.up_to)] + side(self.num) + side(self.den))

    def wanted(self, w):
        """−1/W(jω): какой N нужен на частоте ω."""
        with np.errstate(all="ignore"):
            return -side_np(self.den, w) / side_np(self.num, w)

    def scale(self):
        k, p = self.kind, self.p
        s = p[1] if k in (3, 4, 9, 11) else None
        if k in (2, 5, 6):
            s = max(p[1:3])
        if k == 8:
            s = p[1] / p[0]
        if k == 10:
            s = p[0]
        if k == 12:
            s = max(abs(x) for x, _ in self.law.table())
        return s if s and s > 1e-9 else 1.0

    def grids(self, n_a, n_w):
        s = self.scale()
        a = s * np.logspace(-4 if self.kind in (2, 3, 4, 5, 6, 7) else -2, 5, n_a)
        extra = []
        for v in self.law.levels(1e9) if self.kind != 10 else self.law.levels(40 * s):
            extra.append(v * (1 + np.logspace(-12, 0, 160)))
        a = np.unique(np.concatenate([a] + extra))
        if self.kind == 10:
            a = a[a < 60 * s]
        w = np.logspace(-7, math.log10(self.up_to), n_w)
        tau = max([t for t, _ in self.num + self.den])
        if tau > 0:
            step = 0.02 / tau
            if self.up_to / step < 3e6:
                w = np.unique(np.concatenate([w, np.arange(step, self.up_to, step)]))
        return a, w

    def reference(self, n_a=1500, n_w=30000):
        """Пересечения ломаных N(a) и −1/W(jω): список (a, ω)."""
        a, w = self.grids(n_a, n_w)
        n = np.array([gain(self.law, x) for x in a])
        q = self.wanted(w)
        ok = np.abs(n) > 1e-12
        found = []
        # отрезки кривой N, у которых оба конца определены
        i = np.flatnonzero(ok[:-1] & ok[1:])
        if len(i) == 0:
            return found
        p0, p1 = n[i], n[i + 1]
        box = [p0.real.min(), p0.real.max(), p0.imag.min(), p0.imag.max()]
        box = [min(box[0], p1.real.min()), max(box[1], p1.real.max()),
               min(box[2], p1.imag.min()), max(box[3], p1.imag.max())]
        lo_r, hi_r = np.minimum(q[:-1].real, q[1:].real), np.maximum(q[:-1].real, q[1:].real)
        lo_i, hi_i = np.minimum(q[:-1].imag, q[1:].imag), np.maximum(q[:-1].imag, q[1:].imag)
        near = (hi_r >= box[0]) & (lo_r <= box[1]) & (hi_i >= box[2]) & (lo_i <= box[3])
        near &= np.isfinite(q[:-1]) & np.isfinite(q[1:])
        sr0, sr1 = np.minimum(p0.real, p1.real), np.maximum(p0.real, p1.real)
        si0, si1 = np.minimum(p0.imag, p1.imag), np.maximum(p0.imag, p1.imag)
        for k in np.flatnonzero(near):
            hit = (sr1 >= lo_r[k]) & (sr0 <= hi_r[k]) & (si1 >= lo_i[k]) & (si0 <= hi_i[k])
            j = np.flatnonzero(hit)
            if len(j) == 0:
                continue
            d1, d2 = p1[j] - p0[j], q[k + 1] - q[k]
            c = q[k] - p0[j]
            det = d1.real * -d2.imag + d1.imag * d2.real
            with np.errstate(all="ignore"):
                t = (c.real * -d2.imag + c.imag * d2.real) / det
                u = (d1.real * c.imag - d1.imag * c.real) / det
            good = (t >= -1e-9) & (t <= 1 + 1e-9) & (u >= -1e-9) & (u <= 1 + 1e-9)
            for m in np.flatnonzero(good):
                e = i[j[m]]
                found.append((a[e] + t[m] * (a[e + 1] - a[e]), w[k] + u[m] * (w[k + 1] - w[k])))
        return found

    def refine(self, a, w, digits=34):
        """Корень mpmath рядом с (a, ω) или None."""
        with mp.workdps(digits):
            def f(x, y):
                z = side_mp(self.den, y) + gain(self.law, x, True) * side_mp(self.num, y)
                z /= abs(side_mp(self.den, y)) + abs(z)
                return [z.real, z.imag]
            try:
                r = mp.findroot(f, (mp.mpf(a), mp.mpf(w)), tol=mp.mpf(10) ** (-digits + 6), maxsteps=30)
            except (ValueError, ZeroDivisionError, TypeError):
                return None
            return +r[0], +r[1]


# -------------------------------------------------------------------- генератор

def random_system(r, kinds=(2, 2, 3, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)):
    k = r.choice(kinds)
    c, a = round(r.uniform(.2, 3), 2), round(r.uniform(0, 2), 2)
    b = round(a + r.choice([0, 0, r.uniform(0, 2)]), 2)
    if k == 2:
        p = [c, a, b, r.choice([0, 0, round(r.uniform(1, 60), 1)])]
        if a == 0 and b == 0:
            p[3] = 0
    elif k in (3, 4):
        p = [c, r.choice([0, a])]
    elif k in (5, 6):
        p = [c, a, b]
    elif k == 7:
        p = [round(r.uniform(-2, 2), 2) if r.random() < .7 else 0 for _ in range(5)]
    elif k == 8:
        p = [c, round(r.uniform(.1, 2), 2)]
    elif k == 9:
        p = [c, a]
    elif k == 10:
        p = [round(r.uniform(.05, 1), 2)]
    elif k == 11:
        p = [c, a, 0]
    else:
        xs = sorted({round(r.uniform(-2, 2), 2) for _ in range(r.randint(2, 6))})
        xs = xs if len(xs) > 1 else [-1, 1]
        p = [v for x in xs for v in (x, round(r.uniform(-2, 2), 2))]
    den = []
    for _ in range(r.randint(1, 5)):
        t, z = 10 ** r.uniform(-1.5, 1), r.random()
        if z < .15:
            den.append([1, 0])
        elif z < .75:
            den.append([t, 1])
        elif z < .8:
            den.append([t, -1])
        else:
            den.append([t * t, 2 * t * r.choice([.01, .1, .3, .5, .9, 0]), 1])
    n = sum(len(c) - 1 for c in den)
    num = [[10 ** r.uniform(-1, 2.5)]]
    for _ in range(r.choice([0, 0, 0, 1, 2])):
        if sum(len(c) - 1 for c in num) < n - 1:
            num.append([10 ** r.uniform(-1.5, 1), r.choice([1, 1, 1, -1])])
    terms = [(r.choice([0, 0, 0, 10 ** r.uniform(-1.5, 1)]), num)]
    if r.random() < .2:
        terms.append((r.choice([0, 10 ** r.uniform(-1.5, .7)]), [[10 ** r.uniform(-1, 1.5)]]))
    return System(k, p, terms, [(0, den)])


def touching(r):
    """Усиление рядом с касанием: N с максимумом и отстоящий от него на ε."""
    while True:
        s = random_system(r)
        if s.kind not in (2, 5, 12, 7) or len(s.num) > 1 or s.den[0][1][0] == [1, 0] and len(s.den[0][1]) == 1:
            continue
        w = np.logspace(-3, 3, 20000)
        q = s.wanted(w)
        i = np.flatnonzero((np.sign(q.imag[:-1]) != np.sign(q.imag[1:])) & (q.real[:-1] > 0) & np.isfinite(q.real[1:]))
        if len(i) == 0:
            continue
        k = r.choice(list(i))
        a, _ = s.grids(600, 10)
        n = np.array([gain(s.law, x) for x in a]).real
        j = int(np.argmax(n))
        if not (0 < j < len(a) - 1) or n[j] <= 0:
            continue
        # точный максимум: золотое сечение
        lo, hi = a[j - 1], a[j + 1]
        for _ in range(90):
            x, y = lo + .382 * (hi - lo), lo + .618 * (hi - lo)
            if gain(s.law, x).real > gain(s.law, y).real:
                hi = y
            else:
                lo = x
        top = gain(s.law, .5 * (lo + hi))
        # у реле N чуть ниже оси: частота — где Im(−1/W) = Im N·K/K₀
        x, y = w[k], w[k + 1]
        for _ in range(60):
            m = .5 * (x + y)
            z = s.wanted(m)
            side = z.imag - top.imag * z.real / top.real
            if np.sign(side) == np.sign(q.imag[k]):
                x = m
            else:
                y = m
        need, top = s.wanted(.5 * (x + y)).real, top.real
        if not need > 0:
            continue
        eps = r.choice([-1, 1]) * 10 ** r.uniform(-14, -2)
        tau, num = s.num[0]
        num = [[num[0][0] * need / top * (1 + eps)]] + num[1:]
        if not 1e-3 < abs(num[0][0]) < 1e5:
            continue
        out = System(s.kind, s.p, [(tau, num)], s.den)
        out.eps = eps
        return out


# --------------------------------------------------------------------- проверка

def check(systems, answers, verbose=True):
    stat = dict(systems=0, cycles=0, reference=0, lost=0, false=0, regions=0, in_region=0, ratio=0.0,
                unrefined=0)
    for n, (s, r) in enumerate(zip(systems, answers)):
        stat["systems"] += 1
        if "none" in r:
            continue
        found, regions = r["found"], r["regions"]
        stat["cycles"] += len(found)
        stat["regions"] += len(regions)
        roots = []
        step = max(1, len(found) // 12)
        for c in found[::step]:
            z = s.refine(c[0], c[2])
            if z is None:
                stat["unrefined"] += 1
                continue
            with mp.workdps(34):
                da, dw = abs(z[0] - mp.mpf(c[0])), abs(z[1] - mp.mpf(c[2]))
            u = 2.0**-52
            ratio = max(float(da / (c[1] + u * c[0])), float(dw / (c[3] + u * c[2])))
            stat["ratio"] = max(stat["ratio"], ratio)
            if ratio > 1:
                stat["false"] += 1
                if verbose:
                    print("ОШИБКА", n, c, [mp.nstr(x, 20) for x in z], ratio, s.line()[:300])
        for a, w in s.reference():
            if w > r["checked"][1] or w <= r["checked"][0]:
                continue
            stat["reference"] += 1
            if any(abs(c[0] - a) <= 2e-2 * a and abs(c[2] - w) <= 2e-2 * w for c in found):
                near = [c for c in found if abs(c[0] - a) <= 1e-4 * a and abs(c[2] - w) <= 1e-4 * w]
                if near:
                    continue
            inside = [g for g in regions if g[0] * .99 <= w <= g[1] * 1.01 and g[2] * .99 <= a <= g[3] * 1.01]
            if inside:
                stat["in_region"] += 1
                continue
            z = s.refine(a, w)
            if z and any(abs(c[0] - z[0]) <= 1e-9 * a and abs(c[2] - z[1]) <= 1e-9 * w for c in found):
                continue
            if z is None or z[0] <= 0 or z[1] <= 0 or z[1] > s.up_to or abs(z[0] - a) > .1 * a or abs(z[1] - w) > .1 * w:
                # ломаные пересеклись, а кривые — нет
                stat["unrefined"] += 1
                if verbose:
                    print("ломаная без корня", n, s.kind, s.p, a, w, z and [mp.nstr(x, 12) for x in z])
                continue
            stat["lost"] += 1
            if verbose:
                print("ПОТЕРЯ", n, a, w, [mp.nstr(x, 15) for x in z], s.line()[:400])
    return stat


def run(program, systems):
    text = "\n".join(s.line() for s in systems) + "\n"
    out = subprocess.run([str(Path(program).resolve())], input=text, capture_output=True, text=True, check=True)
    return [json.loads(x) for x in out.stdout.splitlines()]


def oracle(program, seed, count):
    """Оракул `harmonic` на случайных релейных схемах и `relay_process` на UC-07."""
    sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
    from oracle.cli import run as ask
    r, jobs = random.Random(seed), []
    for i in range(count):
        dead = i % 2 == 0
        c, b = round(r.uniform(.2, 2), 2), round(r.uniform(.5, 3), 2)
        t = [round(10 ** r.uniform(-.7, .6), 3) for _ in range(3)]
        k = round(10 ** r.uniform(.8, 1.7), 2)
        den = np.polymul(np.polymul([t[0], 1], [t[1], 1]), [t[2], 1] if i % 3 else [1, 0])
        den = [round(float(x), 6) for x in den]
        tau = round(r.uniform(.05, .8), 2) if i % 4 == 3 else 0
        # закон с полосой: выключение у зоны на c − δ, у гистерезиса на −(c + δ)
        on, off = c + BAND, c - BAND if dead else -(c + BAND)
        relay = {"type": "general", "b": str(b), "c_on": f"{on:.4f}", "c_off": f"{off:.4f}"}
        scheme = {"W": {"num": [str(k)], "den": [str(x) for x in den], "tau": str(tau)}}
        s = System(5 if dead else 3, [b, c, c] if dead else [b, c], [(tau, [[k]])], [(0, [den])], 100.0)
        jobs.append((s, {"scheme": scheme, "relay": relay, "dps": 30, "wmin": "0.001", "wmax": "100"}))
    bad = checked = extra = 0
    for (s, q), x in zip(jobs, run(program, [s for s, _ in jobs])):
        want = [w for w in ask("harmonic", q)["solutions"] if float(w["omega"]) < x["checked"][1]]
        want.sort(key=lambda w: (float(w["omega"]), float(w["a"])))
        def is_near(w, f):
            return all(abs(float(w[k]) - v) <= e + 1e-15 * v for k, v, e in (("a", f[0], f[1]), ("omega", f[2], f[3])))
        pairs = [(w, f, d) for w in want for f, d in zip(x["found"], x["details"]) if is_near(w, f)]
        same = len(pairs) == len(want)
        for w, f, d in pairs:
            checked += 1
            stable = w["stability"] and w["stability"]["stable"]
            same &= stable is None or stable == (d[0] == "Stable")
        # сетка оракула не видит цикла у самого порога реле: такое решение ядра
        # подтверждает свой счёт в mpmath
        for f in x["found"]:
            if not any(f is g for _, g, _ in pairs):
                z = s.refine(f[0], f[2])
                own = z is not None and abs(z[0] - f[0]) <= f[1] + 1e-15 * f[0] and abs(z[1] - f[2]) <= f[3] + 1e-15 * f[2]
                extra += own
                same &= own
        if not same:
            bad += 1
            print("ОРАКУЛ", s.line(), [(w["a"], w["omega"]) for w in want], x["found"], x["details"])
    print(f"оракул harmonic: схем {len(jobs)}, решений {checked}, сверх оракула и верных {extra}, расхождений {bad}")
    for tau in ("1", "2.15", "4"):
        den = np.polymul([2.2, 1], [1.5, 1])
        s = System(5, [2.1, 1.8, 1.8], [(0, [[15.0]])], [(0, [[2.2, 1], [1.5, 1], [float(tau), 1]])])
        x = run(program, [s])[0]
        a, w = x["found"][1][0], x["found"][1][2]
        scheme = {"W": {"num": ["15"], "den": [repr(float(v)) for v in den]}, "R": {"num": ["1"], "den": [tau, "1"]}}
        relay = {"type": "deadzone", "b": "2.1", "c": "1.8", "delta": "0.0001"}
        p = ask("relay_process", {"scheme": scheme, "relay": relay, "f": [["0", "9"], ["10", "-9"]],
                                  "t_end": "160", "window": ["120", "160"], "dps": 20})
        da, dw = a / float(p["amplitude"]) - 1, w / float(p["omega"]) - 1
        print(f"τ = {tau}: линеаризация a = {a:.4f}, ω = {w:.5f}; процесс {float(p['amplitude']):.4f}, "
              f"{float(p['omega']):.5f}; разница {da:+.2%}, {dw:+.2%}; искажение {x['details'][1][2]:.2%}")
        bad += abs(da) > .01 or abs(dw) > .01
    return 1 if bad else 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("program")
    ap.add_argument("--count", type=int, default=60)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--kind", type=int, action="append", help="только эти типы N; можно несколько")
    ap.add_argument("--touch", action="store_true")
    ap.add_argument("--oracle", action="store_true")
    o = ap.parse_args()
    if o.oracle:
        return oracle(o.program, o.seed, min(o.count, 24))
    r = random.Random(o.seed)
    make = touching if o.touch else random_system
    systems = [make(r, o.kind) if o.kind else make(r) for _ in range(o.count)]
    answers = run(o.program, systems)
    stat = check(systems, answers)
    if o.touch:
        for s, x in zip(systems, answers):
            n, g = len(x["found"]), len(x["regions"])
            print(f"ε = {s.eps:+.1e}: решений {n}, областей {g}")
    print(stat)
    return 1 if stat["lost"] or stat["false"] else 0


if __name__ == "__main__":
    sys.exit(main())
