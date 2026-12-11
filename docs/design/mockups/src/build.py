"""Сборка макетов 3.3: общая часть core.js вставляется в шаблон каждой концепции.
Запуск: python docs/design/mockups/src/build.py"""
from pathlib import Path
HERE = Path(__file__).resolve().parent
OUT = HERE.parent
core = (HERE / 'core.js').read_text(encoding='utf-8')
for name in ['classic', 'workspace', 'guided', 'final']:
    tpl = HERE / f'tpl_{name}.html'
    if not tpl.exists():
        continue
    html = tpl.read_text(encoding='utf-8')
    assert '/*CORE*/' in html, name
    d = OUT / f'3.3-{name}'
    d.mkdir(parents=True, exist_ok=True)
    (d / 'index.html').write_text(html.replace('/*CORE*/', core), encoding='utf-8', newline='\n')
    print('built', d / 'index.html')
