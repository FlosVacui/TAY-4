//! Правила осей копии 1.1 — только для сверки с Delphi (ADR-0002, правило 5).
//! Оси ТАУ-4 по ним не строятся.

use super::decimal::fixed;
use crate::error::{Error, Result};

/// Строка числа копии 1.1: два знака после точки, не длиннее семи символов.
/// Отрицательный ноль даёт «-0.00». М-H-003, Str2.
///
/// # Errors
/// [`Error::NotFinite`].
pub fn str2(v: f64) -> Result<String> {
    if !v.is_finite() {
        return Err(Error::NotFinite);
    }
    let mut s = fixed(v, 2);
    s.truncate(7);
    Ok(s)
}

/// Одна ось: левый узел и цена клетки.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisGrid {
    /// Левый (нижний) узел.
    pub org: f64,
    /// Цена клетки, больше нуля.
    pub step: f64,
}

/// Ось после выравнивания. М-H-006.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FinishedAxis {
    /// Левый (нижний) узел — нижняя граница данных.
    pub org: f64,
    /// Цена клетки.
    pub step: f64,
    /// Верхняя граница с двумя знаками.
    pub max: f64,
    /// Знаков после точки у курсора: 2 или 3.
    pub digits: u8,
}

/// Наибольший |org|, при котором ещё возможны три знака (граница строгая).
const DIGITS_ORG: f64 = 99.0;
/// Цена клетки, ниже которой нужны три знака (граница строгая).
const DIGITS_STEP: f64 = 0.0999;

/// Увеличить шаг до `step`, сохранив ноль на узле. М-H-006, п. 1.
fn widen(a: AxisGrid, step: f64) -> AxisGrid {
    // Round в Delphi — банковский
    let n = (-a.org / a.step).round_ties_even();
    let org = if (1.0..=5.0).contains(&n) { -step * n } else { a.org };
    AxisGrid { org, step }
}

fn finish(a: AxisGrid) -> FinishedAxis {
    let max = ((5.0 * a.step + a.org) * 100.0).round_ties_even() / 100.0;
    let digits = if a.org.abs() < DIGITS_ORG && a.step < DIGITS_STEP { 3 } else { 2 };
    FinishedAxis { org: a.org, step: a.step, max, digits }
}

/// Выравнивание осей копии 1.1: равный масштаб, верхние границы, число знаков.
/// М-H-006.
///
/// # Errors
/// [`Error::NotFinite`]; [`Error::AxisStep`] — цена клетки не положительна.
pub fn finish_axes(
    x: AxisGrid,
    y: AxisGrid,
    equal_scale: bool,
) -> Result<(FinishedAxis, FinishedAxis)> {
    if ![x.org, x.step, y.org, y.step].iter().all(|v| v.is_finite()) {
        return Err(Error::NotFinite);
    }
    if x.step <= 0.0 || y.step <= 0.0 {
        return Err(Error::AxisStep);
    }
    let (mut x, mut y) = (x, y);
    if equal_scale {
        if x.step < y.step {
            x = widen(x, y.step);
        } else if x.step > y.step {
            y = widen(y, x.step);
        }
    }
    Ok((finish(x), finish(y)))
}
