"""Снимки макетов 3.3 headless-браузером (окна на экране не открываются).
chrome-headless-shell со своим временным профилем; размер окна = размер снимка.
Запуск: python docs/design/mockups/src/shots.py [концепция ...]"""
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
MOCK = HERE.parent
# chrome-headless-shell (из уже установленного Playwright): размер окна = точный размер области страницы.
# У chrome.exe --headless=new область страницы меньше --window-size (1258×542 при 1280×640), и макет считается не на том размере.
CHROME = str(next((Path.home() / 'AppData/Local/ms-playwright').glob('chromium_headless_shell-*/chrome-headless-shell-win64/chrome-headless-shell.exe')))
PROFILE = Path(tempfile.gettempdir()) / 'tau4-3.3-headless-profile'   # временный профиль вне репозитория

TABS = ['system', 'roots', 'routh', 'process', 'minimum', 'analysis']
# (имя файла, строка запроса, ширина, высота)
PLAN = {
    'classic': [
        ('freq-ru-1280x640', 'lang=ru', 1280, 640),
        ('freq-en-1280x640', 'lang=en', 1280, 640),
        ('freq-ru-1920x1080', 'lang=ru', 1920, 1080),
        ('freq-en-1920x1080', 'lang=en', 1920, 1080),
        ('focus-ru-1280x640', 'lang=ru&focus=%23tab-freq', 1280, 640),
    ] + [(f'frame-{t}-ru-1280x640', f'lang=ru&tab={t}', 1280, 640) for t in TABS],
    'workspace': [
        ('freq-ru-1280x640', 'lang=ru', 1280, 640),
        ('freq-en-1280x640', 'lang=en', 1280, 640),
        ('freq-ru-1280x640-open', 'lang=ru&rail=0', 1280, 640),
        ('freq-en-1280x640-dark', 'lang=en&theme=dark', 1280, 640),
        ('freq-ru-1280x640-dark', 'lang=ru&theme=dark', 1280, 640),
        ('freq-ru-1920x1080', 'lang=ru', 1920, 1080),
        ('freq-en-1920x1080-dark', 'lang=en&theme=dark', 1920, 1080),
        ('palette-ru-1280x640', 'lang=ru&palette=1', 1280, 640),
        ('focus-ru-1280x640', 'lang=ru&focus=%23tab-freq', 1280, 640),
    ] + [(f'frame-{t}-ru-1280x640', f'lang=ru&tab={t}', 1280, 640) for t in TABS],
    'guided': [
        ('freq-ru-1280x640', 'lang=ru', 1280, 640),
        ('freq-en-1280x640', 'lang=en', 1280, 640),
        ('freq-ru-1920x1080', 'lang=ru', 1920, 1080),
        ('freq-en-1920x1080', 'lang=en', 1920, 1080),
        ('freq-ru-1280x640-nohints', 'lang=ru&hints=0', 1280, 640),
        ('focus-ru-1280x640', 'lang=ru&focus=%23tab-freq', 1280, 640),
    ] + [(f'frame-{t}-ru-1280x640', f'lang=ru&tab={t}', 1280, 640) for t in TABS],
    'final': [
        ('freq-ru-1280x640', 'lang=ru', 1280, 640),
        ('freq-en-1280x640', 'lang=en', 1280, 640),
        ('freq-ru-1280x640-dark', 'lang=ru&theme=dark', 1280, 640),
        ('freq-en-1280x640-dark', 'lang=en&theme=dark', 1280, 640),
        ('freq-ru-1920x1080', 'lang=ru', 1920, 1080),
        ('freq-en-1920x1080', 'lang=en', 1920, 1080),
        ('freq-ru-1920x1080-dark', 'lang=ru&theme=dark', 1920, 1080),
        ('freq-en-1920x1080-dark', 'lang=en&theme=dark', 1920, 1080),
        ('side-process-ru-1280x640', 'lang=ru&side=process', 1280, 640),
        ('side-process-ru-1920x1080', 'lang=ru&side=process', 1920, 1080),
        ('task-ru-1280x640', 'lang=ru&task=1', 1280, 640),
        ('task-ru-1920x1080', 'lang=ru&task=1', 1920, 1080),
        ('task-ru-1600x900', 'lang=ru&task=1', 1600, 900),
        ('stack-ru-1280x640', 'lang=ru&stack=1', 1280, 640),
        ('freq-ru-1100x640', 'lang=ru', 1100, 640),
        ('palette-ru-1280x640', 'lang=ru&palette=1', 1280, 640),
        ('focus-plot-ru-1280x640', 'lang=ru&focus=%23nyq', 1280, 640),
        ('focus-ru-1280x640', 'lang=ru&focus=%23tab-freq', 1280, 640),
    ] + [(f'frame-{t}-ru-1280x640', f'lang=ru&tab={t}', 1280, 640) for t in TABS],
}


def shoot(concept: str) -> None:
    page = MOCK / f'3.3-{concept}' / 'index.html'
    if not page.exists():
        print('нет макета', page)
        return
    for old in (MOCK / f'3.3-{concept}').glob('*.png'):
        old.unlink()
    for name, query, w, h in PLAN[concept]:
        out = MOCK / f'3.3-{concept}' / f'{name}.png'
        url = page.as_uri() + '?' + query
        cmd = [CHROME, '--disable-gpu', '--hide-scrollbars', '--no-first-run',
               '--no-default-browser-check', '--disable-extensions', f'--user-data-dir={PROFILE}',
               '--force-device-scale-factor=1', f'--window-size={w},{h}', '--virtual-time-budget=3000',
               f'--screenshot={out}', url]
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=120, cwd=tempfile.gettempdir())   # debug.log Chromium — во временную папку, не в репозиторий
        ok = out.exists()
        print(('ok  ' if ok else 'FAIL'), out.name, '' if ok else (r.stderr[-400:]))


if __name__ == '__main__':
    for c in (sys.argv[1:] or list(PLAN)):
        shoot(c)
