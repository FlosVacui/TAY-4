//! Размер строки по числам файла Noto Sans.
//!
//! Кернинга в таблице нет: разница — доли точки, её покрывает подложка.

mod outline;
mod table;

/// Кусок таблицы: первый знак и размеры подряд идущих — ширина, низ и верх.
type Run = (u32, &'static [[i16; 3]]);

/// Знак, которого нет в таблице, считается шириной в кегль: место с запасом.
const UNKNOWN: [i16; 3] = [1000, -240, 760];

/// Начертание части подписи.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Прямой.
    Normal,
    /// Нижний индекс.
    Sub,
    /// Верхний индекс.
    Sup,
    /// Курсив.
    Italic,
}

/// Часть подписи с одним начертанием.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// Готовый текст.
    pub text: String,
    /// Начертание.
    pub style: Style,
}

/// Кегль и вид индексов: те же, какими подпись рисуют.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Font {
    /// Кегль.
    pub size: f64,
    /// Кегль индекса.
    pub script: f64,
    /// На сколько нижний индекс ниже строки.
    pub sub: f64,
    /// На сколько верхний — выше.
    pub sup: f64,
}

/// Размер строки: от линии шрифта вверх и вниз.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// Ширина.
    pub width: f64,
    /// Рисунок над линией шрифта.
    pub above: f64,
    /// Рисунок под ней.
    pub below: f64,
}

fn glyph(runs: &[Run], c: char) -> [i16; 3] {
    let code = u32::from(c);
    let run = runs.partition_point(|(first, _)| *first <= code).checked_sub(1);
    let found = run.and_then(|i| runs.get(i)).and_then(|(first, sizes)| {
        let at = usize::try_from(code - first).ok()?;
        sizes.get(at)
    });
    found.copied().unwrap_or(UNKNOWN)
}

impl Font {
    /// Подпись кеглем `size`: индекс — три четверти кегля, но не мельче 12 точек и
    /// не крупнее самой подписи. 12 точек — это 9 pt на бумаге (3.4, раздел 10).
    pub(crate) fn of(size: f64) -> Self {
        let script = (0.75 * size).max(size.min(12.0));
        Self { size, script, sub: 0.25 * size, sup: 0.35 * size }
    }

    /// Размер готовой строки с индексами.
    #[must_use]
    pub fn measure(&self, text: &[Part]) -> Size {
        let mut all = Size::default();
        for part in text {
            let (runs, size, up) = match part.style {
                Style::Normal => (table::REGULAR, self.size, 0.0),
                Style::Italic => (table::ITALIC, self.size, 0.0),
                Style::Sub => (table::REGULAR, self.script, -self.sub),
                Style::Sup => (table::REGULAR, self.script, self.sup),
            };
            let (mut width, mut low, mut high) = (0_i64, 0_i16, 0_i16);
            for c in part.text.chars() {
                let [w, bottom, top] = glyph(runs, c);
                width += i64::from(w);
                low = low.min(bottom);
                high = high.max(top);
            }
            // ширина строки складывается целыми: порядок знаков её не меняет
            all.width += width as f64 * size / 1000.0;
            all.above = all.above.max(f64::from(high) * size / 1000.0 + up);
            all.below = all.below.max(-(f64::from(low) * size / 1000.0 + up));
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONT: Font = Font { size: 10.0, script: 7.5, sub: 2.5, sup: 3.5 };

    fn part(text: &str, style: Style) -> Part {
        Part { text: text.into(), style }
    }

    /// Числа — из файла шрифта: цифра 572, запятая 268, ω 799, минус 572.
    #[test]
    fn widths_come_from_the_font() {
        let size = FONT.measure(&[part("0,5", Style::Normal)]);
        assert_eq!(size.width, 14.12);
        assert_eq!((size.above, size.below), (7.25, 1.29));
        let rich =
            [part("ω", Style::Normal), part("с", Style::Sub), part(" = \u{2212}1", Style::Normal)];
        let (omega, es, rest) = (7.99, 493.0 * 7.5 / 1000.0, 2.6 + 5.72 + 2.6 + 5.72 + 5.72);
        assert!((FONT.measure(&rich).width - omega - es - rest).abs() < 1e-12);
    }

    #[test]
    fn scripts_reach_out_of_the_line() {
        let plain = FONT.measure(&[part("x2", Style::Normal)]);
        let sub = FONT.measure(&[part("x", Style::Normal), part("2", Style::Sub)]);
        let sup = FONT.measure(&[part("x", Style::Normal), part("2", Style::Sup)]);
        assert!(sub.below > plain.below && sup.above > plain.above);
        assert!(sub.width < plain.width && sup.width == sub.width);
        assert_eq!(FONT.measure(&[part("2", Style::Sup)]).width, 5.72 * 0.75);
    }

    #[test]
    fn an_index_is_never_tiny() {
        let script = |size| Font::of(size).script;
        assert_eq!([10.0, 12.0, 13.0, 16.0, 20.0].map(script), [10.0, 12.0, 12.0, 12.0, 15.0]);
    }

    /// Куски таблицы идут по возрастанию и не перекрываются: иначе поиск врёт.
    #[test]
    fn the_table_is_ordered() {
        for runs in [table::REGULAR, table::ITALIC] {
            for pair in runs.windows(2) {
                assert!(pair[0].0 + pair[0].1.len() as u32 <= pair[1].0, "{:X}", pair[1].0);
            }
        }
        assert_eq!(glyph(table::REGULAR, '\u{4E2D}'), UNKNOWN);
        assert_eq!(glyph(table::REGULAR, '\u{0}'), UNKNOWN);
    }
}
