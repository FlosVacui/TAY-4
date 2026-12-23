"""Модель процесса регулирования CONTROL 1.1 на mpmath: РК4 с постоянным шагом (условие У-6, ОД-3).

  python tools/process_model.py run    ID [--stages delphi|spec] [--every 100] [--sp]   # процесс варианта fixtures
  python tools/process_model.py bits   [--only ID,ID] [--jobs N]                        # побитная сверка с fixtures/delphi

Что считается: все сигналы схемы (y, f, g, h, u, v, x, z), нелинейность N типов 1…12, воздействия типов 1…10
(тип 5 — генератор Random Delphi с зерном), запаздывания W, H, G дискретной историей, весовая функция
(`Analysis.StepWeight`), интегралы поиска минимума, показатели `Quality.StepQuality`, оси `NiceAxis`.

Один и тот же код работает в двух арифметиках:
  - `mp`  — 200 бит (tolerances.md §3.2): модель метода, с ней сравнивают по допускам;
  - `ext` — 64 бита мантиссы, каждая операция округляется к ближайшему, порядок операций как в `rngktt.pas`,
    `Clsyst.pas`, `Coords.pas`, `Quality.pas`. Это повтор счёта Extended (FPU $1332). Он нужен там, где решение
    принимается у самого порога (ПД-23): по нему берётся ветвь программы. Насколько он верен, показывает `bits`.

Стадии (`stages`):
  - `delphi` — чтение истории, прямые каналы H и G и память N как в `rngktt.pas` (причуда О-1). Эталон fixtures;
  - `spec`   — М-F-003, 005, 006, 008, 011, 012: стороны стадий у фронта, память N слева и справа узла, история по
    времени стадии, задержанный прямой канал, решения в точных дробях. Эталон совместимости ТАУ-4 (пара В).
"""
from __future__ import annotations

import argparse
import json
import math
import os
import re
import sys
from fractions import Fraction

import mpmath as mp
from mpmath.libmp import from_man_exp, mpf_pos

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..'))

MP_PREC = 200                    # бит: пара В, tolerances.md §3.2
EXT_PREC = 64                    # мантисса Extended
LETTERS = ('A', 'B', 'C', 'D')
SIG = ('y', 'f', 'g', 'h', 'u', 'v', 'x', 'z')       # порядок Sig[0..7]
RELAY = (3, 4, 5, 6)
MAX_BUF = 2000000                # rngktt.MaxDelayBuf


class ModelError(Exception):
    """Сборка отклонена так же, как в BuildSystemOf; текст — причина."""


# ------------------------------------------------------------------------------------ арифметика

class Arith:
    """Точность счёта. ext=True — каждая операция округляется до 64 бит (Extended), порядок операций сохраняется."""

    def __init__(self, ext=False, prec=None):
        self.ext = ext
        self.prec = prec or (EXT_PREC if ext else MP_PREC)

    def ctx(self):
        return mp.workprec(self.prec)

    def num(self, x):
        """Fraction, int, текст параметра → число рабочей точности (одно округление, как Val)."""
        with self.ctx():
            if isinstance(x, mp.mpf):
                return +x
            if isinstance(x, str):
                x = dec(x)
            if isinstance(x, Fraction):
                return mp.mpf(x.numerator) / x.denominator
            return +mp.mpf(x)

    def lit(self, text):
        """Константа программы (1E-10, 0.05): в ext — ближайшее Extended, в mp — точная десятичная дробь."""
        return self.num(Fraction(text))


def dec(t):
    t = (t or '').strip().replace(',', '.')
    return Fraction(t) if t else Fraction(0)


def to_double(x):
    """Запись в переменную Double: округление до 53 бит (число уже округлено рабочей точностью)."""
    return mp.make_mpf(mpf_pos(x._mpf_, 53, 'n'))


def to_fraction(x):
    sign, man, exp, _ = x._mpf_
    v = Fraction(int(man)) * (Fraction(2) ** exp)
    return -v if sign else v


def from_fraction_exact(x):
    """Двоичная дробь (значение hex80) → mpf без округления."""
    e = x.denominator.bit_length() - 1
    if x.denominator != 1 << e:
        raise ValueError('не двоичная дробь')
    return mp.make_mpf(from_man_exp(x.numerator, -e))


def round_even(x):
    """Round Delphi: к ближайшему целому, половина — к чётному."""
    n = int(mp.floor(x))
    r = x - n
    if r > 0.5 or (r == 0.5 and n & 1):
        n += 1
    return n


def trunc(x):
    return int(mp.floor(x)) if x >= 0 else -int(mp.floor(-x))


# ------------------------------------------------------------------------------------ оси и сетка

class Axes:
    """Оси окна процесса: NiceAxis по t и y ([-2, 3]) и FinishAxes без равного масштаба (Coords.pas). Поля — Double."""

    def __init__(self, tmax, cell):
        self.cell = cell
        with Arith(ext=True).ctx():
            tmax = to_double(+mp.mpf(tmax) if not isinstance(tmax, Fraction) else mp.mpf(tmax.numerator) / tmax.denominator)
            _, _, self.X0, self.dX = nice_axis(mp.mpf(0), tmax)
            _, _, self.Y0, self.dY = nice_axis(mp.mpf(-2), mp.mpf(3))
            self.xmax = to_double(mp.mpf(round_even((self.dX * 5 + self.X0) * 100)) / 100)
            self.ymax = to_double(mp.mpf(round_even((self.dY * 5 + self.Y0) * 100)) / 100)

    def col(self, x):
        """ToPixel: столбец пикселя (Extended)."""
        fc = ((x - self.X0) * self.cell) / self.dX
        return round_even(max(mp.mpf(-16000), min(mp.mpf(16000), fc)))


def nice_axis(mn, mx):
    """NiceAxis (М-H-001): выражения — Extended, переменные mn, mx, org, step, t, s1, s2 — Double."""
    ar = Arith(ext=True)
    with ar.ctx():
        e6 = ar.lit('1e-6')
        if mn > mx:
            mn, mx = mx, mn
        if mp.mpf(5) / 100 + mn > mx:
            mx = to_double(mp.mpf(5) / 100 + mn)
        if mn < 0 < mx:
            k = trunc((mn * 5) / (mx - mn) - e6)
            s1 = to_double(mn / k) if k else mp.mpf(10000)
            s2 = to_double(mx / (k + 4)) if k != -4 else mp.mpf(10000)
            step = s1
            if s1 - e6 > s2:
                k -= 1
                step = s2
            step = to_double(mp.mpf(trunc(100 * step + e6)) / 100)
            if k * step - e6 > mn or (k + 5) * step + e6 < mx:
                step = to_double(mp.mpf(1) / 100 + step)
            org = to_double(k * step)
        else:
            sg = 1 if mn >= 0 else -1
            org = to_double(mp.mpf(trunc(100 * (mn if mn >= 0 else mx) + sg * e6)) / 100)
            t = to_double((mx - mn) / 5)
            step = to_double(mp.mpf(trunc(100 * t + e6)) / 100)
            if t - e6 > step:
                step = to_double(mp.mpf(1) / 100 + step)
            if mn < 0:
                org = to_double(org - step * 5)
        return mn, mx, org, step


def delphi_step(step_text, axes):
    """Hs := (Step * dX) / 4 — Extended."""
    ar = Arith(ext=True)
    with ar.ctx():
        return (ar.num(step_text) * axes.dX) / 4


def delphi_times(h, nmax=None, axes=None):
    """Моменты X[0] после каждого шага — накопление Extended по формуле RK4Step. axes — останов по пикселю
    (Q-006): счёт идёт, пока столбец меньше 5·cell. Возвращает список, [0] = 0."""
    with Arith(ext=True).ctx():
        t = mp.mpf(0)
        d = (((h + h) * 0.5 + h) + h) / 3
        out = [t]
        lim = 5 * axes.cell if axes else None
        while nmax is None or len(out) <= nmax:
            t = d + t
            out.append(t)
            if axes and not lim > axes.col(t):
                break
        return out


# ------------------------------------------------------------------------------------ генератор Delphi и тип 10

class DelphiRandom:
    """System.Random(Range) Delphi: RandSeed := RandSeed·134775813 + 1 (mod 2³²), результат ⌊Range·RandSeed/2³²⌋."""

    def __init__(self, seed=0):
        self.seed = seed & 0xFFFFFFFF

    def __call__(self, rng=100):
        self.seed = (self.seed * 134775813 + 1) & 0xFFFFFFFF
        return (self.seed * rng) >> 32


def prbs_bit(seed, n):
    """Clsyst.PrbsBit (М-F-007): операции по модулю 2⁶⁴."""
    m = (1 << 64) - 1
    x = (seed * 0x9E3779B97F4A7C15 + n * 0xD1B54A32D192ED03 + 0x8CB92BA72F3D8DD7) & m
    x = (x * 6364136223846793005 + 1442695040888963407) & m
    x = ((x ^ (x >> 33)) * 0xBF58476D1CE4E5B9) & m
    x = ((x ^ (x >> 29)) * 0x94D049BB133111EB) & m
    x ^= x >> 32
    return (x >> 17) & 1


# ------------------------------------------------------------------------------------ система

class Link:
    __slots__ = ('n', 'num', 'den', 'k', 'c', 'tau', 'tauq')


class System:
    """Собранная система режима процесса: звенья без Паде, числитель выровнен (AlignNum), KG, KH, KR, KRG, N, воздействия.

    v — вариант в форме fixtures/variants.json. letters — значения букв поверх варианта (Fraction).
    stages — 'delphi' или 'spec': от режима зависят отказ по N при τG > 0, признак реле типа 2, счёт d и весь процесс.
    vary — (ключ, множитель): возмущение одного входа для S_p; ключи перечисляет `inputs()`."""

    def __init__(self, v, ar, letters=None, vary=None, stages='delphi'):
        import fixtures_check as fc                    # разбор звеньев общий со стендом сверки
        if stages not in ('delphi', 'spec'):
            raise ValueError(stages)
        self.v, self.ar = v, ar
        self.stages, self.spec = stages, stages == 'spec'
        self.vary = vary
        self.keys = []
        with ar.ctx():
            self.letters = {k: Fraction(0) for k in LETTERS}
            self.letters.update({k: dec(t) for k, t in v.get('letters', {}).items()})
            if letters:
                self.letters.update(letters)
            self.lv = {k: self._scaled('буква ' + k, x) for k, x in self.letters.items()}
            self.order_rn = v.get('order', 'R')
            self.par, self.typ, self.parq = {}, {}, {}
            for k in 'WRHGNfgvz':
                e = v['elements'].get(k) or {'type': 1, 'params': ['1'] if k in 'RHf' else []}
                self.typ[k] = e['type']
                txt = [str(t).strip() for t in (list(e['params']) + [''] * 20)[:20]]
                self.par[k] = [self._param(k, i, t) for i, t in enumerate(txt, 1)]
                # точные дроби — для решений режима spec: моменты воздействий, d = τ/h, тип N (М-F-002)
                self.parq[k] = [self._exact(k, i, t) for i, t in enumerate(txt, 1)]
            self.links = {k: self._link(k, fc) for k in 'WRHG'}
            self._check()
            self._algebra()

    # --- входы
    def _scaled(self, key, x):
        """Число входа. Нули и точные в f64 числа в S_p не входят (ПД-2)."""
        a = self.ar.num(x)
        if x != 0 and Fraction(float(x)) != x:
            self.keys.append(key)
            if self.vary and self.vary[0] == key:
                a = a * self.vary[1]
        return a

    def _param(self, k, i, t):
        t = t.strip()
        if t in LETTERS:
            return self.lv[t]
        return self._scaled(f'{k}{i}', dec(t))

    def _exact(self, k, i, t):
        key, x = ('буква ' + t, self.letters[t]) if t in LETTERS else (f'{k}{i}', dec(t))
        return x * to_fraction(self.vary[1]) if self.vary and self.vary[0] == key else x

    def _formula(self, k, text):
        """Числа формулы — тоже входы: ключ «W#2» — второе число звена W."""
        i = 0

        def one(m):
            nonlocal i
            i += 1
            x, key = Fraction(m.group(0)), f'{k}#{i}'
            if x == 0 or Fraction(float(x)) == x:
                return m.group(0)
            self.keys.append(key)
            if self.vary and self.vary[0] == key:
                y = to_fraction(self.ar.num(x) * self.vary[1])
                return f'({y.numerator}/{y.denominator})'
            return m.group(0)
        return re.sub(r'(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?', one, text.replace(',', '.'))

    def inputs(self):
        """Ключи входов, по которым берётся S_p: параметры звеньев, N, воздействий и буквы, не точные в f64."""
        used = set()
        for k in 'WRHGNfgvz':
            e = self.v['elements'].get(k)
            if e:
                used |= {t.strip() for t in e['params']} & set(LETTERS)
                used |= {c for c in 'AB' if c in e.get('formula', '')}
        return [k for k in self.keys if not k.startswith('буква ') or k[-1] in used]

    # --- звенья
    def _link(self, k, fc):
        e = self.v['elements'].get(k) or {}
        if self.typ[k] == 21:
            f = {c: to_fraction(self.lv[c]) if self.vary else self.letters[c] for c in 'AB'}
            try:
                n, d, tau = fc.parse_formula(self._formula(k, e['formula']), f['A'], f['B'])
            except fc.FormulaError as exc:
                raise ModelError(f'Формула {k}: {exc}')
            if abs(tau) < Fraction(1, 10 ** 10):
                tau = Fraction(0)
        else:
            rlet = {i: t.strip() for i, t in enumerate((self.v['elements'].get('R') or {}).get('params', []), 1)
                    if t.strip() in LETTERS}
            tf = fc.elem_tf(self.typ[k], dict(enumerate(self.par[k], 1)), rlet)
            if tf is None:
                raise ModelError(f'элемент {k} задан неверно')
            n, d, tau = tf['num'], tf['den'], tf['tau']
            if self.spec and tau != 0:
                tau = fc.elem_tf(self.typ[k], dict(enumerate(self.parq[k], 1)), rlet)['tau']
        n, d = [self.ar.num(x) for x in fc.trim(list(n))], [self.ar.num(x) for x in fc.trim(list(d))]
        L = Link()
        L.tau = self.ar.num(tau)
        L.tauq = tau if isinstance(tau, Fraction) else to_fraction(tau)
        if L.tau < 0:
            raise ModelError(f'отрицательное запаздывание {k}')
        if len(n) > len(d) or d[0] == 0 or (k == 'W' and len(n) == len(d)):
            raise ModelError(f'неверно задан элемент системы {k}')
        L.n = len(d) - 1
        L.num = [mp.mpf(0)] * (len(d) - len(n)) + n
        L.den = d
        L.k = L.num[0] / d[0]
        # коэффициенты выхода от состояния: Num[i] − K·Den[i]; у W — Num[i] (в rngktt.Deriv числитель W без вычитания)
        L.c = [None] + [L.num[i] if k == 'W' else L.num[i] - L.k * d[i] for i in range(1, L.n + 1)]
        return L

    def _check(self):
        """Проверки BuildSystemOf в режиме процесса: запаздывание R, параметры N, порядок, сочетание KR·KG."""
        ar, k = self.ar, self.typ['N']
        P = self.parq['N'] if self.spec else self.par['N']           # spec: пороги a, b — в точных дробях
        e10 = Fraction(1, 10 ** 10) if self.spec else ar.lit('1e-10')
        if self.links['R'].tau > ar.lit('1e-10'):
            raise ModelError('Уберите запаздывание из R')
        self.nl = k != 1
        self.relay, self.nlpar = False, None           # NLok; NLpar = None — сборка его не меняет
        if self.nl:
            bad = ((k == 2 and (P[3] < 0 or P[3] > (Fraction('89.9999999999') if self.spec else ar.lit('89.9999999999'))))
                   or (2 <= k <= 6 and (e10 > abs(P[0]) or P[1] < 0))
                   or (k in (2, 5, 6) and P[1] > P[2] + e10)
                   or (k == 8 and P[1] <= 0) or (k == 9 and P[1] < 0) or (k == 10 and P[0] <= 0)
                   or (k == 11 and (e10 > abs(P[0]) or P[1] < 0)) or (k == 12 and table_count(P) < 2))
            if bad:
                raise ModelError('неверно задан элемент системы N')
            # закон типа 2 гладкий при b > a + η; память c в 1.1 ставится при b < a + η, в spec — при b ≤ a + η (М-F-008)
            self.smooth = P[2] > P[1] + e10
            if (k == 2 and (not self.smooth if self.spec else P[1] > P[2] - e10)) or k in RELAY:
                self.relay, self.nlpar = True, self.par['N'][0]
            elif k == 11:
                self.nlpar = self.par['N'][2]
        self.order = sum(L.n for L in self.links.values())
        if self.order > 60 or self.order == 0:
            raise ModelError('порядок системы')

    def _algebra(self):
        self.krg = self.links['R'].k * self.links['G'].k
        e10 = self.ar.lit('1e-10')
        self.loop = self.nl and abs(self.krg) > e10          # прямая петля через N: в spec допустима при τG > 0 (М-B-034)
        if not e10 <= abs(self.krg + 1) or (self.loop and not (self.spec and self.links['G'].tau > 0)):
            raise ModelError('Недопустимое сочетание коэффициентов R и G')

    def delays(self, h):
        """DlyG, DlyH, DlyW := Round(Tau / Hs). В spec h — Fraction, делятся точные дроби (М-F-012)."""
        if self.spec:
            d = {k: round(self.links[k].tauq / h) for k in 'GHW'}
            if max(d.values()) > 1022:
                raise ModelError('Запаздывание велико для выбранного масштаба (d > 1022)')
            if self.loop and d['G'] == 0:
                raise ModelError('Запаздывание в G не больше половины шага: уменьшите шаг')      # MSG-072, М-F-012
            return d
        with self.ar.ctx():
            d = {k: round_even(self.links[k].tau / h) for k in 'GHW'}
        if max(d.values()) > MAX_BUF - 2:
            raise ModelError('Запаздывание велико для выбранного масштаба')
        return d


def table_count(P):
    """NLTableCount: пары до первой, где x не больше предыдущего; первая есть всегда."""
    n = 1
    while n < 10 and P[2 * n] > P[2 * n - 2]:
        n += 1
    return n


# ------------------------------------------------------------------------------------ журнал решений

class Decisions:
    """Разрывные решения счёта (ПД-23): выбор ветви реле, квантователя, момента воздействия.

    Ответ — «да/нет» либо номер (период, квант); g — расстояние до порога. log — ответы по порядку; near — решения, у которых
    |g| ≤ T(g); force — ответы программы (из счёта ext), по которым идёт модель."""

    def __init__(self, tol=None, force=None):
        self.log, self.near, self.diff = [], [], []
        self.tol = tol                    # f(k, масштаб, g) → T(g)
        self.force = force
        self.k = 0

    def __call__(self, ans, g, scale, what):
        i = len(self.log)
        if self.tol is not None:
            T = self.tol(self.k, scale)
            if abs(float(g)) <= T:
                self.near.append((self.k, what, float(g), T))
        if self.force is not None:
            want = self.force[i]
            if want != ans:
                self.diff.append((self.k, what, float(g), self.tol(self.k, scale) if self.tol else None))
                ans = want
        self.log.append(ans)
        return ans


# ------------------------------------------------------------------------------------ воздействия

class Inputs:
    """Воздействия f, g, v, z. `at(k, t, side)`: side — 0 значение функции, −1 и +1 пределы слева и справа.

    delphi: формулы и допуски InputFn, InputFnExt; тип 5 меняет состояние при каждом вызове (Clsyst.pas:954).
    spec: М-F-006 без сдвига границ, моменты сравниваются в точных дробях (t — Fraction), сторона задана всегда:
    k1 — справа, k4 — слева, середина шага — полусумма (`mid`, М-F-011). Тип 5 — календарь М-F-007 с общим потоком
    и порядком f, g, v, z.
    bump — (канал, номер шага, добавка): возмущение воздействия длиной в шаг для S_в (`input_rounding`)."""

    def __init__(self, sysm, dec_, seed=0, override=None, bump=None):
        ar = self.ar = sysm.ar
        self.dec = dec_
        self.spec = sysm.spec
        self.bump = bump
        self.typ = {k: sysm.typ[k] for k in 'fgvz'}
        self.par = {k: list(sysm.par[k]) for k in 'fgvz'}
        self.parq = {k: list(sysm.parq[k]) for k in 'fgvz'}
        if override:                      # StepWeight: f = ступенька типа 6, остальные — нули
            for k in 'fgvz':
                self.parq[k] = [Fraction(override.get(k, 0))] + [Fraction(0)] * 19
                self.typ[k], self.par[k] = 6, [ar.num(override.get(k, 0)), mp.mpf(0)] + [mp.mpf(0)] * 18
        self.rnd = DelphiRandom(seed)
        self.reset = True                 # RandReset
        self.lev = {k: mp.mpf(0) for k in 'fgvz'}
        self.tsw = {k: Fraction(0) if self.spec else mp.mpf(0) for k in 'fgvz'}
        self.events = {k: [] for k in 'fgvz'}         # spec, тип 5: (момент, уровень после него)
        self.e10, self.e9 = ar.lit('1e-10'), ar.lit('1e-9')
        self.cache = {}
        self.const = {}
        for k in 'fgvz':
            P = self.par[k]
            if self.typ[k] == 1 and P[1] == 0 and P[2] == 0:
                self.const[k] = self._t1(P, mp.mpf(0))
        self.random = [k for k in 'fgvz' if self.typ[k] == 5]

    def all(self, t, side=0):
        return self._bumped([self.const[k] if k in self.const else self.at(k, t, side) for k in 'fgvz'])

    def mid(self, t):
        """Стадии k2, k3 режима spec: значение в середине шага, на фронте — полусумма пределов."""
        out = []
        for k in 'fgvz':
            if k in self.const:
                out.append(self.const[k])
            elif self.typ[k] in (1, 2, 3, 7):          # непрерывные
                out.append(self.at(k, t, 1))
            else:
                a = self.at(k, t, -1)
                out.append((a + self.at(k, t, 1)) / 2)
        return self._bumped(out)

    def _bumped(self, x):
        if self.bump and self.bump[1] == self.dec.k:
            i = 'fgvz'.index(self.bump[0])
            x[i] = x[i] + self.bump[2]
        return x

    def at(self, k, t, side=0):
        assert bool(side) == self.spec
        if self.typ[k] == 5:
            return self._random(k, t, side)
        key = (k, side)
        hit = self.cache.get(key)
        if hit is not None and hit[0] == t and self.dec.force is None:      # по чужой ветви ответы в одной точке могут различаться
            for a in hit[2]:
                self.dec(*a)
            return hit[1]
        n0 = len(self.dec.log)
        self.args = []
        y = self._value(k, self.typ[k], self.par[k], t, side)
        assert len(self.dec.log) - n0 == len(self.args)
        self.cache[key] = (t, y, self.args)
        return y

    def _ask(self, ans, g, scale, what):
        self.args.append((ans, g, scale, what))
        return self.dec(ans, g, scale, what)

    def _t1(self, P, t):
        a = abs(P[3])
        y = (P[2] * t + P[1]) * t + P[0]
        if a > self.e10:
            if a < y:
                y = a
            elif y < -a:
                y = -a
        return y

    def _ge(self, t, b, side, what):
        """t ≥ b в счёте 1.1: порог сдвинут на 1E-10."""
        g = t - (b - self.e10)
        return self._ask(g >= 0, g, t, what)

    def _value(self, k, typ, P, t, side):
        z = mp.mpf(0)
        if self.spec:
            tq, t = t, self.ar.num(t)
        if typ == 1:
            return self._t1(P, t)
        if typ == 2:
            return (1 - mp.exp(-P[1] * t)) * P[0]
        if typ == 3:
            y = mp.sin(P[1] * t + P[2]) * P[0]
            y = mp.sin(P[4] * t + P[5]) * P[3] + y
            return mp.sin(P[7] * t + P[8]) * P[6] + y
        if self.spec:
            return self._value_spec(k, typ, P, self.parq[k], t, tq, side)
        if typ == 4:
            g = P[0] - t
            return P[1] if self._ask(g >= 0, g, t, k + '4') else z
        if typ == 6:
            return P[0] if self._ge(t, P[1], side, k + '6') else z
        if typ == 7:                      # непрерывна: решение не разрывное
            return P[0] * (t - P[1]) if t >= P[1] - self.e10 else z
        if typ == 8:
            if P[1] <= self.e10:
                return z
            q = t / P[1]
            fr = q - self._period(q + self.e9, q, k + '8 период')
            g = (0.5 - self.e9) - fr
            return P[0] if self._ask(g > 0, g, q, k + '8') else -P[0]
        if typ == 9:
            hw = P[1]
            if hw <= self.e10 or not self._ge(t, P[2], side, k + '9 начало'):
                return z
            g = (P[2] + hw - self.e10) - t
            return P[0] / hw if self._ask(g > 0, g, t, k + '9 конец') else z
        if typ == 10:
            if P[1] <= self.e10:
                return z
            seed = 0 if abs(P[2]) >= mp.mpf(10) ** 15 else round_even(P[2])
            q = t / P[1]
            return P[0] if prbs_bit(seed, self._period(q + self.e9, q, k + '10')) else -P[0]
        raise ModelError(f'неизвестный тип воздействия {typ}')

    def _value_spec(self, k, typ, P, Q, t, tq, side):
        """М-F-006: пределы справа (side > 0) и слева (side < 0), для всех типов одинаково."""
        z = mp.mpf(0)
        ask = lambda on, b: self._ask(on, tq - b if tq != b else Fraction(1), 1, k + str(typ))  # noqa: E731
        past = lambda b: ask(tq > b or (tq == b and side > 0), b)  # noqa: E731
        if typ == 4:
            return z if past(Q[0]) else P[1]
        if typ == 6:
            return P[0] if past(Q[1]) else z
        if typ == 7:
            return P[0] * (t - P[1]) if tq > Q[1] else z
        if typ == 9:
            if Q[1] <= 0:
                raise ModelError('тип 9: длительность должна быть больше 0')
            return P[0] / P[1] if past(Q[2]) and not past(Q[2] + Q[1]) else z
        if typ not in (8, 10):
            raise ModelError(f'неизвестный тип воздействия {typ}')
        if Q[1] <= 0:
            raise ModelError(f'тип {typ}: период должен быть больше 0')
        q = tq / Q[1] * (2 if typ == 8 else 1)         # тип 8 — номер полупериода
        n = q.numerator // q.denominator
        if side < 0 and q == n:
            n -= 1
        n = self._ask(n, q - round(q) if q != round(q) else Fraction(1), 1, k + str(typ))
        if typ == 8:
            return P[0] if n % 2 == 0 else -P[0]
        seed = 0 if abs(Q[2]) >= 10 ** 15 else round(Q[2])
        return P[0] if prbs_bit(seed, n) else -P[0]

    def _period(self, q, scale, what):
        """Номер периода ⌊q⌋ — решение: g — расстояние до ближайшего целого."""
        n = floor_i(q)
        r = q - n
        return self._ask(n, r - 1 if r > 0.5 else r, scale, what)

    # --- тип 5
    def _draw(self, k):
        P = self.par[k]
        self.lev[k] = (1 - mp.mpf(2 * self.rnd(100)) / 100) * P[1]
        self.tsw[k] = (self.rnd(100) * (self.parq[k][0] if self.spec else P[0])) / 100 + self.tsw[k]

    def _random(self, k, t, side):
        if not self.spec:
            if self.reset:
                self.tsw[k] = self.lev[k] = mp.mpf(0)
            g = t - (self.tsw[k] - self.e10)
            if self.dec(g > 0, g, t, k + '5'):
                self._draw(k)
            return self.lev[k]
        ev = self.events[k]
        while min(self.tsw[q] for q in self.random) <= t:
            self._next_event()
        n = sum(te < t or (te == t and side > 0) for te, _ in ev)
        n = self.dec(n, min((abs(t - te) for te, _ in ev if te != t), default=Fraction(1)), 1, k + '5')
        while len(ev) < n:
            self._next_event()
        return ev[n - 1][1] if n else mp.mpf(0)

    def _next_event(self):
        """Следующее событие календаря: каналы по времени, при равном — порядок f, g, v, z; нулевые длительности
        разыгрываются снова в том же канале."""
        c = min(self.random, key=lambda q: self.tsw[q])
        if self.parq[c][0] <= 0:
            raise ModelError('тип 5: τ должно быть больше 0')
        t0 = self.tsw[c]
        while self.tsw[c] == t0:
            self._draw(c)
        self.events[c].append((t0, self.lev[c]))


def floor_i(x):
    """FloorI: при |x| ≥ 1E15 — 0."""
    return 0 if abs(x) >= mp.mpf(10) ** 15 else int(mp.floor(x))


# ------------------------------------------------------------------------------------ нелинейность N

class Nonlin:
    """Clsyst.Nonlin, NonlinExt (М-F-008, 009). Память — вход и выход после последнего полного шага."""

    def __init__(self, sysm, dec_):
        ar = sysm.ar
        self.typ, self.P, self.dec = sysm.typ['N'], sysm.par['N'], dec_
        self.pin, self.pout = mp.mpf(0), mp.mpf(0)
        self.e10, self.e4 = ar.lit('1e-10'), ar.lit('1e-4')
        P, k = self.P, self.typ
        self.c = abs(P[0])
        self.scale = mp.mpf(0)            # масштаб слагаемых входа: для T(ξ)
        if k == 2:
            self.alpha = (P[3] * mp.pi) / 180
            self.tg = mp.sin(self.alpha) / mp.cos(self.alpha)
            self.smooth = sysm.smooth
        if k == 12:
            self.n = table_count(P)

    def _gt(self, a, b, what):
        return self.dec(a > b, a - b, self.scale, what)

    def sign(self, x):
        if self.e10 > abs(x):
            return 0
        return 1 if x > 0 else -1

    def _hold(self, a, s):
        return self.c * s if self.e10 < abs(self.pout) and self.e10 < a else self.pout

    def __call__(self, x):
        P, k, c = self.P, self.typ, self.c
        z = mp.mpf(0)
        if k >= 8:
            return self._ext(x)
        if k == 7:
            r = P[4] * x
            for j in range(1, 5):
                r = (r + P[4 - j]) * x
            return r
        a, ax, s = P[1], abs(x), self.sign(x)
        if k == 2:
            b = P[2]
            if self.smooth:               # закон непрерывный: решения не разрывные
                if a > ax:
                    return z
                if b < ax:
                    return c * s if self.e10 > self.alpha else ((ax - b) * self.tg + c) * s
                return ((x - a * s) * c) / (b - a)
            if self._gt(ax, a + self.e4, 'N2'):
                return c * s if self.e10 > self.alpha else ((ax - a) * self.tg + c) * s
            if self._gt(a - self.e4, ax, 'N2'):
                return z
            return self._hold(a, s)
        if k == 3:
            return c * s if self._gt(ax, a + self.e4, 'N3') else self.pout
        if k == 4:
            if self._gt(ax, a + self.e4, 'N4'):
                return c * s
            if self._gt(a - self.e4, ax, 'N4'):
                return -self.pout if self._gt(abs(self.pin), a + self.e4, 'N4 память') else self.pout
            return self.pout
        b = P[2]
        if self._gt(ax, b + self.e4, f'N{k}'):
            return c * s
        if self._gt(a - self.e4, ax, f'N{k}'):
            return z
        if k == 6:
            if self._gt(a - self.e4, abs(self.pin), 'N6 память'):
                return c * s
            if self._gt(abs(self.pin), b + self.e4, 'N6 память'):
                return z
        return self._hold(a, s)

    def _ext(self, x):
        P, k = self.P, self.typ
        if k == 8:
            c, v = abs(P[1]), P[0] * x
            return c if v > c else (-c if v < -c else v)
        if k == 9:
            a = P[1]
            return P[0] * (x - a) if x > a else (P[0] * (x + a) if x < -a else mp.mpf(0))
        if k == 10:
            if P[0] <= self.e10:
                return x
            q = abs(x) / P[0] + 0.5
            n = int(mp.floor(q))
            r = q - n
            n = self.dec(n, (r - 1 if r > 0.5 else r) * P[0], self.scale, 'N10')
            v = n * P[0]
            return -v if x < 0 else v
        if k == 11:
            if abs(P[0]) <= self.e10:
                return self.pout
            a = abs(P[1])
            x0 = self.pout / P[0]
            return P[0] * (x - a) if x > x0 + a else (P[0] * (x + a) if x < x0 - a else self.pout)
        n = self.n
        if x <= P[0]:
            return P[1]
        if x >= P[2 * (n - 1)]:
            return P[2 * (n - 1) + 1]
        i = 1
        while i < n - 1 and x >= P[2 * i]:
            i += 1
        return P[2 * i - 1] + (P[2 * i + 1] - P[2 * i - 1]) * (x - P[2 * i - 2]) / (P[2 * i] - P[2 * i - 2])


# ------------------------------------------------------------------------------------ процесс

class Process:
    """Один процесс от нулевого состояния с шагом h (mpf, точное значение Hs).

    Режим стадий — у системы (`System.stages`). h в режиме spec — дробь Fraction (узлы и моменты воздействий
    сравниваются точно) или mpf. nlpar — начальная память N, если сборка её не ставит (в 1.1 NLpar глобальный и
    остаётся от прошлой сборки). unit — единичная ступенька f вместо воздействий (StepWeight). dly — закреплённые
    запаздывания в шагах (для S_p), bump — возмущение воздействия (для S_в)."""

    def __init__(self, sysm, h, seed=0, dec_=None, nlpar=None, unit=False, x0=None, dly=None, bump=None):
        self.s, self.ar = sysm, sysm.ar
        self.spec = sysm.spec
        self.dec = dec_ or Decisions()
        with self.ar.ctx():
            self.hq = (h if isinstance(h, Fraction) else to_fraction(h)) if self.spec else None
            self.h = self.ar.num(h)
            self.inp = Inputs(sysm, self.dec, seed, {'f': 1} if unit else None, bump)
            self.n = sysm.order
            self.X = [mp.mpf(0)] * (self.n + 2) if x0 is None else [mp.mpf(0)] + [self.ar.num(t) for t in x0] + [mp.mpf(0)]
            self.NL = Nonlin(sysm, self.dec) if sysm.nl else None
            if self.NL:
                p0 = sysm.nlpar if sysm.nlpar is not None else (nlpar if nlpar is not None else mp.mpf(0))
                if self.spec and sysm.nlpar is None:
                    p0 = mp.mpf(0)
                self.NL.pout = p0
            self.own_d = sysm.delays(self.hq if self.spec else self.h)
            self.d = dly or self.own_d
            self.buf = max(self.d.values()) > 0
            L = sysm.links
            n1 = L['G'].n
            n2 = L['H'].n + n1
            n3 = L['R'].n + n2
            self.pos = {'G': n1, 'H': n2, 'R': n3, 'W': self.n}
            self.krg1 = sysm.krg + 1
            self.k = 0
            self.kabs = {k: abs(L[k].k) for k in 'RGH'}
            # история: U — вход W и G, V = y + z — вход H; [0] — момент 0
            self.U, self.V = [], []
            if self.spec:
                self._spec_start()
            else:
                self.sig, _ = self._signals(self.X, self.inp.all(mp.mpf(0)), None, None)
                self.U.append(mp.mpf(0))         # начальное значение в буфер не заносится: Get даёт 0
                self.V.append(mp.mpf(0))
                self.inp.reset = False

    # --- звенья
    def _out(self, k, X, acc):
        """Σ c_i·x_{p−i+1} + acc в порядке Deriv."""
        L, p = self.s.links[k], self.pos[k]
        c = L.c
        for i in range(1, L.n + 1):
            acc = c[i] * X[p - i + 1] + acc
        return acc

    def _signals(self, X, inp, ug, yh):
        """Сигналы Sig[0..7] и вход R. ug, yh — задержанные u(t − τG), y + z(t − τH) прямых каналов (только spec):
        тогда прямой член G не образует мгновенную петлю."""
        s, L = self.s, self.s.links
        f, g, v, z = inp
        KG, KH, KR = L['G'].k, L['H'].k, L['R'].k
        zero = mp.mpf(0)
        sw = self._out('W', X, zero)
        h = ((sw + g) + z if yh is None else yh) * KH
        h = self._out('H', X, h)
        sg = self._out('G', X, zero)
        krg, krg1 = s.krg, self.krg1
        if ug is not None:
            sg = sg + KG * ug
            KG = krg = zero
            krg1 = mp.mpf(1)
        sr = self._out('R', X, zero)
        N = self.NL
        if s.order_rn == 'R':
            e = f - h
            u1 = ((e - sg) * KR + sr) + v
            if N:
                N.scale = self._scale(f, h, sg, sr, v)
                u = N(u1)
                self.nin, self.nout = u1, u
            else:
                u = u1 / krg1
            rin = e - (KG * u + sg)
            x = rin * KR + sr
        else:
            u1 = (((f - h) - sg) - KG * sr) - krg * v
            if N:
                N.scale = self._scale(f, h, sg, sr, v)
                x = N(u1)
                self.nin, self.nout = u1, x
            else:
                x = u1 / krg1
            rin = x + v
            u = rin * KR + sr
        y = sw + g
        return (y, f, g, h, u, v, x, z), rin

    def _scale(self, f, h, sg, sr, v):
        k = self.kabs['R'] if self.s.order_rn == 'R' else 1
        k2 = 1 if self.s.order_rn == 'R' else self.kabs['G']
        return k * (abs(f) + abs(h) + abs(sg)) + k2 * abs(sr) + abs(v)

    def _deriv(self, X, sig, rin, du, dyz):
        """Правая часть, умноженная на h. du(k), dyz — входы звеньев с запаздыванием или None (текущий сигнал)."""
        h, L = self.h, self.s.links
        D = [None] * (self.n + 1)
        for i in range(1, self.n):
            D[i] = X[i + 1] * h
        y, u, z = sig[0], sig[4], sig[7]
        for k, inp in (('G', u if du['G'] is None else du['G']), ('H', y + z if dyz is None else dyz), ('R', rin),
                       ('W', u if du['W'] is None else du['W'])):
            Lk, p = L[k], self.pos[k]
            den = Lk.den
            if Lk.n == 0:
                continue
            for i in range(1, Lk.n + 1):
                inp = inp - den[i] * X[p - i + 1]
            D[p] = (inp * h) / den[0]
        return D

    # --- чтение истории
    def _hist(self, B, d, st):
        """Задержанный вход звена на стадии st = 1…4 шага после k готовых шагов; d ≥ 1."""
        n = self.k
        if self.spec:                                 # М-F-012: по времени стадии, [сторона слева, сторона справа]
            a = B[n - d][1] if n - d >= 0 else mp.mpf(0)
            b = B[n + 1 - d][0] if n + 1 - d >= 0 else mp.mpf(0)
            return a if st == 1 else (b if st == 4 else (a + b) / 2)
        # Deriv: Inc(Stage) стоит до DelayedValue, поэтому стадия 3 видит Stage = 4 → Get(D), остальные — среднее
        a = B[n - d] if n - d > 0 else mp.mpf(0)
        if st == 3:
            return a
        b = B[n - d - 1] if n - d - 1 > 0 else mp.mpf(0)
        return (b + a) / 2

    def _stage(self, X, t, st):
        d = self.d
        du = {k: self._hist(self.U, d[k], st) if d[k] else None for k in 'GW'}
        dyz = self._hist(self.V, d['H'], st) if d['H'] else None
        if self.spec:                                 # М-F-011: k1 — предел справа, k4 — слева, k2 и k3 — полусумма
            inp = self.inp.mid(t) if st in (2, 3) else self.inp.all(t, 1 if st == 1 else -1)
        else:
            inp = self.inp.all(t)
        sig, rin = self._signals(X, inp, du['G'] if self.spec else None, dyz if self.spec else None)
        return self._deriv(X, sig, rin, du, dyz)

    # --- шаг
    def step(self):
        """RK4Step, пятый вызов, фиксация памяти N, запись истории (порядок ClsIntegrate)."""
        with self.ar.ctx():
            self.dec.k = self.k + 1
            X, h, n = self.X, self.h, self.n
            t0 = X[0]
            if self.ar.ext:
                tm = h * 0.5 + t0
                t1 = t0 + h
                tn = (((h + h) * 0.5 + h) + h) / 3 + t0
            else:                                     # модель: узлы без накопления округлений
                tm, t1 = (2 * self.k + 1) * h / 2, (self.k + 1) * h
                tn = t1
            r = range(1, n + 1)
            if self.spec:
                q = self.hq
                k1 = self._stage(X, self.k * q, 1)
                tm, t1 = (2 * self.k + 1) * q / 2, (self.k + 1) * q
            else:
                k1 = self._stage(X, t0, 1)
            k2 = self._stage([tm] + [k1[i] * 0.5 + X[i] for i in r] + [None], tm, 2)
            k3 = self._stage([tm] + [k2[i] * 0.5 + X[i] for i in r] + [None], tm, 3)
            k4 = self._stage([t1] + [X[i] + k3[i] for i in r] + [None], t1, 4)
            self.X = X = [tn] + [(((k1[i] + k4[i]) * 0.5 + k2[i]) + k3[i]) / 3 + X[i] for i in r] + [mp.mpf(0)]
            self.k += 1
            if self.spec:
                self._spec_node(self.k * self.hq)
            else:
                self.sig, _ = self._signals(X, self.inp.all(tn), None, None)
                if self.NL:
                    self.NL.pin, self.NL.pout = self.nin, self.nout
                if self.buf:
                    self.U.append(self.sig[4])
                    self.V.append(self.sig[0] + self.sig[7])
            return self.sig

    def _spec_start(self):
        """М-F-003: до 0 история нулевая; в 0 — память, затем правый предел с фиксацией памяти N."""
        z = mp.mpf(0)
        self.sig = self._spec_side(Fraction(0), 1)
        self.U.append((z, self.sig[4]))
        self.V.append((z, self.sig[0] + self.sig[7]))

    def _spec_side(self, t, side):
        """Сигналы узла по пределам воздействий и истории с одной стороны; память N фиксируется."""
        n, d, j = self.k, self.d, 1 if side > 0 else 0
        get = lambda B, q: (B[n - q][j] if n - q >= 0 else mp.mpf(0)) if q else None  # noqa: E731
        sig = self._signals(self.X, self.inp.all(t, side), get(self.U, d['G']), get(self.V, d['H']))[0]
        if self.NL:
            self.NL.pin, self.NL.pout = self.nin, self.nout
        return sig

    def _spec_node(self, t):
        """Пятый вызов (М-F-011): сначала левые пределы с памятью узла n − 1, затем правые; память фиксируется оба
        раза. Левое и правое значения истории — сигналы этих частей (М-F-012), правило одно для всех типов N."""
        left = self._spec_side(t, -1)
        self.sig = self._spec_side(t, 1)
        if self.buf:
            self.U.append((left[4], self.sig[4]))
            self.V.append((left[0] + left[7], self.sig[0] + self.sig[7]))

    def dy(self):
        """dy/dt в текущем узле: SDeriv (TrajectoryFrom) — правая часть первого вызова следующего шага, без ġ."""
        with self.ar.ctx():
            D = self._stage(self.X, self.k * self.hq if self.spec else self.X[0], 1)
            L = self.s.links['W']
            r = mp.mpf(0)
            for i in range(1, L.n + 1):
                r = r + L.num[i] * D[self.n - i + 1]
            return r / self.h


# ------------------------------------------------------------------------------------ прогоны

class Curve:
    """Итог прогона: списки по узлам (индекс = номер шага, [0] — начало) и журнал решений."""

    def __init__(self, dec_):
        self.t, self.sig, self.w, self.dec = [], [], [], dec_

    def col(self, name):
        i = SIG.index(name)
        return [s[i] for s in self.sig]


def run(sysm, h, nsteps, seed=0, nlpar=None, unit=False, weight=False, tol=None, force=None, dly=None, bump=None):
    """nsteps шагов РК4. weight — ещё w = dy/dt в каждом узле (StepWeight)."""
    d = Decisions(tol, force)
    p = Process(sysm, h, seed, d, nlpar, unit, dly=dly, bump=bump)
    c = Curve(d)
    c.p = p
    c.t.append(p.X[0])
    c.sig.append(p.sig)
    if weight:
        c.w.append(p.dy())
    for _ in range(nsteps):
        c.sig.append(p.step())
        c.t.append(p.X[0])
        if weight:
            c.w.append(p.dy())
    return c


def branch_tol(k, scale):
    """T(g) разрывного решения (ПД-23, пара Б): 2k + m округлений входа и шагов на масштабе слагаемых."""
    import fixtures_check as fc
    return (4 * fc.U + (2 * k + fc.MPAR) * fc.RHO) * max(abs(float(scale)), 1e-300)


def run_as_program(v, h, nsteps, letters=None, seed=0, nlpar=None, unit=False, weight=False):
    """Модель (200 бит) на ветви программы. Если какое-то разрывное решение лежит у порога (|g| ≤ T(g)), ветвь
    берётся из счёта ext — повтора Extended; все решения вне T(g) обязаны совпасть. Возвращает (кривая, ext или None).
    Только режим delphi. У кривой: dec.near — почти равные решения, dec.diff — где ветвь программы другая."""
    s = System(v, Arith(), letters)
    c = run(s, h, nsteps, seed, nlpar, unit, weight, tol=branch_tol)
    if not c.dec.near:
        return c, None
    se = System(v, Arith(ext=True), letters)
    ce = run(se, h, nsteps, seed, nlpar, unit, weight)
    if ce.dec.log == c.dec.log:
        return c, ce
    c = run(s, h, nsteps, seed, nlpar, unit, weight, tol=branch_tol, force=ce.dec.log)
    return c, ce


def sensitivity(v, h, nsteps, need, letters=None, stages='delphi', seed=0, nlpar=None, unit=False, weight=False,
                names=('y', 'u'), force=None, with_h=True):
    """S_p(x_k) = Σ|∂x_k/∂p_i|·|p_i| (ПД-4): параметры звеньев, N, воздействий, числа формул, буквы и шаг h, не точные в f64.

    На каждый вход — один прогон с возмущением p_i·(1 + 10⁻²⁰); разность делится на 10⁻²⁰. При 200 битах верны не
    меньше 15 цифр. Производная берётся на закреплённой ветви (реле, моменты воздействий): все прогоны идут по журналу
    решений основного, force — по журналу программы; запаздывания в шагах тоже закреплены (d = RoundEven(τ/h)).
    'branch' — входы, при возмущении которых решение или d было бы другим:
    там S_p — производная на ветви, а сам переход разбирается по ПД-23.
    Возвращает {имя: {k: S_p}}, 'inputs', 'branch', 'by_input' ({вход: {имя: наибольший вклад по k}})."""
    base = run(System(v, Arith(), letters, stages=stages), h, nsteps, seed, nlpar, unit, weight, force=force)
    log, own = base.dec.log, len(base.dec.diff)
    names = list(names) + (['w'] if weight else [])
    pick = lambda c, nm, k: c.w[k] if nm == 'w' else c.sig[k][SIG.index(nm)]  # noqa: E731
    out = {nm: {k: mp.mpf(0) for k in need} for nm in names}
    keys = base.p.s.inputs()
    hq = h if isinstance(h, Fraction) else to_fraction(h)
    if with_h and Fraction(float(hq)) != hq:
        keys = keys + ['h']
    res = {'inputs': keys, 'branch': [], 'by_input': {}}
    with mp.workprec(MP_PREC):
        d = mp.mpf(10) ** -20
        for key in keys:
            hk = h * ((1 + d) if not isinstance(h, Fraction) else 1 + Fraction(1, 10 ** 20)) if key == 'h' else h
            c = run(System(v, Arith(), letters, (key, 1 + d), stages), hk, nsteps, seed, nlpar, unit, weight, force=log,
                    dly=base.p.d)
            if len(c.dec.diff) != own or c.p.own_d != base.p.d:
                res['branch'].append(key)
            top = res['by_input'][key] = {}
            for nm in names:
                for k in need:
                    g = abs(pick(c, nm, k) - pick(base, nm, k)) / d
                    out[nm][k] += g
                    top[nm] = max(top.get(nm, 0.0), float(g))
    res.update({nm: {k: float(x) for k, x in dd.items()} for nm, dd in out.items()})
    return res


def input_scale(typ, P, t, value):
    """A_i(t): сумма модулей слагаемых формулы воздействия М-F-006 (tolerances.md, «Округление воздействий»)."""
    a = [abs(float(x)) for x in P]
    t = float(t)
    if typ == 1:
        return (a[2] * t + a[1]) * t + a[0]
    if typ == 2:                              # слагаемые 1 и e^(−bt)
        return a[0] * (1 + math.exp(-float(P[1]) * t))
    if typ == 3:
        return sum(a[i] * (1 + a[i + 1] * t + a[i + 2]) for i in (0, 3, 6))
    if typ == 5:
        return 3 * a[1]
    if typ == 7:
        return a[0] * (t + a[1]) if value else 0.0
    return abs(float(value))


def input_rounding(v, h, nsteps, need, letters=None, stages='delphi', seed=0, unit=False, names=('y', 'u'), stride=1):
    """S_в(x_k) = Σ_i Σ_{j≤k} |∂x_k/∂i_j|·A_i(t_j): вклад округлений воздействий i = f, g, v, z (tolerances.md, 5.1).

    i_j — возмущение воздействия i на шаге j: стадии шага от t_{j−1} до t_j и узел t_j. Линейная схема — один прогон на
    канал: отклик зависит только от k − j; отдельно узел 0, где шага ещё нет. С N отклик берётся на закреплённой ветви,
    прогон на каждый stride-й шаг, между ними — то же значение, сдвинутое по времени. Для приёмки — stride = 1. Больше 1 —
    только прикидка: с памятью N ответ бывает занижен в разы (люфт с задержкой W: S_в(u) = 9,94 при 1 и 2,79 при 8).
    Возвращает {имя: {k: S_в}}."""
    s = System(v, Arith(), letters, stages=stages)
    base = run(s, h, nsteps, seed, unit=unit)
    idx = {nm: SIG.index(nm) for nm in names}
    col = {'f': 1, 'g': 2, 'v': 5, 'z': 7}
    d = mp.mpf(10) ** -20
    out = {nm: {k: 0.0 for k in need} for nm in names}

    def response(ch, j):
        c = run(s, h, nsteps, seed, unit=unit, force=base.dec.log, dly=base.p.d, bump=(ch, j, d))
        with mp.workprec(MP_PREC):
            return {nm: [abs(float((a[i] - b[i]) / d)) for a, b in zip(c.sig, base.sig)] for nm, i in idx.items()}
    for ch in 'fgvz':
        typ, P = base.p.inp.typ[ch], base.p.inp.par[ch]
        A = [input_scale(typ, P, base.t[j], base.sig[j][col[ch]]) for j in range(nsteps + 1)]
        if not any(A):
            continue
        g0 = response(ch, 0)
        grid = list(range(1, nsteps + 1, stride)) if s.nl else [1]
        for m, j0 in enumerate(grid):
            g = response(ch, j0)
            for j in range(j0, grid[m + 1] if m + 1 < len(grid) else nsteps + 1):
                if A[j]:
                    for nm in names:
                        for k in need:
                            if k >= j:
                                out[nm][k] += g[nm][k - j + j0] * A[j]
        for nm in names:
            for k in need:
                out[nm][k] += g0[nm][k] * A[0]
    return out


# ------------------------------------------------------------------------------------ интегралы и показатели

def integrals(curve, h, ar, double=False):
    """I₁, I₂ — правые прямоугольники. double=True — как Minim.MinSearch: e и накопители Double."""
    with ar.ctx():
        r = to_double if double else (lambda x: x)
        s1 = s2 = mp.mpf(0)
        for sig in curve.sig[1:]:
            e = r(sig[1] - sig[0])
            s1 = r(abs(e) * h + s1)
            s2 = r((e * e) * h + s2)
        return s1, s2


def weight_info(curve, ar):
    """Итоги StepWeight: h в конце, наибольшее |w| (первое строгое) и его момент, площадь трапециями."""
    with ar.ctx():
        half = mp.mpf(0.5)
        wmax, tw, area = mp.mpf(0), mp.mpf(0), mp.mpf(0)
        w, t = curve.w, curve.t
        for i in range(len(w)):
            if abs(w[i]) > wmax:
                wmax, tw = abs(w[i]), t[i]
            if i:
                area = area + half * (w[i] + w[i - 1]) * (t[i] - t[i - 1])
        return {'hend': curve.sig[-1][0], 'wmax': wmax, 'twmax': tw, 'area': area}


def step_quality(t, y, ar, band='0.05'):
    """Quality.StepQuality по точкам кривой процесса (без начальной точки). Кроме показателей возвращает служебные
    поля: i_max, i_peak, i10, i90, i_last — номера точек (с 0), n, drift, u — нормированная кривая."""
    with ar.ctx():
        b = ar.lit(band)
        q = {'valid': 0, 'notes': []}
        n = len(y)
        if n < 10:
            q['notes'].append('мало точек')
            return q
        ntail = max(1, n // 20)
        s = mp.mpf(0)
        for i in range(n - ntail, n):
            s = s + y[i]
        yinf = s / ntail
        q.update(yinf=yinf, n=n, ntail=ntail)
        if abs(yinf) < ar.lit('1e-9'):
            q['notes'].append('установившееся значение близко к нулю')
            return q
        u = [x / yinf for x in y]
        q['valid'], q['u'] = 1, u
        im = 0
        for i in range(1, n):
            if u[i] > u[im]:
                im = i
        q['i_max'], q['ymax'] = im, u[im] * yinf
        q['sigma'] = (u[im] - 1) * 100 if u[im] > 1 else mp.mpf(0)
        q['tpeak'], q['i_peak'] = t[im], None
        lim = 1 + ar.lit('1e-12')
        for i in range(1, n - 1):
            if u[i] > u[i - 1] and u[i] >= u[i + 1] and u[i] > lim:
                q['i_peak'] = i
                q['tpeak'] = parabola_peak(t, u, i)
                break
        cr = [cross_up(t, u, ar.lit(x)) for x in ('0.1', '0.9')]
        q['hasrise'] = int(cr[0] is not None and cr[1] is not None)
        if q['hasrise']:
            q['trise'] = cr[1][0] - cr[0][0]
            q['i10'], q['i90'] = cr[0][1], cr[1][1]
        else:
            q['notes'].append('время нарастания не определено')
        il = -1
        for i in range(n - 1, -1, -1):
            if abs(u[i] - 1) > b:
                il = i
                break
        q['i_last'] = il
        if il < 0:
            q['tsettle'] = mp.mpf(0)
        elif il == n - 1:
            q['tsettle'] = t[n - 1]
        else:
            e = 1 + b if u[il] > 1 else 1 - b
            den = u[il] - u[il + 1]
            q['tsettle'] = t[il] + (t[il + 1] - t[il]) * (u[il] - e) / den if den != 0 else t[il + 1]
        settled = il < n - n // 10
        q['drift'] = None
        if settled and n >= 2 * ntail:
            s = mp.mpf(0)
            for i in range(n - 2 * ntail, n - ntail):
                s = s + u[i]
            q['drift'] = abs(s / ntail - 1)
            if q['drift'] > ar.lit('0.2') * b:
                settled = False
        q['settled'] = int(settled)
        if not settled:
            q['notes'].append('процесс не установился')
        q['nosc'], q['i_osc'] = 0, []
        if q['tsettle'] > 0:
            for i in range(1, n - 1):
                if u[i] > u[i - 1] and u[i] >= u[i + 1] and u[i] > 1 + b and t[i] < q['tsettle']:
                    q['nosc'] += 1
                    q['i_osc'].append(i)
        return q


def parabola_peak(t, u, i):
    """Вершина параболы по трём узлам с ограничением соседними узлами (Quality.pas)."""
    den = u[i - 1] - 2 * u[i] + u[i + 1]
    h = (t[i + 1] - t[i - 1]) / 2
    tp = t[i]
    if den < 0:
        tp = t[i] + h * (u[i - 1] - u[i + 1]) / (2 * den)
    return min(max(tp, t[i - 1]), t[i + 1])


def cross_up(t, u, lvl):
    """CrossUp: первый узел с u ≥ lvl, момент — линейной интерполяцией. (момент, номер) или None."""
    for i, x in enumerate(u):
        if x >= lvl:
            if i == 0:
                return t[0], 0
            d = x - u[i - 1]
            return (t[i - 1] + (t[i] - t[i - 1]) * (lvl - u[i - 1]) / d if d > 0 else t[i]), i
    return None


# ------------------------------------------------------------------------------------ начальная память от прошлых сборок

def stale_nlpar(variants, vid):
    """NLpar — глобальная переменная: сборка ставит её только для реле и люфта, иначе остаётся значение прошлой
    сборки. Выгрузчик считает варианты подряд, поэтому значение берётся у последнего варианта с реле или люфтом."""
    val = None
    for v in variants:
        try:
            p = System(v, Arith(ext=True)).nlpar if (v['elements'].get('N') or {'type': 1})['type'] != 1 else None
        except ModelError:
            p = None
        if p is not None:
            val = p
        if v['id'] == vid:
            break
    return val if val is not None else mp.mpf(0)


# ------------------------------------------------------------------------------------ побитная сверка и печать

def load_variants():
    return json.load(open(os.path.join(ROOT, 'fixtures', 'variants.json'), encoding='utf-8'))['variants']


def bits_of(vid):
    """Счёт ext против hex80 одного варианта: {(окно, величина): [совпало, всего, наибольшая отн. разность]}."""
    import fixtures_check as fc
    fx = json.load(open(os.path.join(ROOT, 'fixtures', 'delphi', vid + '.json'), encoding='utf-8'))
    V = fc.vals(fx)
    v = dict(fx['input'], id=vid)
    out = {}

    def put(w, q, dv, x):
        s = out.setdefault((w, q), [0, 0, 0.0])
        x = to_fraction(x) if isinstance(x, mp.mpf) else x
        s[1] += 1
        s[0] += dv == x
        if dv != x:
            s[2] = max(s[2], float(abs(dv - x) / max(abs(dv), abs(x))))

    ar = Arith(ext=True)
    if ('cls', 'y') in V:
        ax = Axes(V[('cls', 'T')]['-'], V[('cls', 'ax.cell')]['-'])
        h = delphi_step(v['step'], ax)
        put('cls', 'Hs', V[('cls', 'Hs')]['-'], h)
        c = run(System(v, ar), h, V[('cls', 'nsteps')]['-'], seed=int(v.get('randseed', 0)))
        for q in ('t', 'y', 'u', 'e'):
            for a, dv in V.get(('cls', q), {}).items():
                k = int(a)
                with ar.ctx():
                    x = c.t[k] if q == 't' else (c.sig[k][1] - c.sig[k][0] if q == 'e' else c.sig[k][SIG.index(q)])
                put('cls', q, dv, x)
        sq = step_quality(c.t[1:], [s[0] for s in c.sig[1:]], ar)
        for q in ('yinf', 'ymax', 'tpeak', 'sigma', 'trise', 'tsettle', 'nosc', 'settled', 'hasrise', 'valid'):
            if ('stepq', q) in V:
                put('stepq', q, V[('stepq', q)]['-'], sq[q])
    if ('weight', 'h') in V:
        with ar.ctx():
            h = from_fraction_exact(V[('weight', 'tend')]['-']) / 2000
        c = run(System(v, ar), h, 2000, unit=True, weight=True)
        for q in ('t', 'h', 'w'):
            for a, dv in V[('weight', q)].items():
                k = int(a)
                put('weight', q, dv, c.t[k] if q == 't' else (c.w[k] if q == 'w' else c.sig[k][0]))
        for q, x in weight_info(c, ar).items():
            put('weight', q, V[('weight', q)]['-'], x)
    for key, i1 in V.get(('min', 'I1'), {}).items():
        lt = {'A': V[('min', 'A')][key], 'B': V[('min', 'B')][key]}
        h = from_fraction_exact(V[('min', 'Hs')][key])
        c = run(System(v, ar, lt), h, V[('min', 'nsteps')][key], seed=int(v.get('randseed', 0)))
        s1, s2 = integrals(c, h, ar, double=True)
        put('min', 'I1', i1, s1)
        put('min', 'I2', V[('min', 'I2')][key], s2)
        put('min', 'tend', V[('min', 'tend')][key], c.t[-1])
    return vid, out


def main():
    if hasattr(sys.stdout, 'reconfigure'):
        sys.stdout.reconfigure(encoding='utf-8')
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest='cmd', required=True)
    p = sub.add_parser('run', help='процесс варианта fixtures')
    p.add_argument('id')
    p.add_argument('--stages', choices=('delphi', 'spec'), default='delphi')
    p.add_argument('--every', type=int, default=100)
    p.add_argument('--tmax', default='', help='конец окна, с (по умолчанию — T из fixtures/delphi)')
    p.add_argument('--sp', action='store_true', help='ещё S_p(y_k), S_p(u_k): по прогону на вход')
    p.add_argument('--steps', type=int, default=0, help='число шагов (по умолчанию — до останова по пикселю, Q-006)')
    p.add_argument('--json', default='', help='записать узлы в файл JSON (числа — 40 цифр)')
    b = sub.add_parser('bits', help='повтор Extended против hex80')
    b.add_argument('--only', default='')
    b.add_argument('--jobs', type=int, default=4)
    b.add_argument('--show', action='store_true', help='по каждому варианту')
    a = ap.parse_args()
    if a.cmd == 'run':
        v = next(x for x in load_variants() if x['id'] == a.id)
        if a.tmax:
            T = dec(a.tmax)
        else:
            import fixtures_check as fc
            fx = json.load(open(os.path.join(ROOT, 'fixtures', 'delphi', a.id + '.json'), encoding='utf-8'))
            T = fc.vals(fx)[('cls', 'T')]['-']
        ax = Axes(T, v['cell'])
        h = delphi_step(v['step'], ax)
        if a.stages == 'spec':                       # совместимость ТАУ-4: h = S·dX/4 точно, 20/S шагов (М-F-002, М-G-005)
            h = dec(v['step']) * to_fraction(ax.dX) / 4
            ns = a.steps or round_even(mp.mpf(20) / Arith().num(v['step']))
        else:
            ns = a.steps or len(delphi_times(h, axes=ax)) - 1
        seed = int(v.get('randseed', 0))
        c, _ = run_as_program(v, h, ns, seed=seed) if a.stages == 'delphi' else \
            (run(System(v, Arith(), stages=a.stages), h, ns, seed), None)
        ks = [k for k in range(ns + 1) if k % a.every == 0 or k == ns]
        sp = sensitivity(v, h, ns, ks, stages=a.stages, seed=seed, force=c.dec.log) if a.sp else None
        rows = [{'k': k, 't': mp.nstr(c.t[k], 40), **{q: mp.nstr(c.sig[k][i], 40) for i, q in enumerate(SIG)},
                 **({'sp_y': sp['y'][k], 'sp_u': sp['u'][k]} if sp else {})} for k in ks]
        if a.json:
            with open(a.json, 'w', encoding='utf-8') as fh:
                json.dump({'id': a.id, 'stages': a.stages, 'h': mp.nstr(Arith().num(h), 40), 'nsteps': ns, 'rows': rows,
                           **({'inputs': sp['inputs'], 'branch': sp['branch']} if sp else {})}, fh, ensure_ascii=False, indent=1)
        else:
            print('k t y u' + (' S_p(y) S_p(u)' if sp else ''))
            for r in rows:
                print(r['k'], r['t'][:14], r['y'], r['u'], *([f"{r['sp_y']:.3e} {r['sp_u']:.3e}"] if sp else []))
            if sp:
                print('входы:', ', '.join(sp['inputs']), '; решение у порога меняет:', ', '.join(sp['branch']) or 'нет')
        return 0
    ids = [x for x in a.only.split(',') if x] or [v['id'] for v in load_variants()]
    from concurrent.futures import ProcessPoolExecutor
    tot = {}
    with ProcessPoolExecutor(a.jobs) as ex:
        for vid, out in ex.map(bits_of, ids):
            if a.show and out:
                print(vid, ' '.join(f'{w}.{q}:{s[0]}/{s[1]}' + (f'({s[2]:.1e})' if s[2] else '') for (w, q), s in out.items()),
                      flush=True)
            for key, s in out.items():
                r = tot.setdefault(key, [0, 0, 0.0])
                r[0] += s[0]
                r[1] += s[1]
                r[2] = max(r[2], s[2])
    print('окно.величина      бит в бит   всего   наибольшая отн. разность')
    for (w, q), s in sorted(tot.items()):
        print(f'{w + "." + q:18s} {s[0]:9d} {s[1]:7d}   {s[2]:.2g}')
    return 0


if __name__ == '__main__':
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    sys.exit(main())
