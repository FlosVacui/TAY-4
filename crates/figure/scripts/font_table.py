"""Таблица размеров знаков Noto Sans для расстановки подписей (`tay4-figure`).

    python crates/figure/scripts/font_table.py [--fonts ПАПКА]          записать table.rs
    python crates/figure/scripts/font_table.py [--fonts ПАПКА] --check  сверить

ПАПКА — та, где лежат `notosans` и `notosansmath`; по умолчанию `app/ui/fonts`.
Ядро файлов не читает (ADR-0002, правило 4), а весь шрифт весит 0,8 МБ, поэтому
в сборку идут только числа нужных знаков: ширина, низ и верх рисунка. Своих
зависимостей у скрипта нет: файл TrueType разбирается здесь же.

Знак берётся из первого шрифта, где он есть, — в том же порядке, что в токене
`font.family.figure`. Курсив — из NotoSans-Italic.
"""
import argparse
import hashlib
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
TABLE = ROOT / 'crates' / 'figure' / 'src' / 'font' / 'table.rs'
FONTS = ROOT / 'app' / 'ui' / 'fonts'
REGULAR = 'notosans/NotoSans-Regular.ttf'
ITALIC = 'notosans/NotoSans-Italic.ttf'
MATH = 'notosansmath/NotoSansMath-Regular.ttf'

# Блоки Юникода, из которых складываются подписи поля
BLOCKS = [
    (0x0020, 0x007E),  # латиница, цифры
    (0x00A0, 0x00FF),  # ° ± · × « »
    (0x0370, 0x03FF),  # греческие
    (0x0400, 0x045F),  # русские
    (0x2000, 0x2044),  # пробелы, тире, кавычки, …, ′ ″
    (0x2070, 0x209C),  # верхние и нижние индексы
    (0x2100, 0x214F),  # №, ℃
    (0x2190, 0x2199),  # стрелки
    (0x2200, 0x22FF),  # − √ ∞ ∫ ≈ ≤ ≥
]


class Font:
    """Ширина и высота рисунка каждого знака."""

    def __init__(self, path: Path):
        self.data = path.read_bytes()
        count = struct.unpack_from('>H', self.data, 4)[0]
        self.at = {}
        for i in range(count):
            tag, _, offset, _ = struct.unpack_from('>4sIII', self.data, 12 + 16 * i)
            self.at[tag.decode('ascii')] = offset
        self.units = self.read('head', 18, 'H')
        if self.units != 1000:
            raise SystemExit(f'{path.name}: {self.units} единиц в кегле, ожидалась 1000')
        self.long = self.read('head', 50, 'h') == 1
        self.widths = self.read('hhea', 34, 'H')
        self.glyphs = self.cmap()

    def read(self, table: str, at: int, kind: str) -> int:
        return struct.unpack_from('>' + kind, self.data, self.at[table] + at)[0]

    def cmap(self) -> dict[int, int]:
        """Знак → номер рисунка, подтаблица Юникода формата 12 или 4."""
        found = {}
        for i in range(self.read('cmap', 2, 'H')):
            platform, encoding = self.read('cmap', 4 + 8 * i, 'H'), self.read('cmap', 6 + 8 * i, 'H')
            offset = self.read('cmap', 8 + 8 * i, 'I')
            if (platform, encoding) in ((3, 10), (3, 1), (0, 3), (0, 4)):
                found[self.read('cmap', offset, 'H')] = offset
        out = {}
        if 12 in found:
            at = found[12]
            for i in range(self.read('cmap', at + 12, 'I')):
                first, last, glyph = (self.read('cmap', at + 16 + 12 * i + 4 * k, 'I') for k in range(3))
                out.update((code, glyph + code - first) for code in range(first, last + 1))
        elif 4 in found:
            at = found[4]
            n = self.read('cmap', at + 6, 'H')
            for i in range(n // 2):
                end = self.read('cmap', at + 14 + 2 * i, 'H')
                start = self.read('cmap', at + 16 + n + 2 * i, 'H')
                delta = self.read('cmap', at + 16 + 2 * n + 2 * i, 'H')
                shift = self.read('cmap', at + 16 + 3 * n + 2 * i, 'H')
                for code in range(start, min(end, 0xFFFE) + 1):
                    glyph = code
                    if shift:
                        glyph = self.read('cmap', at + 16 + 3 * n + 2 * i + shift + 2 * (code - start), 'H')
                        if glyph == 0:
                            continue
                    out[code] = (glyph + delta) & 0xFFFF
        else:
            raise SystemExit('нет таблицы знаков формата 4 или 12')
        return {code: glyph for code, glyph in out.items() if glyph}

    def glyph(self, code: int) -> tuple[int, int, int] | None:
        """Ширина, низ и верх; у пробела рисунка нет — нули."""
        n = self.glyphs.get(code)
        if n is None:
            return None
        width = self.read('hmtx', 4 * min(n, self.widths - 1), 'H')
        if self.long:
            start, end = self.read('loca', 4 * n, 'I'), self.read('loca', 4 * n + 4, 'I')
        else:
            start, end = 2 * self.read('loca', 2 * n, 'H'), 2 * self.read('loca', 2 * n + 2, 'H')
        if start == end:
            return width, 0, 0
        return width, self.read('glyf', start + 4, 'h'), self.read('glyf', start + 8, 'h')


def runs(fonts: list[Font]) -> list[tuple[int, list[tuple[int, int, int]]]]:
    """Подряд идущие знаки — одним куском."""
    out = []
    for first, last in BLOCKS:
        open_run = False
        for code in range(first, last + 1):
            size = next((g for g in (f.glyph(code) for f in fonts) if g), None)
            if size is None:
                open_run = False
                continue
            if not open_run:
                out.append((code, []))
                open_run = True
            out[-1][1].append(size)
    return out


def text(folder: Path) -> str:
    regular, italic, math = (Font(folder / name) for name in (REGULAR, ITALIC, MATH))
    lines = [
        '//! Создано `crates/figure/scripts/font_table.py`, руками не правится.',
        '//!',
        '//! Ширина, низ и верх рисунка знака в тысячных долях кегля. Исходные файлы:',
    ]
    for name in (REGULAR, ITALIC, MATH):
        digest = hashlib.sha256((folder / name).read_bytes()).hexdigest()
        lines += [f'//! - `{name}`', f'//!   SHA-256 {digest}']
    lines += ['', 'use super::Run;']
    for name, doc, fonts in (
        ('REGULAR', 'Прямой: Noto Sans, недостающее — из Noto Sans Math.', [regular, math]),
        ('ITALIC', 'Курсив: Noto Sans Italic, недостающее — прямым.', [italic, regular, math]),
    ):
        lines += ['', f'/// {doc}', '#[rustfmt::skip]', f'pub(super) const {name}: &[Run] = &[']
        for first, sizes in runs(fonts):
            lines.append(f'    (0x{first:04X}, &[')
            cells = [f'[{w}, {low}, {high}],' for w, low, high in sizes]
            for i in range(0, len(cells), 6):
                lines.append('        ' + ' '.join(cells[i : i + 6]))
            lines.append('    ]),')
        lines.append('];')
    return '\n'.join(lines) + '\n'


def main() -> None:
    sys.stdout.reconfigure(encoding='utf-8')
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--fonts', type=Path, default=FONTS)
    parser.add_argument('--check', action='store_true')
    options = parser.parse_args()
    if not (options.fonts / REGULAR).exists():
        raise SystemExit(f'нет {options.fonts / REGULAR}: укажите папку шрифтов в --fonts')
    fresh = text(options.fonts)
    if options.check:
        if TABLE.read_text(encoding='utf-8') != fresh:
            raise SystemExit('table.rs создан не из этих файлов шрифта: запустите без --check')
        print('table.rs совпадает с файлами шрифта')
        return
    TABLE.write_text(fresh, encoding='utf-8', newline='\n')
    print(f'записан {TABLE.relative_to(ROOT)}')


if __name__ == '__main__':
    main()
