"""Аналитические случаи: 1/(p+1), колебательное звено, (p+1)^n и др."""
from __future__ import annotations

import random
from fractions import Fraction as F

import pytest
from mpmath import mp, mpf, mpc

from oracle import poly as P, roots as Rt, routh as Ro, freq as Fq, step as St
from oracle import integral as In, nonlinear as NL, lti
from oracle.scheme import Scheme, Link

DPS = 50
TOL = mpf(10) ** -45


@pytest.fixture(autouse=True)
def _prec():
    with mp.workdps(DPS + 20):
        yield


# --------------------------------------------------------------- poly

def test_poly_basic():
    a = P.frac([1, 2, 3])
    b = P.frac([1, -1])
    assert P.mul(a, b) == P.frac([1, 1, 1, -3])
    q, r = P.divmod_(P.mul(a, b), b)
    assert q == a and P.is_zero(r)
    assert P.gcd(P.mul(a, b), P.mul(b, b)) == b
    assert P.taylor_shift(P.frac([1, 0, 0]), F(2)) == [4, 4, 1]


def test_squarefree():
    p = P.mul(P.power(P.frac([1, 1]), 3), P.mul(P.frac([1, 2]), P.power(P.frac([1, 0, 1]), 2)))
    fac, lead = P.squarefree(p)
    got = {k: f for f, k in fac}
    assert got[1] == P.frac([1, 2])
    assert got[2] == P.frac([1, 0, 1])
    assert got[3] == P.frac([1, 1])


def test_mag2_and_cross():
    p = P.frac([2, 3, 5])  # 2s²+3s+5
    w = mpf("0.7")
    v = P.evalp(P.to_mp(p), mpc(0, w))
    assert abs(P.evalp(P.to_mp(P.mag2_u(p)), w * w) - abs(v) ** 2) < TOL
    a, b = P.frac([1, 4, 1]), P.frac([3, 1, 2, 7])
    va, vb = P.evalp(P.to_mp(a), mpc(0, w)), P.evalp(P.to_mp(b), mpc(0, -w))
    assert abs(w * P.evalp(P.to_mp(P.cross_im_u(a, b)), w * w) - (va * vb).imag) < TOL
    assert abs(P.evalp(P.to_mp(P.cross_re_u(a, b)), w * w) - (va * vb).real) < TOL


# ---------------------------------------------------------------- roots

@pytest.mark.parametrize("n", range(1, 9))
def test_roots_multiple(n):
    """(p+1)^n: один корень −1 кратности n, погрешность на уровне 10^-50."""
    rs = Rt.roots(P.power(P.frac([1, 1]), n), DPS)
    assert len(rs) == 1 and rs[0]["mult"] == n
    assert abs(rs[0]["z"] + 1) < TOL
    assert rs[0]["err"] < mpf(10) ** -49


def test_roots_numeric_cluster():
    """Приближённые (mpf) коэффициенты (p+1)^3: кратность неизвестна, круги
    включения сливаются в компоненту, погрешность — её диаметр (~eps^(1/3))."""
    rs = Rt.roots([mpf(1), mpf(3), mpf(3), mpf(1)], 30)
    assert len(rs) == 3
    for d in rs:
        assert not d["isolated"]
        assert abs(d["z"] + 1) <= d["err"]
        assert d["err"] < mpf(10) ** -12
    # возмущение 1e-40 при рабочей точности 45+ знаков: корни −1 + 10^(−40/3)·e^{jφ}
    # различимы, круги изолированы
    rs = Rt.roots([mpf(1), mpf(3), mpf(3), mpf(1) + mpf(10) ** -40], 30)
    for d in rs:
        assert abs(abs(d["z"] + 1) - mpf(10) ** (-mpf(40) / 3)) < mpf(10) ** -25


def test_roots_vs_companion():
    random.seed(5)
    for _ in range(10):
        p = [F(random.randint(1, 9), random.randint(1, 5)) for _ in range(7)]
        rs = Rt.expand(Rt.roots(p, DPS))
        ev = Rt.companion_eig(p)
        for z in rs:
            assert min(abs(z - e) for e in ev) < mpf(10) ** -40
            assert abs(P.evalp(P.to_mp(p), z)) < mpf(10) ** -40


def test_roots_oscillatory():
    T, xi = F("1.2"), F("0.35")
    rs = Rt.roots([T * T, 2 * xi * T, 1], DPS)
    eta, mu = Rt.stability_indices(rs)
    assert abs(eta - mp.mpf(7) / 24) < TOL
    assert abs(mu - mp.sqrt(1 - mpf(49) / 400) / (mpf(35) / 100)) < TOL


# ---------------------------------------------------------------- Раус

def _count_numeric(p):
    zs = Rt.expand(Rt.roots(p, 30))
    tol = mpf(10) ** -25
    right = sum(1 for z in zs if z.real > tol)
    imag = sum(1 for z in zs if abs(z.real) <= tol)
    return right, imag


@pytest.mark.parametrize("p", [
    [1, 2, 3, 4, 5], [1, 0, 2, 0, 1], [1, 1, 2, 2, 1], [1, 0, 0, 1], [1, 2, 1, 2],
    [1, 3, 3, 1, 0, 0], [1, 1, 1, 1, 1, 1], [1, 2, 2, 4, 1, 2], [2, 1, -3, 4],
    [1, 0, -1], [1, 4, 6, 4, 1], [1, 0, 3, 0, 3, 0, 1],
])
def test_routh_counts(p):
    t = Ro.routh_table(p)
    r, i = _count_numeric(P.frac(p))
    assert (t["n_right"], t["n_imag"]) == (r, i), t


def test_routh_random():
    """Многочлены из известных множителей: ожидание — по множителям, а не
    по корням оракула. Множители (s² + a) и (s⁴ + a²) дают корни на оси и
    пары ±s — случай, на котором метод ε без выделения НОД(p(s), p(−s))
    ошибался (R-1.5-1)."""
    rng = random.Random(11)
    kinds = [
        (lambda a, b: [1, a], (0, 0)), (lambda a, b: [1, -a], (1, 0)),
        (lambda a, b: [1, 0, a], (0, 2)), (lambda a, b: [1, 0, -a], (1, 0)),
        (lambda a, b: [1, b, a], (0, 0)), (lambda a, b: [1, -b, a], (2, 0)),
        (lambda a, b: [1, 0, 0, 0, a * a], (2, 0)), (lambda a, b: [1, 0], (0, 1)),
    ]
    for _ in range(80):
        p, R_, I_ = [F(1)], 0, 0
        for _ in range(rng.randint(1, 4)):
            mk, (r, i) = rng.choice(kinds)
            p = P.mul(p, P.frac(mk(F(rng.randint(1, 5)), F(rng.randint(1, 5)))))
            R_ += r
            I_ += i
        t = Ro.routh_table(p)
        assert (t["n_right"], t["n_imag"]) == (R_, I_), P.fmt(p)


def test_hurwitz_cubic():
    p = P.frac([2, 3, 5, 7])
    d = Ro.hurwitz(p)
    assert d[0] == 3 and d[1] == 3 * 5 - 2 * 7 and d[2] == 7 * d[1]


def test_critical_gain_cube():
    """(p+1)^3 + K: Kкр = 8, ω = √3."""
    r = Ro.critical_gain(lambda k: P.add(P.power(P.frac([1, 1]), 3), [k]))
    assert r["k_cr"] == 8
    assert abs(r["omega_cr"][0] - mp.sqrt(3)) < TOL


# ------------------------------------------------------------- частотные

def test_freq_first_order():
    W = Fq.RationalDelay([1], [1, 1])
    r = Fq.point(W, 1, DPS)
    assert abs(r["A"] - 1 / mp.sqrt(2)) < TOL
    assert abs(r["phi_deg"] + 45) < TOL
    assert r["err"]["A"] < mpf(10) ** -49


@pytest.mark.parametrize("n", [1, 2, 3, 4, 6])
def test_freq_unwrapped_phase(n):
    """(p+1)^-n: φ = −n·arctg ω, за пределами −180° без скачков."""
    W = Fq.RationalDelay([1], P.power(P.frac([1, 1]), n))
    for w in ["0.1", "1", "3", "10", "100"]:
        r = Fq.point(W, F(w), DPS)
        assert abs(r["phi_deg"] + n * mp.atan(mpf(w)) * 180 / mp.pi) < mpf(10) ** -40


def test_freq_special_phases():
    # интегратор, неминимально-фазовое звено, запаздывание, отрицательный коэффициент
    w = mpf(2)
    assert abs(Fq.point(Fq.RationalDelay([1], [1, 0]), 2, DPS)["phi_deg"] + 90) < TOL
    r = Fq.point(Fq.RationalDelay([-1, 1], [1, 1]), 2, DPS)
    assert abs(r["phi_deg"] + 2 * mp.atan(w) * 180 / mp.pi) < mpf(10) ** -40
    r = Fq.point(Fq.RationalDelay([1], [1, 1], F(3)), 2, DPS)
    assert abs(r["phi_deg"] + (mp.atan(w) + 6) * 180 / mp.pi) < mpf(10) ** -40
    r = Fq.point(Fq.RationalDelay([-1], [1, 1]), 2, DPS)
    assert abs(r["phi_deg"] + 180 + mp.atan(w) * 180 / mp.pi) < mpf(10) ** -40


def test_margins_integrator_lag():
    """W = K/(p(p+1)^2): ω₁₈₀ = 1, запас по модулю 2/K."""
    K = F(1, 2)
    W = Fq.RationalDelay([K], P.mul(P.frac([1, 0]), P.power(P.frac([1, 1]), 2)))
    m = Fq.margins(W, DPS)
    assert abs(m["phase_crossover"][0]["omega"] - 1) < TOL
    assert abs(m["gain_margin"] - 4) < TOL
    wc = m["crossover"][0]["omega"]
    assert abs(abs(W.value(wc)) - 1) < TOL


def test_peak_oscillatory():
    for xs in ["0.1", "0.3", "0.5", "0.7"]:
        xi = mpf(xs)
        W = Fq.RationalDelay([1], [F(4), 4 * F(xs), 1])  # T = 2
        r = Fq.peak(W, DPS)
        assert abs(r["M"] - 1 / (2 * xi * mp.sqrt(1 - xi ** 2))) < mpf(10) ** -40
        assert abs(r["omega_r"] - mp.sqrt(1 - 2 * xi ** 2) / 2) < mpf(10) ** -40


def test_phase_crossover_delay():
    """e^{−p}/(p+1): ω₁₈₀ — корень ω + arctg ω = π."""
    W = Fq.RationalDelay([1], [1, 1], F(1))
    m = Fq.margins(W, DPS)
    w = m["phase_crossover"][0]["omega"]
    exact = mp.findroot(lambda x: x + mp.atan(x) - mp.pi, 2)
    assert abs(w - exact) < mpf(10) ** -40


# ----------------------------------------------------------------- шаг

def test_step_first_order():
    r = St.indicators([1], [1, 1], "0.05", DPS)
    assert abs(r["y_inf"] - 1) < TOL
    assert abs(r["t_r"] - mp.log(20)) < mpf(10) ** -40
    assert abs(r["sigma"]) < mpf(10) ** -40
    c = St.curve([1], [1, 1], ["0.5", "2"], DPS)
    assert abs(c[0]["h"] - (1 - mp.exp(-0.5))) < TOL
    assert abs(c[1]["w"] - mp.exp(-2)) < TOL


@pytest.mark.parametrize("n", [1, 2, 3, 5, 8])
def test_step_multiple_pole(n):
    """(p+1)^-n: h(t) = 1 − e^{−t} sum_{k<n} t^k/k!."""
    den = P.power(P.frac([1, 1]), n)
    sr = St.StepResponse([1], den)
    for t in ["0.3", "1", "4.5", "12"]:
        tt = mpf(t)
        exact = 1 - mp.exp(-tt) * sum(tt ** k / mp.factorial(k) for k in range(n))
        assert abs(sr(tt) - exact) < mpf(10) ** -45
        assert abs(sr(tt) - lti.expm_response([1], P.mul(den, [1, 0]), tt)) < mpf(10) ** -40


def test_step_oscillatory():
    for xs in ["0.2", "0.5", "0.7"]:
        xi = mpf(xs)
        r = St.indicators([1], [1, 2 * F(xs), 1], "0.05", DPS)
        assert abs(r["sigma"] - 100 * mp.exp(-mp.pi * xi / mp.sqrt(1 - xi ** 2))) < mpf(10) ** -40
        assert abs(r["t_max"] - mp.pi / mp.sqrt(1 - xi ** 2)) < mpf(10) ** -40


def test_modal_vs_expm():
    random.seed(3)
    for _ in range(5):
        den = P.mul(P.power(P.frac([1, F(random.randint(1, 4), 2)]), 2),
                    P.frac([1, F(random.randint(1, 3)), F(random.randint(2, 6))]))
        num = P.frac([random.randint(-3, 3), random.randint(-3, 3), 1])
        m = lti.Modal(num, den)
        for t in ["0.2", "1.7", "6"]:
            assert abs(m.eval(t) - lti.expm_response(num, den, mpf(t))) < mpf(10) ** -40


# ------------------------------------------------------------ интегралы

def test_integral_first_order():
    r = In.integrals([1], [1, 1], dps=DPS)
    assert r["I2_exact"] == F(1, 2)
    assert abs(r["I1"] - 1) < mpf(10) ** -45


def test_integral_oscillatory():
    """1/(T²p²+2ξTp+1): I₂ = T(1+4ξ²)/(4ξ); I₁ — через квадратуру |ε|."""
    T, xi = F(2), F("0.3")
    r = In.integrals([1], [T * T, 2 * xi * T, 1], dps=30)
    assert r["I2_exact"] == T * (1 + 4 * xi * xi) / (4 * xi)
    # независимая квадратура |ε| по аналитической формуле
    Tm, x = mpf(2), mpf("0.3")
    wd = mp.sqrt(1 - x ** 2) / Tm
    eps = lambda t: -mp.exp(-x * t / Tm) * (mp.cos(wd * t) + x / mp.sqrt(1 - x ** 2) * mp.sin(wd * t))
    # нули ε: tan(wd t) = −√(1−ξ²)/ξ
    z0 = (mp.pi - mp.atan(mp.sqrt(1 - x ** 2) / x)) / wd
    pts = [mpf(0)] + [z0 + k * mp.pi / wd for k in range(400)]
    I1 = sum(abs(mp.quad(eps, [a, b])) for a, b in zip(pts[:-1], pts[1:]))
    assert abs(r["I1"] - I1) < mpf(10) ** -25


def test_integral_finite_window():
    T = mpf(3)
    r = In.integrals([1], [1, 1], T=T, dps=DPS)
    assert abs(r["I1"] - (1 - mp.exp(-3))) < TOL
    assert abs(r["I2"] - (1 - mp.exp(-6)) / 2) < TOL


# ------------------------------------------------------------- схема

def test_scheme_phi_formula():
    """Φ = RW/(1 + RG + RWH), E = (1 + RG)/(1 + RG + RWH) при случайных звеньях."""
    random.seed(7)
    for _ in range(10):
        L = lambda: Link(P.frac([random.randint(1, 4), random.randint(0, 3)]),
                         P.frac([random.randint(1, 3), random.randint(1, 5), random.randint(1, 4)]), F(0))
        W, R, H, G = L(), L(), L(), L()
        sch = Scheme(W, R, H, G)
        s = mpc("0.3", "1.7")
        w, r, h, g = (x.value(s) for x in (W, R, H, G))
        phi = r * w / (1 + r * g + r * w * h)
        e = (1 + r * g) / (1 + r * g + r * w * h)
        assert abs(sch.phi().value(s) - phi) < mpf(10) ** -45
        assert abs(sch.err().value(s) - e) < mpf(10) ** -45
        assert abs(sch.open_h().value(s) - h * r * w / (1 + r * g)) < mpf(10) ** -45
        assert abs(sch.open_x().value(s) - r * (h * w + g)) < mpf(10) ** -45
        # 1 + Wраз = D/знаменатель
        D = P.evalp(P.to_mp(sch.D()), s)
        dx = P.evalp(P.to_mp(sch.open_x().den[0][0]), s)
        assert abs((1 + sch.open_x().value(s)) - D / dx) < mpf(10) ** -40


# ------------------------------------------------------------- нелинейные

def _fourier_by_state_machine(relay, a):
    """Независимо от формулы: x = a sin ψ подаётся на автомат реле (два
    периода), углы переключений уточняются делением отрезка, первая
    гармоника второго периода берётся интегрированием по участкам."""
    b, con, coff = (mpf(x.numerator) / x.denominator for x in (relay.b, relay.c_on, relay.c_off))
    x = lambda p: a * mp.sin(p)

    def nxt(state, xv):
        if state == 0:
            return 1 if xv > con else (-1 if xv < -con else 0)
        if state == 1 and xv < coff:
            return -1 if (relay.two_position or xv < -con) else 0
        if state == -1 and xv > -coff:
            return 1 if (relay.two_position or xv > con) else 0
        return state

    N = 4000
    state = -1 if relay.two_position else 0
    pts = [(-mp.pi / 2, state)]
    grid = [-mp.pi / 2 + 4 * mp.pi * k / N for k in range(N + 1)]
    for p0, p1 in zip(grid[:-1], grid[1:]):
        ns = nxt(state, x(p1))
        if ns != state:
            f = lambda p: (nxt(state, x(p)) != state) - mpf("0.5")
            lo, hi = p0, p1
            for _ in range(200):
                mid = (lo + hi) / 2
                if f(mid) > 0:
                    hi = mid
                else:
                    lo = mid
            pts.append((hi, ns))
            state = ns
    start, end = -mp.pi / 2 + 2 * mp.pi, -mp.pi / 2 + 4 * mp.pi
    b1 = a1 = mpf(0)
    seg = [(p, s) for p, s in pts]
    for k, (p, st) in enumerate(seg):
        q = seg[k + 1][0] if k + 1 < len(seg) else end
        lo, hi = max(p, start), min(q, end)
        if hi > lo and st != 0:
            b1 += st * b * (mp.cos(lo) - mp.cos(hi)) / mp.pi
            a1 += st * b * (mp.sin(hi) - mp.sin(lo)) / mp.pi
    return mpc(b1, a1) / a


@pytest.mark.parametrize("relay", [NL.Relay(2, 0, 0), NL.Relay(F("2.1"), F("1.8"), F("1.8")),
                                   NL.Relay(1, F("0.5"), F("-0.5")), NL.Relay(F(3), F("1.2"), F("0.7"))])
def test_describing_vs_fourier(relay):
    for a in ["2.5", "4", "7"]:
        aa = mpf(a)
        assert abs(relay.N(aa) - _fourier_by_state_machine(relay, aa)) < mpf(10) ** -40


def test_describing_special():
    a = mpf(3)
    assert abs(NL.Relay(2, 0, 0).N(a) - 8 / (mp.pi * a)) < TOL
    r = NL.Relay(F("2.1"), F("1.8"), F("1.8"))
    assert abs(r.N(a) - 4 * mpf("2.1") / (mp.pi * a) * mp.sqrt(1 - mpf("1.8") ** 2 / a ** 2)) < TOL
    h = NL.Relay(1, F("0.5"), F("-0.5"))
    assert abs(h.N(a) - mpc(4 / (mp.pi * a) * mp.sqrt(1 - mpf("0.25") / a ** 2),
                            -4 * mpf("0.5") / (mp.pi * a ** 2))) < TOL


def test_harmonic_ideal_relay():
    """Идеальное реле и K/(p(Tp+1)²): ω = 1/T, a = 2bKT/π."""
    K, T, b = F(3), F(2), F("1.5")
    sch = Scheme(Link([K], P.mul(P.frac([1, 0]), P.power(P.frac([T, 1]), 2)), F(0)))
    sols = NL.harmonic_balance(sch.open_x(), NL.Relay(b, 0, 0), dps=30)
    assert len(sols) == 1
    assert abs(sols[0]["omega"] - mpf(1) / 2) < mpf(10) ** -25
    assert abs(sols[0]["a"] - 2 * mpf("1.5") * 3 * 2 / mp.pi) < mpf(10) ** -25
    assert sols[0]["stability"]["stable"]


@pytest.mark.parametrize("share", ["1e-5", "1.56e-7", "1e-14"])
@pytest.mark.parametrize("on, off", [("1/4", "1/8"), ("2501/10000", "2499/10000")])
def test_harmonic_cycle_at_the_threshold(share, on, off):
    """BUG-003: ветвь q(a) кончается на пороге реле между узлами сетки ω, и цикл
    у самого порога терялся. Канал строится по заданному решению."""
    b, on, off = F("1.07"), F(on), F(off)
    with mp.workdps(60):
        N = NL.Relay(b, on, off).N(mpf(on.numerator) / on.denominator * (1 + mpf(share)))
        a = mpf(on.numerator) / on.denominator * (1 + mpf(share))
        # −c·ω² + jω(1 − ω²) = −K·N, Im N < 0: ω < 1
        w = mpf(2) / 3
        K = -w * (1 - w ** 2) / N.imag
        c = K * N.real / w ** 2
        K, c = (F(int(mp.nint(x * mpf(10) ** 55)), 10 ** 55) for x in (K, c))
    sch = Scheme(Link([K], [1, c, 1, 0], F(0)))
    sols = NL.harmonic_balance(sch.open_x(), NL.Relay(b, on, off), dps=30)
    near = [s for s in sols if abs(s["omega"] - w) < mpf(10) ** -20]
    assert near and abs(near[0]["a"] - a) < mpf(10) ** -20, sols


@pytest.mark.parametrize("share", ["1e-6", "-3e-11", "4.35e-12", "-2.4e-14", "5e-17"])
@pytest.mark.parametrize("on, off", [("1.4", "0.9"), ("2.1", "-2.1"), ("0.8", "-0.3")])
def test_harmonic_cycle_at_the_maximum(share, on, off):
    """R-5.6b-24: у максимума q(a) обе ветви кончаются между узлами сетки ω, и корень
    лежит между их концами. Канал строится по заданному решению."""
    b, on, off = F("1.07"), F(on), F(off)
    with mp.workdps(60):
        con, coff = (mpf(x.numerator) / x.denominator for x in (on, off))
        slope = lambda a: sum((2 * (c / a) ** 2 - 1) / mp.sqrt(1 - (c / a) ** 2)
                              for c in (con, coff))
        lo, hi = con * (1 + mpf(10) ** -40), 3 * con
        for _ in range(190):
            mid = (lo + hi) / 2
            lo, hi = (mid, hi) if slope(mid) > 0 else (lo, mid)
        a = lo * (1 + mpf(share))
        N = NL.Relay(b, on, off).N(a)
        w = mpf(2) / 3
        K = -w * (1 - w ** 2) / N.imag
        c = K * N.real / w ** 2
        K, c = (F(int(mp.nint(x * mpf(10) ** 55)), 10 ** 55) for x in (K, c))
    sch = Scheme(Link([K], [1, c, 1, 0], F(0)))
    sols = NL.harmonic_balance(sch.open_x(), NL.Relay(b, on, off), dps=30)
    near = [s for s in sols if abs(s["omega"] - w) < mpf(10) ** -12]
    assert near and abs(near[0]["a"] - a) < mpf(10) ** -9, sols


def test_deadzone_amplitudes_at_small_gain():
    """q → 0: большая амплитуда — 4b/(πq), а не деление на ноль. До этого конца
    ветви доходит поиск автоколебаний."""
    b, c = F("2.1"), F("1.8")
    with mp.workdps(30):
        for q in ("1e-3", "1e-12", "1e-25", "1e-60"):
            big, small = NL.deadzone_amplitudes(mpf(q), b, c)
            assert abs(big * mpf(q) * mp.pi / (4 * mpf("2.1")) - 1) < mpf(q) ** 2 * 10 + mpf(10) ** -28
            assert abs(small - mpf("1.8")) < 4 * mpf(q)
    # Re(−1/L) меняет знак внутри диапазона, а решений нет
    sch = Scheme(Link([F(3)], P.mul(P.frac([1, 0]), P.frac([1, F("0.1"), 1])), F("0.3")))
    NL.harmonic_balance(sch.open_x(), NL.Relay(b, c, c), wmin=F("0.01"), wmax=20, dps=20)


def test_harmonic_bug_003():
    """Схема, на которой потеря найдена: 33,01/(p(0,389172p² + 1,487p + 1))."""
    sch = Scheme(Link([F("33.01")], [F("0.389172"), F("1.487"), 1, 0], F(0)))
    relay = NL.Relay(F("1.07"), F("0.2501"), F("0.2499"))
    sols = NL.harmonic_balance(sch.open_x(), relay, wmin=F("0.001"), wmax=100, dps=30)
    assert len(sols) == 2
    big, small = sols
    assert abs(big["a"] - mpf("11.7674078186169765")) < mpf(10) ** -15
    for s in sols:
        assert abs(1 + relay.N(s["a"]) * sch.open_x().value(mpc(0, s["omega"]))) < mpf(10) ** -25
    assert abs(small["a"] - mpf("0.250100039093052829")) < mpf(10) ** -17
    assert abs(small["omega"] - mpf("1.56574808220024219")) < mpf(10) ** -16


def test_relay_delay_exact_cycle():
    """Идеальное реле, K/(Tp+1)·e^{−τp}: точный цикл A = bK(1 − e^{−τ/T}),
    полупериод τ + T ln(2 − e^{−τ/T}). Проверка событий и запаздывания."""
    K, T, tau, b = F(2), F("1.5"), F("0.4"), F(1)
    sch = Scheme(Link([K], [T, 1], tau))
    r = NL.relay_process(sch, NL.Relay(b, 0, 0), [(0, 1), (F(1, 2), -1)], 60, "N",
                         window=(30, 60), dps=30)
    with mp.workdps(40):
        e = mp.exp(-mpf("0.4") / mpf("1.5"))
        A = 2 * (1 - e)
        per = 2 * (mpf("0.4") + mpf("1.5") * mp.log(2 - e))
        assert abs(r["amplitude"] - A) < mpf(10) ** -25
        assert abs(r["period"] - per) < mpf(10) ** -25


def test_relay_hysteresis_exact_cycle():
    """Реле с гистерезисом ±c, K/(Tp+1): амплитуда c, период 2T ln((bK+c)/(bK−c))."""
    K, T, b, c = F(2), F(1), F(1), F("0.5")
    sch = Scheme(Link([K], [T, 1], F(0)))
    r = NL.relay_process(sch, NL.Relay(b, c, -c), [(0, 1), (F(1, 2), -1)], 40, "N",
                         window=(20, 40), dps=30)
    with mp.workdps(40):
        assert abs(r["amplitude"] - mpf("0.5")) < mpf(10) ** -25
        assert abs(r["period"] - 2 * mp.log(mpf("2.5") / mpf("1.5"))) < mpf(10) ** -25
