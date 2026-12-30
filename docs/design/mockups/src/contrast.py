"""Контраст по WCAG 2.2 для пар цветов.
  - Токены 3.4 (tokens.json, темы light, dark, hc) — пары «цвет / фон», где они встречаются в компонентах;
  - макеты А, Б, В 3.3 (переменные CSS из шаблонов) — как было в 3.3.
Запуск: python docs/design/mockups/src/contrast.py [--tokens]   (таблицы Markdown в вывод; код 1 при провале)."""
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
TOKENS = HERE.parent.parent / 'tokens' / 'tokens.json'


def lum(h):
    h = h.lstrip('#'); r, g, b = (int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))
    f = lambda c: c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)


def cr(a, b):
    la, lb = sorted((lum(a), lum(b)), reverse=True); return (la + 0.05) / (lb + 0.05)


# ---------- токены 3.4 ----------
# (что, цвет, фон, порог): имена — ключи темы: color.X → 'X', plot.X → 'plot.X', curve.N → 'curve.N'
TOKEN_PAIRS = [
    ('Линия выбранной вкладки', 'tab-indicator', 'surface', 3),
    ('Линия выбранной вкладки на полосе', 'tab-indicator', 'surface-2', 3),
    ('Текст на области', 'text', 'surface', 4.5), ('Текст на фоне окна', 'text', 'bg', 4.5), ('Текст на заголовке области', 'text', 'surface-2', 4.5),
    ('Текст на строке текущей кривой', 'text', 'row-current', 4.5), ('Текст на выбранном (блок, пункт палитры)', 'text', 'accent-subtle', 4.5),
    ('Текст при наведении', 'text', 'surface-hover', 4.5), ('Текст при нажатии', 'text', 'surface-pressed', 4.5),
    ('Подписи на области', 'text-muted', 'surface', 4.5), ('Подписи на заголовке области', 'text-muted', 'surface-2', 4.5),
    ('Подписи на фоне окна', 'text-muted', 'bg', 4.5), ('Подписи на строке текущей кривой', 'text-muted', 'row-current', 4.5),
    ('Подписи при наведении', 'text-muted', 'surface-hover', 4.5),
    ('Текст на акценте', 'on-accent', 'accent', 4.5), ('Текст на акценте при наведении', 'on-accent', 'accent-hover', 4.5),
    ('Текст на акценте при нажатии', 'on-accent', 'accent-pressed', 4.5),
    ('Акцент как текст («i», акцентная кнопка с рамкой)', 'accent-text', 'surface', 4.5), ('Акцент как текст на выбранном', 'accent-text', 'accent-subtle', 4.5),
    ('Номер текущего шага «Задания»', 'accent-text', 'accent-subtle', 4.5),
    ('«устойчива»', 'positive', 'surface', 4.5), ('«неустойчива», ошибка поля', 'negative', 'surface', 4.5),
    ('«устойчива» на строке текущей кривой', 'positive', 'row-current', 4.5), ('«неустойчива» на строке текущей кривой', 'negative', 'row-current', 4.5),
    ('Текст уведомления-предупреждения', 'text', 'warning-subtle', 4.5), ('Подписи предупреждения', 'text-muted', 'warning-subtle', 4.5),
    ('Текст уведомления об ошибке', 'text', 'negative-subtle', 4.5), ('Подписи ошибки', 'text-muted', 'negative-subtle', 4.5),
    ('Знак на значке уведомления (ok)', 'surface', 'positive', 4.5), ('Знак на значке (предупреждение)', 'surface', 'warning', 4.5),
    ('Знак на значке (ошибка)', 'surface', 'negative', 4.5), ('Строка курсора (числа)', 'plot.cursor', 'surface', 4.5),
    ('Рамка полей и кнопок', 'border-control', 'surface', 3), ('Рамка поля палитры', 'border-control', 'surface-2', 3),
    ('Рамка кнопок на уведомлении-предупреждении', 'text-muted', 'warning-subtle', 3), ('Рамка кнопок на уведомлении об ошибке', 'text-muted', 'negative-subtle', 3),
    ('Включённый переключатель, выбранная вкладка', 'accent', 'surface', 3), ('Выключенный переключатель', 'border-control', 'surface', 3),
    ('Ползунок на включённом', 'surface', 'accent', 3), ('Ползунок на выключенном', 'surface', 'border-control', 3),
    ('Нажатый сегмент к соседнему', 'accent', 'surface', 3), ('Рамка фокуса на области', 'focus', 'surface', 3),
    ('Рамка фокуса на фоне окна', 'focus', 'bg', 3), ('Рамка фокуса на заголовке', 'focus', 'surface-2', 3),
    ('Рамка фокуса на выбранном (accent-subtle)', 'focus', 'accent-subtle', 3), ('Рамка фокуса на строке текущей кривой', 'focus', 'row-current', 3),
    ('Рамка фокуса к акценту (R-3.4-4)', 'focus', 'accent', 3), ('Рамка фокуса к акценту при наведении', 'focus', 'accent-hover', 3),
    ('Рамка фокуса к внутреннему кольцу', 'focus', 'focus-inner', 3), ('Внутреннее кольцо к акценту', 'focus-inner', 'accent', 3),
    ('Рамка ошибки поля', 'negative', 'surface', 3),
    ('Выбранный блок схемы, нажатая кнопка-переключатель: рамка к заливке', 'accent-text', 'accent-subtle', 3),
    ('Полоса текущей строки к её фону', 'accent-text', 'row-current', 3),
    ('Диаграмма: подписи', 'plot.text', 'plot.bg', 4.5), ('Диаграмма: оси', 'plot.axis', 'plot.bg', 3), ('Диаграмма: опорные линии', 'plot.unit', 'plot.bg', 3),
    ('Диаграмма: (−1; j0)', 'plot.crit', 'plot.bg', 3), ('Диаграмма: курсор и его подпись', 'plot.cursor', 'plot.bg', 4.5),
    ('Диаграмма: семейство по A и подписи', 'plot.family-line', 'plot.bg', 4.5),
    ('Образец семейства в таблице', 'plot.family-line', 'surface', 3),
    ('Кривые перебора', 'plot.quiet', 'plot.bg', 3),
    ('Диаграмма: отметки γ, Gm (с подписью)', 'plot.accent', 'plot.bg', 4.5),
] + [(f'Кривая {i}', f'curve.{i}', 'plot.bg', 3) for i in range(9)] + [(f'Образец кривой {i} в таблице (строка текущей)', f'curve.{i}', 'row-current', 3) for i in range(1)]
# Не проверяются (декоративные, 1.4.11 их не нормирует): рамка поля диаграммы (plot.frame), сетка (plot.grid*), разделители (border, border-subtle).
# В теме высокого контраста текстовые пары (порог 4,5) проверяются по 7 : 1 — так тема заявлена в 3.4, раздел 2.
HC_TEXT = 7.0


def token_themes():
    t = json.loads(TOKENS.read_text(encoding='utf-8'))
    out = {}
    for name, label in (('light', 'светлая'), ('dark', 'тёмная'), ('hc', 'высокий контраст')):
        th = t['theme'][name]
        v = {k: x['$value']['hex'] for k, x in th['color'].items() if not k.startswith('$')}
        v.update({f'plot.{k}': x['$value']['hex'] for k, x in th['plot'].items() if not k.startswith('$')})
        v.update({f'curve.{k}': x['$value']['hex'] for k, x in th['curve'].items() if not k.startswith('$')})
        out[label] = v
    return out


def check_tokens():
    bad = 0
    for th, v in token_themes().items():
        print(f'\n#### Токены 3.4, тема «{th}»\n')
        print('| Пара | Цвет / фон | Контраст | Порог | Итог |\n|---|---|---|---|---|')
        for what, a, b, need in TOKEN_PAIRS:
            if th == 'высокий контраст' and need == 4.5:
                need = HC_TEXT
            c = cr(v[a], v[b]); ok = c >= need; bad += not ok
            print(f'| {what} | `{a}` {v[a]} / `{b}` {v[b]} | {c:.2f} | {need:g} | {"да" if ok else "**нет**"} |')
    return bad


# ---------- макеты А, Б, В (3.3) ----------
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
PLOT = ['c0', 'c1', 'c2', 'c3', 'c4', 'plot-crit', 'plot-cursor', 'plot-accent', 'plot-axis', 'plot-text']
NAMES = {'classic': 'Инженерная классика', 'workspace': 'Современная рабочая среда', 'guided': 'Учебная пошаговая'}


def check_concepts():
    bad = 0
    for name in ['classic', 'workspace', 'guided']:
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
    return bad


if __name__ == '__main__':
    if hasattr(sys.stdout, 'reconfigure'):
        sys.stdout.reconfigure(encoding='utf-8')
    n = check_tokens() + (0 if '--tokens' in sys.argv else check_concepts())
    print('\nпровалов:', n)
    sys.exit(1 if n else 0)
