"""Общие средства оракула: точность, перевод чисел, оценка погрешности.

Правило оценки погрешности. Каждая публичная функция считается дважды:
при рабочей точности dps + GUARD и при dps + GUARD + EXTRA знаков.
Значение берётся из второго прогона. Погрешность — модуль разности прогонов
плюс собственная оценка метода (радиус включения корня, оценка хвоста
интеграла и т. п.), но не меньше половины единицы dps-го знака:
|x|·10^-dps/2 (при x = 0 — 10^-dps/2), см. floor_err.
"""
from __future__ import annotations

import ast
import operator
from fractions import Fraction

from mpmath import mp, mpf, mpc

DEFAULT_DPS = 50
GUARD = 15
EXTRA = 20


# ---------------------------------------------------------------- числа

def to_frac(x, params: dict | None = None) -> Fraction:
    """Число из JSON в точную дробь.

    Строка '1.17' даёт ровно 117/100. Число float читается по своей
    кратчайшей десятичной записи (repr), то есть 1.17 тоже даёт 117/100.
    Строка может быть выражением с буквами-параметрами (A, B, C, D):
    '0.4*A + 1', '2/3'. Допускаются + - * / ** и скобки.
    """
    if isinstance(x, Fraction):
        return x
    if isinstance(x, bool):
        raise TypeError("логическое значение вместо числа")
    if isinstance(x, int):
        return Fraction(x)
    if isinstance(x, float):
        return Fraction(repr(x))
    if isinstance(x, str):
        s = x.strip().replace(",", ".")
        try:
            return Fraction(s)
        except ValueError:
            return _eval_expr(s, params or {})
    raise TypeError(f"не число: {x!r}")


_OPS = {
    ast.Add: operator.add, ast.Sub: operator.sub, ast.Mult: operator.mul,
    ast.Div: operator.truediv, ast.Pow: operator.pow,
}


def _eval_expr(s: str, params: dict) -> Fraction:
    tree = ast.parse(s, mode="eval")

    def ev(node):
        if isinstance(node, ast.Expression):
            return ev(node.body)
        if isinstance(node, ast.Constant) and isinstance(node.value, (int, float)):
            return to_frac(node.value)
        if isinstance(node, ast.Name):
            if node.id not in params:
                raise ValueError(f"параметр {node.id} не задан")
            return to_frac(params[node.id])
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.USub):
            return -ev(node.operand)
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.UAdd):
            return ev(node.operand)
        if isinstance(node, ast.BinOp) and type(node.op) in _OPS:
            a, b = ev(node.left), ev(node.right)
            if isinstance(node.op, ast.Pow):
                if b.denominator != 1:
                    raise ValueError("дробная степень не поддерживается")
                return a ** int(b)
            return _OPS[type(node.op)](a, b)
        raise ValueError(f"недопустимое выражение: {s!r}")

    return ev(tree)


def frac_to_mp(x):
    """Дробь (или число mpmath) в mpf при текущей точности."""
    if isinstance(x, Fraction):
        return mpf(x.numerator) / x.denominator
    if isinstance(x, (mpf, mpc)):
        return x
    if isinstance(x, int):
        return mpf(x)
    return mp.mpmathify(x)


def mpstr(x, dps: int | None = None) -> str:
    """Десятичная запись mpf с dps значащими цифрами."""
    d = dps or (mp.dps - GUARD)
    return mp.nstr(x, d, strip_zeros=False, min_fixed=-mp.inf, max_fixed=mp.inf) \
        if x != 0 else "0"


# ------------------------------------------------- оценка погрешности

def _leaf_err(a, b):
    if isinstance(a, (mpf, mpc)) and isinstance(b, (mpf, mpc)):
        return abs(a - b)
    if isinstance(a, Fraction) and isinstance(b, Fraction):
        return mpf(0) if a == b else abs(frac_to_mp(a) - frac_to_mp(b))
    return None


def _walk_err(a, b):
    """Разности двух прогонов по одинаковой структуре."""
    if isinstance(a, dict):
        return {k: _walk_err(a[k], b[k]) for k in a if k in b}
    if isinstance(a, (list, tuple)):
        if len(a) != len(b):
            return None
        return [_walk_err(x, y) for x, y in zip(a, b)]
    return _leaf_err(a, b)


def twice(fn, dps: int, *args, **kw):
    """Посчитать fn при двух точностях. Возвращает (результат, разности).

    Результат — из прогона с большей точностью. Разности имеют ту же
    структуру, что результат (None там, где лист не числовой).
    """
    with mp.workdps(dps + GUARD):
        r1 = fn(*args, **kw)
    with mp.workdps(dps + GUARD + EXTRA):
        r2 = fn(*args, **kw)
    return r2, _walk_err(r1, r2)


def floor_err(value, err, dps: int):
    """Погрешность не меньше половины единицы dps-го знака."""
    with mp.workdps(dps + GUARD):
        e = mpf(err) if err is not None else mpf(0)
        base = abs(value) if value != 0 else mpf(1)
        return max(e, base * mpf(10) ** (-dps) / 2)


# ------------------------------------------- корневые сравнения

def round_key(z, digits: int = 20):
    """Ключ сортировки комплексных чисел, устойчивый к последним знакам."""
    z = mpc(z)
    return (float(mp.nstr(z.real, digits)) if z.real != 0 else 0.0,
            float(mp.nstr(z.imag, digits)) if z.imag != 0 else 0.0)
