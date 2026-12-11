"""Контраст по WCAG 2.2 для палитр трёх макетов 3.3 (переменные CSS берутся из шаблонов).
Запуск: python docs/design/mockups/src/contrast.py  (таблица Markdown в вывод)."""
import re
from pathlib import Path
HERE = Path(__file__).resolve().parent

def lum(h):
    h = h.lstrip('#'); r, g, b = (int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))
    f = lambda c: c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)

def cr(a, b):
    la, lb = sorted((lum(a), lum(b)), reverse=True); return (la + 0.05) / (lb + 0.05)

def vars_of(block):
    return dict(re.findall(r'--([\w-]+):\s*(#[0-9A-Fa-f]{6})', block))

def themes(name):
    s = (HERE / f'tpl_{name}.html').read_text(encoding='utf-8')
    root = vars_of(re.search(r':root \{(.*?)\}', s, re.S).group(1))
    out = {'светлая': root}
    m = re.search(r':root\[data-theme=dark\] \{(.*?)\}', s, re.S)
    if m:
        d = dict(root); d.update(vars_of(m.group(1))); out['тёмная'] = d
    return out

# (что проверяем, цвет, фон, порог)
CHECKS = {
    'classic': lambda v: [('текст на панели', v['text'], v['panel'], 4.5), ('вторичный текст на панели', v['muted'], v['panel'], 4.5),
                          ('вторичный текст на фоне окна', v['muted'], v['bg'], 4.5), ('белый на акценте (кнопка RU/EN)', '#FFFFFF', v['accent'], 4.5),
                          ('акцент на поле', v['accent'], v['field'], 4.5), ('рамка фокуса на панели', v['focus'], v['panel'], 3.0),
                          ('рамка поля ввода на поле (--line)', v['line'], v['field'], 3.0)],
    'workspace': lambda v: [('текст на карточке', v['text'], v['card'], 4.5), ('вторичный текст на карточке', v['muted'], v['card'], 4.5),
                            ('вторичный текст на card2', v['muted'], v['card2'], 4.5), ('акцент на accent-bg (выбранный вид)', v['accent'], v['accent-bg'], 4.5),
                            ('«устойчива» на ok-bg', v['ok'], v['ok-bg'], 4.5), ('«неустойчива» на bad-bg', v['bad'], v['bad-bg'], 4.5),
                            ('«около границы» на warn-bg', v['warn'], v['warn-bg'], 4.5), ('рамка фокуса на фоне', v['focus'], v['bg'], 3.0),
                            ('рамка полей и кнопок (--fline) на карточке', v['fline'], v['card'], 3.0), ('выключенный переключатель (--fline) на карточке', v['fline'], v['card'], 3.0)],
    'guided': lambda v: [('текст на карточке', v['text'], v['card'], 4.5), ('вторичный текст на карточке', v['muted'], v['card'], 4.5),
                         ('вторичный текст на card2', v['muted'], v['card2'], 4.5), ('белый на акценте (активная вкладка)', '#FFFFFF', v['accent'], 4.5),
                         ('текст на текущем шаге (cur-bg)', v['text'], v['cur-bg'], 4.5), ('номер текущего шага на cur-bg', v['cur-line'], v['cur-bg'], 4.5),
                         ('акцент на accent-bg', v['accent'], v['accent-bg'], 4.5), ('рамка фокуса на фоне', v['focus'], v['bg'], 3.0),
                         ('рамка полей и кнопок (--fline) на карточке', v['fline'], v['card'], 3.0), ('выключенный переключатель (--fline) на карточке', v['fline'], v['card'], 3.0)],
}
CHECKS['final'] = lambda v: [('текст на панели', v['text'], v['card'], 4.5), ('вторичный текст на панели', v['muted'], v['card'], 4.5),
                             ('вторичный текст на card2 (заголовки областей)', v['muted'], v['card2'], 4.5), ('текст на выбранной кнопке (акцент)', v['on-accent'], v['accent'], 4.5),
                             ('текст на строке текущей кривой', v['text'], v['row'], 4.5), ('«устойчива» на панели', v['ok'], v['card'], 4.5), ('«неустойчива» на панели', v['bad'], v['card'], 4.5),
                             ('рамка фокуса на панели', v['focus'], v['card'], 3.0), ('рамка полей и кнопок (--fline) на панели', v['fline'], v['card'], 3.0),
                             ('выключенный переключатель (--fline) на панели', v['fline'], v['card'], 3.0), ('включённый переключатель (акцент) на панели', v['accent'], v['card'], 3.0)]
PLOT = ['c0', 'c1', 'c2', 'c3', 'c4', 'plot-crit', 'plot-cursor', 'plot-accent', 'plot-axis', 'plot-text']
NAMES = {'classic': 'Инженерная классика', 'workspace': 'Современная рабочая среда', 'guided': 'Учебная пошаговая', 'final': 'Итоговая'}
bad = 0
for name in ['classic', 'workspace', 'guided', 'final']:
    for th, v in themes(name).items():
        print(f'\n#### {NAMES[name]}, тема {th}\n')
        print('| Пара | Цвет / фон | Контраст | Порог | Итог |\n|---|---|---|---|---|')
        for what, a, b, need in CHECKS[name](v):
            c = cr(a, b); ok = c >= need; bad += not ok
            print(f'| {what} | `{a}` / `{b}` | {c:.2f} | {need:g} | {"да" if ok else "**нет**"} |')
        for k in PLOT:
            need = 4.5 if k == 'plot-text' else 3.0
            c = cr(v[k], v['plot-bg']); ok = c >= need; bad += not ok
            print(f'| диаграмма: `--{k}` на поле | `{v[k]}` / `{v["plot-bg"]}` | {c:.2f} | {need:g} | {"да" if ok else "**нет**"} |')
print('\nпровалов:', bad)
