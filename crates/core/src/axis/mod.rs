//! Деления осей: ряд 1–2–5 и подписи (М-H-002, М-H-003), окно процесса
//! (М-H-001). Правила копии 1.1, нужные только для сверки, — в [`compat`].

pub mod compat;
mod decimal;
mod nice;

pub use nice::{NiceAxis, nice_axis};

use crate::error::{Error, Result};
use crate::math::{decimal as decimal10, ldexp, log10};

/// Доля шага, на которую деление может выйти за край. М-H-002, п. 4.
const EDGE: f64 = 1e-9;

/// Предел для этой доли: дальше соседние деления в f64 не различаются.
const MAX_EDGE: f64 = 0.25;

/// Наименьшее число делений: по одному цену деления не прочесть. М-H-002, п. 6.
const MIN_TICKS: usize = 2;

/// Шаг, ниже которого деления подходят за низ диапазона f64.
const MIN_RAW_STEP: f64 = 1e-300;

/// Деления оси: vᵢ = i·step для подряд идущих целых i. М-H-002.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ticks {
    step: f64,
    first: i64,
    count: usize,
}

impl Ticks {
    /// Шаг из ряда 1–2–5. М-H-002, п. 3.
    #[must_use]
    pub fn step(&self) -> f64 {
        self.step
    }

    /// Номер первого деления: оно равно `first_index()·step()`. М-H-002, п. 5.
    #[must_use]
    pub fn first_index(&self) -> i64 {
        self.first
    }

    /// Число делений, не меньше двух. М-H-002, п. 5–6.
    #[must_use]
    pub fn count(&self) -> usize {
        self.count
    }

    /// Деления по возрастанию, без накопления шага. М-H-002, п. 5.
    pub fn values(&self) -> impl Iterator<Item = f64> + use<> {
        let step = self.step;
        // |i| < 2⁴⁹ (проверка MAX_EDGE), перевод в f64 точен
        (self.first..).take(self.count).map(move |i| i as f64 * step)
    }

    /// Подписи делений. М-H-003.
    pub fn labels(&self) -> impl Iterator<Item = String> + use<> {
        let step = self.step;
        self.values().map(move |v| decimal::tick_label(v, step))
    }
}

/// Числа ряда 1–2–5·10ⁿ вокруг `raw` по возрастанию, ближайшие f64 к
/// десятичным. Запас вниз — для понижения шага, в обе стороны — потому что у края
/// декады логарифм может ошибиться на единицу. М-H-002, п. 3.
fn series_around(raw: f64) -> Vec<f64> {
    // |lg raw| ≤ 324, приведение точно
    let e = log10(raw).floor() as i32;
    (e - 2..=e + 1).flat_map(|e| [1, 2, 5].map(|digit| decimal10(digit, e))).collect()
}

/// Деления отрезка [a; b] с шагом 1–2–5·10ⁿ. М-H-002.
///
/// `max_ticks` ограничивает шаг, а не число делений: шаг — наименьшее число ряда,
/// при котором (b − a) − 2⁻⁵⁰·max(|a|, |b|) ≤ `max_ticks`·шаг. Допуск покрывает
/// округление концов и разности. Если делений выходит меньше двух, берётся
/// предыдущее число ряда. При b ≤ a отрезок расширяется вправо.
///
/// # Errors
/// [`Error::NotFinite`]; [`Error::RangeHigh`] — размах больше предела f64;
/// [`Error::AxisTooNarrow`] — размах так мал рядом с |a|, |b| (или с низом
/// диапазона f64), что деления не различить. Оси, прошедшие Apply и FitAll
/// (размах не меньше 2⁻⁴⁰ от модуля), при `max_ticks` ≤ 100 сюда не попадают.
pub fn nice_ticks(a: f64, b: f64, max_ticks: u32) -> Result<Ticks> {
    if !a.is_finite() || !b.is_finite() {
        return Err(Error::NotFinite);
    }
    let b = if b <= a { a + ldexp(a.abs(), -40).max(1.0) } else { b };
    let (span, limit) = (b - a, f64::from(max_ticks.max(1)));
    if !span.is_finite() {
        return Err(Error::RangeHigh);
    }
    if span / limit < MIN_RAW_STEP {
        return Err(Error::AxisTooNarrow);
    }
    let slack = ldexp(a.abs().max(b.abs()), -50);
    let series = series_around(span / limit);
    // последнее число ряда не меньше raw, поэтому место находится всегда
    let Some(start) = series.iter().position(|&s| span - slack <= limit * s) else {
        return Err(Error::RangeHigh);
    };
    for &step in series[..=start].iter().rev() {
        let edge = EDGE + slack / step;
        if edge > MAX_EDGE {
            break;
        }
        let first = (a / step - edge).ceil();
        let last = (b / step + edge).floor();
        // оба номера по модулю меньше 2⁴⁹, их разность порядка max_ticks
        let count = (last - first + 1.0).max(0.0) as usize;
        if count >= MIN_TICKS {
            return Ok(Ticks { step, first: first as i64, count });
        }
    }
    Err(Error::AxisTooNarrow)
}

/// Подпись деления v на оси с шагом `step`. М-H-003, Fmt.
///
/// # Errors
/// [`Error::NotFinite`]; [`Error::AxisStep`] — шаг не положителен.
pub fn tick_label(v: f64, step: f64) -> Result<String> {
    if !v.is_finite() || !step.is_finite() {
        return Err(Error::NotFinite);
    }
    if step <= 0.0 {
        return Err(Error::AxisStep);
    }
    Ok(decimal::tick_label(v, step))
}

#[cfg(test)]
mod tests;
