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
from .common import frac_to_mp, round_key, twice, floor_err, GUARD, EXTRA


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
            item["err"] = floor_err(abs(item["z"]), raw, dps)
        if not exact or all(item["accurate"] for item in r) or d_run >= 16 * dps:
            return r
        d_run *= 2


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
        z, r = d["z"], d["err"]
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
            good = all(d["err"] <= mpf(10) ** (-dps) * abs(d["z"].real) for d in rs)
            if good or not exact or d_run >= 16 * dps:
                break
            d_run *= 2
            rs = roots(p, d_run)
        ee = floor_err(eta, ee, dps)
        em = floor_err(mu, em, dps) if mp.isfinite(em) else em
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
