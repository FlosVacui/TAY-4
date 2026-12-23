"""Строгий поиск нулей экспоненциальных сумм.

f(t) = Re sum_k e^{λ_k (t − o_k)} P_k(t − o_k), P_k — многочлены
(коэффициенты по возрастанию степеней). Так записываются h(t), w(t),
ε(t) линейной системы и вход реле x(t) между событиями.

Сетка с шагом h не гарантирует один нуль на шаге: сумма n экспонент
может иметь до n − 1 нулей сколь угодно близко друг к другу. Поэтому
каждый шаг сетки проверяется строго, по оценкам производных:

- на [a, b] с серединой m и полушириной r: если |f(m)| > r·max|f'|,
  нулей нет (теорема Лагранжа: |f(t) − f(m)| ≤ r·max|f'|);
- если min|f'| > 0 на [a, b], то f монотонна: нуль есть ровно тогда,
  когда f меняет знак на концах, и он единственный;
- иначе отрезок делится пополам.

max|f'| и min|f'| на отрезке оцениваются по формуле Тейлора в середине
(производные до порядка K в точке m, K = M − 1 в пределах 4…8, M — размер
базиса суммы: кратность нуля не больше M − 1), остаток — по грубой
строгой оценке |f^(K+1)| через модули коэффициентов: |e^{λu}| ≤ e^{Re λ·u*}
(u* — конец, где показатель больше), |P(u)| ≤ sum |c_j|·U^j,
U = max |u| на отрезке. К значениям в середине добавляется запас на
округление rnd·mag (rnd = 10^(−wp+5), mag — сумма модулей слагаемых).

Полоса шума. Коэффициенты округлены до wp знаков, поэтому знак f доказан
лишь там, где |f| > rnd·mag. У нуля кратности m полоса без доказанного
знака шириной ~ (rnd·mag/|f^(m)|)^(1/m) много шире δ = 10^(−wp/2), и
деление внутри неё давало ложные нули (m = 3) или исчерпание делений
(m ≥ 4). Поэтому кусок, где строго sup|f| ≤ 2·rnd·mag (или короче δ),
не делится; смежные такие куски и монотонные куски с недоказанным знаком
на конце сливаются в группу. Знаки на концах группы доказаны; нечётное
число смен знака даёт один нуль (уточняется на группе), чётное —
«касание» (точка выдаётся как кандидат с направлением 0). Нули в одной
полосе сливаются; сдвиг точки в пределах полосы меняет интеграл |f| и
значение экстремума не больше чем на ширину полосы × 2·rnd·mag.
"""
from __future__ import annotations

from mpmath import mp, mpf, mpc

from .common import frac_to_mp, check_deadline, spend


class ExpSum:
    """Re sum e^{λ(t − o)} sum_j c_j (t − o)^j."""

    __slots__ = ("terms",)

    def __init__(self, terms):
        # terms: список (λ, [c_0, c_1, ...], o)
        self.terms = [(mpc(l), [mpc(c) for c in cs], mpf(o)) for l, cs, o in terms
                      if any(c != 0 for c in cs)]

    @staticmethod
    def from_modal(modal, origin=0):
        return ExpSum([(lam, list(c), origin) for lam, c in modal.terms])

    def __add__(self, other):
        r = ExpSum([])
        r.terms = self.terms + other.terms
        return r

    def scaled(self, k):
        r = ExpSum([])
        r.terms = [(l, [k * c for c in cs], o) for l, cs, o in self.terms]
        return r

    def without_constant(self):
        """Без слагаемых с λ = 0 и постоянным многочленом (сдвиг уровня)."""
        r = ExpSum([])
        r.terms = [(l, cs, o) for l, cs, o in self.terms if not (l == 0 and len(cs) == 1)]
        return r

    def plus_constant(self, c):
        r = ExpSum([])
        r.terms = self.terms + ([(mpc(0), [mpc(c)], mpf(0))] if c != 0 else [])
        return r

    def deriv(self):
        out = []
        for lam, cs, o in self.terms:
            n = len(cs)
            d = []
            for k in range(n):
                v = lam * cs[k]
                if k + 1 < n:
                    v += (k + 1) * cs[k + 1]
                d.append(v)
            while len(d) > 1 and d[-1] == 0:
                d.pop()
            if any(c != 0 for c in d):
                out.append((lam, d, o))
        r = ExpSum([])
        r.terms = out
        return r

    def eval(self, t):
        """Значение (вещественное) и сумма модулей слагаемых (для округления)."""
        t = mpf(t)
        s = mpc(0)
        mag = mpf(0)
        for lam, cs, o in self.terms:
            u = t - o
            pv = mpc(0)
            pm = mpf(0)
            au = abs(u)
            for c in reversed(cs):
                pv = pv * u + c
                pm = pm * au + abs(c)
            e = mp.exp(lam * u)
            s += e * pv
            mag += abs(e) * pm
        return s.real, mag

    def __call__(self, t):
        return self.eval(t)[0]

    def bound(self, a, b):
        """Строгая верхняя оценка max |f| на [a, b]."""
        tot = mpf(0)
        for lam, cs, o in self.terms:
            ua, ub = a - o, b - o
            us = ub if lam.real >= 0 else ua
            U = max(abs(ua), abs(ub))
            pm = mpf(0)
            for c in reversed(cs):
                pm = pm * U + abs(c)
            tot += mp.exp(lam.real * us) * pm
        return tot * (1 + mpf(2) ** (-20))

    def tail_bound(self, T):
        """Оценка sup_{t ≥ T} |f(t)| для затухающей суммы (все Re λ < 0).

        Слагаемое e^{−αu}·u^j убывает при u ≥ j/α, поэтому оценка верна
        при T ≥ tail_start(). Возвращает None, если есть Re λ ≥ 0.
        """
        tot = mpf(0)
        for lam, cs, o in self.terms:
            if lam.real >= 0:
                return None
            u = T - o
            pm = mpf(0)
            for c in reversed(cs):
                pm = pm * abs(u) + abs(c)
            tot += mp.exp(lam.real * u) * pm
        return tot * (1 + mpf(2) ** (-20))

    def tail_start(self):
        """T, начиная с которого tail_bound монотонно оценивает хвост."""
        t = mpf(0)
        for lam, cs, o in self.terms:
            if lam.real < 0 and len(cs) > 1:
                t = max(t, o + (len(cs) - 1) / (-lam.real))
            elif lam.real < 0:
                t = max(t, o)
        return t


class ZeroFinder:
    """Нули f на отрезках с доказательством полноты (см. описание модуля).

    Оценки max|f'| и min|f'| на отрезке берутся по формуле Тейлора в
    середине m до порядка K, остаток — через грубую оценку |f^(K+1)|:
      max|f^(i)| ≤ sum_{j=i..K} |f^(j)(m)| r^(j−i)/(j−i)! + M_{K+1} r^(K+1−i)/(K+1−i)!,
      min|f'|   ≥ |f'(m)| − sum_{j=2..K} |f^(j)(m)| r^(j−1)/(j−1)! − M_{K+1} r^K/K!.
    Так грубая оценка входит лишь с множителем r^K, и сокращение
    слагаемых (например, w(0) = 0 у систем с относительным порядком ≥ 2)
    не мешает доказательству на малых отрезках.
    """

    K = 4       # наименьший порядок
    K_MAX = 8   # наибольший

    def __init__(self, f: ExpSum):
        self.f = f
        # f — решение линейного ОДУ порядка M (M — размер базиса
        # e^{λt}t^j, у комплексного λ — два вещественных), поэтому кратность
        # нуля ненулевой f не больше M − 1. Порядок Тейлора берётся не
        # меньше этой кратности (до K_MAX): иначе у кратного нуля остаток
        # M_{K+1} r^(K+1) заставляет дробить полосу шума на мелкие куски.
        M = sum(len(cs) * (1 if lam.imag == 0 else 2) for lam, cs, _ in f.terms)
        self.K = max(ZeroFinder.K, min(self.K_MAX, M - 1))
        self.ders = [f]
        for _ in range(self.K + 1):
            self.ders.append(self.ders[-1].deriv())
        self.rnd = mpf(10) ** (-(mp.dps - 5))
        self.fact = [mp.factorial(k) for k in range(self.K + 2)]

    def _delta(self, t):
        return mpf(10) ** (-(mp.dps // 2)) * max(mpf(1), abs(t))

    def reliable(self, e):
        """Знак значения e = (f, mag) доказан: |f| больше запаса на округление."""
        return abs(e[0]) > self.rnd * e[1]

    def _tests(self, a, b, m, r):
        """(нулей нет, f монотонна, f на куске на уровне шума, (f(m), mag))."""
        K = self.K
        vals = []
        for j in range(K + 1):
            v, mag = self.ders[j].eval(m)
            vals.append((v, mag))
        up = [abs(v) + self.rnd * mag for v, mag in vals]
        MK1 = self.ders[K + 1].bound(a, b)
        # max |f'| на отрезке
        b1 = sum(up[j] * r ** (j - 1) / self.fact[j - 1] for j in range(1, K + 1)) \
            + MK1 * r ** K / self.fact[K]
        f0, mag0 = vals[0]
        if abs(f0) - self.rnd * mag0 > r * b1:
            return True, False, False, vals[0]
        low1 = abs(vals[1][0]) - self.rnd * vals[1][1] \
            - sum(up[j] * r ** (j - 1) / self.fact[j - 1] for j in range(2, K + 1)) \
            - MK1 * r ** K / self.fact[K]
        # полоса шума: sup |f| на куске ≤ |f(m)| + rnd·mag + r·max|f'| ≤ 2·rnd·mag
        noise = abs(f0) + r * b1 <= self.rnd * mag0
        return False, low1 > 0, noise, vals[0]

    def _eval_pt(self, t, e):
        if isinstance(e, tuple):
            return e
        return self.f.eval(t)

    def cell(self, a, b, fa=None, fb=None, info=None):
        """Нули f на (a, b]: список (t, dirn), dirn = +1 (снизу вверх),
        −1 (сверху вниз), 0 (касание: кратный нуль чётной кратности или
        группа нулей в полосе шума без смены знака), None (группа у
        начала a, где знак f(a) не доказан: нуль в самом a).
        Порядок — по возрастанию t. fa, fb — значения f(a), f(b) или пары
        (f, mag) из ExpSum.eval. info (словарь) получает 'splits' — число
        делений отрезка.

        Кусок, где ни одна проверка не прошла, но sup |f| на нём строго не
        больше 2·rnd·mag (полоса шума), не делится. Смежные такие куски
        вместе с монотонными кусками, у которых знак на конце не доказан,
        сливаются в группу [A, B]. Знаки на её концах берутся там, где они
        доказаны (|f| > rnd·mag или соседний кусок без нулей). Нечётное
        число смен знака в группе даёт один нуль (уточняется на [A, B]),
        чётное — касание в середине полосы шума."""
        f = self.f
        if not f.terms:
            return []
        ea = self._eval_pt(a, fa)
        eb = self._eval_pt(b, fb)
        out = []
        stack = [(a, b, ea, eb)]
        budget = 200000
        splits = 0
        b0 = b
        # знак слева от текущей точки (доказанный) и открытая группа
        last_sign = (1 if ea[0] > 0 else -1) if self.reliable(ea) else None
        grp = None

        def sgn(e):
            return 1 if e[0] > 0 else -1

        def open_grp(p, ep):
            s = sgn(ep) if self.reliable(ep) else last_sign
            return {"A": p, "sA": s, "lo": None, "hi": None}

        def core(g, lo, hi):
            g["lo"] = lo if g["lo"] is None else min(g["lo"], lo)
            g["hi"] = hi if g["hi"] is None else max(g["hi"], hi)

        def close_grp(g, B, sB):
            t = (g["lo"] + g["hi"]) / 2
            sA = g["sA"]
            if sA is None:
                out.append((t, None))
            elif sB is None or sA == sB:
                out.append((t, 0))
            else:
                from .step import bracket_root
                # значения на концах — только знаки (сами f(A), f(B) могут
                # быть шумом, если знак доказан соседним куском)
                t = bracket_root(f, g["A"], B, mpf(sA), mpf(sB))
                out.append((t, sB))

        while stack:
            budget -= 1
            spend()
            if budget % 256 == 0:
                check_deadline()
            if budget < 0:
                raise RuntimeError("поиск нулей: слишком много делений (f почти тождественный нуль?)")
            p, q, ep, eq = stack.pop()
            m = (p + q) / 2
            r = (q - p) / 2
            none, monotone, noise, em = self._tests(p, q, m, r)
            if none:
                s = sgn(em)  # знак на всём куске доказан
                if grp is not None:
                    close_grp(grp, p, s)
                    grp = None
                last_sign = s
                continue
            if monotone:
                rp, rq = self.reliable(ep), self.reliable(eq)
                if grp is not None and rp:
                    close_grp(grp, p, sgn(ep))
                    grp = None
                if grp is None and rp and rq:
                    if sgn(ep) != sgn(eq):
                        from .step import bracket_root
                        out.append((bracket_root(f, p, q, ep[0], eq[0]), sgn(eq)))
                    last_sign = sgn(eq)
                    continue
                # знак на конце не доказан: нуль (если есть) в полосе шума
                # у этого конца — кусок входит в группу
                if grp is None:
                    grp = open_grp(p, ep)
                if not rp:
                    core(grp, p, p)
                if not rq:
                    core(grp, q, q)
                else:
                    close_grp(grp, q, sgn(eq))
                    grp = None
                    last_sign = sgn(eq)
                continue
            if noise or r < self._delta(m):
                if grp is None:
                    grp = open_grp(p, ep)
                core(grp, p, q)
                continue
            # левая половина — последней в стек, чтобы выйти первой
            splits += 1
            stack.append((m, q, em, eq))
            stack.append((p, m, ep, em))
        if grp is not None:
            close_grp(grp, b0, sgn(eb) if self.reliable(eb) else None)
        if info is not None:
            info["splits"] = splits
        return out

    def reliable_point(self, lo, c):
        """Точка рядом с c (в (lo, c]), где знак f доказан, и (f, mag) в ней.
        Граница ячейки внутри полосы шума сдвигается влево: так группа
        нулей не разрезается границей. Если такой точки нет — сама c."""
        e = self.f.eval(c)
        if self.reliable(e):
            return c, e
        for j in range(1, 9):
            t = c - (c - lo) * j / 17
            et = self.f.eval(t)
            if self.reliable(et):
                return t, et
        return c, e

    def scan(self, a, b, h, skip_left=True, stop=None):
        """Нули на (a, b] по ячейкам. Начальный шаг h; если ячейка решена
        без делений, следующая берётся вдвое длиннее (полнота от длины
        ячейки не зависит — её обеспечивают оценки), иначе шаг снова h.
        Внутренние границы ячеек ставятся в точки с доказанным знаком f.
        skip_left — отбросить нуль в самом a: группу у a, где знак f(a) не
        доказан, и нули в пределах δ от a (шум округления у начала
        отрезка); иначе такая группа выдаётся касанием (dirn 0).
        stop(список нулей ячейки) -> True прерывает обход."""
        out = []
        x0 = a
        d0 = self._delta(x0)
        ea = self.f.eval(a)
        hc = h
        while a < b:
            c = min(a + hc, b)
            if c < b:
                c, ec = self.reliable_point(a, c)
            else:
                ec = self.f.eval(c)
            info = {}
            zs = self.cell(a, c, ea, ec, info)
            if skip_left:
                zs = [z for z in zs if z[1] is not None and z[0] - x0 > d0]
            else:
                zs = [(t, 0 if d is None else d) for t, d in zs]
            out.extend(zs)
            if stop is not None and zs and stop(zs):
                break
            hc = hc * 2 if info.get("splits", 0) == 0 and not zs else h
            a, ea = c, ec
        return out
