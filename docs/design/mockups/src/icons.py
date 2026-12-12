"""Значки звеньев ТАУ-4 (3.4): своя графика, не из оригинала ТАУ-3.

Типы 1…21 (W, R, H, G): переходная характеристика звена в миниатюре — кривая посчитана здесь же
(scipy) по формуле типа из FR-SCH-009…015 с типовыми параметрами. Тип 12 — столбики коэффициентов
числителя и знаменателя, тип 21 — «f(p)» линиями. Позиции W, R, H, G, N — схема в миниатюре
с закрашенным блоком этой позиции. Все значки 32×24, цвет — currentColor (берут цвет текста темы).
Запуск: python docs/design/mockups/src/icons.py  → docs/design/mockups/3.4-system/icons/*.svg
"""
from pathlib import Path

import numpy as np
from scipy import signal

OUT = Path(__file__).resolve().parent.parent / '3.4-system' / 'icons'
W, H = 32, 24
X0, X1, YT, YB = 3.0, 30.0, 3.0, 21.0      # поле значка
T_PRE = 0.08                                 # доля ширины до скачка: скачок виден правее оси

NAMES = {
    1: 'Безынерционное K', 2: 'Реальный ПИД', 3: 'Апериодическое K/(Tp+1)', 4: 'Интегрирующее с запаздыванием и форсированием',
    5: 'Второго порядка с запаздыванием', 6: 'Интегрирующее с форсированием', 7: 'Интегрирующее с двумя форсированиями',
    8: 'Интегрирующее с колебательным и запаздыванием', 9: 'Колебательное с форсированиями и запаздыванием', 10: 'Инерционное единичное',
    11: 'Инерционно-дифференцирующее единичное', 12: 'Общий многочлен', 13: 'Двойное интегрирующее K/p²', 14: 'Инерционно-дифференцирующее Kp/(Tp+1)',
    15: 'Колебательное', 16: 'Консервативное K/(T²p²+1)', 17: 'Неминимально-фазовое K(1−Tp)/(1+Tp)', 18: 'Форсирующее K(T1p+1)/(T2p+1)',
    19: 'ПИД с фильтром', 20: 'Запаздывание K·e^(−τp)', 21: 'Формула',
}
P = np.polymul


def tf(num, den, tau=0.0, tend=10.0, unit=False):
    return {'num': num, 'den': den, 'tau': tau, 'tend': tend, 'unit': unit}


# Типовые параметры (порядок — как в FR-SCH-009…014)
TYPES = {
    1: tf([1.0], [1.0], tend=5),
    2: tf(np.polyadd(np.polyadd(P([0.5], [0.3, 1, 0]), [0.3 * 0.3, 0.3]), [1.0, 0, 0]), P([1, 0], [0.3, 1]), tend=5),   # K1 + K2/p + K3 p/(Tp+1), K1 = 0,5, K2 = 0,3, K3 = 1, T = 0,3
    3: tf([0.8], [1.0, 1.0], tend=5),
    4: tf(P([0.5], [0.5, 1]), P([1, 0], P([1, 1], [0.5, 1])), tau=0.6, tend=6),
    5: tf([1.0], P([1, 1], [0.5, 1]), tau=0.8, tend=7),
    6: tf(P([0.5], [1, 1]), [1, 0], tend=5),
    7: tf(P([0.3], P([1, 1], [0.8, 1])), P([1, 0], [3, 1]), tend=7),          # T = 3 > T1 + T2: малый скачок, вогнутый выход на наклон (у 6 — сразу прямая)
    8: tf([1.0], P(P([1, 0], [0.3, 1]), [0.25, 2 * 0.2 * 0.5, 1]), tau=0.5, tend=6),
    9: tf(P([1.0], P([0.3, 1], [0.2, 1])), P([0.5, 1], [0.36, 2 * 0.25 * 0.6, 1]), tau=0.5, tend=8),
    10: tf([1.0], [1.0, 1.0], tend=5, unit=True),
    11: tf([1.0, 0.0], [1.0, 1.0], tend=5, unit=True),
    13: tf([1.0], [1.0, 0, 0], tend=4),
    14: tf([0.6, 0.0], [0.5, 1.0], tend=4),
    15: tf([1.0], [0.25, 2 * 0.2 * 0.5, 1], tend=8),
    16: tf([1.0], [0.25, 0, 1], tend=8),
    17: tf(P([1.0], [-1, 1]), [1, 1], tend=6),
    18: tf(P([0.8], [1.2, 1]), [0.7, 1], tend=5),                             # спад к K (выше середины), а не к нулю, как у 11 и 14
    19: tf(np.polyadd(np.polyadd(P([0.5], P([2, 0], [0.1, 1])), P([0.5], [0.1, 1])), P([0.5 * 0.5 * 2, 0, 0], [1])), P([2, 0], [0.1, 1]), tend=5),
    20: tf([1.0], [1.0], tau=1.6, tend=5),
}


def step(spec):
    tend, tau = spec['tend'], spec['tau']
    t = np.linspace(0, tend, 600)
    num, den = np.atleast_1d(spec['num']).astype(float), np.atleast_1d(spec['den']).astype(float)
    sysm = signal.lti(num, den)
    tt, y = signal.step(sysm, T=t)
    # начальный скачок для непособственных по форме ПИД (num той же степени): signal.step даёт h(0+) сам
    y = np.where(tt >= tau, np.interp(tt - tau, tt, y), 0.0)
    return tt, y


def curve_path(tt, y, tend, ylo, yhi):
    span = X1 - X0
    xs = X0 + span * (T_PRE + (1 - T_PRE) * tt / tend)
    Y = lambda v: YB - (np.clip(v, ylo, yhi) - ylo) / (yhi - ylo) * (YB - YT)
    y0 = Y(0.0)
    pts = [(X0, y0), (xs[0], y0)] + list(zip(xs, Y(y)))
    return 'M' + 'L'.join(f'{a:.2f},{b:.2f}' for a, b in pts), y0


def svg(body, title):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}" fill="none" stroke="currentColor" '
            f'stroke-linecap="round" stroke-linejoin="round" role="img" aria-label="{title}"><title>{title}</title>{body}</svg>\n')


def type_icon(n):
    if n == 12:   # столбики коэффициентов: числитель над чертой, знаменатель под ней
        top = [4, 6, 3]
        bot = [3, 5, 7, 4]
        b = '<path stroke-width="1.5" d="M5,12H27"/>'
        b += ''.join(f'<path stroke-width="2.2" d="M{10 + 4 * i},10V{10 - h}"/>' for i, h in enumerate(top))
        b += ''.join(f'<path stroke-width="2.2" d="M{8 + 4 * i},14V{14 + h}"/>' for i, h in enumerate(bot))
        return svg(b, f'Тип 12. {NAMES[12]}')
    if n == 21:   # «f(p)» линиями
        b = ('<path stroke-width="1.6" d="M13,5.5C11.5,4.6 9.8,5.2 9.5,7.4L7.6,19.6C7.3,21.4 5.8,21.8 4.6,21"/><path stroke-width="1.4" d="M6.6,10.5H12"/>'
             '<path stroke-width="1.4" d="M17,5C14.6,8 14.6,17 17,20"/><path stroke-width="1.6" d="M19.6,9V21"/><circle stroke-width="1.5" cx="22" cy="11.6" r="2.6"/>'
             '<path stroke-width="1.4" d="M27,5C29.4,8 29.4,17 27,20"/>')
        return svg(b, f'Тип 21. {NAMES[21]}')
    spec = TYPES[n]
    tt, y = step(spec)
    hi = max(1.0, float(np.max(y[np.isfinite(y)]))) if n not in (2, 11, 14, 18, 19) else 1.15 * float(np.percentile(y, 60) if n != 11 else 1.0)
    if n in (2, 14, 19):
        hi = float(max(np.max(y[len(y) // 3:]), y[1])) * 1.02
    if n == 18:
        hi = float(y[1]) * 1.02
    if n == 11:
        hi = 1.05
    lo = min(0.0, float(np.min(y)))
    if n == 17:
        lo = -1.05
    if n == 16:
        hi = 2.05
    d, y0 = curve_path(tt, y, spec['tend'], lo, hi)
    b = f'<path stroke-width="0.9" d="M{X0},2.5V22M{X0},{y0:.2f}H30.5"/>'
    if spec['unit']:    # единичное звено: опорный уровень 1 пунктиром
        Y1 = YB - (1.0 - lo) / (hi - lo) * (YB - YT)
        b += f'<path stroke-width="0.8" stroke-dasharray="1.2 1.6" d="M{X0},{Y1:.2f}H30.5"/>'
    b += f'<path stroke-width="1.7" d="{d}"/>'
    return svg(b, f'Тип {n}. {NAMES[n]}')


# Позиции схемы: (буква, название) — миниатюра контура, блок позиции закрашен
ROLES = {'W': 'объект', 'R': 'регулятор', 'N': 'нелинейность', 'G': 'перекрёстная связь', 'H': 'обратная связь'}


def role_icon(r):
    # По FR-SCH-001: f → ⊖(H) → ⊖(G) → R → N → u → W → y. H с выхода y идёт на первый сумматор,
    # G с точки u (после N) — на второй и охватывает R и N (R-3.4-9).
    blk = {'R': (10, 4, 5, 5), 'N': (17, 4, 4, 5), 'W': (24, 4, 5, 5), 'G': (13, 12, 6, 4), 'H': (13, 18, 6, 4)}
    b = ('<path stroke-width="1" d="M0.5,6.5H1.5M4.5,6.5H6M9,6.5H10M15,6.5H17M21,6.5H24M29,6.5H31.5'
         'M22.5,6.5V14H19M13,14H7.5V8M30.5,6.5V20H19M13,20H3V8"/>')
    b += '<circle stroke-width="1" cx="3" cy="6.5" r="1.5"/><circle stroke-width="1" cx="7.5" cy="6.5" r="1.5"/>'
    b += '<circle cx="22.5" cy="6.5" r="0.8" fill="currentColor" stroke="none"/><circle cx="30.5" cy="6.5" r="0.8" fill="currentColor" stroke="none"/>'
    for k, (x, y, w, h) in blk.items():
        if k == r:
            b += f'<rect x="{x - 0.5}" y="{y - 0.5}" width="{w + 1}" height="{h + 1}" rx="1" fill="currentColor" stroke-width="1"/>'
        else:
            b += f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="0.8" stroke-width="1"/>'
    return svg(b, f'{r} — {ROLES[r]}')


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for f in OUT.glob('*.svg'):
        f.unlink()
    for n in range(1, 22):
        (OUT / f'type-{n:02d}.svg').write_text(type_icon(n), encoding='utf-8', newline='\n')
    for r in ROLES:
        (OUT / f'role-{r}.svg').write_text(role_icon(r), encoding='utf-8', newline='\n')
    print('значков:', len(list(OUT.glob('*.svg'))), OUT)


if __name__ == '__main__':
    main()
