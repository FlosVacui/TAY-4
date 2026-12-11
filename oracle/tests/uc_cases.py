"""Числа сценариев UC-01…UC-09 (docs/requirements/use-cases.md) и расчёт оракула.

Каждый случай: (UC, величина, ожидание из UC строкой, значение оракула).
Совпадение — округление значения оракула до стольких же знаков после
запятой, сколько в ожидании (см. agree()).

Сюда входят только линейные расчёты и гармоническая линеаризация, а
также процесс с реле (UC-07, колонки «процесс»). Числа «что покажет
панель» (сетка 1001 точка, хвостовая опора) — свойство программы ТАУ-4,
а не математики; оракул их не воспроизводит.
"""
from __future__ import annotations

from fractions import Fraction as F
from functools import lru_cache

from mpmath import mp, mpf

from oracle import poly as P, roots as Rt, routh as Ro, freq as Fq, step as St
from oracle import nonlinear as NL
from oracle.scheme import Scheme, Link

DPS = 30


def agree(expected: str, value) -> bool:
    """Совпадение по округлению до знаков ожидания."""
    s = expected.strip().replace(",", ".").replace("−", "-")
    dec = len(s.split(".")[1]) if "." in s else 0
    with mp.workdps(60):
        v = mpf(value)
        q = mpf(10) ** dec
        r = mp.nint(v * q) / q
        return abs(r - mpf(s)) < mpf(10) ** (-dec) / 10


def last_digit_diff(expected: str, value):
    """Разница в единицах последнего знака ожидания."""
    s = expected.strip().replace(",", ".").replace("−", "-")
    dec = len(s.split(".")[1]) if "." in s else 0
    with mp.workdps(60):
        return (mpf(value) - mpf(s)) * mpf(10) ** dec


def W_(num, *den_factors, tau=0):
    return Link(P.frac(num), P.prod([P.frac(f) for f in den_factors]), F(tau))


T1, T2, T3 = F("1.17"), F("0.73"), F("0.37")
KKR = (T1 + T2) * (T1 + T3) * (T2 + T3) / (T1 * T2 * T3)


# ------------------------------------------------------------------ UC-01

@lru_cache(None)
def uc01():
    out = []
    a2, a1, K = F("2.9"), F("0.85"), F(2)
    W = Fq.RationalDelay([K], [a2, a1, 1])
    with mp.workdps(DPS + 20):
        xi = frac(a1) / (2 * mp.sqrt(frac(a2)))
        w0 = 1 / mp.sqrt(frac(a2))
    pk = Fq.peak(W, DPS)
    out += [("UC-01", "ξ", "0.24957", xi), ("UC-01", "ω₀", "0.58722", w0),
            ("UC-01", "ωр", "0.54943", pk["omega_r"]), ("UC-01", "Amax", "4.1378", pk["Amax"]),
            ("UC-01", "M", "2.0689", pk["M"])]
    p0 = Fq.point(W, w0, DPS)
    out += [("UC-01", "A(ω₀)", "4.0069", p0["A"]), ("UC-01", "φ(ω₀), °", "-90", p0["phi_deg"]),
            ("UC-01", "L(ω₀), дБ", "12.056", p0["L"])]
    m = Fq.margins(W, DPS)
    c = m["crossover"][0]
    out += [("UC-01", "ωс", "0.98544", c["omega"]), ("UC-01", "φ(ωс), °", "-155.24", c["phi_deg"]),
            ("UC-01", "запас по фазе, °", "24.76", c["phase_margin_deg"]),
            ("UC-01", "число ω₁₈₀ (нет критической частоты)", "0", len(m["phase_crossover"]))]
    pz = Fq.point(W, F(0), DPS)
    out.append(("UC-01", "L(0), дБ", "6.0206", pz["L"]))
    table = [
        (0, "153.26", "0.0410", "2.0086", "-2.006", "6.058", "2.0073", "-0.0703"),
        (1, "21.287", "0.2952", "2.5370", "-18.558", "8.086", "2.4051", "-0.8074"),
        (3, "13.966", "0.4499", "3.5531", "-42.793", "11.012", "2.6073", "-2.4138"),
        (4, "11.313", "0.5554", "4.1346", "-77.415", "12.329", "0.9009", "-4.0353"),
        (5, "9.163", "0.6857", "2.9116", "-121.95", "9.283", "-1.5408", "-2.4705"),
        (7, "6.012", "1.0451", "0.8538", "-157.71", "-1.373", "-0.7900", "-0.3238"),
        (10, "3.195", "1.9666", "0.1932", "-170.71", "-14.279", "-0.1907", "-0.0312"),
        (14, "1.375", "4.5684", "0.0335", "-176.27", "-29.492", "-0.0335", "-0.0022"),
    ]
    with mp.workdps(DPS + 20):
        sq = mp.sqrt(frac(a2))
        for i, Ts, ws, As, phs, Ls, Us, Vs in table:
            Ti = 90 * sq if i == 0 else 12.5 * sq * mpf("0.81") ** (i - 1)
            wi = 2 * mp.pi / Ti
            p = Fq.point(W, wi, DPS)
            tag = f"i={i}"
            out += [("UC-01", f"{tag} T", Ts, Ti), ("UC-01", f"{tag} ω", ws, wi),
                    ("UC-01", f"{tag} A", As, p["A"]), ("UC-01", f"{tag} φ", phs, p["phi_deg"]),
                    ("UC-01", f"{tag} L", Ls, p["L"]), ("UC-01", f"{tag} U", Us, p["U"]),
                    ("UC-01", f"{tag} V", Vs, p["V"])]
    return out


def frac(x):
    return mpf(x.numerator) / x.denominator


# ------------------------------------------------------------------ UC-02

@lru_cache(None)
def uc02():
    out = []
    K, T = F("4.2"), F("1.2")
    rows = {
        "0.2": ("0.79931", "10.717", "2.5516", "52.662", "3.8476", "6.4118", "16.49", "0.16667", "4.8990", "1.8822", "12.42"),
        "0.35": ("0.72409", "6.4051", "1.5250", "30.919", "4.0245", "5.4986", "9.455", "0.29167", "2.6764", "1.8453", "21.66"),
        "0.55": ("0.52374", "4.5718", "1.0885", "12.632", "4.5140", "4.7306", "6.351", "0.45833", "1.5185", "1.7664", "33.72"),
        "0.8": (None, "4.2", "1", "1.5165", "6.2832", "4.2637", "4.062", "0.66667", "0.75", "1.6263", "48.03"),
    }
    for xs, exp in rows.items():
        xi = F(xs)
        den = [T * T, 2 * xi * T, F(1)]
        W = Fq.RationalDelay([K], den)
        pk = Fq.peak(W, DPS)
        ind = St.indicators([K], den, "0.05", DPS)
        m = Fq.margins(W, DPS)
        c = m["crossover"][0]
        tag = f"ξ={xs}"
        if exp[0] is None:
            out.append(("UC-02", f"{tag} ωр (нет резонанса → 0)", "0", pk["omega_r"]))
        else:
            out.append(("UC-02", f"{tag} ωр", exp[0], pk["omega_r"]))
        out += [("UC-02", f"{tag} Amax", exp[1], pk["Amax"]), ("UC-02", f"{tag} M", exp[2], pk["M"]),
                ("UC-02", f"{tag} σ, %", exp[3], ind["sigma"]), ("UC-02", f"{tag} tmax", exp[4], ind["t_max"]),
                ("UC-02", f"{tag} hmax", exp[5], ind["h_max"]), ("UC-02", f"{tag} tр", exp[6], ind["t_r"]),
                ("UC-02", f"{tag} η", exp[7], ind["eta"]), ("UC-02", f"{tag} μ", exp[8], ind["mu"]),
                ("UC-02", f"{tag} ωс", exp[9], c["omega"]), ("UC-02", f"{tag} γ, °", exp[10], c["phase_margin_deg"])]
        pT = Fq.point(W, F(1) / T, DPS)
        out.append(("UC-02", f"{tag} A(1/T)", {"0.2": "10.500", "0.35": "6.0000", "0.55": "3.8182",
                                                "0.8": "2.6250"}[xs], pT["A"]))
        out.append(("UC-02", f"{tag} φ(1/T)", "-90", pT["phi_deg"]))
        out.append(("UC-02", f"{tag} L(0)", "12.465", Fq.point(W, F(0), DPS)["L"]))
        out.append(("UC-02", f"{tag} число ω₁₈₀", "0", len(m["phase_crossover"])))
    W = Fq.RationalDelay([K], [T * T, 2 * F("0.35") * T, F(1)])
    afh = [("4.2", "0"), ("4.4972", "-12.995"), ("5.4866", "-33.275"), ("6.3827", "-73.217"),
           ("4.4292", "-117.65"), ("2.5728", "-139.97"), ("1.6342", "-150.64")]
    for i, (As, ps) in enumerate(afh):
        p = Fq.point(W, F(i, 4), DPS)
        out += [("UC-02", f"ξ=0.35 АФХ ω={i/4} A", As, p["A"]),
                ("UC-02", f"ξ=0.35 АФХ ω={i/4} φ", ps, p["phi_deg"])]
    return out


# ------------------------------------------------------------- UC-03, 04

@lru_cache(None)
def uc03():
    out = []
    sch = lambda k: Scheme(W_([k], [T2, 1], [T3, 1]), W_([1], [T1, 1]))
    D = sch(F(0)).D()
    out += [("UC-03", "a₃", "0.316017", frac(D[0])), ("UC-03", "a₂", "1.5571", frac(D[1])),
            ("UC-03", "a₁", "2.27", frac(D[2]))]
    cg = Ro.critical_gain(lambda k: sch(k).D(), dps=DPS)
    out += [("UC-03", "Kкр (А), Гурвиц", "10.1849", frac(cg["k_cr"])),
            ("UC-03", "Kкр (А) — дробь (T1+T2)(T1+T3)(T2+T3)/(T1T2T3)", "1", int(cg["k_cr"] == KKR)),
            ("UC-03", "ω₁ (А)", "2.6801", cg["omega_cr"][0])]
    Wh = Fq.RationalDelay(*_rd(sch(F(1)).open_h()))
    m = Fq.margins(Wh, DPS)
    w1 = m["phase_crossover"][0]["omega"]
    out += [("UC-03", "ω₁₈₀ (А) по АФХ", "2.6801", w1),
            ("UC-03", "Re W(jω₁) (А), K=1", "-0.098185", Fq.point(Wh, w1, DPS)["U"])]
    schB = lambda k: Scheme(W_([k], [1, 0], [T2, 1], [T3, 1]))
    cgB = Ro.critical_gain(lambda k: schB(k).D(), dps=DPS)
    WB = Fq.RationalDelay(*_rd(schB(F(1)).open_h()))
    mB = Fq.margins(WB, DPS)
    wB = mB["phase_crossover"][0]["omega"]
    out += [("UC-03", "Kкр (Б)", "4.0726", frac(cgB["k_cr"])),
            ("UC-03", "ω (Б)", "1.9241", cgB["omega_cr"][0]),
            ("UC-03", "ω₁₈₀ (Б) по АФХ", "1.9241", wB),
            ("UC-03", "Re W(jω) (Б), K=1", "-0.24555", Fq.point(WB, wB, DPS)["U"])]
    return out


def _rd(q):
    return q.as_rational_delay()


# Диагональная дробь Паде для экспоненты: e^{−x} ≈ Q_ν(−x)/Q_ν(x),
# Q_ν(x) = Σ a_k x^k, a_k = (2ν−k)!/(k!(ν−k)!) (Baker, Graves-Morris,
# «Padé Approximants»)
PADE_Q = {2: [12, 6, 1], 4: [1680, 840, 180, 20, 1]}


def pade_model(num, den, tau, nu):
    """Учебная модель Паде: e^{−τp} ≈ Q_ν(−τp)/Q_ν(τp), рациональная дробь.

    Только данные для таблицы совместимости UC-04, а не модель метода пары
    сверки В (её строит стенд тестов этапа 5). Числитель — со знаком (−1)^k
    при p^k (нули в правой полуплоскости), фазу оракул ведёт непрерывно по
    корням (freq.RationalDelay.phase).
    """
    if tau == 0:
        return Fq.RationalDelay(num, den)
    a = PADE_Q[nu]
    qp = [F(a[k]) * tau ** k for k in range(nu, -1, -1)]
    qm = [F(a[k]) * (-tau) ** k for k in range(nu, -1, -1)]
    return Fq.RationalDelay(P.mul(P.frac(num), qm), P.mul(P.frac(den), qp))


@lru_cache(None)
def uc04():
    out = []
    K = F(2, 5) * KKR
    out.append(("UC-04", "K = 0,4·Kкр", "4.07396", frac(K)))
    taus = ["0", "0.1755", "0.3510", "0.5265", "0.7020"]
    gam = ["34.688", "17.882", "1.0752", "-15.731", "-32.538"]
    # таблица совместимости UC-04 при вводимом K = 4,07396: γ при точном
    # запаздывании, Паде 4, Паде 2 и сдвиги «Паде − точное»
    K_in = F("4.07396")
    gam_compat = {"0": ("34.6882925", "34.6882925", "34.6882925", "0", "0"),
                  "0.1755": ("17.8817286", "17.8817286", "17.8819006", "0.000000000036", "0.0001719"),
                  "0.3510": ("1.0751648", "1.0751648", "1.0805815", "0.0000000184", "0.005417"),
                  "0.5265": ("-15.7313990", "-15.7313983", "-15.6913367", "0.000000698", "0.04006"),
                  "0.7020": ("-32.5379628", "-32.5379537", "-32.3753954", "0.00000913", "0.1626")}
    n0, d0, _ = _rd(Scheme(W_([1], [T2, 1], [T3, 1]), W_([K_in], [T1, 1])).open_h())
    for t, (ex, g4, g2, d4, d2) in gam_compat.items():
        gex = Fq.margins(Fq.RationalDelay(n0, d0, F(t)), DPS)["crossover"][0]["phase_margin_deg"]
        out.append(("UC-04", f"K=4,07396: γ(τ={t}), °", ex, gex))
        for nu, gs, ds in ((4, g4, d4), (2, g2, d2)):
            mp_ = Fq.margins(pade_model(n0, d0, F(t), nu), DPS)
            assert len(mp_["crossover"]) == 1
            gp = mp_["crossover"][0]["phase_margin_deg"]
            out += [("UC-04", f"K=4,07396: γ(τ={t}), Паде {nu}, °", gs, gp),
                    ("UC-04", f"K=4,07396: Паде {nu} − точное (τ={t}), °", ds, gp - gex)]
    for t, g in zip(taus, gam):
        sch = Scheme(W_([1], [T2, 1], [T3, 1], tau=t), W_([K], [T1, 1]))
        Wh = Fq.RationalDelay(*_rd(sch.open_h()))
        m = Fq.margins(Wh, DPS)
        c = m["crossover"][0]
        out.append(("UC-04", f"γ(τ={t}), °", g, c["phase_margin_deg"]))
        if t == "0":
            out += [("UC-04", "ωк", "1.6714", c["omega"]), ("UC-04", "ωк (7 знаков)", "1.6713948", c["omega"]),
                    ("UC-04", "φ(ωк), °", "-145.31", c["phi_deg"]),
                    ("UC-04", "τкр", "0.36223", m["tau_cr"]),
                    ("UC-04", "ω₁ (фаза −180°)", "2.6801", m["phase_crossover"][0]["omega"]),
                    ("UC-04", "запас по модулю", "2.5", m["gain_margin"]),
                    ("UC-04", "запас по модулю, дБ", "7.9588", m["gain_margin_db"])]
            wk = c["omega"]
            marks = ["0.27857", "0.55713", "0.83570", "1.1143", "1.3928", "1.6714"]
            with mp.workdps(DPS + 20):
                for i, ms in enumerate(marks, 1):
                    out.append(("UC-04", f"отметка {i}·ωк/6", ms, wk * i / 6))
    # корни квазимногочлена (продолжение по τ от τ = 0)
    from oracle.cli import run
    req = {"dps": 20, "scheme": {"W": {"num": [1], "den_factors": [["0.73", 1], ["0.37", 1]], "tau": "A"},
                                 "R": {"num": [str(K)], "den": ["1.17", 1]}}, "param": "A"}
    for t, exp in (("0.1755", ("-0.16793", "1.8227")), ("0.3510", ("-0.0081", "1.681")),
                   ("0.5265", ("0.0946", None))):
        r = run("quasi_roots", dict(req, value=t))
        z = max((x["root"] for x in r["roots"]), key=lambda z: float(z["im"]))
        out.append(("UC-04", f"корень τ={t} Re", exp[0], mpf(z["re"])))
        if exp[1]:
            out.append(("UC-04", f"корень τ={t} Im", exp[1], mpf(z["im"])))
    return out


# ------------------------------------------------------------------ UC-05

def static_scheme(k):
    return Scheme(W_([k], [T2, 1], [T3, 1]), W_([1], [T1, 1]))


@lru_cache(None)
def uc05():
    out = []
    rows = [
        ("0.10", "1.0185", "0.50458", "1.0400", "49.542", "10.112", "4.1156", "0.78707", "1.4405"),
        ("0.15", "1.5277", "0.60439", "1.1631", "39.561", "17.391", "3.7880", "0.69591", "1.9161"),
        ("0.20", "2.0370", "0.67073", "1.3248", "32.927", "24.206", "4.9975", "0.62073", "2.4014"),
        ("0.25", "2.5462", "0.71801", "1.5164", "28.199", "30.481", "4.8709", "0.55590", "2.9184"),
        ("0.30", "3.0555", "0.75342", "1.7386", "24.658", "36.255", "6.0353", "0.49843", "3.4846"),
        ("0.35", "3.5647", "0.78093", "1.9960", "21.907", "41.587", "5.9511", "0.44651", "4.1181"),
        ("0.40", "4.0740", "0.80292", "2.2963", "19.708", "46.531", "7.1383", "0.39896", "4.8403"),
    ]
    for f, Ks, hs, Ms, es, ss, ts, etas, mus in rows:
        K = F(f) * KKR
        sch = static_scheme(K)
        n, d, _ = _rd(sch.phi())
        ind = St.indicators(n, d, "0.05", DPS)
        pk = Fq.peak(Fq.RationalDelay(n, d), DPS)
        tag = f"K={f}·Kкр"
        with mp.workdps(DPS + 20):
            eps = (1 - ind["y_inf"]) * 100
        out += [("UC-05", f"{tag} K", Ks, frac(K)), ("UC-05", f"{tag} hуст", hs, ind["y_inf"]),
                ("UC-05", f"{tag} M", Ms, pk["M"]), ("UC-05", f"{tag} ε, %", es, eps),
                ("UC-05", f"{tag} σ, %", ss, ind["sigma"]), ("UC-05", f"{tag} tр", ts, ind["t_r"]),
                ("UC-05", f"{tag} η", etas, ind["eta"]), ("UC-05", f"{tag} μ", mus, ind["mu"])]
        if f == "0.20":
            out += [("UC-05", f"{tag} hmax", "0.83308", ind["h_max"]),
                    ("UC-05", f"{tag} tмакс", "2.4114", ind["t_max"])]
    return out


# ------------------------------------------------------------------ UC-06

def astatic_scheme(k):
    return Scheme(W_([k], [T2, 1], [T3, 1]), W_([1], [1, 0]))


@lru_cache(None)
def uc06():
    out = []
    cg = Ro.critical_gain(lambda k: astatic_scheme(k).D(), dps=DPS)
    out.append(("UC-06", "Kкр (астат.)", "4.0726", frac(cg["k_cr"])))
    n, d, _ = _rd(static_scheme(F(1, 5) * KKR).phi())
    with mp.workdps(DPS + 20):
        M_st = Fq.peak(Fq.RationalDelay(n, d), DPS)["M"]
    out.append(("UC-06", "M статической (K=0,2·Kкр)", "1.32477", M_st))

    def M_of(k):
        n, d, _ = _rd(astatic_scheme(k).phi())
        return Fq.peak(Fq.RationalDelay(n, d), 12)["M"]

    with mp.workdps(DPS + 20):
        def solve(target):
            def g(x):
                kf = F(mp.nstr(x, DPS + 10))
                with mp.workdps(DPS + 20):
                    return M_of(kf) - target
            from oracle.step import bracket_root
            with mp.workdps(DPS + 10):
                return bracket_root(g, mpf("0.85"), mpf("1.0"), tol=mpf(10) ** (-14))
        k1 = solve(M_st)
        k2 = solve(mpf("1.3248"))
    out += [("UC-06", "K при M = M стат.", "0.92058", k1),
            ("UC-06", "K при M = 1,3248", "0.92061", k2)]
    K = F(mp.nstr(k1, 25))
    n, d, _ = _rd(astatic_scheme(K).phi())
    ind = St.indicators(n, d, "0.05", DPS)
    pk = Fq.peak(Fq.RationalDelay(n, d), DPS)
    out += [("UC-06", "hуст", "1", ind["y_inf"]), ("UC-06", "σ, %", "24.142", ind["sigma"]),
            ("UC-06", "hmax", "1.24142", ind["h_max"]), ("UC-06", "tмакс (K без округления)", "3.6877", ind["t_max"]),
            ("UC-06", "tр", "7.704", ind["t_r"]), ("UC-06", "η", "0.40771", ind["eta"]),
            ("UC-06", "μ", "2.3011", ind["mu"]), ("UC-06", "ωр", "0.82947", pk["omega_r"])]
    n, d, _ = _rd(astatic_scheme(F("0.92058")).phi())
    ind2 = St.indicators(n, d, "0.05", DPS)
    out.append(("UC-06", "tмакс при K = 0,92058", "3.6876", ind2["t_max"]))
    return out


# ------------------------------------------------------------- UC-07, 08

K7, A1, A2 = F(15), F("2.2"), F("1.5")
B7, C7 = F("2.1"), F("1.8")


def relay_scheme(tau):
    return Scheme(W_([K7], [A1, 1], [A2, 1]), W_([1], [F(tau), 1]))


def gl_solution(tau):
    """ГЛ по формулам UC (ω² = a₁/a₃, Kq = a₂ω² − 1), независимо от freq."""
    t = F(tau)
    a3, a2, a1 = A1 * A2 * t, A1 * A2 + (A1 + A2) * t, A1 + A2 + t
    with mp.workdps(DPS + 20):
        w2 = frac(a1) / frac(a3)
        q = (frac(a2) * w2 - 1) / frac(K7)
        amps = NL.deadzone_amplitudes(q, B7, C7)
        return mp.sqrt(w2), q, amps


@lru_cache(None)
def uc07():
    out = []
    relay0 = NL.Relay(B7, C7, C7)
    with mp.workdps(DPS + 20):
        qmax, _ = relay0.q_max()
    out.append(("UC-07", "q_max = 2b/(πc)", "0.74272", qmax))

    # область существования: q(τ) = q_max
    def qreq(t):
        """q, нужное для автоколебаний при τ = t, минус q_max."""
        a1m, a2m = frac(A1), frac(A2)
        a3 = a1m * a2m * t
        a2 = a1m * a2m + (a1m + a2m) * t
        a1 = a1m + a2m + t
        return (a2 * a1 / a3 - 1) / frac(K7) - qmax
    from oracle.step import bracket_root
    with mp.workdps(DPS + 20):
        t_lo = bracket_root(qreq, mpf("0.3"), mpf("1"))
        t_hi = bracket_root(qreq, mpf("3"), mpf("8"))
    out += [("UC-07", "τ₁ (граница области)", "0.58380", t_lo), ("UC-07", "τ₂ (граница области)", "5.6526", t_hi)]
    table = [("1.0", "1.1934", "3.9907"), ("1.6", "1.0019", "4.4417"), ("2.15", "0.90803", "4.4250"),
             ("3.0", "0.82266", "4.1268"), ("4.0", "0.76376", "3.6505")]
    for t, ws, As in table:
        w, q, amps = gl_solution(t)
        out += [("UC-07", f"τ={t} ω (ГЛ, формулы UC)", ws, w), ("UC-07", f"τ={t} a (ГЛ, формулы UC)", As, amps[0])]
        hb = NL.harmonic_balance_real(relay_scheme(t).open_x(), relay0, DPS)[0]
        out += [("UC-07", f"τ={t} ω (ГЛ, Im L = 0)", ws, hb["omega"]), ("UC-07", f"τ={t} a (ГЛ, Im L = 0)", As, hb["a_big"])]
    # устойчивость при τ = 2,15
    w, q, amps = gl_solution("2.15")
    a = amps[0]
    t = F("2.15")
    a3, a2, a1 = A1 * A2 * t, A1 * A2 + (A1 + A2) * t, A1 + A2 + t
    with mp.workdps(DPS + 20):
        def det(aa):
            qq = relay0.N(aa).real
            return frac(a2) * frac(a1) - frac(a3) * (1 + 15 * qq)
        out += [("UC-07", "Δ₂ при a·1,01", "0.468", det(a * mpf("1.01"))),
                ("UC-07", "Δ₂ при a·0,99", "-0.474", det(a * mpf("0.99"))),
                ("UC-07", "a·1,01", "4.4692", a * mpf("1.01")), ("UC-07", "a·0,99", "4.3807", a * mpf("0.99")),
                ("UC-07", "Δ₂ при a = 4,469", "0.4659", det(mpf("4.469"))),
                ("UC-07", "Δ₂ при a = 4,381", "-0.4707", det(mpf("4.381")))]
    return out


PROCESS_TABLE = [("1.0", "4.014", "1.1905", "5.278", "1.1906", "5.277"),
                 ("1.6", "4.468", "0.99908", "6.289", "0.99910", "6.289"),
                 ("2.15", "4.451", "0.90550", "6.939", "0.90551", "6.939"),
                 ("3.0", "4.151", "0.82061", "7.657", "0.82063", "7.657"),
                 ("4.0", "3.677", "0.76182", "8.248", "0.76184", "8.247")]


def uc07_process(t, delta, dps=20):
    relay = NL.Relay(B7, C7 + delta, C7 - delta)
    return NL.relay_process(relay_scheme(t), relay, [(0, 9), (10, -9)], 500, "N",
                            window=(300, 500), dps=dps)


@lru_cache(None)
def uc07_proc_cases():
    out = []
    for t, As, ws, Ts, ws0, Ts0 in PROCESS_TABLE:
        r = uc07_process(t, F(1, 10000))
        out += [("UC-07", f"τ={t} a (процесс, δ=1e-4)", As, r["amplitude"]),
                ("UC-07", f"τ={t} ω (процесс, δ=1e-4)", ws, r["omega"]),
                ("UC-07", f"τ={t} T (процесс, δ=1e-4)", Ts, r["period"])]
        r0 = uc07_process(t, F(0))
        out += [("UC-07", f"τ={t} a (процесс, δ=0)", As, r0["amplitude"]),
                ("UC-07", f"τ={t} ω (процесс, δ=0)", ws0, r0["omega"]),
                ("UC-07", f"τ={t} T (процесс, δ=0)", Ts0, r0["period"])]
    return out


@lru_cache(None)
def uc08():
    out = []
    rd = NL.Relay(B7, C7 + F(1, 10000), C7 - F(1, 10000))
    N = NL.describing(rd, ["3", "4.425"], DPS)
    out += [("UC-08", "Re N(3), δ=1e-4", "0.713014", N[0]["re"]),
            ("UC-08", "Im N(3), δ=1e-4", "-0.00002971", N[0]["im"]),
            ("UC-08", "Re N(4,425), δ=1e-4", "0.551998", N[1]["re"]),
            ("UC-08", "Im N(4,425), δ=1e-4", "-0.00001366", N[1]["im"])]
    sols = NL.harmonic_balance(relay_scheme("2.15").open_x(), rd, dps=DPS)
    big, small = sols[0], sols[-1]
    out += [("UC-08", "a устойчивое (δ=1e-4)", "4.4252", big["a"]), ("UC-08", "ω устойчивое (δ=1e-4)", "0.90802", big["omega"]),
            ("UC-08", "a неустойчивое (δ=1e-4)", "1.9703", small["a"]),
            ("UC-08", "ω неустойчивое (δ=1e-4)", "0.90794", small["omega"]),
            ("UC-08", "устойчивость большего решения", "1", int(bool(big["stability"]["stable"]))),
            ("UC-08", "устойчивость меньшего решения", "0", int(bool(small["stability"]["stable"])))]
    r0 = NL.Relay(B7, C7, C7)
    with mp.workdps(DPS + 20):
        qmax, amax = r0.q_max()
        # максимум Re N(a) с полосой — уточнение по a
        f = lambda a: rd.N(a).real
        am = mp.findroot(lambda a: mp.diff(f, a), mpf("2.5"))
        out += [("UC-08", "a максимума Re N", "2.5456", am), ("UC-08", "max Re N", "0.74272", f(am)),
                ("UC-08", "a = c√2", "2.5456", amax),
                ("UC-08", "q(3), δ=0", "0.71301", r0.N(3).real), ("UC-08", "q(4,425), δ=0", "0.55200", r0.N(mpf("4.425")).real)]
    hb = NL.harmonic_balance_real(relay_scheme("2.15").open_x(), r0, DPS)[0]
    out += [("UC-08", "a (δ=0), большее", "4.4250", hb["a_big"]), ("UC-08", "a (δ=0), меньшее", "1.9704", hb["a_small"]),
            ("UC-08", "ω (δ=0)", "0.90803", hb["omega"])]
    return out


# ------------------------------------------------------------------ UC-09

# Ожидания UC-09 при введённом K₂ = 0,56485; при неокруглённом K₂ UC даёт
# отдельно σ = 8,0912 % и η·T₀ = 0,042962 (остальные числа те же).
UC09_EXACT_K2 = {"σ, %": "8.0912", "η·T₀": "0.042962"}


def _uc09_variant(k2, tag, override=None):
    ov = override or {}
    out = []
    W = W_([1], ["0.33", 1], ["0.68", 1], ["1.41", 1])
    R = Link([F("0.762"), k2], P.frac([1, 0]), F(0))
    sch = Scheme(W, R)
    D = sch.D()
    rs = Rt.roots(D, DPS)
    zs = sorted(Rt.expand(rs), key=lambda z: (float(z.real), float(z.imag)))
    out += [("UC-09", f"{tag} корень 1", "-3.3946", zs[0].real), ("UC-09", f"{tag} корень 2", "-0.77399", zs[1].real),
            ("UC-09", f"{tag} корень 3,4 Re", "-0.52075", zs[3].real),
            ("UC-09", f"{tag} корень 3,4 Im", "0.63897", abs(zs[3].imag))]
    n, d, _ = _rd(sch.phi())
    ind = St.indicators(n, d, "0.05", DPS)
    pk = Fq.peak(Fq.RationalDelay(n, d), DPS)
    out += [("UC-09", f"{tag} η", "0.52075", ind["eta"]), ("UC-09", f"{tag} μ", "1.2270", ind["mu"]),
            ("UC-09", f"{tag} σ, %", ov.get("σ, %", "8.0913"), ind["sigma"]), ("UC-09", f"{tag} hmax", "1.08091", ind["h_max"]),
            ("UC-09", f"{tag} tмакс", "5.1672", ind["t_max"]), ("UC-09", f"{tag} tр", "6.552", ind["t_r"]),
            ("UC-09", f"{tag} hуст", "1", ind["y_inf"]), ("UC-09", f"{tag} M", "1.0235", pk["M"]),
            ("UC-09", f"{tag} ωр", "0.37374", pk["omega_r"])]
    with mp.workdps(DPS + 20):
        T0 = mpf("0.0825")
        out += [("UC-09", f"{tag} η·T₀", ov.get("η·T₀", "0.042961"), ind["eta"] * T0),
                ("UC-09", f"{tag} nр = ⌈3/(ηT₀)⌉", "70", mp.ceil(3 / (ind["eta"] * T0))),
                ("UC-09", f"{tag} 3/η", "5.761", 3 / ind["eta"])]
    return out


@lru_cache(None)
def uc09():
    """Два варианта K₂ аналога: введённый в схему 0,56485 и точный 0,0466/0,0825."""
    out = [("UC-09", "знаменатель W: a₆", "0.316404",
            frac(P.prod([P.frac(["0.33", 1]), P.frac(["0.68", 1]), P.frac(["1.41", 1])])[0]))]
    with mp.workdps(DPS + 20):
        out.append(("UC-09", "K₂/T₀", "0.56485", mpf("0.0466") / mpf("0.0825")))
    out += _uc09_variant(F("0.56485"), "K₂=0,56485:")
    out += _uc09_variant(F("0.0466") / F("0.0825"), "K₂=0,0466/0,0825:", UC09_EXACT_K2)
    return out


ALL = [uc01, uc02, uc03, uc04, uc05, uc06, uc07, uc08, uc09]
