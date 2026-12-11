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
from .common import frac_to_mp, to_frac, twice, floor_err, check_deadline, GUARD, EXTRA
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
    err = {}
    for k in ("U", "V", "A", "L", "phi_deg"):
        e = d[k] if d and d.get(k) is not None else mpf(0)
        if k == "phi_deg":
            e = e + r["phase_check"] * 180 / mp.pi
        err[k] = floor_err(r[k], e, dps)
    r["err"] = err
    return r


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
    for w in ws:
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
                if isinstance(v, (mpf, mpc)) and k != "err":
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
    if W.tau != 0:
        W = RationalDelay(W.num, W.den, 0)  # модуль от e^{−τp} не зависит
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
    r, d = twice(_peak, dps, W)
    out = _attach(r, d, dps)
    out["status"] = st["status"]
    if st["status"] == "unstable":
        out["message"] = "знаменатель неустойчив (есть полюсы справа): M формален, смысла показателя нет"
    elif st["status"] == "neutral":
        out["message"] = "полюс в нуле: A(0) = ∞, M не определён"
    return out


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
