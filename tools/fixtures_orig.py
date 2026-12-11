r"""Таблицы Control.tab оригинала ТАУ-3 для набора вариантов 1.4 (пункт 5 задания 1.4).

СЕЙЧАС НЕ ЗАПУСКАТЬ: по указанию пользователя (11.12.2026) оригинал ТАУ-3 не запускается. Пункт отложен.
Нужен локальный оригинал (Control.exe и CONTROL.vrt из TAY_3, в репозиторий не кладутся) и драйвер tau.py
(скилл tau3). Без переменной окружения TAU4_ALLOW_ORIGINAL=1 сценарий ничего не делает.

python tools/fixtures_orig.py --orig ПАПКА --tau tau.py --out ПАПКА_TAB [--ids ID,ID] [--max N]
  --orig — локальная копия оригинала (Control.exe, base.vrt — исходный CONTROL.vrt); туда пишется CONTROL.vrt;
  --out  — куда копировать Control.tab по вариантам (<id>.tab), например local/fixtures/orig_tabs.
Для каждого варианта, совместимого с 1.1 (типы звеньев 1…12, N 1…7, воздействия 1…4, параметры до 8 знаков,
размыкание в h, нелинейность — только с порядком N), снимаются «Таблица частот», «Критерий Рауса»,
«Таблица корней» и «Поиск минимума». Все окна сразу переносятся на второй монитор (не основной). Потом:
python tools/fixtures_gen.py original ПАПКА_TAB --out fixtures/original
"""
import ctypes, json, os, subprocess, sys, threading, time

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..'))
PY = sys.executable
ENV = dict(os.environ, PYTHONIOENCODING='utf-8', PYTHONWARNINGS='ignore')
ORIG = OUT = TAU = ''
LOG = None


# ---------------------------------------------------------------- окна — только на втором мониторе
def mover(stop):
    """Поток: окна процессов Control.exe из папки --orig — на второй монитор (SetWindowPos без активации)."""
    import psutil, win32api, win32con, win32gui, win32process
    ctypes.windll.user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    wa = None
    for h, _, _ in win32api.EnumDisplayMonitors():
        i = win32api.GetMonitorInfo(h)
        if not i['Flags'] & 1:
            wa = i['Work']
    if wa is None:
        return
    while not stop.is_set():
        pids = {p.info['pid'] for p in psutil.process_iter(['pid', 'name', 'exe'])
                if (p.info['name'] or '').lower() == 'control.exe' and ORIG.lower() in (p.info['exe'] or '').lower()}
        def cb(hw, _):
            if win32gui.IsWindowVisible(hw) and win32process.GetWindowThreadProcessId(hw)[1] in pids:
                l, t, r, b = win32gui.GetWindowRect(hw)
                if not (wa[0] <= l < wa[2] and wa[1] <= t < wa[3]):
                    x = wa[0] + max(0, min(max(l, 0), wa[2] - wa[0] - (r - l)))
                    y = wa[1] + max(0, min(max(t, 0), wa[3] - wa[1] - (b - t)))
                    win32gui.SetWindowPos(hw, 0, x, y, 0, 0, win32con.SWP_NOSIZE | win32con.SWP_NOZORDER | win32con.SWP_NOACTIVATE)
        try:
            win32gui.EnumWindows(cb, None)
        except Exception:
            pass
        time.sleep(0.2)


# ---------------------------------------------------------------- сценарий
def tau(*args, timeout=60):
    r = subprocess.run([PY, '-W', 'ignore', TAU, *args], capture_output=True, text=True, encoding='utf-8', env=ENV,
                       timeout=timeout + 30)
    try:
        return json.loads(r.stdout)
    except Exception:
        return {'ok': False, 'raw': r.stdout[-500:], 'err': r.stderr[-500:]}


def log(*a):
    s = ' '.join(str(x) for x in a)
    print(s, flush=True)
    if LOG:
        LOG.write(s + '\n')
        LOG.flush()


def windows():
    r = tau('ls')
    return [w['cls'] for w in r.get('windows', [])]


def wait(cls, t=10):
    r = tau('wait', '--win', cls, '--timeout', str(t), timeout=t)
    return bool(r.get('ok'))


def vrt_line(name, typ, params, width):
    return ('*' + name + f'{typ:>2}' + ''.join(p.ljust(8) for p in params)).ljust(width)


def write_vrt(v):
    base = open(os.path.join(ORIG, 'base.vrt'), 'rb').read().decode('cp1251').splitlines()
    W = len(base[0])
    els = v['elements']
    dflt = {'H': (1, ['1']), 'G': (1, []), 'N': (1, []), 'f': (1, ['1']), 'g': (1, []), 'v': (1, []), 'z': (1, []),
            'R': (1, ['1']), 'W': (1, [])}
    L = []
    for k in 'HGNfgvzRW':
        e = els.get(k)
        typ, ps = (e['type'], e['params']) if e else dflt[k]
        L.append(vrt_line(k, typ, ps, W))
    open(os.path.join(ORIG, 'CONTROL.vrt'), 'wb').write(('\r\n'.join(L) + '\r\n').encode('cp1251'))


def compatible(v):
    for k, e in v['elements'].items():
        if k in 'WRHG' and e['type'] > 12:
            return False
        if k == 'N' and e['type'] > 7:
            return False
        if k in 'fgvz' and e['type'] > 4:
            return False
        if any(len(p) > 8 for p in e['params']):
            return False
    if any(len(t) > 8 for t in v.get('letters', {}).values()):
        return False
    for g in v.get('grid', {}).values():
        if any(len(t) > 8 for t in g):
            return False
    if v['openpt'] != 1:
        return False
    if 'N' in v['elements'] and v['elements']['N']['type'] != 1 and v['order'] != 'N':
        return False          # tau.py launch отвечает «Да» на смену порядка R и N
    return True


def letters_used(v):
    wrhg, allabs = set(), set()
    for k, e in v['elements'].items():
        for p in e['params']:
            if p in ('A', 'B'):
                allabs.add(p)
                if k in 'WRHG':
                    wrhg.add(p)
    return wrhg, allabs


def answer_msgs():
    for _ in range(3):
        if 'TMessageForm' in windows():
            r = tau('answer', 'OK')
            log('   сообщение:', r.get('shot', ''), r.get('pressed', ''))
        else:
            return


def fill_values(v, kind, used):
    """Окно «Значения»: одиночные значения (ЛАЧХ) или сетки от/до/шаг (Раус, годограф, поиск)."""
    L = v.get('letters', {})
    G = v.get('grid', {})
    vals = []
    for b in ('A', 'B'):
        if b not in used:
            continue
        if kind == 'single':
            vals.append(L.get(b, '0'))
        elif kind == 'god' and b == 'B':
            vals.append(G.get('B', [L.get('B', '0')])[0])
        else:
            g = G.get(b) or [L.get(b, '0'), L.get(b, '0'), '1']
            vals += g
    if kind == 'min':
        for b in ('C', 'D'):
            pass
    return tau('fill', '--win', 'TValForm', *vals, '--ok', 'OK')


def run_variant(v):
    write_vrt(v)
    tab = os.path.join(ORIG, 'Control.tab')
    if os.path.exists(tab):
        os.remove(tab)
    r = tau('launch', 'Control', '--dir', ORIG, '--prev', 'yes', timeout=60)
    if not r.get('ok'):
        log('  запуск не удался', r)
        return
    wrhg, allab = letters_used(v)
    done = []
    first = True

    def tofile(win):
        nonlocal first
        args = ['tofile', '--win', win] + ([] if first else ['append'])
        rr = tau(*args)
        if rr.get('ok'):
            first = False
            return True
        log('   tofile не удался', win, str(rr)[:300])
        return False

    # 1. таблица частот (окно ЛАЧХ)
    tau('menu', '--win', 'main', 'ЛАЧХ')
    time.sleep(0.5)
    if 'TValForm' in windows():
        fill_values(v, 'single', wrhg)
    if wait('TRazmForm', 5):
        tau('click', '--win', 'TRazmForm', '--ctl', 'OK')
        if wait('TGraForm', 10):
            time.sleep(2)
            answer_msgs()
            tau('menu', '--win', 'TGraForm', 'Таблица частот')
            time.sleep(1)
            if wait('TFrqForm', 15) and tofile('TFrqForm'):
                done.append('frqtab')
            answer_msgs()
            tau('menu', '--win', 'TFrqForm', 'Закрыть')
    answer_msgs()
    # 2. критерий Рауса
    tau('menu', '--win', 'main', 'Рауса')
    time.sleep(0.5)
    if 'TValForm' in windows():
        fill_values(v, 'grid', wrhg)
    if wait('TRthForm', 15):
        time.sleep(1)
        answer_msgs()
        if tofile('TRthForm'):
            done.append('routh')
    answer_msgs()
    # 3. корневой годограф → таблица корней
    tau('menu', '--win', 'main', 'Корневой годограф')
    time.sleep(0.5)
    if 'TValForm' in windows():
        fill_values(v, 'god', wrhg)
    if wait('Корневой', 15):
        time.sleep(2)
        answer_msgs()
        tau('menu', '--win', 'Корневой', 'Таблица корней')
        time.sleep(0.5)
        if 'TValForm' in windows():
            fill_values(v, 'single', wrhg)
        if wait('TTabRForm', 10) and tofile('TTabRForm'):
            done.append('roots')
        tau('menu', '--win', 'TTabRForm', 'Закрыть')
    answer_msgs()
    # 4. поиск минимума (буквы и сетка)
    if allab and v.get('grid'):
        tau('menu', '--win', 'main', 'Поиск')
        time.sleep(0.5)
        if 'TValForm' in windows():
            G = v['grid']
            vals = []
            for b in ('A', 'B'):
                if b in allab:
                    vals += G.get(b) or [v['letters'].get(b, '0')] * 2 + ['1']
            tau('fill', '--win', 'TValForm', *vals, '--ok', 'OK')
        if wait('TTimForm', 10):
            tr = v.get('treg', '0')
            if tr not in ('', '0'):
                tau('fill', '--win', 'TTimForm', tr)
            tau('click', '--win', 'TTimForm', '--ctl', 'OK')
            if wait('TMessageForm', 300):
                tau('answer', 'OK')
            if wait('TTbmnForm', 10) and tofile('TTbmnForm'):
                done.append('min')
    answer_msgs()
    tau('close')
    if os.path.exists(tab):
        os.makedirs(OUT, exist_ok=True)
        with open(tab, 'rb') as a, open(os.path.join(OUT, v['id'] + '.tab'), 'wb') as b:
            b.write(a.read())
    log('  готово:', ','.join(done))


def main():
    global ORIG, OUT, TAU, LOG
    import argparse
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--orig', required=True)
    ap.add_argument('--tau', default=os.environ.get('TAU_PY', ''))
    ap.add_argument('--out', required=True)
    ap.add_argument('--variants', default=os.path.join(ROOT, 'fixtures', 'variants.json'))
    ap.add_argument('--ids', default='')
    ap.add_argument('--max', type=int, default=999)
    a = ap.parse_args()
    if os.environ.get('TAU4_ALLOW_ORIGINAL') != '1':
        print('Оригинал ТАУ-3 сейчас не запускается (пункт 5 отложен). Нужна переменная TAU4_ALLOW_ORIGINAL=1.')
        return 2
    ORIG, OUT, TAU = os.path.abspath(a.orig), os.path.abspath(a.out), a.tau
    os.makedirs(OUT, exist_ok=True)
    LOG = open(os.path.join(OUT, 'fixtures_orig.log'), 'a', encoding='utf-8')
    vs = json.load(open(a.variants, encoding='utf-8'))['variants']
    ids = set(a.ids.split(',')) if a.ids else None
    stop = threading.Event()
    th = threading.Thread(target=mover, args=(stop,), daemon=True)
    th.start()
    try:
        n = 0
        for v in vs:
            if ids and v['id'] not in ids:
                continue
            if not compatible(v):
                continue
            if n >= a.max:
                break
            n += 1
            log(time.strftime('%H:%M:%S'), v['id'], v['title'])
            try:
                run_variant(v)
            except Exception as exc:
                log('  ошибка', repr(exc))
                tau('close')
    finally:
        stop.set()
    return 0


if __name__ == '__main__':
    sys.exit(main())
