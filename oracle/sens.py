"""Чувствительность S_p к входным числам (ОД-2, ПД-4 tolerances.md).

    S_p(x) = Σ_i |∂x/∂p_i|·|p_i| = Σ_i |∂x/∂ ln p_i|,

p_i — числа запроса: коэффициенты звеньев, буквы (params), запаздывания,
частоты ω, моменты t, верхний предел T интеграла, Δ трубки. Нулевые числа
вклада не дают.

Метод (ПД-4) — центральная разность: p_i умножается на 1 ± 10^-20, та же
команда считается при 50 знаках рабочей точности, производная по ln p_i —
(x₊ − x₋)/(2·10^-20). Возмущённое число — точная дробь.

Существование производной проверяется по тем же трём значениям. Разность
односторонних производных d₂ = (x₊ − 2x₀ + x₋)/δ у гладкой величины порядка
δ·x″, то есть почти нуль. Если d₂ не мала, счёт повторяется при δ = 10^-40 и
100 знаках. По росту d₂ видно, что это:
  d₂ упала (∝ δ)     — величина гладкая, но рядом особенность: берётся
                       значение второго прохода;
  d₂ не изменилась   — излом: сменился активный экстремум (kink);
  d₂ выросла как δ^(α−1), 0 < α < 1 — корневая особенность: кратный корень,
                       касание (branch_point);
  d₂ выросла как 1/δ — скачок (jump).
Если при возмущении меняется число значений (касание уровня: корней два или
ни одного) или значение пропадает — structure. Тогда вместо числа выдаётся
{"undefined": код, "message": …, "input": вход, на котором это видно}.

Производная берётся по каждому входу отдельно. Излом или распад кратного
корня, который виден только при одновременном изменении нескольких входов, не
обнаруживается.

Работа ограничена числом шагов (common.work_limit), а не временем: при
превышении оставшиеся S_p помечаются not_computed, основной ответ выдаётся.
"""
from __future__ import annotations

import ast
from dataclasses import dataclass, field
from fractions import Fraction

from mpmath import mp, mpf, mpc

from . import poly as P
from .common import (GUARD, _DEC, _RAT, WorkLimit, check_deadline, frac_to_mp, single_run,
                     to_frac, work_left, work_limit)

# (показатель шага δ = 10^-k, рабочая точность, знаков)
PASS1 = (20, 50)        # ПД-4
PASS2 = (40, 100)       # только там, где первый проход не подтвердил гладкость
SMOOTH = mpf("1e-4")    # гладко: |d₂| ≤ SMOOTH·|d₁| …
FLOOR = mpf("1e-12")    # … или |d₂| ≤ FLOOR·масштаб величины (шум счёта)
NOISE = mpf("1e-20")    # |d₁| ≤ NOISE·масштаб — шум (около 10^-50/δ), пишется 0
OUT_DIGITS = 10         # знаков S_p в ответе
MAX_STEPS = 60000       # предел работы на S_p одного запроса (поле sp_steps)

COMMANDS = ("scheme", "roots", "routh", "freq", "margins", "peak", "step", "integral",
            "critical_gain")

MESSAGES = {
    "multiple_root": "кратный корень: при возмущении входа он распадается, производной нет",
    "kink": "излом: сменилась активная ветвь min или max либо модуль проходит через "
            "нуль, односторонние производные разные",
    "branch_point": "корневая особенность (кратный корень или касание): производная бесконечна",
    "jump": "разрыв: малое возмущение входа меняет величину скачком",
    "structure": "при возмущении входа меняется число значений или величина пропадает "
                 "(касание, кратный корень)",
    "infinite": "значение бесконечно",
    "not_computed": "S_p не посчитана",
    "unresolved": "гладкость не подтверждена и при шаге 1e-40",
}


# ------------------------------------------------------------- режим

def mode(req, command):
    """Значение ключа «sp»: None (выключено), 'inexact' (true) или 'all'."""
    v = req.get("sp", False)
    if v is None or v is False:
        return None
    if v is not True and v != "all":
        raise ValueError(f"sp = {v!r}: допустимо true, false или \"all\"")
    if command not in COMMANDS:
        raise ValueError(f"S_p для команды {command} не выдаётся; есть: {', '.join(COMMANDS)}")
    n = req.get("sp_steps", MAX_STEPS)
    if isinstance(n, bool) or not isinstance(n, int) or n < 1:
        raise ValueError(f"sp_steps = {n!r}: нужно целое число шагов больше нуля")
    return "all" if v == "all" else "inexact"


def _own(x):
    """Копия запроса без общих ссылок. copy.deepcopy их сохраняет: если один
    список Python стоит в запросе дважды, возмущались бы сразу оба места."""
    if isinstance(x, dict):
        return {k: _own(v) for k, v in x.items()}
    return [_own(v) for v in x] if isinstance(x, (list, tuple)) else x


# ------------------------------------------------------- входные числа

@dataclass
class Input:
    """Одно входное число (или все ω, все моменты разом: каждая точка
    ответа зависит только от своей ω)."""
    label: str
    values: list                          # дроби
    put: object = field(repr=False)       # put(req, множитель) — изменить копию запроса


def is_exact(q):
    """Число точно представимо в f64 (значит, и в Extended)."""
    try:
        return Fraction(float(q)) == q
    except OverflowError:
        return False


def _get(obj, path):
    for k in path:
        obj = obj[k]
    return obj


def _set(obj, path, val):
    _get(obj, path[:-1])[path[-1]] = val


def _label(path):
    s = str(path[0])
    for k in path[1:]:
        s += f"[{k}]" if isinstance(k, int) else f".{k}"
    return s


def _constants(s):
    """Числа выражения: (начало, конец, дробь). Показатели степеней не входят:
    это целые, часть формулы, а не данные."""
    out = []

    def walk(node):
        if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Pow):
            walk(node.left)
            return
        if isinstance(node, ast.Constant):
            out.append((node.col_offset, node.end_col_offset, to_frac(node.value)))
            return
        for ch in ast.iter_child_nodes(node):
            walk(ch)

    walk(ast.parse(s, mode="eval").body)
    return out


def _leaf_inputs(x, path):
    """Входы одного числового поля: само число или числа выражения."""
    if isinstance(x, str):
        s = x.strip().replace(",", ".")
        if not (_DEC.match(s) or _RAT.match(s)):
            out = []
            raw = s.encode()              # ast даёт смещения в байтах UTF-8
            for a, b, q in _constants(s):
                pre, num, post = (x.decode() for x in (raw[:a], raw[a:b], raw[b:]))

                def put(req, m, pre=pre, post=post, q=q):
                    v = q * m
                    _set(req, path, f"{pre}({v.numerator}/{v.denominator}){post}")
                out.append(Input(f"{_label(path)}: {num} в «{s}»", [q], put))
            return out
    q = to_frac(x)
    # звено, заданное числом, — усиление {"k": число}
    link = path[0] == "link" and len(path) == 1 or path[0] == "scheme" and len(path) == 2

    def put(req, m):
        _set(req, path, {"k": q * m} if link else q * m)
    return [Input(_label(path), [q], put)]


def _walk(x, path):
    if isinstance(x, dict):
        return [i for k, v in x.items() for i in _walk(v, path + (k,))]
    if isinstance(x, list):
        return [i for k, v in enumerate(x) for i in _walk(v, path + (k,))]
    return [] if x is None else _leaf_inputs(x, path)


def _group_input(name, xs, keep):
    """Все ω (или моменты) одним входом; keep — какие из них возмущаются."""
    qs = [to_frac(x) for x in xs]

    def put(req, m):
        req[name] = [q * m if keep(q) else q for q in qs]
    return Input(name, [q for q in qs if keep(q)], put)


def inputs(req, command, how):
    """(учтённые входы, метки исключённых). Исключаются нули (вклад 0) и при
    how = 'inexact' — числа, точные в f64: по ПД-2 они в паре Б одинаковы у
    обеих сторон."""
    keep = (lambda q: q != 0) if how == "all" else (lambda q: q != 0 and not is_exact(q))
    found = []
    for key in ("scheme", "link", "num", "den", "tau", "poly", "params"):
        if req.get(key) is not None:
            found += _walk(req[key], (key,))
    if command == "critical_gain":        # сам параметр K — искомое
        found = [i for i in found if i.label != f"params.{req.get('param', 'A')}"]
    if command == "step":
        found += _leaf_inputs(req.get("band", "0.05"), ("band",))
    if command == "integral" and req.get("T") is not None:
        found += _leaf_inputs(req["T"], ("T",))
    used = [i for i in found if keep(i.values[0])]
    skipped = [i.label for i in found if i.values[0] != 0 and not keep(i.values[0])]
    name = {"freq": "omega", "step": "times"}.get(command)
    if name and req.get(name):
        g = _group_input(name, req[name], keep)
        if g.values:
            used.append(g)
        if any(q != 0 and not keep(q) for q in map(to_frac, req[name])):
            skipped.append(f"{name}: точные в f64")
    return used, skipped


# ------------------------------------------------- величины ответа

@dataclass
class Item:
    """Элемент списка, который сопоставляется по положению (корень, частота)."""
    pos: object
    vals: dict                            # поле -> (значение, масштаб)
    mult: int = 1


def _lam_bound(req):
    """Оценка сверху max|z| корней знаменателя Φ (Фудзивара): масштаб w(t)."""
    from .cli import step_tf
    d = P.trim(P.frac(step_tf(req)[1]))
    if P.deg(d) < 1:
        return mpf(1)
    return 2 * max(mp.root(abs(frac_to_mp(c / d[0])), k) for k, c in enumerate(d) if k) or mpf(1)


def _deg_bound(sch):
    """Степень многочленов схемы, если ничего не сократилось: до неё они
    дополняются нулями, чтобы был виден и пропавший старший коэффициент."""
    def deg(link, key):
        if key + "_factors" in link:
            return sum(len(f) - 1 for f in link[key + "_factors"])
        return len(link.get(key, [1])) - 1
    return sum(max(deg(x, "num"), deg(x, "den")) for x in sch.values() if isinstance(x, dict))


def _scheme_parts(r):
    """{(канал, часть): список {"poly", "tau"}} ответа scheme."""
    out = {("char_terms",): r["char_terms"]}
    for ch in ("phi", "err", "open_h", "open_x"):
        for part in ("num", "den"):
            out[(ch, part)] = r[ch][part]
    return out


def _pick(d, keys, scale=0):
    """{ключ: (значение, масштаб)}; масштаб нужен величинам около нуля."""
    return {k: (d[k], scale) for k in keys if d.get(k) is not None}


def collect(command, r, lam=1, deg=0):
    """Ответ команды → (скаляры, списки). Скаляры — {ключ: (значение,
    масштаб)}, списки — {имя: [Item, …]}. lam — масштаб |z| для w(t) (step),
    deg — степень, до которой дополняются многочлены (scheme)."""
    if command == "scheme":
        ls = {}
        for name, terms in _scheme_parts(r).items():
            ls[name] = its = []
            for t in terms:
                cs = [Fraction(c) for c in reversed(t["poly"])]
                cs += [Fraction(0)] * (deg + 1 - len(cs))
                tau = Fraction(t["tau"])
                its.append(Item(frac_to_mp(tau), {**{i: (c, 0) for i, c in enumerate(cs)},
                                                  "tau": (tau, 0)}))
        return {}, ls
    if command == "routh":
        # число определителей — в ключе: при смене степени это другие величины
        n = len(r["hurwitz"])
        return {("hurwitz", n, k): (x, 0) for k, x in enumerate(r["hurwitz"])}, {}
    if command == "roots":
        its = [Item(d["z"], {"z": (d["z"], 0), "re": (d["z"].real, abs(d["z"])),
                             "im": (d["z"].imag, abs(d["z"]))}, d["mult"]) for d in r["roots"]]
        return _pick(r, ("eta", "mu")), {"roots": its}
    if command == "freq":
        sc = {}
        for i, p in enumerate(r["points"]):
            for k, s in (("U", p["A"]), ("V", p["A"]), ("A", 0), ("L", 1), ("phi_deg", 180)):
                if p[k] is not None:
                    sc[(i, k)] = (p[k], s)
        return sc, {}
    if command == "margins":
        sc = {**_pick(r, ("phase_margin_deg",), 180), **_pick(r, ("gain_margin",)),
              **_pick(r, ("gain_margin_db",), 1)}
        cr = r["crossover"]
        if cr:
            sc.update(_pick(r, ("tau_cr", "tau_cr_total"), mp.pi / cr[0]["omega"]))
        return sc, {
            "crossover": [Item(d["omega"], {**_pick(d, ("omega",)),
                                            **_pick(d, ("phi_deg", "phase_margin_deg"), 180)})
                          for d in cr],
            "phase_crossover": [Item(d["omega"], {**_pick(d, ("omega", "A", "gain_margin")),
                                                  **_pick(d, ("gain_margin_db",), 1)})
                                for d in r["phase_crossover"]]}
    if command == "peak":
        ls = {k: [Item(w, {"": (w, 0)}) for w in r[k]]
              for k in ("bandwidth_all", "omega_poles") if r.get(k) is not None}
        if r.get("local_maxima") is not None:
            ls["local_maxima"] = [Item(d["omega"], _pick(d, ("omega", "A")))
                                  for d in r["local_maxima"]]
        return _pick(r, ("A0", "Amax", "omega_r", "M", "bandwidth")), ls
    if command == "step":
        # h и w — суммы вычетов: у нуля остаётся шум порядка |y∞|·10^-50, а у w —
        # ещё в |z| раз больше
        y = abs(r.get("y_inf") or 1)
        sc = {**_pick(r, ("y_inf", "h_max", "t_max", "t_r", "eta", "mu")),
              **_pick(r, ("h0",), y), **_pick(r, ("sigma",), 100)}
        cur = r.get("curve") or []
        for k, low in (("h", y), ("w", y * lam)):
            top = max((abs(c[k]) for c in cur), default=0)
            top = max(top, low)
            sc.update({(i, k): (c[k], top) for i, c in enumerate(cur)})
        return sc, {}
    if command == "integral":
        return _pick(r, ("I1", "I2", "s_inf")), {}
    if command == "critical_gain":
        ws = r.get("omega_cr")
        return _pick(r, ("k_cr",)), \
            {} if ws is None else {"omega_cr": [Item(w, {"": (w, 0)}) for w in ws]}
    raise ValueError(command)


def _flat(sc, ls):
    out = dict(sc)
    for name, its in ls.items():
        for i, it in enumerate(its):
            out.update({(name, i, k): v for k, v in it.vals.items()})
    return out


def _radii(base):
    """Треть расстояния до ближайшего соседа; у одиночки — треть модуля."""
    pos = [it.pos for it in base]
    out = []
    for i, p in enumerate(pos):
        d = [abs(p - q) for j, q in enumerate(pos) if j != i]
        out.append((min(d) if d else max(abs(p), mpf(10) ** -9)) / 3)
    return out


def _merge(near):
    """Члены квазимногочлена, у которых запаздывания были равны и разошлись:
    коэффициенты складываются, общего запаздывания больше нет."""
    return Item(near[0].pos, {k: (sum(o.vals[k][0] for o in near), 0)
                              for k in near[0].vals if k != "tau"})


def _match(base, other):
    """Для каждого элемента base — элемент other рядом с ним. None, если рядом
    не ровно один элемент той же кратности (корень распался или пропал)."""
    out = []
    for it, rad in zip(base, _radii(base)):
        near = [o for o in other if abs(o.pos - it.pos) <= rad]
        if len(near) > 1 and "tau" in it.vals:
            near = [_merge(near)]
        out.append(near[0] if len(near) == 1 and near[0].mult == it.mult else None)
    return out


def _flat_like(base_ls, sc, ls):
    out = dict(sc)
    for name, its in base_ls.items():
        now = ls.get(name, [])
        if any("tau" in o.vals and any(c for k, (c, _s) in o.vals.items() if k != "tau")
               and all(abs(o.pos - it.pos) > rad for it, rad in zip(its, _radii(its))) for o in now):
            continue    # член квазимногочлена, который у невозмущённой схемы сократился весь
        for i, o in enumerate(_match(its, now)):
            if o is not None:
                out.update({(name, i, k): v for k, v in o.vals.items()})
    return out


# ------------------------------------------------------ разности

def _num(x):
    return frac_to_mp(x) if isinstance(x, Fraction) else x


def _is_inf(x):
    return isinstance(x, mpf) and not mp.isfinite(x)


class _Pass:
    """Проход центральных разностей с шагом 10^-k при digits знаках."""

    def __init__(self, compute, command, req, step):
        self.k, self.digits = step
        self.compute, self.command, self.req = compute, command, req
        self.delta = Fraction(1, 10 ** self.k)
        self.extra = {}
        if command == "step":
            self.extra["lam"] = _lam_bound(req)
        if command == "scheme":
            self.extra["deg"] = _deg_bound(req["scheme"])
        self.sc, self.ls = self.eval(req)
        self.base = _flat(self.sc, self.ls)

    def eval(self, req):
        check_deadline()
        with single_run():
            r = self.compute(req, self.digits - GUARD)
        with mp.workdps(self.digits + GUARD):
            return collect(self.command, r, **self.extra)

    def shifted(self, inp, sign):
        req = _own(self.req)
        inp.put(req, 1 + sign * self.delta)
        return _flat_like(self.ls, *self.eval(req))

    def diff(self, inp, keys):
        """{ключ: (d₁, d₂, гладко)}; d₂ = None — значение пропало.
        Ошибка команды на возмущённом входе — строка с её текстом."""
        try:
            hi, lo = self.shifted(inp, 1), self.shifted(inp, -1)
        except (TimeoutError, WorkLimit):
            raise
        except Exception as exc:
            return "возмущённый вход: " + (str(exc) or type(exc).__name__)
        out = {}
        with mp.workdps(self.digits + GUARD):
            dm = frac_to_mp(self.delta)
            for key in keys:
                x0, scale = self.base[key]
                if key not in hi or key not in lo:
                    out[key] = (None, None, False)
                    continue
                x0, xp, xm = _num(x0), _num(hi[key][0]), _num(lo[key][0])
                if _is_inf(xp) or _is_inf(xm):
                    out[key] = (None, None, False)
                    continue
                d1 = abs(xp - xm) / (2 * dm)
                d2 = abs(xp - 2 * x0 + xm) / dm
                size = max(abs(x0), abs(scale))
                ok = d2 <= max(SMOOTH * d1, FLOOR * size)
                out[key] = (d1 if d1 > NOISE * size else mpf(0), d2, ok)
        return out


def _kind(d2_a, d2_b):
    """Вид особенности по росту d₂ при уменьшении δ в 10^20 раз."""
    if d2_a is None or d2_b is None:
        return "structure"
    if d2_a == 0:
        return "unresolved"
    g = d2_b / d2_a
    if g > mpf(10) ** 18:
        return "jump"
    if g > 1000:
        return "branch_point"
    return "kink" if g > mpf("0.001") else "unresolved"


def _undefined(code, label=None, detail=None):
    out = {"undefined": code, "message": MESSAGES[code] + (f" ({detail})" if detail else "")}
    if label is not None:
        out["input"] = label
    return out


def _reason(exc, steps):
    if isinstance(exc, WorkLimit):
        return f"превышен предел работы {steps} шагов (поле sp_steps)"
    if isinstance(exc, TimeoutError):
        return "истёк предел времени (поле timeout)"
    return str(exc) or type(exc).__name__


def sensitivities(compute, command, req, used, base):
    """S_p всех величин ответа команды по входам used.

    compute(req, dps) — команда, base — (скаляры, списки) готового ответа.
    Возвращает (sp, by_group, списки базового прохода, истрачено шагов):
    sp — {ключ: mpf или пометка}, by_group — вклад общего входа ω (или
    моментов t) в S_p. Если счёт прерван пределом работы или времени,
    оставшиеся величины помечены not_computed."""
    steps = req.get("sp_steps", MAX_STEPS)
    state = {"total": {k: mpf(0) for k in _flat(*base)}, "bad": {}, "group": {}, "ls": base[1]}
    with work_limit(steps):
        try:
            _accumulate(compute, command, req, used, state)
        except (TimeoutError, WorkLimit, ArithmeticError, ValueError, RuntimeError,
                mp.NoConvergence) as exc:
            why = _reason(exc, steps)
            for k in state["total"]:
                state["bad"].setdefault(k, _undefined("not_computed", None, why))
        spent = steps - max(work_left(), 0)
    state["total"].update(state["bad"])
    return state["total"], state["group"], state["ls"], spent


def _accumulate(compute, command, req, used, state):
    """Проходы разностей по входам; итоги — в state."""
    bad, group = state["bad"], state["group"]
    first = _Pass(compute, command, req, PASS1)
    second = None
    for key, (x, _s) in first.base.items():
        if _is_inf(x):
            bad[key] = _undefined("infinite")
    total = {k: mpf(0) for k in first.base}
    state["total"], state["ls"] = total, first.ls
    for inp in used:
        keys = [k for k in total if k not in bad]
        if not keys:
            break
        res = first.diff(inp, keys)
        if isinstance(res, str):
            bad.update({k: _undefined("not_computed", inp.label, res) for k in keys})
            break
        rough = []
        for k in keys:
            if res[k][2]:
                continue
            # кратность корня известна точно: второй проход не нужен
            if isinstance(k, tuple) and len(k) == 3 and k[0] in first.ls and first.ls[k[0]][k[1]].mult > 1 \
                    and res[k][1] is None:
                bad[k] = _undefined("multiple_root", inp.label)
            else:
                rough.append(k)
        if rough:
            second = second or _Pass(compute, command, req, PASS2)
            # элементы списков двух проходов — одни и те же корни, но порядок
            # мог смениться: ключ второго прохода ищется по положению
            alias = _alias(first, second)
            res2 = second.diff(inp, [alias[k] for k in rough if alias.get(k) in second.base])
            for k in rough:
                if isinstance(res2, str):
                    bad[k] = _undefined("not_computed", inp.label, res2)
                    continue
                d1, d2, ok = res2.get(alias.get(k), (None, None, False))
                if ok:
                    res[k] = (d1, d2, True)
                else:
                    bad[k] = _undefined(_kind(res[k][1], d2), inp.label)
        with mp.workdps(PASS1[1]):
            for k in keys:
                if k not in bad:
                    total[k] += res[k][0]
                    if inp.label in ("omega", "times"):
                        group[k] = res[k][0]


def _alias(a, b):
    """Ключи прохода a → ключи прохода b."""
    out = {k: k for k in a.sc}
    for name, its in a.ls.items():
        for i, o in enumerate(_match(its, b.ls.get(name, []))):
            if o is not None:
                j = next(j for j, x in enumerate(b.ls[name]) if x is o)
                out.update({(name, i, f): (name, j, f) for f in its[i].vals})
    return out


# ------------------------------------------------------ запись в ответ

def _out(v):
    return v if isinstance(v, dict) else mp.nstr(v, OUT_DIGITS)


def attach(compute, command, req, res, how):
    """Дописать S_p в ответ команды: поля sp_* рядом с err_*, прежние поля не
    меняются. sp_info — какие входы учтены."""
    req = _own(req)
    used, skipped = inputs(req, command, how)
    extra = {"deg": _deg_bound(req["scheme"])} if command == "scheme" else {}
    base = collect(command, res, **extra)
    res_ls = base[1]
    sp, group, ls, spent = sensitivities(compute, command, req, used, base)
    if command == "scheme":
        _attach_scheme(res, sp)
        res_ls = {}
    if command == "routh":
        res["sp_hurwitz"] = [_out(v) for _k, v in sorted(sp.items())]
        sp = {}
    for key, v in sp.items():
        if isinstance(key, str):
            res["sp_" + key] = _out(v)
        elif len(key) == 2 and command == "freq":
            i, k = key
            p = res["points"][i]
            p.setdefault("sp", {})[k] = _out(v)
            if not isinstance(v, dict):
                p.setdefault("sp_by_omega", {})[k] = _out(group.get(key, mpf(0)))
        elif len(key) == 2:
            res["curve"][key[0]]["sp_" + key[1]] = _out(v)
    for name, its in res_ls.items():
        # порядок близких элементов при другой точности мог смениться
        near = [min(range(len(ls[name])), key=lambda j: abs(ls[name][j].pos - it.pos), default=None)
                for it in its] if ls.get(name) else []
        plain = []
        for i, j in enumerate(near):
            for f in its[i].vals:
                v = _out(sp[(name, j, f)])
                if f == "":
                    plain.append(v)
                else:
                    res[name][i]["sp" if f == "z" else "sp_" + f] = v
        if name in ("bandwidth_all", "omega_poles", "omega_cr"):
            res["sp_" + name] = plain
    res["sp_info"] = {"mode": how, "inputs": [i.label for i in used], "excluded": skipped,
                      "rel_step": f"1e-{PASS1[0]}", "digits": PASS1[1], "steps": spent}
    return res


def _attach_scheme(res, sp):
    """Рядом с «poly» и «tau» каждого члена — «sp» (по коэффициентам) и
    «sp_tau». Коэффициент выше степени poly сократился до нуля точно; если
    его S_p не нуль, она пишется в «sp_higher»: {степень p: S_p}."""
    for name, terms in _scheme_parts(res).items():
        for i, t in enumerate(terms):
            n = len(t["poly"])
            cs = {k: sp[(name, i, k)] for nm, j, k in sp if nm == name and j == i and k != "tau"}
            t["sp"] = [_out(cs[k]) for k in range(n - 1, -1, -1)]
            t["sp_tau"] = _out(sp[(name, i, "tau")])
            high = {str(k): _out(v) for k, v in cs.items() if k >= n and v != 0}
            if high:
                t["sp_higher"] = high
    if "D" in res:
        one = res["char_terms"][0]
        res["sp_D"] = list(one["sp"])
        if "sp_higher" in one:
            res["sp_D_higher"] = dict(one["sp_higher"])
