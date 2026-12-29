//! Рисунок, готовый к записи: замкнутые области и линии в миллиметрах листа.
//! SVG, PDF и PNG берут одно и то же, своей геометрии у них нет.

use crate::shape::{Point, Rect};

/// Шаг контура.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Step {
    /// Новый контур.
    Move(Point),
    /// Отрезок.
    Line(Point),
    /// Квадратичная кривая: управляющая точка и конец.
    Quad(Point, Point),
    /// Замкнуть.
    Close,
}

/// Оттенок серого: 0 — чёрный. Рисунок для отчёта чёрно-белый (3.4, раздел 10).
pub(crate) type Gray = u8;

/// Чем обведено. Изломы круглые, концы прямые.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pen {
    pub(crate) width: f64,
    /// Штрих и промежуток, мм; пусто — сплошная.
    pub(crate) dash: &'static [f64],
    pub(crate) gray: Gray,
}

/// Что-то одно на листе: сначала заливка, поверх — обводка.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    /// Что это: класс в SVG.
    pub(crate) class: &'static str,
    /// Текст, который здесь нарисован контурами.
    pub(crate) text: String,
    pub(crate) steps: Vec<Step>,
    pub(crate) fill: Option<Gray>,
    pub(crate) pen: Option<Pen>,
    /// Обрезать по полю диаграммы.
    pub(crate) clip: bool,
}

/// Лист.
#[derive(Clone, Debug)]
pub(crate) struct Sheet {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) field: Rect,
    /// Снизу вверх.
    pub(crate) items: Vec<Item>,
}

/// Миллиметры с тремя знаками, без лишних нулей. Одинаково на всех ОС.
pub(crate) fn number(value: f64) -> String {
    let n = (value * 1000.0).round() as i64;
    let (sign, n) = (if n < 0 { "-" } else { "" }, n.unsigned_abs());
    let text = format!("{sign}{}.{:03}", n / 1000, n % 1000);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn numbers_are_short_and_exact() {
        let all = [0.0, -0.0, 1.0, 10.0, -0.0004, 0.0005, 165.25, -12.3456, 1e3];
        let text = ["0", "0", "1", "10", "0", "0.001", "165.25", "-12.346", "1000"];
        assert_eq!(all.map(number), text);
    }
}
