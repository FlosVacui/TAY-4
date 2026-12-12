"""Снимки макетов headless-браузером (окна на экране не открываются).
chrome-headless-shell по протоколу DevTools (cdp.py): точный размер страницы, эмуляция контрастной темы
Windows (forced-colors: active) и prefers-color-scheme. Снимаются только страницы макетов.
Запуск: python docs/design/mockups/src/shots.py [имя ...] [--noto]   (по умолчанию — final и system)
  --noto  — снимок рисунков для отчёта выбранным шрифтом Noto Sans (3.4-system/report-noto.png, R-3.4-8).
            Шрифт берётся с машины (fonts.py: TAU4_FONT_DIRS или обход домашней папки), копируется во временную папку
            и после снимка удаляется; в репозиторий шрифт не попадает."""
import os
import re
import shutil
import sys
from pathlib import Path

from cdp import Browser

HERE = Path(__file__).resolve().parent
MOCK = HERE.parent
FOLDER = {'system': '3.4-system'}

TABS = ['system', 'roots', 'routh', 'process', 'minimum', 'analysis']
# (имя файла, строка запроса, ширина, высота, режим): режим — '' | 'forced' | 'forced-dark' | 'full' (вся страница)
PLAN = {
    'classic': [
        ('freq-ru-1280x640', 'lang=ru', 1280, 640, ''),
        ('freq-en-1280x640', 'lang=en', 1280, 640, ''),
        ('freq-ru-1920x1080', 'lang=ru', 1920, 1080, ''),
        ('freq-en-1920x1080', 'lang=en', 1920, 1080, ''),
        ('focus-ru-1280x640', 'lang=ru&focus=%23tab-freq', 1280, 640, ''),
    ] + [(f'frame-{t}-ru-1280x640', f'lang=ru&tab={t}', 1280, 640, '') for t in TABS],
    'workspace': [
        ('freq-ru-1280x640', 'lang=ru', 1280, 640, ''),
        ('freq-en-1280x640', 'lang=en', 1280, 640, ''),
        ('freq-ru-1280x640-open', 'lang=ru&rail=0', 1280, 640, ''),
        ('freq-en-1280x640-dark', 'lang=en&theme=dark', 1280, 640, ''),
        ('freq-ru-1280x640-dark', 'lang=ru&theme=dark', 1280, 640, ''),
        ('freq-ru-1920x1080', 'lang=ru', 1920, 1080, ''),
        ('freq-en-1920x1080-dark', 'lang=en&theme=dark', 1920, 1080, ''),
        ('palette-ru-1280x640', 'lang=ru&palette=1', 1280, 640, ''),
        ('focus-ru-1280x640', 'lang=ru&focus=%23tab-freq', 1280, 640, ''),
    ] + [(f'frame-{t}-ru-1280x640', f'lang=ru&tab={t}', 1280, 640, '') for t in TABS],
    'guided': [
        ('freq-ru-1280x640', 'lang=ru', 1280, 640, ''),
        ('freq-en-1280x640', 'lang=en', 1280, 640, ''),
        ('freq-ru-1920x1080', 'lang=ru', 1920, 1080, ''),
        ('freq-en-1920x1080', 'lang=en', 1920, 1080, ''),
        ('freq-ru-1280x640-nohints', 'lang=ru&hints=0', 1280, 640, ''),
        ('focus-ru-1280x640', 'lang=ru&focus=%23tab-freq', 1280, 640, ''),
    ] + [(f'frame-{t}-ru-1280x640', f'lang=ru&tab={t}', 1280, 640, '') for t in TABS],
    'final': [
        ('freq-ru-1280x640', 'lang=ru', 1280, 640, ''),
        ('freq-en-1280x640', 'lang=en', 1280, 640, ''),
        ('freq-ru-1280x640-dark', 'lang=ru&theme=dark', 1280, 640, ''),
        ('freq-en-1280x640-dark', 'lang=en&theme=dark', 1280, 640, ''),
        ('freq-ru-1280x640-hc', 'lang=ru&theme=hc', 1280, 640, ''),
        ('freq-ru-1280x640-forced', 'lang=ru', 1280, 640, 'forced'),
        ('freq-ru-1280x640-forced-dark', 'lang=ru', 1280, 640, 'forced-dark'),
        ('freq-ru-1920x1080', 'lang=ru', 1920, 1080, ''),
        ('freq-en-1920x1080', 'lang=en', 1920, 1080, ''),
        ('freq-ru-1920x1080-dark', 'lang=ru&theme=dark', 1920, 1080, ''),
        ('freq-en-1920x1080-dark', 'lang=en&theme=dark', 1920, 1080, ''),
        ('freq-en-1920x1080-hc', 'lang=en&theme=hc', 1920, 1080, ''),
        ('side-process-ru-1280x640', 'lang=ru&side=process', 1280, 640, ''),
        ('side-process-ru-1920x1080', 'lang=ru&side=process', 1920, 1080, ''),
        ('task-ru-1280x640', 'lang=ru&task=1', 1280, 640, ''),
        ('task-ru-1920x1080', 'lang=ru&task=1', 1920, 1080, ''),
        ('task-ru-1600x900', 'lang=ru&task=1', 1600, 900, ''),
        ('stack-ru-1280x640', 'lang=ru&stack=1', 1280, 640, ''),
        ('freq-ru-1100x640', 'lang=ru', 1100, 640, ''),
        ('palette-ru-1280x640', 'lang=ru&palette=1', 1280, 640, ''),
        ('palette-ru-1280x640-hc', 'lang=ru&palette=1&theme=hc', 1280, 640, ''),
        ('focus-plot-ru-1280x640', 'lang=ru&focus=%23nyq', 1280, 640, ''),
        ('focus-ru-1280x640', 'lang=ru&focus=%23tab-freq', 1280, 640, ''),
    ] + [(f'frame-{t}-ru-1280x640', f'lang=ru&tab={t}', 1280, 640, '') for t in TABS],
    'system': [
        ('system-light', 'theme=light', 1280, 800, 'full'),
        ('system-dark', 'theme=dark', 1280, 800, 'full'),
        ('system-hc', 'theme=hc', 1280, 800, 'full'),
        ('system-forced', 'theme=light', 1280, 800, 'full forced'),
        ('system-forced-dark', 'theme=light', 1280, 800, 'full forced-dark'),
    ],
}


def shoot(b, concept):
    d = MOCK / FOLDER.get(concept, f'3.3-{concept}')
    page = d / 'index.html'
    if not page.exists():
        print('нет макета', page)
        return
    for old in d.glob('*.png'):
        if old.name != 'report-noto.png':      # снимок шрифтом Noto снимается отдельно (--noto)
            old.unlink()
    for name, query, w, h, mode in PLAN[concept]:
        out = d / f'{name}.png'
        b.shot(page.as_uri() + '?' + query, w, h, out, forced='forced' in mode,
               scheme='dark' if 'forced-dark' in mode else None,
               full='full' in mode)
        print(('ok  ' if out.exists() else 'FAIL'), out.name)


def shoot_noto(b):
    from fonts import noto_for_shot
    tmp = noto_for_shot(search=not os.environ.get('TAU4_FONT_DIRS'))
    if not tmp:
        print('нет Noto Sans на машине: report-noto.png не снят')
        return
    try:
        faces = ''.join(f"@font-face{{font-family:'Noto Sans';src:url('{n}');font-style:{st};font-weight:{wt}}}"
                        for n, st, wt in (('NotoSans-Regular.ttf', 'normal', 400), ('NotoSans-Italic.ttf', 'italic', 400), ('NotoSans-Bold.ttf', 'normal', 700)))
        svgs = ''.join('<div style="background:#fff;margin:8px;display:inline-block">' + re.sub(r'<\?xml[^>]*>\s*', '', (MOCK / '3.4-system' / f'{n}.svg').read_text(encoding='utf-8')) + '</div>'
                       for n in ('report-nyquist', 'report-bode', 'report-process'))
        (tmp / 'noto.html').write_text(f'<!DOCTYPE html><html><head><meta charset="utf-8"><style>{faces}body{{margin:0;background:#ddd}}</style></head>'
                                       f'<body>{svgs}</body></html>', encoding='utf-8')
        out = MOCK / '3.4-system' / 'report-noto.png'
        b.shot((tmp / 'noto.html').as_uri(), 1300, 800, out, full=True)
        print(('ok  ' if out.exists() else 'FAIL'), out.name)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == '__main__':
    names = [a for a in sys.argv[1:] if not a.startswith('--')]
    with Browser() as br:
        for c in (names or ['final', 'system']):
            shoot(br, c)
        if '--noto' in sys.argv:
            shoot_noto(br)
