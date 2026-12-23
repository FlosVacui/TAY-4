//! Варианты для модульных тестов.

use tay4_core::Dd;
use tay4_core::pade::PadeOrder;

use crate::{
    BlockOrder, BuildError, LetterValues, LinearModel, NumberText, Position, ProcessModel, Scalar,
    Value, Variant,
};

/// Звено: позиция, тип, параметры; у типа 21 единственный текст — формула.
pub(crate) type Cell<'a> = (Position, u8, &'a [&'a str]);

/// Вариант, где R = H = 1, а остальное — как в варианте по умолчанию.
pub(crate) fn variant(cells: &[Cell<'_>]) -> Variant {
    let mut v = Variant::default();
    v.set_param(Position::R, 1, 0, Value::parse("1").unwrap()).unwrap();
    for &(p, kind, texts) in cells {
        v.select(p, kind).unwrap();
        if kind == 21 && p.is_link() {
            v.set_formula(p, texts[0]).unwrap();
        } else {
            for i in 0..v.selected(p).params().len() {
                v.set_param(p, kind, i, Value::default()).unwrap();
            }
            for (i, t) in texts.iter().enumerate() {
                v.set_param(p, kind, i, Value::parse(t).unwrap()).unwrap();
            }
        }
    }
    v
}

pub(crate) fn number(t: &str) -> Scalar {
    NumberText::parse(t).unwrap().number()
}

pub(crate) fn letters(values: [&str; 4]) -> LetterValues {
    let [a, b, c, d] = values.map(number);
    LetterValues { a, b, c, d }
}

pub(crate) fn linear(cells: &[Cell<'_>], pade: PadeOrder) -> Result<LinearModel, BuildError> {
    LinearModel::build(&variant(cells), &LetterValues::default(), pade)
}

pub(crate) fn process(cells: &[Cell<'_>]) -> Result<ProcessModel, BuildError> {
    ProcessModel::build(&variant(cells), &LetterValues::default(), BlockOrder::RN)
}

/// Коэффициенты в f64.
pub(crate) fn f(c: &[Dd]) -> Vec<f64> {
    c.iter().map(|x| x.to_f64()).collect()
}

/// Близость с относительной ошибкой 4u: контрольные числа записаны десятичными.
#[track_caller]
pub(crate) fn close(got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{got:?} ≠ {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() <= 4.5e-16 * w.abs(), "{got:?} ≠ {want:?}");
    }
}

/// Позиции неверных элементов MSG-007.
#[track_caller]
pub(crate) fn bad_positions(e: &BuildError) -> Vec<Position> {
    assert_eq!(e.message(), "MSG-007", "{e:?}");
    e.elements().iter().map(|x| x.position).collect()
}
