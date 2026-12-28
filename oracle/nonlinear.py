"""Нелинейная система с реле: описывающие функции, гармоническая
линеаризация (ГЛ), процесс с реле и запаздыванием.

Реле (общий вид). Выход ±b или 0. Включение при |x| > c_on, выключение
при |x| < c_off, c_off ≤ c_on, c_off ≥ −c_on:
  идеальное реле            c_on = c_off = 0;
  реле с зоной               c_on = c_off = c;
  реле с гистерезисом        c_on = c, c_off = −c (двухпозиционное);
  зона с полосой δ           c_on = c + δ, c_off = c − δ.
Из состояния +1 при x < c_off реле уходит в −1, если c_off ≤ −c_on, иначе в 0.

Описывающая функция (Попов, Пальтов «Приближённые методы исследования
нелинейных автоматических систем», гл. I; Бесекерский, Попов, гл. 18).
При x = a sin ψ реле включено от ψ₁ = arcsin(c_on/a) до
ψ₂ = π − arcsin(c_off/a), отсюда
  q(a)  = 2b/(πa) · (√(1 − c_on²/a²) + √(1 − c_off²/a²)),
  q'(a) = −2b (c_on − c_off)/(π a²),   N(a) = q + j q'   (a ≥ c_on, |c_off|).
Частные случаи: идеальное 4b/(πa); с зоной 4b/(πa)·√(1 − c²/a²);
с гистерезисом 4b/(πa)·√(1 − c²/a²) − j·4bc/(πa²).

Уравнение ГЛ: 1 + N(a)·L(jω) = 0, где L — линейная часть, которую видит N:
L = R(HW + G) (разомкнутая система в точке x, модуль scheme).

Процесс (метод шагов). Между событиями выход реле постоянен, и каждая
линейная часть решается точно: состояние в форме сопровождающей матрицы
многочлена s·P(s) (вход — состояние), e^{Ah} = V e^{Jh} V⁻¹ с
конфлюэнтной матрицей Вандермонда V (кратности корней точные).
Запаздывание сдвигает моменты прихода скачков входа: они известны заранее.
Переключения реле — нули x(t) − порог, найденные строго (модуль expsum:
на каждом шаге доказано, что нулей нет или функция монотонна, иначе шаг
делится), затем уточнённые до полной точности — не по сетке.
"""
from __future__ import annotations

import heapq
from fractions import Fraction

from mpmath import mp, mpf, mpc

from . import poly as P
from . import roots as Rt
from .common import frac_to_mp, to_frac, twice, floor_err, check_deadline
from .step import bracket_root
from .expsum import ExpSum, ZeroFinder


# ------------------------------------------------------------- реле

class Relay:
    def __init__(self, b, c_on, c_off):
        self.b = Fraction(b)
        self.c_on = Fraction(c_on)
        self.c_off = Fraction(c_off)
        if self.c_off > self.c_on or self.c_off < -self.c_on:
            raise ValueError("нужно −c_on ≤ c_off ≤ c_on")

    @staticmethod
    def from_json(d, params=None):
        t = d.get("type", "general")
        need = {"ideal": ("b",), "deadzone": ("b", "c"), "hysteresis": ("b", "c"),
                "general": ("b", "c_on", "c_off")}
        if t not in need:
            raise ValueError(f"тип реле {t!r} неизвестен; есть: {', '.join(need)}")
        miss = [k for k in need[t] if k not in d]
        if miss:
            raise ValueError(f"реле {t}: нет поля {', '.join(repr(k) for k in miss)}")
        b = to_frac(d["b"], params)
        if b <= 0:
            raise ValueError("выход реле b должен быть больше нуля")
        if t in ("deadzone", "hysteresis") and to_frac(d["c"], params) < 0:
            raise ValueError("порог реле c не может быть отрицательным")
        if t == "ideal":
            return Relay(b, 0, 0)
        if t == "deadzone":
            c = to_frac(d["c"], params)
            dl = to_frac(d.get("delta", 0), params)
            return Relay(b, c + dl, c - dl)
        if t == "hysteresis":
            c = to_frac(d["c"], params)
            return Relay(b, c, -c)
        return Relay(b, to_frac(d["c_on"], params), to_frac(d["c_off"], params))

    @property
    def two_position(self):
        return self.c_off <= -self.c_on

    def N(self, a):
        """Описывающая функция N(a) = q + j q' (mpc). При a < порога — 0."""
        a = mpf(a)
        con, coff, b = frac_to_mp(self.c_on), frac_to_mp(self.c_off), frac_to_mp(self.b)
        if a <= max(con, abs(coff)) or a <= 0:
            return mpc(0)
        q = 2 * b / (mp.pi * a) * (mp.sqrt(1 - con ** 2 / a ** 2) + mp.sqrt(1 - coff ** 2 / a ** 2))
        qp = -2 * b * (con - coff) / (mp.pi * a ** 2)
        return mpc(q, qp)

    def q_max(self):
        """Максимум q(a) для реле с зоной (c_on = c_off = c > 0): 2b/(πc) при a = c√2."""
        c = frac_to_mp(self.c_on)
        return 2 * frac_to_mp(self.b) / (mp.pi * c), c * mp.sqrt(2)


def describing(relay, a_list, dps=50):
    """N(a) в точках a_list: список {a, re, im} с погрешностями."""

    def core():
        return [{"a": frac_to_mp(to_frac(a)), "N": relay.N(frac_to_mp(to_frac(a)))} for a in a_list]

    r, d = twice(core, dps)
    out = []
    for item, dd in zip(r, d):
        out.append({"a": item["a"], "re": item["N"].real, "im": item["N"].imag,
                    "err": floor_err(item["N"], dd["N"], dps)})
    return out


def deadzone_amplitudes(q, b, c):
    """Амплитуды a, при которых q(a) = 4b/(πa)√(1 − c²/a²) равно q (две или ни одной).

    x = c/a: x²(1 − x²) = κ², κ = qπc/(4b); x² = (1 ± √(1 − 4κ²))/2.
    Возвращает (большая, меньшая) или None.
    """
    b, c = frac_to_mp(b), frac_to_mp(c)
    k = q * mp.pi * c / (4 * b)
    disc = 1 - 4 * k * k
    if disc < 0:
        return None
    # не (1 − √)/2: при малом q разность теряет все цифры, и a = ∞
    x2_small = 2 * k * k / (1 + mp.sqrt(disc))
    x2_big = (1 + mp.sqrt(disc)) / 2
    return c / mp.sqrt(x2_small), c / mp.sqrt(x2_big)


# -------------------------------------------- гармоническая линеаризация

def _q_branches(relay, Q, cache=None):
    """Амплитуды a ≥ a_lo, при которых q(a) = Q (Re N(a) = Q), по ветвям.

    q(a) = 2b/(πa)·(√(1 − c_on²/a²) + √(1 − c_off²/a²)). Идеальное реле:
    одна ветвь a = 4b/(πQ). Если |c_on| = |c_off| = c (зона или
    двухпозиционное реле с гистерезисом) — замкнутая формула, две ветви.
    Иначе — деление пополам по обе стороны от максимума q (q одновершинна).
    Возвращает список (номер ветви, a)."""
    con, coff, b = frac_to_mp(relay.c_on), frac_to_mp(relay.c_off), frac_to_mp(relay.b)
    if Q <= 0:
        return []
    if con == 0 and coff == 0:
        return [(0, 4 * b / (mp.pi * Q))]
    if abs(con) == abs(coff):
        amps = deadzone_amplitudes(Q, relay.b, abs(relay.c_on))
        return [] if amps is None else [(0, amps[0]), (1, amps[1])]
    a_lo = max(con, abs(coff))
    q = lambda a: relay.N(a).real if a > a_lo else (
        2 * b / (mp.pi * a) * (mp.sqrt(max(1 - con ** 2 / a ** 2, 0)) + mp.sqrt(max(1 - coff ** 2 / a ** 2, 0))))
    if cache is not None and "a_star" in cache:
        a_star, q_star = cache["a_star"], cache["q_star"]
    else:
        # максимум q: сетка по lg a на [a_lo, 100 a_lo] и золотое сечение
        us = [a_lo * mpf(100) ** (mpf(i) / 200) for i in range(201)]
        qs = [q(u) for u in us]
        i = max(range(len(qs)), key=lambda k: qs[k])
        lo, hi = us[max(i - 1, 0)], us[min(i + 1, 200)]
        g = (mp.sqrt(5) - 1) / 2
        for _ in range(80):
            x1, x2 = hi - g * (hi - lo), lo + g * (hi - lo)
            if q(x1) > q(x2):
                hi = x2
            else:
                lo = x1
        a_star = (lo + hi) / 2
        q_star = q(a_star)
        if cache is not None:
            cache.update(a_star=a_star, q_star=q_star)
    out = []
    if Q > q_star:
        return out

    def bis(lo, hi, inc):
        for _ in range(60):  # затравка: 2^-60 отн. достаточно
            m = (lo + hi) / 2
            if (q(m) < Q) == inc:
                lo = m
            else:
                hi = m
        return (lo + hi) / 2

    if q(a_lo) <= Q:
        out.append((1, bis(a_lo, a_star, True)))
    hi = a_star * 2
    while q(hi) > Q:
        hi *= 2
    out.insert(0, (0, bis(a_star, hi, False)))
    return out


def _freq_range(L, largest_tau=False):
    """Масштабы частот линейной части: (наименьший, наибольший модуль
    ненулевых корней числителя и знаменателя, наименьшее τ > 0 или None).
    largest_tau — вернуть только наибольшее τ (или None)."""
    from .scheme import QuasiRational
    polys, taus = [], []
    if isinstance(L, QuasiRational):
        for p, t in L.num + L.den:
            polys.append(p)
            if t != 0:
                taus.append(t)
    else:
        polys += [L.num, L.den]
        if getattr(L, "tau", 0):
            taus.append(L.tau)
    if largest_tau:
        return max(taus) if taus else None
    mods = []
    with mp.workdps(30):
        for p in polys:
            if P.deg(p) > 0:
                mods += [abs(d["z"]) for d in Rt._roots_core(p) if d["z"] != 0]
    tmin = min(taus) if taus else None
    return (min(mods) if mods else None), (max(mods) if mods else None), tmin


def auto_range(L):
    """Диапазон ω по умолчанию: [min(0,01, ω_min/1000), max(100, 1000·ω_max)],
    ω_min, ω_max — модули корней числителя и знаменателя L. С запаздыванием
    решений бесконечно много: верх — max(100, 100·ω_max, 100/τ)."""
    smin, smax, tmin = _freq_range(L)
    wmin = Fraction(1, 100)
    wmax = Fraction(100)
    with mp.workdps(30):
        if smin is not None:
            wmin = min(wmin, Fraction(mp.nstr(smin / 1000, 3)))
        if smax is not None:
            # с запаздыванием решений бесконечно много: запас ×100, без него ×1000
            wmax = max(wmax, Fraction(mp.nstr(smax * (100 if tmin is not None else 1000), 3)))
    if tmin is not None:
        wmax = max(wmax, 100 / Fraction(tmin))
    return wmin, wmax


def _hb_seeds(L, relay, wmin, wmax, per_decade):
    """Затравки (a, ω) для уравнения 1 + N(a)·L(jω) = 0 по одномерному
    признаку на сетке lg ω (при 30 знаках: нужны только затравки).

    При данном ω нужное значение N = −1/L(jω). Его Re = q(a) даёт a на
    каждой ветви (_q_branches), а остаток g(ω) = q'(a) − Im(−1/L(jω))
    — одномерная функция ω. Смена знака g между соседними узлами — затравка;
    она уточняется делением пополам вдоль ветви.

    Ветвь может кончиться между узлами: q(a) на пороге реле начинается не с
    нуля, а в максимуме q обе ветви сходятся. Тогда конец ветви по ω находится
    делением пополам, и смена знака ищется на отрезке от узла до конца
    (BUG-003: цикл на 4·10⁻⁸ выше порога терялся).

    Сетка ω плотная (per_decade узлов на декаду), поэтому решение теряется
    только если на одной ветви в одном шаге сетки два корня g или если ветвь
    внутри одного шага и началась, и кончилась."""
    _smin, _smax, _tmin = _freq_range(L)
    tmax = _freq_range(L, largest_tau=True)
    with mp.workdps(30):
        lw0, lw1 = mp.log10(frac_to_mp(wmin)), mp.log10(frac_to_mp(wmax))
        n = max(int(mp.ceil((lw1 - lw0) * per_decade)), 8)
        ws = [mpf(10) ** (lw0 + (lw1 - lw0) * i / n) for i in range(n + 1)]
        if tmax:
            # с запаздыванием фаза растёт как ωτ: шаг сетки не больше π/(8τ),
            # иначе смена знака g между узлами теряется
            dmax = mp.pi / (8 * frac_to_mp(tmax))
            dense = [ws[0]]
            for w in ws[1:]:
                k = int(mp.ceil((w - dense[-1]) / dmax))
                w_prev = dense[-1]
                dense += [w_prev + (w - w_prev) * j / k for j in range(1, k + 1)] if k > 1 else [w]
            ws = dense
        seeds = []
        cache = {}
        con, coff, b = frac_to_mp(relay.c_on), frac_to_mp(relay.c_off), frac_to_mp(relay.b)

        def residuals(w):
            """{ветвь: (ω, a, g)} при данном ω."""
            Lv = L.value(mpc(0, w))
            if Lv == 0 or not mp.isfinite(abs(Lv)):
                return {}
            Nreq = -1 / Lv
            # q' — формулой: на самом пороге Relay.N уже ноль
            return {br: (w, a, -2 * b * (con - coff) / (mp.pi * a ** 2) - Nreq.imag)
                    for br, a in _q_branches(relay, Nreq.real, cache)}

        def end_of(br, inside, w):
            """Последняя точка ветви на пути от inside к узлу w, где её нет."""
            lo, hi = inside[0], w
            for _ in range(60):
                m = (lo + hi) / 2
                x = residuals(m).get(br)
                if x is None:
                    hi = m
                else:
                    lo, inside = m, x
            return inside

        def refine(br, x, y):
            """Корень g между точками x и y одной ветви."""
            for _ in range(60):
                m = residuals((x[0] + y[0]) / 2).get(br)
                if m is None:
                    break
                if (m[2] > 0) == (x[2] > 0):
                    x = m
                else:
                    y = m
            t = x[2] / (x[2] - y[2]) if x[2] != y[2] else mpf(1) / 2
            return x[1] + t * (y[1] - x[1]), x[0] + t * (y[0] - x[0])

        def fold(x, y):
            """Корень у самого максимума q(a). Обе ветви там кончаются в одной точке,
            и если на их концах x и y знаки g разные, корень лежит между концами —
            ни на одной ветви смены знака нет (R-5.6b-24)."""
            t = x[2] / (x[2] - y[2])
            return x[1] + t * (y[1] - x[1]), x[0] + t * (y[0] - x[0])

        prev, w_prev = {}, None
        for w in ws:
            check_deadline()
            cur = residuals(w)
            ends = {}
            for br in sorted(set(prev) | set(cur)):
                x, y = prev.get(br), cur.get(br)
                if w_prev is None:
                    continue
                if x is None:
                    x = ends[br] = end_of(br, y, w_prev)
                elif y is None:
                    y = ends[br] = end_of(br, x, w)
                if (x[2] > 0) != (y[2] > 0) or y[2] == 0:
                    seeds.append(refine(br, x, y))
            if len(ends) == 2 and (ends[0][2] > 0) != (ends[1][2] > 0):
                seeds.append(fold(ends[0], ends[1]))
            prev, w_prev = cur, w
    return seeds


def _hb(L, relay, wmin, wmax, per_decade):
    """Решения 1 + N(a) L(jω) = 0: затравки _hb_seeds и метод Ньютона по
    двум уравнениям (Re, Im) при рабочей точности."""
    def F(a, w):
        return 1 + relay.N(a) * L.value(mpc(0, w))

    a_lo = max(frac_to_mp(relay.c_on), abs(frac_to_mp(relay.c_off)))
    sols = []
    for a0, w0 in _hb_seeds(L, relay, wmin, wmax, per_decade):
        check_deadline()
        try:
            a, w = mp.findroot(lambda a, w: [F(a, w).real, F(a, w).imag], (mpf(a0), mpf(w0)))
        except (ValueError, ZeroDivisionError):
            continue
        a, w = mpf(a.real) if isinstance(a, mpc) else a, mpf(w.real) if isinstance(w, mpc) else w
        if a <= a_lo or w <= 0 or abs(F(a, w)) > mpf(10) ** (-mp.dps // 2):
            continue
        if not any(abs(a - s[0]) < mpf(10) ** (-mp.dps // 3) * a and abs(w - s[1]) < mpf(10) ** (-mp.dps // 3) * w
                   for s in sols):
            sols.append((a, w))
    sols.sort(key=lambda s: -s[0])
    return sols


def _cycle_stability(L, relay, a, w, rel):
    """Устойчивость автоколебания: Δ_{n−1} гармонически линеаризованного
    характеристического многочлена D(p) + (q + q' p/ω) N(p) при a(1 ± rel).
    Устойчиво, если при a(1+rel) система устойчива, а при a(1−rel) — нет.
    Только для L = N/D без запаздывания."""
    from .freq import RationalDelay
    Lr = RationalDelay.of(L)
    if Lr.tau != 0:
        return None
    Nl, Dl = P.to_mp(Lr.num), P.to_mp(Lr.den)
    out = {}
    for tag, aa in (("plus", a * (1 + rel)), ("minus", a * (1 - rel))):
        Nv = relay.N(aa)
        q, qp = Nv.real, Nv.imag
        poly = P.add(Dl, P.mul([qp / w, q], Nl))
        rs = Rt._roots_core(poly)
        hur = _hurwitz_last_mp(poly)
        out[tag] = {"a": aa, "delta_n_1": hur, "max_re": max(d["z"].real for d in rs)}
    out["stable"] = out["plus"]["max_re"] < 0 and out["minus"]["max_re"] > 0
    return out


def _hurwitz_last_mp(p):
    p = [mpf(x) for x in p]
    if p[0] < 0:
        p = [-x for x in p]
    n = len(p) - 1
    m = n - 1
    if m < 1:
        return mpf(1)
    H = mp.zeros(m, m)
    for i in range(m):
        for j in range(m):
            k = 2 * j - i + 1
            if 0 <= k <= n:
                H[i, j] = p[k]
    return mp.det(H)


def harmonic_balance(L, relay, wmin=None, wmax=None, amax=None, grid=60, rel="0.01", dps=50,
                     info=None):
    """Автоколебания по ГЛ: список {a, omega, stability, in_range} с погрешностями.

    L — линейная часть (QuasiRational или RationalDelay), relay — Relay.
    Поиск: одномерный признак на сетке lg ω (grid узлов на декаду, см.
    _hb_seeds), уточнение методом Ньютона по (a, ω).

    Диапазон ω. Просматривается объединение заданного [wmin, wmax] и
    диапазона по умолчанию auto_range(L) (масштабы корней L, 1/τ): решение
    вне заданного диапазона не теряется молча — оно выдаётся с
    in_range = False, а в info['warnings'] пишется предупреждение. Если
    wmin, wmax не заданы, берётся auto_range. amax (если задан) — граница
    амплитуды для признака in_range.
    info (словарь) получает wmin, wmax просмотра и warnings.
    """
    aw0, aw1 = auto_range(L)
    uw0 = to_frac(wmin) if wmin is not None else None
    uw1 = to_frac(wmax) if wmax is not None else None
    if uw0 is not None and uw0 <= 0:
        raise ValueError("wmin должно быть больше нуля")
    if uw0 is not None and uw1 is not None and uw1 <= uw0:
        raise ValueError("нужно wmin < wmax")
    w0 = min(aw0, uw0) if uw0 is not None else aw0
    w1 = max(aw1, uw1) if uw1 is not None else aw1
    am = to_frac(amax) if amax is not None else None
    per_decade = int(grid)

    def core():
        sols = _hb(L, relay, w0, w1, per_decade)
        out = []
        for a, w in sols:
            st = _cycle_stability(L, relay, a, w, frac_to_mp(to_frac(rel)))
            inr = ((uw0 is None or w >= frac_to_mp(uw0)) and (uw1 is None or w <= frac_to_mp(uw1))
                   and (am is None or a <= frac_to_mp(am)))
            out.append({"a": a, "omega": w, "stability": st, "in_range": inr})
        return out

    r, d = twice(core, dps)
    if len(r) == len(d or []):
        for item, dd in zip(r, d):
            item["err_a"] = floor_err(item["a"], dd["a"], dps)
            item["err_omega"] = floor_err(item["omega"], dd["omega"], dps)
    warnings = []
    if len(r) != len(d or []):
        warnings.append("число решений при двух точностях разное: err_a, err_omega не выданы")
    outside = [x for x in r if not x["in_range"]]
    if outside:
        warnings.append(f"{len(outside)} решени(е/я) вне заданного диапазона "
                        "[wmin, wmax] (или a > amax): выданы с in_range = false")
    if _freq_range(L)[2] is not None:
        warnings.append("линейная часть с запаздыванием: решений бесконечно много "
                        "(ω → ∞), выданы решения при ω ≤ wmax просмотра")
    if info is not None:
        info.update({"wmin": w0, "wmax": w1, "warnings": warnings})
    return r


def harmonic_balance_real(L, relay, dps=50):
    """ГЛ для реле с зоной без гистерезиса (q' = 0) и L = N/D без запаздывания:
    ω — корни Im L(jω) = 0 (точный многочлен от ω²), q = −1/Re L(jω),
    a — из формулы q(a) в замкнутом виде (обе амплитуды)."""
    from .freq import RationalDelay
    Lr = RationalDelay.of(L)
    if relay.c_on != relay.c_off or Lr.tau != 0:
        raise ValueError("только реле без гистерезиса и без запаздывания")

    def core():
        pu = P.cross_im_u(Lr.num, Lr.den)
        out = []
        for d in Rt._roots_core(pu) if P.deg(pu) > 0 else []:
            u = d["z"]
            if u.imag != 0 or u.real <= 0:
                continue
            w = mp.sqrt(u.real)
            re = Lr.value(w).real
            if re >= 0:
                continue
            q = -1 / re
            if relay.c_on == 0:
                amps = (4 * frac_to_mp(relay.b) / (mp.pi * q),)
            else:
                amps = deadzone_amplitudes(q, relay.b, relay.c_on)
            if amps is None:
                out.append({"omega": w, "q": q, "a_big": None, "a_small": None})
            else:
                out.append({"omega": w, "q": q, "a_big": amps[0],
                            "a_small": amps[1] if len(amps) > 1 else None})
        return out

    r, d = twice(core, dps)
    for item, dd in zip(r, d or [None] * len(r)):
        for k in ("omega", "q", "a_big", "a_small"):
            if item.get(k) is not None and dd and dd.get(k) is not None:
                item["err_" + k] = floor_err(item[k], dd[k], dps)
    return r


# ---------------------------------------------- точная линейная часть

class Channel:
    """Линейная часть num/den (правильная дробь) со входом-ступенями.

    Состояние z = (ξ, ξ', ..., ξ^(n)) системы P(D)ξ = u, u = const
    между скачками; z' = A z, A — сопровождающая матрица s·P(s). Скачок
    входа Δu меняет только ξ^(n) на Δu. Выход y = sum q_k ξ^(k).
    Хранится β = V⁻¹ z (координаты Жордана); e^{Jh} — блоки
    e^{λh} h^k/k!.
    """

    def __init__(self, num, den, source, delay=Fraction(0), sign=1):
        den = P.frac(den)
        num = P.frac(num)
        if P.deg(num) > P.deg(den):
            raise ValueError("несобственная линейная часть")
        lead = den[0]
        Pm = [c / lead for c in den]
        Qm = [c / lead for c in num]
        n = len(Pm) - 1
        self.n = n
        self.source = source
        self.delay = Fraction(delay)
        self.sign = sign
        S = P.mul(Pm, [Fraction(1), Fraction(0)])
        N = n + 1
        rs = Rt._roots_core(S)
        cols = []
        blocks = []
        for d in rs:
            lam, m = d["z"], d["mult"]
            start = len(cols)
            for k in range(m):
                cols.append([mp.binomial(i, k) * lam ** (i - k) if i >= k else mpc(0)
                             for i in range(N)])
            blocks.append((lam, start, m))
        V = mp.matrix(N, N)
        for j, col in enumerate(cols):
            for i in range(N):
                V[i, j] = col[i]
        self.V = V
        self.Vinv = mp.inverse(V)
        self.blocks = blocks
        qa = list(reversed(Qm))
        q = [(qa[k] if k < len(qa) else Fraction(0)) for k in range(N)]
        self.alpha = [sum(frac_to_mp(q[i]) * V[i, j] for i in range(N)) for j in range(N)]
        self.beta = [mpc(0)] * N
        self.t0 = mpf(0)
        self.u = mpf(0)
        self.N = N
        self._gam()
        self.lams = [b[0] for b in blocks]

    def _gam(self):
        self.gamma = []
        for lam, s, m in self.blocks:
            g = []
            for k in range(m):
                g.append(sum(self.alpha[s + a] * self.beta[s + a + k] for a in range(m - k)))
            self.gamma.append(g)

    def y(self, t, order=0):
        h = t - self.t0
        tot = mpc(0)
        for (lam, s, m), g in zip(self.blocks, self.gamma):
            # sum_k g_k h^k/k!  и производные
            cc = [g[k] / mp.factorial(k) for k in range(m)]
            for _ in range(order):
                cc = [lam * cc[k] + ((k + 1) * cc[k + 1] if k + 1 < m else 0) for k in range(m)]
            pv = mpc(0)
            for k in range(m - 1, -1, -1):
                pv = pv * h + cc[k]
            tot += mp.exp(lam * h) * pv
        return self.sign * tot.real

    def expsum(self):
        """Выход канала на текущем сегменте как экспоненциальная сумма
        (для строгого поиска нулей, модуль expsum)."""
        terms = []
        for (lam, s, m), g in zip(self.blocks, self.gamma):
            terms.append((lam, [self.sign * g[k] / mp.factorial(k) for k in range(m)], self.t0))
        return ExpSum(terms)

    def advance(self, t):
        h = t - self.t0
        if h == 0:
            return
        nb = [mpc(0)] * self.N
        for lam, s, m in self.blocks:
            e = mp.exp(lam * h)
            for a in range(m):
                acc = mpc(0)
                for k in range(m - a):
                    acc += h ** k / mp.factorial(k) * self.beta[s + a + k]
                nb[s + a] = e * acc
        self.beta = nb
        self.t0 = t
        self._gam()

    def jump(self, du):
        if du == 0:
            return
        col = self.N - 1
        self.beta = [self.beta[i] + du * self.Vinv[i, col] for i in range(self.N)]
        self.u += du
        self._gam()


def _sim(chans_x, chans_y, relay, f_jumps, t_end, s0, window, sample):
    """Ядро моделирования. Возвращает словарь результатов."""
    con, coff, b = frac_to_mp(relay.c_on), frac_to_mp(relay.c_off), frac_to_mp(relay.b)
    allch = chans_x + chans_y
    lam_all = [l for ch in allch for l in ch.lams if l != 0]
    fast = max([abs(l) for l in lam_all] + [mpf("0.1")])
    im = max([abs(l.imag) for l in lam_all] + [mpf(0)])
    hstep = mpf(1) / (4 * fast)
    if im > 0:
        hstep = min(hstep, mp.pi / im / 8)
    t_end = t_end if isinstance(t_end, mpf) else frac_to_mp(to_frac(t_end))
    # очередь прихода скачков: (время, номер, канал, Δu)
    queue = []
    cnt = [0]

    def push(t, ch, du):
        cnt[0] += 1
        heapq.heappush(queue, (t, cnt[0], ch, du))

    for tj, du in f_jumps:
        for ch in allch:
            if ch.source == "f":
                push(tj + frac_to_mp(ch.delay), ch, du)

    def x(t, order=0):
        return sum(ch.y(t, order) for ch in chans_x)

    def yv(t, order=0):
        return sum(ch.y(t, order) for ch in chans_y)

    state = [0]
    switches = []
    maxima = []
    seg_log = []  # (t0, [beta по каналам y])

    def emit_v(t, new):
        dv = b * (new - state[0])
        state[0] = new
        switches.append((t, new))
        for ch in allch:
            if ch.source == "v":
                ta = t + frac_to_mp(ch.delay)
                if ta == t:
                    ch.jump(dv)
                else:
                    push(ta, ch, dv)

    def target_state(xv):
        """Состояние реле, которое соответствует входу xv из текущего."""
        s = state[0]
        if s == 0:
            if xv > con:
                return 1
            if xv < -con:
                return -1
            return 0
        if s == 1:
            if xv < coff:
                if relay.two_position:
                    return -1
                return -1 if xv < -con else 0
            return 1
        if xv > -coff:
            if relay.two_position:
                return 1
            return 1 if xv > con else 0
        return -1

    def event_state(dirn):
        """Новое состояние при пересечении порога в направлении dirn."""
        s = state[0]
        if s == 0:
            return dirn
        if relay.two_position:
            return -s
        return 0

    def levels():
        s = state[0]
        if s == 0:
            return [(con, 1), (-con, -1)]
        if s == 1:
            return [(coff, -1)]
        return [(-coff, 1)]

    t = mpf(0)

    def apply_arrivals(tt):
        while queue and queue[0][0] <= tt:
            ta, _, ch, du = heapq.heappop(queue)
            ch.advance(ta)
            ch.jump(du)

    for ch in allch:
        ch.advance(t)
    apply_arrivals(t)
    # начальное состояние реле
    x0 = x(t)
    if s0 is not None:
        if s0 != 0:
            emit_v(t, s0)
    else:
        ns = target_state(x0)
        if relay.two_position and ns == 0:
            ns = 1 if x0 >= 0 else -1
        if ns != 0:
            emit_v(t, ns)
    guard = 0
    last_dy = None
    while t < t_end:
        tn = min(queue[0][0], t_end) if queue else t_end
        # поиск первого переключения на (t, tn]: первый нуль x − порог,
        # где x переходит порог в направлении dirn; нули ищутся строго
        # (expsum.ZeroFinder), поэтому пара близких пересечений внутри шага
        # (касание порога) не теряется
        ev = None
        xs = ExpSum([])
        for ch in chans_x:
            xs = xs + ch.expsum()
        finders = [(lev, dirn, ZeroFinder(xs.plus_constant(-lev).scaled(dirn)))
                   for lev, dirn in levels()]
        d0 = mpf(10) ** (-(mp.dps // 2)) * (1 + abs(t))
        a = t
        fvals = [zf.f.eval(a) for _, _, zf in finders]
        hc = hstep
        while a < tn and ev is None:
            bb = min(a + hc, tn)
            if bb < tn:
                # граница ячейки — в точке, где знаки всех x − порог
                # доказаны (группа нулей в полосе шума не разрезается)
                for _, _, zf in finders:
                    bb, _e = zf.reliable_point(a, bb)
            quiet = True
            for i, (lev, dirn, zf) in enumerate(finders):
                fb = zf.f.eval(bb)
                info = {}
                zs = zf.cell(a, bb, fvals[i], fb, info)
                fvals[i] = fb
                if info.get("splits") or zs:
                    quiet = False
                for tc, dz in zs:
                    # переход снизу вверх; нуль у самого начала сегмента —
                    # это порог, на котором реле только что переключилось
                    if dz == 1 and tc - t > d0:
                        if ev is None or tc < ev[0]:
                            ev = (tc, lev, dirn)
                        break
            hc = hc * 2 if quiet else hstep
            if ev is None:
                a = bb
        t_seg_end = ev[0] if ev is not None else tn
        # максимумы выхода на (t, t_seg_end] в окне: нули y' сверху вниз
        if window is not None and t_seg_end > window[0] and t < window[1]:
            lo = max(t, window[0])
            hi = min(t_seg_end, window[1])
            du = yv(lo, 1)
            if last_dy is not None and last_dy > 0 and du < 0 and lo == t:
                maxima.append((lo, yv(lo)))
            ys = ExpSum([])
            for ch in chans_y:
                ys = ys + ch.expsum()
            zf = ZeroFinder(ys.deriv())
            for tm, dz in zf.scan(lo, hi, hstep, skip_left=True):
                if dz == -1:
                    maxima.append((tm, yv(tm)))
        last_dy = yv(t_seg_end, 1)
        for ch in allch:
            ch.advance(t_seg_end)
        t = t_seg_end
        x_before = x(t)
        if ev is not None:
            new = event_state(ev[2])
            emit_v(t, new)
        apply_arrivals(t)
        # мгновенное переключение — только если вход реле скачком изменился
        # (скачок f или прямой путь); иначе x(t) лежит на пороге, и проверка
        # по округлению дала бы ложный дребезг
        jump_tol = mpf(10) ** (-mp.dps // 2) * (1 + abs(x_before))
        for _ in range(4):
            xv = x(t)
            if abs(xv - x_before) <= jump_tol:
                break
            ns = target_state(xv)
            if ns == state[0]:
                break
            emit_v(t, ns)
            x_before = xv
        guard += 1
        check_deadline()
        if guard > 10 ** 6:
            raise RuntimeError("слишком много событий")
        seg_log.append((t, [list(ch.beta) for ch in chans_y]))
    res = {"switches": switches, "maxima": maxima, "t_end": t_end}
    pos = [(tm, ym) for tm, ym in maxima if ym > 0]
    if len(pos) >= 2:
        amp = sum(ym for _, ym in pos) / len(pos)
        per = (pos[-1][0] - pos[0][0]) / (len(pos) - 1)
        res.update({"amplitude": amp, "period": per, "omega": 2 * mp.pi / per,
                    "n_maxima": len(pos), "amp_min": min(y for _, y in pos),
                    "amp_max": max(y for _, y in pos)})
    if sample is not None:
        res["sample"] = sample_from_log(seg_log, chans_y, sample)
    return res


def sample_from_log(seg_log, chans_y, times):
    """y(t) по журналу сегментов (состояния каналов y в начале сегмента)."""
    out = []
    starts = [s[0] for s in seg_log]
    import bisect
    for tq in times:
        tq = tq if isinstance(tq, mpf) else frac_to_mp(to_frac(tq))
        i = bisect.bisect_right(starts, tq) - 1
        if i < 0:
            out.append((tq, mpf(0)))
            continue
        t0, betas = seg_log[i]
        tot = mpf(0)
        for ch, bt in zip(chans_y, betas):
            sv_b, sv_t = ch.beta, ch.t0
            ch.beta, ch.t0 = bt, t0
            ch._gam()
            tot += ch.y(tq)
            ch.beta, ch.t0 = sv_b, sv_t
            ch._gam()
        out.append((tq, tot))
    return out


def build_channels(scheme, order="N"):
    """Каналы для входа реле x и выхода y.

    Порядок «N» (N → R → W): x = f − R(HW + G)·v, y = W R v.
    Порядок «R» (R → N → W): x = R f − R(HW + G)·v, y = W v.
    Запаздывания звеньев переходят в задержки каналов.
    """
    W, R, H, G = scheme.W, scheme.R, scheme.H, scheme.G
    cx, cy = [], []
    if order == "N":
        cx.append(Channel([1], [1], "f", 0, 1))
        cy.append(Channel(P.mul(W.num, R.num), P.mul(W.den, R.den), "v", W.tau + R.tau, 1))
    elif order == "R":
        cx.append(Channel(R.num, R.den, "f", R.tau, 1))
        cy.append(Channel(W.num, W.den, "v", W.tau, 1))
    else:
        raise ValueError("порядок блоков: 'N' или 'R'")
    # −R H W v
    if not H.is_zero():
        cx.append(Channel(P.prod([R.num, H.num, W.num]), P.prod([R.den, H.den, W.den]),
                          "v", R.tau + H.tau + W.tau, -1))
    if not G.is_zero():
        cx.append(Channel(P.mul(R.num, G.num), P.mul(R.den, G.den), "v", R.tau + G.tau, -1))
    return cx, cy


def relay_process(scheme, relay, f_jumps, t_end, order="N", s0=None, window=None,
                  sample=None, dps=30):
    """Процесс в системе с реле (и запаздыванием).

    f_jumps — скачки воздействия f: список (t, Δ). window — (t1, t2):
    в нём собираются максимумы y и считаются амплитуда (среднее
    положительных максимумов), период (средний интервал между ними), ω.
    Возвращает словарь с погрешностями (разность двух точностей).
    """
    # входные числа — точные дроби (to_frac: строка, дробь или число JSON по
    # кратчайшей записи); в mpf они переводятся внутри core, при рабочей
    # точности каждого прогона (раньше — при 15 знаках, ошибка до 10^-16)
    fj = [(to_frac(t), to_frac(d)) for t, d in f_jumps]
    t_end_q = to_frac(t_end)
    win_q = None if window is None else (to_frac(window[0]), to_frac(window[1]))
    smp_q = None if sample is None else [to_frac(t) for t in sample]

    def core():
        cx, cy = build_channels(scheme, order)
        w = None if win_q is None else (frac_to_mp(win_q[0]), frac_to_mp(win_q[1]))
        fjm = [(frac_to_mp(t), frac_to_mp(d)) for t, d in fj]
        smp = None if smp_q is None else [frac_to_mp(t) for t in smp_q]
        return _sim(cx, cy, relay, fjm, frac_to_mp(t_end_q), s0, w, smp)

    r, d = twice(core, dps)
    for k in ("amplitude", "period", "omega"):
        if k in r and isinstance(d, dict) and d.get(k) is not None:
            r["err_" + k] = floor_err(r[k], d[k], dps)
    # погрешность моментов переключения: разность прогонов (если число
    # переключений в прогонах совпало) плюс округление печати
    ds = d.get("switches") if isinstance(d, dict) else None
    if isinstance(ds, list) and len(ds) == len(r["switches"]):
        r["err_switches"] = [floor_err(t, (e[0] if e else None), dps)
                             for (t, _s), e in zip(r["switches"], ds)]
    else:
        r["err_switches"] = None
        r["warning"] = ("число переключений при двух точностях разное: "
                        "моменты переключений ненадёжны (касание порога?)")
    r["n_switches"] = len(r["switches"])
    return r
