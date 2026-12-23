"""Команды оракула: JSON на входе, JSON на выходе.

Запуск: python -m oracle <команда> '<json>' | @файл.json | -   (stdin)

Общие поля запроса:
  dps     — число верных знаков (по умолчанию 50, допустимо 5…2000);
  timeout — предел времени счёта, с (по умолчанию 600, не больше 86400);
  params  — значения буквенных параметров {"A": "4.07396", ...};
  scheme  — схема {"W": звено, "R": ..., "H": ..., "G": ...};
            звено: {"num": [...], "den": [...], "k": ..., "tau": ...,
                    "num_factors": [[...], ...], "den_factors": [[...], ...]}
            или число (усилительное звено). Коэффициенты по убыванию
            степеней p; числа — строки ('1.17') или выражения ('0.4*A').
  sp      — true или "all": рядом с каждым значением выдать чувствительность
            S_p к входным числам (модуль sens; команды — sens.COMMANDS);
  sp_steps — предел работы на S_p, шагов (по умолчанию sens.MAX_STEPS).
Числа на входе точные: строка '0.1' и число JSON 0.1 (по кратчайшей
десятичной записи) дают ровно 1/10. В mpf они переводятся только при
рабочей точности. Пределы входа — common.py (MAX_DIGITS, MAX_EXP) и здесь
(MAX_DEG, MAX_LIST, MAX_TIME).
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
from . import sens as Sn
from .common import (DEFAULT_DPS, MIN_DPS, MAX_DPS, to_frac, frac_to_mp, floor_err,
                     set_deadline, GUARD, EXTRA)
from .scheme import Scheme, Link, QuasiRational

MAX_DEG = 100          # степень многочлена или схемы
MAX_LIST = 10000       # длина списков ω, моментов, амплитуд, скачков
MAX_TIME = 10 ** 9     # моменты времени, T, t_end
DEFAULT_TIMEOUT = 600  # с
MAX_TIMEOUT = 86400    # с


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


# --------------------------------------------------------- проверка входа

def _need(req, key, what=None):
    if key not in req:
        raise ValueError(f"нет обязательного поля «{key}»" + (f" ({what})" if what else ""))
    return req[key]


def _list(x, name, maxlen=MAX_LIST, minlen=0):
    if not isinstance(x, list):
        raise ValueError(f"поле «{name}» должно быть списком")
    if len(x) > maxlen:
        raise ValueError(f"поле «{name}»: больше {maxlen} элементов")
    if len(x) < minlen:
        raise ValueError(f"поле «{name}»: нужно не меньше {minlen} элементов")
    return x


def _time(x, name, positive=False):
    """Момент или длительность: точная дробь в [0, MAX_TIME] (или (0, …])."""
    t = to_frac(x)
    if t < 0 or (positive and t == 0) or t > MAX_TIME:
        raise ValueError(f"поле «{name}» = {x!r}: нужно {'0 <' if positive else '0 ≤'} "
                         f"значение ≤ {MAX_TIME}")
    return t


def _check_deg(p, what):
    if P.deg(p) > MAX_DEG:
        raise ValueError(f"{what}: степень {P.deg(p)} больше {MAX_DEG}")
    return p


def _dps(req):
    d = req.get("dps", DEFAULT_DPS)
    if isinstance(d, bool):
        raise ValueError("dps должно быть целым числом")
    if isinstance(d, float):
        if not d.is_integer():
            raise ValueError(f"dps должно быть целым числом, получено {d!r}")
        d = int(d)
    elif isinstance(d, str):
        if not d.strip().isdigit():
            raise ValueError(f"dps должно быть целым числом, получено {d!r}")
        d = int(d)
    elif not isinstance(d, int):
        raise ValueError(f"dps должно быть целым числом, получено {d!r}")
    if not MIN_DPS <= d <= MAX_DPS:
        raise ValueError(f"dps = {d} вне допустимых пределов {MIN_DPS}…{MAX_DPS}")
    return d


def _timeout(req):
    t = req.get("timeout", DEFAULT_TIMEOUT)
    if t is None:
        return None
    if isinstance(t, bool) or not isinstance(t, (int, float, str)):
        raise ValueError("timeout должно быть числом секунд")
    t = float(to_frac(t))
    if not 0 < t <= MAX_TIMEOUT:
        raise ValueError(f"timeout = {t:g} с вне пределов (0, {MAX_TIMEOUT}]")
    return t


# --------------------------------------------------------- помощники

def _scheme(req, extra_params=None):
    params = dict(req.get("params", {}) or {})
    if not isinstance(params, dict):
        raise ValueError("поле «params» должно быть объектом")
    if extra_params:
        params.update(extra_params)
    sch = _need(req, "scheme", "схема из звеньев W, R, H, G")
    if not isinstance(sch, dict):
        raise ValueError("поле «scheme» должно быть объектом {\"W\": …}")
    out = Scheme.from_json(sch, params)
    for p, _t in out.char_terms():
        _check_deg(p, "характеристический многочлен схемы")
    return out


def _channel(req):
    """Передаточная функция: звено link, или канал схемы."""
    params = req.get("params", {})
    if "link" in req:
        return Link.from_json(req["link"], params)
    if "num" in req and "scheme" not in req:
        num = _check_deg(P.frac(_list(req["num"], "num", MAX_DEG + 1, 1), params), "num")
        den = _check_deg(P.frac(_list(_need(req, "den"), "den", MAX_DEG + 1, 1), params), "den")
        if P.is_zero(den):
            raise ValueError("знаменатель равен нулю")
        return Link(num, den, to_frac(req.get("tau", 0), params))
    sch = _scheme(req)
    ch = req.get("channel", "h")
    chans = {"h": sch.open_h, "x": sch.open_x, "phi": sch.phi, "err": sch.err}
    if ch not in chans:
        raise ValueError(f"channel = {ch!r}: допустимо {', '.join(chans)}")
    return chans[ch]()


def _poly(req):
    params = req.get("params", {})
    if "poly" in req:
        p = P.frac(_list(req["poly"], "poly", MAX_DEG + 1, 1), params)
        if P.is_zero(p):
            raise ValueError("нулевой многочлен")
        return _check_deg(p, "poly")
    if "scheme" not in req:
        raise ValueError("нужно поле «poly» или «scheme»")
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
    base = dict(req.get("params", {}) or {})
    if "scheme" not in req and "poly" not in req:
        raise ValueError("нужно поле «scheme» или «poly» с параметром " + str(par))

    def D_of(k):
        pp = dict(base)
        pp[par] = k
        return Scheme.from_json(req["scheme"], pp).D() if "scheme" in req else P.frac(req["poly"], pp)

    _check_deg(D_of(Fraction(1)), "характеристический многочлен")
    r = Ro.critical_gain(D_of, to_frac(req.get("from", 0)), dps=dps)
    r["hurwitz_poly"] = P.fmt(r["hurwitz_poly"])
    if r["k_cr"] is not None:
        # err относится к десятичной записи value (dps цифр); у точной дроби
        # это только округление печати
        r["err"] = floor_err(r["k_cr"], r["err"], dps)
    return r


def cmd_freq(req, dps, near=None):
    tf = _channel(req)
    several = isinstance(tf, QuasiRational) and not tf.is_rational_delay()
    ws = _list(_need(req, "omega", "список частот"), "omega")
    wq = [to_frac(w) for w in ws]
    for w, q in zip(ws, wq):
        if q < 0:
            raise ValueError(f"частота ω = {w!r} отрицательна")
    if several:                       # запаздывание внутри контура
        return {"points": Fq.points_quasi(tf, wq, dps, near)}
    W = Fq.RationalDelay(*_rat(tf))
    return {"points": [Fq.point(W, q, dps) for q in wq]}


def cmd_margins(req, dps):
    n, d, t = _rat(_channel(req))
    return Fq.margins(Fq.RationalDelay(n, d, t), dps)


def cmd_peak(req, dps):
    req = dict(req)
    req.setdefault("channel", "phi")
    tf = _channel(req)
    if isinstance(tf, QuasiRational) and not tf.is_rational_delay():
        wmax = to_frac(req.get("wmax", 20))
        if wmax <= 0:
            raise ValueError("wmax должно быть больше нуля")
        return Fq.peak_numeric(tf, wmax, dps)
    n, d, t = _rat(tf)
    if isinstance(tf, QuasiRational) and len(tf.den) == 1 and tf.den[0][1] != 0:
        t = 0
    return Fq.peak(Fq.RationalDelay(n, d, t), dps)


def step_tf(req):
    """Φ = n/d команды step."""
    if "scheme" in req:
        n, d, t = _rat(_scheme(req).phi())
        if t != 0:
            raise ValueError("процесс линейной системы с запаздыванием здесь не считается")
    else:
        if "num" not in req or "den" not in req:
            raise ValueError("нужно поле «scheme» или поля «num» и «den»")
        params = req.get("params", {})
        n = _check_deg(P.frac(_list(req["num"], "num", MAX_DEG + 1, 1), params), "num")
        d = _check_deg(P.frac(_list(req["den"], "den", MAX_DEG + 1, 1), params), "den")
        if P.is_zero(d):
            raise ValueError("знаменатель равен нулю")
    return n, d


def cmd_step(req, dps):
    n, d = step_tf(req)
    band = to_frac(req.get("band", "0.05"))
    if not 0 < band < 1:
        raise ValueError(f"band = {req.get('band')!r}: нужно 0 < Δ < 1")
    T = _time(req["T"], "T", positive=True) if req.get("T") is not None else None
    out = St.indicators(n, d, band, dps, T=T)
    if "times" in req:
        ts = [_time(x, "times") for x in _list(req["times"], "times")]
        out["curve"] = St.curve(n, d, ts, dps)
    return out


def cmd_integral(req, dps):
    sch = _scheme(req)
    sig = req.get("signal", "e")
    if sig not in ("e", "y"):
        raise ValueError(f"signal = {sig!r}: допустимо 'e' или 'y'")
    tf = sch.err() if sig == "e" else sch.phi()
    n, d, t = _rat(tf)
    if t != 0:
        raise ValueError("запаздывание не поддерживается")
    T = req.get("T")
    # T — точная дробь; в mpf переводится внутри, при рабочей точности
    return In.integrals(n, d, req.get("centered", True),
                        _time(T, "T", positive=True) if T is not None else None, dps)


def _relay(req):
    rl = _need(req, "relay", "реле: {\"type\": ideal|deadzone|hysteresis|general, \"b\": …}")
    if not isinstance(rl, dict):
        raise ValueError("поле «relay» должно быть объектом")
    return NL.Relay.from_json(rl, req.get("params", {}))


def cmd_describing(req, dps):
    relay = _relay(req)
    a = _list(_need(req, "a", "список амплитуд"), "a")
    return {"N": NL.describing(relay, a, dps)}


def cmd_harmonic(req, dps):
    sch = _scheme(req)
    relay = _relay(req)
    L = sch.open_x()
    grid = int(req.get("grid", 60))
    if not 10 <= grid <= 2000:
        raise ValueError("grid (узлов сетки ω на декаду) должно быть в пределах 10…2000")
    info = {}
    out = {"solutions": NL.harmonic_balance(L, relay, req.get("wmin"), req.get("wmax"),
                                            req.get("amax"), grid, req.get("rel", "0.01"), dps,
                                            info=info)}
    out["range"] = {"wmin": info["wmin"], "wmax": info["wmax"]}
    warnings = list(info["warnings"])
    if relay.c_on == relay.c_off and L.is_rational_delay() and L.as_rational_delay()[2] == 0:
        cf = NL.harmonic_balance_real(L, relay, dps)
        out["closed_form"] = cf
        # сверка полноты: каждое решение замкнутой формы должно быть найдено
        for c in cf:
            for key in ("a_big", "a_small"):
                a = c.get(key)
                if a is None:
                    continue
                if not any(abs(s["a"] - a) <= mpf(10) ** (-(dps // 2)) * a and
                           abs(s["omega"] - c["omega"]) <= mpf(10) ** (-(dps // 2)) * c["omega"]
                           for s in out["solutions"]):
                    warnings.append(f"решение замкнутой формы ω = {mp.nstr(c['omega'], 10)}, "
                                    f"a = {mp.nstr(a, 10)} не найдено поиском")
    out["warnings"] = warnings
    return out


def cmd_relay_process(req, dps):
    sch = _scheme(req)
    relay = _relay(req)
    f = _list(req.get("f", [[0, 1]]), "f", MAX_LIST, 1)
    jumps = []
    for item in f:
        if not isinstance(item, list) or len(item) != 2:
            raise ValueError("поле «f»: нужен список пар [момент, скачок]")
        jumps.append((_time(item[0], "f: момент"), to_frac(item[1])))
    order = req.get("order", "N")
    if order not in ("N", "R"):
        raise ValueError(f"order = {order!r}: допустимо 'N' или 'R'")
    s0 = req.get("s0")
    if s0 not in (None, -1, 0, 1):
        raise ValueError("s0 — начальное состояние реле: −1, 0 или 1")
    window = req.get("window")
    if window is not None:
        window = _list(window, "window", 2, 2)
        window = (_time(window[0], "window"), _time(window[1], "window"))
    sample = req.get("sample")
    if sample is not None:
        sample = [_time(x, "sample") for x in _list(sample, "sample")]
    # все числа — точные дроби: в mpf они переводятся внутри relay_process,
    # при рабочей точности (раньше t_end-дробь давала TypeError)
    r = NL.relay_process(sch, relay, jumps, _time(req.get("t_end", 50), "t_end", positive=True),
                         order, s0, window, sample, dps)
    if not req.get("full", False):
        r["switches"] = r["switches"][:50]
        if r.get("err_switches"):
            r["err_switches"] = r["err_switches"][:50]
    return r


def cmd_quasi_roots(req, dps):
    """Корни квазимногочлена схемы при param = value, продолжением от param = 0.

    Параметр входит только в запаздывания и линейно (τ = c·A) — это
    проверяется. Ведутся count самых правых корней многочлена при A = 0.
    Через точку слияния корней путь обходит её в комплексной плоскости
    параметра (roots.quasi_root). err — радиус круга с ровно одним корнем
    (теорема Руше) плюс разность прогонов; None — оценки нет.
    """
    par = req.get("param", "A")
    base = dict(req.get("params", {}) or {})
    val = to_frac(_need(req, "value", "значение параметра"))
    if val <= 0:
        raise ValueError("value должно быть больше нуля")
    k = int(req.get("count", 2))
    if not 1 <= k <= MAX_DEG:
        raise ValueError(f"count должно быть от 1 до {MAX_DEG}")
    steps = int(req.get("steps", 200))
    if not 1 <= steps <= 10 ** 5:
        raise ValueError("steps должно быть от 1 до 100000")
    _need(req, "scheme")

    def terms_at(x):
        pp = dict(base)
        pp[par] = x
        return _scheme({"scheme": req["scheme"], "params": pp}).char_terms()

    tv, th, t0 = terms_at(val), terms_at(val / 2), terms_at(Fraction(0))
    # линейность по параметру: при val/2 те же многочлены, запаздывания вдвое меньше
    if (len(tv) != len(th) or any(pv != ph or tq != 2 * tqh for (pv, tq), (ph, tqh) in zip(tv, th))):
        raise ValueError(f"параметр {par} должен входить только в запаздывания и линейно (τ = c·{par})")
    fam = Rt.QuasiFamily([(p, t / val) for p, t in tv])
    if any(t != 0 for _p, t in t0) and len(t0) > 1:
        raise ValueError(f"при {par} = 0 остаются запаздывания: нужно τ = c·{par}")
    return {"roots": Rt.quasi_roots(fam, val, k, steps, dps)}


COMMANDS = {
    "scheme": cmd_scheme, "roots": cmd_roots, "routh": cmd_routh,
    "critical_gain": cmd_critical_gain, "freq": cmd_freq, "margins": cmd_margins,
    "peak": cmd_peak, "step": cmd_step, "integral": cmd_integral,
    "describing": cmd_describing, "harmonic": cmd_harmonic,
    "relay_process": cmd_relay_process, "quasi_roots": cmd_quasi_roots,
}


def _sp_compute(command, res):
    """Что считать ради S_p: вся команда или меньшая работа с тем же итогом."""
    if command == "routh":
        return lambda req, dps: {"hurwitz": Ro.hurwitz(_poly(req))}
    if command == "freq":
        # возмущение 10^-20 ветвь фазы не меняет: она берётся из ответа res
        near = [None if p["phi_deg"] is None else p["phi_deg"] * mp.pi / 180 for p in res["points"]]
        return lambda req, dps: cmd_freq(req, dps, near)
    return COMMANDS[command]


def run(command, req):
    if command not in COMMANDS:
        raise ValueError(f"неизвестная команда {command}; есть: {', '.join(COMMANDS)}")
    if not isinstance(req, dict):
        raise ValueError("запрос должен быть объектом JSON")
    dps = _dps(req)
    sp = Sn.mode(req, command)
    set_deadline(_timeout(req))
    try:
        res = COMMANDS[command](req, dps)
        if sp:
            res = Sn.attach(_sp_compute(command, res), command, req, res, sp)
    except KeyError as exc:
        raise ValueError(f"команда {command}: в запросе (или в его части: схема, звено, реле) "
                         f"нет поля {exc.args[0]!r}") from None
    finally:
        set_deadline(None)
    return jsonable(res, dps)
