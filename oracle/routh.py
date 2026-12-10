"""Критерии Рауса и Гурвица в точной рациональной арифметике.

Таблица Рауса строится по определению (Бесекерский, Попов «Теория систем
автоматического регулирования», гл. 6; Гантмахер «Теория матриц», гл. XV):
строка i = (r_{i-1,0} r_{i-2,j+1} - r_{i-2,0} r_{i-1,j+1}) / r_{i-1,0}.

Особые случаи решаются точно:
- нулевые корни выносятся заранее (s^k), они лежат на мнимой оси;
- корни, симметричные относительно нуля (s и −s), выносятся заранее
  точным множителем g = НОД(p(s), p(−s)); правых среди них ровно
  (deg g − n_imag(g))/2;
- в таблице p/g нуль в первом столбце при ненулевой строке — метод ε:
  элементы таблицы — рациональные функции от ε, знак берётся при ε -> +0
  (по младшему ненулевому коэффициенту). Без корней ±s это законно.

Число правых корней — число перемен знака в первом столбце таблицы p/g
плюс правые корни g.
Число корней на мнимой оси считается отдельно и точно: s = jw — корень
p(s) = E(s^2) + s O(s^2) тогда и только тогда, когда v = s^2 = -w^2 —
общий корень E и O; число вещественных отрицательных корней НОД(E, O)
даёт последовательность Штурма.
"""
from __future__ import annotations

from fractions import Fraction
from math import gcd as _gcd_int

from mpmath import mp, mpf

from . import poly as P
from .common import to_frac, frac_to_mp, GUARD, EXTRA


# ------------------------------------------ рациональные функции от ε

class EpsFrac:
    """num(ε)/den(ε), многочлены по возрастанию степеней ε, дроби."""

    __slots__ = ("num", "den")

    def __init__(self, num, den=None):
        self.num = _ctrim(num)
        self.den = _ctrim(den if den is not None else [Fraction(1)])
        self._reduce()

    @staticmethod
    def const(c):
        return EpsFrac([Fraction(c)])

    @staticmethod
    def eps():
        return EpsFrac([Fraction(0), Fraction(1)])

    def _reduce(self):
        if _czero(self.num):
            self.num, self.den = [Fraction(0)], [Fraction(1)]
            return
        # сократить общий множитель ε^k и НОД
        while self.num[0] == 0 and self.den[0] == 0:
            self.num, self.den = self.num[1:], self.den[1:]
        g = P.gcd(list(reversed(self.num)), list(reversed(self.den)))
        if P.deg(g) > 0:
            self.num = list(reversed(P.exact_div(list(reversed(self.num)), g)))
            self.den = list(reversed(P.exact_div(list(reversed(self.den)), g)))
        lc = self.den[-1]
        self.num = [c / lc for c in self.num]
        self.den = [c / lc for c in self.den]

    def is_zero(self):
        return _czero(self.num)

    def is_const(self):
        return len(self.num) == 1 and len(self.den) == 1

    def value(self):
        return self.num[0] / self.den[0]

    def sign0(self):
        """Знак при ε -> +0."""
        if self.is_zero():
            return 0
        a = next(c for c in self.num if c != 0)
        b = next(c for c in self.den if c != 0)
        return 1 if (a > 0) == (b > 0) else -1

    def __mul__(self, o):
        return EpsFrac(_cmul(self.num, o.num), _cmul(self.den, o.den))

    def __sub__(self, o):
        return EpsFrac(_cadd(_cmul(self.num, o.den), [-c for c in _cmul(o.num, self.den)]),
                       _cmul(self.den, o.den))

    def __truediv__(self, o):
        return EpsFrac(_cmul(self.num, o.den), _cmul(self.den, o.num))

    def to_str(self):
        """Запись вида '(a0 + a1·ε + …)/(b0 + …)' (дроби)."""
        def part(cs):
            out = []
            for k, c in enumerate(cs):
                if c == 0:
                    continue
                t = str(c) if k == 0 else (f"{c}·ε" if k == 1 else f"{c}·ε^{k}")
                out.append(t)
            return " + ".join(out).replace("+ -", "− ") or "0"
        if self.is_const():
            return str(self.value())
        return f"({part(self.num)})/({part(self.den)})"

    def __repr__(self):
        if self.is_const():
            return str(self.value())
        return f"({self.num})/({self.den}) [eps]"


def _ctrim(a):
    a = [Fraction(x) for x in a]
    while len(a) > 1 and a[-1] == 0:
        a.pop()
    return a or [Fraction(0)]


def _czero(a):
    return all(x == 0 for x in a)


def _cmul(a, b):
    r = [Fraction(0)] * (len(a) + len(b) - 1)
    for i, x in enumerate(a):
        if x:
            for j, y in enumerate(b):
                r[i + j] += x * y
    return _ctrim(r)


def _cadd(a, b):
    n = max(len(a), len(b))
    a = a + [Fraction(0)] * (n - len(a))
    b = b + [Fraction(0)] * (n - len(b))
    return _ctrim([x + y for x, y in zip(a, b)])


# ---------------------------------------------------- таблица Рауса

def _table(p):
    """Таблица Рауса многочлена p (дроби, p[0] > 0, p(0) ≠ 0).

    Нуль в первом столбце при ненулевой строке — метод ε; нулевая строка —
    производная вспомогательного многочлена. Возвращает (rows, signs,
    eps_used, aux_rows, changes).
    """
    n = len(p) - 1
    if n == 0:
        return [[p[0]]], [1], False, [], 0
    eps_used = False
    aux_rows = []
    w = (n // 2) + 1
    r0 = [EpsFrac.const(p[k]) for k in range(0, n + 1, 2)]
    r1 = [EpsFrac.const(p[k]) for k in range(1, n + 1, 2)]
    r0 += [EpsFrac.const(0)] * (w - len(r0))
    r1 += [EpsFrac.const(0)] * (w - len(r1))
    tab = [r0, r1]
    order = [n, n - 1]
    while order[-1] > 0:
        a, b = tab[-2], tab[-1]
        if all(x.is_zero() for x in b):
            # нулевая строка: производная вспомогательного многочлена
            d = order[-2]
            newrow = []
            for k, x in enumerate(a):
                pw = d - 2 * k
                newrow.append(x * EpsFrac.const(pw) if pw > 0 else EpsFrac.const(0))
            tab[-1] = newrow[:w] + [EpsFrac.const(0)] * (w - len(newrow))
            aux_rows.append(len(tab) - 1)
            b = tab[-1]
        if b[0].is_zero():
            eps_used = True
            b = [EpsFrac.eps()] + b[1:]
            tab[-1] = b
        c = []
        for j in range(w - 1):
            c.append((b[0] * a[j + 1] - a[0] * b[j + 1]) / b[0])
        c.append(EpsFrac.const(0))
        tab.append(c)
        order.append(order[-1] - 1)
    rows = [[x.value() if x.is_const() else x for x in row] for row in tab]
    signs = [row[0].sign0() for row in tab]
    changes = sum(1 for i in range(1, len(signs)) if signs[i] != signs[i - 1]
                  and signs[i] != 0 and signs[i - 1] != 0)
    return rows, signs, eps_used, aux_rows, changes


def routh_table(p, params=None):
    """Таблица Рауса точного многочлена p (по убыванию степеней).

    Метод ε законен, только если у многочлена нет корней, симметричных
    относительно нуля (s и −s, в том числе пар ±jω на мнимой оси).
    Иначе нуль в первом столбце может появиться раньше нулевой строки,
    и знаки при ε -> +0 дают ложные перемены. Поэтому сначала точно
    выделяется g(s) = НОД(p(s), p(−s)) — все такие корни (с кратностями),
    см. roots.symmetric_split. Таблица строится для p/g: там пар нет, и
    метод ε законен. Корни g считаются отдельно: на мнимой оси — Штурмом
    (imag_axis_count), а остальные корни g разбиты на пары ±s, поэтому
    правых среди них ровно (deg g − n_imag(g))/2.

    Возвращает словарь:
      rows — строки таблицы для p/g (дроби; при методе ε — f(ε));
      first_column_signs — знаки первого столбца (при ε -> +0);
      n_right — число корней с Re > 0 (с кратностью);
      n_imag — число корней на мнимой оси (с кратностью, включая нулевые);
      n_left — остальные;
      zero_roots — кратность корня s = 0;
      sym_factor — g(s), симметричная часть (по убыванию, [1] — нет);
      reduced — p/g, для которого построена таблица;
      eps_used, aux_rows — использовались ли метод ε и вспомогательные строки
        (в таблице p/g нулевых строк нет: aux_rows всегда пуст);
      classic — таблица самого p по школьным правилам (ε и нулевая строка):
        для сравнения с программами, которые её показывают. Число перемен
        знака в ней (classic_changes) верно не всегда — см. выше.
    """
    p = P.frac(p, params)
    n_total = P.deg(p)
    if n_total < 0:
        raise ValueError("нулевой многочлен")
    if p[0] < 0:
        p = P.neg(p)
    zero_roots = 0
    while len(p) > 1 and p[-1] == 0:
        p = p[:-1]
        zero_roots += 1
    g = P.gcd(p, P.reflect(p))
    red = P.exact_div(p, g)
    if red[0] < 0:
        red = P.neg(red)
    rows, signs, eps_used, aux_rows, changes = _table(red)
    n_imag_g = imag_axis_count(g) if P.deg(g) > 0 else 0
    right_g = (P.deg(g) - n_imag_g) // 2 if P.deg(g) > 0 else 0
    n_right = changes + right_g
    n_imag = n_imag_g + zero_roots
    out = {
        "degree": n_total,
        "rows": rows,
        "first_column_signs": signs,
        "n_right": n_right,
        "n_imag": n_imag,
        "n_left": n_total - n_right - n_imag,
        "zero_roots": zero_roots,
        "sym_factor": g,
        "reduced": red,
        "eps_used": eps_used,
        "aux_rows": aux_rows,
    }
    if P.deg(g) > 0:
        c_rows, c_signs, c_eps, c_aux, c_changes = _table(p)
        out["classic"] = {"rows": c_rows, "first_column_signs": c_signs,
                          "eps_used": c_eps, "aux_rows": c_aux,
                          "classic_changes": c_changes}
    return out


def imag_axis_count(p):
    """Число ненулевых корней p на мнимой оси (с кратностью), точно."""
    p = P.frac(p)
    total = 0
    # кратности: разложение без квадратов, на каждом множителе — Штурм
    factors, _ = P.squarefree(p)
    for f, k in factors:
        e, o = P.even_odd(f)
        g = P.gcd(e, o) if not P.is_zero(o) else P.monic(e)
        if P.deg(g) <= 0:
            continue
        # корни g(v) при v < 0 дают пары s = ±j sqrt(-v); v = 0 — корень s = 0
        cnt = P.sturm_count(g, None, Fraction(0))
        if P.evalp(g, Fraction(0)) == 0:
            cnt -= 1  # корень v = 0 входит в (None, 0]; это s = 0, не считаем
        total += 2 * cnt * k
    return total


def is_stable(p, params=None) -> bool:
    t = routh_table(p, params)
    return t["n_right"] == 0 and t["n_imag"] == 0


# --------------------------------------------------- определители Гурвица

def det_frac(M):
    """Определитель квадратной матрицы дробей (метод Гаусса, точно)."""
    n = len(M)
    A = [list(map(Fraction, row)) for row in M]
    det = Fraction(1)
    for c in range(n):
        piv = next((r for r in range(c, n) if A[r][c] != 0), None)
        if piv is None:
            return Fraction(0)
        if piv != c:
            A[c], A[piv] = A[piv], A[c]
            det = -det
        det *= A[c][c]
        for r in range(c + 1, n):
            if A[r][c] != 0:
                f = A[r][c] / A[c][c]
                for k in range(c, n):
                    A[r][k] -= f * A[c][k]
    return det


def hurwitz_matrix(p):
    """Матрица Гурвица: H[i][j] = a_{2j-i+1} (с нуля), a_k — коэфф. при s^(n-k)."""
    p = P.frac(p)
    if p[0] < 0:
        p = P.neg(p)
    n = len(p) - 1
    H = [[Fraction(0)] * n for _ in range(n)]
    for i in range(n):
        for j in range(n):
            k = 2 * j - i + 1
            if 0 <= k <= n:
                H[i][j] = p[k]
    return H


def hurwitz(p, params=None):
    """Определители Гурвица Δ_1 ... Δ_n (точно)."""
    p = P.frac(p, params)
    if p[0] < 0:
        p = P.neg(p)
    H = hurwitz_matrix(p)
    n = len(H)
    return [det_frac([row[:k] for row in H[:k]]) for k in range(1, n + 1)]


# ------------------------------------------- критический коэффициент

def critical_gain(D_of, k_from=Fraction(0), max_deg=8, dps=50):
    """Границы устойчивости по параметру K: D(K) — многочлен от s.

    D_of(K) -> коэффициенты (дроби) при данном K (K — дробь). Степень по K
    каждого коэффициента не больше max_deg.

    Метод: старший коэффициент a_0(K), свободный a_n(K) и Δ_{n-1}(K) —
    многочлены от K; они получаются точной интерполяцией по рациональным
    узлам. Граница устойчивости — вещественный корень одного из них.
    Между соседними кандидатами устойчивость проверяется таблицей Рауса
    в рациональной точке. Kкр — первая граница больше k_from, на которой
    устойчивость теряется.

    Возвращает словарь: k_cr (дробь, если граница рациональна, иначе mpf),
    err, omega_cr (частоты корней на мнимой оси при Kкр), intervals
    (устойчивые промежутки), candidates, hurwitz_poly.
    """
    with mp.workdps(dps + GUARD + EXTRA):
        return _critical_gain(D_of, k_from, max_deg, dps)


def _critical_gain(D_of, k_from, max_deg, dps):
    from . import roots as R
    ks = [Fraction(i) for i in range(max_deg + 2)]
    n = max(len(P.frac(D_of(k))) for k in ks) - 1

    def aligned(k):
        d = P.frac(D_of(k))
        return [Fraction(0)] * (n + 1 - len(d)) + d

    def interp(fun, degree):
        xs = [Fraction(i) for i in range(degree + 1)]
        return P.interpolate(xs, [fun(x) for x in xs])

    coef_polys = [P.interpolate(ks, [aligned(k)[i] for k in ks]) for i in range(n + 1)]
    dK = max(max(P.deg(c) for c in coef_polys), 1)

    def hur(k):
        d = aligned(k)
        m = n - 1
        if m < 1:
            return Fraction(1)
        H = [[Fraction(0)] * m for _ in range(m)]
        for i in range(m):
            for j in range(m):
                idx = 2 * j - i + 1
                if 0 <= idx <= n:
                    H[i][j] = d[idx]
        return det_frac(H)

    polys = [coef_polys[0], coef_polys[n], interp(hur, max(1, (n - 1) * dK))]
    # все границы — вещественные корни произведения трёх многочленов;
    # они изолируются точно, по Штурму, без численных корней, поэтому
    # близкие границы не сливаются и не теряются
    prod_k = [Fraction(1)]
    for pk in polys:
        if P.deg(pk) > 0:
            prod_k = P.mul(prod_k, pk)
    S = P.squarefree_part(prod_k)
    Sm = P.to_mp(S)
    dS = P.deriv(Sm)
    uniq = []  # (значение, погрешность, lo, hi)
    for lo, hi in P.isolate_real_roots(S) if P.deg(S) > 0 else []:
        if lo == hi:
            uniq.append((frac_to_mp(lo), mpf(0), lo, hi))
            continue
        x = bracket_root_poly(Sm, frac_to_mp(lo), frac_to_mp(hi))
        rnd = 2 * len(Sm) * mp.eps * P.evalp([abs(c) for c in Sm], abs(x))
        e = 2 * (abs(P.evalp(Sm, x)) + rnd) / abs(P.evalp(dS, x)) \
            + mpf(10) ** (-(mp.dps - 5)) * max(mpf(1), abs(x))
        uniq.append((x, e, lo, hi))
    exact = []
    for pk in polys:
        if P.deg(pk) <= 0:
            continue
        facs, _ = P.squarefree(pk)
        for f, _k in facs:
            if P.deg(f) == 1:
                exact.append(-f[1] / f[0])
    pts = [c[0] for c in uniq]

    tests = []
    for i in range(len(uniq) + 1):
        lo = uniq[i - 1] if i > 0 else None
        hi = uniq[i] if i < len(uniq) else None
        if lo is None and hi is None:
            x = Fraction(0)
        elif lo is None:
            x = hi[2] - 1
        elif hi is None:
            x = lo[3] + 1
        else:
            # интервалы не пересекаются, концы невырожденных — не корни:
            # середина между ними лежит строго между соседними корнями
            x = (lo[3] + hi[2]) / 2
        st = aligned(x)[0] != 0 and is_stable(aligned(x))
        tests.append((lo[0] if lo else None, hi[0] if hi else None, x, st))
    intervals = [(lo, hi) for lo, hi, x, st in tests if st]
    kf = frac_to_mp(Fraction(k_from))
    k_cr, err, k_iv = None, None, None
    for i, (lo, hi, x, st) in enumerate(tests):
        if st and hi is not None and (lo is None or lo <= kf) and hi > kf:
            k_cr = hi
            err = uniq[i][1]
            k_iv = (uniq[i][2], uniq[i][3])
            break
    k_exact = None
    if k_cr is not None:
        if k_iv[0] == k_iv[1]:
            k_exact = k_iv[0]
        # рациональный корень: из линейного множителя или подбором дроби.
        # Знаменатель рационального корня делит старший коэффициент cn
        # целочисленного S, поэтому корень, найденный с точностью лучше
        # 1/(2 cn²), восстанавливается дробью однозначно; проверка — S(e) = 0
        # точно, а изолирующий интервал содержит ровно один корень
        den_l = 1
        for c in S:
            den_l = den_l * c.denominator // _gcd_int(den_l, c.denominator)
        cn = abs(S[0] * den_l)
        guess = []
        if k_iv[0] != k_iv[1]:
            digits = mp.dps + 2 * len(str(cn.numerator)) + 20
            with mp.workdps(max(mp.dps, digits)):
                xr = bracket_root_poly(P.to_mp(S), frac_to_mp(k_iv[0]), frac_to_mp(k_iv[1]))
                guess = [Fraction(mp.nstr(xr, mp.dps - 3)).limit_denominator(int(cn))]
        for e in exact + guess:
            if k_exact is None and k_iv[0] < e < k_iv[1] and P.evalp(S, e) == 0:
                k_exact = e
    omega = None
    if k_exact is not None:
        omega = imag_roots_exact(aligned(k_exact), dps)
    elif k_cr is not None:
        pm = [P.evalp(P.to_mp(c), k_cr) for c in coef_polys]
        rs = R.roots(pm, dps)
        tol = mpf(10) ** (-(dps // 2))
        omega = sorted(abs(d["z"].imag) for d in rs
                       if abs(d["z"].real) < tol and d["z"].imag > 0)
    return {
        "k_cr": k_exact if k_exact is not None else k_cr,
        "k_cr_mp": k_cr,
        "err": mpf(0) if k_exact is not None else err,
        "omega_cr": omega,
        "intervals": intervals,
        "candidates": pts,
        "hurwitz_poly": polys[2],
    }


def bracket_root_poly(pm, lo, hi):
    """Простой корень многочлена (mp) на [lo, hi] со сменой знака."""
    from .step import bracket_root
    return bracket_root(lambda x: P.evalp(pm, x), lo, hi)


def _rational_between(lo, hi):
    """Простая дробь строго между lo и hi (mpf)."""
    mid = (lo + hi) / 2
    den = 1
    while True:
        x = Fraction(int(mp.nint(mid * den)), den)
        xm = frac_to_mp(x)
        if lo < xm < hi:
            return x
        den *= 10


def imag_roots_exact(p, dps=50):
    with mp.workdps(dps + GUARD + EXTRA):
        return _imag_roots_exact(p, dps)


def _imag_roots_exact(p, dps):
    """Положительные частоты w, при которых p(jw) = 0 (точный p).

    НОД(E, O) от v = s^2; корни v < 0 дают w = sqrt(-v).
    """
    from . import roots as R
    p = P.frac(p)
    while len(p) > 1 and p[-1] == 0:
        p = p[:-1]
    e, o = P.even_odd(p)
    g = P.gcd(e, o) if not P.is_zero(o) else P.monic(e)
    if P.deg(g) <= 0:
        return []
    out = []
    for d in R.roots(g, dps):
        v = d["z"]
        if v.imag == 0 and v.real < 0:
            out.append(mp.sqrt(-v.real))
    return sorted(out)
