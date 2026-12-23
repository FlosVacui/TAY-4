"""Сверка эталонов Delphi (fixtures/delphi) с оракулом mpmath 1.5 (подэтап 1.4).

  python tools/fixtures_check.py [--dir fixtures/delphi] [--only ID,ID] [--jobs N] [--subprocess] [--report ФАЙЛ.json]
  python tools/fixtures_check.py --selftest      # классы допуска и мутации M1–M6, N1–N11, P1–P16, Q1–Q27: каждая обязана дать «сверх допуска»

Для каждого варианта строится точная модель метода 1.1 (пара В, tolerances.md §3.2): звенья — точные дроби
из десятичного текста параметров (звено-формула — тот же разбор, что TFParse), запаздывание — точной дробью Паде
того же порядка, сборка — те же произведения, что BuildSystemOf. По ней оракул (`python -m oracle <команда>`; по
умолчанию тот же код вызывается в процессе через oracle.cli.run, ключ --subprocess запускает отдельный процесс на
каждый запрос) даёт корни, Раус, частотные точки, запасы. Клетки Рауса сверяются точным счётом на битах Extended
из hex80 (ПД-27). Процесс РК4 и интегралы I₁, I₂ сверяются с моделью метода в mpmath (тот же РК4 с шагом Delphi;
выход линейной системы от реализации не зависит). Допуски — ПД-1 с параметрами пары Б (Э-1).

Итог: «в допуске» (с E_м метода — с пояснением), «помечено» (причуда или известное отличие Delphi из §6, пометка
quirk в fixtures, отклонение совпало с описанным), «сверх допуска». Печатает сводку; полный отчёт — --report.
"""
from __future__ import annotations

import argparse
import functools
import json
import math
import os
import subprocess
import sys
from concurrent.futures import ProcessPoolExecutor
from fractions import Fraction

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..'))
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.dirname(__file__))

import mpmath as mp  # noqa: E402
mp.mp.dps = 40          # печать разностей с 21 знаком (числа Delphi переводятся в mpf без потерь)
from fixtures_gen import hex80_to_fraction  # noqa: E402
import process_model as pm  # noqa: E402

U = 2.0 ** -53          # f64
UE = 2.0 ** -64         # Extended
UD = 2.0 ** -104        # double-double
RHO = U + UE            # ρ_вх пары Б
UW = UD + UE            # u_w пары Б
MPAR = 16               # m: множителей-параметров в одночлене (грубая граница ПД-4)
EPS10 = 1e-10
PADE = {4: [1, 20, 180, 840, 1680], 2: [1, 6, 12]}
USE_SUBPROCESS = False


# ------------------------------------------------------------------------------------ оракул

def oracle(cmd, req):
    if USE_SUBPROCESS:
        r = subprocess.run([sys.executable, '-m', 'oracle', cmd, '-'], input=json.dumps(req), capture_output=True,
                           text=True, encoding='utf-8', cwd=ROOT)
        out = json.loads(r.stdout)
    else:
        from oracle import cli
        try:
            out = json.loads(json.dumps(cli.run(cmd, req)))
        except Exception as exc:  # как python -m oracle: ошибка — ответ с полем error
            out = {'error': str(exc) or type(exc).__name__, 'type': type(exc).__name__}
    return out


def num(x):
    """Ответ оракула (строка, {exact, value}, {re, im}) → mpf/mpc."""
    if isinstance(x, dict):
        if 'value' in x:
            return mp.mpf(x['value'])
        return mp.mpc(x['re'], x['im'])
    return mp.mpf(x)


def fs(x: Fraction) -> str:
    return str(x.numerator) if x.denominator == 1 else f'{x.numerator}/{x.denominator}'


# ------------------------------------------------------------------------------------ модель метода

def dec(t: str) -> Fraction:
    t = (t or '').strip().replace(',', '.')
    if t == '':
        return Fraction(0)
    return Fraction(t)


def pmul(a, b):
    r = [Fraction(0)] * (len(a) + len(b) - 1)
    for i, x in enumerate(a):
        if x:
            for j, y in enumerate(b):
                r[i + j] += x * y
    return r


def padd(a, b):
    n = max(len(a), len(b))
    a = [0] * (n - len(a)) + list(a)
    b = [0] * (n - len(b)) + list(b)
    return [x + y for x, y in zip(a, b)]


def trim(c):
    i = 0
    while i < len(c) - 1 and c[i] == 0:
        i += 1
    return c[i:]


def elem_tf(typ, P, rlet):
    """ElemTFOf без Паде: (числитель, знаменатель, τ, есть_запаздывание, ошибка). P — 1…20, rlet — буквы R (Q-029)."""
    p = lambda i: P[i]  # noqa: E731
    tau, delay, bad = Fraction(0), False, False
    if typ == 1:
        n, d = [p(1)], [Fraction(1)]
    elif typ == 2:
        if abs(p(3)) >= EPS10 or rlet.get(3, '0') != '0':
            n, d = [p(3) + p(4) * p(1), p(1) + p(4) * p(2), p(2)], [p(4), Fraction(1), Fraction(0)]
        else:
            n, d = [p(1), p(2)], [Fraction(1), Fraction(0)]
        if abs(n[-1]) < EPS10 and rlet.get(2, '0') == '0':
            n, d = n[:-1], d[:-1]
    elif typ == 3:
        n, d = [p(1)], [p(2), Fraction(1)]
    elif typ == 4:
        n, d = [p(2) * p(1), p(1)], [p(4) * p(3), p(4) + p(3), Fraction(1), Fraction(0)]
        tau, delay = p(5), True
    elif typ == 5:
        n, d = [p(1)], [p(4) * p(3), p(4) + p(3), Fraction(1)]
        tau, delay = p(2), True
    elif typ == 6:
        n, d = [p(2) * p(1), p(1)], [Fraction(1), Fraction(0)]
    elif typ == 7:
        n, d = [p(4) * p(3) * p(1), p(1) * (p(4) + p(3)), p(1)], [p(2), Fraction(1), Fraction(0)]
    elif typ == 8:
        n = [p(1)]
        d = [p(3) * p(3) * p(2), p(3) * p(3) + p(4) * p(3) * p(2) * 2, p(2) + p(4) * p(3) * 2, Fraction(1), Fraction(0)]
        tau, delay = p(5), True
    elif typ == 9:
        n = [p(4) * p(3) * p(1), p(1) * (p(4) + p(3)), p(1)]
        d = [p(6) * p(6) * p(5), p(6) * p(6) + p(7) * p(6) * p(5) * 2, p(5) + p(7) * p(6) * 2, Fraction(1)]
        tau, delay = p(2), True
    elif typ == 10:
        n, d = [Fraction(1)], [p(1), Fraction(1)]
    elif typ == 11:
        n, d = [Fraction(1), Fraction(0)], [p(1), Fraction(1)]
    elif typ == 12:
        n = [p(1) * p(i + 2) for i in range(9)]
        d = [p(i + 11) for i in range(10)]
    elif typ == 13:
        n, d = [p(1)], [Fraction(1), Fraction(0), Fraction(0)]
    elif typ == 14:
        n, d = [p(1), Fraction(0)], [p(2), Fraction(1)]
    elif typ == 15:
        n, d = [p(1)], [p(2) * p(2), p(3) * p(2) * 2, Fraction(1)]
    elif typ == 16:
        n, d = [p(1)], [p(2) * p(2), Fraction(0), Fraction(1)]
    elif typ == 17:
        n, d = [-(p(1) * p(2)), p(1)], [p(2), Fraction(1)]
    elif typ == 18:
        n, d = [p(1) * p(2), p(1)], [p(3), Fraction(1)]
    elif typ == 19:
        if p(3) == 0:
            n, d = [p(1) * p(2), p(1)], [p(2), Fraction(0)]
        elif p(4) <= 0:
            return None
        else:
            n = [p(1) * p(2) * p(3) * (1 + 1 / p(4)), p(1) * (p(2) + p(3) / p(4)), p(1)]
            d = [p(2) * p(3) / p(4), p(2), Fraction(0)]
    elif typ == 20:
        n, d = [p(1)], [Fraction(1)]
        tau, delay = p(2), True
    else:
        return None
    if not (delay and abs(tau) >= EPS10):
        tau = Fraction(0)
    return {'num': trim(n), 'den': trim(d), 'tau': tau}


class FormulaError(Exception):
    pass


def parse_formula(text, A, B):
    """Звено-формула (тип 21): тот же разбор и та же нормализация, что TFParse.pas (NormRat), в точных дробях.
    Возвращает (числитель, знаменатель по убыванию степеней, τ)."""
    t = text.replace('\u2212', '-').replace('·', '*').replace('×', '*').replace('÷', '/').replace(',', '.')
    pos = 0

    def ws():
        nonlocal pos
        while pos < len(t) and t[pos] == ' ':
            pos += 1

    def cur():
        ws()
        return t[pos] if pos < len(t) else ''

    def ptrim(c):           # по возрастанию степеней: старшие нули
        c = list(c)
        while len(c) > 1 and c[-1] == 0:
            c.pop()
        return c

    def pprod(a, b):
        r = [Fraction(0)] * (len(a) + len(b) - 1)
        for i, x in enumerate(a):
            for j, y in enumerate(b):
                r[i + j] += x * y
        return r

    def psum(a, b, minus):
        n = max(len(a), len(b))
        a = list(a) + [Fraction(0)] * (n - len(a))
        b = list(b) + [Fraction(0)] * (n - len(b))
        return [x - y if minus else x + y for x, y in zip(a, b)]

    def norm(Nn, Dd, tau):
        Nn, Dd = ptrim(Nn), ptrim(Dd)
        if all(x == 0 for x in Dd):
            raise FormulaError('деление на нуль')
        if all(x == 0 for x in Nn):
            return [Fraction(0)], [Fraction(1)], tau
        ln = next(i for i, x in enumerate(Nn) if x != 0)
        ld = next(i for i, x in enumerate(Dd) if x != 0)
        k = min(ln, ld)
        Nn, Dd = Nn[k:], Dd[k:]
        if Dd[-1] < 0:
            Nn, Dd = [-x for x in Nn], [-x for x in Dd]
        return Nn, Dd, tau

    def const(v):
        return ([Fraction(v)], [Fraction(1)], Fraction(0))

    def mul(a, b):
        return norm(pprod(a[0], b[0]), pprod(a[1], b[1]), a[2] + b[2])

    def div(a, b):
        if all(x == 0 for x in b[0]):
            raise FormulaError('деление на нуль')
        return norm(pprod(a[0], b[1]), pprod(a[1], b[0]), a[2] - b[2])

    def add(a, b, minus):
        if all(x == 0 for x in a[0]):
            return ([-x for x in b[0]], b[1], b[2]) if minus else b
        if all(x == 0 for x in b[0]):
            return a
        if a[2] != b[2]:
            raise FormulaError('разные запаздывания')
        if ptrim(a[1]) == ptrim(b[1]):
            return norm(psum(a[0], b[0], minus), a[1], a[2])
        return norm(psum(pprod(a[0], b[1]), pprod(b[0], a[1]), minus), pprod(a[1], b[1]), a[2])

    def expr():
        nonlocal pos
        r = term()
        while cur() in ('+', '-'):
            m = cur() == '-'
            pos += 1
            r = add(r, term(), m)
        return r

    def term():
        nonlocal pos
        r = signed()
        while True:
            c = cur()
            if c == '*':
                pos += 1
                r = mul(r, signed())
            elif c == '/':
                pos += 1
                r = div(r, signed())
            elif c and (c in 'pPAB(' or t.startswith('exp', pos)):
                r = mul(r, power())          # неявное умножение
            else:
                return r

    def signed():
        nonlocal pos
        neg = False
        while cur() in ('+', '-'):
            neg ^= cur() == '-'
            pos += 1
        r = power()
        return ([-x for x in r[0]], r[1], r[2]) if neg else r

    def power():
        nonlocal pos
        r = atom()
        if cur() == '^':
            pos += 1
            if cur() == '(':
                pos += 1
                e = intnum()
                assert cur() == ')'
                pos += 1
            else:
                e = intnum()
            res = const(1)
            if e > 0:
                res = r
                for _ in range(2, e + 1):
                    res = mul(res, r)
            r = res
        return r

    def intnum():
        nonlocal pos
        ws()
        st = pos
        while pos < len(t) and t[pos].isdigit():
            pos += 1
        return int(t[st:pos])

    def atom():
        nonlocal pos
        c = cur()
        if c in 'pP':
            pos += 1
            return ([Fraction(0), Fraction(1)], [Fraction(1)], Fraction(0))
        if c == 'A':
            pos += 1
            return const(A)
        if c == 'B':
            pos += 1
            return const(B)
        if c == '(':
            pos += 1
            r = expr()
            if cur() != ')':
                raise FormulaError('нет закрывающей скобки')
            pos += 1
            return r
        if t.startswith('exp', pos):
            pos += 3
            assert cur() == '('
            pos += 1
            a = expr()
            assert cur() == ')'
            pos += 1
            # аргумент −a·p: числитель — одночлен степени 1, знаменатель — константа
            n_, d_ = ptrim(a[0]), ptrim(a[1])
            if len(d_) != 1 or len(n_) != 2 or n_[0] != 0 or -n_[1] / d_[0] < 0:
                raise FormulaError('exp: аргумент не вида −a·p')
            return ([Fraction(1)], [Fraction(1)], -n_[1] / d_[0])
        m = __import__('re').match(r'(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?', t[pos:])
        if not m:
            raise FormulaError(f'неожиданный знак в позиции {pos + 1}')
        pos += m.end()
        return const(Fraction(m.group(0)))

    r = expr()
    if cur():
        raise FormulaError('лишние знаки')
    Nn, Dd, tau = r
    return list(reversed(Nn)), list(reversed(Dd)), tau


def pade_poly(order, x):
    tab = PADE[order]
    return [Fraction(tab[i]) * x ** (order - i) for i in range(order + 1)]


def build_model(v, letters=None, pade=True, cls=False):
    """Сборка как BuildSystemOf: точные многочлены и мажоранты М-B-040 (по модулям).
    Буквы C и D BuildSystem подставляет в ParVal только в режиме процесса, но насовсем: после первого счёта процесса
    частотные окна видят значение C, D (до него — 0, ApplyElemsCore). Выгрузчик собирает процесс первым (DumpScheme),
    поэтому во всех окнах выгрузки C и D уже подставлены; модель делает так же. cls оставлен для ясности вызовов."""
    lv = {k: dec(t) for k, t in v.get('letters', {}).items()}
    if letters:
        lv.update(letters)
    rlet = {}
    re_ = v['elements'].get('R')
    if re_:
        for i, t in enumerate(re_['params'], 1):
            if t in ('A', 'B', 'C', 'D'):
                rlet[i] = t
    tfs = {}
    for k in 'WRHG':
        e = v['elements'].get(k) or ({'type': 1, 'params': ['1']} if k in 'RH' else {'type': 1, 'params': []})
        if e['type'] == 21:
            try:
                n_, d_, tau_ = parse_formula(e['formula'], lv.get('A', Fraction(0)), lv.get('B', Fraction(0)))
            except FormulaError:
                return None
            tfs[k] = {'num': trim(n_), 'den': trim(d_), 'tau': tau_ if abs(tau_) >= EPS10 else Fraction(0)}
            continue
        P = {}
        for i in range(1, 21):
            t = e['params'][i - 1] if i - 1 < len(e['params']) else ''
            P[i] = lv.get(t, Fraction(0)) if t in ('A', 'B', 'C', 'D') else dec(t)
        tf = elem_tf(e['type'], P, rlet)
        if tf is None:
            return None
        tfs[k] = tf
    out = {'links': tfs}
    padded = {}
    for k, tf in tfs.items():
        n, d = list(tf['num']), list(tf['den'])
        if pade and tf['tau'] != 0:
            n = pmul(n, pade_poly(v['pade'], -tf['tau']))
            d = pmul(d, pade_poly(v['pade'], tf['tau']))
        n, d = trim(n), trim(d)
        if len(n) > len(d):
            return None
        n = [Fraction(0)] * (len(d) - len(n)) + n
        padded[k] = (n, d)
    out['padded'] = padded

    def assemble(get, add, mul):
        Rn, Rd = get('R'); Wn, Wd = get('W'); Hn, Hd = get('H'); Gn, Gd = get('G')
        p13 = mul(mul(Rn, Wn), Gd)
        p1658 = mul(p13, Hd)
        p13 = mul(p13, Hn)
        p14 = mul(Hd, Wd)
        p1584 = mul(mul(p14, Rn), Gn)
        p14 = mul(mul(p14, Rd), Gd)
        if v['openpt'] == 1:
            p14 = add(p14, p1584)
            p1584 = add(p14, p13)
        else:
            p13 = add(p1584, p13)
            p1584 = add(p13, p14)
        return p13, p14, p1584, p1658

    out['P13DC'], out['P14B0'], out['P1584'], out['P1658'] = assemble(lambda k: padded[k], padd, pmul)
    ab = lambda c: [abs(float(x)) for x in c]  # noqa: E731
    fmul = lambda a, b: [float(x) for x in pmul([Fraction(t) for t in a], [Fraction(t) for t in b])]  # noqa: E731
    out['M13'], out['M14'], out['M1584'], out['M1658'] = assemble(lambda k: (ab(padded[k][0]), ab(padded[k][1])),
                                                                  lambda a, b: [x + y for x, y in zip(a, b)], fmul)
    out['order'] = len(out['P1584']) - 1
    out['delay'] = any(tf['tau'] != 0 for tf in tfs.values())
    return out


def oracle_scheme(model, pade):
    """Схема для оракула: звенья с точным τ (pade=False) или с дробью Паде (pade=True, τ = 0)."""
    sch = {}
    for k in 'WRHG':
        if pade:
            n, d = model['padded'][k]
            sch[k] = {'num': [fs(x) for x in trim(n)], 'den': [fs(x) for x in d]}
        else:
            tf = model['links'][k]
            sch[k] = {'num': [fs(x) for x in tf['num']], 'den': [fs(x) for x in tf['den']], 'tau': fs(tf['tau'])}
    return sch


# ------------------------------------------------------------------------------------ записи сверки

class Rep:
    def __init__(self, vid):
        self.vid = vid
        self.rows = []
        self.skips = []
        self.near = []               # почти равные решения процесса (ПД-23): окно, шаг, решение, g, T(g), ветвь

    def add(self, win, q, arg, delphi, ref, tol, ok, reason='', quirk=None, extra=None, known=False):
        """ok — в допуске (возможно, с E_м метода); known — вне допуска, но это причуда или известное отличие Delphi
        (пометка quirk в fixtures), и отклонение совпало с описанным в §6; иначе — «сверх допуска»."""
        d = {'id': self.vid, 'window': win, 'quantity': q, 'arg': arg, 'delphi': str(delphi), 'ref': str(ref),
             'diff': float(abs(delphi - ref)) if not isinstance(delphi, (str, bool)) and not isinstance(ref, (str, bool)) else None,
             'tol': float(tol) if tol is not None else None, 'ok': bool(ok), 'known': bool(known and not ok),
             'reason': reason, 'quirk': quirk}
        if d['diff'] is not None:
            def tompf(x):
                return mp.mpf(x.numerator) / x.denominator if isinstance(x, Fraction) else mp.mpf(x)
            with mp.workdps(40):
                d['diff21'] = mp.nstr(abs(tompf(delphi) - tompf(ref)), 21)
        if d['diff'] is not None and d['tol']:
            d['ratio'] = d['diff'] / d['tol']
        if extra:
            d.update(extra)
        self.rows.append(d)

    def skip(self, win, q, n, reason):
        self.skips.append({'id': self.vid, 'window': win, 'quantity': q, 'n': n, 'reason': reason})


def vals(fx):
    """fixtures/delphi → {(окно, величина): {арг: значение}} (Fraction из hex80, int)."""
    out = {}
    for e in fx['values']:
        d = {}
        if 'hex80' in e:
            for a, h in zip(e['args'], e['hex80']):
                d[a] = hex80_to_fraction(h)
        else:
            for a, i in zip(e['args'], e['int']):
                d[a] = i
        out[(e['window'], e['quantity'])] = d
    return out


def tol_coef(x, M, n):
    """ПД-1, пара Б: коэффициент сборки x с мажорантой M, степень n."""
    return 4 * U * abs(x) + (MPAR * RHO + 8 * (n + 1) * UW) * M


def bm(M, r):
    s = 0.0
    for c in M:
        s = s * r + c
    return s


# ------------------------------------------------------------------------------------ корни

BAIRSTOW_REL = 1e-9    # «около 12 цифр» (tolerances.md §6): граница ошибки Бэрстоу у простого корня, отн. к max(1, |z|)


def check_roots(rep, win, dre, dim, poly, M, quirk=None, bairstow=False, known=False):
    """Корни Delphi против корней оракула многочлена модели (Д-К, ПД-16…19). Бэрстоу сверх допуска по κ принимается,
    только если корень оракула лежит в круге Вейерштрасса r̂ вокруг корня Delphi (М-C-052, ПД-20) И отклонение не больше
    BAIRSTOW_REL^(1/μ)·max(1, |z|). Возвращает (ответ оракула, [(корень, T, μ)])."""
    n = len(poly) - 1
    if n < 1:
        return None, []
    r = oracle('roots', {'poly': [fs(c) for c in poly], 'dps': 30})
    if 'error' in r:
        rep.skip(win, 're/im', n, 'оракул: ' + r['error'])
        return None, []
    roots = []
    for z in r['roots']:
        for _ in range(z['mult']):
            roots.append((complex(float(num(z['z']).real), float(num(z['z']).imag)), z['mult']))
    a0 = abs(float(poly[0]))
    sig = MPAR * RHO + 8 * (n + 1) * UW
    # группы: точные кратные; радиусы
    distinct = []
    for z in r['roots']:
        distinct.append((complex(float(num(z['z']).real), float(num(z['z']).imag)), z['mult']))
    tols = []
    for c, mu in distinct:
        others = 1.0
        for c2, mu2 in distinct:
            if c2 != c:
                others *= abs(c - c2) ** mu2
        if mu == 1:
            T = 4 * U * abs(c) + sig * bm(M, abs(c)) / (a0 * others) if others > 0 else float('inf')
        else:
            R = (sig * bm(M, abs(c)) / (a0 * max(others, 1e-300))) ** (1.0 / mu)
            for _ in range(30):
                den = a0
                for c2, mu2 in distinct:
                    if c2 != c:
                        den *= max(abs(c - c2) - R, 1e-300) ** mu2
                R = (sig * bm(M, abs(c) + R) / den) ** (1.0 / mu)
            T = 4 * U * abs(c) + R
        tols.append(T)
    exp = []
    for (c, mu), T in zip(distinct, tols):
        exp += [(c, T, mu)] * mu
    tolinfo = list(zip([c for c, _ in distinct], tols, [m for _, m in distinct]))
    got = [complex(float(dre[str(k)]), float(dim[str(k)])) for k in range(1, len(dre) + 1) if str(k) in dre]
    if len(got) != len(exp):
        rep.add(win, 'n', '-', len(got), len(exp), 0, False, 'число корней Delphi не равно степени многочлена модели',
                quirk, known=known)
        return r, tolinfo
    from scipy.optimize import linear_sum_assignment
    import numpy as np
    cost = np.array([[(abs(g - e[0]) / e[1]) ** 2 if e[1] > 0 else (0.0 if g == e[0] else 1e300) for e in exp] for g in got])
    cost = np.minimum(cost, 1e300)
    ri, ci = linear_sum_assignment(cost)
    # круги Вейерштрасса вокруг корней Delphi (для Бэрстоу, М-C-052)
    wr = None
    if bairstow:
        with mp.workdps(40):
            pc = [mp.mpf(c.numerator) / c.denominator for c in poly]
            gz = [mp.mpc(g.real, g.imag) for g in got]
            wr = []
            for i, g in enumerate(gz):
                pv = mp.polyval(pc, g)
                d = pc[0]
                for j, h in enumerate(gz):
                    if j != i:
                        d *= (g - h)
                wr.append(float(n * abs(pv) / abs(d)) if d != 0 else float('inf'))
    comp = None
    if bairstow and wr:
        # связные компоненты кругов Вейерштрасса вокруг корней Delphi: компонента из k кругов содержит k корней
        comp = list(range(len(got)))
        def find(i):
            while comp[i] != i:
                i = comp[i]
            return i
        for i in range(len(got)):
            for j in range(i + 1, len(got)):
                if abs(got[i] - got[j]) <= wr[i] + wr[j]:
                    comp[find(i)] = find(j)
    for i, j in zip(ri, ci):
        g = got[i]
        c, T, mu = exp[j]
        dist = abs(g - c)
        ok = dist <= T
        reason = ''
        extra = {'delphi': f'{g}', 'ref': f'{c}', 'mult': mu}
        if not ok and bairstow and wr:
            bound = BAIRSTOW_REL ** (1.0 / mu) * max(1.0, abs(c))
            extra['bairstow_bound'] = bound
            extra['bairstow_ratio'] = dist / bound
            mem = [k for k in range(len(got)) if find(k) == find(i)]
            inside = sum(1 for e in exp if any(abs(e[0] - got[k]) <= wr[k] for k in mem))
            covered = dist <= wr[i] * 1.0000001 or (any(abs(c - got[k]) <= wr[k] for k in mem) and inside >= len(mem))
            if covered and dist <= bound:
                ok = True
                reason = (f'Бэрстоу (около 12 цифр): корень оракула в кругах r̂ (М-C-052, ПД-20), '
                          f'|Δz| ≤ {BAIRSTOW_REL:g}^(1/μ)·max(1,|z|), μ = {mu}')
            else:
                reason = 'Бэрстоу: ' + ('нет покрытия кругами r̂' if not covered else f'|Δz| > {BAIRSTOW_REL:g}^(1/μ)·max(1,|z|)')
        elif not ok and mu > 1:
            reason = f'группа кратности {mu}'
        rep.add(win, 'z', str(i + 1), mp.mpf(dist), 0, T, ok, reason, quirk, extra, known=known and not ok)
    return r, tolinfo


# ------------------------------------------------------------------------------------ частоты

def kappa(polys, Ms, w):
    """κ_c(W) = Σ_P B_P(ω)/|P(jω)| (таблица 5.1)."""
    k = 0.0
    for P, M in zip(polys, Ms):
        pj = complex(0)
        for c in P:
            pj = pj * complex(0, w) + float(c)
        if abs(pj) == 0:
            return float('inf')
        k += bm(M, w) / abs(pj)
    return k


def omega_of(x: Fraction):
    with mp.workdps(50):
        xs = mp.mpf(x.numerator) / x.denominator
        return mp.nstr(mp.power(10, xs), 45)


def freq_points(sch, channel, xs):
    """Оракул freq на списке lg ω (Fraction) → список точек."""
    r = oracle('freq', {'scheme': sch, 'channel': channel, 'omega': [omega_of(x) for x in xs], 'dps': 30})
    if 'error' in r:
        return None, r['error']
    return r['points'], None


def channel_polys(model, ch, pade):
    """Многочлены канала (по модели, для κ_c) и их мажоранты."""
    if ch == 'phi':
        return [model['P1658'], model['P1584']], [model['M1658'], model['M1584']]
    if ch == 'h':
        return [model['P13DC'], model['P14B0']], [model['M13'], model['M14']]
    return [model['P13DC'], model['P14B0']], [model['M13'], model['M14']]


def tau_total(model):
    return float(sum(tf['tau'] for tf in model['links'].values()))


def check_freq_window(rep, win, V, model, v, pade, phase_stats):
    """lah, lah11, nyq, ach: точки Delphi против оракула (точное запаздывание или та же дробь Паде)."""
    ch = {'ach': 'phi'}.get(win, 'h' if v['openpt'] == 1 else 'x')
    xs_key = 'lah' if win == 'lah11' else win
    X = V.get((xs_key, 'x'))
    if not X:
        return
    codes = V.get((win, 'code'), {})
    args = [a for a in X if codes.get(a, 0) == 0]
    if not args:
        return
    sch = oracle_scheme(model, pade)
    pts, err = freq_points(sch, ch, [X[a] for a in args])
    if pts is None:
        rep.skip(win, '*', len(args), 'оракул: ' + err)
        return
    polys, Ms = channel_polys(model, ch, pade)
    N = model['order']
    cn = 8 * (N + 1)
    ttot = 0.0 if pade else tau_total(model)
    phase_pts = []
    rb = lah11_root_errors(V, model, rep) if win == 'lah11' else None
    for a, p in zip(args, pts):
        x = float(X[a])
        w = float(num(p['omega']))
        Wre, Wim = num(p['U']), num(p['V'])
        A = abs(mp.mpc(Wre, Wim))
        kc = kappa(polys, Ms, w)
        sp = MPAR + N * (1 + 2.31 * abs(x)) + w * ttot
        relW = RHO * sp + cn * UW * kc          # относительная ошибка |W| и абсолютная фазы (рад)
        if win in ('lah', 'lah11'):
            if (win, 'L') in V and a in V[(win, 'L')]:
                L = V[(win, 'L')][a]
                Lr = num(p['L'])
                T = 4 * U * abs(float(Lr)) + 8.686 * (4 * U + relW)
                rep.add(win, 'L', a, mp.mpf(L.numerator) / L.denominator, Lr, T, abs(float(L) - float(Lr)) <= T)
            if (win, 'phi') in V and a in V[(win, 'phi')]:
                ph = float(V[(win, 'phi')][a])
                phr = float(num(p['phi_deg']))
                T = 180 / math.pi * (4 * U * abs(math.radians(phr)) + relW)
                if win == 'lah11' and rb is not None:
                    T += 1.5 * math.degrees(sum(dz / max(abs(complex(0, w) - z), 1e-300) for z, dz in rb))
                dlt = ph - phr
                k = round(dlt / 360.0)
                phase_pts.append((a, ph, phr, T, k))
        elif win == 'nyq':
            T = 4 * U * float(A) + relW * float(A)
            for q, ref in (('re', Wre), ('im', Wim)):
                if (win, q) in V and a in V[(win, q)]:
                    dv = V[(win, q)][a]
                    rep.add(win, q, a, mp.mpf(dv.numerator) / dv.denominator, ref, T, abs(float(dv) - float(ref)) <= T)
            # Попов: Re W и ω·Im W
            for q, ref, s in (('pre', Wre, 1.0), ('pim', Wim * w, w)):
                if (win, q) in V and a in V[(win, q)]:
                    dv = V[(win, q)][a]
                    Tp = 4 * U * abs(float(ref)) + relW * float(A) * s
                    rep.add(win, q, a, mp.mpf(dv.numerator) / dv.denominator, ref, Tp, abs(float(dv) - float(ref)) <= Tp)
        elif win == 'ach':
            if (win, 'A') in V and a in V[(win, 'A')]:
                dv = V[(win, 'A')][a]
                T = 4 * U * float(A) + relW * float(A)
                rep.add(win, 'A', a, mp.mpf(dv.numerator) / dv.denominator, A, T, abs(float(dv) - float(A)) <= T)
    if phase_pts:
        # ПД-11: развёрнутая фаза; число оборотов — одно на всю кривую и равное правилу опоры (вопрос 1.5 (а))
        k_rule = phase_branch_rule(model, v)
        ks = {}
        for pt in phase_pts:
            ks[pt[4]] = ks.get(pt[4], 0) + 1
        k_curve = max(ks, key=ks.get)
        for a, ph, phr, T, k in phase_pts:
            d = ph - phr - 360.0 * k
            phase_stats.setdefault((win, k), 0)
            phase_stats[(win, k)] += 1
            ok = abs(d) <= T and k == k_curve and k == k_rule
            if k != k_curve:
                rsn = f'оборот в точке ({360 * k}°) не равен обороту кривой ({360 * k_curve}°): потеря или лишний оборот'
            elif k != k_rule:
                rsn = f'оборот кривой {360 * k}° не равен правилу опоры {360 * k_rule}° (М-E-005 против оракула)'
            elif k != 0:
                rsn = f'опора ветви: М-E-005 (начало в [−180°; 180°)) против оракула (−90°·ν, −180° при c < 0): {360 * k}°'
            elif win == 'lah11' and abs(ph - phr) > 180 / math.pi * (4 * U * abs(math.radians(phr))) and abs(d) <= T:
                rsn = 'фаза по корням Бэрстоу (PhaseRoots 1.1): допуск плюс 1,5·Σ|Δz|/|jω − z| по выгруженным корням'
            else:
                rsn = ''
            rep.add(win, 'phi', a, mp.mpf(ph), mp.mpf(phr + 360.0 * k), T, ok, rsn, extra={'branch': 360 * k})


def phase_branch_rule(model, v):
    """Разность опор фазы Delphi (М-E-005: arg c + 90°·q, приведённая к [−180°; 180°)) и оракула (90°·q, −180° при c < 0)
    в оборотах. c — отношение младших ненулевых коэффициентов числителя и знаменателя разомкнутой системы, q — число
    нулей минус число полюсов в нуле."""
    Nn, Dd = trim(model['P13DC']), trim(model['P14B0'])
    if all(x == 0 for x in Nn) or all(x == 0 for x in Dd):
        return 0
    zn = next(i for i, x in enumerate(reversed(Nn)) if x != 0)
    zd = next(i for i, x in enumerate(reversed(Dd)) if x != 0)
    c = list(reversed(Nn))[zn] / list(reversed(Dd))[zd]
    q = zn - zd
    phi_d = (180 if c < 0 else 0) + 90 * q
    phi_d = (phi_d + 180) % 360 - 180
    phi_o = 90 * q - (180 if c < 0 else 0)
    return round((phi_d - phi_o) / 360)


def lah11_root_errors(V, model, rep=None):
    """Корни Бэрстоу, по которым считает фаза lah11 (выгружены), против корней оракула тех же многочленов с Паде
    (после снятия общего множителя p, как в окне): [(корень оракула, |Δz|)]."""
    from scipy.optimize import linear_sum_assignment
    import numpy as np
    Nn, Dd = trim(model['P13DC']), trim(model['P14B0'])
    k = 0
    while len(Nn) > 1 and len(Dd) > 1 and Nn[-1] == 0 and Dd[-1] == 0:
        Nn, Dd = Nn[:-1], Dd[:-1]
        k += 1
    out = []
    bad = False
    for poly, qr, qi in ((Nn, 'zre', 'zim'), (Dd, 'pre', 'pim')):
        R, I = V.get(('lah11', qr), {}), V.get(('lah11', qi), {})
        got = [complex(float(R[a]), float(I[a])) for a in sorted(R, key=int)]
        if len(poly) < 2:
            continue
        r = oracle('roots', {'poly': [fs(c) for c in poly], 'dps': 25})
        if 'error' in r:
            return None
        ref = [complex(float(num(z['z']).real), float(num(z['z']).imag)) for z in r['roots'] for _ in range(z['mult'])]
        if len(ref) != len(got):
            # недостающие или лишние корни — ошибка выгрузки (Д-Т), а не «нет эталона»
            if rep is not None:
                rep.add('lah11', qr[0] + '.n', '-', len(got), len(ref), 0, False,
                        'число выгруженных корней Бэрстоу не равно степени многочлена')
            bad = True
            continue
        mult = [z['mult'] for z in r['roots'] for _ in range(z['mult'])]
        cost = np.array([[abs(g - z) for z in ref] for g in got])
        ri, ci = linear_sum_assignment(cost)
        for i, j in zip(ri, ci):
            dz = abs(got[i] - ref[j])
            bound = BAIRSTOW_REL ** (1.0 / mult[j]) * max(1.0, abs(ref[j]))
            ok = dz <= bound
            if rep is not None:
                rep.add('lah11', qr[0] + '.z', str(i + 1), mp.mpf(dz), 0, bound, ok,
                        'корень Бэрстоу (PhaseRoots): |Δz| ≤ (1e-9)^(1/μ)·max(1,|z|)' if ok else
                        'корень Бэрстоу вне границы (1e-9)^(1/μ)·max(1,|z|): допуск фазы не расширяется',
                        extra={'delphi': f'{got[i]}', 'ref': f'{ref[j]}', 'mult': mult[j]})
            if not ok:
                bad = True
            out.append((ref[j], dz))
    return None if bad else out


# ------------------------------------------------------------------------------------ РК4: модель метода

def rk4_model(Nc, Dc, h, nsteps, f=1, need=None, dps=30, deriv=False, w0=False):
    """Выход y_k = C x_k (+ d f) РК4 с шагом h для Φ = Nc/Dc при постоянном f от нулевого состояния.
    Выход РК4 линейной системы зависит только от передаточной функции (марковские параметры), поэтому
    берётся управляемая каноническая форма. need — номера шагов для выдачи; deriv — ещё dy/dt = C(Ax + Bf)."""
    with mp.workdps(dps):
        D = [mp.mpf(c.numerator) / c.denominator for c in Dc]
        Nn = [mp.mpf(c.numerator) / c.denominator for c in Nc]
        while len(D) > 1 and D[0] == 0:
            D = D[1:]
        n = len(D) - 1
        a0 = D[0]
        D = [c / a0 for c in D]
        Nn = [c / a0 for c in Nn]
        Nn = [mp.mpf(0)] * (n + 1 - len(Nn)) + Nn if len(Nn) <= n + 1 else Nn[-(n + 1):]
        d = Nn[0]
        Nr = [Nn[i] - d * D[i] for i in range(n + 1)]       # строго правильная часть
        # x' = A x + B f; A — сопровождающая (последняя строка −D), B = e_n; y = C x + d f, C[i] = Nr[n − i]
        A = mp.zeros(n, n)
        for i in range(n - 1):
            A[i, i + 1] = 1
        for j in range(n):
            A[n - 1, j] = -D[n - j]
        B = mp.zeros(n, 1)
        B[n - 1] = 1
        C = mp.zeros(1, n)
        for j in range(n):
            C[0, j] = Nr[n - j]
        hh = mp.mpf(h.numerator) / h.denominator
        I = mp.eye(n)
        hA = A * hh
        R = I + hA + hA ** 2 / 2 + hA ** 3 / 6 + hA ** 4 / 24
        S = (I * hh + hA * hh / 2 + hA ** 2 * hh / 6 + hA ** 3 * hh / 24) * B * f
        CA = C * A
        CB = (C * B)[0, 0]
        if w0:
            return CB * f
        x = mp.zeros(n, 1)
        ys = {}
        for k in range(1, nsteps + 1):
            x = R * x + S
            if need is None or k in need:
                y = (C * x)[0, 0] + d * f
                ys[k] = (y, (CA * x)[0, 0] + CB * f) if deriv else y
        return ys


def const_input(v):
    """Постоянное воздействие f (тип 1 с a1 = a2 = 0) и нулевые g, v, z → значение f, иначе None.
    Буквы A…D в параметрах воздействий — значения букв варианта."""
    f = v['elements'].get('f', {'type': 1, 'params': ['1']})
    if f['type'] != 1:
        return None
    L = v.get('letters', {})
    ps = [L.get(p, '0') if p in ('A', 'B', 'C', 'D') else p for p in f['params']] + [''] * 4
    if dec(ps[1]) != 0 or dec(ps[2]) != 0:
        return None
    val = dec(ps[0])
    lim = abs(dec(ps[3]))
    if lim > EPS10 and abs(val) > lim:
        val = lim if val > 0 else -lim
    for k in 'gvz':
        e = v['elements'].get(k)
        if e and not (e['type'] == 1 and all(dec(t) == 0 for t in e['params'][:3])):
            return None
    return val


# ------------------------------------------------------------------------------------ сверка варианта

QUIRK = {}     # (окно, величина) → пометка quirk текущего варианта
PROCESS_WINDOWS = ('cls', 'weight', 'min', 'stepq')
PROC_REASON = {}     # окно или (окно, величина) → почему не сверено (текущий вариант)


def has_mark(key, part):
    """Есть ли у величины пометка, содержащая part. «Помечено» засчитывается только для пометки, которая описывает
    именно это отклонение (D₀ = 0, FR-QLT-003, Q-003), а не любую."""
    return part in (QUIRK.get(key) or '')


def check_variant(path):
    global QUIRK
    fx = json.load(open(path, encoding='utf-8'))
    PROC_REASON.clear()
    QUIRK = {(e['window'], e['quantity']): e.get('quirk') for e in fx['values']}
    v = dict(fx['input'])
    v['id'] = fx['id']
    rep = Rep(fx['id'])
    phase_stats = {}
    V = vals(fx)
    try:
        check_inventory(rep, fx, V, v)
        _check(fx, v, V, rep, phase_stats)
    except Exception as exc:  # отказ сверки — тоже запись
        import traceback
        rep.skip('*', '*', 0, 'исключение сверки: ' + repr(exc) + ' ' + traceback.format_exc().splitlines()[-2])
    # величины без строки сверки и без причины пропуска: нет эталона в оракуле 1.5 или модели метода
    done = {(r['window'], r['quantity']) for r in rep.rows}
    done |= {(r['window'], 're') for r in rep.rows if r['quantity'] == 'z'} | {(r['window'], 'im') for r in rep.rows if r['quantity'] == 'z'}
    done |= {('roottab', r['quantity'][:-2] + s_) for r in rep.rows if r['window'] == 'roottab' and r['quantity'].endswith('.z')
             for s_ in ('.re', '.im')}
    for q2, qs in (('z.z', ('zre', 'zim')), ('p.z', ('pre', 'pim'))):
        if ('lah11', q2) in done:
            done |= {('lah11', q) for q in qs}
    skipped = {sk['window'] for sk in rep.skips}
    have = {(r['window'], r['quantity'], r['arg']) for r in rep.rows}
    for e in fx['values']:
        w, q = e['window'], e['quantity']
        if w in PROCESS_WINDOWS:              # здесь учёт по каждому значению, включая t
            n = sum((w, q, a) not in have for a in e['args'])
            if n:
                rep.skip(w, q, n, PROC_REASON.get((w, q)) or PROC_REASON.get(w) or 'значение не сверялось')
            continue
        if w == 'input' or q in ('x', 't', 'code', 'npoints') or w in skipped:
            continue
        if (w, q) in done:
            continue
        if q == 'err' or q.endswith('.err'):
            rep.skip(w, q, len(e['args']), 'нет эталона: оценка погрешности RootsV2 (Extended, свои ветви при n ≤ 2) — не формула '
                     'М-C-017; сверка r̂/r «по порядку» (ПД-20) отложена')
            continue
        rep.skip(w, q, len(e['args']), 'нет эталона: величину не даёт оракул 1.5 и модель метода в скрипте')
    return {'id': fx['id'], 'class': fx['class'], 'rows': rep.rows, 'skips': rep.skips, 'near': rep.near,
            'phase': {f'{w}:{k}': n for (w, k), n in phase_stats.items()}}


def _check(fx, v, V, rep, phase_stats):
    err = V.get(('scheme', 'err'), {}).get('-', 1)
    model = build_model(v, pade=True)
    nl = V.get(('input', 'NL'), {}).get('-', 0)
    if err != 0 or model is None:
        check_process(rep, V, v, nl, fx.get('messages', []))        # код ошибки сборки процесса
        rep.skip('scheme', '*', 1, 'сборка Delphi — ошибка (сообщение сверяется по Д-Т в 4.x)' if err else 'модель не собрана')
        return
    N = model['order']
    # --- сборка
    order = V[('scheme', 'order')]['-']
    rep.add('scheme', 'order', '-', order, N, 0, order == N)
    for q, Mq in (('P13DC', 'M13'), ('P14B0', 'M14'), ('P1584', 'M1584'), ('P1658', 'M1658')):
        D = V.get(('scheme', q), {})
        for i, c in enumerate(model[q]):
            if str(i) in D:
                T = tol_coef(float(c), model[Mq][i], N)
                dv = D[str(i)]
                rep.add('scheme', q, str(i), mp.mpf(dv.numerator) / dv.denominator, mp.mpf(c.numerator) / c.denominator,
                        T, abs(float(dv - c)) <= T)
    for k, q in (('W', 'TauW'), ('H', 'TauH'), ('G', 'TauG')):
        if ('scheme', q) in V:
            t = model['links'][k]['tau']
            dv = V[('scheme', q)]['-']
            T = 4 * U * float(abs(t)) + RHO * float(abs(t))
            rep.add('scheme', q, '-', float(dv), float(t), T, abs(float(dv - t)) <= T)
    # сборка оракула (без запаздывания): D оракула пропорционален P1584 модели
    if not model['delay']:
        r = oracle('scheme', {'scheme': oracle_scheme(model, False)})
        if 'char_terms' in r and len(r['char_terms']) == 1:
            od = [Fraction(x) for x in r['char_terms'][0]['poly']]
            md = trim(model['P1584'])
            same = len(od) == len(md) and all(a * md[0] == b * od[0] for a, b in zip(od, md))
            rep.add('scheme', 'D_oracle', '-', int(same), 1, 0, same, '' if same else 'модель сборки ≠ D оракула')
    poly = trim(model['P1584'])
    M = model['M1584'][len(model['P1584']) - len(poly):]
    # --- корни: Аберт — Эрлих (окна) и Бэрстоу (1.1)
    r, rtol = None, []
    if ('roots', 're') in V:
        r, rtol = check_roots(rep, 'roots', V[('roots', 're')], V[('roots', 'im')], poly, M,
                              quirk=QUIRK.get(('roots', 're')), known=has_mark(('roots', 're'), 'D₀'))
    if ('roots11', 're') in V:
        check_roots(rep, 'roots11', V[('roots11', 're')], V[('roots11', 'im')], poly, M, bairstow=True,
                    quirk=QUIRK.get(('roots11', 're')), known=has_mark(('roots11', 're'), 'D₀'))
    check_roottab(rep, V, model)
    # --- Раус: клетка Delphi против точного счёта на битах Extended из hex80 (ПД-27), диапазон ПД-28 у оси
    bits = [V[('scheme', 'P1584')][str(i)] for i in range(N + 1)] if ('scheme', 'P1584') in V else None
    if bits:
        check_routh_cell(rep, 'routh', '-', V.get(('routh', 'count'), {}).get('-'), V.get(('routh', 'count11'), {}).get('-'),
                         V.get(('routh', 'zero'), {}).get('-'),
                         bits, rtol)
        H = V.get(('routh', 'hurwitz'), {})
        ro = oracle('routh', {'poly': [fs(c) for c in poly]})
        if H and 'hurwitz' in ro:
            sgn = -1 if poly[0] < 0 else 1
            import numpy as np
            a = [float(c) * sgn for c in poly]
            n = len(a) - 1
            for k in range(1, n + 1):
                if str(k) not in H:
                    continue
                ref = num(ro['hurwitz'][k - 1])          # оракул нормирует знак a0 > 0, как HurwitzDets
                Hm = np.array([[a[2 * j - i + 1] if 0 <= 2 * j - i + 1 <= n else 0.0 for j in range(k)] for i in range(k)])
                S = 0.0
                Ha = np.abs(Hm)
                for i in range(k):
                    for j in range(k):
                        mnr = np.delete(np.delete(Hm, i, 0), j, 1)
                        S += Ha[i, j] * abs(np.linalg.det(mnr)) if k > 1 else Ha[i, j]
                T = 4 * U * abs(float(ref)) + (MPAR * RHO + 8 * (k + 1) * UW) * S
                dv = H[str(k)]
                rep.add('routh', 'hurwitz', str(k), mp.mpf(dv.numerator) / dv.denominator, ref, T, abs(float(dv) - float(ref)) <= T)
    # --- показатели корней
    if r and r.get('stable') and ('rootq', 'eta') in V:
        eta = num(r['eta'])
        de = V[('rootq', 'eta')]['-']
        # строка «Re z, Im z, η» таблицы 5.1: T(η) = T(Re z*) корня с наибольшей Re (у группы — радиус R_μ)
        zs = max(rtol, key=lambda t: t[0].real) if rtol else None
        Tre = zs[1] if zs else float('inf')
        rep.add('rootq', 'eta', '-', mp.mpf(de.numerator) / de.denominator, eta, Tre, abs(float(de) - float(eta)) <= Tre)
    if rtol and ('rootq', 'stable') in V:
        check_rootq(rep, V, rtol)
    if ('scheme', 'KRG') in V:
        kr = model['padded']['R'][0][0] / model['padded']['R'][1][0]
        kg = model['padded']['G'][0][0] / model['padded']['G'][1][0]
        ref = kr * kg
        dv = V[('scheme', 'KRG')]['-']
        T = 4 * U * abs(float(ref)) + (MPAR * RHO + 4 * UW) * abs(float(ref))
        rep.add('scheme', 'KRG', '-', mp.mpf(dv.numerator) / dv.denominator, mp.mpf(ref.numerator) / ref.denominator, T,
                abs(float(dv - ref)) <= T)
    # --- частотные окна
    for win in ('lah', 'nyq', 'ach'):
        check_freq_window(rep, win, V, model, v, False, phase_stats)
    if model['delay'] and ('lah11', 'phi') in V:
        check_freq_window(rep, 'lah11', V, model, v, True, phase_stats)
    check_margins(rep, V, model, v)
    # --- процесс, весовая, поиск минимума, годограф, Раус по сетке
    if r and ('cls', 'T') in V and not nl:
        mx = max(float(num(z['z']).real) for z in r['roots'])
        Tref = round(-6.0 / mx * 10) / 10 if mx < -0.6 else 10.0
        g = 60 / abs(mx) - (math.floor(60 / abs(mx)) + 0.5) if mx < 0 else 1
        dT = float(V[('cls', 'T')]['-'])
        near = abs(g) < 1e-9 or abs(mx + 0.6) < 1e-12
        rep.add('cls', 'T', '-', dT, Tref, 0, abs(dT - Tref) < 1e-12 or near, 'почти равный случай (ПД-26)' if near else '')
    if r and ('weight', 'tend') in V and not nl:
        # Analysis.ProcessSpan: Round(−6/max Re·10)/10 при max Re < −0.6, не меньше 0.1; иначе 10
        mx = max(float(num(z['z']).real) for z in r['roots'])
        Tref = max(0.1, round(-6.0 / mx * 10) / 10) if mx < -0.6 else 10.0
        g = 60 / abs(mx) - (math.floor(60 / abs(mx)) + 0.5) if mx < 0 else 1
        dT = float(V[('weight', 'tend')]['-'])
        near = abs(g) < 1e-9 or abs(mx + 0.6) < 1e-12
        rep.add('weight', 'tend', '-', dT, Tref, 0, abs(dT - Tref) < 1e-12 or near, 'почти равный случай (ПД-26)' if near else '')
    check_process(rep, V, v, nl, fx.get('messages', []))
    check_god(rep, V, v)
    check_rthgrid(rep, V, v)
    check_nodes(rep, V, v)
    check_min(rep, V, v, nl)


def check_margins(rep, V, model, v):
    """Таблица частот (регула фальси до |L| < 1e-5 дБ, Q-004, Q-005) и панель показателей (FreqQuality)."""
    ch = 'h' if v['openpt'] == 1 else 'x'
    sch = oracle_scheme(model, False)
    mg = oracle('margins', {'scheme': sch, 'channel': ch, 'dps': 25})
    if 'error' in mg:
        rep.skip('freqq', '*', 1, 'оракул margins: ' + mg['error'])
        return
    cross = [num(c['omega']) for c in mg.get('crossover', [])]
    pcross = [num(c['omega']) for c in mg.get('phase_crossover', [])]

    def dLdlnw(w):
        pts, _ = freq_points(sch, ch, [Fraction(mp.nstr(mp.log10(w * (1 - mp.mpf('1e-6'))), 30)),
                                        Fraction(mp.nstr(mp.log10(w * (1 + mp.mpf('1e-6'))), 30))])
        if not pts:
            return None, None
        dl = (num(pts[1]['L']) - num(pts[0]['L'])) / mp.mpf('2e-6')
        dp = (num(pts[1]['phi_deg']) - num(pts[0]['phi_deg'])) / mp.mpf('2e-6')
        return float(abs(dl)), float(abs(dp))

    # таблица частот: lg ω от −2 до 2, первая частота среза и критические частоты
    wc = V.get(('frqtab', 'wcut'), {})
    for a, w in wc.items():
        wf = float(w)
        if not cross:
            rep.add('frqtab', 'wcut', a, wf, 'нет', 0, False, 'у оракула нет частоты среза')
            continue
        ref = min(cross, key=lambda c: abs(float(c) - wf))
        dl, dp = dLdlnw(ref)
        T = 4 * U * float(ref) + (1e-5 / dl * float(ref) if dl else 0) + 1e-12 * float(ref)
        ok = abs(wf - float(ref)) <= T
        rsn = 'регула фальси: останов |L| < 1e-5 дБ (E_м)'
        if not ok and abs(math.log10(wf) - math.log10(float(ref))) <= 1e-3:
            ok, rsn = True, 'регула фальси: останов по ширине скобки 0.001 по lg ω (E_м)'
        rep.add('frqtab', 'wcut', a, wf, ref, T, ok, rsn, QUIRK.get(('frqtab', 'wcut')))
        ph = V.get(('frqtab', 'phase'), {}).get(a)
        if ph is not None:
            pts, _ = freq_points(sch, ch, [Fraction(mp.nstr(mp.log10(ref), 30))])
            pts2, _ = freq_points(sch, ch, [Fraction(mp.nstr(mp.log10(ref) + mp.mpf('0.005'), 30))])
            if pts and pts2:
                phr = float(num(pts[0]['phi_deg']))
                d = float(ph) - phr
                k = round(d / 360)
                Tph = 1.01 * abs(float(num(pts2[0]['phi_deg'])) - phr) + 1e-9
                rep.add('frqtab', 'phase', a, float(ph), phr + 360 * k, Tph, abs(d - 360 * k) <= Tph,
                        'Q-004: фаза в узле сетки после пересечения (до 0.005 по lg ω)', 'Q-004')
    wcr = V.get(('frqtab', 'wcr'), {})
    for a, w in wcr.items():
        wf = float(w)
        if not pcross:
            rep.add('frqtab', 'wcr', a, wf, 'нет', 0, False, 'у оракула нет частоты −180°')
            continue
        ref = min(pcross, key=lambda c: abs(float(c) - wf))
        dl, dp = dLdlnw(ref)
        T = 4 * U * float(ref) + (1e-5 / dp * float(ref) if dp else 0)
        ok = abs(wf - float(ref)) <= T
        rsn = 'регула фальси: останов |Δφ| < 1e-5° (E_м)'
        if not ok and abs(math.log10(wf) - math.log10(float(ref))) <= 1e-3:
            ok, rsn = True, 'регула фальси: останов по ширине скобки 0.001 по lg ω (E_м)'
        rep.add('frqtab', 'wcr', a, wf, ref, T, ok, rsn)
        Lc = V.get(('frqtab', 'Lcr'), {}).get(a)
        if Lc is not None:
            pts, _ = freq_points(sch, ch, [Fraction(mp.nstr(mp.log10(ref), 30))])
            pts2, _ = freq_points(sch, ch, [Fraction(mp.nstr(mp.log10(ref) + mp.mpf('0.005'), 30))])
            if pts and pts2:
                Lr = float(num(pts[0]['L']))
                # узел после пересечения — не дальше 0.005 по lg ω: допуск — изменение L на этом шаге (участок монотонный)
                TL = 1.01 * abs(float(num(pts2[0]['L'])) - Lr) + 1e-9
                rep.add('frqtab', 'Lcr', a, float(Lc), Lr, TL, abs(float(Lc) - Lr) <= TL,
                        'Q-004: уровень в узле сетки после пересечения (до 0.005 по lg ω)', QUIRK.get(('frqtab', 'Lcr')))
    # число частот среза и критических частот таблицы: модель метода TFrqForm.Build — узлы lg ω = −2 + 0.005k, смена знака
    # между узлами, регула фальси (RegulaFalsi) по значениям оракула; частота засчитывается, только если останов был по
    # |Y| < 1e-5 (дБ или градусы), а не по ширине скобки 0.001. По одной частоте на проход (Д-Р, ПД-29)
    kb = phase_branch_rule(model, v)

    def Lx(t):
        pts, _ = freq_points(sch, ch, [Fraction(mp.nstr(t, 30))])
        return float(num(pts[0]['L']))

    def Px(t):
        pts, _ = freq_points(sch, ch, [Fraction(mp.nstr(t, 30))])
        return float(num(pts[0]['phi_deg'])) + 360 * kb

    def rf_found(f, xc):
        k = math.ceil((xc + 2) / 0.005 - 1e-12)
        b = -2 + 0.005 * k
        a = b - 0.005
        if a < -2 - 1e-12 or b > 2 + 1e-12:
            return None
        ya, yb = f(a), f(b)
        if ya * yb >= 0:
            return None
        for _ in range(200):
            t = (yb * a - ya * b) / (yb - ya)
            yt = f(t)
            if abs(yt) < 1e-5:
                return True
            if yt * ya < 0:
                b, yb = t, yt
            elif yt * yb < 0:
                a, ya = t, yt
            if not abs(b - a) >= 1e-3:
                return False
        return False

    if ('frqtab', 'ncut') in V:
        ref, near = 0, False
        for c in sorted(cross):
            xc = float(mp.log10(c))
            if not -2 <= xc <= 2:
                continue
            near = near or abs((xc + 2) / 0.005 - round((xc + 2) / 0.005)) < 1e-9
            if rf_found(Lx, xc):
                ref = 1
                break
        dv = V[('frqtab', 'ncut')]['-']
        rep.add('frqtab', 'ncut', '-', dv, ref, 0, dv == ref or near,
                '' if dv == ref else ('почти равный случай: срез в узле сетки' if near else 'модель TFrqForm.Build даёт иное число'))
    if ('frqtab', 'ncrit') in V:
        ref, near = 0, False
        for target in (180.0, -180.0):
            for c in sorted(pcross):
                xc = float(mp.log10(c))
                if not -2 <= xc <= 2:
                    continue
                if abs(Px(xc) - target) > 1e-6:
                    continue
                near = near or abs((xc + 2) / 0.005 - round((xc + 2) / 0.005)) < 1e-9
                if rf_found(lambda t: Px(t) - target, xc):
                    ref += 1
                    break
        dv = V[('frqtab', 'ncrit')]['-']
        rep.add('frqtab', 'ncrit', '-', dv, ref, 0, dv == ref or near,
                '' if dv == ref else ('почти равный случай: пересечение в узле сетки' if near else 'модель TFrqForm.Build даёт иное число'))
    for win in ('freqq', 'freqqa'):
        check_panel(rep, V, model, sch, mg, win, dLdlnw)


def check_panel(rep, V, model, sch, mg, win, dLdlnw):
    """Панель «Показатели» (Quality.FreqQuality) окон ЛАЧХ/Найквиста (freqq) и АЧХ (freqqa): сетка 2000 интервалов
    по lg ω от −4 до 4, бисекция 50 шагов; уровень −180° смещён на 1e-9 рад (PhaseLevel); A0 — |Φ| в первом узле
    (ω = 1e-4, e_freq §6 FR-QLT-004); вершина — тернарный поиск; точки с |D(jω)|² < 1e-10 FreqPoint отбрасывает."""
    fq = {q: V[(win, q)]['-'] for q in ('wcut', 'pm', 'w180', 'gm', 'A0', 'M', 'wres', 'wband') if (win, q) in V}
    qk = {q: QUIRK.get((win, q)) for q in fq}
    cross4 = [c for c in mg.get('crossover', []) if mp.mpf('1e-4') <= num(c['omega']) <= mp.mpf('1e4')]
    pc4 = [c for c in mg.get('phase_crossover', []) if mp.mpf('1e-4') <= num(c['omega']) <= mp.mpf('1e4')]
    if 'wcut' in fq:
        if cross4:
            ref = min((num(c['omega']) for c in cross4), key=lambda c: abs(float(c) - float(fq['wcut'])))
            c0 = next(c for c in cross4 if num(c['omega']) == ref)
            dl, dp = dLdlnw(ref)
            slope = (dl or 1e-300) / 8.686
            T = float(ref) * (4 * U + 1e-14 / slope)
            rep.add(win, 'wcut', '-', float(fq['wcut']), ref, T, abs(float(fq['wcut']) - float(ref)) <= T)
            if 'pm' in fq:
                # ПД-11: γ панели сравнивается без приведения по модулю 360°
                pmr = num(c0['phase_margin_deg'])
                d = float(fq['pm']) - float(pmr)
                Tp = 4 * U * abs(float(pmr)) + (dp or 0) * 1e-14 / slope + 1e-12
                ok = abs(d) <= Tp
                k = round(d / 360)
                known = (not ok and 'FR-QLT-003' in (qk.get('pm') or '') and k != 0 and abs(d - 360 * k) <= Tp)
                rsn = (f'{qk.get("pm")}: Delphi сшивает фазу через полюс на оси по главным значениям, γ отличается на {360 * k}°'
                       if known else ('' if ok else 'γ не совпадает (без приведения по модулю 360°, ПД-11)'))
                rep.add(win, 'pm', '-', float(fq['pm']), float(pmr), Tp, ok, rsn, qk.get('pm'), known=known)
        else:
            rep.add(win, 'wcut', '-', float(fq['wcut']), 'нет', 0, False, 'у оракула нет частоты среза в 1e-4…1e4')
    if 'w180' in fq:
        if pc4:
            ref = min((num(c['omega']) for c in pc4), key=lambda c: abs(float(c) - float(fq['w180'])))
            c0 = next(c for c in pc4 if num(c['omega']) == ref)
            dl, dp = dLdlnw(ref)
            dln = math.degrees(1e-9) / (dp or 1e-300)          # сдвиг уровня на 1e-9 рад
            T = float(ref) * (4 * U + 1.01 * dln + 1e-14)
            ok = abs(float(fq['w180']) - float(ref)) <= T
            rep.add(win, 'w180', '-', float(fq['w180']), ref, T, ok, 'уровень −180° смещён на 1e-9 рад (E_м, PhaseLevel)')
            if 'gm' in fq:
                gmr = num(c0['gain_margin_db'])
                Tg = 4 * U * abs(float(gmr)) + (dl or 0) * 1.01 * dln + 1e-12
                rep.add(win, 'gm', '-', float(fq['gm']), gmr, Tg, abs(float(fq['gm']) - float(gmr)) <= Tg,
                        'уровень −180° смещён на 1e-9 рад (E_м)')
        else:
            # известное отличие: скачок фазы на полюсе jω принят за пересечение −180°. Проверка: ω₁₈₀ Delphi — не дальше
            # шага сетки панели (0.004 по lg ω) от полюса разомкнутой системы на мнимой оси
            rsn, known = 'у оракула нет частоты −180° в 1e-4…1e4', False
            rd = oracle('roots', {'poly': [fs(c) for c in trim(model['P14B0'])], 'dps': 20})
            for z in rd.get('roots', []):
                zz = num(z['z'])
                if abs(zz.real) < 1e-12 and zz.imag > 0 and abs(math.log10(float(fq['w180']) / float(zz.imag))) <= 0.004 + 1e-12:
                    known = 'FR-QLT-003' in (qk.get('w180') or '')
                    rsn = (f'{qk.get("w180")}: скачок фазы на полюсе jω = {mp.nstr(zz.imag, 6)} принят за пересечение −180° '
                           '(по М-E-011 скачок пересечением не считается)')
            rep.add(win, 'w180', '-', float(fq['w180']), 'нет', 0, False, rsn, qk.get('w180'), known=known)
    if any(q in fq for q in ('A0', 'M', 'wres', 'wband')):
        check_panel_closed(rep, model, sch, win, fq, qk)


PANEL_GRID = 2000                   # Quality.FreqGrid: интервалов сетки lg ω панели
PANEL_X0, PANEL_X1 = -4, 4          # GraphTools: FreqQuality(L, −4, 4)


def phi_evaluators(model, sch):
    """|Φ(jω)| и знаменатель Delphi в точке ω (mpmath, 40 знаков).
    Без запаздывания: |Φ| — оракул freq, знаменатель — CharPoly (P1584) модели, как FreqPointOf.
    С запаздыванием: Φ — QuasiRational оракула (Scheme.phi), знаменатель — его char_terms; это те же произведения
    Hd·Wd·(Rd·Gd + Rn·Gn·e^(−jωτG)) + Gd·Rn·Wn·Hn·e^(−jω(τW+τH)), что FreqPointExact (режим 'a')."""
    if not model['delay']:
        D = trim(model['P1584'])

        def D2(w):
            with mp.workdps(40):
                return mp.polyval([mp.mpf(c.numerator) / c.denominator for c in D], mp.mpc(0, w))

        def absphi(w):
            pts, _ = freq_points(sch, 'phi', [Fraction(mp.nstr(mp.log10(w), 40))])
            return num(pts[0]['A'])
        return absphi, D2
    from oracle.scheme import Scheme
    S = Scheme.from_json(sch)
    q = S.phi()
    terms = [([mp.mpf(c.numerator) / c.denominator for c in p], mp.mpf(t.numerator) / t.denominator)
             for p, t in S.char_terms()]

    def D2q(w):
        with mp.workdps(40):
            s = mp.mpc(0, w)
            return sum((mp.polyval(c, s) * mp.exp(-t * s) for c, t in terms), mp.mpc(0))

    def absphiq(w):
        with mp.workdps(40):
            return abs(q.value(mp.mpc(0, w)))
    return absphiq, D2q


def panel_first_node(D2):
    """Первый узел сетки панели, где FreqPoint не отбрасывает точку: |D(jω)|² ≥ 1e-10 (ClosedPoint, j0).
    Узел i: lg ω = −4 + i·0.004. Возвращает (i, ω) или (None, None)."""
    step = Fraction(PANEL_X1 - PANEL_X0, PANEL_GRID)
    for i in range(PANEL_GRID + 1):
        x = PANEL_X0 + i * step
        w = mp.mpf(omega_of(x))
        if float(abs(D2(w)) ** 2) >= 1e-10:
            return i, w
    return None, None


def check_panel_closed(rep, model, sch, win, fq, qk):
    """Замкнутая часть панели FreqQuality: A0 = |Φ| в первом допустимом узле сетки j0 (|D|² ≥ 1e-10, FreqPoint;
    при полюсе Φ в нуле это не ω = 1e-4), M = max|Φ|/A0 по узлам от j0, ωр — тернарный поиск, полоса — первое
    падение ниже A0/√2 после j0. Эталон: оракул peak (без запаздывания — точные корни; с несколькими запаздываниями —
    peak_numeric, берётся только при complete = grid_check = true, полоса — при bandwidth_complete = true)."""
    names = [q for q in ('A0', 'M', 'wres', 'wband') if q in fq]
    pk = oracle('peak', {'scheme': sch, 'dps': 25})
    if 'error' in pk:
        rep.skip(win, 'A0/M/wres/wband', len(names), 'оракул peak: ' + str(pk.get('error')))
        return
    numeric = pk.get('method') == 'grid'
    if numeric and not (pk.get('complete') and pk.get('grid_check')):
        rep.skip(win, 'A0/M/wres/wband', len(names), 'peak_numeric: complete или grid_check = false — максимум не доказан')
        return
    absphi, D2 = phi_evaluators(model, sch)
    j0, w0 = panel_first_node(D2)
    if j0 is None:
        rep.skip(win, 'A0/M/wres/wband', len(names), 'нет допустимых узлов Φ(jω) на сетке панели')
        return
    A0 = absphi(w0)
    x0 = PANEL_X0 + j0 * Fraction(PANEL_X1 - PANEL_X0, PANEL_GRID)
    why = (f'A0 = |Φ(jω)| в первом допустимом узле панели (lg ω = {float(x0):g}, |D|² ≥ 1e-10, FreqPoint) — '
           'определение панели (e_freq §6 FR-QLT-004); оракул взят по тому же определению')
    if 'A0' in fq:
        T = 4 * U * float(A0) + 1e-15 * float(A0)
        rep.add(win, 'A0', '-', float(fq['A0']), A0, T, abs(float(fq['A0']) - float(A0)) <= T, why, qk.get('A0'))
    # вершина |Φ| на сетке от узла j0: полюс Φ в нуле (A0 оракула = +inf) — локальные максимумы правее ω_j0;
    # иначе — Amax, ωр оракула (ωр левее ω_j0 — на сетке максимум в j0, M = 1)
    if pk.get('A0') == '+inf':
        lm = [(num(m['omega']), num(m['A'])) for m in pk.get('local_maxima', []) if num(m['omega']) > w0]
        best = max(lm, key=lambda t: t[1]) if lm else None
        wr, Amax = (best if best and best[1] > A0 else (None, None))
        bands = []
    else:
        if pk.get('Amax') in (None, '+inf'):
            wr, Amax = None, None
        else:
            Amax = num(pk['Amax'])
            wr = num(pk['omega_r']) if pk.get('omega_r') is not None else None
            if wr is not None and wr < w0:
                wr = None
        bands = pk.get('bandwidth_all') or []
        if numeric and not pk.get('bandwidth_complete'):
            bands = None
    finite = pk.get('A0') == '+inf' or pk.get('Amax') not in (None, '+inf')
    if 'M' in fq and finite:
        ref = Amax / A0 if wr is not None else mp.mpf(1)
        T = 1e-12 * float(ref)
        ok = abs(float(fq['M']) - float(ref)) <= T
        rsn = 'M = max|Φ|/A0 по определению панели'
        if not ok and wr is not None and 'wres' in fq:
            # почти равный случай (ПД-29): вершина там, где FreqPoint отбрасывает точку (|D(jω)|² < 1e-10);
            # тогда M Delphi — значение в его ωр, которое проверяется по оракулу
            g = float(abs(D2(wr)) ** 2) - 1e-10
            wd = float(fq['wres'])
            gD = float(abs(D2(wd)) ** 2) - 1e-10
            Md = absphi(wd) / A0
            if g < 0 <= gD and abs(float(fq['M']) - float(Md)) <= 1e-9 * float(Md):
                ok = True
                rsn = (f'почти равный случай (ПД-29): в вершине оракула |D|² − 1e-10 = {g:.3g} < 0, точка отброшена '
                       f'FreqPoint; M Delphi = |Φ(jωр Delphi)|/A0 = {mp.nstr(Md, 10)}')
        rep.add(win, 'M', '-', float(fq['M']), ref, T, ok, rsn, qk.get('M'))
    if 'wres' in fq and wr is not None and wr > 0:
        ref = wr
        # таблица 5.1: T(ωр) = √(2T(|Φ|)/|∂²|Φ|/∂ω²|); |Φ|″ — разностью по оракулу; плюс разрешение тернарного поиска
        hstep = ref * mp.mpf('1e-4')
        Ap, A_, Am = absphi(ref + hstep), absphi(ref), absphi(ref - hstep)
        d2 = abs(float((Ap - 2 * A_ + Am) / hstep ** 2))
        polys, Ms = channel_polys(model, 'phi', True)
        kc = kappa(polys, Ms, float(ref))
        TA = 4 * U * float(A_) + (MPAR * RHO + 8 * (model['order'] + 1) * UW) * float(A_) * kc
        T = math.sqrt(2 * TA / d2) + float(ref) * math.log(10) * 1e-12 if d2 > 0 else float('inf')
        ok = abs(float(fq['wres']) - float(ref)) <= T
        rsn = 'вершина: T = √(2T(|Φ|)/|Φ″|) (таблица 5.1)'
        if not ok and 'M' in fq and float(abs(D2(ref)) ** 2) < 1e-10:
            wd = float(fq['wres'])
            # допустимая точка (|D|² ≥ 1e-10) и не дальше шага сетки панели (0.004 по lg ω) от вершины оракула
            ok = float(abs(D2(wd)) ** 2) >= 1e-10 and abs(math.log10(wd / float(ref))) <= 0.004
            rsn = 'почти равный случай (ПД-29): вершина оракула отброшена FreqPoint (|D|² < 1e-10), ωр Delphi — допустимая точка'
        rep.add(win, 'wres', '-', float(fq['wres']), ref, T, ok, rsn, qk.get('wres'))
    if 'wband' in fq and bands is not None:
        target = A0 / mp.sqrt(2)
        if bands:
            refs = [num(x) for x in bands]
            ref0 = min(refs, key=lambda c: abs(float(c) - float(fq['wband'])))
            ref = solve_level(absphi, target, ref0)
        elif pk.get('A0') == '+inf' and wr is None:
            # полюс в нуле, правее ω_j0 максимумов нет: |Φ| убывает, уровень A0/√2 пересекается один раз
            ref = bracket_level(absphi, target, w0)
        else:
            ref = None
        if ref is not None:
            T = float(ref) * (1e-12 + 8 * U)
            ok = abs(float(fq['wband']) - float(ref)) <= T
            rep.add(win, 'wband', '-', float(fq['wband']), ref, T, ok, 'уровень A0/√2 по определению панели (FR-QLT-004)',
                    qk.get('wband'))


def bracket_level(absphi, target, w0):
    """ω > w0, где убывающая |Φ(jω)| = target: удвоение до скобки, затем бисекция по ln ω (100 шагов)."""
    with mp.workdps(40):
        lo, hi = mp.mpf(w0), mp.mpf(w0) * 2
        for _ in range(200):
            if absphi(hi) < target:
                break
            lo, hi = hi, hi * 2
        for _ in range(100):
            mid = mp.sqrt(lo * hi)
            if absphi(mid) >= target:
                lo = mid
            else:
                hi = mid
        return mp.sqrt(lo * hi)


def solve_level(absphi, target, w0):
    """ω, где |Φ(jω)| = target, секущими по ln ω от w0 (|Φ| — оракул)."""
    def g(lw):
        return mp.log(absphi(mp.exp(lw))) - mp.log(target)
    with mp.workdps(30):
        x0 = mp.log(w0)
        x1 = x0 + mp.mpf('1e-6')
        f0, f1 = g(x0), g(x1)
        for _ in range(40):
            if f1 == f0:
                break
            x2 = x1 - f1 * (x1 - x0) / (f1 - f0)
            x0, f0 = x1, f1
            x1, f1 = x2, g(x2)
            if abs(x1 - x0) < mp.mpf('1e-25'):
                break
        return mp.exp(x1)


def mpq(x):
    return mp.mpf(x.numerator) / x.denominator if isinstance(x, Fraction) else mp.mpf(x)


def put(rep, V, win, q, arg, ref, T, reason='', quirk=None, scale=None):
    """Строка сверки числа Delphi с эталоном ref (mpf) при допуске T; нет такого значения — ничего."""
    dv = V.get((win, q), {}).get(arg)
    if dv is None:
        return
    with mp.workdps(40):
        d = mpq(dv)
        rep.add(win, q, arg, d, ref, T, abs(d - ref) <= T, reason, quirk)


def put_int(rep, V, win, q, arg, ref, near=False, reason='почти равный случай (ПД-23)'):
    dv = V.get((win, q), {}).get(arg)
    if dv is None:
        return
    rep.add(win, q, arg, dv, int(ref), 0, dv == int(ref) or bool(near), reason if dv != int(ref) and near else '')


def near_half(dv, x, rel):
    """Почти равный случай округления Round(x): x у половины и ответ — один из двух соседей (⌊x⌋ или ⌊x⌋ + 1)."""
    lo = math.floor(x)
    return abs(float(x - lo - Fraction(1, 2))) <= rel * abs(float(x)) and dv in (lo, lo + 1)


def expected_process(V, v):
    """Состав окон процесса по коду OracleDump (DumpProcess, DumpWeight, DumpMin): {(окно, величина): аргументы}."""
    if V.get(('cls', 'err'), {}).get('-') != 0:
        return None
    one = {'-'}
    E = {('cls', q): one for q in ('err', 'order', 'TauW', 'TauH', 'TauG', 'NLok', 'NLpar', 'T', 'ax.X0', 'ax.dX', 'ax.xmax',
                                   'ax.Y0', 'ax.dY', 'ax.cell', 'Hs', 'DlyW', 'DlyH', 'DlyG', 'nsteps')}
    ns = V.get(('cls', 'nsteps'), {}).get('-', 0)
    e = {str(k) for k in range(100, ns + 1, 100)}
    E.update({('cls', 'e'): e, **{('cls', q): e | {str(ns)} for q in ('t', 'y', 'u')}})
    E['stepq', 'valid'] = one
    if V.get(('stepq', 'valid'), {}).get('-'):
        E.update({('stepq', q): one for q in ('yinf', 'ymax', 'tpeak', 'sigma', 'hasrise', 'settled', 'tsettle', 'nosc')})
        if V.get(('stepq', 'hasrise'), {}).get('-'):
            E['stepq', 'trise'] = one
    if V.get(('scheme', 'err'), {}).get('-') == 0:
        E.update({('weight', q): one for q in ('tend', 'hend', 'wmax', 'twmax', 'area')})
        E.update({('weight', q): {str(k) for k in range(0, 2001, 100)} for q in ('t', 'h', 'w')})
    used, G = V[('input', 'LetAB')]['-'], v.get('grid', {})
    by_roots = dec(v.get('treg', '0')) < EPS10
    if used and all(q in G for q, bit in (('A', 1), ('B', 2)) if used & bit) and not (by_roots and V[('input', 'NL')]['-']):
        E.update({('min', q): one for q in ('ncrit', 'na', 'nb', 'count')})
        na, nb = (V.get(('min', q), {}).get('-', 0) for q in ('na', 'nb'))
        node = {f'{i},{j}' for i in range(na + 1) for j in range(nb + 1)}
        skip = set(V.get(('min', 'skip'), {}))
        if by_roots:
            E['min', 'maxRe'] = node
            if skip:
                E['min', 'skip'] = skip
        E.update({('min', q): node - skip for q in ('A', 'B', 'tr', 'T', 'Hs', 'nsteps', 'tend', 'I1', 'I2') if node - skip})
        if node - skip:
            crit = {str(k) for k in range(1, V.get(('min', 'ncrit'), {}).get('-', 0) + 1)}
            E.update({('min', 'best.' + q): crit for q in ('I1', 'I2', 'tr', 'A', 'B')})
    return E


def check_inventory(rep, fx, V, v):
    """Состав выгрузки: поле count всего файла и величины окон процесса. Пропавшее или лишнее значение — «сверх допуска»."""
    n = sum(len(e['args']) for e in fx['values'])
    if n != fx['count']:
        rep.add('*', 'состав', 'count', n, fx['count'], 0, False, 'число значений в файле не равно count')
    if '-' not in V.get(('cls', 'err'), {}):       # пишется всегда; без него сверка окон процесса отключилась бы молча
        rep.add('cls', 'состав', 'err', 0, 1, 0, False, 'нет кода сборки процесса cls.err')
        return
    E = expected_process(V, v)
    if E is None:
        return
    for key in sorted(set(E) | {k for k in V if k[0] in PROCESS_WINDOWS}):
        want, got = E.get(key, set()), set(V.get(key, {}))
        if want != got:
            a = sorted(want ^ got)
            rep.add(key[0], 'состав', key[1], len(got), len(want), 0, False, 'нет значений или есть лишние: ' + ', '.join(a[:5]))


def note_branch(rep, win, curve, arg='-'):
    """Записывает почти равные решения прогона (ПД-23) и возвращает номер шага, с которого ветвь программы отличается от
    ветви модели (None — нигде). Решение, принятое программой иначе при |g| > T(g), — строка «сверх допуска»."""
    d = curve.dec
    other = {(k, what) for k, what, _, _ in d.diff}
    for k, what, g, T in d.near:
        rep.near.append({'id': rep.vid, 'window': win, 'arg': arg, 'step': k, 'what': what, 'g': g, 'T': T,
                         'branch': 'программы другая' if (k, what) in other else 'та же'})
    for k, what, g, T in d.diff:
        if abs(g) > T:
            rep.add(win, 'ветвь', f'{arg}:{k}', str(what), 'модель', None, False, f'решение вне допуска: g = {g:.3g}, T(g) = {T:.3g}')
    return min((k for k, *_ in d.diff), default=None)


NEAR_TEXT = 'почти равный случай (ПД-23): дальше — ветвь программы'


def check_grid(rep, V, win, arg, tmax, v):
    """Оси, шаг, моменты, число шагов и запаздывания в шагах (М-H-001, М-F-012, Q-006). tmax — T программы (Double).
    Оси — Д-Т: выражения NiceAxis повторены в Extended с записью в Double. Шаг и t_k — точные Step·dX/4 и k·h."""
    ax = pm.Axes(tmax, v['cell'])
    if win == 'cls':
        for q, ref in (('ax.X0', ax.X0), ('ax.dX', ax.dX), ('ax.xmax', ax.xmax), ('ax.Y0', ax.Y0), ('ax.dY', ax.dY)):
            put(rep, V, win, q, arg, ref, 0)
        put_int(rep, V, win, 'ax.cell', arg, v['cell'])
    else:
        put(rep, V, win, 'T', arg, ax.xmax, 0)
    h = V[(win, 'Hs')][arg]
    exact = dec(v['step']) * pm.to_fraction(ax.dX) / 4
    put(rep, V, win, 'Hs', arg, mpq(exact), 4 * U * float(exact))
    # число шагов: первый узел, столбец которого Round((t − X0)·cell/dX) не меньше 5·cell; X0 = 0
    lim, per = 5 * ax.cell, h * ax.cell / pm.to_fraction(ax.dX)
    k = math.floor((lim - Fraction(1, 2)) / per)
    while not (k * per > lim - Fraction(1, 2) or (k * per == lim - Fraction(1, 2) and lim % 2 == 0)):
        k += 1
    ns = V[(win, 'nsteps')][arg]
    near = False
    if ns != k:
        g = max(abs(float(j * per - (lim - Fraction(1, 2)))) for j in range(min(ns, k), max(ns, k)))
        T = 4 * U * lim + 2 * k * UE * lim
        near = g <= T and len(pm.delphi_times(pm.from_fraction_exact(h), axes=ax)) - 1 == ns
        rep.near.append({'id': rep.vid, 'window': win, 'arg': arg, 'step': k, 'what': 'останов по пикселю', 'g': g, 'T': T,
                         'branch': 'программы другая'})
    put_int(rep, V, win, 'nsteps', arg, k, near, 'почти равный случай (ПД-23): столбец пикселя у половины (Q-006)')
    if win == 'cls':
        for a in V.get(('cls', 't'), {}):
            t = float(int(a) * h)
            put(rep, V, 'cls', 't', a, mpq(int(a) * h), 4 * U * t + 2 * int(a) * UE * t)
    else:
        t = float(ns * h)
        put(rep, V, 'min', 'tend', arg, mpq(ns * h), 4 * U * t + 2 * ns * UE * t, quirk='Q-006')
    return ax


@functools.lru_cache(maxsize=1)
def variants_list():
    return pm.load_variants()


def check_build(rep, V, s):
    """Сборка процесса: порядок, запаздывания, NLok, NLpar (память N от прошлых сборок — pm.stale_nlpar)."""
    put_int(rep, V, 'cls', 'err', '-', 0)
    put_int(rep, V, 'cls', 'order', '-', s.order)
    for k in 'WHG':
        t = s.links[k].tau
        put(rep, V, 'cls', 'Tau' + k, '-', t, (4 * U + RHO) * float(t))
    put_int(rep, V, 'cls', 'NLok', '-', s.relay)
    p = s.nlpar
    rsn = ''
    if p is None:
        p = pm.stale_nlpar(variants_list(), rep.vid)
        rsn = 'NLpar не ставится сборкой: значение прошлого варианта с реле или люфтом' if p != 0 else ''
    put(rep, V, 'cls', 'NLpar', '-', p, (4 * U + RHO) * abs(float(p)), rsn)


def check_process(rep, V, v, nl, messages):
    """Процесс, весовая функция и показатели переходной против модели метода РК4 (пара В, шаг и число шагов Delphi).

    Линейная система без запаздывания при постоянном f — `rk4_model` (каноническая форма, от реализации не зависит).
    Остальное — `process_model`: N типов 1…12, воздействия 1…10, запаздывания со стадиями Delphi (причуда О-1)."""
    if ('cls', 'err') not in V:
        return
    try:
        s = pm.System(v, pm.Arith())
    except pm.ModelError as exc:
        put_int(rep, V, 'cls', 'err', '-', 27)
        for w in PROCESS_WINDOWS:
            PROC_REASON[w] = f'сборка отклонена: {exc}'
        return
    check_build(rep, V, s)
    if nl:
        put(rep, V, 'cls', 'T', '-', mp.mpf(10), 0)
        put(rep, V, 'weight', 'tend', '-', mp.mpf(10), 0)
    model0 = build_model(v, pade=False, cls=True)
    linear = not nl and not model0['delay']
    if linear:
        Nc, Dc = trim(model0['P1658']), trim(model0['P1584'])
        if Dc[0] == 0 or len(Dc) < 2:
            return
    if ('cls', 'y') in V and ('cls', 'Hs') in V:
        check_grid(rep, V, 'cls', '-', V[('cls', 'T')]['-'], v)
        h, ns = V[('cls', 'Hs')]['-'], V[('cls', 'nsteps')]['-']
        for k in 'GHW':
            tau = pm.to_fraction(s.links[k].tau) / h
            d = pm.round_even(mpq(tau))
            put_int(rep, V, 'cls', 'Dly' + k, '-', d, near_half(V.get(('cls', 'Dly' + k), {}).get('-'), tau, 4 * U + 2 * RHO))
        fval = const_input(v)
        kdiff = None
        if linear and fval is not None:
            fm = mpq(fval)
            ys = rk4_model(Nc, Dc, h, ns, f=fm, need=None)
            y = [None] + [ys[k] for k in range(1, ns + 1)]
            e = [None] + [fm - x for x in y[1:]]
            f = [fm] * (ns + 1)
            # u — вход W (выход R с учётом G): Φ_u = R/(1 + RG + RWH), числитель Rn·Gd·Wd·Hd
            Pd = model0['padded']
            Nu = pmul(pmul(pmul(Pd['R'][0], Pd['G'][1]), Pd['W'][1]), Pd['H'][1])
            Nu = Nu[len(Nu) - len(Dc):] if len(Nu) > len(Dc) and all(x == 0 for x in Nu[:len(Nu) - len(Dc)]) else Nu
            us = rk4_model(Nu, Dc, h, ns, f=fm, need=None)
            u = [None] + [us[k] for k in range(1, ns + 1)]
        else:
            c, _ = pm.run_as_program(v, pm.from_fraction_exact(h), ns, seed=int(v.get('randseed', 0)))
            kdiff = note_branch(rep, 'cls', c)
            y, u, f = c.col('y'), c.col('u'), c.col('f')
            with mp.workprec(pm.MP_PREC):
                e = [a - b for a, b in zip(f, y)]
        Y = Yu = F = 0.0
        Ty = [0.0] * (ns + 1)
        for k in range(1, ns + 1):
            Y, Yu, F = max(Y, abs(float(y[k]))), max(Yu, abs(float(u[k]))), max(F, abs(float(f[k])))
            rnd = (2 * k + MPAR) * RHO
            Ty[k] = 4 * U * abs(float(y[k])) + rnd * Y
            rsn = NEAR_TEXT if kdiff is not None and k >= kdiff else ''
            a = str(k)
            put(rep, V, 'cls', 'y', a, y[k], Ty[k], rsn)
            Tf = 4 * U * abs(float(f[k])) + (0 if fval is not None else rnd * F)
            put(rep, V, 'cls', 'e', a, e[k], 4 * U * abs(float(e[k])) + Ty[k] + Tf, rsn)
            put(rep, V, 'cls', 'u', a, u[k], 4 * U * abs(float(u[k])) + rnd * Yu, rsn)
        check_stepq(rep, V, v, h, y, Ty, messages, NEAR_TEXT if kdiff is not None else '')
    if ('weight', 'h') in V and ('weight', 'tend') in V:
        h = V[('weight', 'tend')]['-'] / 2000
        kdiff = None
        if linear:
            ys = rk4_model(Nc, Dc, h, 2000, f=1, need=None, deriv=True)
            # нулевой узел: h = 0, w = C·B (правая часть Deriv в нулевом состоянии)
            w0 = rk4_model(Nc, Dc, h, 1, f=1, need={1}, deriv=True, w0=True)
            y = [mp.mpf(0)] + [ys[k][0] for k in range(1, 2001)]
            w = [w0] + [ys[k][1] for k in range(1, 2001)]
        else:
            c, _ = pm.run_as_program(v, pm.from_fraction_exact(V[('weight', 'tend')]['-']) / 2000, 2000, unit=True, weight=True)
            kdiff = note_branch(rep, 'weight', c)
            y, w = c.col('y'), c.w
        check_weight(rep, V, h, y, w, kdiff)


def check_weight(rep, V, h, y, w, kdiff):
    """h, w в узлах и итоги StepWeight: h в конце, наибольшее |w| и момент, площадь трапециями."""
    hh = mpq(h)
    Y = 0.0
    Tw = []
    for k in range(2001):
        a = str(k)
        rsn = NEAR_TEXT if kdiff is not None and k >= kdiff else ''
        Y = max(Y, abs(float(y[k])), abs(float(w[k])))
        rnd = (2 * k + MPAR) * RHO * Y
        Tw.append(4 * U * abs(float(w[k])) + rnd)
        put(rep, V, 'weight', 'h', a, y[k], 4 * U * abs(float(y[k])) + rnd, rsn)
        put(rep, V, 'weight', 'w', a, w[k], Tw[k], rsn)
        t = k * float(h)
        put(rep, V, 'weight', 't', a, k * hh, 4 * U * t + 2 * k * UE * t)
    rsn = NEAR_TEXT if kdiff is not None else ''
    put(rep, V, 'weight', 'hend', '-', y[2000], 4 * U * abs(float(y[2000])) + (4000 + MPAR) * RHO * Y, rsn)
    if ('weight', 'wmax') in V:
        kmax = max(range(2001), key=lambda k: abs(w[k]))
        ref = abs(w[kmax])
        put(rep, V, 'weight', 'wmax', '-', ref, Tw[kmax], rsn)
        # момент наибольшего |w|: узел Delphi допустим, если |w| в нём отличается от максимума не больше суммы допусков
        dt = float(V[('weight', 'twmax')]['-'])
        kd = round(dt / float(hh))
        ok = 0 <= kd <= 2000 and abs(dt - kd * float(hh)) <= 1e-9 * float(hh) and \
            abs(float(ref - abs(w[kd]))) <= Tw[kmax] + Tw[kd]
        rep.add('weight', 'twmax', '-', dt, kmax * float(hh), float(hh) / 2, ok,
                rsn if kd == kmax else 'почти равный случай (ПД-23): узел с |w| в пределах допуска от максимума')
    with mp.workdps(40):
        ref = sum((w[k] + w[k - 1]) * hh / 2 for k in range(1, 2001))
    T = 4 * U * abs(float(ref)) + float(hh) * sum(Tw) + 2000 * U * sum(abs(float(x)) for x in w) * float(hh)
    put(rep, V, 'weight', 'area', '-', ref, T, rsn)


def check_stepq(rep, V, v, h, y, Ty, messages, rsn):
    """Показатели Quality.StepQuality по кривой модели на тех же узлах. Допуск — перенос (ПД-3) от T(y_k); сетка,
    парабола и линейная интерполяция у сторон общие, поэтому E_м = 0. Решения у порога — ПД-29: `peak_near` и др."""
    if ('stepq', 'valid') not in V:
        return
    ns = len(y) - 1
    hh = mpq(h)
    with mp.workprec(pm.MP_PREC):
        t = [k * hh for k in range(1, ns + 1)]
    Tn = Ty[1:]
    q = pm.step_quality(t, y[1:], pm.Arith())
    yinf = float(q['yinf'])
    nt = q['ntail']
    Tinf = 4 * U * abs(yinf) + sum(Tn[-nt:]) / nt
    put_int(rep, V, 'stepq', 'valid', '-', q['valid'], abs(abs(yinf) - 1e-9) <= Tinf)
    note = '; '.join(q['notes'])
    got = next((m['text'] for m in messages if m['window'] == 'stepq' and m['name'] == 'note'), '')
    if q['valid'] and not V[('stepq', 'valid')]['-'] or not q['valid']:
        rep.add('stepq', 'note', '-', got, note, None, got == note)
        return
    u = q['u']
    n = len(u)
    a = abs(yinf)
    Tu = [Tn[i] / a + abs(float(u[i])) * Tinf / a + 4 * U * abs(float(u[i])) for i in range(n)]
    hf = float(hh)
    tT = lambda i: (4 * U + 2 * i * UE) * float(t[i])  # noqa: E731   — t_k с накоплением Extended
    put(rep, V, 'stepq', 'yinf', '-', q['yinf'], Tinf, rsn)
    im = q['i_max']
    put(rep, V, 'stepq', 'ymax', '-', q['ymax'], Tn[im] + 4 * U * abs(float(q['ymax'])), rsn)
    put(rep, V, 'stepq', 'sigma', '-', q['sigma'], 100 * Tu[im] + 4 * U * float(q['sigma']), rsn)

    # --- t_м: номер вершины — решение (ПД-29), момент — вершина параболы
    def tpeak_tol(i):
        d2 = abs(float(u[i - 1] - 2 * u[i] + u[i + 1]))
        d1 = abs(float(u[i - 1] - u[i + 1]))
        s = max(Tu[i - 1:i + 2])
        return tT(i) + (hf * (2 * s / (2 * d2) + d1 * 4 * s / (2 * d2 * d2)) if d2 > 8 * s else hf)

    def is_top(i, m, level):          # локальный максимум выше level с запасом m·T: m = +1 — уверенно, −1 — возможно
        s = Tu[i - 1] + Tu[i]
        return float(u[i] - u[i - 1]) > m * s and float(u[i] - u[i + 1]) >= m * (Tu[i] + Tu[i + 1]) and \
            float(u[i] - level) > m * Tu[i]

    dt = V[('stepq', 'tpeak')]['-']
    ip = q['i_peak']
    T = tpeak_tol(ip) if ip is not None else tT(im)
    r = ''
    ref = q['tpeak']
    if abs(float(mpq(dt) - ref)) > T:
        lvl = 1 + mp.mpf(10) ** -12
        sure = next((i for i in range(1, n - 1) if is_top(i, 1, lvl)), n - 1)
        cand = [i for i in range(1, min(sure, n - 2) + 1) if is_top(i, -1, lvl)]
        hit = next((i for i in cand if abs(float(mpq(dt) - pm.parabola_peak(t, u, i))) <= tpeak_tol(i)), None)
        if hit is None and sure == n - 1:  # вершины может не быть вовсе: тогда момент наибольшего узла
            hit = next((i for i in range(n) if abs(float(mpq(dt) - t[i])) <= tT(i) and float(u[im] - u[i]) <= Tu[im] + Tu[i]), None)
            ref = t[hit] if hit is not None else ref
        elif hit is not None:
            ref, T = pm.parabola_peak(t, u, hit), tpeak_tol(hit)
        if hit is not None:
            r = f'почти равный случай (ПД-29): {"вершина" if ip is not None else "наибольшее u"} в узле {hit + 1}, ' \
                f'у модели — {(ip if ip is not None else im) + 1}'
    put(rep, V, 'stepq', 'tpeak', '-', ref, T, r or rsn)

    # --- уровни 10, 90 % и полоса
    def level_tol(i, extra=0.0):      # пересечение на отрезке [i − 1, i]
        sl = abs(float(u[i] - u[i - 1])) / hf
        return tT(i) + ((max(Tu[i - 1], Tu[i]) + extra) / sl if sl else hf)

    um = max(range(n), key=lambda i: u[i])
    put_int(rep, V, 'stepq', 'hasrise', '-', q['hasrise'], abs(float(u[um]) - 0.9) <= Tu[um])
    if q['hasrise']:
        T = 4 * U * float(q['trise']) + sum(level_tol(i) if i else 0 for i in (q['i10'], q['i90']))
        put(rep, V, 'stepq', 'trise', '-', q['trise'], T, rsn)
    il = q['i_last']
    T = level_tol(il + 1) if 0 <= il < n - 1 else (tT(n - 1) if il >= 0 else 0.0)
    put(rep, V, 'stepq', 'tsettle', '-', q['tsettle'], T, rsn)
    dr = q['drift']
    near = dr is not None and abs(float(dr) - 0.01) <= sum(Tu[-2 * nt:-nt]) / nt
    put_int(rep, V, 'stepq', 'settled', '-', q['settled'], near)
    ts = float(q['tsettle'])
    lo = sum(is_top(i, 1, mp.mpf('1.05')) and float(t[i]) < ts - T for i in range(1, n - 1))
    hi = sum(is_top(i, -1, mp.mpf('1.05')) and float(t[i]) < ts + T for i in range(1, n - 1))
    dn = V[('stepq', 'nosc')]['-']
    put_int(rep, V, 'stepq', 'nosc', '-', q['nosc'], lo <= dn <= hi)
    rep.add('stepq', 'note', '-', got, note, None, got == note or near)


def check_god(rep, V, v):
    """Корневой годограф: корни при A Delphi (Q-001: накопление) против оракула."""
    A = V.get(('god', 'A'))
    if not A:
        return
    lb = {}
    if 'B' in v.get('letters', {}):
        lb['B'] = dec(v['letters']['B'])
    if 'grid' in v and 'B' in v['grid']:
        lb['B'] = dec(v['grid']['B'][0])
    maxre = {}
    nodes = {}
    for k, a in A.items():
        model = build_model(v, letters=dict(lb, A=a), pade=True)
        if model is None:
            continue
        poly = trim(model['P1584'])
        M = model['M1584'][len(model['P1584']) - len(poly):]
        n = len(poly) - 1
        dre = {str(i): V[('god', 're')][f'{k},{i}'] for i in range(1, n + 1) if f'{k},{i}' in V[('god', 're')]}
        dim = {str(i): V[('god', 'im')][f'{k},{i}'] for i in range(1, n + 1) if f'{k},{i}' in V[('god', 'im')]}
        sub = Rep(rep.vid)
        rr, tl = check_roots(sub, 'god', dre, dim, poly, M, quirk='Q-001')
        if rr and 'roots' in rr:
            maxre[k] = max(float(num(z['z']).real) for z in rr['roots'])
            nodes[k] = (float(a), [(c, T) for c, T, mu in tl for _ in range(mu)])
        for row in sub.rows:
            row['arg'] = f'{k}:{row["arg"]}'
            rep.rows.append(row)
        rep.skips += sub.skips
    if ('god', 'Acr') in V:
        acr = float(V[('god', 'Acr')]['-'])
        ks = sorted(A, key=int)
        dA = float(A[ks[1]] - A[ks[0]]) if len(ks) > 1 else 0.0
        base = {k: dec(t) for k, t in v.get('letters', {}).items() if k != 'A'}
        base.update(lb)
        cg = oracle('critical_gain', {'scheme': _scheme_with_letter(v, lb), 'params': {k: fs(x) for k, x in base.items()},
                                      'from': fs(Fraction(A[ks[0]])), 'dps': 25})
        if 'error' in cg or cg.get('k_cr') is None:
            rep.skip('god', 'Acr', 1, 'оракул critical_gain: ' + str(cg.get('error', 'нет k_cr')))
        else:
            cands = [float(num(x)) for x in cg.get('candidates', [])] or [float(num(cg['k_cr']))]
            ref = min(cands, key=lambda c: abs(c - acr))
            # E_м линейной интерполяции: (ΔA)²·max|Re″|/(8|Re′|) по max Re корней оракула в узлах около пересечения
            ks2 = [k for k in ks if k in maxre]
            E = 0.0
            for i in range(1, len(ks2) - 1):
                a0_, a1_, a2_ = (float(A[ks2[j]]) for j in (i - 1, i, i + 1))
                if min(a0_, a2_) - dA <= ref <= max(a0_, a2_) + dA:
                    m0, m1, m2 = maxre[ks2[i - 1]], maxre[ks2[i]], maxre[ks2[i + 1]]
                    d1 = abs(m2 - m0) / (2 * dA) if dA else 0
                    d2 = abs(m2 - 2 * m1 + m0) / dA ** 2 if dA else 0
                    if d1 > 0:
                        E = max(E, dA * dA * d2 / (8 * d1))
            T = 1.5 * E + 4 * U * abs(ref) + 1e-12
            ok = abs(acr - ref) <= T
            rsn = 'линейная интерполяция между узлами (E_м = (ΔA)²|Re″|/(8|Re′|))'
            if ok and abs(ref - float(num(cg['k_cr']))) > T:
                rsn = f'граница устойчивости в другом кандидате оракула (A = {ref:g}); первая — ближе к началу диапазона'
            rep.add('god', 'Acr', '-', acr, ref, T, ok, rsn, 'Q-001')
    if ('god', 'wcr') in V:
        check_god_wcr(rep, V, nodes)


def check_god_wcr(rep, V, nodes):
    """ωкр панели годографа (Quality.CritFromLocus) по корням оракула в тех же узлах: первый узел, где max Re меняет
    знак; корень, перешедший ось, и ближайший к нему в соседнем узле; линейная интерполяция |Im| по доле Re.
    Допуск — перенос от T(z) обоих корней (ПД-3)."""
    ks = sorted(nodes, key=int)
    for g in range(1, len(ks)):
        (A1, z1), (A2, z2) = nodes[ks[g - 1]], nodes[ks[g]]
        m1, m2 = max(c.real for c, _ in z1), max(c.real for c, _ in z2)
        if (m1 >= 0) == (m2 >= 0):
            continue
        T1m = next(T for c, T in z1 if c.real == m1)
        T2m = next(T for c, T in z2 if c.real == m2)
        if abs(m1) <= T1m or abs(m2) <= T2m:
            rep.skip('god', 'wcr', 1, 'почти равный случай: max Re узла в полосе допуска оси (ПД-23)')
            return
        if m2 >= 0:
            c2, T2 = next((c, T) for c, T in z2 if c.real == m2)
            c1, T1 = min(z1, key=lambda t: abs(t[0] - c2))
        else:
            c1, T1 = next((c, T) for c, T in z1 if c.real == m1)
            c2, T2 = min(z2, key=lambda t: abs(t[0] - c1))
        re1, re2, im1, im2 = c1.real, c2.real, abs(c1.imag), abs(c2.imag)
        if (re1 < 0) != (re2 < 0):
            f = -re1 / (re2 - re1)
        else:
            f = -m1 / (m2 - m1)
        w = im1 + f * (im2 - im1)
        dre = abs(re2 - re1) or 1e-300
        Tw = (T1 + T2) * (1 + abs(im2 - im1) / dre) + 4 * U * abs(w)
        dv = V[('god', 'wcr')]['-']
        rep.add('god', 'wcr', '-', float(dv), w, Tw, abs(float(dv) - w) <= Tw,
                'CritFromLocus по корням оракула в узлах Delphi (модель метода)')
        return


def _scheme_with_letter(v, lb):
    """Схема для critical_gain: звенья с буквой A как выражения (дробь Паде — точные дроби при каждом A)."""
    sch = {}
    for k in 'WRHG':
        e = v['elements'].get(k) or ({'type': 1, 'params': ['1']} if k in 'RH' else {'type': 1, 'params': []})
        # коэффициенты звена — многочлены от A: строятся интерполяцией и передаются оракулу выражениями
        n0 = _elem_expr(v, e, lb)
        if n0 is None:
            return None
        sch[k] = n0
    return sch


def _elem_expr(v, e, lb):
    """Звено с буквой A в виде выражений (коэффициенты — многочлены от A степени ≤ 3), Паде — как в модели."""
    pts = [Fraction(0), Fraction(1), Fraction(2), Fraction(3), Fraction(5)]
    polys = []
    for a in pts:
        m = build_model(dict(v, elements={'W': e, 'R': {'type': 1, 'params': ['1']}, 'H': {'type': 1, 'params': ['1']},
                                          'G': {'type': 1, 'params': []}}), letters=dict(lb, A=a), pade=True)
        if m is None:
            return None
        polys.append(m['padded']['W'])
    # интерполяция Лагранжа каждого коэффициента
    def interp(vals_):
        s = []
        for i, xi in enumerate(pts):
            term = f'({fs(vals_[i])})'
            for j, xj in enumerate(pts):
                if j != i:
                    term += f'*(A-({fs(xj)}))/({fs(xi - xj)})'
            s.append(term)
        return '+'.join(s)
    nd = []
    for which in (0, 1):
        L = max(len(p[which]) for p in polys)
        cols = []
        for c in range(L):
            vals_ = [([Fraction(0)] * (L - len(p[which])) + list(p[which]))[c] for p in polys]
            cols.append(interp(vals_) if len(set(vals_)) > 1 else fs(vals_[0]))
        nd.append(cols)
    return {'num': nd[0], 'den': nd[1]}


def check_nodes(rep, V, v):
    """Узлы сеток (ПД-30): точная дробь от текста «от, шаг» против значения Delphi. Годограф и Раус по сетке — накопление
    в Extended (Q-001): T = 4u|A_k| + k·u_E·(|A₀| + k|ΔA|); поиск минимума — i·шаг + от одним выражением."""
    G = v.get('grid', {})
    for win, q in (('god', 'A'), ('rthgrid', 'A'), ('rthgrid', 'B'), ('min', 'A'), ('min', 'B')):
        D = V.get((win, q))
        if not D or q not in G:
            continue
        a0, h = dec(G[q][0]), dec(G[q][2])
        for arg, x in D.items():
            parts = [int(t) for t in arg.split(',')]
            k = parts[0] if (win == 'god' or q == 'A') else parts[1]
            ref = a0 + k * h
            if win == 'min':
                T = 4 * U * abs(float(ref)) + 2 * UE * (abs(float(a0)) + abs(float(k * h)))
            else:
                T = 4 * U * abs(float(ref)) + k * UE * (abs(float(a0)) + k * abs(float(h)))
            rep.add(win, q, arg, mp.mpf(x.numerator) / x.denominator, mp.mpf(ref.numerator) / ref.denominator, T,
                    abs(float(x - ref)) <= T, 'Q-001: накопление в Extended (ПД-30)' if win != 'min' else '',
                    QUIRK.get((win, q)))


def check_rthgrid(rep, V, v):
    """Раус по сетке A, B: клетки против точного счёта на битах P1584 узла (ПД-27); узлы — Q-001."""
    C = V.get(('rthgrid', 'count'))
    if not C:
        return
    P = V.get(('rthgrid', 'P1584'), {})
    for key, c in C.items():
        if ('rthgrid', 'order') in V:
            n = V[('rthgrid', 'order')][key]
            bits = [P[f'{key},{i}'] for i in range(n + 1)]
            # многочлен узла против модели при A, B Delphi (hex80): клетку можно считать на битах, только если они верны
            m = build_model(v, letters={'A': V[('rthgrid', 'A')][key], 'B': V[('rthgrid', 'B')][key]}, pade=True)
            if m is None:
                continue
            rep.add('rthgrid', 'order', key, n, m['order'], 0, n == m['order'])
            if n != m['order']:
                continue
            for i, cm in enumerate(m['P1584']):
                T = tol_coef(float(cm), m['M1584'][i], n)
                rep.add('rthgrid', 'P1584', f'{key},{i}', mp.mpf(bits[i].numerator) / bits[i].denominator,
                        mp.mpf(cm.numerator) / cm.denominator, T, abs(float(bits[i] - cm)) <= T)
        else:
            # старая выгрузка без P1584 узла: точная модель при значениях A, B Delphi (hex80)
            m = build_model(v, letters={'A': V[('rthgrid', 'A')][key], 'B': V[('rthgrid', 'B')][key]}, pade=True)
            if m is None:
                continue
            bits = m['P1584']
        check_routh_cell(rep, 'rthgrid', key, c, V[('rthgrid', 'count11')][key], V.get(('rthgrid', 'zero'), {}).get(key), bits, None)


def routh11_exact(a):
    """routh.pas (RouthCount, 1.1) в точных дробях на тех же коэффициентах: (число, почти_у_порога)."""
    EPS = Fraction(1, 100000)
    n = len(a) - 1
    a = list(a) + [Fraction(0)] * 3
    big = max(abs(x) for x in a) or Fraction(1)
    near = abs(abs(a[n]) - EPS) <= EPS / 10 ** 12
    if not (EPS <= abs(a[n])):
        return -1, near
    if n < 1:
        return 0, near
    cnt = 0
    sgn = -1 if a[0] <= 0 else 1
    m = n
    while True:
        if abs(abs(a[1]) - EPS) <= EPS / 10 ** 12 or abs(a[1]) <= big / 10 ** 12:
            near = True
        if abs(a[1]) < EPS:
            return -1, near
        if sgn * a[1] < 0:
            sgn = -sgn
            cnt += 1
        r = a[0] / a[1]
        a[m + 1] = Fraction(0)
        for i in range(1, m // 2 + 1):
            a[2 * i] = a[2 * i] - r * a[2 * i + 1]
        for i in range(0, m):
            a[i] = a[i + 1]
        m -= 1
        if m == 0:
            return cnt, near


def check_rootq(rep, V, rtol):
    """Quality.RootQuality: Stable = max Re < −1e-10; μ = max|Im/Re| по корням с Re < −1e-10; ψ = 1 − e^(−2π/μ).
    Эталон — корни оракула; допуски — перенос от T(z) (таблица 5.1); решение у порога — ПД-23."""
    EPS_RE = 1e-10
    zs = [(c, T) for c, T, mu in rtol for _ in range(mu)]
    cmax, Tmax = max(zs, key=lambda t: t[0].real)
    st = V[('rootq', 'stable')]['-']
    ref = int(cmax.real < -EPS_RE)
    near = abs(cmax.real + EPS_RE) <= Tmax
    rep.add('rootq', 'stable', '-', st, ref, 0, st == ref or near,
            '' if st == ref else f'почти равный случай (ПД-23): max Re + 1e-10 = {cmax.real + EPS_RE:.3g}, T = {Tmax:.3g}')
    if any(abs(c.real + EPS_RE) <= T for c, T in zs):
        rep.skip('rootq', 'mu/psi', 2, 'корень у порога Re = −1e-10: состав корней в μ не определён (ПД-23)')
        return
    left = [(c, T) for c, T in zs if c.real < -EPS_RE]
    mu, Tmu = 0.0, 0.0
    for c, T in left:
        q = abs(c.imag / c.real)
        if q > mu:
            mu = q
            Tmu = q * ((T / abs(c.imag) if c.imag else 0.0) + T / abs(c.real)) + 4 * U * q
    if ('rootq', 'mu') in V:
        dv = V[('rootq', 'mu')]['-']
        rep.add('rootq', 'mu', '-', mp.mpf(dv.numerator) / dv.denominator, mu, Tmu, abs(float(dv) - mu) <= Tmu + 1e-300)
    if ('rootq', 'psi') in V:
        dv = V[('rootq', 'psi')]['-']
        if mu > 1e-12 and 2 * math.pi / mu < 10000:
            psi = 1 - math.exp(-2 * math.pi / mu)
            Tp = (2 * math.pi / mu ** 2) * math.exp(-2 * math.pi / mu) * Tmu + 4 * U * psi
        else:
            psi, Tp = 0.0, 0.0
        rep.add('rootq', 'psi', '-', mp.mpf(dv.numerator) / dv.denominator, psi, Tp, abs(float(dv) - psi) <= Tp + 1e-300)


def check_routh_cell(rep, win, arg, c2, c1, zr, bits, rtol):
    """Клетка Рауса Delphi (RouthV2 — count, routh.pas 1.1 — count11) против точного счёта на тех же битах Extended.
    count: число правых корней по оракулу (дроби); у корней в полосе допуска оси — диапазон ПД-28 с числом в отчёте.
    count11: точная копия routh.pas; −1 — причуда Q-003 (порог 1e-5); D₀ = 0 — известное отличие d_routh §6."""
    d0 = bits[0] == 0
    p = trim(bits)
    ro = oracle('routh', {'poly': [fs(x) for x in p]}) if len(p) > 1 else {'n_right': 0, 'n_imag': 0}
    if 'error' in ro:
        rep.skip(win, 'count', 1, 'оракул: ' + ro['error'])
        return
    nr, ni = ro['n_right'], ro.get('n_imag', 0)
    if zr is not None:
        # признак «корни на мнимой оси» RouthV2 (нулевая строка или нулевые корни) против n_imag оракула на тех же битах
        rep.add(win, 'zero', arg, zr, int(ni > 0), 0, zr == int(ni > 0), '' if zr == int(ni > 0) else f'n_imag = {ni}')
    if c2 is not None:
        lo, hi, g, T = nr, nr, None, None
        if c2 != nr and len(p) > 1:
            # почти равный случай только при доказанной близости корня к оси: |Re z| ≤ T(Re z)
            r = oracle('roots', {'poly': [fs(x) for x in p], 'dps': 30})
            tl = rtol or []
            for z in r.get('roots', []):
                zz = complex(float(num(z['z']).real), float(num(z['z']).imag))
                Tz = min((t for c, t, _ in tl if abs(c - zz) <= t), default=1e-12 * max(1.0, abs(zz)))
                if abs(zz.real) <= Tz:
                    g, T = zz.real, Tz
                    if zz.real > 0:
                        lo -= z['mult']
                    else:
                        hi += z['mult']
            lo, hi = min(lo, hi), max(lo, hi)
        ok = lo <= c2 <= hi
        rsn = '' if c2 == nr else (f'почти равный случай (ПД-28): Re z = {g:.3g}, T = {T:.3g}, допустимо [{lo}; {hi}]'
                                    if ok else f'число правых корней на битах Delphi {nr}, n_imag = {ni}')
        if d0:
            rsn = (rsn + '; ' if rsn else '') + 'D₀ = 0 (d_routh §6)'
        rep.add(win, 'count', arg, c2, nr, 0, ok, rsn, QUIRK.get((win, 'count')), known=d0 and not ok)
    if c1 is not None:
        ref11, near = routh11_exact(bits)
        ok = c1 == ref11
        if ok and ref11 == -1:
            rsn = 'причуда Q-003: «нет данных» (−1), порог 1e-5 — точная копия routh.pas на битах Delphi'
        elif ok and d0 and ref11 != nr:
            rsn = 'D₀ = 0 (d_routh §6): 1.1 считает по неверной степени; точная копия routh.pas даёт то же'
        elif ok and ref11 != nr:
            ok, rsn = False, f'1.1 даёт {ref11}, точный счёт правых корней {nr}: не причуда Q-003'
        elif not ok and near:
            ok, rsn = True, 'почти равный случай: элемент первого столбца у порога 1e-5 (ПД-23)'
        else:
            rsn = '' if ok else f'точная копия routh.pas на битах Delphi даёт {ref11}'
        known = ok and (ref11 == -1 or d0) and ref11 != nr
        rep.add(win, 'count11', arg, c1, ref11, 0, ok and not known, rsn, 'Q-003' if ref11 == -1 else QUIRK.get((win, 'count11')),
                known=known)


def check_roottab(rep, V, model):
    """«Таблица корней» (TabRoot): коэффициенты после снятия старших нулей и корни знаменателя и числителя замкнутой
    (P1584, P1658) и разомкнутой (P14B0, P13DC) системы против модели и оракула."""
    for nm, q, mq in (('cden', 'P1584', 'M1584'), ('cnum', 'P1658', 'M1658'), ('oden', 'P14B0', 'M14'), ('onum', 'P13DC', 'M13')):
        if ('roottab', nm + '.n') not in V:
            continue
        full = model[q]
        k0 = next((i for i, x in enumerate(full) if x != 0), len(full) - 1)
        poly, M = full[k0:], model[mq][k0:]
        n = V[('roottab', nm + '.n')]['-']
        qk = QUIRK.get(('roottab', nm + '.n'))
        rep.add('roottab', nm + '.n', '-', n, len(poly) - 1, 0, n == len(poly) - 1, '' if n == len(poly) - 1 else
                'степень после снятия старших нулей', qk, known='D₀' in (qk or '') and n != len(poly) - 1)
        C = V.get(('roottab', nm + '.c'), {})
        for i, c in enumerate(poly):
            if str(i) in C:
                T = tol_coef(float(c), M[i], model['order'])
                dv = C[str(i)]
                okc = abs(float(dv - c)) <= T
                rep.add('roottab', nm + '.c', str(i), mp.mpf(dv.numerator) / dv.denominator, mp.mpf(c.numerator) / c.denominator,
                        T, okc, '' if okc or not qk else f'{qk}: окно снимает нули числителя с порядком знаменателя', qk,
                        known='D₀' in (qk or '') and not okc)
        if n == len(poly) - 1 and n >= 1:
            sub = Rep(rep.vid)
            check_roots(sub, 'roottab', V.get(('roottab', nm + '.re'), {}), V.get(('roottab', nm + '.im'), {}), poly, M,
                        quirk=qk, known='D₀' in (qk or ''))
            for row in sub.rows:
                row['quantity'] = nm + '.z'
                rep.rows.append(row)
            rep.skips += sub.skips


def check_min(rep, V, v, nl):
    """Поиск минимума: сетка, tр по корням (Д-Р), I₁ и I₂ — правые прямоугольники на РК4 модели метода (пара Б, Q-006)."""
    I1 = V.get(('min', 'I1'), {})
    if ('min', 'ncrit') not in V:
        return
    G = v.get('grid', {})
    treg = min(dec(v.get('treg', '0')), Fraction(50))
    by_roots = not nl and treg < EPS10
    put_int(rep, V, 'min', 'ncrit', '-', 3 if by_roots else 2)
    used = V[('input', 'LetAB')]['-']                   # 1 — A, 2 — B, 3 — обе
    for q, bit, name in (('A', 1, 'na'), ('B', 2, 'nb')):
        n = 0
        if used & bit:
            a0, a1, st = (dec(t) for t in G[q])
            n = max(0, min(10000, pm.round_even(mpq((a1 - a0) / st)))) if abs(st) > EPS10 else 0
            r = (a1 - a0) / st if st else Fraction(0)
            put_int(rep, V, 'min', name, '-', n, near_half(V.get(('min', name), {}).get('-'), r, 8 * U))
        else:
            put_int(rep, V, 'min', name, '-', 0)
            for key in V.get(('min', q), {}):           # буквы нет в сетке: ValB := j·0 + 0
                put(rep, V, 'min', q, key, mp.mpf(0), 0)
    fval = const_input(v)
    nodeT = {}
    seed = int(v.get('randseed', 0))
    for key in I1:
        lt = {'A': V[('min', 'A')][key], 'B': V[('min', 'B')][key]}
        m0 = build_model(v, letters=lt, pade=False, cls=True)
        if m0 is None:
            continue
        if not by_roots:
            put(rep, V, 'min', 'tr', key, mpq(treg), 2 * U * float(treg))
        check_grid(rep, V, 'min', key, V[('min', 'tr')][key], v)
        h = V[('min', 'Hs')][key]
        ns = V[('min', 'nsteps')][key]
        kdiff = None
        if nl or m0['delay'] or fval is None:
            c, _ = pm.run_as_program(v, pm.from_fraction_exact(h), ns, letters=lt, seed=seed)
            kdiff = note_branch(rep, 'min', c, key)
            ys, fs_ = c.col('y'), c.col('f')
        else:
            Nc, Dc = trim(m0['P1658']), trim(m0['P1584'])
            f = mpq(fval)
            y_ = rk4_model(Nc, Dc, h, ns, f=f, need=None, dps=25)
            ys, fs_ = [None] + [y_[k] for k in range(1, ns + 1)], [f] * (ns + 1)
        hh = mpq(h)
        s1 = s2 = mp.mpf(0)
        sabs1 = sabs2 = 0.0
        tsum1 = tsum2 = 0.0
        Y = F = 0.0
        for k in range(1, ns + 1):
            e = fs_[k] - ys[k]
            s1 += abs(e) * hh
            s2 += e * e * hh
            Y = max(Y, abs(float(ys[k])))
            F = max(F, abs(float(fs_[k])))
            Ty = (2 * k + MPAR) * RHO * (Y if fval is not None else Y + F)
            sabs1 += abs(float(e)) * float(hh)
            sabs2 += float(e) ** 2 * float(hh)
            tsum1 += float(hh) * Ty
            tsum2 += 2 * float(hh) * abs(float(e)) * Ty
        T1 = ns * (U + UE) * sabs1 + tsum1
        T2 = ns * (U + UE) * sabs2 + tsum2
        rsn = NEAR_TEXT if kdiff is not None else ''
        put(rep, V, 'min', 'I1', key, s1, T1, rsn, 'Q-006')
        put(rep, V, 'min', 'I2', key, s2, T2, rsn, 'Q-006')
        nodeT[key] = (T1, T2)
    # tр по корням: Round(−3/maxRe·10)/10 при maxRe < −0.06; пропуск варианта при maxRe > −0.03 (ПД-26)
    MR = V.get(('min', 'maxRe'), {})
    skip = V.get(('min', 'skip'), {})
    for key, mr in MR.items():
        lt = {}
        for q, i in zip('AB', key.split(',')):
            lt[q] = V[('min', q)][key] if key in V.get(('min', q), {}) else \
                (dec(G[q][0]) + int(i) * dec(G[q][2]) if q in G else Fraction(0))
        m = build_model(v, letters=lt, pade=True)
        poly = trim(m['P1584'])
        r = oracle('roots', {'poly': [fs(c) for c in poly], 'dps': 25})
        if 'error' in r:
            continue
        mx = max(float(num(z['z']).real) for z in r['roots'])
        # max Re корней (Д-К): допуск корня с наибольшей Re
        sub = Rep(rep.vid)
        Mx = m['M1584'][len(m['P1584']) - len(poly):]
        _, tl = check_roots(sub, 'min', {}, {}, poly, Mx)
        zt = max(tl, key=lambda t: t[0].real) if tl else None
        T = zt[1] if zt else 1e-12
        rep.add('min', 'maxRe', key, mpq(mr), mx, T, abs(float(mr) - mx) <= T)
        near = abs(mx + 0.03) <= T
        sk = key in skip
        if sk:
            put_int(rep, V, 'min', 'skip', key, mx > -0.03, near, 'почти равный случай (ПД-26)')
        elif not mx <= -0.03 and not near:
            rep.add('min', 'skip', key, 0, 1, 0, False, 'вариант должен быть пропущен')
        if key not in V.get(('min', 'tr'), {}):
            continue
        tr = 50.0 if mx >= -0.06 else min(50.0, round(-3.0 / mx * 10) / 10)
        dtr = float(V[('min', 'tr')][key])
        g = 30 / abs(mx) - (math.floor(30 / abs(mx)) + 0.5) if mx < 0 else 1
        near = abs(g) < 1e-9
        rep.add('min', 'tr', key, dtr, tr, 0, abs(dtr - tr) < 1e-12 or near, 'почти равный случай (ПД-26)' if near else '')
    check_min_best(rep, V, nodeT)


def check_min_best(rep, V, nodeT):
    """Лучшие варианты (Minim.MinSearch): значения лучшего узла — Д-Т против значений Delphi в этом узле; выбор узла —
    первый минимум в порядке обхода (по B, затем по A); при |I_A − I_B| ≤ T(I_A) + T(I_B) годится любой (ПД-25)."""
    if ('min', 'best.I1') not in V:
        return
    I1, I2, TR = V[('min', 'I1')], V[('min', 'I2')], V.get(('min', 'tr'), {})
    A, B = V[('min', 'A')], V[('min', 'B')]
    keys = sorted(I1, key=lambda k: (int(k.split(',')[1]), int(k.split(',')[0])))
    cnt = V.get(('min', 'count'), {}).get('-')
    if cnt is not None:
        rep.add('min', 'count', '-', cnt, len(keys), 0, cnt == len(keys))
    for crit, Q in (('1', I1), ('2', I2), ('3', TR)):
        if crit not in V[('min', 'best.I1')]:
            continue
        cand = [k for k in keys if k in Q]
        if not cand:
            continue
        kbest = cand[0]
        for k in cand[1:]:
            if Q[k] < Q[kbest]:
                kbest = k
        Tq = (lambda k: nodeT.get(k, (0, 0))[int(crit) - 1]) if crit != '3' else (lambda k: 0)
        allowed = {k for k in cand if Q[k] - Q[kbest] <= Tq(k) + Tq(kbest)}
        # поля TBest — Double: значения узла (Extended) округляются до Double
        dbl = lambda x: Fraction(float(x))  # noqa: E731
        got = None
        for k in allowed:
            if all(V[('min', 'best.' + q)][crit] == dbl(src[k]) for q, src in (('I1', I1), ('I2', I2), ('A', A), ('B', B))) and \
                    (k not in TR or V[('min', 'best.tr')][crit] == dbl(TR[k])):
                got = k
        for q, src in (('I1', I1), ('I2', I2), ('tr', TR), ('A', A), ('B', B)):
            dv = V[('min', 'best.' + q)][crit]
            ref = src.get(got or kbest)
            if ref is None:
                continue
            ref = dbl(ref)
            ok = got is not None and dv == ref
            rsn = '' if got == kbest or got is None else f'почти равный случай (ПД-25): узел {got} вместо {kbest}'
            rep.add('min', 'best.' + q, crit, mp.mpf(dv.numerator) / dv.denominator, mp.mpf(ref.numerator) / ref.denominator, 0, ok,
                    rsn if ok else 'значение лучшего не равно значению ни одного допустимого узла')


# ------------------------------------------------------------------------------------ свод

def to_hex80(x: Fraction) -> str:
    """Точная дробь → Extended (округление к ближайшему, чётному), старший байт первым (для самопроверки)."""
    if x == 0:
        return '0' * 20
    sg = 0x8000 if x < 0 else 0
    x = abs(x)
    e = x.numerator.bit_length() - x.denominator.bit_length()
    p2 = lambda k: Fraction(2) ** k if k >= 0 else Fraction(1, 2 ** -k)  # noqa: E731
    while p2(e) > x:
        e -= 1
    while p2(e + 1) <= x:
        e += 1
    m = x / p2(e - 63)
    q, r = divmod(m.numerator, m.denominator)
    if 2 * r > m.denominator or (2 * r == m.denominator and q & 1):
        q += 1
    if q >> 64:
        q >>= 1
        e += 1
    return f'{(sg | (e + 16383)):04X}{q:016X}'


# Мутации ревью RV-1.4-1 (M1–M6) и RV-1.4-2 (N1–N11): заведомо неверные значения в копиях fixtures.
# Операции: ('int', окно, величина, арг, значение), ('add', …, дробь), ('mul', …, дробь), ('addall', окно, величина, дробь),
# ('copynode', 'rthgrid', из_узла) — узлу 0,0 отдать многочлен и клетки другого узла с иным count.
MUTATIONS = [
    ('M1', 'R273', [('int', 'routh', 'count', '-', 5)]),
    ('M2', 'R001', [('int', 'routh', 'count11', '-', 3)]),
    ('M3', 'R172', [('int', 'rthgrid', 'count11', '0,0', 9)]),
    ('M4', 'R001', [('add', 'lah', 'phi', '400', Fraction(360))]),
    ('M5', 'R001', [('add', 'freqq', 'pm', '-', Fraction(-360))]),
    ('M6', 'R001', [('add', 'lah', 'phi', '400', Fraction(1, 1000))]),
    ('N1', 'R172', [('copynode',)]),
    ('N2', 'R103', [('add', 'lah11', 'pre', '3', Fraction(3, 10)), ('add', 'lah11', 'phi', '400', Fraction(2))]),
    ('N3', 'X017', [('add', 'roottab', 'cden.re', '1', Fraction(1, 10 ** 6))]),
    ('N4', 'R001', [('add', 'freqqa', 'pm', '-', Fraction(-360))]),
    ('N5', 'R275', [('addall', 'lah', 'phi', Fraction(360))]),
    ('N6', 'R001', [('addall', 'lah', 'phi', Fraction(360))]),
    ('N7', 'R172', [('add', 'cls', 'e', '100', Fraction(1, 10))]),
    ('N8', 'R172', [('mul', 'min', 'best.I1', '1', Fraction(2))]),
    ('N9', 'R001', [('int', 'routh', 'zero', '-', 1)]),
    ('N10', 'R001', [('add', 'scheme', 'KRG', '-', Fraction(4))]),
    ('N11', 'R001', [('int', 'rootq', 'stable', '-', 0), ('add', 'rootq', 'mu', '-', Fraction(7))]),
    ('P1', 'R172', [('mul', 'rthgrid', 'P1584', '0,0,1', Fraction(1000000001, 1000000000))]),
    ('P2', 'CORE02', [('add', 'lah11', 'pre', '5', Fraction(1, 10 ** 6))]),
    ('P3', 'CORE02', [('del', 'lah11', 'pre', '6'), ('del', 'lah11', 'pim', '6')]),
    ('P4', 'R240', [('mul', 'freqq', 'wres', '-', Fraction(101, 100))]),
    ('P5', 'R268', [('mul', 'freqq', 'wres', '-', Fraction(102, 100))]),
    ('P6', 'R172', [('mul', 'weight', 'area', '-', Fraction(1000001, 1000000))]),
    ('P7', 'R173', [('mul', 'god', 'wcr', '-', Fraction(1001, 1000))]),
    ('P8', 'R172', [('add', 'frqtab', 'Lcr', '1', Fraction(1, 2))]),
    ('P9', 'R172', [('int', 'frqtab', 'ncut', '-', 0)]),
    ('P10', 'X031', [('add', 'cls', 'y', '100', Fraction(1, 10 ** 6))]),
    ('P11', 'R172', [('add', 'weight', 'twmax', '-', Fraction(1, 100))]),
    ('P12', 'R172', [('add', 'cls', 'u', '100', Fraction(1, 10 ** 6))]),
    # R-1.8-1: A0 панели в первом допустимом узле (полюс Φ в нуле) и каналы с запаздыванием (peak_numeric)
    ('P13', 'R270', [('mul', 'freqqa', 'A0', '-', Fraction(1000000001, 1000000000))]),
    ('P14', 'CORE03', [('mul', 'freqqa', 'M', '-', Fraction(1000000001, 1000000000))]),
    ('P15', 'CORE03', [('mul', 'freqqa', 'wband', '-', Fraction(1000001, 1000000))]),
    ('P16', 'R094', [('mul', 'freqqa', 'wres', '-', Fraction(1001, 1000))]),
]
_E9 = Fraction(1, 10 ** 9)
MUTATIONS += [
    # 5.6, модель process_model: N, запаздывание, переменные воздействия, показатели stepq, оси и сетка
    ('Q1', 'R133', [('add', 'cls', 'y', '1000', _E9)]),                 # реле типа 3
    ('Q2', 'R136', [('add', 'cls', 'u', '1000', _E9)]),                 # реле типа 6, порядок N
    ('Q3', 'R094', [('add', 'cls', 'y', '1000', _E9)]),                 # запаздывания W и H
    ('Q4', 'R286', [('add', 'weight', 'w', '1000', _E9)]),              # запаздывание G
    ('Q5', 'R219', [('add', 'cls', 'e', '1000', _E9)]),                 # ПСП в f, экспонента в z
    ('Q6', 'R141', [('mul', 'weight', 'area', '-', 1 + _E9)]),          # люфт
    ('Q7', 'UC07', [('mul', 'min', 'I1', '2,0', 1 + _E9)]),
    ('Q8', 'R174', [('mul', 'min', 'I2', '1,1', 1 + _E9)]),
    ('Q9', 'R091', [('mul', 'stepq', 'tsettle', '-', 1 + _E9)]),
    ('Q10', 'R091', [('mul', 'stepq', 'trise', '-', 1 + _E9)]),
    ('Q11', 'R213', [('mul', 'stepq', 'tpeak', '-', 1 + 1000 * _E9)]),
    ('Q12', 'R133', [('mul', 'stepq', 'sigma', '-', 1 + _E9)]),
    ('Q13', 'R213', [('inc', 'stepq', 'nosc', '-', 1)]),
    ('Q14', 'R091', [('flip', 'stepq', 'settled', '-')]),
    ('Q15', 'R091', [('mul', 'stepq', 'yinf', '-', 1 + _E9)]),
    ('Q16', 'R091', [('inc', 'cls', 'nsteps', '-', -1)]),
    ('Q17', 'R091', [('inc', 'cls', 'DlyW', '-', 1)]),
    ('Q18', 'R131', [('mul', 'cls', 'NLpar', '-', 1 + _E9)]),           # память от прошлой сборки
    ('Q19', 'R091', [('mul', 'cls', 'ax.dX', '-', 1 + Fraction(1, 2 ** 52))]),
    ('Q20', 'R091', [('mul', 'cls', 't', '1000', 1 + Fraction(1, 10 ** 14))]),
    ('Q21', 'R174', [('inc', 'min', 'nsteps', '1,1', 1)]),
    ('Q22', 'R272', [('int', 'cls', 'err', '-', 0)]),
    # RV-5.6m-1: пропавшие значения (R-5.6m-11) и чужое целое у d (R-5.6m-10)
    ('Q23', 'R157', [('del', 'stepq', 'sigma', '-')]),
    ('Q24', 'R157', [('count', 1)]),
    ('Q25', 'R174', [('del', 'min', 'I2', '1,1')]),
    ('Q26', 'R094', [('inc', 'cls', 'DlyH', '-', 2)]),
    ('Q27', 'R091', [('del', 'cls', 'err', '-')]),                      # R-5.6m-21
]
CLASS_TEST = [('ach', 'A', 'Д-Н'), ('frqtab', 'ncut', 'Д-Р'), ('cls', 'T', 'Д-Р'), ('lah', 'PhaseOff', 'Д-Т'),
              ('min', 'maxRe', 'Д-К'), ('god', 'A', 'Д-Н'), ('rthgrid', 'B', 'Д-Н'), ('freqq', 'hascut', 'Д-Р'),
              ('roottab', 'cden.re', 'Д-К'), ('roottab', 'onum.c', 'Д-Н'), ('scheme', 'P1584', 'Д-Н'), ('lah', 'phi', 'Д-Ф'),
              ('routh', 'count11', 'Д-Р'), ('input', 'A', 'Д-Т'), ('min', 'best.I1', 'Д-Р'), ('freqqa', 'pm', 'Д-Ф'),
              ('stepq', 'tpeak', 'Д-Н'), ('stepq', 'tsettle', 'Д-Н'), ('roots', 'err', 'Д-К'), ('roottab', 'oden.err', 'Д-К')]


def _mutate(d, ops):
    from fixtures_gen import frac_to_dec
    rec = lambda w, q: next(e for e in d['values'] if e['window'] == w and e['quantity'] == q)  # noqa: E731

    def setnum(e, i, x):
        e['hex80'][i] = to_hex80(x)
        e['dec'][i] = frac_to_dec(x)

    for op in ops:
        if op[0] in ('int', 'inc', 'flip'):
            e = rec(op[1], op[2])
            i = e['args'].index(op[3])
            e['int'][i] = op[4] if op[0] == 'int' else (e['int'][i] + op[4] if op[0] == 'inc' else 1 - e['int'][i])
        elif op[0] in ('add', 'mul'):
            e = rec(op[1], op[2])
            i = e['args'].index(op[3])
            x = hex80_to_fraction(e['hex80'][i])
            setnum(e, i, x + op[4] if op[0] == 'add' else x * op[4])
        elif op[0] == 'del':
            e = rec(op[1], op[2])
            i = e['args'].index(op[3])
            for f in ('args', 'hex80', 'dec', 'int'):
                if f in e:
                    e[f].pop(i)
            d['count'] -= 1                      # иначе мутацию поймал бы один счётчик, а не проверка окна
        elif op[0] == 'count':
            d['count'] += op[1]
        elif op[0] == 'addall':
            e = rec(op[1], op[2])
            for i, h in enumerate(e['hex80']):
                setnum(e, i, hex80_to_fraction(h) + op[3])
        elif op[0] == 'copynode':
            cnt = rec('rthgrid', 'count')
            src = next(a for a, c in zip(cnt['args'], cnt['int']) if c != cnt['int'][0])
            P, o = rec('rthgrid', 'P1584'), rec('rthgrid', 'order')
            ns = o['int'][o['args'].index(src)]
            for k in range(ns + 1):
                j0, js = P['args'].index(f'0,0,{k}'), P['args'].index(f'{src},{k}')
                P['hex80'][j0], P['dec'][j0] = P['hex80'][js], P['dec'][js]
            for q in ('count', 'count11', 'zero'):
                e = rec('rthgrid', q)
                e['int'][e['args'].index('0,0')] = e['int'][e['args'].index(src)]


def selftest(fixdir):
    """Самопроверка: классы допуска и мутации M1–M6, N1–N11, P1–P16, Q1–Q27. Мутация поймана, если в изменённой копии есть строка
    «сверх допуска», а в исходном варианте таких строк нет."""
    import tempfile
    from fixtures_gen import tol_class
    bad = 0
    for w, q, c in CLASS_TEST:
        got = tol_class(w, q)
        if got != c:
            print(f'класс {w}.{q}: {got}, ожидался {c}')
            bad += 1
    tmp = tempfile.mkdtemp(prefix='fixcheck_')
    base = {}
    if hasattr(sys.stdout, 'reconfigure'):
        sys.stdout.reconfigure(line_buffering=True)
    for name, vid, ops in MUTATIONS:
        if vid not in base:
            res0 = check_variant(os.path.join(fixdir, vid + '.json'))
            base[vid] = sum(1 for r in res0['rows'] if not r['ok'] and not r.get('known')) + \
                sum(1 for sk in res0['skips'] if sk['reason'].startswith('исключение'))
        d = json.load(open(os.path.join(fixdir, vid + '.json'), encoding='utf-8'))
        _mutate(d, ops)
        path = os.path.join(tmp, name + '.json')
        json.dump(d, open(path, 'w', encoding='utf-8'), ensure_ascii=False)
        res = check_variant(path)
        over = [r for r in res['rows'] if not r['ok'] and not r.get('known')]
        exc = [sk for sk in res['skips'] if sk['reason'].startswith('исключение')]
        caught = base[vid] == 0 and len(over) > 0 and not exc
        where = ', '.join(sorted({f"{r['window']}.{r['quantity']}" for r in over}))
        print(f'{name} {vid} {ops}: ' + (f'СВЕРХ допуска — поймана ({where})' if caught else 'НЕ ПОЙМАНА'))
        bad += 0 if caught else 1
    print('самопроверка:', 'OK' if bad == 0 else f'ошибок {bad}')
    return 1 if bad else 0


def main():
    global USE_SUBPROCESS
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--dir', default=os.path.join(ROOT, 'fixtures', 'delphi'))
    ap.add_argument('--only', default='')
    ap.add_argument('--jobs', type=int, default=max(1, (os.cpu_count() or 2) - 2))
    ap.add_argument('--subprocess', action='store_true')
    ap.add_argument('--report', default='', help='полный отчёт JSON (по умолчанию не пишется)')
    ap.add_argument('--selftest', action='store_true', help="классы допуска и мутации M1–M6, N1–N11, P1–P16, Q1–Q27")
    ap.add_argument('--show', type=int, default=40, help='сколько расхождений напечатать')
    a = ap.parse_args()
    USE_SUBPROCESS = a.subprocess
    if hasattr(sys.stdout, 'reconfigure'):
        sys.stdout.reconfigure(encoding='utf-8')
    if a.selftest:
        return selftest(a.dir)
    files = sorted(os.path.join(a.dir, f) for f in os.listdir(a.dir) if f.endswith('.json'))
    if a.only:
        keep = set(a.only.split(','))
        files = [f for f in files if os.path.basename(f)[:-5] in keep]
    if a.jobs > 1 and not a.subprocess:
        with ProcessPoolExecutor(a.jobs) as ex:
            res = list(ex.map(check_variant, files, chunksize=1))
    else:
        res = [check_variant(f) for f in files]
    rows = [r for x in res for r in x['rows']]
    skips = [s for x in res for s in x['skips']]
    bad = [r for r in rows if not r['ok'] and not r.get('known')]
    known = [r for r in rows if r.get('known')]
    notes = [r for r in rows if r['ok'] and r['reason']]
    near = [r for x in res for r in x['near']]
    phase = {}
    for x in res:
        for k, n in x['phase'].items():
            phase[k] = phase.get(k, 0) + n
    if a.report:
        os.makedirs(os.path.dirname(os.path.abspath(a.report)), exist_ok=True)
        with open(a.report, 'w', encoding='utf-8') as fh:
            json.dump({'variants': len(res), 'checked': len(rows), 'over': bad, 'known': known,
                       'accepted_with_reason': notes, 'near': near, 'skips': skips, 'phase_branches': phase}, fh, ensure_ascii=False, indent=1)
    nexc = sum(1 for s_ in skips if s_['reason'].startswith('исключение'))
    print(f'исключений сверки: {nexc}' + ('' if not nexc else ' — ' + ', '.join(s_['id'] for s_ in skips if s_['reason'].startswith('исключение'))))
    print(f'вариантов {len(res)}, сверено значений {len(rows)}, сверх допуска {len(bad)}, '
          f'причуда или известное отличие (помечено в fixtures) {len(known)}, в допуске с пояснением {len(notes)}, '
          f'не сверено значений {sum(s["n"] for s in skips)}')
    agg = {}
    for r in rows:
        k = (r['window'], r['quantity'])
        s = agg.setdefault(k, [0, 0, 0.0])
        s[0] += 1
        if not r['ok'] and not r.get('known'):
            s[1] += 1
            s[2] = max(s[2], r.get('ratio') or float('inf'))
    print('\nокно.величина          сверено  сверх  max(diff/tol)')
    for (w, q), (n, nb, mr) in sorted(agg.items()):
        print(f'{w + "." + q:22s} {n:8d} {nb:6d}  {mr:.3g}' if nb else f'{w + "." + q:22s} {n:8d} {nb:6d}')
    rs = {}
    for r in bad + known + notes:
        st = 'в допуске' if r['ok'] else ('ПОМЕЧЕНО' if r.get('known') else 'СВЕРХ')
        k = (st, r['window'], r['quantity'], r['reason'] or '(без пояснения)')
        rs[k] = rs.get(k, 0) + 1
    print('\nпричины:')
    for (st, w, q, rsn), n in sorted(rs.items()):
        print(f'  {st}  {w}.{q}: {rsn} — {n}')
    bm_ = [r for r in rows if r.get('bairstow_ratio') is not None and r['ok']]
    if bm_:
        worst = max(bm_, key=lambda r: r['bairstow_ratio'])
        print(f"\nБэрстоу: принято {len(bm_)} корней сверх κ; наибольшее |Δz|/граница = {worst['bairstow_ratio']:.3g} "
              f"({worst['id']} {worst['window']}, μ = {worst['mult']})")
    sk = {}
    for s in skips:
        k = (s['window'], s['reason'])
        sk[k] = sk.get(k, 0) + s['n']
    print('\nне сверено:')
    for (w, rsn), n in sorted(sk.items()):
        print(f'  {w}: {rsn} — {n}')
    if near:
        grp = {}
        for r in near:
            k = (r['window'], r['what'], r['branch'])
            c = grp.setdefault(k, [0, set(), 0.0])
            c[0] += 1
            c[1].add(r['id'])
            c[2] = max(c[2], abs(r['g']) / r['T'] if r['T'] else 0.0)
        print('\nпочти равные решения процесса (ПД-23), наибольшее |g|/T(g):')
        for (w, what, br), (n, ids, m) in sorted(grp.items()):
            print(f'  {w} {what}, ветвь {br} — {n}, до {m:.2g}: ' + ', '.join(sorted(ids)))
    print('\nветви фазы (Delphi − оракул, ° : точек):', phase)
    print(f'\nпервые {a.show} расхождений:')
    for r in bad[:a.show]:
        print(f"  {r['id']} {r['window']}.{r['quantity']}[{r['arg']}] Delphi={r['delphi'][:24]} эталон={r['ref'][:24]} "
              f"diff={r['diff']} tol={r['tol']} {r['reason']}")
    return 0


if __name__ == '__main__':
    sys.exit(main())
