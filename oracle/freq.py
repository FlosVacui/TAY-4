"""Частотные характеристики подстановкой p = jω.

Модуль A(ω) = |W(jω)|, L = 20 lg A, U = Re W, V = Im W.

Фаза — развёрнутая, от низких частот. Для W = N/D·e^{−τp}:
    φ(ω) = arg n_0 − arg d_0 + sum_zeros arg(jω − z) − sum_poles arg(jω − p) − ωτ,
где каждое слагаемое берётся непрерывным при ω > 0:
  Re z < 0:  atan2(ω − Im z, −Re z)            (−π/2 … π/2);
  Re z > 0:  atan2(Im z − ω, Re z) + π         (π/2 … 3π/2);
  z = jb:    +π/2 при ω > b, −π/2 при ω < b    (скачок на π при ω = b).
Затем фаза сдвигается на 2πk так, чтобы при ω → 0+ она равнялась
−k_и·90° (k_и — число интеграторов минус число нулей в нуле) для
положительного статического коэффициента и −k_и·90° − 180° для
отрицательного. Это соглашение «отставание от нуля»; оно записано в README.
Проверка: φ сравнивается с главным значением arg W(jω) по модулю 2π.

Частота среза — корни |N(jω)|² − |D(jω)|² = 0, многочлен от u = ω², точно
(запаздывание модуль не меняет). Частота ω₁₈₀ без запаздывания — корни
Im(N(jω) D(−jω)) = 0 (точный многочлен от u), с запаздыванием — по сетке
и уточнением. Показатель колебательности M = max|Φ(jω)|/|Φ(0)| — по корням
производной |Φ|² (точный многочлен от u).

Источник: Бесекерский, Попов, гл. 4, 6, 8; Воронов «Теория автоматического
управления», т. 1.
"""
from __future__ import annotations

from fractions import Fraction

from mpmath import mp, mpf, mpc

from . import poly as P
from . import roots as Rt
from .common import frac_to_mp, to_frac, twice, floor_err, check_deadline, spend, GUARD, EXTRA
from .scheme import QuasiRational


class RationalDelay:
    """W(p) = num/den · e^{−τp} с точными коэффициентами."""

    def __init__(self, num, den, tau=Fraction(0)):
        self.num = P.frac(num)
        self.den = P.frac(den)
        self.tau = Fraction(tau)
        self._roots = None

    @staticmethod
    def of(q):
        if isinstance(q, RationalDelay):
            return q
        if isinstance(q, QuasiRational):
            if not q.is_rational_delay():
                raise ValueError("нужна функция вида N/D·e^{−τp}")
            n, d, t = q.as_rational_delay()
            return RationalDelay(n, d, t)
        if hasattr(q, "num") and hasattr(q, "den"):
            return RationalDelay(q.num, q.den, getattr(q, "tau", 0))
        raise TypeError("не передаточная функция")

    def value(self, w):
        s = mpc(0, w)
        return (P.evalp(P.to_mp(self.num), s) / P.evalp(P.to_mp(self.den), s)
                * mp.exp(-frac_to_mp(self.tau) * s))

    def roots(self):
        if self._roots is None or self._roots[0] != mp.prec:
            self._roots = (mp.prec, Rt._roots_core(self.num) if P.deg(self.num) > 0 else [],
                           Rt._roots_core(self.den) if P.deg(self.den) > 0 else [])
        return self._roots[1], self._roots[2]

    def static_info(self):
        """(k_и, знак статического коэффициента)."""
        n, d = list(self.num), list(self.den)
        zn = 0
        while len(n) > 1 and n[-1] == 0:
            n.pop()
            zn += 1
        zd = 0
        while len(d) > 1 and d[-1] == 0:
            d.pop()
            zd += 1
        k = zd - zn
        sgn = 1 if (n[-1] > 0) == (d[-1] > 0) else -1
        return k, sgn

    def phase(self, w):
        """Развёрнутая фаза, рад."""
        w = mpf(w)
        rn, rd = self.roots()
        raw = mp.arg(frac_to_mp(self.num[0])) - mp.arg(frac_to_mp(self.den[0]))
        raw0 = raw
        for d in rn:
            raw += d["mult"] * _root_arg(d["z"], w)
            raw0 += d["mult"] * _root_arg0(d["z"])
        for d in rd:
            raw -= d["mult"] * _root_arg(d["z"], w)
            raw0 -= d["mult"] * _root_arg0(d["z"])
        k, sgn = self.static_info()
        want0 = -k * mp.pi / 2 - (mp.pi if sgn < 0 else 0)
        shift = 2 * mp.pi * mp.nint((want0 - raw0) / (2 * mp.pi))
        return raw + shift - w * frac_to_mp(self.tau)


def _root_arg(z, w):
    if z.real < 0:
        return mp.atan2(w - z.imag, -z.real)
    if z.real > 0:
        return mp.atan2(z.imag - w, z.real) + mp.pi
    return mp.pi / 2 if w > z.imag else -mp.pi / 2


def _root_arg0(z):
    if z.real < 0:
        return mp.atan2(-z.imag, -z.real)
    if z.real > 0:
        return mp.atan2(z.imag, z.real) + mp.pi
    return mp.pi / 2 if z.imag <= 0 else -mp.pi / 2


# ------------------------------------------------------------ точка

def _point(W, w):
    # ω — точная дробь: в mpf она переводится здесь, при рабочей точности
    if not isinstance(w, (mpf, mpc)):
        w = frac_to_mp(to_frac(w))
    v = W.value(w)
    ph = W.phase(w)
    A = abs(v)
    # согласованность развёрнутой фазы с главным значением
    dif = ph - mp.arg(v)
    dif = dif - 2 * mp.pi * mp.nint(dif / (2 * mp.pi))
    return {"omega": mpf(w), "U": v.real, "V": v.imag, "A": A,
            "L": 20 * mp.log10(A) if A > 0 else -mp.inf,
            "phi_deg": ph * 180 / mp.pi, "phase_check": abs(dif)}


def point(W, w, dps=50):
    """W(jω): U, V, A, L (дБ), φ (град, развёрнутая), с погрешностями."""
    W = RationalDelay.of(W)
    # строка, дробь, целое или число JSON (float — по кратчайшей записи)
    w = w if isinstance(w, mpf) else to_frac(w)
    r, d = twice(_point, dps, W, w)
    if P.is_zero(W.num):
        # у тождественного нуля фазы нет: раньше здесь печаталась фаза знаменателя
        r["phi_deg"] = None
        r["message"] = "передаточная функция тождественно равна нулю: фазы нет"
        r["err"] = {k: floor_err(r[k], mpf(0), dps) for k in ("U", "V", "A", "L")}
        return r
    err = {}
    for k in ("U", "V", "A", "L", "phi_deg"):
        e = d[k] if d and d.get(k) is not None else mpf(0)
        if k == "phi_deg":
            e = e + r["phase_check"] * 180 / mp.pi
        err[k] = floor_err(r[k], e, dps)
    r["err"] = err
    return r


def _start_phase(terms):
    """(члены без общего e^{−b s}, b, k, c_k): Σ = e^{−bs} s^k (c_k + …) в нуле."""
    terms = [(P.trim(p), t) for p, t in terms if not P.is_zero(p)]
    if not terms:
        raise ValueError("нулевая передаточная функция")
    b = min(t for _p, t in terms)
    terms = [(p, t - b) for p, t in terms]
    tc = _taylor_quasi(terms, TAYLOR_MAX)
    k = next((j for j, cj in enumerate(tc) if cj != 0), None)
    if k is None:
        raise ValueError(f"корень в нуле кратности больше {TAYLOR_MAX}")
    return terms, b, k, tc[k]


def _quasi_branch(q, ws):
    """Развёрнутая фаза в точках ws (дроби), рад, при SCAN_DPS знаках: нужна,
    чтобы выбрать ветвь. φ(0+) — то же соглашение, что у RationalDelay.phase;
    дальше φ = φ(0+) + Δarg N − Δarg D, приращения — строгим шагом (_ArgPath).
    Возвращает (фазы, причины): фаза None — до точки не дойти, причина —
    почему (ON_AXIS, NO_STEPS, …)."""
    ends = [_start_phase(q.num), _start_phase(q.den)]
    (_n, bn, kn, cn), (_d, bd, kd, cd) = ends
    k = kd - kn
    out, why = {}, {}
    with mp.workdps(SCAN_DPS):
        phi0 = -k * mp.pi / 2 - (mp.pi if (cn > 0) != (cd > 0) else 0)
        stops = sorted({w for w in ws if w > 0})
        inc = []
        for terms, _b, kk, ck in ends if stops else []:
            path = _ArgPath(terms, kk, ck)
            xs = [frac_to_mp(w) for w in stops]
            # начальный шаг: на нём |ΔE| заведомо меньше |E(0)|
            h0 = mpf(0) if kk else xs[-1]
            while h0 and h0 * path.M1(h0) > abs(path.ck):
                h0 /= 2
            top = 1 / (8 * path.tau) if path.tau else mp.inf
            inc.append(path.walk(xs, lambda a: min(top, max(h0, a / 4)),
                                 mpf(10) ** -20 * xs[-1]))
        for i, w in enumerate(stops):
            stuck = [reason for done, reason in inc if len(done) <= i]
            if stuck:
                why[w] = stuck[0]
            else:
                out[w] = phi0 + inc[0][0][i][0] - inc[1][0][i][0] - frac_to_mp((bn - bd) * w)
    return [phi0 if w == 0 else out.get(w) for w in ws], [why.get(w) for w in ws]


def points_quasi(q, ws, dps=50, near=None):
    """То же, что point, для Σ N_k e^{−a_k p}/Σ D_k e^{−b_k p} (запаздывание
    внутри контура) в точках ws. Модуль и фаза — подстановкой p = jω, ветвь
    фазы — _quasi_branch. phase_check — расхождение с ней.

    near — фазы (рад или None) тех же точек у почти такой же системы: ветвь
    берётся ближайшая к ним, без хода от ω = 0 (возмущённые прогоны sens)."""
    q = _cancel_common(q)
    ws = [to_frac(w) for w in ws]
    if near is not None:
        branch, why = near, [None] * len(ws)
    elif all(P.is_zero(p) for p, _t in q.num):
        branch, why = [None] * len(ws), ["передаточная функция равна нулю"] * len(ws)
    else:
        branch, why = _quasi_branch(q, ws)

    def core(w, br):
        wm = frac_to_mp(w)
        v = q.value(mpc(0, wm))
        A = abs(v)
        ph = None
        if br is not None and A > 0:
            ph = mp.arg(v)
            ph += 2 * mp.pi * mp.nint((br - ph) / (2 * mp.pi))
        return {"omega": wm, "U": v.real, "V": v.imag, "A": A,
                "L": 20 * mp.log10(A) if A > 0 else -mp.inf,
                "phi_deg": None if ph is None else ph * 180 / mp.pi,
                "phase_check": None if ph is None else abs(ph - br)}

    out = []
    for w, br, reason in zip(ws, branch, why):
        r, d = twice(core, dps, w, br)
        r["err"] = {k: mpf(0) if r[k] is not None and mp.isinf(r[k]) else floor_err(r[k], d[k], dps)
                    for k in ("U", "V", "A", "L", "phi_deg") if r[k] is not None}
        if r["phi_deg"] is None and reason not in (None, ON_AXIS):
            r["message"] = f"фаза не посчитана: {reason}"
        elif r["phi_deg"] is None:
            r["message"] = ("фаза не определена: на [0, ω] есть нуль числителя или знаменателя "
                            "на мнимой оси или рядом с ней")
        out.append(r)
    return out


# -------------------------------------------- вещественные корни по u

def _positive_u_roots(pu):
    """Положительные вещественные корни точного многочлена от u."""
    if P.deg(pu) <= 0:
        return []
    out = []
    for d in Rt._roots_core(pu):
        z = d["z"]
        if z.imag == 0 and z.real > 0 and d["isolated"]:
            out.append((z.real, d["err"]))
    return sorted(out)


def _crossover(W):
    """Частоты среза |W(jω)| = 1."""
    pu = P.sub(P.mag2_u(W.num), P.mag2_u(W.den))
    return [(mp.sqrt(u), e / (2 * mp.sqrt(u))) for u, e in _positive_u_roots(pu)]


def _phase_crossover(W, wmax=None):
    """Частоты, где развёрнутая фаза равна −180°·(2k+1)."""
    out = []
    if W.tau == 0:
        pu = P.cross_im_u(W.num, W.den)
        for u, e in _positive_u_roots(pu):
            w = mp.sqrt(u)
            ph = W.phase(w) * 180 / mp.pi
            k = (ph + 180) / 360
            if abs(k - mp.nint(k)) < mpf(10) ** (-mp.dps // 2):
                out.append((w, e / (2 * w)))
        return out
    # с запаздыванием: сетка по lg ω и уточнение
    rn, rd = W.roots()
    scale = max([abs(d["z"]) for d in rn + rd if d["z"] != 0] + [mpf(1)])
    lo = mpf(10) ** -4 * min([abs(d["z"]) for d in rn + rd if d["z"] != 0] + [mpf(1)])
    hi = wmax or max(scale * 100, 200 / max(frac_to_mp(W.tau), mpf("1e-6")))
    N = 4000
    ws = [lo * (hi / lo) ** (mpf(i) / N) for i in range(N + 1)]

    def g(w, lev):
        return W.phase(w) * 180 / mp.pi - lev

    prev = None
    for i, w in enumerate(ws):
        if i % 16 == 0:
            spend()
        ph = W.phase(w) * 180 / mp.pi
        if prev is not None:
            pw, pph = prev
            a, b = sorted((pph, ph))
            kk = mp.ceil((a + 180) / 360)
            while -180 + 360 * kk <= b:
                lev = -180 + 360 * kk
                if a < lev <= b or a <= lev < b:
                    root = mp.findroot(lambda x: g(x, lev), (pw, w), solver="anderson")
                    out.append((root, mpf(10) ** (-mp.dps + 5) * root))
                kk += 1
        prev = (w, ph)
    return out


def _margins(W):
    cr = _crossover(W)
    pc = _phase_crossover(W)
    res = {"crossover": [], "phase_crossover": []}
    for w, e in cr:
        ph = W.phase(w) * 180 / mp.pi
        res["crossover"].append({"omega": w, "phi_deg": ph,
                                 "phase_margin_deg": 180 + ph, "err": e})
    for w, e in pc:
        A = abs(W.value(w))
        res["phase_crossover"].append({"omega": w, "A": A,
                                       "gain_margin": 1 / A if A else mp.inf,
                                       "gain_margin_db": -20 * mp.log10(A) if A else mp.inf,
                                       "err": e})
    if res["crossover"]:
        res["phase_margin_deg"] = min(c["phase_margin_deg"] for c in res["crossover"])
        w0 = res["crossover"][0]["omega"]
        # τкр — ДОПОЛНИТЕЛЬНОЕ запаздывание, которое выдерживает система
        # сверх уже имеющегося в W (W.tau): при нём запас по фазе равен нулю.
        # Полное критическое запаздывание — W.tau + τкр (tau_cr_total)
        res["tau_cr"] = (res["phase_margin_deg"] * mp.pi / 180) / w0 \
            if len(res["crossover"]) == 1 else None
        if res["tau_cr"] is not None:
            res["tau_cr_total"] = res["tau_cr"] + frac_to_mp(W.tau)
    if res["phase_crossover"]:
        res["gain_margin"] = res["phase_crossover"][0]["gain_margin"]
        res["gain_margin_db"] = res["phase_crossover"][0]["gain_margin_db"]
    return res


def margins(W, dps=50):
    """Частоты среза, ω₁₈₀, запасы по фазе и модулю, τкр.

    τкр = γ/ωс (рад) — критическое ДОПОЛНИТЕЛЬНОЕ запаздывание при одной
    частоте среза: запас сверх запаздывания τ, уже входящего в W.
    tau_cr_total = τ + τкр — полное критическое запаздывание контура.
    Если τкр < 0 (γ < 0), система неустойчива уже без добавки.
    """
    W = RationalDelay.of(W)
    r, d = twice(_margins, dps, W)
    return _attach(r, d, dps)


def _attach(r, d, dps):
    """Добавить err_* к числовым полям словаря (рекурсивно)."""
    if isinstance(r, dict):
        out = {}
        for k, v in r.items():
            dv = d.get(k) if isinstance(d, dict) else None
            if isinstance(v, (dict, list)):
                out[k] = _attach(v, dv, dps)
            else:
                out[k] = v
                if isinstance(v, mpf) and mp.isinf(v):
                    out["err_" + k] = mpf(0)  # бесконечность точна (inf − inf = nan)
                elif isinstance(v, (mpf, mpc)) and k != "err":
                    base = dv if dv is not None else mpf(0)
                    extra = r.get("err", mpf(0)) if k == "omega" else mpf(0)
                    out["err_" + k] = floor_err(abs(v), base + (extra or 0), dps)
        return out
    if isinstance(r, list):
        dd = d if isinstance(d, list) and len(d) == len(r) else [None] * len(r)
        return [_attach(x, y, dps) for x, y in zip(r, dd)]
    return r


# --------------------------------------------- АЧХ замкнутой системы

def _peak(W):
    """Максимум |W(jω)| при ω ≥ 0 (без запаздывания в знаменателе)."""
    n2, d2 = P.mag2_u(W.num), P.mag2_u(W.den)
    # d/du (n2/d2) = 0  ->  n2' d2 − n2 d2' = 0
    crit = P.sub(P.mul(P.deriv(n2), d2), P.mul(n2, P.deriv(d2)))
    cands = [(mpf(0), mpf(0))]
    if not P.is_zero(crit):
        cands += _positive_u_roots(crit)
    best = None
    for u, e in cands:
        val = mp.sqrt(P.evalp(P.to_mp(n2), u) / P.evalp(P.to_mp(d2), u))
        if best is None or val > best[1]:
            best = (u, val, e)
    # ω -> ∞ для бисобственной функции
    inf_val = None
    if P.deg(W.num) == P.deg(W.den):
        inf_val = abs(frac_to_mp(W.num[0]) / frac_to_mp(W.den[0]))
    u, Amax, e = best
    A0 = abs(P.evalp(P.to_mp(W.num), 0) / P.evalp(P.to_mp(W.den), 0)) \
        if P.evalp(W.den, Fraction(0)) != 0 else mp.inf
    res = {"A0": A0, "Amax": Amax, "omega_r": mp.sqrt(u),
           "M": Amax / A0 if A0 not in (0, mp.inf) else None,
           "sup_at_infinity": inf_val is not None and inf_val > Amax}
    # полоса пропускания: |W| = A0/√2, все точки и последняя
    if A0 not in (0, mp.inf):
        a0sq = P.evalp(W.num, Fraction(0)) ** 2 / P.evalp(W.den, Fraction(0)) ** 2
        bw = P.sub(P.scale(n2, Fraction(2)), P.scale(d2, a0sq))
        bws = [mp.sqrt(x) for x, _ in _positive_u_roots(bw)]
        res["bandwidth_all"] = bws
        res["bandwidth"] = bws[-1] if bws else None
    return res


def peak(W, dps=50):
    """Амплитудный максимум: A(0), Amax, ωр, M = Amax/A(0), полоса.

    ωр = 0 означает, что максимум в нуле (резонанса нет), M = 1.
    Полоса — наибольшая ω, где |W| = A(0)/√2.
    """
    W = RationalDelay.of(W)
    # модуль от e^{−τp} не зависит; общие множители числителя и знаменателя
    # сокращаются (|W| по непрерывности тот же, A(0) — верный предел)
    num, den = P.frac(W.num), P.frac(W.den)
    g = P.gcd(num, den) if not P.is_zero(num) else [Fraction(1)]
    if P.deg(g) > 0:
        num, den = P.exact_div(num, g), P.exact_div(den, g)
    W = RationalDelay(num, den, 0)
    st = pole_status(W)
    if st["axis_poles"]:
        # полюс на мнимой оси при ω ≠ 0: |W(jω)| неограничен, M не определён
        def core():
            A0 = (abs(P.evalp(P.to_mp(W.num), 0) / P.evalp(P.to_mp(W.den), 0))
                  if P.evalp(W.den, Fraction(0)) != 0 else mp.inf)
            om = sorted(d["z"].imag for d in Rt._roots_core(st["den"])
                        if d["z"].real == 0 and d["z"].imag > 0)
            return {"A0": A0, "omega_poles": om}
        r, d = twice(core, dps)
        out = _attach(r, d, dps)
        if len(d["omega_poles"] or []) == len(r["omega_poles"]):
            out["err_omega_poles"] = [floor_err(w, e, dps)
                                      for w, e in zip(r["omega_poles"], d["omega_poles"])]
        out.update({"status": st["status"], "Amax": mp.inf, "M": None, "omega_r": None,
                    "message": "полюсы на мнимой оси при ω = omega_poles: |W(jω)| "
                               "неограничен, M не определён — система на границе "
                               "устойчивости" + (" или неустойчива" if st["status"] == "unstable" else "")})
        return out
    if P.evalp(W.den, Fraction(0)) == 0:
        # ОР-1: полюс в нуле. |W(jω)| → ∞ при ω → 0+: A(0) = ∞, sup = ∞,
        # M = Amax/A(0), ωр и полоса (|W| = A(0)/√2) не определены.
        # Конечные локальные максимумы |W| при ω > 0 выдаются отдельно.
        r, d = twice(_peak_pole_at_zero, dps, W)
        out = _attach(r, d, dps)
        out["status"] = st["status"]
        out["message"] = ("полюс в нуле: |W(jω)| → ∞ при ω → 0, A0 = ∞; M, ωр и полоса "
                          "не определены; local_maxima — конечные локальные максимумы "
                          "|W| при ω > 0" +
                          ("; знаменатель к тому же неустойчив" if st["status"] == "unstable" else ""))
        return out
    r, d = twice(_peak, dps, W)
    out = _attach(r, d, dps)
    out["status"] = st["status"]
    if st["status"] == "unstable":
        out["message"] = "знаменатель неустойчив (есть полюсы справа): M формален, смысла показателя нет"
    return out


def _local_max_u(n2, d2):
    """Локальные максимумы n2(u)/d2(u) при u > 0: (u, err) по корням
    производной n2' d2 − n2 d2' (точный многочлен), где её знак меняется
    с + на −. Знак — точно, в дробях, в средних точках между корнями."""
    crit = P.sub(P.mul(P.deriv(n2), d2), P.mul(n2, P.deriv(d2)))
    if P.is_zero(crit):
        return []
    us = _positive_u_roots(crit)
    if not us:
        return []
    pts = [mpf(0)] + [u for u, _ in us]
    out = []
    for i, (u, e) in enumerate(us):
        left = to_frac((pts[i] + u) / 2)
        right = to_frac(u + (us[i + 1][0] - u) / 2 if i + 1 < len(us) else 2 * u + 1)
        if P.evalp(crit, left) > 0 > P.evalp(crit, right):
            out.append((u, e))
    return out


def _peak_pole_at_zero(W):
    n2, d2 = P.mag2_u(W.num), P.mag2_u(W.den)
    loc = []
    for u, e in _local_max_u(n2, d2):
        w = mp.sqrt(u)
        loc.append({"omega": w, "A": mp.sqrt(P.evalp(P.to_mp(n2), u) / P.evalp(P.to_mp(d2), u)),
                    "err": e / (2 * w)})
    return {"A0": mp.inf, "Amax": mp.inf, "omega_r": None, "M": None,
            "bandwidth": None, "bandwidth_all": [], "sup_at_infinity": False,
            "local_maxima": loc}


def pole_status(W):
    """Точная устойчивость знаменателя W (после сокращения общих множителей
    с числителем): stable / neutral (полюсы на мнимой оси, правых нет) /
    unstable. axis_poles — есть ли полюсы на мнимой оси при ω ≠ 0;
    den — сокращённый знаменатель (дроби)."""
    from . import routh as Ro
    num, den = P.frac(W.num), P.frac(W.den)
    g = P.gcd(num, den) if not P.is_zero(num) else [Fraction(1)]
    if P.deg(g) > 0:
        den = P.exact_div(den, g)
    if P.deg(den) <= 0:
        return {"status": "stable", "axis_poles": False, "den": den}
    t = Ro.routh_table(den)
    status = "stable" if t["n_right"] == 0 and t["n_imag"] == 0 else \
        ("neutral" if t["n_right"] == 0 else "unstable")
    return {"status": status, "axis_poles": t["n_imag"] - t["zero_roots"] > 0, "den": den}


# ------------------- АЧХ замкнутой системы с несколькими запаздываниями (ОР-2)
#
# Φ(s) = Σ N_k(s) e^{−a_k s} / Σ D_k(s) e^{−b_k s} — отношение
# квазимногочленов. |Φ(jω)|² уже не многочлен от ω², поэтому максимум и
# полоса ищутся численно: сетка по ω, самопроверка сеткой с половинным шагом,
# уточнение корней производной d|Φ|²/dω (максимумы) и |Φ|² − A(0)²/2
# (полоса). Хвост ω > W оценивается строго, в дробях (_tail_bounds): если
# оценка не исключает максимум или пересечение за W, W удваивается.
# A(0) = |Σ N_k(0) / Σ D_k(0)| — точная дробь (e^0 = 1).
# Устойчивость знаменателя — критерий Михайлова для квазимногочлена
# запаздывающего типа (_quasi_status).
#
# Источник: Бесекерский, Попов, гл. 6, 8 (показатель колебательности,
# полоса); Эльсгольц, Норкин «Введение в теорию дифференциальных уравнений
# с отклоняющимся аргументом», гл. 3 (типы квазимногочленов, принцип
# аргумента, критерий Михайлова).

GRID_PTS = 2000         # начальное число шагов сетки на [0, wmax]
GRID_CAP = 200000       # предел числа точек сетки
W_GROW = 16             # W растёт не дальше W_GROW·wmax
SCAN_DPS = 30           # точность просмотра сетки (уточнение — при dps)


class _QuasiEval:
    """Значения Φ(jω), dΦ/dω и знаменателя для QuasiRational."""

    def __init__(self, q):
        self.num = [(P.frac(p), Fraction(t)) for p, t in q.num]
        self.den = [(P.frac(p), Fraction(t)) for p, t in q.den]
        self._cache = None
        self.pole_hits = []
        self._fcache = {}

    def _mp(self):
        if self._cache is None or self._cache[0] != mp.prec:
            def conv(terms):
                return [(P.to_mp(p), P.to_mp(P.deriv(p)), frac_to_mp(t)) for p, t in terms]
            self._cache = (mp.prec, conv(self.num), conv(self.den))
        return self._cache[1], self._cache[2]

    @staticmethod
    def _sum(terms, s):
        v = dv = mpc(0)
        for c, dc, t in terms:
            e = mp.exp(-t * s) if t else mpf(1)
            pv = P.evalp(c, s)
            v += pv * e
            dv += (P.evalp(dc, s) - t * pv) * e
        return v, dv

    def at(self, w):
        """(Φ(jω), dΦ/dω)."""
        tn, td = self._mp()
        s = mpc(0, w)
        n, dn = self._sum(tn, s)
        d, dd = self._sum(td, s)
        return n / d, mpc(0, 1) * (dn * d - n * dd) / d ** 2

    def F(self, w):
        """|Φ(jω)|² и его производная по ω. Если D(jω) = 0 в точности (полюс
        на оси в узле сетки, R-1.5-17): (+inf, 0), частота запоминается."""
        key = (mp.prec, w)
        if key in self._fcache:          # узлы сетки повторяются при росте W
            return self._fcache[key]
        try:
            phi, dphi = self.at(w)
        except ZeroDivisionError:
            self.pole_hits.append(w)
            return mp.inf, mpf(0)
        v = (abs(phi) ** 2, 2 * (phi.conjugate() * dphi).real)
        if len(self._fcache) < 4 * GRID_CAP:
            self._fcache[key] = v
        return v

    def at_zero(self):
        """(Σ N_k(0), Σ D_k(0)) — точные дроби."""
        return (sum((P.evalp(p, Fraction(0)) for p, _ in self.num), Fraction(0)),
                sum((P.evalp(p, Fraction(0)) for p, _ in self.den), Fraction(0)))

    def tau_max(self):
        return max(t for _p, t in self.num + self.den)


def _coef_by_power(terms):
    """{i: [|c_{k,i}| по членам k]} — модули коэффициентов при s^i."""
    out = {}
    for p, _t in terms:
        p = P.trim(p)
        n = len(p) - 1
        for j, c in enumerate(p):
            if c != 0:
                out.setdefault(n - j, []).append(abs(Fraction(c)))
    return out


def _tail_bounds(qe, W):
    """Строгие оценки sup и inf |Φ(jω)| при ω ≥ W > 0, точные дроби.

    |Σ_k c_{k,i} (jω)^i e^{−jωτ_k}| ≤ Σ_k |c_{k,i}| ω^i, а для старшей
    степени n знаменателя |Σ_k d_{k,n} e^{−jωb_k}| ≥ 2 max_k|d_{k,n}| −
    Σ_k|d_{k,n}| = L_n. Отсюда при m ≤ n
        |Φ| ≤ Σ_i cn_i ω^{i−n} / (L_n − Σ_{i<n} cd_i ω^{i−n}):
    числитель не растёт, знаменатель не убывает с ω, значит оценка при ω = W
    верна для всех ω ≥ W. Нижняя оценка — так же при m = n.
    Возвращает (upper или None, lower)."""
    cn, cd = _coef_by_power(qe.num), _coef_by_power(qe.den)
    if not cn:
        return Fraction(0), Fraction(0)
    m, n = max(cn), max(cd)
    W = Fraction(W)
    upper = None
    Ln = 2 * max(cd[n]) - sum(cd[n])
    if m <= n and Ln > 0:
        lo = Ln - sum(sum(cd[i]) * W ** (i - n) for i in cd if i < n)
        if lo > 0:
            upper = sum(sum(cn[i]) * W ** (i - n) for i in cn) / lo
    lower = Fraction(0)
    if m == n:
        Lm = 2 * max(cn[m]) - sum(cn[m])
        up = Lm - sum(sum(cn[i]) * W ** (i - m) for i in cn if i < m)
        if up > 0:
            lower = up / sum(sum(cd[i]) * W ** (i - n) for i in cd)
    return upper, lower


class _Unknown(Exception):
    pass


TAYLOR_MAX = 60         # предел порядка при поиске кратности корня в нуле


def _taylor_quasi(terms, K):
    """Коэффициенты Тейлора Σ_k D_k(s) e^{−b_k s} в нуле до s^K — точные
    дроби: a s^i e^{−bs} = Σ_m a (−b)^m s^(i+m)/m!."""
    c = [Fraction(0)] * (K + 1)
    for p, b in terms:
        p = P.trim(p)
        n = len(p) - 1
        for j, a in enumerate(p):
            i = n - j
            if a == 0 or i > K:
                continue
            f = Fraction(a)
            c[i] += f
            for m in range(1, K - i + 1):
                f = f * (-b) / m
                if f == 0:
                    break
                c[i + m] += f
    return c


ON_AXIS = "корень знаменателя на мнимой оси или рядом с ней"
NO_STEPS = f"не хватило шагов (предел {GRID_CAP}) на ходе аргумента от 0 до ω"


class _ArgPath:
    """Приращение arg E(jω) от ω = 0+ строгим шагом (описание —
    _quasi_status), E = Σ_k D_k(s) e^{−τ_k s}/s^k, k — кратность нуля
    суммы в s = 0, ck — первый ненулевой коэффициент Тейлора. Считается при
    текущей точности."""

    def __init__(self, terms, k, ck):
        self.k, self.ck = k, frac_to_mp(ck)
        self.tm = [(P.to_mp(p), frac_to_mp(t)) for p, t in terms]
        # модули коэффициентов: (|d_i|, i, τ)
        self.mods = [(abs(a), len(p) - 1 - j, t) for p, t in self.tm for j, a in enumerate(p) if a != 0]
        self.tau = max(t for _p, t in self.tm)

    def M0(self, b):
        return sum((a * b ** i for a, i, _t in self.mods), mpf(0))

    def M1(self, b):
        return sum((a * (i * b ** (i - 1) if i else 0) + a * t * b ** i
                    for a, i, t in self.mods), mpf(0))

    def bound(self, a, b):
        """Оценка |dE/dω| на [a, b]."""
        k = self.k
        return self.M1(b) / a ** k + k * self.M0(b) / a ** (k + 1) if k else self.M1(b)

    def E(self, w):
        s = mpc(0, w)
        v = sum((P.evalp(p, s) * (mp.exp(-t * s) if t else 1) for p, t in self.tm), mpc(0))
        return v / s ** self.k if self.k else v

    def walk(self, stops, cap, tiny):
        """[(Δ arg, E)] в точках stops (по возрастанию, > 0) и текст причины,
        если дальше пройти нельзя. cap(a) — наибольший шаг в точке a."""
        k, mods = self.k, self.mods
        out = []
        if k:
            eps = mpf(1) / 2
            for _ in range(400):
                B = sum((a * eps ** i * mp.exp(t * eps) * (t * eps) ** max(0, k + 1 - i)
                         / mp.factorial(max(0, k + 1 - i)) for a, i, t in mods), mpf(0))
                if B / eps ** k < abs(self.ck) / 2:
                    break
                eps /= 2
            else:
                return out, "не удалось отделить корень в нуле"
            a = min(eps, stops[0])
            Ea = self.E(a)
            delta = mp.arg(Ea / self.ck)
        else:
            a, Ea, delta = mpf(0), self.E(mpf(0)), mpf(0)
        steps = 0
        for stop in stops:
            while a < stop:
                steps += 1
                if steps % 16 == 0:
                    spend()
                if steps % 256 == 0:
                    check_deadline()
                if Ea == 0:
                    return out, ON_AXIS
                if steps > GRID_CAP:
                    return out, NO_STEPS
                bt = min(a + cap(a), stop)
                Mb = self.bound(a, bt)
                step = bt - a if Mb == 0 else min(bt - a, mpf("0.9") * abs(Ea) / Mb)
                if step < tiny:
                    return out, ON_AXIS
                b = a + step
                Eb = self.E(b)
                delta += mp.arg(Eb / Ea)
                a, Ea = b, Eb
            out.append((delta, Ea))
        return out, None


def _quasi_status(den):
    """Устойчивость квазимногочлена Σ D_k(s) e^{−b_k s} по Михайлову.

    Множитель e^{b_min s} корней не меняет: D̃ = Σ D_k e^{−(b_k − b_min) s},
    главный член P — без запаздывания, степени n. Если запаздывающие члены
    старше P — опережающий тип: корней справа бесконечно много (неустойчив).
    Если степень равна (нейтральный тип), нужно преобладание главного члена:
    q = Σ|d_{k,n}|/|p_n| по запаздывающим членам меньше 1, иначе unknown.

    Корень в нуле: кратность k — номер первого ненулевого коэффициента Тейлора
    c_k (точные дроби, _taylor_quasi). Дальше считается целая функция
    E = D̃/s^k, у неё те же корни, кроме нуля.

    При |s| ≥ Ω, Re s ≥ 0, где q + Σ_{i<n} c_i Ω^{i−n}/|p_n| ≤ (1+q)/2,
    отношение D̃(s)/(p_n s^n) лежит в круге радиуса (1+q)/2 < 1 около 1
    (|e^{−bs}| ≤ 1): корней там нет, аргумент отношения — непрерывная ветвь
    в (−π/2, π/2). Принцип аргумента для E на контуре «отрезок оси +
    полуокружность» даёт число корней справа N = (n − k)/2 − Δ/π, где
    Δ = Δ_{[0, Ω]} arg E(jω) − arg(E(jΩ)/(p_n (jΩ)^(n−k))).

    Δ на [0, Ω] считается строгим шагом (R-1.5-12). На [a, b] при
    (b − a)·max|E′| < |E(a)| значения E лежат в круге радиуса |E(a)| около
    E(a), нуль не обходится и |Δ arg| < π/2: главное значение
    arg(E(b)/E(a)) верно. Оценка |dE/dω| при ω ∈ [a, b], a > 0:
    M1(b)/a^k + k·M0(b)/a^(k+1), где M0(b) = Σ|d_{k,i}| b^i ≥ |D̃|,
    M1(b) = Σ|d_{k,i}|(i b^(i−1) + τ_k b^i) ≥ |D̃′|. Шаг — 0,9·|E(a)|/max|E′|,
    но не больше min(Ω/400, 1/(8τmax)). При k > 0 начальный отрезок [0, ε]:
    |E(jω) − c_k| ≤ ε^(−k)·Σ_{j>k}|c_j| ε^j ≤ ε^(−k)·B(ε), где
    B(ε) = Σ|d_{k,i}| ε^i e^{τ_k ε}(τ_k ε)^r/r!, r = max(0, k + 1 − i);
    ε делится пополам, пока B(ε)/ε^k ≥ |c_k|/2, и Δ на [0, ε] = arg(E(jε)/c_k).
    Шаг меньше 10^-20·Ω или больше GRID_CAP шагов — корень на оси или рядом:
    unknown.
    Возвращает (status, n_right или None, примечание)."""
    bmin = min(t for _p, t in den)
    terms = [(P.trim(p), t - bmin) for p, t in den if not P.is_zero(p)]
    princ = [p for p, t in terms if t == 0][0]
    n = P.deg(princ)
    other = max([P.deg(p) for p, t in terms if t != 0] + [-1])
    if other > n:
        return "unstable", None, ("опережающий тип: у запаздывающего члена степень выше, "
                                  "корней справа бесконечно много")
    pn = abs(princ[0])
    # нейтральный тип: старшие коэффициенты запаздывающих членов
    q = sum((abs(p[0]) for p, t in terms if t != 0 and P.deg(p) == n), Fraction(0)) / pn
    if q >= 1:
        return "unknown", None, ("нейтральный тип квазимногочлена без преобладания главного "
                                 "члена: устойчивость здесь не решается")
    tc = _taylor_quasi(terms, TAYLOR_MAX)
    k = next((j for j, cj in enumerate(tc) if cj != 0), None)
    if k is None:
        return "unknown", None, f"корень в нуле кратности больше {TAYLOR_MAX}"
    ck = tc[k]
    c = {}
    for p, _t in terms:
        for j, a in enumerate(p):
            i = len(p) - 1 - j
            if i < n:
                c[i] = c.get(i, Fraction(0)) + abs(a)
    Om = Fraction(1)
    while q + sum(ci * Om ** (i - n) for i, ci in c.items()) / pn > (1 + q) / 2:
        Om *= 2
    with mp.workdps(SCAN_DPS):
        path = _ArgPath(terms, k, ck)
        Omp = frac_to_mp(Om)
        hmax = Omp / 400 if path.tau == 0 else min(Omp / 400, 1 / (8 * path.tau))
        done, why = path.walk([Omp], lambda _a: hmax, mpf(10) ** -20 * max(Omp, 1))
        if why:
            # здесь столько шагов нужно только рядом с корнем у оси
            return "unknown", None, ON_AXIS if why == NO_STEPS else why
        delta, Ea = done[0]
        delta -= mp.arg(Ea / (frac_to_mp(princ[0]) * mpc(0, Omp) ** (n - k)))
        nr = mpf(n - k) / 2 - delta / mp.pi
        r = int(mp.nint(nr))
        if abs(nr - r) > mpf("1e-10") or r < 0:
            return "unknown", None, "приращение аргумента не дало целого числа корней"
    if r > 0:
        return "unstable", r, f"корней знаменателя справа: {r} (критерий Михайлова)"
    if k:
        return "neutral", 0, f"корень знаменателя в нуле кратности {k}, остальные слева"
    return "stable", 0, "все корни знаменателя слева (критерий Михайлова)"


def _scan(qe, W, h, lev, start):
    """Скобки максимумов |Φ|² и пересечений |Φ|² = lev на сетке 0, h, …, ≥ W.

    Первый отрезок [0, h] здесь не смотрится: его разбирает _scan_zero
    (R-1.5-11, R-1.5-21). Возвращает (грубая сетка 2h, мелкая сетка h без
    [0, 2h] — для сравнения сеток, мелкая сетка без [0, h], число точек)."""
    N = int(mp.ceil(W / h))
    ws, F, dF = [], [], []
    for i in range(N + 1):
        if i % 16 == 0:
            spend()
        if i % 256 == 0:
            check_deadline()
        w = h * i
        ws.append(w)
        if i < max(start, 1):
            F.append(mp.inf)
            dF.append(mpf(0))
            continue
        f, df = qe.F(w)
        F.append(f)
        dF.append(df)

    def brackets(step, skip):
        mx, bw = [], []
        idx = list(range(0, N + 1, step))
        for a, b in zip(idx, idx[1:]):
            if a < skip:
                continue
            if dF[a] > 0 and dF[b] <= 0:
                mx.append((ws[a], ws[b]))
            if lev is not None:
                g0, g1 = F[a] - lev, F[b] - lev
                if g0 == 0:
                    bw.append((ws[a], ws[a]))
                elif g0 * g1 < 0:
                    bw.append((ws[a], ws[b]))
        return mx, bw

    s1 = max(start, 1)
    return brackets(2, max(s1, 2)), brackets(1, max(s1, 2)), brackets(1, s1), N + 1


ZERO_OCT = 60           # октав логарифмической сетки у нуля
ZERO_PER_OCT = 16       # узлов на октаву


def _scan_zero(qe, x_hi, lev, inc0, F0):
    """Скобки на первом отрезке (0, x_hi] по логарифмическим узлам
    x_hi·2^(−j/16), j = 0…960 (R-1.5-21): шаг сетки абсолютный, и у медленных
    систем провал и резонанс могут лежать внутри первого шага. На (0, x_min]
    максимум ищется по знаку роста |Φ|² от нуля (inc0, _zero_trend); F0 = A0²
    или None (полюс в нуле)."""
    xs = [x_hi * mpf(2) ** (-mpf(j) / ZERO_PER_OCT) for j in range(ZERO_OCT * ZERO_PER_OCT, -1, -1)]
    vals = [qe.F(x) for x in xs]
    mx, bw = [], []
    if F0 is not None:
        if inc0 > 0 and vals[0][1] <= 0:
            br = _first_bracket(lambda x: qe.F(x)[1], xs[0])
            if br is not None:
                mx.append(br)
        if lev is not None and (F0 - lev) * (vals[0][0] - lev) < 0:
            bw.append((mpf(0), xs[0]))
    for i in range(len(xs) - 1):
        (f0, d0), (f1, d1) = vals[i], vals[i + 1]
        if d0 > 0 and d1 <= 0:
            mx.append((xs[i], xs[i + 1]))
        if lev is not None:
            g0, g1 = f0 - lev, f1 - lev
            if g0 == 0:
                bw.append((xs[i], xs[i]))
            elif g0 * g1 < 0:
                bw.append((xs[i], xs[i + 1]))
    return mx, bw


def _root_in(f, a, b):
    """Корень f на [a, b] при разных знаках на концах."""
    if a == b:
        return a
    fa, fb = f(a), f(b)
    if fa == 0:
        return a
    if fb == 0:
        return b
    try:
        x = mp.findroot(f, (a, b), solver="anderson")
        if a <= x <= b:
            return x
    except (ValueError, ZeroDivisionError):
        pass
    for _ in range(mp.prec + 10):
        m = (a + b) / 2
        fm = f(m)
        if fm == 0 or m in (a, b):
            return m
        if (fm > 0) == (fa > 0):
            a, fa = m, fm
        else:
            b = m
    return (a + b) / 2


def _first_bracket(f, b):
    """Скобка (x, y) ⊂ (0, b] с f(x) > 0 ≥ f(y) для первого отрезка сетки
    (f(0) = 0, f(b) ≤ 0): 64 точки на (0, b), затем деление к нулю."""
    xs = [b * i / 64 for i in range(1, 64)]
    right = b
    for x in reversed(xs):
        if f(x) > 0:
            return x, right
        right = x
    x = xs[0]
    for _ in range(300):
        y, x = x, x / 2
        if f(x) > 0:
            return x, y
    return None


def _zero_trend(qe, L=20):
    """Знак первого ненулевого коэффициента ряда |Φ(jω)|² = Σ f_l ω^(2l), l ≥ 1
    (+1 — |Φ| растёт от ω = 0, −1 — убывает, 0 — до ω^(2L) ряд постоянен).
    Ряды N и D — точные дроби (_taylor_quasi), φ = N/D, G(s) = φ(s)φ(−s),
    f_l = (−1)^l g_(2l)."""
    K = 2 * L
    nc, dc = _taylor_quasi(qe.num, K), _taylor_quasi(qe.den, K)
    phi = []
    for j in range(K + 1):
        phi.append((nc[j] - sum(dc[i] * phi[j - i] for i in range(1, j + 1))) / dc[0])
    for l in range(1, L + 1):
        j = 2 * l
        g = sum(phi[i] * phi[j - i] * (-1) ** (j - i) for i in range(j + 1))
        f = g if l % 2 == 0 else -g
        if f != 0:
            return 1 if f > 0 else -1
    return 0


def _sup_inf(qe):
    """limsup |Φ(jω)| при ω → ∞ (R-1.5-15): точная дробь, mp.inf или None
    (не вычисляется). При m = n остаются старшие члены: a = Σ a_k e^{−jωα_k},
    d = Σ d_k e^{−jωβ_k}. Один член в d и один в a: |a/d|. Один в a, два в d:
    фаза ω(β₁ − β₂) пробегает все значения, sup = |a|/||d₁| − |d₂||. Два в a,
    один в d: (|a₁| + |a₂|)/|d|. Иначе None."""
    cn, cd = _coef_by_power(qe.num), _coef_by_power(qe.den)
    if not cn:
        return Fraction(0)
    m, n = max(cn), max(cd)
    if m < n:
        return Fraction(0)
    A, D = cn[m], cd[n]
    if m > n:
        return mp.inf if len(A) == 1 else None
    if len(A) == 1 and len(D) == 1:
        return A[0] / D[0]
    if len(A) == 1 and len(D) == 2:
        dd = abs(D[0] - D[1])
        return A[0] / dd if dd else mp.inf
    if len(A) == 2 and len(D) == 1:
        return (A[0] + A[1]) / D[0]
    return None


def _cancel_common(q):
    """Сократить общий множитель всех многочленов числителя и знаменателя
    (НОД в дробях, R-1.5-13), как в peak."""
    polys = [P.frac(p) for p, _t in q.num + q.den if not P.is_zero(P.frac(p))]
    g = polys[0]
    for p in polys[1:]:
        g = P.gcd(g, p)
        if P.deg(g) <= 0:
            return q
    if P.deg(g) <= 0:
        return q

    def div(terms):
        return [(P.exact_div(P.frac(p), g) if not P.is_zero(P.frac(p)) else P.frac(p), t)
                for p, t in terms]
    return QuasiRational(div(q.num), div(q.den))


def _tail_possible(qe):
    """Строится ли оценка хвоста _tail_bounds хоть при каком W (R-1.5-20):
    нужно m ≤ n и L_n > 0; тогда при большом W знаменатель оценки > 0."""
    cn, cd = _coef_by_power(qe.num), _coef_by_power(qe.den)
    if not cn:
        return True
    m, n = max(cn), max(cd)
    return m <= n and 2 * max(cd[n]) - sum(cd[n]) > 0


def _axis_pole_peak(qe, g, dps):
    """R-1.5-17: общий множитель g всех многочленов знаменателя с корнями на
    мнимой оси при ω ≠ 0 (числитель его не содержит — общий множитель с ним
    уже сокращён). |Φ(jω)| неограничен: ответ как в рациональном peak.
    Статус — Раус для g вместе с Михайловым для D/g."""
    from . import routh as Ro
    t = Ro.routh_table(g)
    rest = [(P.exact_div(P.frac(p), g), tt) for p, tt in qe.den]
    st_r, nr_r, note_r = _quasi_status(rest)
    if t["n_right"] > 0 or st_r == "unstable":
        st = "unstable"
    elif st_r == "unknown":
        st = "unknown"
    else:
        st = "neutral"
    nr = t["n_right"] + nr_r if nr_r is not None else None
    n0, d0 = qe.at_zero()

    def core():
        A0 = mp.inf if d0 == 0 else frac_to_mp(abs(n0 / d0))
        om = sorted(d["z"].imag for d in Rt._roots_core(g)
                    if d["z"].real == 0 and d["z"].imag > 0)
        return {"A0": A0, "omega_poles": om}

    r, d = twice(core, dps)
    out = _attach(r, d, dps)
    if len(d["omega_poles"] or []) == len(r["omega_poles"]):
        out["err_omega_poles"] = [floor_err(w, e, dps)
                                  for w, e in zip(r["omega_poles"], d["omega_poles"])]
    out.update({"Amax": mp.inf, "err_Amax": mpf(0), "M": None, "omega_r": None,
                "bandwidth": None, "bandwidth_all": [], "local_maxima": [],
                "status": st, "n_right": nr,
                "status_note": f"общий множитель знаменателя {P.fmt(g)} — корни на оси (Раус); "
                               f"остаток: {note_r}",
                "method": "axis_poles", "complete": True,
                "message": "полюсы Φ на мнимой оси при ω = omega_poles (общий множитель всех "
                           "членов знаменателя): |Φ(jω)| неограничен, M не определён — система "
                           "на границе устойчивости" + (" или неустойчива" if st == "unstable" else "")})
    return out


def peak_numeric(q, wmax=20, dps=50):
    """A(0), Amax, ωр, M, полоса для Φ с несколькими запаздываниями (ОР-2).

    Сетка на [0, W], W = wmax и дальше удваивается (до W_GROW·wmax и
    GRID_CAP точек), пока строгая оценка хвоста (_tail_bounds) не исключит
    больший максимум и пересечения |Φ| = A(0)/√2 за W. Шаг
    h = min(W/2000, 1/(8 τmax)); сетка проверяется сеткой с шагом h/2: если
    число скобок различается, шаг делится пополам. Первый отрезок — по
    логарифмическим узлам (_scan_zero). Максимумы — корни d|Φ|²/dω со сменой
    знака + на −, полоса — корни |Φ|² − A(0)²/2; уточнение при dps дважды
    (twice), err — разность прогонов плюс превышение оценки хвоста над Amax
    плюс округление печати. Ограничение метода: пик уже шага сетки может быть
    не найден; поля wmax_used, grid_points, grid_check, complete и
    bandwidth_complete показывают охват. complete = true только когда
    оценка хвоста доказывает, что за W нет значений больше Amax.
    """
    if isinstance(q, QuasiRational):
        q = QuasiRational(list(q.num), list(q.den)).simplify()
    q = _cancel_common(q)
    qe = _QuasiEval(q)
    wmax = Fraction(wmax) if not isinstance(wmax, Fraction) else wmax
    if wmax <= 0:
        raise ValueError("wmax должно быть больше нуля")
    # R-1.5-17: полюсы на оси от общего множителя всех членов знаменателя
    dpolys = [P.frac(p) for p, _t in qe.den if not P.is_zero(P.frac(p))]
    g = dpolys[0]
    for p in dpolys[1:]:
        g = P.gcd(g, p)
    if P.deg(g) > 0:
        from . import routh as Ro
        tg = Ro.routh_table(g)
        if tg["n_imag"] - tg["zero_roots"] > 0:
            return _axis_pole_peak(qe, g, dps)
    n0, d0 = qe.at_zero()
    A0 = None if d0 == 0 else abs(n0 / d0)          # None — полюс в нуле
    st, nr, note = _quasi_status(qe.den)
    lev_exact = A0 * A0 / 2 if A0 not in (None, 0) else None
    start = 1 if A0 is None else 0
    inc0 = _zero_trend(qe) if A0 is not None else 0
    A_inf = _sup_inf(qe)
    tail_ok = _tail_possible(qe)
    tau = qe.tau_max()
    W = wmax
    points = 0
    h = W / GRID_PTS
    if tau > 0:
        h = min(h, 1 / (8 * tau))
    with mp.workdps(SCAN_DPS):
        lev = frac_to_mp(lev_exact) if lev_exact is not None else None
        F0 = frac_to_mp(A0 * A0) if A0 is not None else None
        while True:
            while True:
                coarse, fine_cmp, fine, npts = _scan(qe, frac_to_mp(W), frac_to_mp(h / 2), lev, start)
                points = npts
                grid_ok = (len(coarse[0]), len(coarse[1])) == (len(fine_cmp[0]), len(fine_cmp[1]))
                if grid_ok or 2 * npts > GRID_CAP:
                    break
                h /= 2
            zmx, zbw = _scan_zero(qe, frac_to_mp(h / 2), lev, inc0, F0)
            mx, bw = zmx + fine[0], zbw + fine[1]
            amax = frac_to_mp(A0) if A0 is not None else mpf(0)
            for a, b in mx:
                w = _root_in(lambda x: qe.F(x)[1], a, b)
                amax = max(amax, mp.sqrt(qe.F(w)[0]))
            upper, lower = _tail_bounds(qe, W)
            max_ok = upper is not None and frac_to_mp(upper) <= amax * (1 + mpf(10) ** -20)
            bw_ok = lev_exact is None or (upper is not None and upper * upper < lev_exact) \
                or lower * lower > lev_exact
            if A0 is None:
                max_ok = True   # Amax = ∞ точно; local_maxima — справочно, на [0, W]
                break
            # R-1.5-18: рост W не обрывается из-за A_inf; R-1.5-20: отсутствие
            # оценки хвоста при данном W — не повод остановиться, если при
            # большем W она появится (tail_ok)
            if (max_ok and bw_ok) or not tail_ok or 2 * points > GRID_CAP \
                    or 2 * W > W_GROW * wmax:
                break
            W *= 2
        h_used = h / 2
    upper_final = upper

    def core():
        A0m = frac_to_mp(A0) if A0 is not None else mp.inf
        loc = []
        for a, b in mx:
            w = _root_in(lambda x: qe.F(x)[1], mpf(a), mpf(b))
            loc.append({"omega": w, "A": mp.sqrt(qe.F(w)[0])})
        if A0 is None:
            return {"A0": mp.inf, "Amax": mp.inf, "omega_r": None, "M": None,
                    "bandwidth": None, "bandwidth_all": [], "local_maxima": loc}
        Amax, wr = A0m, mpf(0)
        for d in loc:
            if d["A"] > Amax:
                Amax = d["A"]
        tol = Amax * mpf(10) ** (-dps - 5)
        # ωр — наименьшая частота максимума (при равных значениях — первая)
        cands = [(mpf(0), A0m)] + [(d["omega"], d["A"]) for d in loc]
        wr = min(w for w, a in cands if a >= Amax - tol)
        bws = [_root_in(lambda x: qe.F(x)[0] - frac_to_mp(lev_exact), mpf(a), mpf(b))
               for a, b in bw] if lev_exact is not None else []
        finite = mp.isfinite(Amax)
        excess = max(mpf(0), frac_to_mp(upper_final) - Amax) \
            if upper_final is not None and finite else mpf(0)
        return {"A0": A0m, "Amax": Amax, "omega_r": wr if finite else None,
                "A_inf": (A_inf if not isinstance(A_inf, Fraction) else frac_to_mp(A_inf)),
                "M": Amax / A0m if A0 != 0 and finite else None,
                "bandwidth_all": bws, "bandwidth": bws[-1] if bws else None,
                "local_maxima": loc, "tail_excess": excess}

    r, d = twice(core, dps)
    excess = r.pop("tail_excess", mpf(0))
    if isinstance(d, dict):
        d.pop("tail_excess", None)
    out = _attach(r, d, dps)
    pole_hit = bool(qe.pole_hits) or (A0 is not None and not mp.isfinite(r["Amax"]))
    complete = max_ok and not pole_hit
    # R-1.5-18: sup_at_infinity = true только если оценка хвоста доказывает
    # |Φ| ≤ A_inf при ω ≥ W; false — если найденный Amax не меньше A_inf
    # (верхняя грань достигается при конечной ω); иначе null (не доказано)
    sup_note = None
    if A0 is None or pole_hit:
        sup_flag = False if A0 is None else None
    elif not isinstance(A_inf, Fraction):
        sup_flag = None
    elif r["A_inf"] <= r["Amax"] * (1 + mpf(10) ** -dps):
        sup_flag = False
    elif upper is not None and upper <= A_inf:
        sup_flag = True
        sup_note = ("sup |Φ| = A_inf больше Amax и достигается только при ω → ∞ "
                    "(оценка хвоста ≤ A_inf); Amax и ωр — наибольший максимум на [0, wmax_used]")
    else:
        sup_flag = None
        sup_note = ("limsup |Φ| при ω → ∞ равен A_inf и больше найденного Amax: sup |Φ| ≥ A_inf, "
                    "глобальный максимум не доказан; Amax и ωр — наибольший максимум на [0, wmax_used]")
    out["sup_at_infinity"] = sup_flag
    with mp.workdps(dps + GUARD):
        tail_mp = frac_to_mp(upper) if upper is not None else None
    if complete and excess > 0 and mp.isfinite(r["Amax"]):
        # оценка хвоста может совпасть с максимумом (нейтральный тип):
        # её превышение над Amax входит в погрешность
        out["err_Amax"] = out["err_Amax"] + excess
        if out.get("M") is not None:
            out["err_M"] = out["err_M"] + excess / r["A0"]
    out.update({
        "status": st, "n_right": nr, "status_note": note,
        "method": "grid", "wmax_used": W, "grid_points": points,
        "grid_step": h_used, "tail_bound": tail_mp,
        "complete": complete, "grid_check": grid_ok,
        "bandwidth_complete": bool(bw_ok) and not pole_hit if lev_exact is not None else None,
    })
    msg = ["Φ с несколькими запаздываниями: максимум и полоса — по сетке с самопроверкой "
           "(шаг h и h/2, у нуля — логарифмические узлы) и уточнением корней; пик уже шага "
           "сетки может быть пропущен"]
    if A0 is None:
        msg.append("полюс в нуле: A0 = ∞; M, ωр и полоса не определены")
    if pole_hit:
        ws_hit = ", ".join(mp.nstr(w, 12) for w in qe.pole_hits[:5])
        msg.append("знаменатель обратился в нуль на мнимой оси" +
                   (f" (ω ≈ {ws_hit})" if ws_hit else "") +
                   ": |Φ(jω)| неограничен, Amax = +inf, M не определён")
    if not grid_ok:
        msg.append("сетки с шагом h и h/2 нашли разное число максимумов или пересечений "
                   "(предел точек сетки): возможен пропуск узкого пика")
    if sup_note:
        msg.append(sup_note)
    elif A0 is not None and A_inf is None:
        msg.append("предел огибающей |Φ| при ω → ∞ (A_inf) здесь не вычисляется")
    if not complete and not pole_hit:
        msg.append("оценка хвоста не исключает больший максимум при ω > wmax_used")
    if lev_exact is not None and not bw_ok:
        msg.append("оценка хвоста не исключает пересечение |Φ| = A0/√2 при ω > wmax_used")
    if st == "unstable":
        msg.append("знаменатель неустойчив: M формален, смысла показателя нет")
    elif st == "unknown":
        msg.append("устойчивость знаменателя не решена: " + note)
    out["message"] = "; ".join(msg)
    return out
