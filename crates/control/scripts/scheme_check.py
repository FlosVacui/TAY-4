"""Сверка сборки `tay4-control` с независимой моделью и оракулом (пары А и Б).

Модель — `tools/fixtures_check.py`: те же звенья и сборка на точных дробях
Python, написанные отдельно от ядра. Проверяется:

* пара А: многочлены 354 вариантов `fixtures` и случайных систем против точных
  дробей от тех же f64. ПД-1: T = c_n·u_d·M_k;
* пара Б: многочлены `fixtures/delphi` против ядра. ПД-1:
  T = 4u|x| + (u + u_E)·S_p + c_n·(u_d + u_E)·M_k. S_p — центральная разность в
  точных дробях с шагом 10⁻²⁰, как велит ПД-4. Заодно проверяется сама Delphi:
  её отклонение объясняется Extended и степенями τ в Double (`PadeMul`);
* значения каналов h, x, Φ, y/v в jω: прямая подстановка в mpmath, а у
  вариантов `fixtures` ещё и `python -m oracle freq`.

    python crates/control/scripts/scheme_check.py [--random N] [--seed S]

Код 0 — сверх допуска ничего нет.
"""
import argparse
import copy
import json
import random
import re
import struct
import subprocess
import sys
from decimal import Decimal
from fractions import Fraction as F
from math import factorial
from multiprocessing import Pool
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path[:0] = [str(ROOT), str(ROOT / "tools")]

import mpmath as mp  # noqa: E402

import fixtures_check as fc  # noqa: E402
from oracle.cli import run as oracle_run  # noqa: E402

# Таблица Паде порядков 2…10 — по формуле М-B-021, от старшей степени
fc.PADE = {v: [factorial(2 * v - k) // (factorial(k) * factorial(v - k)) for k in range(v, -1, -1)]
           for v in (2, 4, 6, 8, 10)}
U, UD, UE = F(1, 2**53), F(1, 2**104), F(1, 2**64)
NAMES = ("P13DC", "P14B0", "P1584", "P1658")
MAJ = {"P13DC": "M13", "P14B0": "M14", "P1584": "M1584", "P1658": "M1658"}
STEP = F(1, 10**20)
OMEGAS = (0.03, 0.7, 2.5, 31.0)
# Точки с большим ωτ: там видна ошибка константы 2π (предел М-B-050 — 2⁵⁰)
PHASES = (1e6, 1e9, 1e12, 1e15)
LINKS = "WRHG"
# Найденное ночью, проверяется всегда.
# Запуск 52708408101, зерно 2, S2781: 0,24836·τ⁴ = 20·τ³·0,0086926, коэффициент p⁵ числителя H
# вместе с дробью Паде — точный ноль в десятичных числах и −5·10⁻¹⁷ после их перевода в f64
FOUND = [{"id": "NIGHT-S2781", "elements": {
    "W": {"type": 15, "params": ["2.2", "2.0056", "2.37"]},
    "R": {"type": 3, "params": ["2.6238", "2.694"]},
    "H": {"type": 21, "params": [],
          "formula": "1.774*(0.07p+1)^2/((1.4733p+1)^3*(p^2+2.213*p+0.43))*exp(-0.7*p)"},
    "G": {"type": 1, "params": ["-2.1067"]},
}, "letters": {"A": "2.712"}, "pade": 4, "openpt": 1}]


def f64(h):
    return struct.unpack(">d", bytes.fromhex(h))[0]


def dd(p):
    return F(f64(p[0])) + F(f64(p[1]))


def as_f64(text):
    """Десятичный текст → точная запись ближайшего f64."""
    return format(Decimal(float(text)), "f")


NUMBER = re.compile(r"(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?")


def on_f64(v):
    """Вариант, где каждое число заменено точным значением своего f64."""
    v = copy.deepcopy(v)
    for e in v["elements"].values():
        e["params"] = [t if t in ("", "A", "B", "C", "D") else as_f64(t) for t in e["params"]]
        if "formula" in e:
            powers = re.split(r"(\^\s*\(?\s*\d+)", e["formula"])
            e["formula"] = "".join(
                s if s.startswith("^") else NUMBER.sub(lambda m: as_f64(m.group(0)), s)
                for s in powers)
    v["letters"] = {k: as_f64(t) for k, t in v["letters"].items()}
    return v


def without_cd(v):
    """C и D в линейной сборке — нули (М-B-014)."""
    v = copy.deepcopy(v)
    for k in ("C", "D"):
        if k in v["letters"]:
            v["letters"][k] = "0"
    return v


def shifted(v):
    """Варианты, где по одному числу сдвинуто на 1 ± 10⁻²⁰."""
    def number(t, s):
        return t and t not in ("A", "B", "C", "D") and F(t) != 0 and str(F(t) * (1 + s * STEP))
    places = []
    for k in LINKS:
        e = v["elements"].get(k)
        if not e:
            continue
        places += [(k, i) for i, t in enumerate(e["params"]) if number(t, 0)]
        if "formula" in e:
            spans = [m.span() for m in NUMBER.finditer(e["formula"])
                     if "^" not in e["formula"][max(0, m.start() - 2):m.start()]]
            places += [(k, s) for s in spans]
    places += [("letters", k) for k in v["letters"] if F(v["letters"][k]) != 0]
    for place, i in places:
        pair = []
        for s in (1, -1):
            w = copy.deepcopy(v)
            if place == "letters":
                w["letters"][i] = number(w["letters"][i], s)
            elif isinstance(i, int):
                w["elements"][place]["params"][i] = number(w["elements"][place]["params"][i], s)
            else:
                t = w["elements"][place]["formula"]
                x = F(t[i[0]:i[1]]) * (1 + s * STEP)
                # деление точнее 60 знаков не нужно: сдвиг 10⁻²⁰
                x = format(Decimal(x.numerator * 10**60 // x.denominator).scaleb(-60), "f")
                w["elements"][place]["formula"] = t[:i[0]] + x + t[i[1]:]
            pair.append(w)
        yield pair


class Tally:
    def __init__(self):
        self.rows, self.bad = {}, []

    def add(self, kind, error, tolerance, what):
        ratio = float(error / tolerance) if tolerance else (0.0 if error == 0 else float("inf"))
        n, worst = self.rows.get(kind, (0, 0.0))
        self.rows[kind] = (n + 1, max(worst, ratio))
        if ratio > 1:
            self.bad.append((kind, what, ratio))

    def merge(self, other):
        for kind, (n, worst) in other.rows.items():
            m, w = self.rows.get(kind, (0, 0.0))
            self.rows[kind] = (n + m, max(worst, w))
        self.bad += other.bad


def link_majorant(tf, pade):
    """Мажоранты числителя и знаменателя звена. У звена с запаздыванием — произведение
    модулей n(p) и дроби Паде (М-B-040, п. 6: формулы М-B-022 по модулям), а не модуль
    произведения: в нём слагаемые могли сократиться, и допуск стал бы нулевым."""
    n, d = ([abs(x) for x in tf[c]] for c in ("num", "den"))
    if tf["tau"] != 0:
        q = [abs(x) for x in fc.pade_poly(pade, tf["tau"])]
        n, d = fc.pmul(n, q), fc.pmul(d, q)
    return [F(0)] * (len(d) - len(n)) + n, d


def majorants(model, pade):
    """Мажоранты М-B-040 точно: сборка по модулям."""
    ab = {k: link_majorant(model["links"][k], pade) for k in LINKS}
    mul = fc.pmul
    (rn, rd), (wn, wd), (hn, hd), (gn, gd) = (ab[k] for k in "RWHG")
    p0, pg = mul(mul(mul(rd, wd), hd), gd), mul(mul(mul(rn, gn), hd), wd)
    ph, pf = mul(mul(mul(rn, wn), hn), gd), mul(mul(mul(rn, wn), gd), hd)
    return p0, pg, ph, pf


def poly_tolerance(model, openpt, pade):
    p0, pg, ph, pf = majorants(model, pade)
    d = fc.padd(fc.padd(p0, pg), ph)
    if openpt == 1:
        return {"P13DC": ph, "P14B0": fc.padd(p0, pg), "P1584": d, "P1658": pf}
    return {"P13DC": fc.padd(ph, pg), "P14B0": p0, "P1584": d, "P1658": pf}


def check_polys(tally, v, row):
    model = fc.build_model(on_f64(without_cd(v)))
    n = model["order"]
    tally.add("порядок", abs(row["order"] - n), 0, v["id"])
    m = poly_tolerance(model, v["openpt"], v["pade"])
    cn = 8 * (n + 1)
    for q in NAMES:
        for i, (g, x) in enumerate(zip(row[q], model[q], strict=True)):
            tally.add("А: многочлены", abs(dd(g) - x), cn * UD * m[q][i], f"{v['id']} {q}[{i}]")


def rounded(x, bits):
    """Ближайшее число с мантиссой в bits бит, половина — к чётному."""
    if x == 0:
        return x
    k = 0
    while abs(x) >= 2**bits:
        x, k = x / 2, k + 1
    while abs(x) < 2**(bits - 1):
        x, k = x * 2, k - 1
    return round(x) * F(2)**k


def delphi_pade(order, x):
    """Дробь Паде Delphi: `Clsyst.pas`, PadeMul. τ и его степени — Double, хотя
    остальной счёт в Extended: c1 := c1 * x."""
    x, power, out = rounded(rounded(x, 64), 53), F(1), []
    for a in reversed(fc.PADE[order]):
        out.append(a * power)
        power = rounded(rounded(power * x, 64), 53)
    return out[::-1]


def delphi_model(v):
    exact, fc.pade_poly = fc.pade_poly, delphi_pade
    try:
        return fc.build_model(v)
    finally:
        fc.pade_poly = exact


def check_delphi(tally, v, row):
    """Пара Б с точной S_p. Округление степеней τ до Double в Delphi считается
    отдельной моделью и вычитается: допуск от него не растёт."""
    fx = json.loads((ROOT / f"fixtures/delphi/{v['id']}.json").read_text(encoding="utf-8"))
    values = fc.vals(fx)
    model = fc.build_model(v)
    theirs = delphi_model(v)
    n, m = model["order"], poly_tolerance(model, v["openpt"], v["pade"])
    pairs = [[fc.build_model(w) for w in pair] for pair in shifted(v)]
    for q in NAMES:
        delphi = values[("scheme", q)]
        for i, g in enumerate(row[q]):
            x = dd(g)
            sp = sum(abs(a[q][i] - b[q][i]) for a, b in pairs) / (2 * STEP)
            t = 4 * U * abs(x) + (U + UE) * sp + 8 * (n + 1) * (UD + UE) * m[q][i]
            tally.add("Б: многочлены", abs(x - delphi[str(i)] + theirs[q][i] - model[q][i]), t,
                      f"{v['id']} {q}[{i}]")
            own = 4 * UE * abs(x) + UE * sp + 8 * (n + 1) * UE * m[q][i]
            tally.add("Delphi против своей модели", abs(delphi[str(i)] - theirs[q][i]), own,
                      f"{v['id']} {q}[{i}]")


def to_mpc(z):
    re_, im, e = z
    one = lambda p: mp.mpf(f64(p[0])) + mp.mpf(f64(p[1]))  # noqa: E731
    return mp.mpc(one(re_), one(im)) * mp.mpf(2)**e


def q2m(x):
    return mp.mpf(x.numerator) / x.denominator


def horner(p, w):
    z, b = mp.mpc(0), mp.mpf(0)
    for c in p:
        z, b = z * mp.mpc(0, w) + q2m(c), b * w + abs(q2m(c))
    return z, b


def channels(model, w, pade):
    """Каналы h, x, Φ, y/v(R), y/v(N): значение и κ_c по сомножителям и слагаемым."""
    val, kap, e = {}, {}, {}
    for k in LINKS:
        n, d = model["padded"][k] if pade else (model["links"][k]["num"], model["links"][k]["den"])
        for name, p in (("n" + k, n), ("d" + k, d)):
            val[name], b = horner(p, w)
            kap[name] = b / abs(val[name]) if val[name] else mp.mpf(0)
        tau = mp.mpf(0) if pade else q2m(model["links"][k]["tau"])
        e[k] = mp.exp(mp.mpc(0, -w * tau))

    def term(names, delays=""):
        z = mp.mpc(1)
        for x in names:
            z *= val[x]
        for k in delays:
            z *= e[k]
        return z, sum(kap[x] for x in names) + len(names)

    t0 = term(("dH", "dW", "dR", "dG"))
    tg = term(("dH", "dW", "nR", "nG"), "G")
    th = term(("dG", "nR", "nW", "nH"), "WH")
    tf = term(("dG", "nR", "nW", "dH"), "W")
    tv = term(("nW", "dR", "dG", "dH"), "W")

    def ratio(num, den):
        def total(terms):
            s = sum(t[0] for t in terms)
            return s, sum(abs(t[0]) * t[1] for t in terms) / abs(s) if s else mp.mpf(0)
        (n, kn), (d, kd) = total(num), total(den)
        return n / d, kn + kd

    loop = [t0, tg, th]
    return [ratio([th], [t0, tg]), ratio([th, tg], [t0]), ratio([tf], loop),
            ratio([tv], loop), ratio([tf], loop)]


def far_omegas(v):
    """Частоты, при которых ωτ наибольшей задержки равно PHASES."""
    model = fc.build_model(on_f64(without_cd(v))) if v["id"][0] in "SN" else None
    tau = max((model["links"][k]["tau"] for k in LINKS), default=0) if model else 0
    return tuple(x / float(tau) for x in PHASES) if tau else ()


def check_points(tally, v, row, with_oracle):
    model = fc.build_model(on_f64(without_cd(v)))
    delayed = any(model["links"][k]["tau"] != 0 for k in LINKS)
    for p in row["points"]:
        w = mp.mpf(f64(p["omega"]))
        for kind in ("exact", "pade"):
            got = p[kind] + (p["v"] if kind == "exact" else [])
            want = channels(model, w, kind == "pade")
            for c, g, (z, kappa) in zip("hxФRN", got, want, strict=False):
                what = f"{v['id']} {kind} {c} ω={mp.nstr(w, 6)}"
                if g["value"] is None or not g["phase"]:
                    tally.add("jω: признаки", 1, 0, what)
                    continue
                # cos и sin считаются в f64 (М-B-050): тогда u_w = u
                uw = q2m(U if delayed and kind == "exact" else UD)
                t = 4 * q2m(U) * abs(z) + 8 * (model["order"] + 1) * uw * kappa * abs(z)
                far = ", ωτ от 10⁶" if w > 1000 and kind == "exact" else ""
                tally.add(f"А: jω, {kind}{far}", abs(to_mpc(g["value"]) - z), t, what)
    if with_oracle:
        sch = fc.oracle_scheme(model, False)
        omega = [str(F(f64(p["omega"]))) for p in row["points"]]
        for c, name in enumerate(("h", "x", "phi")):
            r = oracle_run("freq", {"scheme": sch, "channel": name, "omega": omega, "dps": 30})
            for p, x in zip(row["points"], r["points"], strict=True):
                if x.get("U") is None:
                    continue
                z = mp.mpc(fc.num(x["U"]), fc.num(x["V"]))
                want, kappa = channels(model, mp.mpf(f64(p["omega"])), False)[c]
                uw = q2m(U if delayed else UD)
                t = 4 * q2m(U) * abs(want) + 8 * (model["order"] + 1) * uw * kappa * abs(want)
                tally.add("А: jω, оракул", abs(to_mpc(p["exact"][c]["value"]) - z), t,
                          f"{v['id']} {name}")


def random_variant(r, i):
    """Случайная система: все типы звеньев, τ, буквы, порядок Паде, точка h/x."""
    num = lambda a=0.05, b=3.0: repr(round(r.uniform(a, b), r.randint(1, 4)) or a)  # noqa: E731
    count = {1: 1, 2: 4, 3: 2, 4: 5, 5: 4, 6: 2, 7: 4, 8: 5, 9: 7, 10: 1, 11: 1, 13: 1, 14: 2,
             15: 3, 16: 2, 17: 2, 18: 3, 19: 4, 20: 2}

    def element(types, delay_free=False):
        t = r.choice(types)
        if t == 21:
            text = (f"{num()}*({num()}p+1)^{r.randint(0, 2)}/(({num()}p+1)^{r.randint(2, 6)}"
                    f"*(p^2+{num()}*p+{num()}))")
            if not delay_free and r.random() < 0.6:
                text += f"*exp(-{num()}*p)"
            return {"type": 21, "params": [], "formula": text}
        if t == 12:
            q = r.randint(2, 9)
            b = [num() if k >= 9 - q + 1 and r.random() < 0.6 else "0" for k in range(9)]
            a = ["0"] * (9 - q) + [num() for _ in range(q + 1)]
            return {"type": 12, "params": [num(), *b[:8], num(), *a]}
        p = [num() for _ in range(count[t])]
        if t != 2 and r.random() < 0.2:
            p[0] = "A"
        if t in (1, 3, 5) and r.random() < 0.2:
            p[0] = "-" + num()
        return {"type": t, "params": p}

    v = {"id": f"S{i:04}", "elements": {
        "W": element([3, 4, 5, 8, 9, 10, 12, 13, 15, 16, 21]),
        "R": element([1, 2, 3, 6, 7, 10, 14, 17, 18, 19, 21], True),
        "H": element([1, 3, 10, 18, 20, 21]),
        "G": element([1, 3, 5, 10, 11, 14, 17, 20]),
    }, "letters": {"A": num()}, "pade": r.choice([2, 4, 6, 8, 10]), "openpt": r.choice([1, 2])}
    return v


def check(job):
    """Один вариант: все проверки."""
    v, row, known = job
    mp.mp.dps = 60
    tally = Tally()
    if "error" in row:
        return tally
    check_polys(tally, v, row)
    # Значения Delphi у вариантов с C и D — не эталон (DISCREPANCIES.md)
    if known and v["id"] not in ("X031", "X032"):
        check_delphi(tally, v, row)
    if v["id"] != "X031":       # W = C/(…) = 0: каналы нулевые
        check_points(tally, v, row, known)
    return tally


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--random", type=int, default=300)
    ap.add_argument("--seed", type=int, default=52)
    ap.add_argument("--jobs", type=int, default=4)
    a = ap.parse_args()
    fixtures = json.loads((ROOT / "fixtures/variants.json").read_text(encoding="utf-8"))["variants"]
    r = random.Random(a.seed)
    variants = fixtures + FOUND + [random_variant(r, i) for i in range(a.random)]
    for v in variants:
        v["omega"] = OMEGAS + far_omegas(v)
    out = ROOT / "target" / "scheme_check"
    out.mkdir(parents=True, exist_ok=True)
    (out / "variants.json").write_text(json.dumps({"variants": variants}), encoding="utf-8")
    cmd = ["cargo", "run", "--locked", "--release", "-q", "-j", "4", "-p", "tay4-control",
           "--example", "scheme_dump", "--", str(out / "variants.json")]
    dump = subprocess.run(cmd, cwd=ROOT, check=True, capture_output=True, text=True,
                          encoding="utf-8").stdout
    rows = [json.loads(line) for line in dump.splitlines()]
    known = {v["id"] for v in fixtures}
    tally, refused = Tally(), {}
    for v, row in zip(variants, rows, strict=True):
        assert v["id"] == row["id"]
        if "error" in row:
            refused.setdefault(row["error"], []).append(v["id"])
    with Pool(a.jobs) as pool:
        jobs = [(v, row, v["id"] in known) for v, row in zip(variants, rows, strict=True)]
        for one in pool.imap(check, jobs, chunksize=4):
            tally.merge(one)
    print("| Величина | Число | Худшее отношение к допуску |\n|---|---|---|")
    for kind, (n, worst) in tally.rows.items():
        print(f"| {kind} | {n} | {worst:.3f} |")
    print("\nОтказы:", {k: (len(i), i[:6]) for k, i in refused.items()})
    for kind, what, ratio in tally.bad[:20]:
        print(f"СВЕРХ ДОПУСКА {kind}: {what}, {ratio:.3g}")
    print(f"\nСверх допуска: {len(tally.bad)} из {sum(n for n, _ in tally.rows.values())}")
    return 1 if tally.bad else 0


if __name__ == "__main__":
    sys.exit(main())
