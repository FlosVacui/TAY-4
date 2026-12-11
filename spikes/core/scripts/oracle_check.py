"""Сверка контрольных величин наброска ядра с оракулом mpmath (п. 6).

Читает JSON программы `control`, для каждой величины вызывает
`python -m oracle <команда>` с теми же точными входами (двоичные значения
f64 и double-double передаются точными дробями p/q, ρ_вх = 0, пара А) и
сравнивает по политике допусков docs/testing/tolerances.md:

* корни — ПД-17 (простой корень), упрощённая ПД-18 для групп;
* U, V, L, φ — ПД-1, ПД-10 со строками таблицы 5.1;
* Раус — Д-Т;
* процесс без реле — вне tolerances.md: член округлений 2k·u·Y и ошибка
  метода РК4, оценённая по Ричардсону (шаг h и h/2), с запасом 2. В политике
  для РК4 против mpmath строки нет; на этапе 5 — сверка с моделью того же
  метода (пара В).

c_n = 8(n + 1), u_d = 2⁻¹⁰⁴ (tolerances.md, раздел 2).

f64 и double-double проверяются отдельно (u_w = u или u_d).

    python scripts/oracle_check.py control.json [--json итог.json]
"""
import argparse
import json
import math
import os
import subprocess
import sys
from fractions import Fraction
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]   # корень TAY-4
U = 2.0 ** -53
UD = 2.0 ** -104          # u_d «с запасом», tolerances.md, раздел 2


def c_n(n):
    """Множитель накопления округлений, tolerances.md, раздел 2."""
    return 8 * (n + 1)
PY = sys.executable


def frac(x):
    return str(Fraction(x))


def dd_frac(p):
    return str(Fraction(p[0]) + Fraction(p[1]))


def oracle(cmd, req):
    r = subprocess.run([PY, "-m", "oracle", cmd, "-"], input=json.dumps(req), cwd=ROOT,
                       capture_output=True, text=True, encoding="utf-8", timeout=3600)
    if r.returncode != 0:
        raise RuntimeError(f"oracle {cmd}: {r.stderr[-2000:]}")
    return json.loads(r.stdout)


def cx(z):
    return complex(float(z["re"]), float(z["im"]))


def horner_abs(coef, x):
    """B(x) = Σ|a_k| x^{n-k} для x ≥ 0."""
    s = 0.0
    for c in coef:
        s = s * x + abs(c)
    return s


# ------------------------------------------------------------ корни

def check_roots(item, rec):
    coef = [p[0] + p[1] for p in item["coef"]]
    # снять старшие нули
    while len(coef) > 1 and coef[0] == 0:
        coef.pop(0)
    poly = [dd_frac(p) for p in item["coef"]]
    while len(poly) > 1 and Fraction(poly[0]) == 0:
        poly.pop(0)
    n = len(coef) - 1
    o = oracle("roots", {"dps": 30, "poly": poly})
    ref = []
    for r in o["roots"]:
        for _ in range(int(r["mult"])):
            ref.append((cx(r["z"]), int(r["mult"])))
    a0 = abs(coef[0])

    def s_c(i):
        z = ref[i][0]
        prod = 1.0
        for j, (w, _) in enumerate(ref):
            if j != i:
                d = abs(z - w)
                prod *= d if d > 0 else float("nan")
        return horner_abs(coef, abs(z)) / (a0 * prod)

    out = []
    for path, uw in (("dd", UD), ("f64", U)):
        got = [complex(a, b) for a, b in item[path]]
        if len(got) != len(ref):
            out.append({"path": path, "ok": False, "why": f"число корней {len(got)} ≠ {len(ref)}"})
            continue
        # допуски простых корней; кратные (mult > 1) и пересекающиеся — группы
        extra = U if path == "f64" else 0.0   # округление входа f64-пути
        tol = []
        for i, (z, m) in enumerate(ref):
            sc = s_c(i) if m == 1 else float("nan")
            tol.append(4 * U * abs(z) + (c_n(n) * uw + extra) * sc)
        # группы по пересечению кругов
        grp = list(range(len(ref)))
        def find(i):
            while grp[i] != i:
                i = grp[i]
            return i
        for i in range(len(ref)):
            for j in range(i + 1, len(ref)):
                ti, tj = tol[i], tol[j]
                if not (math.isfinite(ti) and math.isfinite(tj)) or abs(ref[i][0] - ref[j][0]) <= ti + tj:
                    if abs(ref[i][0] - ref[j][0]) <= max(ti, tj, 0) * 1e3 or ref[i][1] > 1:
                        grp[find(i)] = find(j)
        groups = {}
        for i in range(len(ref)):
            groups.setdefault(find(i), []).append(i)
        # жадное сопоставление
        pairs = sorted((abs(g - ref[j][0]), i, j) for i, g in enumerate(got) for j in range(len(ref)))
        ug, ur, match = set(), set(), {}
        for d, i, j in pairs:
            if i not in ug and j not in ur:
                ug.add(i); ur.add(j); match[j] = i
        worst = 0.0
        ok = True
        details = []
        for gid, members in groups.items():
            if len(members) == 1:
                j = members[0]
                err = abs(got[match[j]] - ref[j][0])
                ratio = err / tol[j] if tol[j] > 0 else (0.0 if err == 0 else float("inf"))
                worst = max(worst, ratio)
                if not ratio <= 1.0:
                    ok = False
                    details.append({"ref": str(ref[j][0]), "got": str(got[match[j]]), "err": err, "tol": tol[j]})
            else:
                # ПД-18 упрощённо: центр группы и радиус R_μ
                mu = len(members)
                c = sum(ref[j][0] for j in members) / mu
                cg = sum(got[match[j]] for j in members) / mu
                prod = 1.0
                for j, (w, _) in enumerate(ref):
                    if j not in members:
                        prod *= abs(c - w)
                spread = max(abs(ref[j][0] - c) for j in members)
                r_mu = spread + ((c_n(n) * uw + extra) * horner_abs(coef, abs(c) + spread) / (a0 * prod)) ** (1.0 / mu)
                inside = sum(1 for j in members if abs(got[match[j]] - c) <= r_mu)
                # центр: допуск — тот же R_μ/μ + 4u|c| (грубо, вместо T(c) таблицы 5.1)
                cen_ok = abs(cg - c) <= 4 * U * abs(c) + r_mu / mu
                gratio = max(abs(got[match[j]] - c) / r_mu for j in members)
                worst = max(worst, gratio)
                if inside != mu or not cen_ok:
                    ok = False
                    details.append({"group": str(c), "mu": mu, "inside": inside, "R": r_mu})
        n_groups = sum(1 for m in groups.values() if len(m) > 1)
        out.append({"path": path, "ok": ok, "worst_ratio": worst, "n": len(ref), "groups": n_groups,
                    "details": details[:5]})
    rec.append({"kind": "roots", "name": item["name"], "stage": item["stage"], "checks": out})


# ------------------------------------------------------------ частоты

def check_freq(fr, rec):
    num = [p[0] + p[1] for p in fr["num"]]
    den = [p[0] + p[1] for p in fr["den"]]
    req = {"dps": 30, "num": [dd_frac(p) for p in fr["num"]], "den": [dd_frac(p) for p in fr["den"]],
           "omega": [frac(p["omega"]) for p in fr["points"]]}
    o = oracle("freq", req)
    nc = len(den) - 1
    for p, q in zip(fr["points"], o["points"]):
        w = p["omega"]
        jw = complex(0, w)
        nv = sum(c * jw ** (len(num) - 1 - k) for k, c in enumerate(num))
        dv = sum(c * jw ** (len(den) - 1 - k) for k, c in enumerate(den))
        kappa = horner_abs(num, w) / abs(nv) + horner_abs(den, w) / abs(dv)
        ref = {"L": float(q["L"]), "phi": float(q["phi_deg"]), "U": float(q["U"]), "V": float(q["V"])}
        A = math.hypot(ref["U"], ref["V"])
        for path, uw in (("dd", UD), ("f64", U)):
            L, phi, Uv, Vv = p[path]
            t = {
                "L": 4 * U * abs(ref["L"]) + 8.686 * (4 * U + c_n(nc) * uw * kappa),
                # фаза считается по корням, округлённым до f64, и atan2 в f64:
                # её рабочая точность u на обоих путях
                "phi": 180 / math.pi * (4 * U * abs(math.radians(ref["phi"])) + c_n(nc) * U * kappa),
                "U": 4 * U * abs(ref["U"]) + c_n(nc) * uw * A * kappa,
                "V": 4 * U * abs(ref["V"]) + c_n(nc) * uw * A * kappa,
            }
            got = {"L": L, "phi": phi, "U": Uv, "V": Vv}
            for k in ("L", "phi", "U", "V"):
                err = abs(got[k] - ref[k])
                rec.append({"kind": "freq", "name": f"{k}(ω={w:g})", "path": path,
                            "ok": err <= t[k], "ratio": err / t[k] if t[k] else 0.0,
                            "err": err, "tol": t[k]})


# ------------------------------------------------------------ Раус

def check_routh(items, rec):
    for it in items:
        poly = [frac(x) for x in it["coef"]]
        while len(poly) > 1 and Fraction(poly[0]) == 0:
            poly.pop(0)
        o = oracle("routh", {"poly": poly})
        ok = (it["right"], it["axis"]) == (o["n_right"], o["n_imag"])
        rec.append({"kind": "routh", "name": it["name"], "path": "exact", "ok": ok,
                    "got": [it["right"], it["axis"]], "ref": [o["n_right"], o["n_imag"]], "sturm": it["sturm"]})


# ------------------------------------------------------------ процесс

def check_process(pr, rec):
    n = list(pr["num"])
    d = list(pr["den"])
    while n and n[0] == 0:
        n.pop(0)
    # Φ = n/(d + n)
    den = [Fraction(x) for x in d]
    off = len(d) - len(n)
    for i, c in enumerate(n):
        den[off + i] += Fraction(c)
    T, N = pr["T"], pr["N"]
    times = [str(Fraction(T) * k / N) for k in pr["k"]]
    o = oracle("step", {"dps": 30, "num": [frac(x) for x in n], "den": [str(x) for x in den], "times": times})
    ymax = pr["ymax"]
    for k, y, y2, c in zip(pr["k"], pr["y"], pr["y_half"], o["curve"]):
        ref = float(c["h"])
        e_m = 2 * abs(y - y2) * 16 / 15          # Ричардсон, запас 2
        tol = 4 * U * abs(ref) + 2 * k * U * ymax + e_m
        err = abs(y - ref)
        rec.append({"kind": "process", "name": f"y(t={float(Fraction(T) * k / N):g})", "path": "f64",
                    "ok": err <= tol, "ratio": err / tol, "err": err, "tol": tol, "E_m": e_m})


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("control")
    ap.add_argument("--json", default=None)
    ap.add_argument("--skip", default="", help="через запятую имена корней, которые пропустить")
    a = ap.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    data = json.loads(Path(a.control).read_text(encoding="utf-8"))
    skip = set(filter(None, a.skip.split(",")))
    rec = []
    for it in data["roots"]:
        if it["name"] in skip:
            continue
        check_roots(it, rec)
        print("корни", it["name"], "готово", flush=True)
    check_freq(data["freq"], rec)
    check_routh(data["routh"], rec)
    check_process(data["process"], rec)
    # итог
    n_vals = 0
    bad = []
    info = []
    lines = []
    for r in rec:
        if r["kind"] == "roots":
            for c in r["checks"]:
                n_vals += c.get("n", 0)
                lines.append(f"roots {r['name']:9} {c['path']:4} стадия {r['stage']} ok={c['ok']} "
                             f"худшее отношение {c.get('worst_ratio', float('nan')):.3g} групп {c.get('groups', 0)}")
                if not c["ok"]:
                    # путь «только f64» спецификацией не предусмотрен (корни
                    # считаются в double-double): его отказ — справка, не ошибка
                    (info if c["path"] == "f64" else bad).append(
                        (r["name"], c["path"], c.get("details") or c.get("why")))
        else:
            n_vals += 1
            lines.append(f"{r['kind']:7} {r['name']:16} {r['path']:5} ok={r['ok']} "
                         + (f"отношение {r['ratio']:.3g}" if "ratio" in r else f"{r.get('got')} / {r.get('ref')}"))
            if not r["ok"]:
                bad.append((r["kind"], r["name"], r["path"]))
    if a.json:
        Path(a.json).write_text(json.dumps(rec, ensure_ascii=False, indent=1), encoding="utf-8")
    print("\n".join(lines))
    print(f"величин: {n_vals}, не прошли: {len(bad)}; справочно (корни только в f64): {len(info)}")
    for b in bad:
        print("  ", b)
    for b in info:
        print("   справка:", b)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
