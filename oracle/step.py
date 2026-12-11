"""Переходная h(t) и весовая w(t) функции и прямые показатели качества.

Метод: h(t) — оригинал N(s)/(s D(s)) по вычетам (модуль lti), строго
правильная дробь при deg N ≤ deg D; w(t) = h'(t) при t > 0 (при
бисобственной Φ у w есть ещё δ-функция в нуле с весом h(0+)).
Независимая проверка — матричная экспонента (lti.expm_response, тесты).

Показатели (Бесекерский, Попов, гл. 8; методички кафедры):
  y∞ = Φ(0) = N(0)/D(0) — точный предел (только для устойчивой системы);
  hmax, tмакс — глобальный максимум h(t) при t ≥ 0 (корень w(t) = 0);
  σ = (hmax − y∞)/|y∞| · 100 %; при y∞ < 0 — минимум и знак наоборот;
  у монотонного процесса σ = 0, tмакс = None (sup h = y∞ не достигается);
  tр — последний момент, когда |h(t) − y∞| = Δ·|y∞| (Δ = 0,05 или 0,02).

Устойчивость — точно, таблицей Рауса (корни на мнимой оси дают статус
'neutral', правые — 'unstable'; показатели тогда не считаются).

Поиск экстремумов и tр. Экстремумы h — нули w(t), найденные строго
(модуль expsum: на каждом шаге сетки доказывается, что нулей нет или
f монотонна, иначе шаг делится; пара близких нулей не теряется).
Оценка хвоста b(T) ≥ sup_{t≥T}|h − y∞| строгая (сумма модулей слагаемых,
каждое монотонно убывает при t ≥ T).
  σ: [0, A] просматривается целиком, A удваивается, пока найденный
     выброс не больше b(A) (глобальный максимум дальше A не лежит).
  tр: T_end — где b(T_end) < Δ|y∞|; окна просматриваются от T_end назад,
     пока не найден последний экстремум за трубкой. Он отделяет участок
     монотонности, на котором выход из трубки единственный; он уточняется
     методом Иллинойс. Время не растёт с числом колебаний до tр (малое ξ).
"""
from __future__ import annotations

from fractions import Fraction

from mpmath import mp, mpf, mpc

from . import poly as P
from . import roots as Rt
from .common import frac_to_mp, to_frac, twice, floor_err, check_deadline
from .lti import Modal
from .expsum import ExpSum, ZeroFinder


def bracket_root(f, a, b, fa=None, fb=None, tol=None, maxit=None):
    """Корень f на [a, b] при f(a) f(b) ≤ 0: Иллинойс с подстраховкой делением.

    Если за три шага отрезок не сократился вдвое, делается шаг деления
    пополам. Так сходимость гарантирована (не медленнее деления), а у
    простого корня она сверхлинейная.
    """
    fa = f(a) if fa is None else fa
    fb = f(b) if fb is None else fb
    if fa == 0:
        return a
    if fb == 0:
        return b
    if (fa > 0) == (fb > 0):
        raise ValueError("нет смены знака")
    tol = tol or mpf(10) ** (-mp.dps + 3) * max(abs(a), abs(b), mpf(1))
    maxit = maxit or 8 * mp.prec + 100
    side = 0
    widths = []
    for it in range(maxit):
        if it % 64 == 63:
            check_deadline()
        wdt = abs(b - a)
        if wdt <= tol:
            break
        widths.append(wdt)
        c = (a * fb - b * fa) / (fb - fa)
        if not (min(a, b) < c < max(a, b)) or (len(widths) > 3 and wdt > widths[-4] / 2):
            c = (a + b) / 2
            widths.clear()
        fc = f(c)
        if fc == 0:
            return c
        if (fc > 0) == (fb > 0):
            b, fb = c, fc
            if side == -1:
                fa /= 2
            side = -1
        else:
            a, fa = c, fc
            if side == 1:
                fb /= 2
            side = 1
    return (a + b) / 2


class StepResponse:
    """h(t) для Φ = num/den (точные многочлены, deg num ≤ deg den).

    Устойчивость решается точно, таблицей Рауса в дробях (routh_table),
    а не по знаку численной Re корня: у корня на мнимой оси Re ровно 0.
    status: 'stable' — все корни слева; 'neutral' — правых нет, есть корни
    на мнимой оси (граница устойчивости, процесс не затухает);
    'unstable' — есть правые корни.
    """

    def __init__(self, num, den):
        from . import routh as Ro
        self.num = P.frac(num)
        self.den = P.frac(den)
        if P.deg(self.num) > P.deg(self.den):
            raise ValueError("Φ несобственная: deg N > deg D")
        self.h = Modal(self.num, P.mul(self.den, [Fraction(1), Fraction(0)]))
        self.roots = Rt._roots_core(self.den)
        tab = Ro.routh_table(self.den)
        self.n_right, self.n_imag = tab["n_right"], tab["n_imag"]
        self.stable = self.n_right == 0 and self.n_imag == 0
        self.status = "stable" if self.stable else ("neutral" if self.n_right == 0 else "unstable")
        d0 = P.evalp(self.den, Fraction(0))
        self.y_inf_exact = (P.evalp(self.num, Fraction(0)) / d0) if (d0 != 0) else None
        self.y_inf = frac_to_mp(self.y_inf_exact) if (self.stable and d0 != 0) else None

    def __call__(self, t):
        return self.h.eval(t)

    def w(self, t):
        return self.h.eval(t, 1)

    def expsum(self, order=0):
        f = ExpSum.from_modal(self.h)
        for _ in range(order):
            f = f.deriv()
        return f

    def scales(self):
        lam = [d["z"] for d in self.roots if d["z"] != 0]
        if not lam:
            return mpf(1), mpf(1)
        fast = max(abs(z) for z in lam)
        im = max([abs(z.imag) for z in lam] + [mpf(0)])
        h = mpf(1) / (4 * fast)
        if im > 0:
            h = min(h, mp.pi / im / 8)
        slow = min(-z.real for z in lam) if self.stable else None
        return h, slow


def _extrema(sr, t0, t1, h):
    """Экстремумы h(t) на (t0, t1]: нули w(t), найденные строго
    (expsum.ZeroFinder): со сменой знака и «касания» (кратный нуль чётной
    кратности или группа нулей в полосе шума без смены знака; точка —
    кандидат в экстремум, сдвиг в пределах полосы меняет h ниже 10^-dps)."""
    zf = ZeroFinder(sr.expsum(1))
    return [t for t, _d in zf.scan(t0, t1, h, skip_left=(t0 == 0))]


MAX_DOUBLINGS = 200


def _tail_end(tail, T0, level):
    """Наименьшее (с точностью ~10^-6 отн.) T ≥ T0, где строгая оценка
    хвоста tail(T) < level. tail(T) монотонно убывает при T ≥ T0."""
    hi = T0
    k = 0
    while True:
        check_deadline()
        b = tail(hi)
        if b is not None and b < level:
            break
        hi *= 2
        k += 1
        if k > MAX_DOUBLINGS:
            raise RuntimeError("процесс не затухает: отклонение от y∞ не уходит в трубку")
    if k == 0:
        return hi
    lo = hi / 2
    # деление пополам: tail(lo) ≥ level, tail(hi) < level
    while hi - lo > mpf(10) ** -6 * hi:
        mid = (lo + hi) / 2
        b = tail(mid)
        if b is not None and b < level:
            hi = mid
        else:
            lo = mid
    return hi


def _indicators(num, den, band, T=None):
    sr = StepResponse(num, den)
    res = {"stable": sr.stable, "status": sr.status, "y_inf": sr.y_inf,
           "h0": sr(mpf(0))}
    eta, mu = Rt.stability_indices(sr.roots, sr.stable)
    res["eta"], res["mu"] = eta, mu
    if not sr.stable:
        res["message"] = ("система на границе устойчивости: корни на мнимой оси, "
                          "процесс не затухает; y∞, σ, tр не определены"
                          if sr.status == "neutral" else
                          "система неустойчива: есть корни справа; y∞, σ, tр не определены")
        return res
    if sr.y_inf is None or sr.y_inf == 0:
        res["message"] = "y∞ = 0: σ и tр относительно y∞ не определены"
        return res
    h, slow = sr.scales()
    yinf = sr.y_inf
    # Δ — точная дробь: в mpf она переводится здесь, при рабочей точности
    band_mp = frac_to_mp(band) if isinstance(band, Fraction) else mpf(band)
    tol_band = band_mp * abs(yinf)
    # отклонение h − y∞ и строгая оценка его хвоста sup_{t ≥ T}|h − y∞|
    dev = sr.expsum(0).without_constant()
    t_mono = dev.tail_start()

    def tail(TT):
        return dev.tail_bound(max(TT, t_mono)) if TT >= t_mono else None

    tiny = mpf(10) ** (-mp.dps) * abs(yinf)
    sg = 1 if yinf > 0 else -1
    vals = []          # (t, h(t)) экстремумов на просмотренной части
    if T is not None:
        T = frac_to_mp(T) if isinstance(T, Fraction) else mpf(T)
        vals = [(t, sr(t)) for t in _extrema(sr, mpf(0), T, h)]
        scanned = T
        cand = vals + [(mpf(0), sr(mpf(0)))]
        tmax, hmax = max(cand, key=lambda p: sg * p[1])
        over = sg * (hmax - yinf)
        T_end = T
    else:
        # 1) σ: просмотр [0, A] с удвоением A, пока найденный выброс не
        # больше оценки хвоста за A (глобальный экстремум не может лежать
        # дальше) или пока хвост не стал ниже 10^-dps (монотонный процесс)
        lams = [abs(d["z"]) for d in sr.roots if d["z"] != 0]
        fast = max(lams) if lams else mpf(1)
        A = max(t_mono, mpf(10) / fast, 8 * h)
        scanned = mpf(0)
        k = 0
        while True:
            check_deadline()
            vals += [(t, sr(t)) for t in _extrema(sr, scanned, A, h)]
            scanned = A
            cand = vals + [(mpf(0), sr(mpf(0)))]
            tmax, hmax = max(cand, key=lambda p: sg * p[1])
            over = sg * (hmax - yinf)
            b = tail(A)
            if b is not None and (over > b or b < tiny):
                break
            A *= 2
            k += 1
            if k > MAX_DOUBLINGS:
                raise RuntimeError("процесс не затухает")
        # 2) tр: за T_end строго |h − y∞| < Δ|y∞|, поэтому последний выход
        # из трубки раньше T_end. Нужен лишь последний экстремум за трубкой:
        # окна просматриваются от T_end назад (длина удваивается), пока он не
        # найден. Время счёта не зависит от числа колебаний до него — при
        # малом ξ это главное ускорение (раньше просматривалось всё [0, T]).
        T_end = _tail_end(tail, max(t_mono, mpf(1) / fast), tol_band)
        if T_end > scanned:
            L = 32 * h  # несколько периодов; дальше длина окна удваивается
            hi = T_end
            back = []
            while hi > scanned:
                check_deadline()
                lo = max(scanned, hi - L)
                found = [(t, sr(t)) for t in _extrema(sr, lo, hi, h)]
                back = found + back
                if any(abs(v - yinf) > tol_band for _t, v in found):
                    break
                hi = lo
                L *= 2
            vals = vals + back
    if over > 0:
        res["t_max"], res["h_max"] = tmax, hmax
        res["sigma"] = over / abs(yinf) * 100
    else:
        # перерегулирования нет: sup h = y∞ не достигается
        res["t_max"], res["h_max"] = None, yinf
        res["sigma"] = mpf(0)
    vals.sort(key=lambda p: p[0])
    res["extrema"] = vals
    # время регулирования: последний экстремум за трубкой (до T_end)
    last = None
    for t, v in vals:
        if t <= T_end and abs(v - yinf) > tol_band:
            last = t
    if last is None:
        if abs(sr(mpf(0)) - yinf) > tol_band:
            last = mpf(0)
        else:
            res["t_r"] = mpf(0)
            return res
    nxt = next((t for t, _ in vals if t > last), max(T_end, scanned))
    sgn = 1 if sr(last) > yinf else -1
    g = lambda t: sgn * (sr(t) - yinf) - tol_band
    res["t_r"] = bracket_root(g, last, nxt)
    res["T_search"] = T_end
    return res


def indicators(num, den, band="0.05", dps=50, T=None):
    """Показатели переходной функции Φ = num/den при единичной ступеньке.

    Возвращает y_inf, h_max, t_max, sigma (%), t_r, eta, mu, stable и
    оценки погрешности err_* (разность двух точностей плюс половина
    единицы последнего напечатанного знака).
    band — Δ трубки: дробь, строка или число (переводится в дробь точно,
    в mpf — уже при рабочей точности внутри twice).
    T — окно поиска (по умолчанию — до строгого затухания, см. _indicators).
    """
    band = to_frac(band)
    r, d = twice(_indicators, dps, num, den, band, T)
    out = dict(r)
    for k in ("y_inf", "h_max", "t_max", "sigma", "t_r", "eta", "mu", "h0"):
        if r.get(k) is not None:
            e = d.get(k) if isinstance(d, dict) else None
            out["err_" + k] = floor_err(r[k], e, dps)
    out.pop("extrema", None)
    return out


def curve(num, den, times, dps=50):
    """h(t) и w(t) в заданных точках."""

    # моменты — точные дроби (число JSON — по кратчайшей записи, to_frac);
    # в mpf они переводятся внутри core, при рабочей точности
    tq = [t if isinstance(t, mpf) else to_frac(t) for t in times]

    def core():
        sr = StepResponse(num, den)
        out = []
        for t in tq:
            tm = t if isinstance(t, mpf) else frac_to_mp(t)
            out.append({"t": tm, "h": sr(tm), "w": sr.w(tm)})
        return out

    r, d = twice(core, dps)
    for item, dd in zip(r, d):
        item["err_h"] = floor_err(item["h"], dd["h"], dps)
        item["err_w"] = floor_err(item["w"], dd["w"], dps)
    return r
