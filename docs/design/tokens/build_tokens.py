"""Сборка tokens.css из tokens.json (W3C Design Tokens Format Module 2025.10).

Запуск: python docs/design/tokens/build_tokens.py          — пишет tokens.css рядом
        python docs/design/tokens/build_tokens.py --check  — только проверки (код 1 при ошибке)

Проверки: у трёх тем одинаковый набор имён; у каждого цвета темы есть системный цвет
для forced-colors (расширение org.tay4.forced); ссылки {a.b.c} разрешаются.
Имена переменных CSS:
  theme.*.color.X → --color-X      theme.*.plot.X → --plot-X     theme.*.curve.N → --curve-N
  theme.*.shadow.X → --shadow-X    font.size.X → --font-size-X   font.family.X → --font-family-X
  space.N → --space-N  radius.X → --radius-X  size.X → --size-X  layout.X → --layout-X
  plot.X → --plot-X (числа без единиц: их читает core.js)  curve-style.N → --curve-dash-N, --curve-marker-N
  print.X → --print-X (мм и pt — единицами CSS)              typography.X → --typo-X (сокращённое свойство font)
"""
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
NS = 'org.tay4'
THEMES = ['light', 'dark', 'hc']


def load():
    return json.loads((HERE / 'tokens.json').read_text(encoding='utf-8'))


def walk(node, path=(), typ=None):
    """Листья-токены: (путь, токен, унаследованный $type)."""
    typ = node.get('$type', typ)
    if '$value' in node:
        yield path, node, typ
        return
    for k, v in node.items():
        if not k.startswith('$') and isinstance(v, dict):
            yield from walk(v, path + (k,), typ)


def index(t):
    return {'.'.join(p): (tok, typ) for p, tok, typ in walk(t)}


def resolve(v, idx, depth=0):
    if isinstance(v, str) and re.fullmatch(r'\{[^}]+\}', v):
        assert depth < 10, v
        tok, _ = idx[v[1:-1]]
        return resolve(tok['$value'], idx, depth + 1)
    return v


def css_color(v):
    a = v.get('alpha', 1)
    if a == 1:
        return v['hex'].upper()
    r, g, b = (round(c * 255) for c in v['components'])
    return f'rgb({r} {g} {b} / {a:g})'


def css_dim(v):
    return f'{v["value"]:g}{v["unit"]}'


def css_family(v):
    v = [v] if isinstance(v, str) else v
    generic = {'serif', 'sans-serif', 'monospace', 'system-ui', '-apple-system', 'cursive', 'fantasy'}
    return ', '.join(x if x in generic else f'"{x}"' for x in v)


def css_value(tok, typ, idx):
    v = resolve(tok['$value'], idx)
    unit = tok.get('$extensions', {}).get(NS, {}).get('unit')
    if typ == 'color':
        return css_color(v)
    if typ == 'dimension':
        return css_dim(v)
    if typ == 'duration':
        return f'{v["value"]:g}{v["unit"]}'
    if typ == 'fontFamily':
        return css_family(v)
    if typ == 'fontWeight':
        return str(v)
    if typ == 'number':
        return f'{v:g}{unit or ""}'
    if typ == 'cubicBezier':
        return 'cubic-bezier(' + ', '.join(f'{x:g}' for x in v) + ')'
    if typ == 'shadow':
        if v['color'].get('alpha', 1) == 0:
            return 'none'
        return ' '.join(css_dim(v[k]) for k in ('offsetX', 'offsetY', 'blur', 'spread')) + ' ' + css_color(v['color'])
    if typ == 'strokeStyle':
        return 'none' if v == 'solid' else ' '.join(f'{d["value"]:g}' for d in v['dashArray'])
    if typ == 'typography':
        f = {k: resolve(x, idx) for k, x in v.items()}
        return f'{f["fontWeight"]} {css_dim(f["fontSize"])}/{f["lineHeight"]:g} {css_family(f["fontFamily"])}'
    raise ValueError(f'тип {typ}')


def var_name(path):
    head, rest = path[0], path[1:]
    if head == 'theme':
        grp, rest = rest[1], rest[2:]
        return f'--{grp}-' + '-'.join(rest)
    if head == 'font':
        return ('--line-height-' if rest[0] == 'line-height' else f'--font-{rest[0]}-') + '-'.join(rest[1:])
    if head == 'typography':
        return '--typo-' + '-'.join(rest)
    if head == 'border-width':
        return '--border-' + '-'.join(rest)
    return f'--{head}-' + '-'.join(rest)


def theme_vars(t, name, idx, forced=False):
    out = []
    for p, tok, typ in walk(t['theme'][name], ('theme', name)):
        if forced:
            f = tok.get('$extensions', {}).get(NS, {}).get('forced')
            if f:
                out.append((var_name(p), f))
            elif typ == 'shadow':
                out.append((var_name(p), 'none'))
        else:
            out.append((var_name(p), css_value(tok, typ, idx)))
    return out


def common_vars(t, idx):
    out = []
    for p, tok, typ in walk({k: v for k, v in t.items() if k not in ('theme', 'curve-style')}):
        out.append((var_name(p), css_value(tok, typ, idx)))
    for p, tok, typ in walk(t['curve-style'], ('curve-style',)):
        n = p[-1]
        ext = tok['$extensions'][NS]
        out.append((f'--curve-dash-{n}', css_value(tok, typ, idx)))
        out.append((f'--curve-marker-{n}', ext['marker']))
        out.append((f'--print-dash-{n}', ' '.join(f'{x:g}' for x in ext['print-dash-mm']) or 'none'))
    return out


def block(sel, pairs, extra=''):
    body = ''.join(f'  {k}: {v};\n' for k, v in pairs)
    return f'{sel} {{\n{extra}{body}}}\n'


def check(t):
    errs = []
    keys = {n: [var_name(p) for p, _, _ in walk(t['theme'][n], ('theme', n))] for n in THEMES}
    for n in THEMES[1:]:
        if keys[n] != keys['light']:
            errs.append(f'тема {n}: набор имён отличается от light: {set(keys[n]) ^ set(keys["light"])}')
    for n in THEMES:
        for p, tok, typ in walk(t['theme'][n], ('theme', n)):
            if typ == 'color' and not tok.get('$extensions', {}).get(NS, {}).get('forced'):
                errs.append(f'{".".join(p)}: нет {NS}.forced')
    idx = index(t)
    for p, tok, typ in walk(t):
        try:
            css_value(tok, typ, idx)
        except Exception as e:      # noqa: BLE001 — собираем все ошибки
            errs.append(f'{".".join(p)}: {e}')
    return errs


def build(t):
    idx = index(t)
    light, dark, hc = (theme_vars(t, n, idx) for n in THEMES)
    forced = theme_vars(t, 'light', idx, forced=True)
    css = ['/* Сгенерировано docs/design/tokens/build_tokens.py из tokens.json — руками не править. */\n',
           '/* Темы: data-theme="light" (по умолчанию), "dark", "hc" (высокий контраст), "system" (по настройкам ОС:\n'
           '   тёмная схема → dark, тёмная схема и prefers-contrast: more → hc).\n'
           '   Контрастная тема Windows (forced-colors: active) заменяет цвета любой темы системными. */\n',
           block(':root', common_vars(t, idx) + light, '  color-scheme: light;\n'),
           block(':root[data-theme="dark"]', dark, '  color-scheme: dark;\n'),
           block(':root[data-theme="hc"]', hc, '  color-scheme: dark;\n'),
           '@media (prefers-color-scheme: dark) {\n' + block(':root[data-theme="system"]', dark, '  color-scheme: dark;\n') + '}\n',
           # «По системе»: тёмный высокий контраст — только при тёмной схеме ОС и prefers-contrast: more;
           # при светлой схеме и prefers-contrast: more остаётся светлая тема (она уже AA), а не чёрный экран (R-3.4-12)
           '@media (prefers-contrast: more) and (prefers-color-scheme: dark) {\n' + block(':root[data-theme="system"]', hc, '  color-scheme: dark;\n') + '}\n',
           '@media (forced-colors: active) {\n' + block(':root, :root[data-theme]', forced) + '}\n',
           '@media (prefers-reduced-motion: reduce) {\n' + block(':root', [('--motion-fast', '0ms'), ('--motion-normal', '0ms')]) + '}\n']
    return ''.join(css)


def main():
    if hasattr(sys.stdout, 'reconfigure'):
        sys.stdout.reconfigure(encoding='utf-8')
    t = load()
    errs = check(t)
    for e in errs:
        print('ошибка:', e)
    if errs:
        return 1
    if '--check' in sys.argv:
        print('tokens.json: проверки пройдены')
        return 0
    out = HERE / 'tokens.css'
    out.write_text(build(t), encoding='utf-8', newline='\n')
    print('записан', out.name, f'({sum(1 for _ in walk(t))} токенов)')
    return 0


if __name__ == '__main__':
    sys.exit(main())
