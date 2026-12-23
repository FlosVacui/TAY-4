//! NiceAxis: ровно пять клеток с шагом, кратным 0,01 (М-H-001).
//!
//! Ветка mn ≥ 0 — рабочий метод обоих режимов: по ней строятся окно процесса
//! (М-F-001) и горизонт поиска (М-G-005). Остальные ветки — для сверки с 1.1.

use crate::error::{Error, Result};

/// Добавка 1.1 против ошибки округления.
const SLACK: f64 = 1e-6;
/// Наименьший размах оси.
const MIN_SPAN: f64 = 0.05;
/// Замена шага, когда по эту сторону нуля нет клеток.
const NO_CELLS: f64 = 10_000.0;
/// Предел Int64: дальше Trunc в 1.1 останавливал счёт (М-H, раздел 7, п. 1).
const TRUNC_LIMIT: f64 = 9_223_372_036_854_775_808.0;

/// Ось из пяти клеток. М-H-001.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NiceAxis {
    /// Левый узел.
    pub org: f64,
    /// Цена клетки.
    pub step: f64,
    /// Нижний край данных после упорядочения.
    pub min: f64,
    /// Верхний край данных после расширения до размаха 0,05.
    pub max: f64,
}

impl NiceAxis {
    /// Правый узел: org + 5·step; может не дойти до `max`. М-H-001, п. 6.
    #[must_use]
    pub fn top(&self) -> f64 {
        self.org + 5.0 * self.step
    }
}

/// Trunc(100·x + slack)/100: усечение к нулю до сотых.
fn trunc_cents(x: f64, slack: f64) -> Result<f64> {
    let t = 100.0 * x + slack;
    if t.abs() < TRUNC_LIMIT { Ok(t.trunc() / 100.0) } else { Err(Error::RangeHigh) }
}

/// Шаг при нуле на краю или вне отрезка. М-H-001, п. 4–5.
fn one_sided_step(mn: f64, mx: f64) -> Result<f64> {
    let t = (mx - mn) / 5.0;
    let step = trunc_cents(t, SLACK)?;
    Ok(if t - SLACK > step { step + 0.01 } else { step })
}

/// Шаг и левый узел, когда ноль внутри отрезка. М-H-001, п. 3.
fn two_sided(mn: f64, mx: f64) -> Result<(f64, f64)> {
    // клеток слева от нуля, со знаком минус: −5…0
    let mut k = (5.0 * mn / (mx - mn) - SLACK).trunc();
    let left = if k == 0.0 { NO_CELLS } else { mn / k };
    let right = if k == -4.0 { NO_CELLS } else { mx / (k + 4.0) };
    let mut step = left;
    if left - SLACK > right {
        k -= 1.0;
        step = right;
    }
    step = trunc_cents(step, SLACK)?;
    if k * step - SLACK > mn || (k + 5.0) * step + SLACK < mx {
        step += 0.01;
    }
    Ok((k * step, step))
}

/// Ось 1.1 по отрезку [mn; mx]. М-H-001.
///
/// Рабочая ветка — mn ≥ 0: в ней шаг не меньше 0,01. Ветка с нулём строго внутри
/// отрезка — только эталон и повторяет 1.1 буквально, с двумя вырождениями:
/// - справа от нуля лежит меньше 2·10⁻⁷ размаха — шаг может выйти нулевым, и
///   проверить его до деления обязан вызывающий;
/// - слева от нуля данных мало, а mx больше 40 000 — шаг 10 000 мал, и ось не
///   покрывает данные.
///
/// # Errors
/// [`Error::NotFinite`]; [`Error::RangeHigh`] — значения так велики, что 1.1
/// останавливалась с ошибкой (размах от 4,6·10¹⁷).
pub fn nice_axis(mn: f64, mx: f64) -> Result<NiceAxis> {
    if !mn.is_finite() || !mx.is_finite() {
        return Err(Error::NotFinite);
    }
    let (mn, mut mx) = if mn > mx { (mx, mn) } else { (mn, mx) };
    if MIN_SPAN + mn > mx {
        mx = MIN_SPAN + mn;
    }
    if !(5.0 * (mx - mn)).is_finite() {
        return Err(Error::RangeHigh);
    }
    let (org, step) = if mn < 0.0 && mx > 0.0 {
        two_sided(mn, mx)?
    } else {
        let step = one_sided_step(mn, mx)?;
        if mn >= 0.0 {
            (trunc_cents(mn, SLACK)?, step)
        } else {
            (trunc_cents(mx, -SLACK)? - 5.0 * step, step)
        }
    };
    Ok(NiceAxis { org, step, min: mn, max: mx })
}
