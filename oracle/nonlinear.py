"""Нелинейная система с реле: описывающие функции, гармоническая
линеаризация (ГЛ), процесс с реле и запаздыванием.

Реле (общий вид). Выход ±b или 0. Включение при |x| > c_on, выключение
при |x| < c_off, c_off ≤ c_on, c_off ≥ −c_on:
  идеальное реле            c_on = c_off = 0;
  реле с зоной               c_on = c_off = c;
  реле с гистерезисом        c_on = c, c_off = −c (двухпозиционное);
  зона с полосой δ           c_on = c + δ, c_off = c − δ.
Из состояния +1 при x < c_off реле уходит в −1, если c_off ≤ −c_on, иначе в 0.

Описывающая функция (Попов, Пальтов «Приближённые методы исследования
нелинейных автоматических систем», гл. I; Бесекерский, Попов, гл. 18).
При x = a sin ψ реле включено от ψ₁ = arcsin(c_on/a) до
ψ₂ = π − arcsin(c_off/a), отсюда
  q(a)  = 2b/(πa) · (√(1 − c_on²/a²) + √(1 − c_off²/a²)),
  q'(a) = −2b (c_on − c_off)/(π a²),   N(a) = q + j q'   (a ≥ c_on, |c_off|).
Частные случаи: идеальное 4b/(πa); с зоной 4b/(πa)·√(1 − c²/a²);
с гистерезисом 4b/(πa)·√(1 − c²/a²) − j·4bc/(πa²).

Уравнение ГЛ: 1 + N(a)·L(jω) = 0, где L — линейная часть, которую видит N:
L = R(HW + G) (разомкнутая система в точке x, модуль scheme).

Процесс (метод шагов). Между событиями выход реле постоянен, и каждая
линейная часть решается точно: состояние в форме сопровождающей матрицы
многочлена s·P(s) (вход — состояние), e^{Ah} = V e^{Jh} V⁻¹ с
конфлюэнтной матрицей Вандермонда V (кратности корней точные).
Запаздывание сдвигает моменты прихода скачков входа: они известны заранее.
Переключения реле — нули x(t) − порог, найденные строго (модуль expsum:
на каждом шаге доказано, что нулей нет или функция монотонна, иначе шаг
делится), затем уточнённые до полной точности — не по сетке.
"""
from __future__ import annotations

import heapq
from fractions import Fraction

from mpmath import mp, mpf, mpc

from . import poly as P
from . import roots as Rt
from .common import frac_to_mp, to_frac, twice, floor_err
from .step import bracket_root
from .expsum import ExpSum, ZeroFinder


# ------------------------------------------------------------- реле

class Relay:
    def __init__(self, b, c_on, c_off):
        self.b = Fraction(b)
        self.c_on = Fraction(c_on)
        self.c_off = Fraction(c_off)
        if self.c_off > self.c_on or self.c_off < -self.c_on:
            raise ValueError("нужно −c_on ≤ c_off ≤ c_on")

    @staticmethod
    def from_json(d, params=None):
        t = d.get("type", "general")
        b = to_frac(d["b"], params)
        if t == "ideal":
            return Relay(b, 0, 0)
        if t == "deadzone":
            c = to_frac(d["c"], params)
            dl = to_frac(d.get("delta", 0), params)
            return Relay(b, c + dl, c - dl)
        if t == "hysteresis":
            c = to_frac(d["c"], params)
            return Relay(b, c, -c)
        return Relay(b, to_frac(d["c_on"], params), to_frac(d["c_off"], params))

    @property
    def two_position(self):
        return self.c_off <= -self.c_on

    def N(self, a):
        """Описывающая функция N(a) = q + j q' (mpc). При a < порога — 0."""
        a = mpf(a)
        con, coff, b = frac_to_mp(self.c_on), frac_to_mp(self.c_off), frac_to_mp(self.b)
        if a <= max(con, abs(coff)) or a <= 0:
            return mpc(0)
        q = 2 * b / (mp.pi * a) * (mp.sqrt(1 - con ** 2 / a ** 2) + mp.sqrt(1 - coff ** 2 / a ** 2))
        qp = -2 * b * (con - coff) / (mp.pi * a ** 2)
        return mpc(q, qp)

    def q_max(self):
        """Максимум q(a) для реле с зоной (c_on = c_off = c > 0): 2b/(πc) при a = c√2."""
        c = frac_to_mp(self.c_on)
        return 2 * frac_to_mp(self.b) / (mp.pi * c), c * mp.sqrt(2)


def describing(relay, a_list, dps=50):
    """N(a) в точках a_list: список {a, re, im} с погрешностями."""

    def core():
        return [{"a": frac_to_mp(to_frac(a)), "N": relay.N(frac_to_mp(to_frac(a)))} for a in a_list]

    r, d = twice(core, dps)
    out = []
    for item, dd in zip(r, d):
        out.append({"a": item["a"], "re": item["N"].real, "im": item["N"].imag,
                    "err": floor_err(abs(item["N"]), dd["N"], dps)})
    return out


def deadzone_amplitudes(q, b, c):
    """Амплитуды a, при которых q(a) = 4b/(πa)√(1 − c²/a²) равно q (две или ни одной).

    x = c/a: x²(1 − x²) = κ², κ = qπc/(4b); x² = (1 ± √(1 − 4κ²))/2.
    Возвращает (большая, меньшая) или None.
    """
    b, c = frac_to_mp(b), frac_to_mp(c)
    k = q * mp.pi * c / (4 * b)
    disc = 1 - 4 * k * k
    if disc < 0:
        return None
    x2_small = (1 - mp.sqrt(disc)) / 2
    x2_big = (1 + mp.sqrt(disc)) / 2
    return c / mp.sqrt(x2_small), c / mp.sqrt(x2_big)


# -------------------------------------------- гармоническая линеаризация

def _hb(L, relay, wmin, wmax, amax, grid):
    """Решения 1 + N(a) L(jω) = 0: сетка-затравки и метод Ньютона (2 уравнения)."""
    def F(a, w):
        return 1 + relay.N(a) * L.value(mpc(0, w))

    a_lo = max(frac_to_mp(relay.c_on), abs(frac_to_mp(relay.c_off)), mpf(10) ** -6) * (1 + mpf(10) ** -6)
    A = [a_lo * (amax / a_lo) ** (mpf(i) / grid) for i in range(grid + 1)]
    Wg = [wmin * (wmax / wmin) ** (mpf(i) / grid) for i in range(grid + 1)]
    val = [[abs(F(a, w)) for w in Wg] for a in A]
    seeds = []
    for i in range(1, grid):
        for j in range(1, grid):
            v = val[i][j]
            if all(v <= val[i + di][j + dj] for di in (-1, 0, 1) for dj in (-1, 0, 1)):
                seeds.append((A[i], Wg[j]))
    sols = []
    for a0, w0 in seeds:
        try:
            a, w = mp.findroot(lambda a, w: [F(a, w).real, F(a, w).imag], (a0, w0))
        except (ValueError, ZeroDivisionError):
            continue
        a, w = mpf(a.real) if isinstance(a, mpc) else a, mpf(w.real) if isinstance(w, mpc) else w
        if a <= a_lo or w <= 0 or abs(F(a, w)) > mpf(10) ** (-mp.dps // 2):
            continue
        if not any(abs(a - s[0]) < mpf(10) ** (-mp.dps // 3) * a and abs(w - s[1]) < mpf(10) ** (-mp.dps // 3) * w
                   for s in sols):
            sols.append((a, w))
    sols.sort(key=lambda s: -s[0])
    return sols


def _cycle_stability(L, relay, a, w, rel):
    """Устойчивость автоколебания: Δ_{n−1} гармонически линеаризованного
    характеристического многочлена D(p) + (q + q' p/ω) N(p) при a(1 ± rel).
    Устойчиво, если при a(1+rel) система устойчива, а при a(1−rel) — нет.
    Только для L = N/D без запаздывания."""
    from .freq import RationalDelay
    Lr = RationalDelay.of(L)
    if Lr.tau != 0:
        return None
    Nl, Dl = P.to_mp(Lr.num), P.to_mp(Lr.den)
    out = {}
    for tag, aa in (("plus", a * (1 + rel)), ("minus", a * (1 - rel))):
        Nv = relay.N(aa)
        q, qp = Nv.real, Nv.imag
        poly = P.add(Dl, P.mul([qp / w, q], Nl))
        rs = Rt._roots_core(poly)
        hur = _hurwitz_last_mp(poly)
        out[tag] = {"a": aa, "delta_n_1": hur, "max_re": max(d["z"].real for d in rs)}
    out["stable"] = out["plus"]["max_re"] < 0 and out["minus"]["max_re"] > 0
    return out


def _hurwitz_last_mp(p):
    p = [mpf(x) for x in p]
    if p[0] < 0:
        p = [-x for x in p]
    n = len(p) - 1
    m = n - 1
    if m < 1:
        return mpf(1)
    H = mp.zeros(m, m)
    for i in range(m):
        for j in range(m):
            k = 2 * j - i + 1
            if 0 <= k <= n:
                H[i, j] = p[k]
    return mp.det(H)


def harmonic_balance(L, relay, wmin="0.01", wmax="100", amax=None, grid=60, rel="0.01", dps=50):
    """Автоколебания по ГЛ: список {a, omega, stable, ...} с погрешностями.

    L — линейная часть (QuasiRational или RationalDelay), relay — Relay.
    Поиск: сетка затравок по (lg a, lg ω), уточнение методом Ньютона.
    """
    c = max(abs(relay.c_on), abs(relay.c_off), Fraction(1, 10))
    amax = to_frac(amax) if amax is not None else 100 * c

    def core():
        sols = _hb(L, relay, frac_to_mp(to_frac(wmin)), frac_to_mp(to_frac(wmax)),
                   frac_to_mp(amax), grid)
        out = []
        for a, w in sols:
            st = _cycle_stability(L, relay, a, w, frac_to_mp(to_frac(rel)))
            out.append({"a": a, "omega": w, "stability": st})
        return out

    r, d = twice(core, dps)
    if len(r) == len(d or []):
        for item, dd in zip(r, d):
            item["err_a"] = floor_err(item["a"], dd["a"], dps)
            item["err_omega"] = floor_err(item["omega"], dd["omega"], dps)
    return r


def harmonic_balance_real(L, relay, dps=50):
    """ГЛ для реле с зоной без гистерезиса (q' = 0) и L = N/D без запаздывания:
    ω — корни Im L(jω) = 0 (точный многочлен от ω²), q = −1/Re L(jω),
    a — из формулы q(a) в замкнутом виде (обе амплитуды)."""
    from .freq import RationalDelay
    Lr = RationalDelay.of(L)
    if relay.c_on != relay.c_off or Lr.tau != 0:
        raise ValueError("только реле без гистерезиса и без запаздывания")

    def core():
        pu = P.cross_im_u(Lr.num, Lr.den)
        out = []
        for d in Rt._roots_core(pu) if P.deg(pu) > 0 else []:
            u = d["z"]
            if u.imag != 0 or u.real <= 0:
                continue
            w = mp.sqrt(u.real)
            re = Lr.value(w).real
            if re >= 0:
                continue
            q = -1 / re
            if relay.c_on == 0:
                amps = (4 * frac_to_mp(relay.b) / (mp.pi * q),)
            else:
                amps = deadzone_amplitudes(q, relay.b, relay.c_on)
            if amps is None:
                out.append({"omega": w, "q": q, "a_big": None, "a_small": None})
            else:
                out.append({"omega": w, "q": q, "a_big": amps[0],
                            "a_small": amps[1] if len(amps) > 1 else None})
        return out

    r, d = twice(core, dps)
    for item, dd in zip(r, d or [None] * len(r)):
        for k in ("omega", "q", "a_big", "a_small"):
            if item.get(k) is not None and dd and dd.get(k) is not None:
                item["err_" + k] = floor_err(item[k], dd[k], dps)
    return r


# ---------------------------------------------- точная линейная часть

class Channel:
    """Линейная часть num/den (правильная дробь) со входом-ступенями.

    Состояние z = (ξ, ξ', ..., ξ^(n)) системы P(D)ξ = u, u = const
    между скачками; z' = A z, A — сопровождающая матрица s·P(s). Скачок
    входа Δu меняет только ξ^(n) на Δu. Выход y = sum q_k ξ^(k).
    Хранится β = V⁻¹ z (координаты Жордана); e^{Jh} — блоки
    e^{λh} h^k/k!.
    """

    def __init__(self, num, den, source, delay=Fraction(0), sign=1):
        den = P.frac(den)
        num = P.frac(num)
        if P.deg(num) > P.deg(den):
            raise ValueError("несобственная линейная часть")
        lead = den[0]
        Pm = [c / lead for c in den]
        Qm = [c / lead for c in num]
        n = len(Pm) - 1
        self.n = n
        self.source = source
        self.delay = Fraction(delay)
        self.sign = sign
        S = P.mul(Pm, [Fraction(1), Fraction(0)])
        N = n + 1
        rs = Rt._roots_core(S)
        cols = []
        blocks = []
        for d in rs:
            lam, m = d["z"], d["mult"]
            start = len(cols)
            for k in range(m):
                cols.append([mp.binomial(i, k) * lam ** (i - k) if i >= k else mpc(0)
                             for i in range(N)])
            blocks.append((lam, start, m))
        V = mp.matrix(N, N)
        for j, col in enumerate(cols):
            for i in range(N):
                V[i, j] = col[i]
        self.V = V
        self.Vinv = mp.inverse(V)
        self.blocks = blocks
        qa = list(reversed(Qm))
        q = [(qa[k] if k < len(qa) else Fraction(0)) for k in range(N)]
        self.alpha = [sum(frac_to_mp(q[i]) * V[i, j] for i in range(N)) for j in range(N)]
        self.beta = [mpc(0)] * N
        self.t0 = mpf(0)
        self.u = mpf(0)
        self.N = N
        self._gam()
        self.lams = [b[0] for b in blocks]

    def _gam(self):
        self.gamma = []
        for lam, s, m in self.blocks:
            g = []
            for k in range(m):
                g.append(sum(self.alpha[s + a] * self.beta[s + a + k] for a in range(m - k)))
            self.gamma.append(g)

    def y(self, t, order=0):
        h = t - self.t0
        tot = mpc(0)
        for (lam, s, m), g in zip(self.blocks, self.gamma):
            # sum_k g_k h^k/k!  и производные
            cc = [g[k] / mp.factorial(k) for k in range(m)]
            for _ in range(order):
                cc = [lam * cc[k] + ((k + 1) * cc[k + 1] if k + 1 < m else 0) for k in range(m)]
            pv = mpc(0)
            for k in range(m - 1, -1, -1):
                pv = pv * h + cc[k]
            tot += mp.exp(lam * h) * pv
        return self.sign * tot.real

    def expsum(self):
        """Выход канала на текущем сегменте как экспоненциальная сумма
        (для строгого поиска нулей, модуль expsum)."""
        terms = []
        for (lam, s, m), g in zip(self.blocks, self.gamma):
            terms.append((lam, [self.sign * g[k] / mp.factorial(k) for k in range(m)], self.t0))
        return ExpSum(terms)

    def advance(self, t):
        h = t - self.t0
        if h == 0:
            return
        nb = [mpc(0)] * self.N
        for lam, s, m in self.blocks:
            e = mp.exp(lam * h)
            for a in range(m):
                acc = mpc(0)
                for k in range(m - a):
                    acc += h ** k / mp.factorial(k) * self.beta[s + a + k]
                nb[s + a] = e * acc
        self.beta = nb
        self.t0 = t
        self._gam()

    def jump(self, du):
        if du == 0:
            return
        col = self.N - 1
        self.beta = [self.beta[i] + du * self.Vinv[i, col] for i in range(self.N)]
        self.u += du
        self._gam()


def _sim(chans_x, chans_y, relay, f_jumps, t_end, s0, window, sample):
    """Ядро моделирования. Возвращает словарь результатов."""
    con, coff, b = frac_to_mp(relay.c_on), frac_to_mp(relay.c_off), frac_to_mp(relay.b)
    allch = chans_x + chans_y
    lam_all = [l for ch in allch for l in ch.lams if l != 0]
    fast = max([abs(l) for l in lam_all] + [mpf("0.1")])
    im = max([abs(l.imag) for l in lam_all] + [mpf(0)])
    hstep = mpf(1) / (4 * fast)
    if im > 0:
        hstep = min(hstep, mp.pi / im / 8)
    t_end = mpf(t_end)
    # очередь прихода скачков: (время, номер, канал, Δu)
    queue = []
    cnt = [0]

    def push(t, ch, du):
        cnt[0] += 1
        heapq.heappush(queue, (t, cnt[0], ch, du))

    for tj, du in f_jumps:
        for ch in allch:
            if ch.source == "f":
                push(mpf(tj) + frac_to_mp(ch.delay), ch, mpf(du))

    def x(t, order=0):
        return sum(ch.y(t, order) for ch in chans_x)

    def yv(t, order=0):
        return sum(ch.y(t, order) for ch in chans_y)

    state = [0]
    switches = []
    maxima = []
    seg_log = []  # (t0, [beta по каналам y])

    def emit_v(t, new):
        dv = b * (new - state[0])
        state[0] = new
        switches.append((t, new))
        for ch in allch:
            if ch.source == "v":
                ta = t + frac_to_mp(ch.delay)
                if ta == t:
                    ch.jump(dv)
                else:
                    push(ta, ch, dv)

    def target_state(xv):
        """Состояние реле, которое соответствует входу xv из текущего."""
        s = state[0]
        if s == 0:
            if xv > con:
                return 1
            if xv < -con:
                return -1
            return 0
        if s == 1:
            if xv < coff:
                if relay.two_position:
                    return -1
                return -1 if xv < -con else 0
            return 1
        if xv > -coff:
            if relay.two_position:
                return 1
            return 1 if xv > con else 0
        return -1

    def event_state(dirn):
        """Новое состояние при пересечении порога в направлении dirn."""
        s = state[0]
        if s == 0:
            return dirn
        if relay.two_position:
            return -s
        return 0

    def levels():
        s = state[0]
        if s == 0:
            return [(con, 1), (-con, -1)]
        if s == 1:
            return [(coff, -1)]
        return [(-coff, 1)]

    t = mpf(0)

    def apply_arrivals(tt):
        while queue and queue[0][0] <= tt:
            ta, _, ch, du = heapq.heappop(queue)
            ch.advance(ta)
            ch.jump(du)

    for ch in allch:
        ch.advance(t)
    apply_arrivals(t)
    # начальное состояние реле
    x0 = x(t)
    if s0 is not None:
        if s0 != 0:
            emit_v(t, s0)
    else:
        ns = target_state(x0)
        if relay.two_position and ns == 0:
            ns = 1 if x0 >= 0 else -1
        if ns != 0:
            emit_v(t, ns)
    guard = 0
    last_dy = None
    while t < t_end:
        tn = min(queue[0][0], t_end) if queue else t_end
        # поиск первого переключения на (t, tn]: первый нуль x − порог,
        # где x переходит порог в направлении dirn; нули ищутся строго
        # (expsum.ZeroFinder), поэтому пара близких пересечений внутри шага
        # (касание порога) не теряется
        ev = None
        xs = ExpSum([])
        for ch in chans_x:
            xs = xs + ch.expsum()
        finders = [(lev, dirn, ZeroFinder(xs.plus_constant(-lev).scaled(dirn)))
                   for lev, dirn in levels()]
        d0 = mpf(10) ** (-(mp.dps // 2)) * (1 + abs(t))
        a = t
        fvals = [zf.f.eval(a) for _, _, zf in finders]
        hc = hstep
        while a < tn and ev is None:
            bb = min(a + hc, tn)
            if bb < tn:
                # граница ячейки — в точке, где знаки всех x − порог
                # доказаны (группа нулей в полосе шума не разрезается)
                for _, _, zf in finders:
                    bb, _e = zf.reliable_point(a, bb)
            quiet = True
            for i, (lev, dirn, zf) in enumerate(finders):
                fb = zf.f.eval(bb)
                info = {}
                zs = zf.cell(a, bb, fvals[i], fb, info)
                fvals[i] = fb
                if info.get("splits") or zs:
                    quiet = False
                for tc, dz in zs:
                    # переход снизу вверх; нуль у самого начала сегмента —
                    # это порог, на котором реле только что переключилось
                    if dz == 1 and tc - t > d0:
                        if ev is None or tc < ev[0]:
                            ev = (tc, lev, dirn)
                        break
            hc = hc * 2 if quiet else hstep
            if ev is None:
                a = bb
        t_seg_end = ev[0] if ev is not None else tn
        # максимумы выхода на (t, t_seg_end] в окне: нули y' сверху вниз
        if window is not None and t_seg_end > window[0] and t < window[1]:
            lo = max(t, window[0])
            hi = min(t_seg_end, window[1])
            du = yv(lo, 1)
            if last_dy is not None and last_dy > 0 and du < 0 and lo == t:
                maxima.append((lo, yv(lo)))
            ys = ExpSum([])
            for ch in chans_y:
                ys = ys + ch.expsum()
            zf = ZeroFinder(ys.deriv())
            for tm, dz in zf.scan(lo, hi, hstep, skip_left=True):
                if dz == -1:
                    maxima.append((tm, yv(tm)))
        last_dy = yv(t_seg_end, 1)
        for ch in allch:
            ch.advance(t_seg_end)
        t = t_seg_end
        x_before = x(t)
        if ev is not None:
            new = event_state(ev[2])
            emit_v(t, new)
        apply_arrivals(t)
        # мгновенное переключение — только если вход реле скачком изменился
        # (скачок f или прямой путь); иначе x(t) лежит на пороге, и проверка
        # по округлению дала бы ложный дребезг
        jump_tol = mpf(10) ** (-mp.dps // 2) * (1 + abs(x_before))
        for _ in range(4):
            xv = x(t)
            if abs(xv - x_before) <= jump_tol:
                break
            ns = target_state(xv)
            if ns == state[0]:
                break
            emit_v(t, ns)
            x_before = xv
        guard += 1
        if guard > 10 ** 6:
            raise RuntimeError("слишком много событий")
        seg_log.append((t, [list(ch.beta) for ch in chans_y]))
    res = {"switches": switches, "maxima": maxima, "t_end": t_end}
    pos = [(tm, ym) for tm, ym in maxima if ym > 0]
    if len(pos) >= 2:
        amp = sum(ym for _, ym in pos) / len(pos)
        per = (pos[-1][0] - pos[0][0]) / (len(pos) - 1)
        res.update({"amplitude": amp, "period": per, "omega": 2 * mp.pi / per,
                    "n_maxima": len(pos), "amp_min": min(y for _, y in pos),
                    "amp_max": max(y for _, y in pos)})
    if sample is not None:
        res["sample"] = sample_from_log(seg_log, chans_y, sample)
    return res


def sample_from_log(seg_log, chans_y, times):
    """y(t) по журналу сегментов (состояния каналов y в начале сегмента)."""
    out = []
    starts = [s[0] for s in seg_log]
    import bisect
    for tq in times:
        tq = mpf(tq)
        i = bisect.bisect_right(starts, tq) - 1
        if i < 0:
            out.append((tq, mpf(0)))
            continue
        t0, betas = seg_log[i]
        tot = mpf(0)
        for ch, bt in zip(chans_y, betas):
            sv_b, sv_t = ch.beta, ch.t0
            ch.beta, ch.t0 = bt, t0
            ch._gam()
            tot += ch.y(tq)
            ch.beta, ch.t0 = sv_b, sv_t
            ch._gam()
        out.append((tq, tot))
    return out


def build_channels(scheme, order="N"):
    """Каналы для входа реле x и выхода y.

    Порядок «N» (N → R → W): x = f − R(HW + G)·v, y = W R v.
    Порядок «R» (R → N → W): x = R f − R(HW + G)·v, y = W v.
    Запаздывания звеньев переходят в задержки каналов.
    """
    W, R, H, G = scheme.W, scheme.R, scheme.H, scheme.G
    cx, cy = [], []
    if order == "N":
        cx.append(Channel([1], [1], "f", 0, 1))
        cy.append(Channel(P.mul(W.num, R.num), P.mul(W.den, R.den), "v", W.tau + R.tau, 1))
    elif order == "R":
        cx.append(Channel(R.num, R.den, "f", R.tau, 1))
        cy.append(Channel(W.num, W.den, "v", W.tau, 1))
    else:
        raise ValueError("порядок блоков: 'N' или 'R'")
    # −R H W v
    if not H.is_zero():
        cx.append(Channel(P.prod([R.num, H.num, W.num]), P.prod([R.den, H.den, W.den]),
                          "v", R.tau + H.tau + W.tau, -1))
    if not G.is_zero():
        cx.append(Channel(P.mul(R.num, G.num), P.mul(R.den, G.den), "v", R.tau + G.tau, -1))
    return cx, cy


def relay_process(scheme, relay, f_jumps, t_end, order="N", s0=None, window=None,
                  sample=None, dps=30):
    """Процесс в системе с реле (и запаздыванием).

    f_jumps — скачки воздействия f: список (t, Δ). window — (t1, t2):
    в нём собираются максимумы y и считаются амплитуда (среднее
    положительных максимумов), период (средний интервал между ними), ω.
    Возвращает словарь с погрешностями (разность двух точностей).
    """
    fj = [(frac_to_mp(to_frac(t)), frac_to_mp(to_frac(d))) for t, d in f_jumps]

    def core():
        cx, cy = build_channels(scheme, order)
        w = None if window is None else (mpf(window[0]), mpf(window[1]))
        fjm = [(mpf(t), mpf(d)) for t, d in fj]
        return _sim(cx, cy, relay, fjm, t_end, s0, w, sample)

    r, d = twice(core, dps)
    for k in ("amplitude", "period", "omega"):
        if k in r and isinstance(d, dict) and d.get(k) is not None:
            r["err_" + k] = floor_err(r[k], d[k], dps)
    r["n_switches"] = len(r["switches"])
    return r
