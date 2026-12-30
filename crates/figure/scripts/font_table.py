"""Таблица размеров знаков Noto Sans и их контуры (`tay4-figure`).

    python crates/figure/scripts/font_table.py [--fonts ПАПКА]          записать table.rs и outlines.bin
    python crates/figure/scripts/font_table.py [--fonts ПАПКА] --check  сверить

ПАПКА — та, где лежат `notosans` и `notosansmath`; по умолчанию `app/ui/fonts`.
Ядро файлов не читает (ADR-0002, правило 4), а весь шрифт весит 0,8 МБ, поэтому
в сборку идут только нужные знаки: в table.rs — ширина, низ и верх рисунка, в
outlines.bin — контуры для рисунка в файл. Чужих библиотек скрипту не нужно:
файл TrueType разбирается здесь же.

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
OUTLINES = TABLE.with_name('outlines.bin')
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

    def place(self, n: int) -> int | None:
        """Где в `glyf` рисунок с этим номером; `None` — рисунка нет."""
        if self.long:
            start, end = self.read('loca', 4 * n, 'I'), self.read('loca', 4 * n + 4, 'I')
        else:
            start, end = 2 * self.read('loca', 2 * n, 'H'), 2 * self.read('loca', 2 * n + 2, 'H')
        return None if start == end else start

    def glyph(self, code: int) -> tuple[int, int, int] | None:
        """Ширина, низ и верх; у пробела рисунка нет — нули."""
        n = self.glyphs.get(code)
        if n is None:
            return None
        width = self.read('hmtx', 4 * min(n, self.widths - 1), 'H')
        start = self.place(n)
        if start is None:
            return width, 0, 0
        return width, self.read('glyf', start + 4, 'h'), self.read('glyf', start + 8, 'h')

    def contours(self, n: int) -> list[list[tuple[int, int, bool]]]:
        """Контуры рисунка: точки (x, y, на кривой ли)."""
        start = self.place(n)
        if start is None:
            return []
        count = self.read('glyf', start, 'h')
        return self.composite(start + 10) if count < 0 else self.simple(start + 10, count)

    def simple(self, at: int, count: int) -> list[list[tuple[int, int, bool]]]:
        ends = [self.read('glyf', at + 2 * i, 'H') for i in range(count)]
        at += 2 * count
        at += 2 + self.read('glyf', at, 'H')  # хинты
        total = ends[-1] + 1
        flags = []
        while len(flags) < total:
            flag, again = self.read('glyf', at, 'B'), 1
            at += 1
            if flag & 8:
                again += self.read('glyf', at, 'B')
                at += 1
            flags += [flag] * again
        axes = []
        for short, same in ((2, 16), (4, 32)):
            value, values = 0, []
            for flag in flags:
                if flag & short:
                    step = self.read('glyf', at, 'B')
                    value += step if flag & same else -step
                    at += 1
                elif not flag & same:
                    value += self.read('glyf', at, 'h')
                    at += 2
                values.append(value)
            axes.append(values)
        points = [(x, y, bool(flag & 1)) for x, y, flag in zip(*axes, flags)]
        return [points[first:last + 1] for first, last in zip([0] + [end + 1 for end in ends], ends)]

    def composite(self, at: int) -> list[list[tuple[int, int, bool]]]:
        out = []
        while True:
            flags, n = self.read('glyf', at, 'H'), self.read('glyf', at + 2, 'H')
            at += 4
            if not flags & 2:
                raise SystemExit(f'составной рисунок {n}: части совмещены по точкам')
            kind, size = ('h', 2) if flags & 1 else ('b', 1)
            dx, dy = self.read('glyf', at, kind), self.read('glyf', at + size, kind)
            at += 2 * size
            many = 1 if flags & 8 else 2 if flags & 0x40 else 4 if flags & 0x80 else 0
            k = [self.read('glyf', at + 2 * i, 'h') / 16384 for i in range(many)]
            at += 2 * many
            a, b, c, d = {0: (1, 0, 0, 1), 1: (*k, 0, 0, *k), 2: (*k[:1], 0, 0, *k[1:]), 4: tuple(k)}[many]
            out += [[(round(a * x + c * y + dx), round(b * x + d * y + dy), on) for x, y, on in part]
                    for part in self.contours(n)]
            if not flags & 0x20:
                return out


def packed(contours: list[list[tuple[int, int, bool]]]) -> bytes:
    """Рисунок байтами: число контуров, у каждого число точек и шаги от прежней точки."""
    out = bytearray()

    def put(value: int) -> None:
        while value > 127:
            out.append(value & 127 | 128)
            value >>= 7
        out.append(value)

    def signed(value: int) -> int:
        return 2 * value if value >= 0 else -2 * value - 1

    put(len(contours))
    x = y = 0
    for part in contours:
        put(len(part))
        for px, py, on in part:
            put(2 * signed(px - x) + on)
            put(signed(py - y))
            x, y = px, py
    return bytes(out)


def outlines(folder: Path) -> bytes:
    """Контуры всех знаков таблицы подряд, прямые и курсив. Впереди — где кончается каждый."""
    regular, italic, math = (Font(folder / name) for name in (REGULAR, ITALIC, MATH))
    bodies = []
    for fonts in ([regular, math], [italic, regular, math]):
        for first, last in BLOCKS:
            for code in range(first, last + 1):
                font = next((f for f in fonts if code in f.glyphs), None)
                if font:
                    bodies.append(packed(font.contours(font.glyphs[code])))
    ends, at = [], 0
    for body in bodies:
        at += len(body)
        ends.append(at)
    return struct.pack(f'<{len(ends)}I', *ends) + b''.join(bodies)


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
    fresh = {TABLE: text(options.fonts).encode(), OUTLINES: outlines(options.fonts)}
    for path, data in fresh.items():
        if not options.check:
            path.write_bytes(data)
            print(f'записан {path.relative_to(ROOT)}')
        elif path.read_bytes().replace(b'\r\n', b'\n' if path == TABLE else b'\r\n') != data:
            raise SystemExit(f'{path.name} создан не из этих файлов шрифта: запустите без --check')
        else:
            print(f'{path.name} совпадает с файлами шрифта')


if __name__ == '__main__':
    main()
