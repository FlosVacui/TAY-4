"""Аудит по отрисованному экрану (WCAG 2.2 AA): контраст текста (1.4.3), нетекстовых элементов и рамки фокуса (1.4.11),
мишени не меньше 24 px (2.5.8), обрезка полос и размеры областей. Проверку делает auditScreen() из audit-screen.js (?audit=1); её же зовёт тест программы app/tests/e2e/audit.spec.ts,
этот скрипт открывает страницы headless-браузером (cdp.py; окна не открываются) в трёх темах и в режиме
forced-colors (контрастная тема Windows, светлая и тёмная палитра) и печатает сводку.

Запуск: python docs/design/mockups/src/audit.py [final] [system] [--md] [--selftest]
  --md        — сводная таблица Markdown для документа 3.4;
  --selftest  — самопроверка: на итоговой вносятся заведомые нарушения (бледный текст, opacity, текст на фигуре SVG,
                бледная рамка поля, бледная дорожка, бледная кривая, бледная рамка фокуса, мелкая мишень), каждое должно быть найдено.
Код возврата 1, если есть нарушения (контраст текста, кегль < 12 px, нетекстовые, фокус, мишени < 24, обрезка полос).
Текст — это текстовые узлы, значения полей ввода и content: у ::before/::after; фокус и мишени — и у ссылок."""
import json
import sys
from pathlib import Path

from cdp import Browser

HERE = Path(__file__).resolve().parent
MOCK = HERE.parent
FOLDER = {'system': '3.4-system'}

# Экраны итоговой концепции (как в 3.3) и витрина. Режим: '' | 'forced' | 'forced-dark'.
FINAL = [('lang=ru', 1280, 640), ('lang=en', 1280, 640), ('lang=ru', 1920, 1080), ('lang=ru&tab=process', 1280, 640),
         ('lang=ru&tab=roots', 1280, 640), ('lang=ru&task=1', 1280, 640), ('lang=ru&task=1', 1600, 640), ('lang=ru&task=1', 1699, 640),
         ('lang=ru&task=1', 1700, 640), ('lang=ru&task=1', 1920, 1080), ('lang=ru&task=1', 1600, 900), ('lang=ru', 1600, 900),
         ('lang=ru&side=process', 1280, 640), ('lang=ru&side=process', 1920, 1080), ('lang=ru', 1100, 640), ('lang=ru&palette=1', 1280, 640),
         ('lang=en&stack=1', 1280, 640)]
THEMES = [('светлая', '', ''), ('тёмная', '&theme=dark', ''), ('высокий контраст', '&theme=hc', ''),
          ('forced, светлая палитра', '', 'forced'), ('forced, тёмная палитра', '', 'forced-dark')]
SYSTEM = [('', 1280, 800)]


def run(b, concept, query, w, h, mode):
    page = MOCK / FOLDER.get(concept, f'3.3-{concept}') / 'index.html'
    url = page.as_uri() + '?audit=1&' + query
    s = b.open(url, w, h, forced=bool(mode), scheme='dark' if mode == 'forced-dark' else None, settle=0.8)
    if concept == 'system':      # витрина длиннее экрана: проверяем всю высоту
        ch = b.send('Page.getLayoutMetrics', session=s)['cssContentSize']['height']
        b.send('Emulation.setDeviceMetricsOverride', {'width': w, 'height': int(ch), 'deviceScaleFactor': 1, 'mobile': False}, s)
        b.evaluate(s, "document.getElementById('audit') && document.getElementById('audit').remove(); new Promise(r => setTimeout(() => { showAudit(); r(); }, 400))")
    txt = b.evaluate(s, "new Promise(r => { const f = () => { const e = document.getElementById('audit'); e ? r(e.textContent) : setTimeout(f, 50); }; f(); })")
    b.close_tab()
    return json.loads(txt)


# (что ломаем, CSS, JS после вставки CSS, ключ результата, который должен стать > 0)
MUTATIONS = [
    ('бледный текст подписей', '.kv .n{color:#C8CCD2!important}', '', 'textFail'),
    ('opacity строки курсора', '.cbar{opacity:.3}', '', 'textFail'),
    ('текст на тёмной фигуре SVG', '', "(()=>{const s=document.getElementById('nyq');const t=[...s.querySelectorAll('text')].find(x=>x.textContent==='Re');"
     "const b=t.getBBox();const r=document.createElementNS('http://www.w3.org/2000/svg','rect');r.setAttribute('x',b.x-3);r.setAttribute('y',b.y-3);"
     "r.setAttribute('width',b.width+6);r.setAttribute('height',b.height+6);r.setAttribute('fill','#3B424C');t.parentNode.insertBefore(r,t);})()", 'textFail'),
    ('бледная рамка полей', '.num,.fld input{border-color:#DADDE2!important}', '', 'nonTextFail'),
    ('бледная дорожка переключателя', '.sw2.off,[aria-checked=false]>.sw2{background:#E3E6EA!important}', '', 'nonTextFail'),
    ('бледная кривая', ':root{--curve-2:#D9EEE6!important}', 'redrawPlots()', 'nonTextFail'),
    ('бледная рамка фокуса', ':root{--color-focus:#DCE4F2!important}', '', 'focusFail'),
    ('мелкая кнопка «i»', '.info{width:18px!important;height:18px!important}', '', 'small'),
    # контрпримеры RV-3.4-1 (R-3.4-3) и мелкий кегль (R-3.4-1)
    ('бледные числа в полях', '.num,.fld input,input{color:#E6E8EB!important}', '', 'textFail'),
    ('знак «!» цветом фона', '.ferr::before{color:var(--color-negative)!important}', '', 'textFail', 'system'),
    ('ссылка без рамки фокуса', 'a:focus-visible{outline:none!important;box-shadow:none!important}', '', 'focusFail', 'system'),
    ('кегль 10 px у единиц', '.u{font-size:10px!important}', '', 'smallText'),
    ('схема без поправки кегля', '.scheme{--scheme-k:1!important}', '', 'smallText'),
]


def selftest(b):
    pages = {'final': ((MOCK / '3.3-final' / 'index.html').as_uri() + '?lang=ru', 640),
             'system': ((MOCK / '3.4-system' / 'index.html').as_uri() + '?theme=light', 800)}
    fails = 0
    for what, css, js, key, *where in MUTATIONS:
        page, h = pages[where[0] if where else 'final']
        s = b.open(page, 1280, h, settle=0.8)
        if where:      # витрина длиннее экрана
            ch = b.send('Page.getLayoutMetrics', session=s)['cssContentSize']['height']
            b.send('Emulation.setDeviceMetricsOverride', {'width': 1280, 'height': int(ch), 'deviceScaleFactor': 1, 'mobile': False}, s)
        expr = (f"(()=>{{const st=document.createElement('style');st.textContent={json.dumps(css)};document.head.appendChild(st);}})();"
                f"{js};new Promise(r=>setTimeout(()=>{{showAudit();r(document.getElementById('audit').textContent)}},300))")
        r = json.loads(b.evaluate(s, expr))
        b.close_tab()
        ok = len(r[key]) > 0
        fails += not ok
        print(f'{"найдено " if ok else "ПРОПУЩЕНО"} {what}: {key} = {len(r[key])}' + (f' (например: {r[key][0]})' if r[key] else ''))
    print('самопроверка:', 'пройдена' if not fails else f'пропущено {fails}')
    return 1 if fails else 0


def main():
    if hasattr(sys.stdout, 'reconfigure'):
        sys.stdout.reconfigure(encoding='utf-8')
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    md = '--md' in sys.argv
    if '--selftest' in sys.argv:
        with Browser() as b:
            return selftest(b)
    total = {}
    bad = 0
    with Browser() as b:
        for c in (args or ['final', 'system']):
            screens = FINAL if c == 'final' else SYSTEM
            for th, tq, mode in THEMES:
                agg = total.setdefault((c, th), dict(screens=0, text=0, textFail=0, smallText=0, nonText=0, nonTextFail=0, focus=0, focusFail=0,
                                                     targets=0, small=0, overflow=0, hidden=0, disabled=0))
                for q, w, h in screens:
                    r = run(b, c, (q + tq).lstrip('&'), w, h, mode)
                    agg['screens'] += 1
                    for k in ('text', 'nonText', 'focus', 'targets', 'hidden', 'disabled'):
                        agg[k] += r[k]
                    for k in ('textFail', 'smallText', 'nonTextFail', 'focusFail', 'small', 'overflow'):
                        agg[k] += len(r[k])
                    n = sum(len(r[k]) for k in ('textFail', 'smallText', 'nonTextFail', 'focusFail', 'small', 'overflow'))
                    bad += n
                    if not md or n:
                        print(f'{c:6} {th:24} {(q + tq).lstrip("&"):32} {w}×{h}: текст {r["text"]} ✗{len(r["textFail"])} <12px {len(r["smallText"])}; '
                              f'нетекст. {r["nonText"]} ✗{len(r["nonTextFail"])}; фокус {r["focus"]} ✗{len(r["focusFail"])}; '
                              f'мишени {r["targets"]} <24: {len(r["small"])}; обрезка {len(r["overflow"])}; forced={r["forced"]}')
                        for k in ('textFail', 'smallText', 'nonTextFail', 'focusFail', 'small', 'overflow'):
                            for x in r[k][:8]:
                                print(f'    {k}: {x}')
    if md:
        print('\n| Страница | Тема | Экранов | Текстов | ✗ контраст | Кегль < 12 px | Нетекстовых | ✗ | Фокус | ✗ | Мишеней | < 24 px | Обрезка |')
        print('|---|---|---|---|---|---|---|---|---|---|---|---|---|')
        for (c, th), a in total.items():
            print(f'| {"итоговая 3.3" if c == "final" else "витрина 3.4"} | {th} | {a["screens"]} | {a["text"]} | {a["textFail"]} | {a["smallText"]} | {a["nonText"]} | {a["nonTextFail"]} | '
                  f'{a["focus"]} | {a["focusFail"]} | {a["targets"]} | {a["small"]} | {a["overflow"]} |')
    print('\nнарушений:', bad)
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main())
