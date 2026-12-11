"""Сборка схемы CONTROL: характеристический многочлен D, каналы h, x, Φ.

Схема (вывод — в README, раздел «Схема»):

    f --(+)--> e --(+)--> [R] --> u --> [W] --> y
         ^ -             ^ -              |
         |               +------[G]<------+ (вход G — u, вход W)
         +-------[H]<---------------------+ (вход H — y)

e = f − H·y; вход R равен e − G·u; u = R·(e − G·u); y = W·u.
Отсюда u = R e/(1 + RG), y = RW e/(1 + RG) и

    Φ = y/f = RW / (1 + RG + RWH),
    E = e/f = (1 + RG) / (1 + RG + RWH).

Звено — дробь n/d, возможно с множителем e^{−τp}. Без запаздываний
характеристический многочлен

    D = dR dW dH dG + nR nG dW dH + nR nW nH dG.

Разомкнутая система:
  в точке h (разрыв главной обратной связи после H):
      Wh = H R W / (1 + R G) = nH nR nW dG / (dR dG dW dH + nR nG dW dH);
  в точке x (разрыв после R, до сумматора с местной связью и до W):
      Wx = R (H W + G) = nR (nH nW dG + nG dW dH) / (dR dW dH dG).
В обоих случаях 1 + Wраз = D / (знаменатель Wраз): корни те же.

Нелинейность N стоит между R и W (порядок «R») или первой (порядок «N»);
при N = 1 схема линейна. Для гармонической линеаризации N видит линейную
часть Wx (вывод: вход N равен −R (HW + G) · выход N при f = 0).
"""
from __future__ import annotations

from dataclasses import dataclass, field
from fractions import Fraction

from mpmath import mp, mpc

from . import poly as P
from .common import to_frac, frac_to_mp


@dataclass
class Link:
    """Звено: k · num(p)/den(p) · e^{−τp}. Коэффициенты — дроби, по убыванию."""
    num: list = field(default_factory=lambda: [Fraction(1)])
    den: list = field(default_factory=lambda: [Fraction(1)])
    tau: Fraction = Fraction(0)

    @staticmethod
    def from_json(d, params=None):
        if d is None:
            return None
        if isinstance(d, (int, float, str)) and not isinstance(d, bool):
            return Link([to_frac(d, params)], [Fraction(1)], Fraction(0))
        if not isinstance(d, dict):
            raise ValueError(f"звено должно быть числом или объектом {{num, den, …}}, получено {d!r:.60}")
        for key in ("num", "den"):
            if key in d and not isinstance(d[key], list):
                raise ValueError(f"звено: поле «{key}» должно быть списком коэффициентов")
        for key in ("num_factors", "den_factors"):
            if key in d and not (isinstance(d[key], list) and all(isinstance(f, list) for f in d[key])):
                raise ValueError(f"звено: поле «{key}» должно быть списком списков коэффициентов")
        k = to_frac(d.get("k", 1), params)
        num = P.frac(d.get("num", [1]), params)
        den = P.frac(d.get("den", [1]), params)
        if "num_factors" in d:
            num = P.prod([P.frac(f, params) for f in d["num_factors"]])
        if "den_factors" in d:
            den = P.prod([P.frac(f, params) for f in d["den_factors"]])
        num = P.scale(num, k)
        if P.is_zero(den):
            raise ValueError("знаменатель звена равен нулю")
        tau = to_frac(d.get("tau", 0), params)
        if tau < 0:
            raise ValueError("запаздывание τ не может быть отрицательным")
        return Link(num, den, tau)

    @staticmethod
    def gain(k):
        return Link([Fraction(k)], [Fraction(1)], Fraction(0))

    def is_zero(self):
        return P.is_zero(self.num)

    def value(self, s):
        return (P.evalp(P.to_mp(self.num), s) / P.evalp(P.to_mp(self.den), s)
                * mp.exp(-frac_to_mp(self.tau) * s))

    def to_json(self):
        return {"num": P.fmt(self.num), "den": P.fmt(self.den), "tau": str(self.tau)}


@dataclass
class QuasiRational:
    """Отношение квазимногочленов: sum N_k e^{−a_k p} / sum D_k e^{−b_k p}."""
    num: list  # [(poly, tau)]
    den: list  # [(poly, tau)]

    def simplify(self):
        self.num = _collect(self.num)
        self.den = _collect(self.den)
        return self

    def is_rational_delay(self):
        """Один член в числителе и в знаменателе: N/D · e^{−τp}."""
        return len(self.num) == 1 and len(self.den) == 1

    def as_rational_delay(self):
        (n, a), (d, b) = self.num[0], self.den[0]
        return n, d, a - b

    def value(self, s):
        nv = sum((P.evalp(P.to_mp(p), s) * mp.exp(-frac_to_mp(t) * s) for p, t in self.num), mpc(0))
        dv = sum((P.evalp(P.to_mp(p), s) * mp.exp(-frac_to_mp(t) * s) for p, t in self.den), mpc(0))
        return nv / dv

    def to_json(self):
        return {"num": [{"poly": P.fmt(p), "tau": str(t)} for p, t in self.num],
                "den": [{"poly": P.fmt(p), "tau": str(t)} for p, t in self.den]}


def _collect(terms):
    """Сложить члены с одинаковым запаздыванием, убрать нулевые."""
    acc = {}
    for p, t in terms:
        acc[t] = P.add(acc.get(t, [Fraction(0)]), p)
    out = [(p, t) for t, p in sorted(acc.items()) if not P.is_zero(p)]
    return out or [([Fraction(0)], Fraction(0))]


class Scheme:
    """Линейная схема CONTROL из звеньев W, R, H, G.

    По умолчанию R = 1, H = 1, G = 0 (как в задании CONTROL по умолчанию).
    """

    def __init__(self, W, R=None, H=None, G=None):
        self.W = W
        self.R = R if R is not None else Link.gain(1)
        self.H = H if H is not None else Link.gain(1)
        self.G = G if G is not None else Link.gain(0)

    @staticmethod
    def from_json(d, params=None):
        if not isinstance(d, dict) or "W" not in d:
            raise ValueError("в схеме нет звена W (объект): {\"W\": {\"num\": […], \"den\": […]}, …}")
        unknown = set(d) - {"W", "R", "H", "G"}
        if unknown:
            raise ValueError(f"в схеме неизвестные звенья: {', '.join(sorted(unknown))}; есть W, R, H, G")
        return Scheme(Link.from_json(d["W"], params),
                      Link.from_json(d.get("R"), params),
                      Link.from_json(d.get("H"), params),
                      Link.from_json(d.get("G"), params))

    def has_delay(self):
        return any(l.tau != 0 and not l.is_zero() for l in (self.W, self.R, self.H, self.G))

    # --- характеристический квазимногочлен
    def char_terms(self):
        W, R, H, G = self.W, self.R, self.H, self.G
        t0 = P.prod([R.den, W.den, H.den, G.den])
        t1 = P.prod([R.num, G.num, W.den, H.den])
        t2 = P.prod([R.num, W.num, H.num, G.den])
        return _collect([(t0, Fraction(0)), (t1, R.tau + G.tau), (t2, R.tau + W.tau + H.tau)])

    def D(self):
        """Характеристический многочлен (только без запаздываний)."""
        terms = self.char_terms()
        if len(terms) > 1 or terms[0][1] != 0:
            raise ValueError("в схеме есть запаздывание: D — квазимногочлен, см. char_terms()")
        return terms[0][0]

    # --- замкнутая система
    def phi(self):
        """Φ = y/f как QuasiRational."""
        W, R, H, G = self.W, self.R, self.H, self.G
        num = P.prod([R.num, W.num, H.den, G.den])
        return QuasiRational([(num, R.tau + W.tau)], self.char_terms()).simplify()

    def err(self):
        """E = e/f = (1 + RG)/(1 + RG + RWH)."""
        W, R, H, G = self.W, self.R, self.H, self.G
        a = P.prod([W.den, H.den, R.den, G.den])
        b = P.prod([W.den, H.den, R.num, G.num])
        return QuasiRational([(a, Fraction(0)), (b, R.tau + G.tau)], self.char_terms()).simplify()

    # --- разомкнутая система
    def open_h(self):
        W, R, H, G = self.W, self.R, self.H, self.G
        num = P.prod([H.num, R.num, W.num, G.den])
        den = [(P.prod([R.den, G.den, W.den, H.den]), Fraction(0)),
               (P.prod([R.num, G.num, W.den, H.den]), R.tau + G.tau)]
        return QuasiRational([(num, H.tau + R.tau + W.tau)], den).simplify()

    def open_x(self):
        W, R, H, G = self.W, self.R, self.H, self.G
        n1 = P.prod([R.num, H.num, W.num, G.den])
        n2 = P.prod([R.num, G.num, W.den, H.den])
        den = P.prod([R.den, W.den, H.den, G.den])
        return QuasiRational([(n1, R.tau + H.tau + W.tau), (n2, R.tau + G.tau)],
                             [(den, Fraction(0))]).simplify()

    def to_json(self):
        out = {"char_terms": [{"poly": P.fmt(p), "tau": str(t)} for p, t in self.char_terms()],
               "phi": self.phi().to_json(), "err": self.err().to_json(),
               "open_h": self.open_h().to_json(), "open_x": self.open_x().to_json()}
        if not self.has_delay():
            out["D"] = P.fmt(self.D())
        return out


def rational_of(q: QuasiRational):
    """(num, den, tau) для QuasiRational вида N/D e^{−τp}; иначе ошибка."""
    if not q.is_rational_delay():
        raise ValueError("передаточная функция не сводится к N/D·e^{−τp}")
    return q.as_rational_delay()
