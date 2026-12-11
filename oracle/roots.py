"""Корни многочленов с оценкой погрешности.

Радиус учитывает ошибку округления при вычислении |f(z_i)| (граница для
схемы Горнера 2(n+1)·eps·sum|a_k||z|^k), иначе у кратного корня с
приближёнными коэффициентами круги получились бы ложно малыми.

Метод. Для точных коэффициентов (дроби) многочлен сначала раскладывается
на множители без кратных корней (алгоритм Юна, точно). Кратность каждого
корня поэтому известна точно. Корни каждого множителя ищутся методом
Аберта–Эрлиха в mpmath; погрешность корня — радиус круга включения
Вейерштрасса r_i = n |f(z_i)| / |a_n prod_{j!=i} (z_i - z_j)|
(объединение кругов содержит все корни; изолированный круг — ровно один).

Корни на мнимой оси (точный вход). Нулевые корни выносятся точно.
Каждый множитель Юна f делится на H(s) = h(s²), h = НОД(E, O) при
f = E(s²) + s·O(s²): у H все корни f, для которых −s тоже корень.
Корни h(v) < 0 дают s = ±j√(−v) с Re = 0 ровно (их число сверяется со
Штурмом), у частного Q = f/H корней на оси нет, и знак Re каждого корня
доказан: круг включения не задевает ось. Иначе точность удваивается.
Так устойчивость по корням совпадает с точной (Раус), а η и μ не
получаются из численного «шума» Re ~ 10^-50.

Для приближённых коэффициентов (mpf) кратность точно не известна. Тогда
круги включения пересекаются у близких корней; связная компонента из m
кругов содержит ровно m корней, и погрешность каждого корня компоненты —
диаметр компоненты. Это оценка «по кратности»: у m-кратного корня она
порядка eps^(1/m).

Проверка: собственные значения сопровождающей матрицы (mp.eig) — в тестах.
"""
from __future__ import annotations

from fractions import Fraction

from mpmath import mp, mpf, mpc

from . import poly as P
from .common import frac_to_mp, round_key, twice, floor_err, check_deadline, GUARD, EXTRA


# ------------------------------------------------- метод Аберта–Эрлиха

def _aberth(c, maxit=2000):
    """Корни многочлена с коэффициентами c (mp, по убыванию), все простые."""
    c = [mpc(x) for x in c]
    n = len(c) - 1
    if n == 0:
        return []
    if n == 1:
        return [-c[1] / c[0]]
    a = [x / c[0] for x in c]
    # граница Фудзивары для модулей корней
    bnd = max(abs(a[k]) ** (mpf(1) / k) for k in range(1, n + 1)) * 2
    center = -a[1] / n
    rad = max(bnd, mpf(1)) / 2
    z = [center + rad * mp.expj(2 * mp.pi * k / n + mpf("0.4")) for k in range(n)]
    dp = P.deriv(a)
    eps = mpf(10) ** (-mp.dps + 3)
    aa = [abs(x) for x in a]
    for _ in range(maxit):
        check_deadline()
        done = True
        for i in range(n):
            pz = P.evalp(a, z[i])
            if pz == 0:
                continue
            # |p(z)| на уровне ошибки округления схемы Горнера: дальше
            # поправки — шум, корень сошёлся (иначе у плохо обусловленных
            # многочленов итерации шли бы до maxit)
            noise = abs(pz) <= 4 * (n + 1) * mp.eps * P.evalp(aa, abs(z[i]))
            dpz = P.evalp(dp, z[i])
            ratio = pz / dpz if dpz != 0 else mpc(eps)
            s = mpc(0)
            for j in range(n):
                if j != i:
                    dz = z[i] - z[j]
                    if dz != 0:
                        s += 1 / dz
            w = ratio / (1 - ratio * s)
            z[i] -= w
            if not noise and abs(w) > eps * max(abs(z[i]), mpf(1)):
                done = False
        if done:
            break
    # две итерации Ньютона для полировки
    for i in range(n):
        for _ in range(2):
            d = P.evalp(dp, z[i])
            if d != 0:
                z[i] -= P.evalp(a, z[i]) / d
    return z


def _inclusion_radii(c, z):
    """Радиусы кругов включения Вейерштрасса."""
    n = len(z)
    lead = mpc(c[0])
    out = []
    for i in range(n):
        pr = lead
        for j in range(n):
            if j != i:
                pr *= (z[i] - z[j])
        pz = P.evalp([mpc(x) for x in c], z[i])
        # граница ошибки округления схемы Горнера: 2n·eps·sum |a_k| |z|^k
        az = abs(z[i])
        bound = 2 * (n + 1) * mp.eps * P.evalp([abs(mpc(x)) for x in c], az)
        out.append(n * (abs(pz) + bound) / abs(pr) if pr != 0 else mp.inf)
    return out


def _components(z, r):
    """Связные компоненты пересекающихся кругов."""
    n = len(z)
    parent = list(range(n))

    def find(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for i in range(n):
        for j in range(i + 1, n):
            if abs(z[i] - z[j]) <= r[i] + r[j]:
                parent[find(i)] = find(j)
    comp = {}
    for i in range(n):
        comp.setdefault(find(i), []).append(i)
    return list(comp.values())


def _simple_roots(c, real_coeffs=True):
    """Корни многочлена (mp-коэффициенты) с радиусами.

    Возвращает список (z, r, isolated). Для вещественного многочлена
    изолированный круг, пересекающий ось, содержит вещественный корень:
    мнимая часть обнуляется точно.
    """
    z = _aberth(c)
    r = _inclusion_radii(c, z)
    comps = _components(z, r)
    out = []
    for comp in comps:
        if len(comp) == 1:
            i = comp[0]
            zi = z[i]
            if real_coeffs and abs(zi.imag) <= r[i]:
                zi = mpc(zi.real, 0)
            out.append((zi, r[i], True))
        else:
            # компонента из m кругов: m корней, погрешность — диаметр
            pts = [z[i] for i in comp]
            diam = mpf(0)
            for i in comp:
                for j in comp:
                    diam = max(diam, abs(z[i] - z[j]) + r[i] + r[j])
            for i in comp:
                zi = z[i]
                if real_coeffs and abs(zi.imag) <= diam:
                    pass
                out.append((zi, diam, False))
    # симметризация сопряжённых пар у вещественного многочлена
    if real_coeffs:
        fixed = []
        used = [False] * len(out)
        for i, (zi, ri, iso) in enumerate(out):
            if used[i]:
                continue
            used[i] = True
            if zi.imag == 0 or not iso:
                fixed.append((zi, ri, iso))
                continue
            best, bj = None, None
            for j, (zj, rj, isoj) in enumerate(out):
                if not used[j] and isoj:
                    d = abs(zj - mp.conj(zi))
                    if best is None or d < best:
                        best, bj = d, j
            if bj is not None:
                used[bj] = True
                zm = (zi + mp.conj(out[bj][0])) / 2
                rr = max(ri, out[bj][1])
                fixed.append((zm, rr, True))
                fixed.append((mp.conj(zm), rr, True))
            else:
                fixed.append((zi, ri, iso))
        out = fixed
    return out


def symmetric_split(f):
    """f(s) = H(s)·Q(s) для точного f с f(0) ≠ 0 (дроби, по убыванию).

    H(s) = h(s²), h = НОД(E, O), где f(s) = E(s²) + s·O(s²). Корни H —
    это все корни f, у которых −s тоже корень (s = ±√v, h(v) = 0): пары на
    мнимой оси (v < 0), вещественные пары ±a (v > 0) и четвёрки ±α ± jβ.
    У Q таких пар нет, в частности нет корней на мнимой оси.
    Возвращает (h, Q); h = [1], если пар нет.
    """
    e, o = P.even_odd(f)
    h = P.gcd(e, o) if not P.is_zero(o) else P.monic(e)
    if P.deg(h) <= 0:
        return [Fraction(1)], list(f)
    H = []
    for i, c in enumerate(h):
        H.append(c)
        if i < len(h) - 1:
            H.append(Fraction(0))
    return h, P.exact_div(f, H)


def _exact_factor_roots(f):
    """Корни свободного от квадратов точного f, f(0) ≠ 0.

    Возвращает (список (z, r, isolated), ok). ok — знак Re каждого корня
    доказан: круг включения не пересекает мнимую ось, а корни на оси
    получены точно (Re = 0) из корней v < 0 многочлена h(v).
    """
    h, Q = symmetric_split(f)
    out = []
    ok = True
    if P.deg(Q) > 0:
        for z, r, iso in _simple_roots(P.to_mp(Q), True):
            out.append((z, r, iso))
            if not iso or abs(z.real) <= r:
                ok = False
    if P.deg(h) > 0:
        n_neg = P.sturm_count(h, None, Fraction(0))
        neg = 0
        for v, r, iso in _simple_roots(P.to_mp(h), True):
            if not iso or abs(v) <= r:
                ok = False
            # |√v − √v'| ≤ |v − v'| / sqrt(|v| − r) на круге, не задевающем разрез
            rs = r / mp.sqrt(abs(v) - r) if abs(v) > r else mp.sqrt(r) * 2
            if v.imag == 0 and v.real < 0:
                neg += 1
                w = mp.sqrt(-v.real)
                out.append((mpc(0, w), rs, iso))
                out.append((mpc(0, -w), rs, iso))
            elif v.imag == 0:
                a = mp.sqrt(v.real)
                out.append((mpc(a, 0), rs, iso))
                out.append((mpc(-a, 0), rs, iso))
            elif v.imag > 0:
                s = mp.sqrt(v)
                for zz in (s, -s, mp.conj(s), -mp.conj(s)):
                    out.append((zz, rs, iso))
        if neg != n_neg:
            ok = False
    return out, ok


def _roots_core(p, adaptive=True):
    """Ядро: список словарей {z, mult, err, isolated} при текущей точности.

    Точный вход: нулевые корни выносятся точно; каждый множитель Юна
    делится на симметричную часть H(s) = h(s²) (см. symmetric_split).
    Корни на мнимой оси получаются с Re = 0 точно, знак Re остальных
    доказан кругами включения. Если круги не изолированы, задевают ось
    или радиус больше 10^-(dps − 15) от |z|, точность удваивается
    (до 4 раз); результат остаётся при повышенной точности.
    """
    p = P.trim(p)
    exact = all(isinstance(c, (Fraction, int)) for c in p)
    if P.deg(p) <= 0:
        return []
    res = []
    if exact:
        p = [Fraction(c) for c in p]
        k0 = 0
        while len(p) > 1 and p[-1] == 0:
            p = p[:-1]
            k0 += 1
        if k0:
            res.append({"z": mpc(0), "mult": k0, "err": mpf(0), "isolated": True,
                        "sign_proved": True})
        factors, _ = P.squarefree(p) if P.deg(p) > 0 else ([], None)
        target_digits = mp.dps - 15
        for f, k in factors:
            wp = mp.dps
            for attempt in range(5):
                with mp.workdps(wp):
                    rts, ok = _exact_factor_roots(f)
                    good = ok and all(
                        r <= mpf(10) ** (-target_digits) * abs(z) for z, r, _ in rts)
                if good or not adaptive or attempt == 4:
                    break
                wp *= 2
            for z, r, iso in rts:
                res.append({"z": z, "mult": k, "err": r, "isolated": iso, "sign_proved": ok})
    else:
        pm = [mp.mpmathify(c) for c in p]
        real = all(mpc(c).imag == 0 for c in pm)
        for z, r, iso in _simple_roots(pm, real):
            res.append({"z": z, "mult": 1, "err": r, "isolated": iso})
    res.sort(key=lambda d: round_key(d["z"]))
    return res


def roots(p, dps: int = 50):
    """Корни многочлена p (коэффициенты по убыванию).

    Возвращает список словарей:
      z — корень (mpc), mult — кратность, err — оценка погрешности
      (радиус включения плюс разность прогонов двух точностей),
      isolated — изолирован ли круг включения,
      accurate — достигнута ли заказанная точность (err ≤ 10^-dps·|z|).
    Кратный корень (точные коэффициенты) выдаётся один раз с mult = k.

    Для точного входа рабочая точность удваивается, пока у всех корней
    не будет err ≤ 10^-dps·|z| (близкие корни; до 16·dps знаков). Для
    приближённого входа (mpf) точность ограничена самими коэффициентами:
    тогда accurate = False честно говорит, что заказанная точность не
    достигнута.
    """
    exact = all(isinstance(c, (Fraction, int)) for c in P.trim(p))
    d_run = dps
    while True:
        r, d = twice(_roots_core, d_run, p)
        for item, dd in zip(r, d if isinstance(d, list) else [None] * len(r)):
            extra = dd["z"] if (dd and dd.get("z") is not None) else mpf(0)
            raw = item["err"] + extra
            item["accurate"] = bool(raw <= mpf(10) ** (-dps) * abs(item["z"])) \
                if item["z"] != 0 else bool(raw <= mpf(10) ** (-dps))
            # err_method — оценка ошибки счёта (радиус включения плюс разность
            # прогонов) без округления печати: по ней решается, достигнута ли
            # точность, и строятся err_eta, err_mu
            item["err_method"] = raw
            # err — радиус круга вокруг напечатанного z: покрывает и округление
            # печати Re и Im (dps цифр каждая). err_re, err_im — то же для
            # каждой части отдельно (у корня у оси Re мала, и общий err
            # определяется округлением Im)
            _set_errs(item, dps)
        if not exact or all(item["accurate"] for item in r) or d_run >= 16 * dps:
            return r
        d_run *= 2


def _set_errs(item, dps):
    """err, err_re, err_im корня для печати с dps цифрами (из err_method)."""
    raw = item["err_method"]
    item["err"] = floor_err(item["z"], raw, dps)
    item["err_re"] = floor_err(item["z"].real, raw, dps)
    item["err_im"] = floor_err(item["z"].imag, raw, dps)


def expand(rs):
    """Список корней с повторами по кратности."""
    out = []
    for d in rs:
        out.extend([d["z"]] * d["mult"])
    return out


def stability_indices(rs, stable=None):
    """Степень устойчивости η = min|Re| и колебательность μ = max|Im/Re|.

    Только для устойчивой системы. stable — точное решение об
    устойчивости (Раус в дробях, routh.is_stable), если вход точный;
    при stable = False ответ (None, None) без взгляда на численные Re.
    Без него устойчивость решается по корням: корень на мнимой оси
    (точный вход) имеет Re = 0 ровно, и тогда тоже (None, None).
    """
    if stable is False:
        return None, None
    zs = expand(rs)
    if not zs or any(z.real >= 0 for z in zs):
        return None, None
    eta = min(-z.real for z in zs)
    mu = max(abs(z.imag) / (-z.real) for z in zs)
    return eta, mu


def stability_indices_err(rs, stable=None):
    """η, μ и их строгие оценки погрешности по кругам включения корней.

    У корня z с погрешностью r (радиус круга) a = −Re z и b = |Im z|
    известны с точностью r. Тогда
      η_ист ∈ [min(a_i − r_i), a_* + r_*] (* — корень с наименьшим a),
      err_eta = max(r_*, max{r_i : a_i − r_i < η});
      μ_i ∈ [max(b_i − r_i, 0)/(a_i + r_i), (b_i + r_i)/(a_i − r_i)],
      err_mu = max(max μ_i⁺ − μ, μ − max μ_i⁻) (бесконечность, если
      какой-то круг задевает мнимую ось: a_i ≤ r_i).
    Возвращает (eta, mu, err_eta, err_mu) или (None,)*4 для неустойчивой.
    """
    eta, mu = stability_indices(rs, stable)
    if eta is None:
        return None, None, None, None
    items = []
    for d in rs:
        z, r = d["z"], d.get("err_method", d["err"])
        items.append((-z.real, abs(z.imag), r))
    a_s, _, r_s = min(items, key=lambda it: it[0])
    err_eta = max([r_s] + [r for a, _, r in items if a - r < eta])
    hi = mpf(0)
    lo = mpf(0)
    for a, b, r in items:
        hi = max(hi, (b + r) / (a - r) if a > r else mp.inf)
        lo = max(lo, max(b - r, mpf(0)) / (a + r))
    err_mu = max(hi - mu, mu - lo)
    return eta, mu, err_eta, err_mu


def indices(p, dps: int = 50, stable=None, rs=None):
    """η и μ многочлена p с оценками погрешности (для команды roots).

    Корень у мнимой оси (|Re z| ≪ |z|) по умолчанию считается до
    10^-dps·|z| абсолютно, и у η верны лишь несколько знаков. Поэтому для
    точного входа точность корней удваивается (до 16·dps), пока у каждого
    корня err ≤ 10^-dps·|Re z|. Тогда η и μ верны до dps знаков. Оценки
    err_eta, err_mu строгие (stability_indices_err) и выдаются всегда.
    Возвращает (eta, mu, err_eta, err_mu, rs) — rs использованные корни.
    """
    exact = all(isinstance(c, (Fraction, int)) for c in P.trim(p))
    rs = roots(p, dps) if rs is None else rs
    d_run = dps
    with mp.workdps(16 * dps + GUARD + EXTRA):
        while True:
            eta, mu, ee, em = stability_indices_err(rs, stable)
            if eta is None:
                return None, None, None, None, rs
            good = all(d.get("err_method", d["err"]) <= mpf(10) ** (-dps) * abs(d["z"].real) for d in rs)
            if good or not exact or d_run >= 16 * dps:
                break
            d_run *= 2
            rs = roots(p, d_run)
        ee = floor_err(eta, ee, dps)
        em = floor_err(mu, em, dps) if mp.isfinite(em) else em
        # корни, уточнённые при большей точности, печатаются с dps цифрами:
        # err пересчитывается для этой печати
        for d in rs:
            if "err_method" in d:
                _set_errs(d, dps)
    return eta, mu, ee, em, rs


def companion_eig(p):
    """Собственные значения сопровождающей матрицы (контроль)."""
    pm = [mp.mpmathify(frac_to_mp(c)) for c in P.trim(p)]
    n = len(pm) - 1
    A = mp.zeros(n, n)
    for j in range(n):
        A[0, j] = -pm[j + 1] / pm[0]
    for i in range(1, n):
        A[i, i - 1] = 1
    ev = mp.eig(A, left=False, right=False)
    return sorted(ev, key=round_key)


# ------------------------------------------- квазимногочлены (запаздывание)

def quasi_value(terms, s):
    """sum P_k(s) e^{-tau_k s}; terms — список (poly, tau)."""
    v = mpc(0)
    for pk, tk in terms:
        v += P.evalp(P.to_mp(pk), s) * mp.exp(-frac_to_mp(tk) * s)
    return v


def quasi_track(terms_of, tau_target, start, steps=200):
    """Продолжение корня квазимногочлена по запаздыванию.

    terms_of(tau) -> список (poly, tau_k) при данном запаздывании;
    start — корень при tau = 0. Корень ведётся методом Ньютона (mp.findroot)
    шагами по tau. Возвращает корень при tau_target.
    """
    z = mpc(start)
    tt = frac_to_mp(Fraction(tau_target) if not isinstance(tau_target, Fraction)
                    else tau_target)
    for k in range(1, steps + 1):
        tau = tt * k / steps
        terms = terms_of(tau)
        z = mp.findroot(lambda s: _qv(terms, s), z)
    return z


def _qv(terms, s):
    v = mpc(0)
    for pk, tk in terms:
        v += P.evalp(P.to_mp(pk), s) * mp.exp(-tk * s)
    return v


# ------------------- продолжение корней квазимногочлена (адаптивное)

class QuasiFamily:
    """F(s, t) = Σ_k P_k(s)·e^{−c_k·t·s}: запаздывания линейны по параметру t.

    terms — список (P_k, c_k): P_k — точные коэффициенты по убыванию,
    c_k ≥ 0 — дробь (запаздывание при t = 1). t может быть комплексным
    (обход точки слияния корней в комплексной плоскости параметра)."""

    def __init__(self, terms):
        self.terms = [(P.frac(p), Fraction(c)) for p, c in terms]
        if any(c < 0 for _p, c in self.terms):
            raise ValueError("запаздывание должно быть неотрицательным")

    def _mp(self):
        key = mp.prec
        if getattr(self, "_cache_prec", None) != key:
            self._cache = [(P.to_mp(p), P.to_mp(P.deriv(p)) if len(p) > 1 else [mpf(0)],
                            P.to_mp(P.deriv(P.deriv(p))) if len(p) > 2 else [mpf(0)],
                            frac_to_mp(c)) for p, c in self.terms]
            self._cache_prec = key
        return self._cache

    def eval(self, s, t):
        """(F, F_s, F_t, mag): mag — сумма модулей слагаемых F (для округления)."""
        F = Fs = Ft = mpc(0)
        mag = mpf(0)
        for p, dp, _ddp, c in self._mp():
            e = mp.exp(-c * t * s)
            pv = P.evalp(p, s)
            F += pv * e
            Fs += (P.evalp(dp, s) - c * t * pv) * e
            Ft += (-c * s) * pv * e
            mag += abs(pv * e)
        return F, Fs, Ft, mag

    def d2_bound(self, z, rho, t):
        """Строгая оценка sup |F_ss| на круге |s − z| ≤ rho при вещественном t ≥ 0."""
        tot = mpf(0)
        R = abs(z) + rho
        for p, dp, ddp, c in self._mp():
            ct = c * abs(t)
            ab = lambda q: P.evalp([abs(x) for x in q], R)
            poly = ab(ddp) + 2 * ct * ab(dp) + ct * ct * ab(p)
            tot += poly * mp.exp(-ct * (mpc(z).real - rho))
        return tot * (1 + mpf(2) ** -20)


class _TrackFail(Exception):
    pass


def _track(fam, z0, val, beta, steps):
    """Корень F(s, t) = 0 вдоль пути t(u) = val·(u + jβ·u(1 − u)), u: 0 → 1.

    Предиктор — шаг Эйлера по dz/du = −F_t/F_s·dt/du, корректор — Ньютон.
    Шаг принимается, если Ньютон сошёлся за ≤ 6 итераций и поправка мала
    против шага предиктора (иначе шаг делится пополам: так корень не
    перескакивает на соседний). Шаг меньше 1e-9 — отказ (_TrackFail):
    путь проходит слишком близко к точке слияния корней."""
    tol = mpf(10) ** (-(mp.dps - 5))
    z = mpc(z0)
    u = mpf(0)
    du = mpf(1) / steps
    vm = frac_to_mp(val)
    tp = lambda uu: vm * mpc(uu, beta * uu * (1 - uu))
    dtp = lambda uu: vm * mpc(1, beta * (1 - 2 * uu))
    while u < 1:
        check_deadline()
        du = min(du, 1 - u)
        if du < mpf(10) ** -9:
            raise _TrackFail("шаг продолжения стал меньше 1e-9")
        F, Fs, Ft, _m = fam.eval(z, tp(u))
        if Fs == 0:
            raise _TrackFail("F_s = 0: кратный корень на пути")
        zp = z - du * Ft / Fs * dtp(u)
        t1 = tp(u + du)
        zc = zp
        ok = False
        for it in range(8):
            F, Fs, _Ft, _m = fam.eval(zc, t1)
            if Fs == 0:
                break
            dz = F / Fs
            zc -= dz
            if abs(dz) <= tol * max(1, abs(zc)):
                ok = it <= 5
                break
        pred = abs(zp - z)
        if ok and abs(zc - zp) <= mpf("0.3") * pred + tol * max(1, abs(zc)):
            z, u = zc, u + du
            du *= mpf("1.5")
        else:
            du /= 2
    return z


def quasi_root(fam, z0, val, steps=200):
    """Продолжение корня z0 (при t = 0) до t = val с оценкой погрешности.

    Сначала путь по вещественному t. Если он проходит через точку слияния
    корней (кратный корень при вещественном t: так у s + e^{−τs} при
    τ = 1/e два вещественных корня сливаются и уходят в комплексную пару),
    шаг падает до нуля; тогда путь обходит такие точки в комплексной
    плоскости параметра: t(u) = val·(u + jβu(1 − u)), β = 0,25; 0,5; 1.
    Конец пути — вещественный t = val. При обходе сверху и снизу корни
    сопряжены; выдаётся один из пары, второй — сопряжённый.

    Возвращает (z, path, err): err — радиус круга, в котором по теореме
    Руше ровно один корень F(s, val) (None, если оценка не получилась)."""
    last = None
    for beta, path in ((0, "real"), (mpf("0.25"), "complex"), (mpf("0.5"), "complex"),
                       (mpf(1), "complex")):
        try:
            z = _track(fam, z0, val, beta, steps)
            break
        except _TrackFail as e:
            last = e
    else:
        raise _TrackFail(str(last))
    # полировка при t = val и круг Руше: g(s) = F0 + F_s0·(s − z) имеет один
    # нуль в круге радиуса ρ, и |F − g| ≤ M2·ρ²/2 < |g| на окружности
    vm = frac_to_mp(val)
    for _ in range(4):
        F, Fs, _Ft, _m = fam.eval(z, vm)
        if Fs == 0:
            break
        z -= F / Fs
    F, Fs, _Ft, mag = fam.eval(z, vm)
    rnd = mpf(10) ** (-(mp.dps - 5)) * (mag + 1)
    f0 = abs(F) + rnd
    fs = abs(Fs) - rnd
    err = None
    if fs > 0:
        rho = 2 * f0 / fs
        M2 = fam.d2_bound(z, rho, vm)
        if f0 + M2 * rho ** 2 / 2 < fs * rho:
            err = rho
    if z.imag != 0 and abs(z.imag) <= (err if err is not None else 0):
        z = mpc(z.real, 0)  # круг с одним корнем задевает ось: корень вещественный
    return z, path, err


def quasi_roots(fam, val, count=2, steps=200, dps=50):
    """count самых правых корней F(s, val) продолжением от корней F(s, 0).

    Корни при t = 0 — корни многочлена Σ P_k (точно, roots). Считается
    дважды (twice); err — радиус круга Руше плюс разность прогонов плюс
    половина единицы последнего напечатанного знака. Ответ по корню:
    start, root, err (None — «оценки нет»), path (real/complex), status.

    Ограничение: при t > 0 из −∞ приходят новые корни; правее ведомых
    корней могут оказаться другие. Полного поиска нет."""
    D0 = [Fraction(0)]
    for p, _c in fam.terms:
        D0 = P.add(D0, p)
    if P.deg(D0) < 1:
        raise ValueError("при значении параметра 0 характеристический многочлен — константа")
    rs0 = roots(D0, dps)
    starts = sorted(rs0, key=lambda d: -d["z"].real)[:count]

    def core():
        out = []
        for d0 in starts:
            z0 = d0["z"]
            if d0["mult"] > 1:
                out.append({"start": z0, "root": None, "err": None, "path": None,
                            "status": "multiple_start",
                            "message": f"корень кратности {d0['mult']} при параметре 0: "
                                       "продолжение не определено"})
                continue
            # корень при t = 0 — уточняем при рабочей точности
            z0 = _roots_at_prec(D0, z0)
            try:
                z, path, err = quasi_root(fam, z0, val, steps)
            except _TrackFail as e:
                out.append({"start": z0, "root": None, "err": None, "path": None,
                            "status": "failed",
                            "message": f"продолжение не удалось ({e}): путь проходит через "
                                       "точку слияния корней; оценки нет"})
                continue
            F, _Fs, _Ft, _m = fam.eval(z, frac_to_mp(val))
            out.append({"start": z0, "root": z, "err": err, "path": path,
                        "status": "ok" if err is not None else "no_estimate",
                        "residual": abs(F)})
        return out

    r, d = twice(core, dps)
    for item, dd in zip(r, d if isinstance(d, list) else [None] * len(r)):
        if item["root"] is None:
            continue
        diff = dd.get("root") if isinstance(dd, dict) else None
        if item["err"] is None or diff is None:
            item["err"] = None
            item["status"] = "no_estimate"
            item["message"] = "оценки нет: круг Руше не построен или прогоны разошлись"
        else:
            item["err"] = floor_err(item["root"], item["err"] + diff, dps)
    return r


def _roots_at_prec(p, z0):
    """Уточнить простой корень точного многочлена Ньютоном при текущей точности."""
    pm = P.to_mp(p)
    dp = P.deriv(pm)
    z = mpc(z0)
    for _ in range(mp.prec):
        d = P.evalp(dp, z)
        if d == 0:
            break
        dz = P.evalp(pm, z) / d
        z -= dz
        if abs(dz) <= mpf(10) ** (-(mp.dps - 3)) * max(1, abs(z)):
            break
    if z.imag != 0 and abs(z.imag) <= mpf(10) ** (-(mp.dps - 5)) * max(1, abs(z)):
        z = mpc(z.real, 0)
    return z
