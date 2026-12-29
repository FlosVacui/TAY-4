//! Контуры знаков Noto Sans: из них складывается текст рисунка в файле.
//!
//! `outlines.bin` пишет `scripts/font_table.py`: знаки — в порядке таблицы
//! размеров, сначала прямые, потом курсив. Впереди — где кончается каждый.
//! Файл разбирается без паники: на испорченном месте рисунок просто кончится.

use super::{Part, Run, Style, table};
use crate::ink::Step;
use crate::shape::Point;

const DATA: &[u8] = include_bytes!("outlines.bin");

fn total(runs: &[Run]) -> usize {
    runs.iter().map(|(_, sizes)| sizes.len()).sum()
}

/// Номер знака в файле контуров.
fn index(runs: &[Run], c: char) -> Option<usize> {
    let code = u32::from(c);
    let run = runs.partition_point(|(first, _)| *first <= code).checked_sub(1)?;
    let (first, sizes) = runs.get(run)?;
    let at = usize::try_from(code - first).ok()?;
    (at < sizes.len()).then(|| total(&runs[..run]) + at)
}

struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn number(&mut self) -> Option<i32> {
        let (mut value, mut shift) = (0_i32, 0_u32);
        loop {
            let (first, rest) = self.0.split_first()?;
            self.0 = rest;
            value |= i32::from(first & 127).checked_shl(shift)?;
            if first & 128 == 0 {
                return Some(value);
            }
            shift += 7;
        }
    }
}

const fn signed(value: i32) -> i32 {
    if value & 1 == 0 { value / 2 } else { -(value / 2) - 1 }
}

/// Байты одного знака; `None` — знака нет.
fn body(c: char, italic: bool) -> Option<&'static [u8]> {
    let count = total(table::REGULAR) + total(table::ITALIC);
    let at = if italic {
        total(table::REGULAR) + index(table::ITALIC, c)?
    } else {
        index(table::REGULAR, c)?
    };
    let end = |i: usize| {
        let four = DATA.get(4 * i..4 * i + 4)?;
        usize::try_from(u32::from_le_bytes(four.try_into().ok()?)).ok()
    };
    let start = if at == 0 { 0 } else { end(at - 1)? };
    DATA.get(4 * count + start..4 * count + end(at)?)
}

/// Контур: точка на кривой соединяется линией, между двумя соседними
/// управляющими точками лежит точка кривой (TrueType).
fn contour(points: &[(Point, bool)], out: &mut Vec<Step>) {
    let middle = |a: Point, b: Point| Point { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0 };
    let (Some(&(first, on)), Some(&(last, last_on))) = (points.first(), points.last()) else {
        return;
    };
    let start = if on {
        first
    } else if last_on {
        last
    } else {
        middle(first, last)
    };
    out.push(Step::Move(start));
    let mut control: Option<Point> = None;
    for &(p, on) in points.iter().skip(usize::from(on)) {
        match (control, on) {
            (None, true) => out.push(Step::Line(p)),
            (Some(c), true) => out.push(Step::Quad(c, p)),
            (Some(c), false) => out.push(Step::Quad(c, middle(c, p))),
            (None, false) => {}
        }
        control = (!on).then_some(p);
    }
    if let Some(c) = control {
        out.push(Step::Quad(c, start));
    }
    out.push(Step::Close);
}

/// Знак кеглем `size`, начало на линии шрифта — в `at`.
fn draw(c: char, italic: bool, at: Point, size: f64, out: &mut Vec<Step>) {
    let k = size / 1000.0;
    let place = |x: i32, y: i32| Point { x: at.x + f64::from(x) * k, y: at.y - f64::from(y) * k };
    let Some(bytes) = body(c, italic) else {
        // Знака нет: пустая рамка, а не пропуск
        let corners = [(80, 0), (920, 0), (920, 700), (80, 700), (80, 0)];
        let inner = [(140, 60), (140, 640), (860, 640), (860, 60), (140, 60)];
        for ring in [corners, inner] {
            let points: Vec<_> = ring[..4].iter().map(|&(x, y)| (place(x, y), true)).collect();
            contour(&points, out);
        }
        return;
    };
    let mut bytes = Bytes(bytes);
    let (mut x, mut y) = (0_i32, 0_i32);
    for _ in 0..bytes.number().unwrap_or(0) {
        let mut points = Vec::new();
        for _ in 0..bytes.number().unwrap_or(0) {
            let (Some(dx), Some(dy)) = (bytes.number(), bytes.number()) else { return };
            x += signed(dx / 2);
            y += signed(dy);
            points.push((place(x, y), dx % 2 == 1));
        }
        contour(&points, out);
    }
}

impl super::Font {
    /// Контуры строки: начало на линии шрифта — в `at`.
    pub(crate) fn outline(&self, text: &[Part], at: Point, out: &mut Vec<Step>) {
        let mut x = at.x;
        for part in text {
            let (runs, italic, size, down) = match part.style {
                Style::Normal => (table::REGULAR, false, self.size, 0.0),
                Style::Italic => (table::ITALIC, true, self.size, 0.0),
                Style::Sub => (table::REGULAR, false, self.script, self.sub),
                Style::Sup => (table::REGULAR, false, self.script, -self.sup),
            };
            for c in part.text.chars() {
                draw(c, italic, Point { x, y: at.y + down }, size, out);
                x += f64::from(super::glyph(runs, c)[0]) * size / 1000.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::glyph;

    fn steps(c: char, italic: bool) -> Vec<Step> {
        let mut out = Vec::new();
        draw(c, italic, Point { x: 0.0, y: 0.0 }, 1000.0, &mut out);
        out
    }

    /// Контур каждого знака лежит в тех границах, что записаны в таблице: файл
    /// контуров и таблица — из одного шрифта и в одном порядке.
    #[test]
    fn outlines_match_the_table() {
        let mut seen = 0;
        for (runs, italic) in [(table::REGULAR, false), (table::ITALIC, true)] {
            for (first, sizes) in runs {
                for i in 0..sizes.len() as u32 {
                    let c = char::from_u32(first + i).unwrap();
                    let [_, low, high] = glyph(runs, c);
                    let mut y = Vec::new();
                    for step in steps(c, italic) {
                        match step {
                            Step::Move(p) | Step::Line(p) => y.push(-p.y),
                            Step::Quad(c, p) => y.extend([-c.y, -p.y]),
                            Step::Close => {}
                        }
                    }
                    let (a, b) =
                        y.iter().fold((0.0_f64, 0.0_f64), |(a, b), v| (a.min(*v), b.max(*v)));
                    // У пробела рисунка нет. Управляющая точка бывает и за границей
                    if y.is_empty() {
                        assert_eq!((low, high), (0, 0), "{c:?}");
                        continue;
                    }
                    assert!(
                        a <= f64::from(low.min(0)) + 1.0 && b >= f64::from(high.max(0)) - 1.0,
                        "{c:?}: {a}…{b}"
                    );
                    assert!(
                        a > f64::from(low.min(0)) - 60.0 && b < f64::from(high.max(0)) + 60.0,
                        "{c:?}: {a}…{b}"
                    );
                    seen += 1;
                }
            }
        }
        assert!(seen > 1600, "{seen}");
    }

    #[test]
    fn an_unknown_character_is_a_box() {
        let closed = |c| steps(c, false).iter().filter(|s| matches!(s, Step::Close)).count();
        assert_eq!((closed('\u{4E2D}'), closed('o'), closed('l'), closed(' ')), (2, 2, 1, 0));
        assert_ne!(steps('a', false), steps('a', true));
    }
}
