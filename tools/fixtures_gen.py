"""Эталоны Delphi (подэтап 1.4): набор вариантов и перевод выгрузок в JSON.

Команды:
  python tools/fixtures_gen.py variants --out ВХОД.txt [--seed 14] [--json fixtures/variants.json]
      Набор вариантов: UC-01…UC-09, системы CoreTests, случайные классы с зерном и второй набор (буквы в H, G,
      C и D, звено-формула, клетка ≠ 108). Пишет вход выгрузчика tests/OracleDump.exe (ветка oracle) и описание
      всех вариантов (variants.json).
  python tools/fixtures_gen.py delphi ВЫГРУЗКА.txt --out fixtures/delphi [--commit ХЕШ]
      Выгрузку OracleDump переводит в <out>/<id>.json (hex80 и десятичная запись с 21 знаком), с классами
      допуска и пометками причуд.
  python tools/fixtures_gen.py core GOLDEN.txt --out fixtures/core
      tests/golden.txt Delphi (11 разделов CoreTests, 1554 значения) — в <out>/*.json.
  python tools/fixtures_gen.py check-core GOLDEN.txt [--core fixtures/core]
      Собирает golden.txt обратно из JSON и сравнивает побайтно.
  python tools/fixtures_gen.py original КАТАЛОГ_TAB --out fixtures/original
      Таблицы Control.tab оригинала (снимает tools/fixtures_orig.py) — в <out>/*.json, только числа.

Набор воспроизводится без Delphi: тот же --seed даёт тот же variants.json. Схема JSON — fixtures/README.md.
"""
from __future__ import annotations

import argparse
import json
import math
import os
import random
import re
import sys
from decimal import getcontext
from fractions import Fraction

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..'))
FIX = os.path.join(ROOT, 'fixtures')
SCHEMA_DELPHI = 'tau4-fixtures-delphi/1'
SCHEMA_CORE = 'tau4-fixtures-core/1'
SCHEMA_ORIG = 'tau4-fixtures-original/1'
LETTERS9 = 'WRHGNfgvz'

# ----------------------------------------------------------------------------------- hex80

def hex80_to_fraction(h: str):
    """Extended (10 байт, старший первым) → Fraction; inf/nan — строка."""
    b = bytes.fromhex(h)
    se = int.from_bytes(b[0:2], 'big')
    mant = int.from_bytes(b[2:10], 'big')
    sign = -1 if se & 0x8000 else 1
    e = se & 0x7FFF
    if e == 0x7FFF:
        if mant & ((1 << 63) - 1) == 0:
            return '+inf' if sign > 0 else '-inf'
        return 'nan'
    if e == 0:
        e = 1
    p = e - 16383 - 63
    v = Fraction(mant) * (Fraction(2) ** p if p >= 0 else Fraction(1, 2 ** (-p)))
    return sign * v


def frac_to_dec(v, digits=21) -> str:
    """Точное значение → десятичная запись с digits значащими цифрами (округление к ближайшему)."""
    if isinstance(v, str):
        return v
    if v == 0:
        return '0'
    getcontext().prec = digits + 10
    sign = '-' if v < 0 else ''
    v = abs(v)
    # порядок
    e = len(str(v.numerator)) - len(str(v.denominator))
    if Fraction(10) ** e > v if e >= 0 else Fraction(1, 10 ** (-e)) > v:
        e -= 1
    # v = m·10^(e−digits+1), m — целое с digits цифрами
    sc = digits - 1 - e
    m = v * (Fraction(10) ** sc if sc >= 0 else Fraction(1, 10 ** (-sc)))
    q, r = divmod(m.numerator, m.denominator)
    if 2 * r >= m.denominator:
        q += 1
    if q >= 10 ** digits:
        q //= 10
        e += 1
    s = str(q)
    return f'{sign}{s[0]}.{s[1:]}E{e:+d}'


def hex_to_dec(h: str) -> str:
    return frac_to_dec(hex80_to_fraction(h))


# ----------------------------------------------------------------------------------- числа

def fmt(x: float, sig: int = 5) -> str:
    """Короткая десятичная запись для поля параметра (не длиннее 16 знаков)."""
    if x == 0:
        return '0'
    s = f'{x:.{sig}g}'
    if 'e' in s:
        m, e = s.split('e')
        s = f'{m}E{int(e)}'
    if len(s) > 16:
        raise ValueError(s)
    return s


def poly_from_roots(roots):
    """Вещественные коэффициенты (по убыванию степеней) многочлена с заданными корнями (комплексные — парами)."""
    c = [1.0 + 0j]
    for r in roots:
        n = [0j] * (len(c) + 1)
        for i, a in enumerate(c):
            n[i] += a
            n[i + 1] -= a * r
        c = n
    return [z.real for z in c]


# ----------------------------------------------------------------------------------- варианты

def elem(typ, *params):
    return {'type': typ, 'params': [p if isinstance(p, str) else fmt(p) for p in params]}


def variant(vid, cls, title, **kw):
    v = {'id': vid, 'class': cls, 'title': title, 'elements': {}, 'letters': {}, 'pade': 4, 'openpt': 1,
         'order': 'R', 'step': '0.01', 'cell': 108}
    for k in ('W', 'R', 'H', 'G', 'N', 'f', 'g', 'v', 'z'):
        if k in kw:
            v['elements'][k] = kw.pop(k)
    v.update(kw)
    return v


def type12(K, num, den):
    """Общий многочлен (тип 12): числитель до 8-й степени, знаменатель до 9-й, по убыванию степеней."""
    num = [0.0] * (9 - len(num)) + list(num)
    den = [0.0] * (10 - len(den)) + list(den)
    return elem(12, K, *num, *den)


def uc_variants():
    out = []
    # UC-01: K/(a2 p² + a1 p + 1), точка h
    out.append(variant('UC01', 'uc', 'UC-01 звено второго порядка (тип 12), H = 1',
                       W=elem(12, '2', *['0'] * 8, '1', *['0'] * 7, '2.9', '0.85', '1'), R=elem(1, '1'), H=elem(1, '1')))
    out.append(variant('UC01h0', 'uc', 'UC-01 АЧХ самого звена: H = 0',
                       W=elem(12, '2', *['0'] * 8, '1', *['0'] * 7, '2.9', '0.85', '1'), R=elem(1, '1'), H=elem(1, '0')))
    # UC-02: тип 9, λ = A
    for i, xi in enumerate(('0.2', '0.35', '0.55', '0.8')):
        out.append(variant(f'UC02_{i + 1}', 'uc', f'UC-02 колебательное звено, ξ = A = {xi}, H = 0',
                           W=elem(9, '4.2', '0', '0', '0', '0', '1.2', 'A'), R=elem(1, '1'), H=elem(1, '0'),
                           letters={'A': xi}))
    # UC-03: схема А с K = A, сетка A 0…12 шаг 1; схема Б
    out.append(variant('UC03A', 'uc', 'UC-03 схема А: R = 1/(1.17p+1), W = A/((0.73p+1)(0.37p+1))',
                       W=elem(5, 'A', '0', '0.73', '0.37'), R=elem(10, '1.17'), H=elem(1, '1'),
                       letters={'A': '1'}, grid={'A': ['0', '12', '1']}, treg='0'))
    out.append(variant('UC03B', 'uc', 'UC-03 схема Б: W = A/(p(0.73p+1)(0.37p+1))',
                       W=elem(4, 'A', '0', '0.73', '0.37', '0'), R=elem(1, '1'), H=elem(1, '1'),
                       letters={'A': '1'}, grid={'A': ['0', '6', '0.5']}))
    # UC-04: τ = A в W
    for i, tau in enumerate(('0', '0.1755', '0.351', '0.5265', '0.702')):
        out.append(variant(f'UC04_{i}', 'uc', f'UC-04 запаздывание τ = A = {tau}',
                           W=elem(5, '1', 'A', '0.73', '0.37'), R=elem(3, '4.07396', '1.17'), H=elem(1, '1'),
                           letters={'A': tau}))
    # UC-05: K = (0.1…0.4)·Kкр, Kкр = 10.1848951
    for i, k in enumerate(('1.01849', '1.52773', '2.03698', '2.54622', '3.05547', '3.56471', '4.07396')):
        out.append(variant(f'UC05_{i + 1}', 'uc', f'UC-05 статическая САР, K = A = {k}',
                           W=elem(5, 'A', '0', '0.73', '0.37'), R=elem(10, '1.17'), H=elem(1, '1'),
                           letters={'A': k}, grid={'A': ['1', '4', '0.5']}, treg='0'))
    # UC-06: R = 1/p (тип 6, K = 1, T = 0)
    out.append(variant('UC06', 'uc', 'UC-06 астатическая САР, R = 1/p, W = A/((1.17p+1)(0.73p+1)(0.37p+1))',
                       W=elem(9, 'A', '0', '0', '0', '1.17', '0.8592', '0.6402'), R=elem(6, '1', '0'), H=elem(1, '1'),
                       letters={'A': '0.5'}, grid={'A': ['0.2', '1', '0.2']}, treg='0'))
    # UC-07, UC-08: реле с зоной, порядок N → R → W, f — импульс тип 4
    for vid, tau in (('UC07', '1.5'), ('UC08', '2.15')):
        out.append(variant(vid, 'uc', f'{vid[:2]}-{vid[2:]} реле с зоной, R = 1/(Ap+1), A = {tau}, порядок N',
                           W=elem(5, '15', '0', '2.2', '1.5'), R=elem(3, '1', 'A'), H=elem(1, '1'),
                           N=elem(2, '2.1', '1.8', '1.8', '0'), f=elem(4, '10', '9'), order='N',
                           letters={'A': tau}, grid={'A': ['1', '3', '0.5']}, treg='20'))
    # UC-09: W тип 12, R — реальный ПИД (тип 2)
    out.append(variant('UC09', 'uc', 'UC-09 непрерывный аналог дискретного ПИ',
                       W=elem(12, '1', *['0'] * 8, '1', *['0'] * 6, '0.316404', '1.6485', '2.42', '1'),
                       R=elem(2, '0.762', '0.56485', '0', '0'), H=elem(1, '1')))
    return out


def core_variants():
    """Те же системы, что tests/CoreTests.dpr (без NiceAxis): для сверки выгрузчика с golden.txt."""
    out = []
    base = dict(R=elem(1, '1'), H=elem(1, '1'))
    out.append(variant('CORE01', 'core', 'W=2/(p+1)', W=elem(3, '2', '1'), **base))
    out.append(variant('CORE02', 'core', 'W=e^-0.5p/((p+1)(2p+1)), R=ПИ, Паде 4', W=elem(5, '1', '0.5', '1', '2'),
                       R=elem(6, '2', '0.5'), H=elem(1, '1')))
    out.append(variant('CORE03', 'core', 'W тип 9, G тип 3, Паде 2', W=elem(9, '1.5', '0.3', '0.4', '0.2', '1', '0.8', '0.5'),
                       G=elem(3, '0.5', '0.2'), pade=2, **base))
    out.append(variant('CORE04', 'core', 'W тип 8, R тип 7, H тип 10, G тип 11', W=elem(8, '3', '1', '0.7', '0.4', '0'),
                       R=elem(7, '1', '0.5', '2', '0.3'), H=elem(10, '0.1'), G=elem(11, '0.2')))
    out.append(variant('CORE05', 'core', 'W тип 12 (4-й порядок)',
                       W=elem(12, '2', '0', '0', '0', '0', '0', '0', '1', '3', '1', '0', '0', '0', '0', '0', '1', '6', '11', '6', '1'),
                       **base))
    out.append(variant('CORE06', 'core', 'W тип 4, R тип 2, Паде 4', W=elem(4, '1', '2', '0.5', '1', '0.2'),
                       R=elem(2, '1', '0.3', '0.1', '0.05'), H=elem(1, '1')))
    out.append(variant('CORE07', 'core', 'размыкание в x', W=elem(3, '5', '1'), R=elem(6, '1', '1'), H=elem(1, '1'), openpt=2))
    out.append(variant('CORE08', 'core', 'схема N/R', W=elem(3, '2', '1'), order='N', **base))
    out.append(variant('CORE09', 'core', 'нелинейность N тип 2, синус', W=elem(5, '1', '0', '1', '1'),
                       N=elem(2, '1', '0.1', '0.5', '30'), f=elem(3, '1', '1', '0', '0.5', '2', '0', '0', '0', '0'), **base))
    out.append(variant('CORE10', 'core', 'нелинейность N тип 7 (многочлен), g = экспонента', W=elem(3, '1', '2'),
                       N=elem(7, '1', '0.5', '0.1', '0.02', '0.01'), g=elem(2, '0.5', '1'), **base))
    return out


class Gen:
    def __init__(self, seed):
        self.r = random.Random(seed)

    def u(self, a, b):
        return self.r.uniform(a, b)

    def logu(self, a, b):
        return math.exp(self.r.uniform(math.log(a), math.log(b)))

    def stable_roots(self, n, slow=0.2, fast=5.0, cplx=0.5):
        roots = []
        while len(roots) < n:
            if n - len(roots) >= 2 and self.r.random() < cplx:
                sg = -self.logu(slow, fast)
                wd = self.logu(0.2, 3.0) * abs(sg)
                roots += [complex(sg, wd), complex(sg, -wd)]
            else:
                roots.append(complex(-self.logu(slow, fast), 0))
        return roots

    def den_from_roots(self, roots):
        c = poly_from_roots(roots)
        c0 = c[-1] if abs(c[-1]) > 1e-12 else 1.0
        return [x / c0 for x in c]       # нормировка свободного члена (для статических)

    def pick(self, seq):
        return self.r.choice(seq)


def random_variants(seed):
    g = Gen(seed)
    out = []
    n = 0

    def add(cls, title, **kw):
        nonlocal n
        n += 1
        out.append(variant(f'R{n:03d}', cls, title, **kw))

    H1 = elem(1, '1')
    R1 = elem(1, '1')
    # 1) линейные статические, порядок 1…9 общим многочленом + инерционное R для порядка 10
    for i in range(60):
        order = 1 + i % 10
        wo = min(order, 9)
        den = g.den_from_roots(g.stable_roots(wo))
        nn = g.r.randint(0, max(0, wo - 1)) if g.r.random() < 0.5 else 0
        num = [1.0] if nn == 0 else g.den_from_roots(g.stable_roots(nn, cplx=0.2))
        K = g.logu(0.1, 8)
        num_t = [fmt(x) for x in num]
        den_t = [fmt(x) for x in den]
        W = elem(12, fmt(K), *(['0'] * (9 - len(num_t)) + num_t), *(['0'] * (10 - len(den_t)) + den_t))
        R = elem(3, fmt(g.logu(0.5, 2)), fmt(g.logu(0.05, 3))) if order == 10 else R1
        add('linear', f'статическая, порядок {order}, W — общий многочлен', W=W, R=R, H=H1, pade=g.pick((2, 4)))
    # 2) астатические: тип 4, 7, 8, 13, интегратор в общем многочлене
    for i in range(30):
        t = i % 5
        if t == 0:
            W = elem(4, g.logu(0.1, 3), g.logu(0.1, 2), g.logu(0.1, 2), g.logu(0.05, 1), '0')
            R = R1
        elif t == 1:
            R = elem(7, g.logu(0.1, 2), g.logu(0.1, 3), g.logu(0.1, 2), g.logu(0.05, 1))   # ПИД с интегратором
            W = elem(3, '1', fmt(g.logu(0.5, 3)))
        elif t == 2:
            W = elem(8, g.logu(0.05, 1), g.logu(0.2, 2), g.logu(0.2, 1.5), g.u(0.1, 0.9), '0')
            R = R1
        elif t == 3:
            W = elem(13, g.logu(0.01, 0.5))
            R = elem(18, '1', fmt(g.logu(1, 5)), fmt(g.logu(0.05, 0.5)))
        else:
            wo = g.r.randint(2, 6)
            den = g.den_from_roots(g.stable_roots(wo - 1)) + [0.0]
            den_t = [fmt(x) for x in den]
            W = elem(12, fmt(g.logu(0.05, 1)), *['0'] * 8, '1', *(['0'] * (10 - len(den_t)) + den_t))
            R = R1
        add('astatic', f'астатическая, вариант {t}', W=W, R=R, H=H1)
    # 3) запаздывание: типы 4, 5, 8, 9, 20; Паде 2 и 4
    for i in range(40):
        t = (4, 5, 8, 9, 20)[i % 5]
        tau = g.logu(0.02, 2.0)
        if t == 4:
            W = elem(4, g.logu(0.1, 1), g.logu(0.1, 2), g.logu(0.1, 2), g.logu(0.05, 1), fmt(tau))
        elif t == 5:
            W = elem(5, g.logu(0.2, 3), fmt(tau), g.logu(0.1, 3), g.logu(0.05, 1))
        elif t == 8:
            W = elem(8, g.logu(0.05, 0.5), g.logu(0.2, 2), g.logu(0.2, 1.5), g.u(0.2, 0.9), fmt(tau))
        elif t == 9:
            W = elem(9, g.logu(0.2, 2), fmt(tau), g.logu(0.1, 1), g.logu(0.1, 1), g.logu(0.3, 3), g.logu(0.2, 2), g.u(0.1, 0.9))
        else:
            W = elem(3, g.logu(0.2, 1.5), '1')
        R = elem(3, '1', fmt(g.logu(0.3, 3))) if t in (20,) else R1
        Hh = elem(20, '1', fmt(tau)) if t == 20 else H1      # чистое запаздывание — в обратной связи
        if i % 7 == 3 and t != 20:
            Hh = elem(5, '1', fmt(g.logu(0.02, 0.5)), fmt(g.logu(0.05, 0.5)), '0')
        add('delay', f'запаздывание τ = {fmt(tau)}, ' + ('H тип 20' if t == 20 else f'W тип {t}'), W=W, R=R, H=Hh, pade=(2, 4)[i % 2])
    # 4) нелинейности N всех типов (кроме случайного воздействия)
    ntypes = (2, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)
    for i in range(40):
        t = ntypes[i % len(ntypes)]
        c = g.logu(0.5, 3)
        a = g.logu(0.05, 1)
        if t == 2:
            if i % 2:
                N = elem(2, fmt(c), fmt(a), fmt(a), '0')                       # реле с зоной
            else:
                N = elem(2, fmt(c), fmt(a), fmt(a * g.u(1.5, 3)), fmt(g.u(0, 40)))   # с линейным участком
        elif t == 3:
            N = elem(3, fmt(c), fmt(a))
        elif t == 4:
            N = elem(4, fmt(c), fmt(a))
        elif t in (5, 6):
            N = elem(t, fmt(c), fmt(a), fmt(a * g.u(1.2, 3)))
        elif t == 7:
            N = elem(7, g.u(0.5, 2), g.u(-0.5, 0.5), g.u(-0.3, 0.3), g.u(-0.1, 0.1), g.u(-0.05, 0.05))
        elif t == 8:
            N = elem(8, g.logu(0.5, 3), fmt(c))
        elif t == 9:
            N = elem(9, g.logu(0.5, 3), fmt(a))
        elif t == 10:
            N = elem(10, fmt(g.logu(0.05, 0.5)))
        elif t == 11:
            N = elem(11, g.logu(0.5, 2), fmt(a), '0')
        else:
            N = elem(12, '-2', '-1', '-0.5', '-0.5', '0', '0', '0.5', '0.5', '2', '1')
        W = elem(5, g.logu(1, 20), '0', g.logu(0.3, 3), g.logu(0.1, 1.5))
        R = R1 if i % 3 else elem(3, '1', fmt(g.logu(0.2, 2)))
        f = elem(1, fmt(g.logu(0.5, 4))) if i % 4 else elem(4, '5', fmt(g.logu(1, 5)))
        add('nonlinear', f'нелинейность N тип {t}', W=W, R=R, H=H1, N=N, f=f, order=('R', 'N')[i % 2])
    # 5) буквенные параметры: A, B в разных звеньях, сетки для годографа, Рауса и поиска минимума
    for i in range(40):
        t = i % 4
        if t == 0:
            W = elem(5, 'A', '0', g.logu(0.3, 2), g.logu(0.1, 1))
            R = elem(10, fmt(g.logu(0.5, 2)))
            letters = {'A': fmt(g.logu(0.5, 3))}
            grid = {'A': ['0.5', fmt(g.r.choice((4, 6, 8, 10))), '0.5']}
        elif t == 1:
            W = elem(4, 'A', '0', g.logu(0.2, 1), g.logu(0.1, 0.5), '0')
            R = elem(6, '1', 'B')
            letters = {'A': fmt(g.logu(0.2, 1)), 'B': fmt(g.logu(0.5, 3))}
            grid = {'A': ['0.2', '1', '0.2'], 'B': ['0.5', '2', '0.5']}
        elif t == 2:
            W = elem(15, 'A', fmt(g.logu(0.3, 2)), 'B')
            R = elem(3, '1', fmt(g.logu(0.1, 1)))
            letters = {'A': fmt(g.logu(0.5, 5)), 'B': fmt(g.u(0.1, 0.9))}
            grid = {'A': ['1', '5', '1'], 'B': ['0.2', '0.8', '0.3']}
        else:
            W = elem(9, fmt(g.logu(0.5, 3)), 'A', '0', '0', fmt(g.logu(0.3, 2)), fmt(g.logu(0.2, 1)), fmt(g.u(0.2, 0.8)))
            R = elem(1, 'B')
            letters = {'A': fmt(g.logu(0.05, 0.5)), 'B': fmt(g.logu(0.2, 2))}
            grid = {'A': ['0', '0.4', '0.1'], 'B': ['0.5', '1.5', '0.5']}
        treg = '0' if i % 3 else fmt(g.r.choice((5, 10, 20)))
        add('letters', f'буквы A, B, вариант {t}', W=W, R=R, H=H1, letters=letters, grid=grid, treg=treg,
            pade=(4, 2)[i % 2])
    # 6) воздействия f, g, v, z
    ftypes = [elem(1, '1', '0.5', '0', '2'), elem(2, '1', '2'), elem(3, '1', '1', '0', '0.3', '3', '0', '0', '0', '0'),
              elem(4, '2', '1'), elem(6, '1', '0.5'), elem(7, '0.5', '0.2'), elem(8, '1', '4'), elem(9, '1', '0.2', '0.5'),
              elem(10, '1', '0.5', '7'), elem(1, '0', '1', '0', '0'), elem(1, '1', '0', '0.2', '3')]
    for i in range(25):
        W = elem(5, g.logu(0.5, 5), '0', g.logu(0.3, 2), g.logu(0.1, 1))
        kw = dict(W=W, R=elem(6, fmt(g.logu(0.2, 2)), fmt(g.logu(0.5, 3))), H=H1, f=ftypes[i % len(ftypes)])
        if i % 3 == 1:
            kw['g'] = elem(6, '0.3', '2')
        if i % 4 == 2:
            kw['v'] = elem(8, '0.2', '3')
        if i % 5 == 3:
            kw['z'] = elem(2, '0.2', '1')
        add('inputs', f'воздействия: f тип {kw["f"]["type"]}', **kw)
    # 7) схема: порядок N, размыкание в x, местная связь G, звено H
    gtypes = [elem(10, '0.3'), elem(11, '0.2'), elem(14, '0.5', '0.2'), elem(3, '0.2', '0.5'), elem(17, '0.3', '0.4')]
    htypes = [elem(1, '1'), elem(10, '0.2'), elem(3, '1', '0.1'), elem(18, '1', '0.5', '0.1')]
    for i in range(20):
        W = elem(5, g.logu(0.5, 5), '0', g.logu(0.3, 2), g.logu(0.1, 1))
        R = (elem(1, '1'), elem(19, fmt(g.logu(0.5, 3)), fmt(g.logu(0.5, 5)), fmt(g.logu(0.05, 0.5)), '10'),
             elem(19, '1', '2', '0', '0'), elem(16, '0.5', '0.4'))[i % 4]
        add('scheme', 'схема: G, H, порядок, точка размыкания', W=W, R=R, H=htypes[i % 4], G=gtypes[i % 5],
            order=('R', 'N')[i % 2], openpt=(1, 2)[(i // 2) % 2])
    # 8) граничные случаи
    edge = []
    for m in (2, 3, 4, 6, 9):           # кратные корни (p + 1)^m
        c = poly_from_roots([-1.0] * m)
        edge.append(('кратный корень (p+1)^%d' % m, dict(W=type12('0.5', ['1'], [fmt(x, 6) for x in c]), R=R1, H=elem(1, '0'))))
        edge.append(('кратный корень, замкнутая (p+1)^%d' % m, dict(W=type12('0.3', ['1'], [fmt(x, 6) for x in c]), R=R1, H=H1)))
    edge.append(('корни на оси: K/(T²p²+1), H = 0', dict(W=elem(16, '1', '0.5'), R=R1, H=elem(1, '0'))))
    edge.append(('корни на оси: замкнутая 1/(p²+1)', dict(W=elem(13, '1'), R=R1, H=H1)))
    edge.append(('корни на оси: третий порядок на границе (Kкр)', dict(W=elem(5, '10.1848951', '0', '0.73', '0.37'),
                                                                     R=elem(10, '1.17'), H=H1)))
    edge.append(('нулевые коэффициенты: 1/(p³ + 1), H = 0', dict(W=type12('1', ['1'], ['1', '0', '0', '1']), R=R1, H=elem(1, '0'))))
    edge.append(('тройной нулевой корень: 1/p³, H = 0', dict(W=type12('1', ['1'], ['1', '0', '0', '0']), R=R1, H=elem(1, '0'))))
    edge.append(('нулевые коэффициенты: p⁴ + 2p² + 1 + K', dict(W=type12('0.5', ['1'], ['1', '0', '2', '0', '1']), R=R1, H=H1)))
    edge.append(('W = −1 (тип 1, нестрого правильное звено): ошибка сборки', dict(W=elem(1, '-1'), R=R1, H=H1)))
    edge.append(('1 + K = 0: W = −1/(p+1)', dict(W=elem(3, '-1', '1'), R=R1, H=H1)))
    edge.append(('отрицательный статический коэффициент', dict(W=elem(5, '-2', '0', '1', '0.5'), R=R1, H=H1)))
    edge.append(('отрицательный коэффициент, интегратор', dict(W=elem(4, '-0.5', '0', '1', '0.5', '0'), R=R1, H=H1)))
    edge.append(('отрицательный коэффициент, два интегратора', dict(W=elem(13, '-1'), R=elem(18, '1', '2', '0.1'), H=H1)))
    edge.append(('три интегратора', dict(W=type12('0.1', ['1', '1'], ['1', '0', '0', '0']), R=elem(18, '1', '3', '0.1'), H=H1)))
    edge.append(('неминимально-фазовый регулятор, неустойчивая замкнутая', dict(W=elem(3, '2', '0.5'), R=elem(17, '3', '0.5'), H=H1)))
    edge.append(('неустойчивая замкнутая', dict(W=elem(5, '20', '0', '1', '0.5'), R=elem(10, '0.3'), H=H1)))
    edge.append(('высокий порядок 10', dict(W=type12('1', ['1'], [fmt(x) for x in g.den_from_roots(g.stable_roots(9))]),
                                            R=elem(10, '0.2'), H=H1)))
    edge.append(('малые коэффициенты', dict(W=elem(5, '1E-3', '0', '1E-3', '2E-4'), R=R1, H=H1)))
    edge.append(('большие коэффициенты', dict(W=elem(5, '1000', '0', '100', '50'), R=R1, H=H1)))
    edge.append(('близкие корни', dict(W=type12('1', ['1'], [fmt(x, 8) for x in poly_from_roots([-1, -1.001, -0.999])]), R=R1, H=elem(1, '0'))))
    edge.append(('нулевой числитель W', dict(W=elem(3, '0', '1'), R=R1, H=H1)))
    edge.append(('запаздывание в H', dict(W=elem(3, '1', '1'), R=R1, H=elem(20, '1', '0.3'))))
    edge.append(('запаздывание в G', dict(W=elem(3, '1', '1'), R=elem(3, '2', '0.5'), G=elem(5, '0.3', '0.2', '0.2', '0'), H=H1)))
    edge.append(('R с запаздыванием (ошибка сборки)', dict(W=elem(3, '1', '1'), R=elem(20, '1', '0.3'), H=H1)))
    edge.append(('недопустимое сочетание R и G (KRG = −1)', dict(W=elem(3, '1', '1'), R=elem(1, '1'), G=elem(1, '-1'), H=H1)))
    for title, kw in edge:
        add('edge', title, **kw)
    return out


def extra_variants(seed):
    """Второй набор (доработка RV-1.4-1, R-1.4-9): буквы в H и G, буквы C и D, звено-формула (тип 21), клетка ≠ 108.
    Свой поток случайных чисел, поэтому первые 322 варианта не меняются."""
    g = Gen(seed * 1000 + 1)
    out = []
    n = 0
    H1, R1 = elem(1, '1'), elem(1, '1')

    def add(cls, title, **kw):
        nonlocal n
        n += 1
        out.append(variant(f'X{n:03d}', cls, title, **kw))

    def formula(f):
        return {'type': 21, 'params': [], 'formula': f}

    # буквы в H и G
    for i in range(4):
        W = elem(5, fmt(g.logu(1, 5)), '0', fmt(g.logu(0.3, 2)), fmt(g.logu(0.1, 1)))
        add('letters', 'буква A в H (H = 1/(Ap+1)), сетка A', W=W, R=R1, H=elem(3, '1', 'A'),
            letters={'A': fmt(g.logu(0.05, 0.5))}, grid={'A': ['0.05', '0.45', '0.1']}, treg='0')
        add('letters', 'буква B в G (G = B/(0.2p+1)), сетка A, B', W=elem(5, 'A', '0', fmt(g.logu(0.3, 2)), fmt(g.logu(0.1, 1))),
            R=elem(6, '1', fmt(g.logu(0.5, 3))), H=H1, G=elem(3, 'B', '0.2'),
            letters={'A': fmt(g.logu(0.5, 3)), 'B': fmt(g.logu(0.05, 0.5))},
            grid={'A': ['0.5', '2.5', '0.5'], 'B': ['0.1', '0.3', '0.1']}, treg='0')
    # буквы C и D: уровень реле, амплитуда воздействий; процесс и поиск минимума
    for i in range(4):
        W = elem(5, 'A', '0', fmt(g.logu(0.5, 3)), fmt(g.logu(0.1, 1)))
        add('letters', 'буквы C и D: реле N тип 2 (уровень C), f = D, сетка A', W=W, R=R1, H=H1,
            N=elem(5, 'C', '0.1', '0.1'),
            f=elem(1, 'D'), order='N',
            letters={'A': fmt(g.logu(1, 10)), 'C': fmt(g.logu(0.5, 3)), 'D': fmt(g.logu(0.5, 3))},
            grid={'A': ['2', '8', '2']}, treg='20')
        add('letters', 'буква D: f = D (линейная), добавка g = C·1(t − 0.5), сетка A', W=W, R=elem(10, fmt(g.logu(0.3, 2))),
            H=H1, f=elem(1, 'D'), g=elem(6, 'C', '0.5'),
            letters={'A': fmt(g.logu(0.5, 3)), 'C': fmt(g.u(0.05, 0.3)), 'D': fmt(g.logu(0.5, 3))},
            grid={'A': ['0.5', '2', '0.5']}, treg='0')
    # звено-формула (тип 21)
    add('formula', 'формула W = 2/((p+1)(0.5p+1))', W=formula('2/((p+1)(0.5p+1))'), R=R1, H=H1)
    add('formula', 'формула W = A/(p(0.3p+1)), сетка A', W=formula('A/(p(0.3p+1))'), R=R1, H=H1,
        letters={'A': '1.5'}, grid={'A': ['0.5', '4', '0.5']}, treg='0')
    add('formula', 'формула W = exp(-0.2p)/(p+1)^2', W=formula('exp(-0.2p)/(p+1)^2'), R=R1, H=H1)
    add('formula', 'формула R = 1 + 0.5/p (ПИ)', W=elem(5, '2', '0', '1', '0.4'), R=formula('1+0.5/p'), H=H1)
    add('formula', 'формула W = (0.5p+1)/(p^2+0.4p+1), H = 1/(0.1p+1)', W=formula('(0.5p+1)/(p^2+0.4p+1)'), R=R1,
        H=formula('1/(0.1p+1)'))
    add('formula', 'формула G = 0.2p/(0.1p+1)', W=elem(5, '3', '0', '1', '0.3'), R=elem(1, '2'), H=H1,
        G=formula('0.2p/(0.1p+1)'))
    add('formula', 'формула W = B*(2p+1)/(p^3+2p^2+2p+1), буква B', W=formula('B*(2p+1)/(p^3+2p^2+2p+1)'), R=R1, H=H1,
        letters={'B': '0.8'}, grid={'B': ['0.2', '1.2', '0.2']}, treg='0')
    # клетка графика ≠ 108 (Q-006: число шагов РК4 зависит от клетки)
    for cell in (36, 48, 72, 96, 120, 144):
        add('cells', f'клетка {cell} пикселей: процесс и поиск минимума', W=elem(5, 'A', '0', '0.73', '0.37'),
            R=elem(10, '1.17'), H=H1, letters={'A': '2.03698'}, grid={'A': ['1', '3', '0.5']}, treg='0', cell=cell)
    # доработка RV-1.4-2 (R-1.4-13): линейные варианты, где от C и D зависят сверяемые величины процесса и минимума.
    # C и D подставляются только в режиме процесса (BuildSystem, IsCls): в частотных окнах параметр с C или D равен 0
    add('letters', 'буква D: f = D (линейная), сетка A в R', W=elem(5, '2', '0', '1', '0.4'), R=elem(3, 'A', '0.5'), H=H1,
        f=elem(1, 'D'), letters={'A': '1.5', 'D': '2'}, grid={'A': ['0.5', '2.5', '0.5']}, treg='0')
    add('letters', 'буква C в линейной части процесса (W = C/((0.73p+1)(0.37p+1))), f = D, сетка A в R',
        W=elem(5, 'C', '0', '0.73', '0.37'), R=elem(10, 'A'), H=H1, f=elem(1, 'D'),
        letters={'A': '1.17', 'C': '3', 'D': '0.5'}, grid={'A': ['0.5', '1.5', '0.5']}, treg='5')
    add('letters', 'буква C в R процесса (R = 1 + C/p), f = 1', W=elem(5, '1.5', '0', '1', '0.3'), R=elem(6, 'C', '1'), H=H1,
        letters={'C': '0.8'})
    return out


def all_variants(seed):
    return uc_variants() + core_variants() + random_variants(seed) + extra_variants(seed)


def variant_text(v) -> str:
    L = [f"V {v['id']}"]
    for k in LETTERS9:
        e = v['elements'].get(k)
        if e and e['type'] == 21:
            L.append(f"F {k} {e['formula']}")
        elif e:
            ps = [p if p != '' else '_' for p in e['params']]
            L.append(f"E {k} {e['type']} {' '.join(ps)}".rstrip())
    for k, t in v.get('letters', {}).items():
        L.append(f'L {k} {t}')
    L.append(f"O pade {v['pade']}")
    L.append(f"O openpt {v['openpt']}")
    L.append(f"O order {v['order']}")
    L.append(f"O step {v['step']}")
    L.append(f"O cell {v['cell']}")
    if 'randseed' in v:
        L.append(f"O randseed {v['randseed']}")
    for k, gr in v.get('grid', {}).items():
        L.append(f'G {k} {gr[0]} {gr[1]} {gr[2]}')
    if 'treg' in v:
        L.append(f"T {v['treg']}")
    L.append('END')
    return '\n'.join(L) + '\n'


def cmd_variants(a):
    vs = all_variants(a.seed)
    os.makedirs(os.path.dirname(os.path.abspath(a.out)), exist_ok=True)
    with open(a.out, 'w', encoding='utf-8', newline='\n') as fh:
        fh.write(f'# набор вариантов 1.4, зерно {a.seed}, вариантов {len(vs)}\n')
        for v in vs:
            fh.write(variant_text(v))
    os.makedirs(os.path.dirname(os.path.abspath(a.json)), exist_ok=True)
    with open(a.json, 'w', encoding='utf-8', newline='\n') as fh:
        json.dump({'schema': 'tau4-fixtures-variants/1', 'seed': a.seed, 'count': len(vs), 'variants': vs},
                  fh, ensure_ascii=False, indent=1)
    cls = {}
    for v in vs:
        cls[v['class']] = cls.get(v['class'], 0) + 1
    print(f'вариантов {len(vs)}: ' + ', '.join(f'{k} {n}' for k, n in cls.items()))


# ----------------------------------------------------------------------------------- классы допуска и причуды

# Класс допуска величины (окно, величина) по docs/testing/tolerances.md: Д-Н (с переходом в Д-А, ПД-7), Д-К (корни
# и частоты-корни, ПД-16…22), Д-Ф (фаза, ПД-10…15), Д-Р (решение у порога, ПД-23…30), Д-Т (точно, ПД-31…34).
TOL = {
    'input': {'*': 'Д-Т'},
    'scheme': {'err': 'Д-Т', 'order': 'Д-Т', '*': 'Д-Н'},
    'cls': {'err': 'Д-Т', 'order': 'Д-Т', 'NLok': 'Д-Т', 'DlyW': 'Д-Р', 'DlyH': 'Д-Р', 'DlyG': 'Д-Р',
            'T': 'Д-Р', 'ax.X0': 'Д-Т', 'ax.dX': 'Д-Т', 'ax.xmax': 'Д-Т', 'ax.Y0': 'Д-Т', 'ax.dY': 'Д-Т',
            'ax.cell': 'Д-Т', 'nsteps': 'Д-Т', 'Hs': 'Д-Н', '*': 'Д-Н'},
    'routh': {'count': 'Д-Р', 'count11': 'Д-Р', 'zero': 'Д-Р', 'hurwitz': 'Д-Н'},
    'roots11': {'n': 'Д-Т', 're': 'Д-К', 'im': 'Д-К'},
    'roots': {'ok': 'Д-Т', 're': 'Д-К', 'im': 'Д-К', 'err': 'Д-К'},          # err — r̂ «по порядку» (ПД-20)
    'roottab': {'*.n': 'Д-Т', '*.ok': 'Д-Т', '*.c': 'Д-Н', '*.re': 'Д-К', '*.im': 'Д-К', '*.err': 'Д-К'},
    'rootq': {'valid': 'Д-Т', 'stable': 'Д-Р', 'eta': 'Д-Н', 'mu': 'Д-Н', 'psi': 'Д-Н'},
    'lah': {'x': 'Д-Т', 'code': 'Д-Р', 'exact': 'Д-Т', 'order': 'Д-Р', 'npoints': 'Д-Т', 'PhaseOff': 'Д-Т',
            'L': 'Д-Н', 'phi': 'Д-Ф'},
    'lah11': {'code': 'Д-Р', 'L': 'Д-Н', 'phi': 'Д-Ф', 'zre': 'Д-К', 'zim': 'Д-К', 'pre': 'Д-К', 'pim': 'Д-К'},
    'frqtab': {'ncut': 'Д-Р', 'ncrit': 'Д-Р', 'wcut': 'Д-К', 'wcr': 'Д-К', 'phase': 'Д-Ф', 'Lcr': 'Д-Н'},
    'freqq': {'valid': 'Д-Т', 'wcut': 'Д-К', 'w180': 'Д-К', 'wres': 'Д-К', 'wband': 'Д-К', 'pm': 'Д-Ф',
              'gm': 'Д-Н', 'A0': 'Д-Н', 'M': 'Д-Н', 'has*': 'Д-Р'},
    'nyq': {'x': 'Д-Т', 'code': 'Д-Р', '*': 'Д-Н'},
    'ach': {'x': 'Д-Т', 'code': 'Д-Р', 'npoints': 'Д-Т', 'order': 'Д-Р', 'A': 'Д-Н'},
    'stepq': {'valid': 'Д-Т', 'hasrise': 'Д-Р', 'settled': 'Д-Р', 'nosc': 'Д-Р', '*': 'Д-Н'},
    'weight': {'tend': 'Д-Р', '*': 'Д-Н'},
    'god': {'na': 'Д-Т', 'nocross': 'Д-Р', 'A': 'Д-Н', 're': 'Д-К', 'im': 'Д-К', 'Acr': 'Д-К', 'wcr': 'Д-К'},
    'rthgrid': {'na': 'Д-Т', 'nb': 'Д-Т', 'A': 'Д-Н', 'B': 'Д-Н', 'count': 'Д-Р', 'zero': 'Д-Р', 'count11': 'Д-Р',
                'order': 'Д-Т', 'P1584': 'Д-Н'},
    'min': {'ncrit': 'Д-Т', 'na': 'Д-Т', 'nb': 'Д-Т', 'count': 'Д-Р', 'skip': 'Д-Р', 'nsteps': 'Д-Т', 'maxRe': 'Д-К',
            'tr': 'Д-Р', 'T': 'Д-Т', 'Hs': 'Д-Н', 'A': 'Д-Н', 'B': 'Д-Н', 'tend': 'Д-Н', 'I1': 'Д-Н', 'I2': 'Д-Н',
            'best.*': 'Д-Р'},
}
TOL['freqqa'] = TOL['freqq']
# окна fixtures/core (golden.txt): точки FreqPoint, фаза PhaseAt, РК4 CoreTests, NiceAxis
for _m in 'alnp':
    TOL['freq_' + _m] = {'err': 'Д-Р', '*': 'Д-Н'}
TOL['phase11'] = {'phi': 'Д-Ф'}
TOL['cls_core'] = {'err': 'Д-Т', '*': 'Д-Н'}
TOL['axis'] = {'*': 'Д-Т'}
TOL['scheme']['routh'] = 'Д-Р'


def tol_class(win, q):
    """Класс допуска величины: точное имя в окне, затем шаблон («has*», «*.re»), затем «*» окна."""
    t = TOL.get(win)
    if t is None:
        raise KeyError(f'нет класса допуска для окна {win}')
    if q in t:
        return t[q]
    for k, c in t.items():
        if k != '*' and '*' in k:
            pre, post = k.split('*')
            if q.startswith(pre) and q.endswith(post):
                return c
    if '*' in t:
        return t['*']
    raise KeyError(f'нет класса допуска для {win}.{q}')


# Пометки quirk: причуда из quirks.md, решение О-1 или известное отличие Delphi из §6 спецификации (строка таблицы)
KNOWN_POLE = 'e_freq §6 FR-QLT-003 (фаза панели через полюс на оси)'
KNOWN_A0 = 'e_freq §6 FR-QLT-004 (A(0) панели — модуль в первом узле)'
KNOWN_D0 = 'd_routh §6 D₀ = 0'
KNOWN_CD = 'b_scheme М-B-014, ОВ-А-8: C, D в линейной сборке — значение ParVal после процесса (до процесса 0)'
# окна линейной сборки (режим Найквиста): их значения зависят от C, D в W, R, H, G только через состояние ParVal
LIN_WINDOWS = {'scheme', 'routh', 'roots', 'roots11', 'roottab', 'rootq', 'lah', 'lah11', 'nyq', 'ach', 'freqq', 'freqqa',
               'frqtab', 'god', 'rthgrid'}


def quirk_of(win, q, v, info):
    """Пометка величины, искажённой причудой 1.1 (Р-1) или известным отличием Delphi (§6 спецификаций).
    Буквы C, D в W, R, H, G: линейные окна берут ParVal после процесса (М-B-014, ОВ-А-8) — пометка KNOWN_CD
    добавляется к основной через «; »."""
    base = _quirk_of(win, q, v, info)
    if info.get('cd_lin') and (win in LIN_WINDOWS or (win, q) in (('cls', 'T'), ('weight', 'tend'), ('min', 'maxRe'),
                                                                  ('min', 'tr'), ('min', 'skip'))) \
            and q not in ('A', 'B', 'x', 'na', 'nb', 'npoints', 'code', 'exact'):
        return KNOWN_CD if base is None else base + '; ' + KNOWN_CD
    return base


def _quirk_of(win, q, v, info):
    if win in ('god', 'rthgrid') and q in ('A', 'B'):
        return 'Q-001'
    if win in ('routh', 'roots', 'roots11', 'rootq', 'roottab') and info.get('d0zero'):
        if win != 'roottab' or q.split('.')[0] in ('cden', 'cnum', 'onum'):
            return KNOWN_D0
    if q == 'count11':
        return 'Q-003'
    if win == 'frqtab' and q in ('phase', 'Lcr'):
        return 'Q-004'
    if win == 'frqtab' and info.get('reduced'):
        return 'Q-005'
    if win in ('freqq', 'freqqa'):
        if q in ('pm', 'w180', 'gm', 'has180') and info.get('jwpole'):
            return KNOWN_POLE
        if q in ('A0', 'M', 'wband', 'hasband', 'hasres', 'wres'):
            return KNOWN_A0
    if info.get('delay') and ((win == 'cls' and q in ('y', 'u', 'e')) or win == 'stepq'
                              or (win == 'weight' and q not in ('tend', 't'))
                              or (win == 'min' and (q in ('I1', 'I2') or q.startswith('best.')))):
        return 'О-1'
    if (win == 'cls' and q == 'nsteps') or (win == 'min' and q in ('nsteps', 'tend')):
        return 'Q-006'
    return None


# ----------------------------------------------------------------------------------- выгрузка → JSON

def parse_dump(path):
    cur = None
    with open(path, encoding='utf-8-sig') as fh:
        for line in fh:
            line = line.rstrip('\n')
            if not line or line.startswith('#'):
                continue
            if line.startswith('V '):
                cur = {'id': line[2:].strip(), 'rows': [], 'msgs': []}
            elif line == 'END':
                yield cur
                cur = None
            else:
                kind, rest = line[0], line[2:]
                if kind == 'S':
                    win, name, text = rest.split(' ', 2)
                    cur['msgs'].append({'window': win, 'name': name, 'text': text})
                else:
                    win, name, arg, val = rest.split(' ')
                    cur['rows'].append((kind, win, name, arg, val))


def group_rows(rows):
    """(вид, окно, величина) → список (аргумент, значение) в порядке выгрузки."""
    groups = {}
    order = []
    for kind, win, name, arg, val in rows:
        key = (kind, win, name)
        if key not in groups:
            groups[key] = []
            order.append(key)
        groups[key].append((arg, val))
    return [(k, groups[k]) for k in order]


def has_delay(v):
    dtypes = {4: 5, 5: 2, 8: 5, 9: 2, 20: 2}
    for k in 'WRHG':
        e = v['elements'].get(k)
        if e and e['type'] == 21 and 'exp(' in e.get('formula', ''):
            return True
        if e and e['type'] in dtypes:
            i = dtypes[e['type']] - 1
            p = e['params'][i] if i < len(e['params']) else '0'
            if p in 'ABCD' and p:
                p = v.get('letters', {}).get(p, '0')
            try:
                if abs(float(p or '0')) >= 1e-10:
                    return True
            except ValueError:
                pass
    return False


def dump_info(v, rows):
    """Признаки варианта для пометок: запаздывание, сокращение порядка ЛАЧХ, D₀ = 0, полюс разомкнутой на jω."""
    info = {'delay': has_delay(v)}
    for k in 'WRHG':
        e = v['elements'].get(k)
        if e and (any(p in ('C', 'D') for p in e['params']) or (e['type'] == 21 and any(ch in e.get('formula', '') for ch in 'CD'))):
            info['cd_lin'] = True
    get = lambda w, q: [r for r in rows if r[1] == w and r[2] == q]  # noqa: E731
    so, lo = get('scheme', 'order'), get('lah', 'order')
    if so and lo and int(lo[0][4]) < int(so[0][4]):
        info['reduced'] = True
    p0 = [r for r in get('scheme', 'P1584') if r[3] == '0']
    if p0 and hex80_to_fraction(p0[0][4]) == 0:
        info['d0zero'] = True
    re_ = {r[3]: hex80_to_fraction(r[4]) for r in get('roottab', 'oden.re')}
    im_ = {r[3]: hex80_to_fraction(r[4]) for r in get('roottab', 'oden.im')}
    for k, x in re_.items():
        y = im_.get(k, 0)
        if y > 0 and abs(x) <= Fraction(1, 10 ** 9) * (abs(x) + abs(y)):
            info['jwpole'] = True
    return info


def write_records(path, head, values, tail):
    """JSON с одной записью values в строке: дифф в git читаем."""
    with open(path, 'w', encoding='utf-8', newline='\n') as fh:
        h = json.dumps(head, ensure_ascii=False, separators=(',', ':'))
        fh.write(h[:-1] + ',"values":[\n')
        fh.write(',\n'.join(json.dumps(e, ensure_ascii=False, separators=(',', ':')) for e in values))
        fh.write('\n],' + json.dumps(tail, ensure_ascii=False, separators=(',', ':'))[1:] + '\n')


def cmd_delphi(a):
    vs = {v['id']: v for v in json.load(open(a.variants, encoding='utf-8'))['variants']}
    os.makedirs(a.out, exist_ok=True)
    total = 0
    nfiles = 0
    for rec in parse_dump(a.dump):
        v = vs.get(rec['id'])
        if v is None:
            print('нет описания варианта', rec['id'], file=sys.stderr)
            continue
        info = dump_info(v, rec['rows'])
        values = []
        for (kind, win, name), items in group_rows(rec['rows']):
            ent = {'window': win, 'quantity': name, 'tol': tol_class(win, name), 'quirk': quirk_of(win, name, v, info),
                   'args': [x for x, _ in items]}
            if kind == 'Q':
                ent['hex80'] = [h for _, h in items]
                ent['dec'] = [hex_to_dec(h) for _, h in items]
            else:
                ent['int'] = [int(x) for _, x in items]
            total += len(items)
            values.append(ent)
        head = {'schema': SCHEMA_DELPHI, 'id': v['id'], 'class': v['class'], 'title': v['title'],
                'input': {k: v[k] for k in v if k not in ('id', 'class', 'title')},
                'source': {'program': 'tests/OracleDump.exe', 'branch': 'oracle', 'base': 'v2-delphi-final',
                           'commit': a.commit or None},
                'count': sum(len(e['args']) for e in values)}
        write_records(os.path.join(a.out, f"{v['id']}.json"), head, values, {'messages': rec['msgs']})
        nfiles += 1
    print(f'файлов {nfiles}, значений {total}')


# ----------------------------------------------------------------------------------- golden.txt → JSON

CORE_CASES = [c['title'] for c in core_variants()]


def core_quantity(key):
    """Ключ строки golden.txt → (окно, величина, аргумент)."""
    m = re.match(r'^(P13DC|P14B0|P1584|P1658)\[(\d+)\]$', key)
    if m:
        return 'scheme', m.group(1), m.group(2)
    m = re.match(r'^root(\d+) (re|im)$', key)
    if m:
        return 'roots11', m.group(2), m.group(1)
    m = re.match(r'^freq ([alnp]) x=(\S+) (err|re|im|res)$', key)
    if m:
        return 'freq_' + m.group(1), m.group(3), m.group(2)
    m = re.match(r'^phase x=(\S+)$', key)
    if m:
        return 'phase11', 'phi', m.group(1)
    m = re.match(r'^cls t=(\d+) (y|u)$', key)
    if m:
        return 'cls_core', m.group(2), m.group(1)
    m = re.match(r'^axis(\d+) (org|step|max)$', key)
    if m:
        return 'axis', m.group(2), m.group(1)
    if key in ('err', 'order', 'routh', 'cls err'):
        return ('cls_core' if key == 'cls err' else 'scheme'), key.split()[-1], '-'
    raise ValueError(key)


def cmd_core(a):
    sections = []
    cur = None
    n = 0
    with open(a.golden, encoding='cp1251', newline='') as fh:
        for ln, line in enumerate(fh, 1):
            line = line.rstrip('\r\n')
            if line.startswith('== '):
                cur = {'title': line[3:], 'rows': [], 'line': ln}
                sections.append(cur)
                continue
            parts = line.split(' ')
            # ключ может содержать пробелы: значение — последние один (целое) или два (hex, десятичное) поля
            if re.fullmatch(r'[0-9A-F]{20}', parts[-2]) if len(parts) >= 3 else False:
                key, hx, dec = ' '.join(parts[:-2]), parts[-2], parts[-1]
                cur['rows'].append((key, hx, dec, ln))
            else:
                key, iv = ' '.join(parts[:-1]), parts[-1]
                cur['rows'].append((key, None, iv, ln))
            n += 1
    os.makedirs(a.out, exist_ok=True)
    total = 0
    index = []
    for i, s in enumerate(sections):
        name = f'core{i + 1:02d}' if s['title'] != 'NiceAxis' else 'niceaxis'
        vals = {}
        order = []
        for key, hx, dec, ln in s['rows']:
            win, q, arg = core_quantity(key)
            k = (win, q)
            if k not in vals:
                vals[k] = {'window': win, 'quantity': q, 'tol': tol_class(win, q), 'quirk': None, 'args': [], 'golden_key': []}
                order.append(k)
            e = vals[k]
            e['args'].append(arg)
            e['golden_key'].append(key)
            e.setdefault('line', []).append(ln)
            if hx is None:
                e.setdefault('int', []).append(int(dec))
            else:
                e.setdefault('hex80', []).append(hx)
                e.setdefault('dec', []).append(hex_to_dec(hx))
                e.setdefault('golden_dec', []).append(dec)
            total += 1
        variant_id = None
        for v in core_variants():
            if v['title'] == s['title']:
                variant_id = v['id']
        out = {'schema': SCHEMA_CORE, 'section': i + 1, 'title': s['title'], 'variant': variant_id, 'line': s['line'],
               'source': {'file': 'CONTROL_src/tests/golden.txt', 'program': 'tests/CoreTests.dpr', 'tag': 'v2-delphi-final'},
               'count': len(s['rows']), 'values': [vals[k] for k in order]}
        with open(os.path.join(a.out, name + '.json'), 'w', encoding='utf-8', newline='\n') as fh:
            json.dump(out, fh, ensure_ascii=False, indent=1)
            fh.write('\n')
        index.append({'file': name + '.json', 'title': s['title'], 'count': len(s['rows'])})
    print(f'разделов {len(sections)}, строк {n}, значений {total}')


def core_to_golden(core_dir):
    """Обратный перевод fixtures/core → текст golden.txt (проверка «бит в бит»): строки по номерам line."""
    files = sorted(f for f in os.listdir(core_dir) if f.endswith('.json'))
    rows = []
    for f in files:
        d = json.load(open(os.path.join(core_dir, f), encoding='utf-8'))
        rows.append((d['line'], '== ' + d['title']))
        for e in d['values']:
            for j, key in enumerate(e['golden_key']):
                if 'int' in e:
                    rows.append((e['line'][j], f"{key} {e['int'][j]}"))
                else:
                    rows.append((e['line'][j], f"{key} {e['hex80'][j]} {e['golden_dec'][j]}"))
    rows.sort()
    return ''.join(r + '\n' for _, r in rows)


def cmd_check_core(a):
    text = core_to_golden(a.core)
    raw = open(a.golden, 'rb').read()
    gold = raw.decode('cp1251').replace('\r\n', '\n')
    same_bytes = text.replace('\n', '\r\n').encode('cp1251') == raw
    nval = sum(1 for l in gold.splitlines() if not l.startswith('== '))
    if text == gold and same_bytes:
        print(f'fixtures/core = golden.txt бит в бит (cp1251, CRLF): строк {len(gold.splitlines())}, значений {nval}')
        return 0
    a_l, b_l = text.splitlines(), gold.splitlines()
    for i, (x, y) in enumerate(zip(a_l, b_l)):
        if x != y:
            print('отличие в строке', i + 1, repr(x), repr(y))
            break
    print('НЕ СОВПАДАЕТ', len(a_l), len(b_l))
    return 1


# ----------------------------------------------------------------------------------- таблицы оригинала

NUM = r'[-+]?(?:\d+\.\d*|\.\d+|\d+)(?:[Ee][-+]?\d+)?'


def _nums(line):
    return [(m.start(), m.group()) for m in re.finditer(r'(?<![\w.])' + NUM + r'(?![\w.])', line)]


def parse_tab_blocks(path):
    """Control.tab (cp1251, CRLF): блоки между строками даты. Строка даты исключается (ПД-33, ОМ-I-2)."""
    text = open(path, 'rb').read().decode('cp1251')
    blocks, cur = [], None
    for line in text.split('\r\n'):
        if re.fullmatch(r'\d{2}\.\d{2}\.\d{4} \d{2}:\d{2}:\d{2}', line.strip()):
            cur = []
            blocks.append(cur)
            continue
        if cur is not None:
            cur.append(line)
    return blocks


def tab_block_json(lines):
    """Один блок таблицы → только числа по смыслу полей (без форматированного текста)."""
    body = '\n'.join(lines)
    if 'частота среза' in body:
        dash = [i for i, l in enumerate(lines) if l.startswith('-----')]
        rows = []
        for l in lines[dash[2] + 1:dash[3]] if len(dash) >= 4 else []:
            r = {}
            for c, t in _nums(l):
                k = 'wcr' if c < 14 else 'Lcr' if c < 28 else 'wcut' if c < 44 else 'phase'
                r[k] = t
            if r:
                rows.append(r)
        return {'kind': 'frqtab', 'rows': rows}
    if 'Критерий Рауса' in body:
        out = {'kind': 'routh', 'grid': {}, 'rows': []}
        for l in lines:
            m = re.match(r'^([AB]) от(.*?)до(.*?)с шагом(.*)$', l)
            if m:
                out['grid'][m.group(1)] = [m.group(2).strip(), m.group(3).strip(), m.group(4).strip()]
            m = re.match(r'^ ?[B ]\s+(\d+) \|(.*)$', l)
            if m and '|' in l:
                cells = [l[i:i + 3].strip() for i in range(l.index('|') + 2, len(l.rstrip()), 3)]
                out['rows'].append({'j': int(m.group(1)), 'cells': cells})
        return out
    if 'корни передаточной' in body:
        out = {'kind': 'roots', 'letters': {}, 'den': [], 'num': []}
        sect = None
        for l in lines:
            m = re.match(r'^\s*([AB]) = (\S*)', l)
            if m and sect is None:
                out['letters'][m.group(1)] = m.group(2)
                m2 = re.search(r'B = (\S*)', l)
                if m2:
                    out['letters']['B'] = m2.group(1)
            if 'Знаменатель' in l:
                sect = 'den'
            elif 'Числитель' in l:
                sect = 'num'
            elif sect and re.match(r'^\s*\d+\s', l):
                ns = _nums(l)
                row = {'k': ns[0][1], 'coef': ns[1][1] if len(ns) > 1 and ns[1][0] < 22 else ''}
                rest = [t for c, t in ns[1:] if c >= 22]
                if rest:
                    row['re'] = rest[0]
                    row['im'] = rest[1] if len(rest) > 1 else ''
                out[sect].append(row)
        return out
    if 'Качество процесса' in body:
        out = {'kind': 'min', 'best': []}
        for l in lines:
            m = re.search(r'Просчитано вариантов (\d+)', l)
            if m:
                out['count'] = int(m.group(1))
            m = re.match(r'^([AB]) от(.*?)до(.*?)с шагом(.*)$', l)
            if m:
                out.setdefault('grid', {})[m.group(1)] = [m.group(2).strip(), m.group(3).strip(), m.group(4).strip()]
            m = re.match(r'^([123])\.\s+(' + NUM + r')\s+(' + NUM + r')\s+(' + NUM + r')\s+(' + NUM + r')\s+(' + NUM + r')\s*$', l)
            if m:
                out['best'].append({'crit': int(m.group(1)), 'I1': m.group(2), 'I2': m.group(3), 'tr': m.group(4),
                                    'A': m.group(5), 'B': m.group(6)})
            m = re.search(r'прерван на варианте (\d+) по A, (\d+) по B', l)
            if m:
                out['interrupted'] = [int(m.group(1)), int(m.group(2))]
            for k in ('C', 'D'):
                m = re.search(k + r' = (' + NUM + ')', l)
                if m:
                    out[k] = m.group(1)
        return out
    return {'kind': 'unknown', 'numbers': [t for l in lines for _, t in _nums(l)]}


def cmd_original(a):
    vs = {v['id']: v for v in json.load(open(os.path.join(FIX, 'variants.json'), encoding='utf-8'))['variants']}  # noqa
    os.makedirs(a.out, exist_ok=True)
    n = 0
    kinds = {}
    for f in sorted(os.listdir(a.dir)):
        if not f.endswith('.tab'):
            continue
        vid = f[:-4]
        tables = [tab_block_json(b) for b in parse_tab_blocks(os.path.join(a.dir, f))]
        for t in tables:
            kinds[t['kind']] = kinds.get(t['kind'], 0) + 1
        v = vs.get(vid, {})
        out = {'schema': SCHEMA_ORIG, 'id': vid, 'title': v.get('title'), 'input_ref': 'fixtures/variants.json',
               'source': {'program': 'CONTROL 1.1 (ТАУ-3, оригинал)', 'file': 'Control.tab',
                          'note': 'только числа; строка даты и текст таблиц не переносятся'},
               'tables': tables}
        with open(os.path.join(a.out, vid + '.json'), 'w', encoding='utf-8', newline='\n') as fh:
            json.dump(out, fh, ensure_ascii=False, indent=1)
            fh.write('\n')
        n += 1
    print(f'вариантов {n}, таблиц: ' + ', '.join(f'{k} {c}' for k, c in sorted(kinds.items())))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sp = ap.add_subparsers(dest='cmd', required=True)
    p = sp.add_parser('variants')
    p.add_argument('--seed', type=int, default=14)
    p.add_argument('--out', required=True, help='вход выгрузчика (текст)')
    p.add_argument('--json', default=os.path.join(FIX, 'variants.json'))
    p = sp.add_parser('delphi')
    p.add_argument('dump')
    p.add_argument('--out', required=True)
    p.add_argument('--variants', default=os.path.join(FIX, 'variants.json'))
    p.add_argument('--commit', default='', help='коммит выгрузчика в ветке oracle (поле source.commit)')
    p = sp.add_parser('core')
    p.add_argument('golden')
    p.add_argument('--out', required=True)
    p = sp.add_parser('original')
    p.add_argument('dir')
    p.add_argument('--out', required=True)
    p = sp.add_parser('check-core')
    p.add_argument('golden')
    p.add_argument('--core', default=os.path.join(FIX, 'core'))
    a = ap.parse_args()
    if hasattr(sys.stdout, 'reconfigure'):
        sys.stdout.reconfigure(encoding='utf-8')
    rc = {'variants': cmd_variants, 'delphi': cmd_delphi, 'core': cmd_core, 'check-core': cmd_check_core,
          'original': cmd_original}[a.cmd](a)
    sys.exit(rc or 0)


if __name__ == '__main__':
    main()
