"""Рисунки для отчёта в чёрно-белом стиле 3.4: SVG в миллиметрах (единица viewBox = 1 мм), кегли в pt.

Все величины стиля — из tokens.json (группы print и curve-style). Данные — UC-04, как в макетах 3.3
(R = 4,07396/(1,17p + 1), W = e^(−Ap)/((0,73p + 1)(0,37p + 1)), A = 0 … 0,702).
Это образец для этапа 6 (FR-OUT-008, FR-OUT-021), а не вывод программы.
Запуск: python docs/design/mockups/src/report_fig.py → docs/design/mockups/3.4-system/report-*.svg
"""
import json
import math
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / '3.4-system'
TOK = json.loads((HERE.parent.parent / 'tokens' / 'tokens.json').read_text(encoding='utf-8'))
PR = {k: v['$value'] for k, v in TOK['print'].items() if not k.startswith('$')}
CS = TOK['curve-style']
PT = 25.4 / 72                                     # 1 pt в мм
FONT = ', '.join(TOK['font']['family']['figure']['$value'])
K, T1, T2, T3 = 4.07396, 1.17, 0.73, 0.37
FAM = [0, 0.1755, 0.351, 0.5265, 0.702]
INK, GRID = PR['ink']['hex'], PR['grid-color']['hex']


def num(x, d):
    s = f'{abs(x):.{d}f}'.replace('.', ',')
    return ('−' + s) if x < 0 and float(s.replace(',', '.')) != 0 else s


def dash(i):
    d = CS[str(i)]['$extensions']['org.tay4']['print-dash-mm']
    return f' stroke-dasharray="{" ".join(f"{v:g}" for v in d)}"' if d else ''


def lw(i):
    return PR['line-current'] if i == 0 else PR['line-held']


def marker(i, x, y, size=None):
    kind = CS[str(i)]['$extensions']['org.tay4']['marker']
    r = (size or PR['marker']) / 2
    fill = INK if i == 0 else PR['paper']['hex']
    sw = PR['marker-line']
    P = lambda pts: 'M' + 'L'.join(f'{x + a * r:.3f},{y + b * r:.3f}' for a, b in pts) + 'Z'
    shapes = {
        'circle': f'<circle cx="{x:.3f}" cy="{y:.3f}" r="{r:.3f}"',
        'square': f'<path d="{P([(-0.85, -0.85), (0.85, -0.85), (0.85, 0.85), (-0.85, 0.85)])}"',
        'triangle': f'<path d="{P([(0, -1.1), (1, 0.75), (-1, 0.75)])}"',
        'triangle-down': f'<path d="{P([(0, 1.1), (1, -0.75), (-1, -0.75)])}"',
        'diamond': f'<path d="{P([(0, -1.2), (1.05, 0), (0, 1.2), (-1.05, 0)])}"',
        'bowtie': f'<path d="{P([(-1, -0.9), (1, 0.9), (1, -0.9), (-1, 0.9)])}"',
        'star': '<path d="' + P([(math.cos(-math.pi / 2 + k * math.pi / 5) * (0.5 if k % 2 else 1.25),
                                  math.sin(-math.pi / 2 + k * math.pi / 5) * (0.5 if k % 2 else 1.25)) for k in range(10)]) + '"',
    }
    if kind in ('cross', 'plus'):
        d = (f'M{x - r},{y - r}L{x + r},{y + r}M{x - r},{y + r}L{x + r},{y - r}' if kind == 'cross'
             else f'M{x - 1.1 * r},{y}H{x + 1.1 * r}M{x},{y - 1.1 * r}V{y + 1.1 * r}')
        return f'<path d="{d}" fill="none" stroke="{INK}" stroke-width="{sw * 1.3:.3f}"/>'
    return shapes[kind] + f' fill="{fill}" stroke="{INK}" stroke-width="{sw}"/>'


def text(x, y, s, pt, anchor='start', italic=False, extra=''):
    st = ' font-style="italic"' if italic else ''
    return f'<text x="{x:.3f}" y="{y:.3f}" font-size="{pt * PT:.3f}" text-anchor="{anchor}"{st}{extra}>{s}</text>'


def label(x, y, name, unit, pt, anchor='start', index=None):
    """Обозначение величины курсивом, индекс-слово прямым шрифтом ниже строки, единица прямым (ГОСТ 8.417, ГОСТ 2.105)."""
    body = f'<tspan font-style="italic">{name}</tspan>'
    if index:
        body += f'<tspan font-size="{PR["font-label"] * PT:.3f}" dy="{pt * PT * 0.3:.3f}">{index}</tspan>'   # 9 pt = 12 px на экране
        if unit:
            body += f'<tspan dy="{-pt * PT * 0.3:.3f}">'
            body += f', {unit}</tspan>'
    elif unit:
        body += f'<tspan>, {unit}</tspan>'
    return f'<text x="{x:.3f}" y="{y:.3f}" font-size="{pt * PT:.3f}" text-anchor="{anchor}">{body}</text>'


def track(i, pts, avoid, box):
    """Маркеры-метки вдоль кривой через print.marker-step мм длины дуги, вне окрестности отметок ω (R-3.4-5)."""
    step, out, acc, prev = PR['marker-step'], '', PR['marker-step'] * (0.35 + 0.07 * i), None
    for x, y in pts:
        if prev:
            acc += math.hypot(x - prev[0], y - prev[1])
        prev = (x, y)
        if acc < step or not (box[0] <= x <= box[1] and box[2] <= y <= box[3]):
            continue
        if any(math.hypot(x - ax, y - ay) < step / 3 for ax, ay in avoid):
            continue
        acc = 0
        out += marker(i, x, y, PR['marker-small'])
    return out


def free_spot(px, py, curves_pts):
    """Место для подписи у точки: 16 направлений на расстояниях 4…14 мм; берётся ближайшее, где до кривых ≥ 2,5 мм
    (иначе — самое свободное). Дальше 4 мм к подписи ведёт выноска."""
    best, bxy = (-1, 0), (px, py)
    for r in (4, 6, 8, 10, 12, 14):
        for k in range(16):
            a = k * math.pi / 8
            x, y = px + r * math.cos(a), py - r * math.sin(a)
            d = min(min(math.hypot(x - cx, y - cy) for cx, cy in pts) for pts in curves_pts)
            if d >= 2.5:
                return x, y
            if d > best[0]:
                best, bxy = (d, r), (x, y)
    return bxy


def doc(w, h, body, title):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}" '
            f'font-family=\'{FONT}\' fill="{INK}" role="img" aria-label="{title}"><title>{title}</title>'
            f'<rect width="{w}" height="{h}" fill="{PR["paper"]["hex"]}"/>{body}</svg>\n')


def Wj(w, tau):
    s = 1j * w
    return K * np.exp(-s * tau) / ((T1 * s + 1) * (T2 * s + 1) * (T3 * s + 1))


def legend(x, y, items):
    """Легенда: отрезок со стилем кривой, маркер, подпись. (x, y) — левый верх."""
    fs, row = PR['font-label'], PR['font-label'] * PT * 1.7
    wbox = 34
    b = f'<rect x="{x}" y="{y}" width="{wbox}" height="{row * len(items) + 2:.3f}" fill="{PR["paper"]["hex"]}" stroke="{INK}" stroke-width="{PR["line-frame"]}"/>'
    for k, (i, s) in enumerate(items):
        yy = y + 1 + row * (k + 0.5)
        b += f'<path d="M{x + 2},{yy:.3f}h10" fill="none" stroke="{INK}" stroke-width="{lw(i)}"{dash(i)}/>' + marker(i, x + 7, yy)
        b += text(x + 14, yy + fs * PT * 0.35, s, fs)
    return b


def nyquist():
    w, h = PR['figure-w'], PR['figure-h']
    m = dict(l=13, r=3, t=3, b=11)
    pw, ph = w - m['l'] - m['r'], h - m['t'] - m['b']
    ws = np.logspace(-2.5, 1.7, 1500)
    curves = [Wj(ws, A) for A in FAM]
    x0, x1, y0, y1 = -4.4, 4.4, -3.4, 0.9      # слева — место под легенду
    s = min(pw / (x1 - x0), ph / (y1 - y0))
    ex = (pw / s - (x1 - x0)) / 2; x0 -= ex; x1 += ex
    ey = (ph / s - (y1 - y0)) / 2; y0 -= ey; y1 += ey
    X = lambda v: m['l'] + (v - x0) * s
    Y = lambda v: m['t'] + (y1 - v) * s
    b = f'<defs><clipPath id="nq"><rect x="{m["l"]}" y="{m["t"]}" width="{pw}" height="{ph}"/></clipPath></defs>'
    g = ''
    for v in np.arange(math.ceil(x0 * 2) / 2, x1 + 1e-9, 0.5):
        if v < x0 + 0.01:
            continue
        g += f'<path d="M{X(v):.3f},{m["t"]}V{m["t"] + ph}"/>'
        b += text(X(v), m['t'] + ph + PR['font-tick'] * PT * 1.25, num(v, 1), PR['font-tick'], 'middle')
    for v in np.arange(math.ceil(y0 * 2) / 2, y1 + 1e-9, 0.5):
        g += f'<path d="M{m["l"]},{Y(v):.3f}H{m["l"] + pw}"/>'
        b += text(m['l'] - 1.2, Y(v) + PR['font-tick'] * PT * 0.35, num(v, 1), PR['font-tick'], 'end')
    b += f'<g fill="none" stroke="{GRID}" stroke-width="{PR["line-grid"]}">{g}</g>'
    c = f'<g clip-path="url(#nq)" fill="none" stroke="{INK}">'
    c += f'<path d="M{m["l"]},{Y(0):.3f}H{m["l"] + pw}M{X(0):.3f},{m["t"]}V{m["t"] + ph}" stroke-width="{PR["line-axis"]}"/>'
    c += f'<circle cx="{X(0):.3f}" cy="{Y(0):.3f}" r="{s:.3f}" stroke-width="{PR["line-unit"]}" stroke-dasharray="2 1"/>'
    marks = [UCW * k / 6 for k in range(1, 7)]
    box = (m['l'], m['l'] + pw, m['t'], m['t'] + ph)
    screen = []
    for i in reversed(range(len(FAM))):
        z = curves[i]
        pts = [(X(a), Y(bb)) for a, bb in zip(z.real, z.imag)]
        screen.append(pts)
        c += f'<path d="M' + 'L'.join(f'{x:.2f},{y:.2f}' for x, y in pts) + f'" stroke-width="{lw(i)}"{dash(i)}/>'
        mk = [(X(zz.real), Y(zz.imag)) for zz in (Wj(np.array([wm]), FAM[i])[0] for wm in marks)]
        c += track(i, pts, mk, box) + ''.join(marker(i, x, y) for x, y in mk)
    c += '</g>'
    b += c
    lx, ly = free_spot(X(-1), Y(0), screen)        # подпись «−1» — там, где нет кривых (R-3.4-6)
    lead = ''
    if math.hypot(lx - X(-1), ly - Y(0)) > 4.5:
        k = 1 - 2.2 / math.hypot(lx - X(-1), ly - Y(0))
        lead = f'<path d="M{X(-1):.3f},{Y(0):.3f}L{X(-1) + (lx - X(-1)) * k:.3f},{Y(0) + (ly - Y(0)) * k:.3f}" stroke="{INK}" stroke-width="{PR["line-grid"]}"/>'
    b += lead + f'<circle cx="{X(-1):.3f}" cy="{Y(0):.3f}" r="0.9" fill="{INK}"/>' + text(lx, ly + PR['font-label'] * PT * 0.35, '−1', PR['font-label'], 'middle')
    b += label(m['l'] + pw - 1.5, Y(0) - 1.5, 'Re', '', PR['font-axis'], 'end') + label(X(0) + 1.5, m['t'] + PR['font-axis'] * PT * 1.1, 'jIm', '', PR['font-axis'])
    b += f'<rect x="{m["l"]}" y="{m["t"]}" width="{pw}" height="{ph}" fill="none" stroke="{INK}" stroke-width="{PR["line-frame"]}"/>'
    b += legend(m['l'] + 2, m['t'] + 2, [(i, f'A = {num(A, 4).rstrip("0").rstrip(",") or "0"}') for i, A in enumerate(FAM)])
    return doc(w, h, b, 'Годограф Найквиста разомкнутой системы при A = 0 … 0,702 (образец рисунка для отчёта)')


UCW = 1.6713953


def bode():
    w, h = PR['figure-w'], PR['figure-h']
    m = dict(l=15, r=3, t=3, b=11)
    gap = 4
    pw = w - m['l'] - m['r']
    hh = h - m['t'] - m['b'] - gap
    h1, h2 = hh * 0.46, hh * 0.54
    lo, hi = -1, 1
    X = lambda om: m['l'] + (math.log10(om) - lo) / (hi - lo) * pw
    YL = lambda L: m['t'] + (20 - L) / 60 * h1
    y2 = m['t'] + h1 + gap
    YF = lambda f: y2 + (0 - f) / 360 * h2
    ws = np.logspace(lo, hi, 600)
    mag = 20 * np.log10(K / np.sqrt((1 + (ws * T1) ** 2) * (1 + (ws * T2) ** 2) * (1 + (ws * T3) ** 2)))
    b = f'<defs><clipPath id="b1"><rect x="{m["l"]}" y="{m["t"]}" width="{pw}" height="{h1:.3f}"/></clipPath><clipPath id="b2"><rect x="{m["l"]}" y="{y2:.3f}" width="{pw}" height="{h2:.3f}"/></clipPath></defs>'
    g = ''
    for d in range(lo, hi + 1):
        for k in (1, 2, 5):
            om = k * 10 ** d
            if math.log10(om) > hi + 1e-9:
                continue
            g += f'<path d="M{X(om):.3f},{m["t"]}V{m["t"] + h1:.3f}M{X(om):.3f},{y2:.3f}V{y2 + h2:.3f}"/>'
            b += text(X(om), y2 + h2 + PR['font-tick'] * PT * 1.25, num(om, 1 if om < 1 else 0), PR['font-tick'], 'middle')
    for L in range(-40, 21, 20):
        g += f'<path d="M{m["l"]},{YL(L):.3f}H{m["l"] + pw}"/>'
        b += text(m['l'] - 1.2, YL(L) + PR['font-tick'] * PT * 0.35, num(L, 0), PR['font-tick'], 'end')
    for f in range(-360, 1, 90):
        g += f'<path d="M{m["l"]},{YF(f):.3f}H{m["l"] + pw}"/>'
        b += text(m['l'] - 1.2, YF(f) + PR['font-tick'] * PT * 0.35, num(f, 0), PR['font-tick'], 'end')
    b += f'<g fill="none" stroke="{GRID}" stroke-width="{PR["line-grid"]}">{g}</g>'
    b += f'<g fill="none" stroke="{INK}" stroke-width="{PR["line-axis"]}"><path d="M{m["l"]},{YL(0):.3f}H{m["l"] + pw}M{m["l"]},{YF(-180):.3f}H{m["l"] + pw}"/></g>'
    c = f'<g clip-path="url(#b1)" fill="none" stroke="{INK}"><path d="M' + 'L'.join(f'{X(a):.2f},{YL(v):.2f}' for a, v in zip(ws, mag)) + f'" stroke-width="{lw(0)}"/></g>'
    c += f'<g clip-path="url(#b2)" fill="none" stroke="{INK}">'
    marks = [UCW * k / 6 for k in range(1, 7)]
    for i in reversed(range(len(FAM))):
        ph = -np.degrees(np.arctan(ws * T1) + np.arctan(ws * T2) + np.arctan(ws * T3) + ws * FAM[i])
        pts = [(X(a), YF(v)) for a, v in zip(ws, ph)]
        c += f'<path d="M' + 'L'.join(f'{x:.2f},{y:.2f}' for x, y in pts) + f'" stroke-width="{lw(i)}"{dash(i)}/>'
        mk = [(X(wm), YF(-math.degrees(math.atan(wm * T1) + math.atan(wm * T2) + math.atan(wm * T3) + wm * FAM[i]))) for wm in marks]
        c += track(i, pts, mk, (m['l'], m['l'] + pw, y2, y2 + h2)) + ''.join(marker(i, x, y) for x, y in mk)
    c += '</g>'
    b += c
    for yt, hgt in ((m['t'], h1), (y2, h2)):
        b += f'<rect x="{m["l"]}" y="{yt:.3f}" width="{pw}" height="{hgt:.3f}" fill="none" stroke="{INK}" stroke-width="{PR["line-frame"]}"/>'
    fa = PR['font-axis']
    b += label(m['l'] + pw - 1.5, m['t'] + fa * PT * 1.2, 'L', 'дБ', fa, 'end')
    b += label(m['l'] + pw - 1.5, y2 + fa * PT * 1.2, 'φ', '°', fa, 'end')
    b += label(m['l'] + pw, h - 1.2, 'ω', 'рад/с', fa, 'end')
    b += legend(m['l'] + 2, y2 + h2 - (PR['font-label'] * PT * 1.7 * 5 + 2) - 2, [(i, f'A = {num(A, 4).rstrip("0").rstrip(",") or "0"}') for i, A in enumerate(FAM)])
    return doc(w, h, b, 'ЛАЧХ и ЛФЧХ разомкнутой системы при A = 0 … 0,702 (образец рисунка для отчёта)')


def process():
    w, h = PR['figure-half-w'], PR['figure-half-h']
    m = dict(l=11, r=2.5, t=3, b=10)
    pw, ph = w - m['l'] - m['r'], h - m['t'] - m['b']
    a3, a2, a1, a0 = T1 * T2 * T3, T1 * T2 + T1 * T3 + T2 * T3, T1 + T2 + T3, 1 + K
    z = np.zeros(3); dt = 0.002; pts = [(0.0, 0.0)]
    f = lambda z: np.array([z[1], z[2], (K - a0 * z[0] - a1 * z[1] - a2 * z[2]) / a3])
    for k in range(1, 5001):
        k1 = f(z); k2 = f(z + dt / 2 * k1); k3 = f(z + dt / 2 * k2); k4 = f(z + dt * k3)
        z = z + dt / 6 * (k1 + 2 * k2 + 2 * k3 + k4)
        if k % 10 == 0:
            pts.append((k * dt, z[0]))
    X = lambda t: m['l'] + t / 10 * pw
    Y = lambda y: m['t'] + (1.3 - y) / 1.3 * ph
    yinf = K / (1 + K)
    g = ''
    b = ''
    for t in range(0, 11, 2):
        g += f'<path d="M{X(t):.3f},{m["t"]}V{m["t"] + ph}"/>'
        b += text(X(t), m['t'] + ph + PR['font-tick'] * PT * 1.25, num(t, 0), PR['font-tick'], 'middle')
    for v in np.arange(0, 1.31, 0.4):
        g += f'<path d="M{m["l"]},{Y(v):.3f}H{m["l"] + pw}"/>'
        b += text(m['l'] - 1.2, Y(v) + PR['font-tick'] * PT * 0.35, num(v, 1), PR['font-tick'], 'end')
    b = f'<g fill="none" stroke="{GRID}" stroke-width="{PR["line-grid"]}">{g}</g>' + b
    b += f'<g fill="none" stroke="{INK}" stroke-width="{PR["line-unit"]}" stroke-dasharray="2 1"><path d="M{m["l"]},{Y(yinf * 0.95):.3f}H{m["l"] + pw}M{m["l"]},{Y(yinf * 1.05):.3f}H{m["l"] + pw}"/></g>'
    b += f'<path d="M' + 'L'.join(f'{X(t):.2f},{Y(y):.2f}' for t, y in pts) + f'" fill="none" stroke="{INK}" stroke-width="{lw(0)}"/>'
    tr = 7.1383
    b += f'<path d="M{X(tr):.3f},{m["t"]}V{m["t"] + ph}" stroke="{INK}" stroke-width="{PR["line-held"]}" stroke-dasharray="0.6 1.2"/>'
    b += label(X(tr) + 1, m['t'] + PR['font-axis'] * PT * 1.2, 't', '', PR['font-axis'], index='р')
    b += f'<rect x="{m["l"]}" y="{m["t"]}" width="{pw}" height="{ph}" fill="none" stroke="{INK}" stroke-width="{PR["line-frame"]}"/>'
    b += label(m['l'] + pw, h - 1.2, 't', 'с', PR['font-axis'], 'end') + label(m['l'] + 1.5, m['t'] + PR['font-axis'] * PT * 1.1, 'y', '', PR['font-axis'])
    return doc(w, h, b, 'Процесс регулирования при A = 0 (образец рисунка для отчёта, половина ширины)')


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name, fn in (('report-nyquist', nyquist), ('report-bode', bode), ('report-process', process)):
        (OUT / f'{name}.svg').write_text(fn(), encoding='utf-8', newline='\n')
        print('записан', name + '.svg')


if __name__ == '__main__':
    main()
