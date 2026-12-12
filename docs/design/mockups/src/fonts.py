"""Шрифты-кандидаты для рисунков и формул (3.4, раздел «Шрифты»): покрытие знаков и размер подмножества.

Шрифты в репозиторий не кладутся: скрипт ищет копии, что уже есть на машине, и печатает таблицу Markdown.
Где искать:
  --dir ПАПКА            (можно несколько раз) и переменная TAU4_FONT_DIRS (через ; или :);
  стандартные папки: шрифты Windows (общие и пользователя), LibreOffice в Program Files, matplotlib (если установлен);
  --search               дополнительно обойти домашнюю папку (медленно; так найдены копии LibreOffice внутри других программ).
Кандидатов, которых нет, скрипт помечает «нет файла».

  --subset               размер подмножества Noto Sans под рисунки (знаки SETS, функции kern, tnum, lnum, liga, locl):
                         с хинтингом и без; файлы — во временной папке, не в репозитории.
Запуск: python docs/design/mockups/src/fonts.py [--dir …] [--search] [--subset]
"""
import io
import os
import sys
import tempfile
from pathlib import Path

from fontTools import subset as ftsubset
from fontTools.ttLib import TTFont, TTCollection

# Наборы знаков. «Знаки рисунка» — всё, что встречается на диаграммах и в Показателях; «знаки формул» — сверх того.
SETS = {
    'кириллица': 'АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюя№',
    'греческий': 'αβγδεζηθκλμνξπρστφχψωΓΔΘΛΞΠΣΦΨΩ',
    'знаки рисунка': '−×·±°≤≥≈≠∞→←′″…–—«»“”',
    'знаки формул': '√∂∑∫∠∈∆⋅⇄∏∇ϕϵ',
    'индексы': '₀₁₂₃₄₅₆₇₈₉⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺₊',
}
# (название, обычный, курсив): имена файлов, как их распространяют проекты и LibreOffice
CANDIDATES = [
    ('Noto Sans', 'NotoSans-Regular.ttf', 'NotoSans-Italic.ttf'),
    ('Noto Serif', 'NotoSerif-Regular.ttf', 'NotoSerif-Italic.ttf'),
    ('Noto Sans Math', 'NotoSansMath-Regular.ttf', None),
    ('PT Sans', 'PTSans-Regular.ttf', 'PTSans-Italic.ttf'),
    ('PT Serif', 'PTSerif-Regular.ttf', 'PTSerif-Italic.ttf'),
    ('STIX Two Text', 'STIXTwoText-Regular.ttf', 'STIXTwoText-Italic.ttf'),
    ('STIX Two Math', 'STIXTwoMath-Regular.ttf', None),
    ('STIXGeneral (STIX 1, matplotlib; для сравнения со STIX Two)', 'STIXGeneral.ttf', 'STIXGeneralItalic.ttf'),
    ('Libertinus Serif', 'LibertinusSerif-Regular.otf', 'LibertinusSerif-Italic.otf'),
    ('Libertinus Math', 'LibertinusMath-Regular.otf', None),
    ('Linux Libertine G (предшественник Libertinus)', 'LinLibertine_R_G.ttf', 'LinLibertine_RI_G.ttf'),
    ('Segoe UI (системный, Windows; не OFL)', 'segoeui.ttf', 'segoeuii.ttf'),
    ('Cambria Math (системный, Windows; не OFL)', 'cambria.ttc', None),
]
SKIP = {'node_modules', '.git', '__pycache__', 'Temp', 'Cache', 'cache', 'site-packages'}


def font_dirs(argv):
    dirs = []
    for i, a in enumerate(argv):
        if a == '--dir' and i + 1 < len(argv):
            dirs.append(Path(argv[i + 1]))
    for d in os.environ.get('TAU4_FONT_DIRS', '').replace(';', os.pathsep).split(os.pathsep):
        if d:
            dirs.append(Path(d))
    windir = Path(os.environ.get('WINDIR', 'C:/Windows'))
    dirs += [windir / 'Fonts', Path(os.environ.get('LOCALAPPDATA', '')) / 'Microsoft/Windows/Fonts',
             Path('C:/Program Files/LibreOffice/share/fonts/truetype'), Path('/usr/share/fonts'), Path('/Library/Fonts')]
    try:
        import matplotlib
        dirs.append(Path(matplotlib.get_data_path()) / 'fonts/ttf')
    except ImportError:
        pass
    return [d for d in dirs if d.is_dir()]


def locate(names, dirs, search):
    """Путь к каждому имени файла: сначала в папках (и их подпапках), потом — обходом домашней папки."""
    found = {}
    for d in dirs:
        for n in names:
            if n not in found:
                hit = next(iter(d.rglob(n)), None)
                if hit:
                    found[n] = hit
    if search and len(found) < len(names):
        for root, sub, files in os.walk(Path.home()):
            sub[:] = [s for s in sub if s not in SKIP]
            for n in names:
                if n not in found and n in files:
                    found[n] = Path(root) / n
            if len(found) == len(names):
                break
    return found


def load(path):
    if path.suffix.lower() == '.ttc':
        fonts = TTCollection(str(path)).fonts
        return next((f for f in fonts if 'Math' in f['name'].getDebugName(1)), fonts[0])
    return TTFont(str(path), lazy=True)


def features(f):
    if 'GSUB' not in f:
        return set()
    return {r.FeatureTag for r in f['GSUB'].table.FeatureList.FeatureRecord}


def coverage_table(found):
    head = ['Шрифт', 'файл'] + list(SETS) + ['tnum', 'курсив', 'MATH', 'Лицензия (name 13)']
    print('| ' + ' | '.join(head) + ' |')
    print('|' + '---|' * len(head))
    for name, reg, ital in CANDIDATES:
        p = found.get(reg)
        if not p:
            print(f'| {name} | нет файла | ' + ' | '.join(['—'] * (len(head) - 2)) + ' |')
            continue
        f = load(p)
        cmap = f.getBestCmap()
        cells = []
        for chars in SETS.values():
            miss = [c for c in chars if ord(c) not in cmap]
            cells.append(f'{len(chars) - len(miss)}/{len(chars)}' + (f' (нет {"".join(miss[:8])}{"…" if len(miss) > 8 else ""})' if miss else ''))
        lic = (f['name'].getDebugName(13) or '').replace('\n', ' ')[:60]
        cells += ['да' if 'tnum' in features(f) else 'нет', 'да' if ital and ital in found else 'нет',
                  'да' if 'MATH' in f else 'нет', lic or '—']
        print(f'| {name} | `{p.name}` | ' + ' | '.join(cells) + ' |')


def subset_sizes(found):
    """Размер подмножества Noto Sans под рисунки — с хинтингом и без (замер к разделу 5.2)."""
    text = ''.join(chr(c) for c in range(0x20, 0x7F)) + ''.join(SETS.values()) + '\u00a0'
    print('\n| Файл | Версия | Полный, КБ | Глифов в подмножестве | С хинтингом, КБ | Без хинтинга, КБ |')
    print('|---|---|---|---|---|---|')
    for n in ('NotoSans-Regular.ttf', 'NotoSans-Italic.ttf', 'NotoSans-Bold.ttf'):
        p = found.get(n)
        if not p:
            print(f'| {n} | нет файла | | | | |')
            continue
        sizes, glyphs = [], 0
        for hinting in (True, False):
            f = TTFont(str(p))
            o = ftsubset.Options()
            o.layout_features = ['kern', 'tnum', 'lnum', 'liga', 'locl']
            o.name_IDs = ['*']
            o.notdef_outline = True
            o.hinting = hinting
            s = ftsubset.Subsetter(o)
            s.populate(text=text)
            s.subset(f)
            b = io.BytesIO()
            f.save(b)
            sizes.append(len(b.getvalue()) / 1024)
            glyphs = len(f.getGlyphOrder())
        ver = TTFont(str(p))['head'].fontRevision
        print(f'| {n} | {ver:.3f} | {p.stat().st_size / 1024:.0f} | {glyphs} | {sizes[0]:.0f} | {sizes[1]:.0f} |')


def main():
    if hasattr(sys.stdout, 'reconfigure'):
        sys.stdout.reconfigure(encoding='utf-8')
    names = [n for _, r, i in CANDIDATES for n in (r, i) if n] + ['NotoSans-Bold.ttf']
    found = locate(names, font_dirs(sys.argv), '--search' in sys.argv)
    coverage_table(found)
    if '--subset' in sys.argv:
        subset_sizes(found)
    if '--where' in sys.argv:
        for n, p in found.items():
            print(n, '→', p)


def noto_for_shot(search=True):
    """Копии Noto Sans во временной папке для снимка рисунка (R-3.4-8); в репозиторий не попадают."""
    names = ['NotoSans-Regular.ttf', 'NotoSans-Italic.ttf', 'NotoSans-Bold.ttf']
    found = locate(names, font_dirs([]), search)
    if len(found) < 3:
        return None
    tmp = Path(tempfile.mkdtemp(prefix='tau4-3.4-fonts-'))
    for n, p in found.items():
        (tmp / n).write_bytes(p.read_bytes())
    return tmp


if __name__ == '__main__':
    main()
