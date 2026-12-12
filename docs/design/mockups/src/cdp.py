"""Headless-браузер по протоколу DevTools (CDP) для снимков и аудита макетов 3.3–3.4.

Окна на экране не открываются: chrome-headless-shell (из уже установленного Playwright) окон не имеет.
Через CDP задаются точный размер страницы, эмуляция `forced-colors: active` (контрастные темы Windows)
и `prefers-color-scheme`, а результат аудита читается прямо из страницы (без --dump-dom).

Пример:
    with Browser() as b:
        png = b.shot(url, 1280, 640, forced=True)
        res = b.eval(url, 1280, 640, 'JSON.stringify(window.AUDIT)')
"""
import base64
import json
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

from websockets.sync.client import connect

CHROME = str(next((Path.home() / 'AppData/Local/ms-playwright').glob(
    'chromium_headless_shell-*/chrome-headless-shell-win64/chrome-headless-shell.exe')))


class Browser:
    def __init__(self):
        # Временный профиль вне репозитория; debug.log Chromium — тоже во временную папку (cwd).
        self.profile = Path(tempfile.mkdtemp(prefix='tau4-3.4-cdp-'))
        self.proc = subprocess.Popen(
            [CHROME, '--disable-gpu', '--hide-scrollbars', '--no-first-run', '--no-default-browser-check',
             '--disable-extensions', '--remote-debugging-port=0', f'--user-data-dir={self.profile}',
             '--force-device-scale-factor=1', 'about:blank'],
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=tempfile.gettempdir())
        port_file = self.profile / 'DevToolsActivePort'
        for _ in range(200):
            if port_file.exists() and len(port_file.read_text().splitlines()) >= 2:
                break
            time.sleep(0.05)
        port, path = port_file.read_text().splitlines()[:2]
        self.ws = connect(f'ws://127.0.0.1:{port}{path}', max_size=None, open_timeout=30)
        self.n = 0
        self._events = []

    def __enter__(self):
        return self

    def __exit__(self, *a):
        self.close()

    def close(self):
        try:
            self.ws.close()
        finally:
            self.proc.terminate()
            try:
                self.proc.wait(10)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait(10)
            # временный профиль удаляется вместе с браузером (R-3.4-11); файлы могут быть ещё заняты — пробуем несколько раз
            for _ in range(20):
                shutil.rmtree(self.profile, ignore_errors=True)
                if not self.profile.exists():
                    break
                time.sleep(0.25)

    def send(self, method, params=None, session=None, timeout=60):
        self.n += 1
        mid = self.n
        msg = {'id': mid, 'method': method, 'params': params or {}}
        if session:
            msg['sessionId'] = session
        self.ws.send(json.dumps(msg))
        end = time.time() + timeout
        while time.time() < end:
            r = json.loads(self.ws.recv(timeout=max(0.1, end - time.time())))
            if r.get('id') == mid:
                if 'error' in r:
                    raise RuntimeError(f'{method}: {r["error"]}')
                return r.get('result', {})
            self._events.append(r)
        raise TimeoutError(method)

    def wait_event(self, name, session, timeout=30):
        for r in self._events:
            if r.get('method') == name and r.get('sessionId') == session:
                self._events.remove(r)
                return r
        end = time.time() + timeout
        while time.time() < end:
            r = json.loads(self.ws.recv(timeout=max(0.1, end - time.time())))
            if r.get('method') == name and r.get('sessionId') == session:
                return r
        raise TimeoutError(name)

    def open(self, url, w, h, forced=False, scheme=None, settle=0.6):
        """Новая вкладка размером w×h, эмуляция режимов, загрузка страницы. Возвращает sessionId."""
        tid = self.send('Target.createTarget', {'url': 'about:blank', 'width': w, 'height': h})['targetId']
        s = self.send('Target.attachToTarget', {'targetId': tid, 'flatten': True})['sessionId']
        self.send('Page.enable', session=s)
        self.send('Emulation.setDeviceMetricsOverride', {'width': w, 'height': h, 'deviceScaleFactor': 1, 'mobile': False}, s)
        feats = [{'name': 'forced-colors', 'value': 'active' if forced else 'none'}]
        if scheme:
            feats.append({'name': 'prefers-color-scheme', 'value': scheme})
        self.send('Emulation.setEmulatedMedia', {'features': feats}, s)
        self._events.clear()
        self.send('Page.navigate', {'url': url}, s)
        self.wait_event('Page.loadEventFired', s)
        time.sleep(settle)          # ResizeObserver и перерисовка диаграмм
        self._tid = tid
        return s

    def close_tab(self):
        self.send('Target.closeTarget', {'targetId': self._tid})

    def evaluate(self, s, expr):
        r = self.send('Runtime.evaluate', {'expression': expr, 'returnByValue': True, 'awaitPromise': True}, s)
        if 'exceptionDetails' in r:
            raise RuntimeError(json.dumps(r['exceptionDetails'])[:800])
        return r['result'].get('value')

    def shot(self, url, w, h, out, forced=False, scheme=None, full=False):
        """Снимок страницы. full=True — вся высота страницы (витрина), иначе ровно w×h."""
        s = self.open(url, w, h, forced, scheme)
        if full:
            ch = self.send('Page.getLayoutMetrics', session=s)['cssContentSize']['height']
            self.send('Emulation.setDeviceMetricsOverride', {'width': w, 'height': int(ch), 'deviceScaleFactor': 1, 'mobile': False}, s)
            time.sleep(0.4)
        data = self.send('Page.captureScreenshot', {'format': 'png', 'captureBeyondViewport': False}, s)['data']
        Path(out).write_bytes(base64.b64decode(data))
        self.close_tab()

    def run(self, url, w, h, expr, forced=False, scheme=None):
        s = self.open(url, w, h, forced, scheme)
        v = self.evaluate(s, expr)
        self.close_tab()
        return v
