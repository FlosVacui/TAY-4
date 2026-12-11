"""Аудит по отрисованному экрану (R-3.3-13): контраст каждого текстового узла и мишени < 24 px.
Запуск: python docs/design/mockups/src/audit.py   (headless, окна не открываются)."""
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
MOCK = HERE.parent
CHROME = str(next((Path.home() / 'AppData/Local/ms-playwright').glob('chromium_headless_shell-*/chrome-headless-shell-win64/chrome-headless-shell.exe')))
PROFILE = Path(tempfile.gettempdir()) / 'tau4-3.3-headless-profile'
SCREENS = [('lang=ru', 1280, 640), ('lang=en', 1280, 640), ('lang=ru&theme=dark', 1280, 640), ('lang=ru', 1920, 1080),
           ('lang=en&theme=dark', 1920, 1080), ('lang=ru&tab=process', 1280, 640), ('lang=ru&tab=roots', 1280, 640),
           ('lang=ru&task=1', 1280, 640), ('lang=ru&task=1', 1600, 640), ('lang=ru&task=1', 1699, 640), ('lang=ru&task=1', 1700, 640),
           ('lang=ru&task=1', 1920, 1080), ('lang=ru&task=1', 1600, 900), ('lang=ru', 1600, 900), ('lang=ru&side=process', 1280, 640), ('lang=ru&side=process', 1920, 1080), ('lang=ru', 1100, 640)]
FINAL_ONLY = ('task=1', 'side=process', '1100')


def run(concept, query, w, h):
    url = (MOCK / f'3.3-{concept}' / 'index.html').as_uri() + '?audit=1&' + query
    out = subprocess.run([CHROME, '--disable-gpu', '--hide-scrollbars', f'--user-data-dir={PROFILE}', f'--window-size={w},{h}',
                          '--virtual-time-budget=3000', '--dump-dom', url], capture_output=True, timeout=120,
                         cwd=tempfile.gettempdir()).stdout.decode('utf-8', 'replace')   # debug.log Chromium — во временную папку, не в репозиторий
    m = re.search(r'<pre id="audit" hidden="">(.*?)</pre>', out, re.S)
    return json.loads(m.group(1).replace('&amp;', '&').replace('&lt;', '<').replace('&gt;', '>')) if m else None


if __name__ == '__main__':
    if hasattr(sys.stdout, 'reconfigure'):
        sys.stdout.reconfigure(encoding='utf-8')
    for c in (sys.argv[1:] or ['classic', 'workspace', 'guided', 'final']):
        if not (MOCK / f'3.3-{c}' / 'index.html').exists():
            continue
        for q, w, h in SCREENS:
            if 'theme=dark' in q and c not in ('workspace', 'final'):
                continue
            if c != 'final' and (any(x in q for x in FINAL_ONLY[:2]) or w in (1100, 1600, 1699, 1700) or (w, h) == (1600, 900)):
                continue
            r = run(c, q, w, h)
            if r is None:
                print(c, q, w, h, 'нет результата'); continue
            print(f'{c:9} {q:22} {w}×{h}: текст {r["text"]}, ниже порога {len(r["textFail"])}; мишеней {r["targets"]}, меньше 24 px {len(r["small"])}; обрезанных полос {len(r.get("overflow", []))}')
            for x in r.get('overflow', [])[:6]: print('   обрезка:', x)
            print('   области:', r.get('layout'))
            for x in r['textFail'][:8]: print('   контраст:', x)
            for x in r['small'][:12]: print('   мишень:', x)
