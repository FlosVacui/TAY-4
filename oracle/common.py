"""Общие средства оракула: точность, перевод чисел, оценка погрешности.

Правило оценки погрешности. Каждая публичная функция считается дважды:
при рабочей точности dps + GUARD и при dps + GUARD + EXTRA знаков.
Значение берётся из второго прогона. Погрешность — модуль разности прогонов
плюс собственная оценка метода (радиус включения корня, оценка хвоста
интеграла и т. п.) плюс половина единицы последнего знака числа, как оно
печатается в ответе (dps значащих цифр), см. floor_err. Так err покрывает
и ошибку счёта, и округление напечатанного числа.

Входные числа переводятся в mpf только при рабочей точности (внутри
twice), из точной дроби: frac_to_mp(Fraction). Перевод при 15 знаках
(mp.dps по умолчанию) вне twice — ошибка: число теряет точность до 10^-16.

Проверка входа: to_frac ограничивает размер чисел (MAX_DIGITS цифр в
числителе и знаменателе, показатель до MAX_EXP); check_deadline — общее
ограничение времени счёта (set_deadline задаёт его в cli.run).
"""
from __future__ import annotations

import ast
import operator
import re
import time
from contextlib import contextmanager
from fractions import Fraction

from mpmath import mp, mpf, mpc

DEFAULT_DPS = 50
GUARD = 15
EXTRA = 20

# пределы входа
MIN_DPS, MAX_DPS = 5, 2000
MAX_DIGITS = 4000     # цифр в числителе и в знаменателе входного числа
MAX_EXP = 1000        # |показатель| десятичной записи входного числа
MAX_POW = 64          # |степень| в выражении 'a**k'


# -------------------------------------------------------- время счёта

_DEADLINE = [None, None]  # (момент time.monotonic, предел в секундах)


def set_deadline(seconds):
    """Задать предел времени счёта в секундах (None — без предела)."""
    if seconds is None:
        _DEADLINE[0] = _DEADLINE[1] = None
    else:
        _DEADLINE[0] = time.monotonic() + float(seconds)
        _DEADLINE[1] = float(seconds)


def check_deadline():
    """Прервать счёт, если предел времени исчерпан (TimeoutError)."""
    if _DEADLINE[0] is not None and time.monotonic() > _DEADLINE[0]:
        lim = _DEADLINE[1]
        _DEADLINE[0] = _DEADLINE[1] = None
        raise TimeoutError(f"превышен предел времени счёта {lim:g} с (поле timeout); "
                           "уменьшите dps или задачу либо увеличьте timeout")


# -------------------------------------------------------- предел работы

class WorkLimit(Exception):
    """Исчерпан предел шагов work_limit."""


_WORK = [None]  # сколько шагов осталось; None — без предела


@contextmanager
def work_limit(steps):
    """Ограничить работу внутри блока числом шагов (WorkLimit). Шаг — один
    кусок строгого поиска нулей (expsum) или 16 узлов частотной сетки: счёт
    по шагам, а не по часам, поэтому ответ не зависит от машины."""
    old = _WORK[0]
    _WORK[0] = steps
    try:
        yield
    finally:
        _WORK[0] = old


def spend(n=1):
    """Отметить n шагов работы (без work_limit ничего не делает)."""
    if _WORK[0] is not None:
        _WORK[0] -= n
        if _WORK[0] < 0:
            raise WorkLimit


def work_left():
    return _WORK[0]


# ---------------------------------------------------------------- числа

def to_frac(x, params: dict | None = None) -> Fraction:
    """Число из JSON в точную дробь.

    Строка '1.17' даёт ровно 117/100. Число float читается по своей
    кратчайшей десятичной записи (repr), то есть 1.17 тоже даёт 117/100.
    Строка может быть выражением с буквами-параметрами (A, B, C, D):
    '0.4*A + 1', '2/3'. Допускаются + - * / ** и скобки.
    """
    if isinstance(x, Fraction):
        return x  # внутренняя точная дробь: размер не ограничивается
    if isinstance(x, mpf):
        # двоичное значение mpf — точно (вызов из Python, не из JSON)
        if not mp.isfinite(x):
            raise ValueError(f"число не конечно: {x}")
        sign, man, exp, _bc = x._mpf_
        q = Fraction(int(man)) * (Fraction(2) ** int(exp))
        return -q if sign else q
    if isinstance(x, bool):
        raise TypeError("логическое значение вместо числа")
    if isinstance(x, int):
        return _check_size(Fraction(x), x)
    if isinstance(x, float):
        if x != x or x in (float("inf"), float("-inf")):
            raise ValueError(f"число не конечно: {x!r} (в JSON — вне диапазона double)")
        return _check_size(Fraction(repr(x)), x)
    if isinstance(x, str):
        s = x.strip().replace(",", ".")
        if len(s) > 2 * MAX_DIGITS + 20:
            raise ValueError(f"слишком длинная запись числа ({len(s)} знаков)")
        if s.lower().lstrip("+-") in ("nan", "inf", "infinity"):
            raise ValueError(f"число не конечно: {x!r}")
        m = _DEC.match(s)
        if m and sum(ch.isdigit() for ch in m.group(1)) > MAX_DIGITS:
            raise ValueError(f"слишком длинная запись числа: больше {MAX_DIGITS} цифр")
        if m:
            if m.group(2) and abs(int(m.group(2)[1:])) > MAX_EXP + MAX_DIGITS:
                raise ValueError(f"число вне допустимого диапазона: {x!r} "
                                 f"(|показатель| ≤ {MAX_EXP})")
            return _check_size(Fraction(s), x)
        if _RAT.match(s):
            if any(len(part.strip().lstrip("+-")) > MAX_DIGITS for part in s.split("/")):
                raise ValueError(f"слишком длинная запись дроби: больше {MAX_DIGITS} цифр")
            if int(s.split("/")[1]) == 0:
                raise ValueError(f"деление на нуль: {x!r}")
            return _check_size(Fraction(s), x)
        # литералы выражения проверяются по одному (to_frac), степень — MAX_POW
        return _eval_expr(s, params or {})
    raise TypeError(f"не число: {x!r}")


_DEC = re.compile(r"^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$")
_RAT = re.compile(r"^[+-]?\d+\s*/\s*\d+$")


def _check_size(q: Fraction, src) -> Fraction:
    """Ограничение размера входного числа: не больше MAX_DIGITS цифр в
    числителе и знаменателе, модуль в пределах 10^±MAX_EXP (или 0)."""
    if q.denominator == 0:
        raise ValueError(f"деление на нуль: {src!r}")
    lim = 10 ** MAX_DIGITS
    if abs(q.numerator) >= lim or q.denominator >= lim:
        raise ValueError(f"слишком большое число или дробь: {str(src)[:60]!r} "
                         f"(не больше {MAX_DIGITS} цифр в числителе и знаменателе)")
    if q != 0:
        a = abs(q)
        if a > Fraction(10) ** MAX_EXP or a < Fraction(1, 10 ** MAX_EXP):
            raise ValueError(f"число вне допустимого диапазона: {str(src)[:60]!r} "
                             f"(модуль от 1e-{MAX_EXP} до 1e{MAX_EXP})")
    return q


_OPS = {
    ast.Add: operator.add, ast.Sub: operator.sub, ast.Mult: operator.mul,
    ast.Div: operator.truediv, ast.Pow: operator.pow,
}


def _eval_expr(s: str, params: dict) -> Fraction:
    try:
        tree = ast.parse(s, mode="eval")
    except SyntaxError:
        raise ValueError(f"не число и не выражение: {s!r}") from None

    def ev(node):
        if isinstance(node, ast.Expression):
            return ev(node.body)
        if isinstance(node, ast.Constant) and isinstance(node.value, (int, float)):
            return to_frac(node.value)
        if isinstance(node, ast.Name):
            if node.id not in params:
                raise ValueError(f"параметр {node.id} не задан (поле params) в {s!r}")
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
                if abs(b) > MAX_POW:
                    raise ValueError(f"степень больше {MAX_POW} в выражении {s!r}")
                if a == 0 and b < 0:
                    raise ValueError(f"деление на нуль в выражении {s!r}")
                bits = max(a.numerator.bit_length(), a.denominator.bit_length()) * abs(int(b))
                if bits > 4 * MAX_DIGITS:
                    raise ValueError(f"слишком большое значение степени в выражении {s!r}")
                return a ** int(b)
            if isinstance(node.op, ast.Div) and b == 0:
                raise ValueError(f"деление на нуль в выражении {s!r}")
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


_SINGLE = [False]


@contextmanager
def single_run():
    """Внутри этого блока twice считает один раз, при dps + GUARD знаках.

    Нужен модулю sens: в конечных разностях важны сами значения, а оценка
    погрешности не используется. Обычные ответы этот режим не затрагивает.
    """
    old = _SINGLE[0]
    _SINGLE[0] = True
    try:
        yield
    finally:
        _SINGLE[0] = old


def twice(fn, dps: int, *args, **kw):
    """Посчитать fn при двух точностях. Возвращает (результат, разности).

    Результат — из прогона с большей точностью. Разности имеют ту же
    структуру, что результат (None там, где лист не числовой).
    """
    if _SINGLE[0]:
        with mp.workdps(dps + GUARD):
            r = fn(*args, **kw)
            return r, _walk_err(r, r)
    with mp.workdps(dps + GUARD):
        r1 = fn(*args, **kw)
    with mp.workdps(dps + GUARD + EXTRA):
        r2 = fn(*args, **kw)
    return r2, _walk_err(r1, r2)


def print_half_ulp(value, dps: int):
    """Половина единицы последнего знака числа, напечатанного с dps
    значащими цифрами (так его печатает ответ CLI, mp.nstr(x, dps)).

    Для комплексного — сумма по Re и Im (каждая печатается отдельно);
    для нуля — 0 (нуль печатается точно)."""
    if isinstance(value, Fraction):
        value = frac_to_mp(value)
    if isinstance(value, mpc):
        return print_half_ulp(value.real, dps) + print_half_ulp(value.imag, dps)
    x = mpf(value)
    if x == 0 or not mp.isfinite(x):
        return mpf(0)
    # показатель берётся у напечатанного числа: округление 9,99…→10,0
    # переносит последний знак на разряд выше
    p = abs(mpf(mp.nstr(x, dps)))
    e = int(mp.floor(mp.log10(p)))
    if mpf(10) ** (e + 1) <= p:
        e += 1
    elif mpf(10) ** e > p:
        e -= 1
    return mpf(10) ** (e - dps + 1) / 2


def floor_err(value, err, dps: int):
    """Погрешность напечатанного числа: err (ошибка счёта и метода) плюс
    половина единицы последнего напечатанного знака (dps значащих цифр).

    Для value = 0 добавка — 10^-dps/2. Итог умножается на 1 + 10^(1−dps):
    так err остаётся верхней оценкой и после печати самого err с dps
    цифрами (округление до ближайшего)."""
    with mp.workdps(dps + GUARD):
        e = mpf(err) if err is not None else mpf(0)
        if not mp.isfinite(e):
            return e
        hu = print_half_ulp(value, dps) if value != 0 else mpf(10) ** (-dps) / 2
        return (e + hu) * (1 + mpf(10) ** (1 - dps))


# ------------------------------------------- корневые сравнения

def round_key(z, digits: int = 20):
    """Ключ сортировки комплексных чисел, устойчивый к последним знакам."""
    z = mpc(z)
    return (float(mp.nstr(z.real, digits)) if z.real != 0 else 0.0,
            float(mp.nstr(z.imag, digits)) if z.imag != 0 else 0.0)
