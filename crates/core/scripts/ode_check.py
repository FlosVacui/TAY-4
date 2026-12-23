"""Сверка интеграторов `core::ode` с оракулом mpmath — пара А `tolerances.md`.

    cargo run --release --example ode_control > ode.json
    python crates/core/scripts/ode_check.py ode.json

Входы — биты f64, эталон считает по точным дробям (Э-5).
- step      — y и ẏ замкнутых линейных систем: `oracle.step`, допуск E_тр с
              κ(t) = max(100; 3n(t)); здесь же замер множителя (пример 10, ОД-1).
              Y(t) — наибольшее по всем s ≤ t: эталон считается и между узлами;
- integral  — I₁, I₂ на [0; T]: `oracle.integral`, допуск T·E_тр и 2T·max|e|·E_тр;
- relay     — число и порядок переключений: `oracle relay_process` (Д-Т). Моменты и
              кривая — ПД-24: эталон на ветви программы, общий бюджет сдвигов.
              Эталон на ветви — сумма реакций W на скачки u в моментах программы.
Код 1 — есть расхождение сверх допуска.
"""
import json
import struct
import sys
from bisect import bisect_right
from fractions import Fraction as F
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))
from mpmath import mp, mpf                            # noqa: E402

from oracle import nonlinear as NL, poly as P         # noqa: E402
from oracle.integral import deviation_tf, integrals   # noqa: E402
from oracle.scheme import Link, Scheme                # noqa: E402
from oracle.step import StepResponse                  # noqa: E402

RTOL, ATOL = 1e-9, 1e-12


def num(s):
    return struct.unpack(">d", bytes.fromhex(s))[0]


def nums(v):
    return [num(s) for s in v]


def fracs(v):
    return [F(num(s)) for s in v]


def unit(top):
    return RTOL * float(top) + ATOL


bad = 0


def verdict(ok):
    global bad
    bad += not ok
    return "" if ok else "  ОТКАЗ"


def slow_mode(roots):
    """Частота самой быстрой моды с ζ < 0,005; без таких мод — ноль."""
    w = 0.0
    for r in roots:
        z = r["z"]
        size = float(abs(z))
        if size and float(-z.real) < 0.005 * size:
            w = max(w, float(abs(z.imag)))
    return w


def dense_tops(h, end, roots):
    """Времена и наибольшие |y|, |ẏ| слева от них: не реже 60 точек на период."""
    fast = max([float(abs(r["z"])) for r in roots] + [1.0])
    count = min(20000, max(2000, int(end * fast * 10)))
    ts, tops, best = [], ([], []), [0.0, 0.0]
    mp.dps = 15
    for k in range(count + 1):
        t = end * k / count
        ts.append(t)
        for order in (0, 1):
            best[order] = max(best[order], float(abs(h.eval(mpf(t), order))))
            tops[order].append(best[order])
    mp.dps = 30
    return ts, tops


def check_linear(cases):
    print("Линейные системы: max |Δ|/(rtol·Y + atol); доля допуска κ·(rtol·Y + atol)")
    cache = {}
    for c in cases:
        n, d = fracs(c["num"]), fracs(c["den"])
        if c["name"] not in cache:
            h = StepResponse(n, P.add(n, d))
            end = num(c["t"][-1])
            cache[c["name"]] = (h, slow_mode(h.roots), dense_tops(h.h, end, h.roots))
        h, mode, (ts, tops) = cache[c["name"]]
        worst, share = [], 0.0
        for key, order in (("y", 0), ("w", 1)):
            w = 0.0
            for t, v in zip(nums(c["t"]), nums(c[key])):
                ref = h.h.eval(mpf(t), order)
                top = max(tops[order][bisect_right(ts, t) - 1], float(abs(ref)))
                e = float(abs(v - ref)) / unit(top)
                w = max(w, e)
                share = max(share, e / max(100.0, 3 * mode * t / 6.283185307179586))
            worst.append(w)
        print(f"  {c['name']:<22} узлов {len(c['t']):>4}: y {worst[0]:8.3f}  "
              f"dy {worst[1]:8.3f}  доля {share:.3f}  шаги {c['stats']}{verdict(share <= 1)}")


def check_integrals(cases):
    print("Интегралы: доля допуска и относительная ошибка")
    for c in cases:
        n, d = fracs(c["num"]), fracs(c["den"])
        full = P.add(n, d)
        t = num(c["T"])
        # e = f − y = D/(N + D)·f; без вычитания установившегося значения
        r = integrals(d, full, centered=False, T=F(t), dps=25)
        i1, i2 = num(c["I1"]), num(c["I2"])
        e_tr = 100 * unit(num(c["top"]))
        a = float(abs(i1 - r["I1"])) / (t * e_tr)
        b = float(abs(i2 - r["I2"])) / (2 * t * num(c["e"]) * e_tr)
        ra, rb = float(i1 / r["I1"] - 1), float(i2 / r["I2"] - 1)
        print(f"  порядок {len(d) - 1}, T = {t}, узлов {c['n']:>4}: I1 {a:.1e} ({ra:+.1e})  "
              f"I2 {b:.1e} ({rb:+.1e})  шаги {c['stats']}{verdict(max(a, b) <= 1)}")


def check_relay(cases):
    print("Реле: события, max |Δt|/T, бюджет B, max |Δy|/E_тр и |Δẏ|/E_тр на ветви; в скобках — "
          "против своего процесса оракула")
    cache = {}
    for c in cases:
        n, d = fracs(c["num"]), fracs(c["den"])
        on, off, b = fracs(c["law"])
        tw, th = fracs(c["tau"])
        f = [(F(num(t)), F(num(v))) for t, v in c["f"]]
        T = num(c["T"])
        sw = [(num(t), num(u), cross) for t, u, cross in c["switches"]]
        key = c["name"]
        if key not in cache:
            jumps = [(t, v - (f[i - 1][1] if i else 0)) for i, (t, v) in enumerate(f)]
            scheme = Scheme(Link(n, d, tw), H=Link([F(1)], [F(1)], th))
            cache[key] = NL.relay_process(scheme, NL.Relay(b, on, off), jumps, F(T),
                                          "N", s0=c["s0"] or None, dps=25)
        own = [(t, s) for t, s in cache[key]["switches"] if t < T]
        # Начальное u = b·s0 программа держит до старта, оракул пишет как событие.
        mine = ([(0.0, float(b) * c["s0"])] if c["s0"] else []) + [(t, u) for t, u, _ in sw]
        same = [round(u / float(b)) for _, u in mine] == [s for _, s in own]

        h = StepResponse(n, d).h
        times, levels = [m[0] for m in mine], [m[1] for m in mine]
        steps = [mpf(u) - (mpf(levels[i - 1]) if i else 0) for i, u in enumerate(levels)]
        delay = mpf(tw.numerator) / tw.denominator
        back = mpf(th.numerator) / th.denominator

        def y(t, order=0, count=None):
            s = mpf(0)
            for i, dv in enumerate(steps[:count]):
                q = t - times[i] - delay
                if q < 0 or (q == 0 and order == 0):
                    break
                s += dv * h.eval(q, order)
            return s

        fv = [mpf(v.numerator) / v.denominator for _, v in f]
        ft = [float(t) for t, _ in f]
        grid, yy, ww = nums(c["t"]), nums(c["y"]), nums(c["w"])
        ref = [y(mpf(t)) for t in grid]
        dref = [y(mpf(t), 1) for t in grid]
        tops, dtops, a, e = [], [], mpf(0), mpf(0)
        for v, w in zip(ref, dref):
            a, e = max(a, abs(v)), max(e, abs(w))
            tops.append(a)
            dtops.append(e)
        curve = max(float(abs(v - r)) / (100 * unit(t)) for v, r, t in zip(yy, ref, tops))
        slope = max(float(abs(v - r)) / (100 * unit(t)) for v, r, t in zip(ww, dref, dtops))

        spent, budget, moment = mpf(0), 0.0, 0.0
        first = len(mine) - len(sw)
        for j, (t, u, cross) in enumerate(sw):
            if not cross:
                continue
            k = first + j
            before = levels[k - 1] if k else 0.0
            sign = 1 if u > before else -1
            # порог: включение ±on, выключение ∓off
            level = float(sign) * mpf(float(on if before == 0 else -off))
            fi = fv[bisect_right(ft, t) - 1]
            psi = lambda s: fi - y(s - back, 0, k) - level        # noqa: E731
            rate = -y(mpf(t) - back, 1, k)
            root = mpf(t)
            for _ in range(6):
                root -= psi(root) / -y(root - back, 1, k)
            top = max([tops[bisect_right(grid, t) - 1], abs(y(root, 0, k))])
            e_tr = 100 * unit(top)
            spent += abs(rate) * abs(t - root)
            moment = max(moment, float(abs(rate) * abs(t - root)) / e_tr)
            budget = max(budget, float(spent) / e_tr)
        away = max((float(abs(m[0] - o[0])) for m, o in zip(mine, own)), default=0.0)
        ok = same and curve <= 1 and slope <= 1 and budget <= 1
        print(f"  {key:<24} узлов {c['n']:>4}: событий {len(sw):>3}/{len(own) - first:<3} "
              f"dt {moment:.1e}  B {budget:.1e}  y {curve:.1e}  dy {slope:.1e}  "
              f"(до {away:.1e} с)  шаги {c['stats']}{verdict(ok)}")


def main():
    data = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    mp.dps = 30
    check_linear(data["linear"])
    check_integrals(data["integrals"])
    check_relay(data["relay"])
    print("Сверх допуска:", bad)
    return bad > 0


if __name__ == "__main__":
    sys.exit(main())
