"""Команды оракула: JSON на входе, JSON на выходе.

Запуск: python -m oracle <команда> '<json>' | @файл.json | -   (stdin)

Общие поля запроса:
  dps     — число верных знаков (по умолчанию 50);
  params  — значения буквенных параметров {"A": "4.07396", ...};
  scheme  — схема {"W": звено, "R": ..., "H": ..., "G": ...};
            звено: {"num": [...], "den": [...], "k": ..., "tau": ...,
                    "num_factors": [[...], ...], "den_factors": [[...], ...]}
            или число (усилительное звено). Коэффициенты по убыванию
            степеней p; числа — строки ('1.17') или выражения ('0.4*A').
Числа в ответе — десятичные строки с dps значащими цифрами; точные дроби —
{"exact": "p/q", "value": "..."}; комплексные — {"re": ..., "im": ...}.
"""
from __future__ import annotations

import json
from fractions import Fraction

from mpmath import mp, mpf, mpc

from . import poly as P
from . import roots as Rt
from . import routh as Ro
from . import freq as Fq
from . import step as St
from . import integral as In
from . import nonlinear as NL
from .common import DEFAULT_DPS, to_frac, frac_to_mp, GUARD, EXTRA
from .scheme import Scheme, Link, QuasiRational


# ------------------------------------------------------ сериализация

def jsonable(x, dps):
    if isinstance(x, bool) or x is None:
        return x
    if isinstance(x, Fraction):
        with mp.workdps(dps + 5):
            return {"exact": str(x), "value": mp.nstr(frac_to_mp(x), dps)}
    if isinstance(x, mpf):
        if mp.isinf(x) or mp.isnan(x):
            return str(x)
        return mp.nstr(x, dps)
    if isinstance(x, mpc):
        return {"re": mp.nstr(x.real, dps), "im": mp.nstr(x.imag, dps)}
    if isinstance(x, dict):
        return {str(k): jsonable(v, dps) for k, v in x.items()}
    if isinstance(x, (list, tuple)):
        return [jsonable(v, dps) for v in x]
    if isinstance(x, (int, float, str)):
        return x
    if isinstance(x, Ro.EpsFrac):
        return x.to_str()
    if hasattr(x, "to_json"):
        return x.to_json()
    return str(x)


# --------------------------------------------------------- помощники

def _scheme(req, extra_params=None):
    params = dict(req.get("params", {}))
    if extra_params:
        params.update(extra_params)
    return Scheme.from_json(req["scheme"], params)


def _channel(req):
    """Передаточная функция: звено link, или канал схемы."""
    params = req.get("params", {})
    if "link" in req:
        return Link.from_json(req["link"], params)
    if "num" in req and "scheme" not in req:
        return Link(P.frac(req["num"], params), P.frac(req["den"], params),
                    to_frac(req.get("tau", 0), params))
    sch = _scheme(req)
    ch = req.get("channel", "h")
    return {"h": sch.open_h, "x": sch.open_x, "phi": sch.phi, "err": sch.err}[ch]()


def _poly(req):
    params = req.get("params", {})
    if "poly" in req:
        return P.frac(req["poly"], params)
    return _scheme(req).D()


def _rat(tf):
    if isinstance(tf, QuasiRational):
        if not tf.is_rational_delay():
            raise ValueError("канал содержит несколько запаздываний; нужен вид N/D·e^{−τp}")
        n, d, t = tf.as_rational_delay()
        return n, d, t
    return tf.num, tf.den, tf.tau


# ------------------------------------------------------------ команды

def cmd_scheme(req, dps):
    return _scheme(req).to_json()


def cmd_roots(req, dps):
    p = _poly(req)
    rs = Rt.roots(p, dps)
    # устойчивость — точно, по Раусу в дробях; η и μ — только для устойчивой
    t = Ro.routh_table(p)
    stable = t["n_right"] == 0 and t["n_imag"] == 0
    # η, μ с оценками погрешности; у корня рядом с осью точность корней
    # поднимается, пока err ≤ 10^-dps·|Re z| (Rt.indices). Тогда и корни
    # выдаются уточнённые: их Re верна до dps знаков, как и η
    eta, mu, err_eta, err_mu, rs = Rt.indices(p, dps, stable, rs)
    status = "stable" if stable else ("neutral" if t["n_right"] == 0 else "unstable")
    return {"poly": P.fmt(p), "roots": rs, "stable": stable, "status": status,
            "n_right": t["n_right"], "n_imag": t["n_imag"],
            "accurate": all(d["accurate"] for d in rs), "eta": eta, "mu": mu,
            "err_eta": err_eta, "err_mu": err_mu}


def cmd_routh(req, dps):
    p = _poly(req)
    t = Ro.routh_table(p)
    t["hurwitz"] = Ro.hurwitz(p)
    t["poly"] = P.fmt(p)
    return t


def cmd_critical_gain(req, dps):
    par = req.get("param", "A")
    base = dict(req.get("params", {}))

    def D_of(k):
        pp = dict(base)
        pp[par] = k
        return Scheme.from_json(req["scheme"], pp).D() if "scheme" in req else P.frac(req["poly"], pp)

    r = Ro.critical_gain(D_of, to_frac(req.get("from", 0)), dps=dps)
    r["hurwitz_poly"] = P.fmt(r["hurwitz_poly"])
    return r


def cmd_freq(req, dps):
    n, d, t = _rat(_channel(req))
    W = Fq.RationalDelay(n, d, t)
    return {"points": [Fq.point(W, to_frac(w), dps) for w in req["omega"]]}


def cmd_margins(req, dps):
    n, d, t = _rat(_channel(req))
    return Fq.margins(Fq.RationalDelay(n, d, t), dps)


def cmd_peak(req, dps):
    req = dict(req)
    req.setdefault("channel", "phi")
    tf = _channel(req)
    if isinstance(tf, QuasiRational) and not tf.is_rational_delay():
        return Fq.peak_numeric(tf, frac_to_mp(to_frac(req.get("wmax", 20))), dps)
    n, d, t = _rat(tf)
    if isinstance(tf, QuasiRational) and len(tf.den) == 1 and tf.den[0][1] != 0:
        t = 0
    return Fq.peak(Fq.RationalDelay(n, d, t), dps)


def cmd_step(req, dps):
    if "scheme" in req:
        n, d, t = _rat(_scheme(req).phi())
        if t != 0:
            raise ValueError("процесс линейной системы с запаздыванием здесь не считается")
    else:
        params = req.get("params", {})
        n, d = P.frac(req["num"], params), P.frac(req["den"], params)
    out = St.indicators(n, d, to_frac(req.get("band", "0.05")), dps,
                        T=to_frac(req["T"]) if req.get("T") is not None else None)
    if "times" in req:
        out["curve"] = St.curve(n, d, req["times"], dps)
    return out


def cmd_integral(req, dps):
    sch = _scheme(req)
    sig = req.get("signal", "e")
    tf = sch.err() if sig == "e" else sch.phi()
    n, d, t = _rat(tf)
    if t != 0:
        raise ValueError("запаздывание не поддерживается")
    T = req.get("T")
    return In.integrals(n, d, req.get("centered", True),
                        frac_to_mp(to_frac(T)) if T is not None else None, dps)


def cmd_describing(req, dps):
    relay = NL.Relay.from_json(req["relay"], req.get("params", {}))
    return {"N": NL.describing(relay, req["a"], dps)}


def cmd_harmonic(req, dps):
    sch = _scheme(req)
    relay = NL.Relay.from_json(req["relay"], req.get("params", {}))
    L = sch.open_x()
    out = {"solutions": NL.harmonic_balance(L, relay, req.get("wmin", "0.01"),
                                            req.get("wmax", "100"), req.get("amax"),
                                            int(req.get("grid", 60)), req.get("rel", "0.01"), dps)}
    if relay.c_on == relay.c_off and L.is_rational_delay() and L.as_rational_delay()[2] == 0:
        out["closed_form"] = NL.harmonic_balance_real(L, relay, dps)
    return out


def cmd_relay_process(req, dps):
    sch = _scheme(req)
    relay = NL.Relay.from_json(req["relay"], req.get("params", {}))
    f = req.get("f", [[0, 1]])
    r = NL.relay_process(sch, relay, f, to_frac(req.get("t_end", 50)), req.get("order", "N"),
                         req.get("s0"), req.get("window"), req.get("sample"), dps)
    if not req.get("full", False):
        r["switches"] = r["switches"][:50]
    return r


def cmd_quasi_roots(req, dps):
    """Корни квазимногочлена схемы при param = value, продолжением от param = 0.

    Параметр входит только в запаздывания и линейно (τ = c·A). Ведутся
    count самых правых корней многочлена при A = 0.
    """
    par = req.get("param", "A")
    base = dict(req.get("params", {}))
    val = to_frac(req["value"])
    k = int(req.get("count", 2))

    def terms_at(x):
        pp = dict(base)
        pp[par] = x
        return Scheme.from_json(req["scheme"], pp).char_terms()

    with mp.workdps(dps + GUARD + EXTRA):
        t0 = terms_at(Fraction(0))
        D0 = [Fraction(0)]
        for p, _t in t0:
            D0 = P.add(D0, p)
        starts = sorted(Rt.expand(Rt.roots(D0, dps)), key=lambda z: -z.real)[:k]

        def terms_of(tau):
            # запаздывание линейно по параметру: члены при val и масштаб tau/val
            tv = terms_at(val)
            return [(p, frac_to_mp(t) * tau / frac_to_mp(val)) for p, t in tv]

        out = []
        for z0 in starts:
            z = Rt.quasi_track(terms_of, val, z0, steps=int(req.get("steps", 200)))
            out.append({"start": z0, "root": z,
                        "residual": abs(Rt._qv(terms_of(frac_to_mp(val)), z))})
    return {"roots": out}


COMMANDS = {
    "scheme": cmd_scheme, "roots": cmd_roots, "routh": cmd_routh,
    "critical_gain": cmd_critical_gain, "freq": cmd_freq, "margins": cmd_margins,
    "peak": cmd_peak, "step": cmd_step, "integral": cmd_integral,
    "describing": cmd_describing, "harmonic": cmd_harmonic,
    "relay_process": cmd_relay_process, "quasi_roots": cmd_quasi_roots,
}


def run(command, req):
    dps = int(req.get("dps", DEFAULT_DPS))
    if command not in COMMANDS:
        raise ValueError(f"неизвестная команда {command}; есть: {', '.join(COMMANDS)}")
    res = COMMANDS[command](req, dps)
    return jsonable(res, dps)
