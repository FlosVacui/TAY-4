"""Сверка показателей качества (5.8) с Delphi, моделью метода и оракулом mpmath.

* `stepq` — пара Б: кривая из модели процесса (`tools/process_model.py`),
  показатели по ней считает ядро, числа Delphi сравниваются с ними по допускам
  `fixtures_check.check_stepq` (ПД-3, ПД-29). Допуски не менялись;
* `steady` — пара А: y∞ и ε всех линейных вариантов при постоянном f против
  точных дробей по тем же параметрам;
* `gain` — пара А: Kкр и ω вариантов окна `god` против `oracle critical_gain`;
* `model` — пара А: σ, tм, tр, tн по модели между узлами у случайных
  устойчивых систем против `oracle step`;
* `locus` — пара А: все пересечения оси у случайных D = P(p) + A·Q(p), у цепей
  звеньев с одной быстрой постоянной времени и у контуров со слабым затуханием
  на сетках годографа по K (М-K-020), с шагом 1 и на шести редких узлах. Ещё
  четыре вида (ревью RV-5.8-2) берут корни в узлах из `core::roots`: учебные
  контуры, они же методом 1.1, случайные системы на сетках через A = 0 и
  системы порядка 8–20 (половина — методом 1.1). Эталон — исключение ω из
  D(jω) = 0 в mpmath, без Рауса и без корней по сетке. Пропуск без
  предупреждения, лишнее событие и неверная частота — ошибка;
* `windows` — показатели на случайном окне 1…8/η и на окне FR-PRC-003 против
  тех же систем на длинном окне. Окно без предупреждения может обмануть любое
  правило; доля таких случаев ограничена (`WINDOWS_LIMIT`). Без установления
  σ = 0 недопустима: вершина ещё впереди.

    python crates/control/scripts/quality_check.py ИСПОЛНЯЕМЫЙ_ФАЙЛ [--part …] [--jobs N]

ИСПОЛНЯЕМЫЙ_ФАЙЛ — пример `quality_eval` крейта `tay4-control`. Код 0 — сверх
допуска ничего нет.
"""
import argparse
import collections
import json
import math
import os
import random
import struct
import subprocess
import sys
from fractions import Fraction as F
from multiprocessing import Pool
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path[:0] = [str(ROOT), str(ROOT / "tools")]

import mpmath as mp  # noqa: E402
import numpy as np  # noqa: E402

import fixtures_check as fc  # noqa: E402
import process_model as pm  # noqa: E402
from oracle.cli import run as oracle_run  # noqa: E402

U, UE = 2.0**-53, 2.0**-64
FILES = sorted((ROOT / "fixtures" / "delphi").glob("*.json"))
EXE = None
CORE = None


def bits(x):
    return struct.pack(">d", float(x)).hex()


def f64(h):
    return struct.unpack(">d", bytes.fromhex(h))[0]


def start(exe):
    global EXE
    EXE = exe


def ask(request):
    """Один процесс ядра на рабочий процесс Python."""
    global CORE
    if CORE is None:
        CORE = subprocess.Popen([EXE], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
    CORE.stdin.write(json.dumps(request, ensure_ascii=False) + "\n")
    CORE.stdin.flush()
    line = CORE.stdout.readline()
    if not line:
        raise RuntimeError("ядро остановилось")
    return json.loads(line)


def load(path):
    fx = json.loads(Path(path).read_text(encoding="utf-8"))
    return fx, dict(fx["input"], id=fx["id"])


# ---------------------------------------------------------------- stepq

MODEL_QUALITY = pm.step_quality
OFFICIAL = []


def core_quality(t, y, ar, band="0.05"):
    """`process_model.step_quality`, где числа посчитаны ядром. Номера точек для допусков — из модели."""
    q = MODEL_QUALITY(t, y, ar, band)
    if len(y) < 10:
        return q
    r = ask({"kind": "step", "t": [bits(x) for x in t], "y": [bits(x) for x in y], "band": bits(float(band)), "limit": None})
    OFFICIAL.append(r)
    raw = r["raw"]
    if (raw is None) != (not q["valid"]):
        raise AssertionError("годность кривой")
    if raw is None:
        return q
    for name in ("yinf", "ymax", "sigma", "tpeak", "trise", "tsettle"):
        if raw[name] is not None:
            q[name] = mp.mpf(f64(raw[name]))
    q.update(hasrise=int(raw["trise"] is not None), settled=raw["settled"], nosc=raw["nosc"])
    # показатели с решением «установился» — те же числа или причина
    same = {"y_inf": "yinf", "y_max": "ymax", "t_max": "tpeak", "t_rise": "trise", "t_r": "tsettle"}
    for mine, name in same.items():
        if isinstance(r[mine], list) and r[mine][0] != raw[name]:
            raise AssertionError(mine)
    if (r["t_r"] == [raw["tsettle"]]) != bool(raw["settled"]):
        raise AssertionError("tр без установления")
    return q


def stepq(path):
    fx, v = load(path)
    V = fc.vals(fx)
    if ("stepq", "valid") not in V:
        return [], None
    V.pop(("weight", "h"), None)                 # весовую функцию сверяет fixtures_check
    fc.QUIRK = {(e["window"], e["quantity"]): e.get("quirk") for e in fx["values"]}
    pm.step_quality = core_quality
    OFFICIAL.clear()
    rep = fc.Rep(fx["id"])
    fc.check_process(rep, V, v, V.get(("input", "NL"), {}).get("-", 0), fx.get("messages", []))
    rows = [r for r in rep.rows if r["window"] == "stepq"]
    if not rows:
        return [], None
    return rows, OFFICIAL[0]


# --------------------------------------------------------------- steady

def constant(v):
    """Постоянное f и нулевые g, v, z — как в `fixtures_check.const_input`."""
    return fc.const_input(v)


def steady(path):
    fx, v = load(path)
    V = fc.vals(fx)
    level = constant(v)
    if level is None or V.get(("input", "NL"), {}).get("-", 0) or V.get(("scheme", "err"), {}).get("-", 1):
        return None
    model = fc.build_model(v, pade=True, cls=True)
    if model is None:
        return None
    r = ask({"kind": "steady", "variant": v, "end": bits(1e9)})
    if "build" in r:
        return None
    n, d = list(model["P1658"]), fc.trim(model["P1584"])
    state = fc.oracle("routh", {"poly": [fc.fs(c) for c in d]})
    zeros = 0
    while n and n[-1] == 0 and d[-1] == 0:
        n.pop()
        d.pop()
        zeros += 1
    stable = state["n_right"] == 0 and state["n_imag"] == zeros
    row = {"id": fx["id"], "stable": stable, "y": r["y"], "ok": True, "ratio": 0.0}
    if not stable or level == 0:
        row["ok"] = r["y"] == "Unstable" if level != 0 else True
        return row
    gain = F(n[-1]) / F(d[-1]) if any(n) else F(0)
    y = gain * level
    # параметры — десятичный текст, в ядре — f64: у каждого множителя свой u
    parts = 1 + abs(float(gain))
    T = 4 * U * abs(float(y)) + 40 * U * parts * abs(float(level)) * abs(float(model["M1584"][-1 - zeros] / d[-1]))
    got = f64(r["y"][0])
    err = float((level - y) / abs(level) * 100)
    gap = max(abs(float(F(got) - y)) / T, abs(f64(r["error"][0]) - err) / (100 * T / abs(float(level)) + 4 * U * abs(err)))
    exact = level != y or f64(r["error"][0]) == 0
    return dict(row, ok=gap <= 1 and exact, ratio=gap, zero=level == y)


# ----------------------------------------------------------------- gain

def gain_tolerance(v, lb, k, omega):
    """T(A_кр) = 4u|A| + 2u|A| + c_n·u·S_c/|∂Re z/∂A| и перенос на ω (таблица 5.1). u_w = u: Раус считает точно, но
    по коэффициентам, округлённым до f64 (М-D-003)."""
    k = F(mp.nstr(k, 35))
    at = lambda a: fc.build_model(v, letters=dict(lb, A=a), pade=True)                     # noqa: E731
    m, step = at(k), F(1, 10**20)
    d = [fc.mpq(x) for x in m["P1584"]]
    da = [fc.mpq((a - b) / (2 * step)) for a, b in zip(at(k + step)["P1584"], at(k - step)["P1584"])]
    n = len(d) - 1
    z = mp.mpc(0, omega)
    slope = mp.polyval([c * (n - i) for i, c in enumerate(d[:-1])], z)
    move = -mp.polyval(da, z) / slope
    noise = 8 * (n + 1) * U * float(sum(fc.mpq(x) * abs(z) ** (n - i) for i, x in enumerate(m["M1584"])) / abs(slope))
    T = 6 * U * abs(float(k)) + noise / abs(float(mp.re(move)))
    return T, 4 * U * omega + noise + abs(float(mp.im(move))) * T


def gain(path):
    fx, v = load(path)
    V = fc.vals(fx)
    A = V.get(("god", "A"))
    if not A:
        return None
    nodes = []
    for k in sorted(A, key=int):
        roots, i = [], 1
        while f"{k},{i}" in V[("god", "re")]:
            z = [V[("god", part)][f"{k},{i}"] for part in ("re", "im")]
            roots.append([bits(z[0]), bits(z[1]), bits(1e-12 * (1 + max(abs(float(x)) for x in z)))])
            i += 1
        nodes.append({"A": bits(A[k]), "roots": roots})
    letters = {}
    if "B" in v.get("letters", {}):
        letters["B"] = v["letters"]["B"]
    if "grid" in v and "B" in v["grid"]:
        letters["B"] = v["grid"]["B"][0]
    v = dict(v, letters=dict(v.get("letters", {}), **letters))
    r = ask({"kind": "critical", "variant": v, "nodes": nodes})
    row = {"id": fx["id"], "ok": isinstance(r["main"], dict), "main": r["main"], "compat": r["compat"], "ratio": 0.0, "gap": 0.0}
    if not row["ok"]:
        return row
    lb = {k: fc.dec(t) for k, t in letters.items()}
    base = {k: fc.dec(t) for k, t in v["letters"].items() if k != "A"}
    first, last = min(map(float, A.values())), max(map(float, A.values()))
    cg = fc.oracle("critical_gain", {"scheme": fc._scheme_with_letter(v, lb), "params": {k: fc.fs(x) for k, x in base.items()},
                                     "from": fc.fs(F(first)), "dps": 40})
    want = sorted(float(fc.num(x)) for x in cg.get("candidates", []))
    want = [x for x in want if first < x < last]
    got = [f64(e["A"]) for e in r["main"]["events"] if e["direction"] != "OnAxis"]
    bounds = [f64(e["A"]) for e in r["main"]["events"] if e["boundary"] != "None"]
    row.update(want=want, got=got, bounds=bounds, error=cg.get("error"), unresolved=r["main"]["unresolved"])
    if "error" in cg:
        return row
    # граница устойчивости оракула
    k = cg.get("k_cr")
    if k is not None and first < float(fc.num(k)) < last:
        k = float(fc.num(k))
        # `_scheme_with_letter` строит коэффициенты интерполяцией по A = 0, 1, 2, 3, 5. Если A — запаздывание, при A = 0
        # дроби Паде нет, и схема оракула — другая система. Граница проверяется по самой модели.
        right = [fc.oracle("routh", {"poly": [fc.fs(c) for c in fc.trim(
            fc.build_model(v, letters=dict(lb, A=F(k) + side), pade=True)["P1584"])]})["n_right"] for side in (F(-1, 10**6), F(1, 10**6))]
        if right[0] == right[1]:
            return dict(row, ok=not bounds, alias=k)
        near = min(bounds, key=lambda x: abs(x - k), default=float("inf"))
        row["gap"] = abs(near - k)
        w = next((e for e in r["main"]["events"] if f64(e["A"]) == near), None)
        if w is None:                            # StopIteration молча оборвал бы Pool.imap
            return dict(row, ok=False, why="граница оракула не найдена")
        ref = cg.get("omega_cr")
        ref = float(fc.num(ref[0] if isinstance(ref, list) else ref))
        T, Tw = gain_tolerance(v, lb, fc.num(cg["k_cr"]), ref)
        row["omega"] = abs(f64(w["omega"]) - ref)
        row["ratio"], row["ratio_w"] = row["gap"] / T, row["omega"] / Tw
        row["ok"] = row["ratio"] <= 1 and row["ratio_w"] <= 1
    elif bounds:
        row["ok"] = all(any(abs(b - x) <= 1e-9 * max(1, abs(x)) for x in want) for b in bounds)
    # каждое событие ядра — среди корней оракула
    row["alien"] = [x for x in got if not any(abs(x - y) <= 1e-9 * max(1, abs(y)) for y in want)]
    return row


# ---------------------------------------------------------------- model

def random_system(seed):
    """Устойчивая Φ порядка 1…6 с простыми полюсами: (числитель, знаменатель)."""
    r = random.Random(seed)
    order = 1 + seed % 6
    d = [F(1)]
    while len(d) <= order:
        if order - len(d) + 1 >= 2 and r.random() < 0.7:
            w, z = F(r.randint(3, 30), 10), F(r.randint(12, 95), 100)
            d = fc.pmul(d, [F(1), 2 * z * w, w * w])
        else:
            d = fc.pmul(d, [F(1), F(r.randint(3, 40), 10)])
    n = [F(r.randint(5, 40), 10) * r.choice((1, 1, 1, -1))]
    if order > 1 and r.random() < 0.5:
        n = [F(r.randint(-15, 25), 10) or F(1)] + n
    return n, d


def model(seed):
    n, d = random_system(seed)
    band = ("0.05", "0.02")[seed % 7 == 0]
    ref = oracle_run("step", {"num": [fc.fs(x) for x in n], "den": [fc.fs(x) for x in d], "band": band, "dps": 30})
    if "error" in ref:
        return {"id": seed, "skip": ref["error"]}
    with mp.workdps(40):
        num, den = [fc.mpq(x) for x in n], [fc.mpq(x) for x in d]
        poles = mp.polyroots(den, maxsteps=500, extraprec=400)
        if any(abs(p - q) < 1e-6 for i, p in enumerate(poles) for q in poles[:i]):
            return {"id": seed, "skip": "кратный полюс: кривая — не сумма экспонент"}
        slope = [c * (len(den) - 1 - i) for i, c in enumerate(den[:-1])]
        modes = [(p, mp.polyval(num, p) / (p * mp.polyval(slope, p))) for p in poles]
        limit = num[-1] / den[-1]
        end = max(10, float(30 / min(-mp.re(p) for p in poles)))
        y = lambda t: limit + sum(mp.re(c * mp.exp(p * t)) for p, c in modes)            # noqa: E731
        dy = lambda t: sum(mp.re(c * p * mp.exp(p * t)) for p, c in modes)               # noqa: E731
        d2 = lambda t: sum(mp.re(c * p * p * mp.exp(p * t)) for p, c in modes)           # noqa: E731
        q = ask({"kind": "step", "t": [bits(end * k / 2000) for k in range(2001)], "band": bits(float(band)),
                 "limit": bits(limit), "modes": [[bits(mp.re(p)), bits(mp.im(p)), bits(mp.re(c)), bits(mp.im(c))] for p, c in modes]})
        size = float(sum(abs(c) for _, c in modes) + abs(limit))
        rate = float(sum(abs(c * p) for p, c in modes))
        Ty = 40 * U * size * (1 + end * max(float(abs(p)) for p in poles) * 0.05)
        row = {"id": seed, "order": len(poles), "ok": q["method"] == "Model", "ratio": {}}
        value = lambda name: f64(q[name][0]) if isinstance(q[name], list) else None       # noqa: E731

        def compare(name, want, tolerance):
            got = value(name)
            row["ratio"][name] = float("inf") if got is None else float(abs(got - want)) / float(tolerance)
        lim = abs(float(limit))
        num_ = lambda name: fc.num(ref[name])                                             # noqa: E731
        compare("y_inf", limit, 4 * U * lim)
        sigma = num_("sigma")
        if sigma < 1e-6:
            row["ok"] &= value("sigma") == 0
        elif isinstance(q["sigma"], list):
            compare("sigma", sigma, 100 * Ty / lim + 4 * U * float(sigma))
        # первый максимум выше y∞ — по нулям производной модели на частой сетке
        ts = np.linspace(0, end, 40001)
        p64, c64 = np.array([complex(p) for p, _ in modes]), np.array([complex(c) for _, c in modes])
        waves = c64[:, None] * np.exp(p64[:, None] * ts)
        u64 = 1 + waves.sum(0).real / float(limit)
        slopes = (p64[:, None] * waves).sum(0).real / float(limit)
        peak = None
        for i in np.nonzero((slopes[:-1] > 0) & (slopes[1:] <= 0))[0]:
            if u64[i] < 1 - 1e-6:
                continue
            t = mp.findroot(dy, (ts[i], ts[i + 1]), solver="anderson", tol=1e-40)
            if y(t) / limit > 1 + mp.mpf(10) ** -8:
                peak = t
                break
        if peak is None:
            row["ok"] &= q["t_max"] == "NoOvershoot"
        else:
            compare("t_max", peak, 40 * U * rate / abs(d2(peak)) + 4 * U * peak)
        tr = num_("t_r")
        if tr == 0:
            row["ok"] &= value("t_r") == 0
        else:
            compare("t_r", tr, Ty / lim / (abs(dy(tr)) / lim) + 4 * U * tr)
        levels = []
        for level in ("0.1", "0.9"):
            g = lambda t: y(t) / limit - mp.mpf(level)                                    # noqa: E731
            if g(mp.mpf(0)) >= 0:
                levels.append((mp.mpf(0), 0))
                continue
            i = int(np.argmax(u64 >= float(level)))
            t = mp.findroot(g, (ts[i - 1], ts[i]), solver="anderson", tol=1e-40)
            levels.append((t, Ty / abs(dy(t)) + 4 * U * t))
        compare("t_rise", levels[1][0] - levels[0][0], levels[0][1] + levels[1][1] + 1e-300)
        row["ok"] &= all(x <= 1 for x in row["ratio"].values())
        row["skip"] = None
        row["answer"] = {k: value(k) for k in ("sigma", "t_max", "t_r", "t_rise")} if not row["ok"] else None
        row["ref"] = {k: ref.get(k) for k in ("sigma", "t_max", "t_r")} if not row["ok"] else None
        return row


# ---------------------------------------------------------------- locus

def eliminate(P, Q, first, last):
    """Все (A, ω, ∂Re p/∂A) с P(jω) + A·Q(jω) = 0 на (first; last): Im(P·conj Q) = 0 — многочлен от ω."""
    n = len(P)

    def split(c):
        re, im = [mp.mpf(0)] * n, [mp.mpf(0)] * n
        for i, x in enumerate(c):
            k = n - 1 - i
            (re if k % 2 == 0 else im)[i] = x * (-1) ** (k // 2)
        return re, im

    def times(a, b):
        out = [mp.mpf(0)] * (2 * n - 1)
        for i, x in enumerate(a):
            for j, y in enumerate(b):
                out[i + j] += x * y
        return out
    P, Q = [mp.mpf(float(x)) for x in P], [mp.mpf(float(x)) for x in Q]
    (r0, i0), (r1, i1) = split(P), split(Q)
    q = [x - y for x, y in zip(times(r0, i1), times(i0, r1))]
    while q and q[0] == 0:
        q.pop(0)
    omegas = [mp.mpf(0)] if q and q[-1] == 0 else []
    while q and q[-1] == 0:
        q.pop()
    if len(q) > 1:
        # масштаб ω: у цепи с быстрым звеном корни расходятся на много порядков
        roots = mp.polyroots(q, maxsteps=5000, extraprec=600)
        omegas += [mp.re(w) for w in roots if abs(mp.im(w)) < mp.mpf(10) ** -18 * abs(w) and mp.re(w) > 0]
    out = []
    for w in omegas:
        z = mp.mpc(0, w)
        a, b = mp.polyval(P, z), mp.polyval(Q, z)
        if b == 0:
            continue
        A = mp.re(-a / b)
        if not first < A < last:
            continue
        full = [x + A * y for x, y in zip(P, Q)]
        slope = mp.polyval([c * (n - 1 - i) for i, c in enumerate(full[:-1])], z)
        out.append((A, w, mp.re(-b / slope), z, full, slope))
    return sorted(out, key=lambda e: e[0])


def random_locus(r, chain):
    if chain:                                    # три-пять звеньев, одно быстрое; регулятор П или ПИ
        order = int(r.integers(2, 5))
        lags = [10 ** r.uniform(-1, 2) for _ in range(order)] + [10 ** r.uniform(-4, -2)]
        P = np.array([1.0])
        for T in lags:
            P = np.polymul(P, [T, 1])
        if r.random() < 0.5:
            Ti = 10 ** r.uniform(-0.5, 1.5)
            P, Q = np.polymul(P, [Ti, 0]), np.array([Ti, 1.0])
        else:
            Q = np.array([1.0])
    else:
        order, P = int(r.integers(2, 10)), np.array([1.0])
        while len(P) - 1 < order:
            sign = 1 if r.random() < 0.85 else -1
            if r.random() < 0.5:
                P = np.polymul(P, [1, sign * 10 ** r.uniform(-1, 1)])
            else:
                w = 10 ** r.uniform(-0.7, 1)
                P = np.polymul(P, [1, sign * 2 * r.uniform(0.02, 1) * w, w * w])
        Q = np.array([1.0])
        for _ in range(int(r.integers(0, len(P) - 1)) // 2):
            w = 10 ** r.uniform(-0.7, 1)
            Q = np.polymul(Q, [1, 2 * r.uniform(-0.5, 1) * w, w * w])
        Q = Q * P[-1] / Q[-1] * (1 if r.random() < 0.8 else -1)
    return P, np.concatenate([np.zeros(len(P) - len(Q)), Q])


GRIDS = (sorted([0.0, 1.0] + [10 ** (-3 + 6 * j / 399) for j in range(400)]), [float(k) for k in range(13)],
         [0.0, 5.0, 10.0, 50.0, 100.0, 1000.0])


def random_loop(seed):
    """Контуры ревью RV-5.4-2: неустойчивые звенья, слабое затухание, нули справа; Q бывает той же степени, что P."""
    r = random.Random(seed)
    P, weak = np.array([1.0]), r.random() < 0.5
    for _ in range(r.randint(2, 7)):
        if r.random() < 0.5:
            P = np.polymul(P, [1, r.uniform(-1, 4)])
        elif weak:
            z, w = 2 * r.uniform(0.001, 0.2), r.uniform(0.3, 5)
            P = np.polymul(P, [1, z * w, w * w])
        else:
            P = np.polymul(P, [1, r.uniform(-0.3, 2), r.uniform(0.1, 9)])
    Q = np.array([r.choice([1, 1, -1]) * 10 ** r.uniform(-1, 1.5)])
    while len(Q) - 1 < r.randint(0, min(5, len(P) - 1)):
        Q = np.polymul(Q, [1, r.uniform(-1, 4)] if r.random() < 0.6 else [1, r.uniform(0, 0.5), r.uniform(0.1, 9)])
    Q = Q[-len(P):]
    return P, np.concatenate([np.zeros(len(P) - len(Q)), Q])


def product(*factors):
    out = np.array([1.0])
    for f in factors:
        out = np.polymul(out, f)
    return out


def align(P, Q):
    n = max(len(P), len(Q))
    return np.concatenate([np.zeros(n - len(P)), P]), np.concatenate([np.zeros(n - len(Q)), Q])


def delay(tau, n):
    """Числитель и знаменатель дроби Паде порядка n."""
    f = math.factorial
    c = [f(2 * n - k) * f(n) / (f(2 * n) * f(k) * f(n - k)) for k in range(n + 1)]
    return [c[k] * (-tau) ** k for k in range(n, -1, -1)], [c[k] * tau ** k for k in range(n, -1, -1)]


def study_loop(r, orders=(1, 5)):
    """Учебный контур: инерции, колебательное звено, И, ПИ, ПИД, Паде 2–5, неустойчивый объект; A — усиление."""
    def number(a, b):
        return round(float(r.uniform(a, b)), 2)
    den, num = [[number(0.05, 3), 1] for _ in range(r.integers(*orders))], []
    if r.random() < 0.25:
        z, T = number(0.1, 0.9), number(0.1, 2)
        den.append([T * T, 2 * z * T, 1])
    law = r.random()
    if law < 0.25:
        den.append([1, 0])
    elif law < 0.5:
        T = number(0.3, 5)
        den.append([T, 0])
        num.append([T, 1])
    elif law < 0.6:
        T, D = number(0.5, 5), number(0.05, 1)
        den += [[T, 0], [0.1 * D, 1]]
        num.append([T * D, T, 1])
    if r.random() < 0.3:
        a, b = delay(number(0.1, 2), int(r.integers(2, 6)))
        num.append(a)
        den.append(b)
    if r.random() < 0.1:
        den.append([number(0.2, 2), -1])
        num.append([-1])
    return align(product(*den), product(*num))


def study_grid(r):
    step, count = [(1, 12), (0.5, 20), (0.1, 50), (1, 30), (0.2, 100), (2, 10)][r.integers(6)]
    first = 0 if r.random() < 0.7 else step
    return np.array([first + round(k * step, 10) for k in range(count + 1)])


def through_zero(r):
    """Случайная система, степени P и Q бывают равны; сетка идёт через A = 0, обычно не попадая в него."""
    def factors(order, right, damping):
        out, total = [], 0
        while total < order:
            if r.random() < 0.5 or (right and order - total < 2):
                out.append([1, (r.choice([-1, 1]) if right else 1 if r.random() < 0.8 else -1) * 10 ** r.uniform(-1, 1)])
                total += 1
            else:
                w, sign = 10 ** r.uniform(-0.7, 1), 1 if right or r.random() < 0.8 else -1
                out.append([1, sign * 2 * r.uniform(*damping) * w, w * w])
                total += 2
        return product(*out)
    P = factors(int(r.integers(2, 10)), False, (0.02, 1))
    Q = factors(int(r.integers(0, len(P))), True, (-0.8, 1))
    Q = Q * r.choice([-1, 1]) * (P[-1] / Q[-1] if r.random() < 0.5 else 10 ** r.uniform(-1, 1))
    last = 10 ** r.uniform(-1, 2.5)
    return *align(P, Q), np.linspace(-last * r.uniform(0.05, 1), last, int(r.integers(1, 60)) + 1)


KINDS = ("цепь", "разные", "грубая сетка", "контуры, сетка K", "контуры, шаг 1", "контуры, редкая",
         "учебные", "учебные, корни 1.1", "через ноль", "порядок 8–20")


def locus(seed):
    r = np.random.default_rng(seed)
    number = seed % len(KINDS)
    kind = KINDS[number]
    if number < 3:
        P, Q = random_locus(r, kind == "цепь")
        values = np.linspace(0, 10 ** r.uniform(0, 3), int(r.integers(4, 16) if kind == "грубая сетка" else r.integers(12, 61)) + 1)
    elif number < 6:
        P, Q = random_loop(seed)
        values = np.array(GRIDS[number - 3])
    elif number < 8:
        (P, Q), values = study_loop(r), study_grid(r)
    elif kind == "через ноль":
        P, Q, values = through_zero(r)
    else:
        P, Q = study_loop(r, (8, 15)) if r.random() < 0.5 else align(
            product(*([float(f"{T:.2g}"), 1] for T in r.uniform(0.1, 3, int(r.integers(8, 21))))), [1.0])
        values = np.linspace(0, [2, 4, 10][r.integers(3)], int(r.integers(4, 60)) + 1)
    first, last = values[0], values[-1]
    count, span = len(values) - 1, last - first
    with mp.workdps(50):
        try:
            ref = eliminate(P, Q, first, last)
        except ZeroDivisionError:
            return {"kind": kind, "skip": True}      # кратный корень на оси
        if any(abs(e[2]) < 1e-9 * abs(e[1] or 1) / span for e in ref):
            return {"kind": kind, "skip": True}      # почти касание
        nodes = []
        for A in values if number < 6 else ():
            z = np.roots(P + A * Q)
            nodes.append({"A": bits(A), "roots": [[bits(x.real), bits(x.imag), bits(1e-12 * abs(x))] for x in z]})
        grid = {"nodes": nodes} if number < 6 else {"grid": [bits(A) for A in values], "old": kind.endswith("1.1") or (number == 9 and seed % 4 < 2)}
        a = ask({"kind": "locus", "P": [bits(x) for x in P], "Q": [bits(x) for x in Q], **grid})["main"]
        got = [(f64(e["A"]), f64(e["omega"]), e["direction"]) for e in a["events"] if e["direction"] in ("Left", "Right")]
        row = {"seed": seed, "kind": kind, "skip": False, "events": len(ref), "found": 0, "warned": 0, "bad": [], "ratio": 0.0,
               "false_gap": 0, "steps": count}
        n, used = len(P) - 1, set()
        for A, w, speed, z, full, slope in ref:
            # tolerances.md, таблица 5.1: c_n·u·S_c/|∂Re z/∂A| + 6u|A|; коэффициенты округлены до f64
            size = sum((abs(p) + abs(A) * abs(q)) * abs(z) ** (n - i) for i, (p, q) in enumerate(zip(P, Q)))
            noise = 8 * (n + 1) * U * size / abs(slope)
            TA = noise / abs(speed) + 6 * U * abs(A)
            Tw = noise + 4 * U * w + abs(mp.im(mp.polyval([mp.mpf(float(q)) for q in Q], z) / slope)) * TA
            way = "Right" if speed > 0 else "Left"
            hit = next((i for i, e in enumerate(got) if i not in used and e[2] == way and abs(e[0] - A) <= TA), None)
            if hit is not None:
                used.add(hit)
                row["found"] += 1
                row["ratio"] = max(row["ratio"], float(abs(got[hit][0] - A) / TA))
                if abs(got[hit][1] - w) > Tw:
                    row["bad"].append(("частота", float(A), float(w), got[hit][1]))
                continue
            k = int(np.searchsorted(values, float(A), side="right")) - 1
            if any(g[0] <= k < g[1] for g in a["unresolved"] + a["undamped"]):
                row["warned"] += 1
            else:
                row["bad"].append(("молча", float(A), float(w)))
        row["bad"] += [("лишнее", *e) for i, e in enumerate(got) if i not in used]
        # ответ «первое»: верное число либо предупреждение
        if a["first"] == "NoCrossing" and ref:
            row["bad"].append(("нет Kкр", float(ref[0][0])))
        row["refused"] = int(bool(ref) and len(a["first"]) != 16)
        if len(a["first"]) == 16 and (not ref or abs(f64(a["first"]) - ref[0][0]) > 1e-6 * abs(ref[0][0])):
            row["bad"].append(("первое", f64(a["first"]), float(ref[0][0]) if ref else None))
        lead = next((i for i in range(n + 1) if P[i] or Q[i]), 0)
        gone = Q[lead] and first <= -P[lead] / Q[lead] <= last      # корень уходит через бесконечность: так и должно быть
        row["false_gap"] = int(bool(a["unresolved"]) and row["found"] == len(ref) and not gone)
        return row


# --------------------------------------------------------------- windows

# Наибольшая доля «установился» с неверной σ или tр. Замер на 6000 системах — около 0,05 %.
WINDOWS_LIMIT = 0.002


def windows(seed):
    r = np.random.default_rng(10**6 + seed)
    out = collections.Counter()
    examples = []
    while out["систем"] < 50:
        d = np.array([1.0])
        for _ in range(int(r.integers(1, 4))):
            if r.random() < 0.5:
                d = np.polymul(d, [1, 10 ** r.uniform(-1, 0.7)])
            else:
                w = 10 ** r.uniform(-0.8, 0.7)
                d = np.polymul(d, [1, 2 * r.uniform(0.05, 0.95) * w, w * w])
        n = [d[-1]] if r.random() < 0.6 or len(d) < 3 else [d[-1] * r.uniform(-1, 3), d[-1]]
        p = np.roots(d)
        if len(p) > 1 and min(abs(a - b) for i, a in enumerate(p) for b in p[:i]) < 1e-3:
            continue
        eta = -max(p.real)
        c = np.polyval(n, p) / (p * np.polyval(np.polyder(d), p))
        ruled = r.random() < 0.5                 # окно по М-F-001 или случайное
        T = (10.0 if eta <= 0.6 else round(6 / eta, 1)) if ruled else r.uniform(1, 8) / eta

        def y(t):
            return 1 + (c[:, None] * np.exp(p[:, None] * t)).sum(0).real
        modes = [[bits(a.real), bits(a.imag), bits(b.real), bits(b.imag)] for a, b in zip(p, c)]
        q = ask({"kind": "step", "t": [bits(T * k / 1000) for k in range(1001)], "band": bits(0.05), "limit": bits(1.0), "modes": modes})
        out["систем"] += 1
        # истина: длинное окно, отсчёты numpy
        t = np.linspace(0, max(40 / eta, 2 * T), 40001)
        u = np.concatenate([y(t[k:k + 10000]) for k in range(0, len(t), 10000)])
        near = y(np.linspace(0, T, 10001))
        sigma = max(0.0, 100 * (max(u.max(), near.max()) - 1))
        out_of = np.nonzero(abs(u - 1) > 0.05)[0]
        settling = t[out_of[-1]] if len(out_of) else 0.0
        if q["settled"] != 1:
            out["не установился"] += 1
            out["причина " + q["settled"]] += 1
            if isinstance(q["sigma"], list):
                # вершина пройдена, но следующая может быть выше: на то и пометка «по окну»
                out["σ по окну"] += 1
                out["σ по окну, дальше выше"] += abs(f64(q["sigma"][0]) - sigma) > 0.5
                out["σ = 0 по окну"] += f64(q["sigma"][0]) == 0
            continue
        out["установился"] += 1
        wrong = []
        if isinstance(q["sigma"], list) and abs(f64(q["sigma"][0]) - sigma) > 0.5:
            wrong.append("σ")
        elif q["sigma"] == "MaximumAtEdge":
            out["σ не выведена: край"] += 1
        if abs(f64(q["t_r"][0]) - settling) > 2 * t[1] + 1e-9:
            wrong.append("tр")
        for x in wrong:
            out["неверно " + x] += 1
        if wrong:
            examples.append((seed, round(T * eta, 2), [round(float(x), 4) for x in d], wrong))
    return dict(out), examples


# ------------------------------------------------------------------ итог

PARTS = ("stepq", "steady", "gain", "model", "locus", "windows")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("exe")
    ap.add_argument("--part", choices=PARTS, action="append")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--random", type=int, default=60)
    ap.add_argument("--loci", type=int, default=5000)
    ap.add_argument("--windows", type=int, default=6000)
    a = ap.parse_args()
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    parts = a.part or PARTS
    exe = str(Path(a.exe).resolve()) + (".exe" if os.name == "nt" and not a.exe.endswith(".exe") else "")
    bad = 0
    with Pool(a.jobs, start, (exe,)) as pool:
        if "stepq" in parts:
            tally, why, reasons, unsettled, variants = {}, collections.Counter(), collections.Counter(), 0, 0
            for rows, official in pool.imap(stepq, FILES):
                variants += bool(rows)
                if official is not None and official["settled"] != 1:
                    unsettled += 1
                    reasons[official["settled"]] += 1
                for r in rows:
                    s = tally.setdefault(r["quantity"], [0, 0, 0.0])
                    s[0] += 1
                    s[1] += not r["ok"]
                    s[2] = max(s[2], r.get("ratio") or 0.0)
                    bad += not r["ok"]
                    if r["reason"]:
                        why[r["quantity"], r["reason"]] += 1
                    if not r["ok"]:
                        print("  СВЕРХ", r["id"], r["quantity"], r["delphi"][:25], r["ref"][:25], r.get("ratio"))
            print(f"stepq: вариантов {variants}, без статуса «установился» {unsettled} {dict(reasons)}")
            for q, (n, over, ratio) in sorted(tally.items()):
                print(f"  {q:8s} сверено {n:4d}, сверх {over}, наибольшее отношение {ratio:.3g}")
            for (q, r), n in sorted(why.items()):
                print(f"  пояснение {q}: {r} — {n}")
        if "steady" in parts:
            rows = [r for r in pool.imap(steady, FILES) if r]
            over = [r for r in rows if not r["ok"]]
            bad += len(over)
            good = [r for r in rows if isinstance(r["y"], list)]
            print(f"steady: вариантов {len(rows)}, с пределом {len(good)}, ошибка — точный ноль у {sum(r.get('zero', False) for r in good)}, "
                  f"сверх {len(over)}, наибольшее отношение {max(r['ratio'] for r in rows):.3g}")
            for r in over:
                print("  СВЕРХ", r)
        if "gain" in parts:
            rows = [r for r in pool.imap(gain, FILES) if r]
            over = [r for r in rows if not r["ok"] or r.get("alien")]
            bad += len(over)
            print(f"gain: вариантов {len(rows)}, с границей {sum(r['gap'] > 0 or bool(r.get('bounds')) for r in rows)}, сверх {len(over)}, "
                  f"наибольшая |ΔA| {max(r['gap'] for r in rows):.3g}, |Δω| {max(r.get('omega', 0) for r in rows):.3g}, "
                  f"наибольшее отношение {max(r['ratio'] for r in rows):.3g} и {max(r.get('ratio_w', 0) for r in rows):.3g}")
            print("  схема оракула с A в запаздывании — не та система:", [(r["id"], r["alias"]) for r in rows if "alias" in r])
            for r in rows:
                if r.get("got") or r.get("unresolved") or r.get("error") or r in over:
                    print("  ", r["id"], "СВЕРХ" if r in over else "", "ядро", r.get("got"), "оракул", r.get("want"), "без ответа",
                          r.get("unresolved"), r.get("error") or "", r["main"] if r in over else "")
        if "model" in parts:
            rows = list(pool.imap(model, range(a.random)))
            done = [r for r in rows if not r["skip"]]
            over = [r for r in done if not r["ok"]]
            bad += len(over)
            worst = {}
            for r in done:
                for k, x in r["ratio"].items():
                    n, w = worst.get(k, (0, 0.0))
                    worst[k] = (n + 1, max(w, x))
            print(f"model: систем {len(done)}, пропущено {len(rows) - len(done)}, сверх {len(over)}; "
                  + ", ".join(f"{k}: {n}, до {w:.3g}" for k, (n, w) in worst.items()))
            for r in over:
                print("  СВЕРХ", r)
        if "locus" in parts:
            rows = [x for x in pool.imap(locus, range(a.loci), chunksize=20) if not x["skip"]]
            over = [x for x in rows if x["bad"]]
            bad += len(over)
            for kind in KINDS:
                part = [x for x in rows if x["kind"] == kind]
                total = {k: sum(x[k] for x in part) for k in ("events", "found", "warned", "false_gap", "refused")}
                print(f"locus, {kind}: систем {len(part)}, пересечений {total['events']}, найдено {total['found']}, с предупреждением "
                      f"{total['warned']}, неверно {sum(len(x['bad']) for x in part)}, лишних предупреждений {total['false_gap']}, first() без числа {total['refused']}, "
                      f"|ΔA|/T до {max((x['ratio'] for x in part), default=0):.3g}")
            for x in over[:20]:
                print("  СВЕРХ", x["seed"], x["kind"], x["bad"])
        if "windows" in parts:
            tally, examples = collections.Counter(), []
            for part, found in pool.imap(windows, range(-(-a.windows // 50))):
                tally.update(part)
                examples += found
            share = (tally["неверно σ"] + tally["неверно tр"]) / max(1, tally["установился"])
            bad += (share > WINDOWS_LIMIT) + tally["σ = 0 по окну"]
            print(f"windows: {dict(sorted(tally.items()))}, доля неверных {share:.2%} при пределе {WINDOWS_LIMIT:.2%}")
            for x in examples[:10]:
                print("  неверно", x)
    print("Не прошло:", bad)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
