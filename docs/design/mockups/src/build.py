"""Сборка макетов: общая часть core.js, токены (tokens.css) и компоненты (components.css) вставляются в шаблон.
Запуск: python docs/design/mockups/src/build.py [имя ...]
По умолчанию собираются итоговая концепция (3.3-final) и витрина дизайн-системы (3.4-system).
Макеты А, Б, В (classic, workspace, guided) заморожены на 3.3: их собирают, только назвав явно.

Подстановки в шаблоне: /*CORE*/ — core.js вместе с audit-screen.js; /*TOKENS*/ — tokens.css; /*COMPONENTS*/ — components.css;
<!--ICONS--> — значки звеньев (папка 3.4-system/icons, их пишет icons.py); <!--REPORT:имя--> — рисунок для отчёта (report_fig.py).
В core.js стили кривых (DASH, MARK) берутся из tokens.json (curve-style.0…8)."""
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parent
TOKENS = HERE.parent.parent / 'tokens'
FOLDER = {'system': '3.4-system'}


def core_js():
    core = (HERE / 'core.js').read_text(encoding='utf-8')
    core = core.replace('/*AUDIT*/\n', (HERE / 'audit-screen.js').read_text(encoding='utf-8'))
    t = json.loads((TOKENS / 'tokens.json').read_text(encoding='utf-8'))
    cs = t['curve-style']
    n = sorted(int(k) for k in cs if not k.startswith('$'))
    dash = [' '.join(f'{d["value"]:g}' for d in cs[str(i)]['$value']['dashArray']) if isinstance(cs[str(i)]['$value'], dict) else '' for i in n]
    mark = [cs[str(i)]['$extensions']['org.tay4']['marker'] for i in n]
    core = re.sub(r'/\*DASH\*/\[[^\]]*\]', '/*DASH*/' + json.dumps(dash), core)
    core = re.sub(r'/\*MARK\*/\[[^\]]*\]', '/*MARK*/' + json.dumps(mark), core)
    return core


def icons_html():
    d = OUT / '3.4-system' / 'icons'
    if not d.exists():
        return ''
    parts = []
    for f in sorted(d.glob('*.svg')):
        svg = f.read_text(encoding='utf-8')
        svg = re.sub(r'<\?xml[^>]*>\s*', '', svg)
        parts.append(f'<template data-icon="{f.stem}">{svg}</template>')
    return '\n'.join(parts)


def build(name):
    tpl = HERE / f'tpl_{name}.html'
    if not tpl.exists():
        print('нет шаблона', tpl.name)
        return
    html = tpl.read_text(encoding='utf-8')
    assert '/*CORE*/' in html, name
    html = html.replace('/*CORE*/', core_js())
    html = html.replace('/*TOKENS*/', (TOKENS / 'tokens.css').read_text(encoding='utf-8'))
    html = html.replace('/*COMPONENTS*/', (HERE / 'components.css').read_text(encoding='utf-8'))
    html = html.replace('<!--ICONS-->', icons_html())
    for m in re.findall(r'<!--REPORT:([\w-]+)-->', html):
        f = OUT / '3.4-system' / f'{m}.svg'
        html = html.replace(f'<!--REPORT:{m}-->', re.sub(r'<\?xml[^>]*>\s*', '', f.read_text(encoding='utf-8')) if f.exists() else '')
    d = OUT / FOLDER.get(name, f'3.3-{name}')
    d.mkdir(parents=True, exist_ok=True)
    (d / 'index.html').write_text(html, encoding='utf-8', newline='\n')
    print('built', d / 'index.html')


if __name__ == '__main__':
    for nm in (sys.argv[1:] or ['final', 'system']):
        build(nm)
