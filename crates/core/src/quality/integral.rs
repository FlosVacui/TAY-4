//! Интегральные оценки I₁ = ∫|e|dt и I₂ = ∫e²dt (М-K-098).

use super::{Indicator, Missing, finite};
use crate::dd::Dd;
use crate::error::{Error, Result};

/// Откуда взяты интегралы. Числа разных источников сравнивать нельзя. М-K-098.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IntegralSource {
    /// Переменные состояния процесса — основной режим.
    States,
    /// Правые прямоугольники — совместимость 1.1.
    Rectangles,
    /// Трапеции по сохранённым точкам — кривая без модели.
    Record,
}

/// I₁ и I₂ на одном горизонте. М-K-098.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Integrals {
    /// ∫|e|dt.
    pub i1: Indicator,
    /// ∫e²dt.
    pub i2: Indicator,
    /// Горизонт T, с. Сравнимы только числа с равными T и источником.
    pub horizon: f64,
    /// Источник.
    pub source: IntegralSource,
}

/// Интегралы, которые процесс посчитал вместе с траекторией. М-K-098, п. 1.
#[must_use]
pub fn integrals_of_state(i1: f64, i2: f64, horizon: f64) -> Integrals {
    Integrals { i1: finite(i1), i2: finite(i2), horizon, source: IntegralSource::States }
}

/// Интегралы сохранённой кривой — трапеции по всем её точкам. М-K-098, п. 3.
///
/// `e` — ошибка f − y в тех же точках. Берутся и обе точки скачка: у отрезка
/// между ними нулевая длина, а соседние отрезки получают свои пределы. По одним
/// узлам скачок внутри шага h дал бы ошибку до h/2 от своей высоты.
///
/// # Errors
/// [`Error::LengthMismatch`] — длины столбцов разные.
pub fn integrals_of_record(t: &[f64], e: &[f64]) -> Result<Integrals> {
    if t.len() != e.len() {
        return Err(Error::LengthMismatch);
    }
    let horizon = t.last().copied().filter(|t| t.is_finite()).unwrap_or(0.0);
    let (i1, i2) = match trapezoids(t, e) {
        Ok((i1, i2)) => (finite(i1), finite(i2)),
        Err(reason) => (Err(reason), Err(reason)),
    };
    Ok(Integrals { i1, i2, horizon, source: IntegralSource::Record })
}

fn trapezoids(t: &[f64], e: &[f64]) -> Indicator<(f64, f64)> {
    let (Some(first), Some(last), 2..) = (t.first(), t.last(), t.len()) else {
        return Err(Missing::TooFewPoints);
    };
    if !t.iter().chain(e).all(|x| x.is_finite()) {
        return Err(Missing::NotFinite);
    }
    if first == last || t.windows(2).any(|w| w[1] < w[0]) {
        return Err(Missing::TimeNotIncreasing);
    }
    let (mut i1, mut i2) = (Dd::ZERO, Dd::ZERO);
    for (t, e) in t.windows(2).zip(e.windows(2)) {
        let half = (t[1] - t[0]) / 2.0;
        for e in [e[0].abs(), e[1].abs()] {
            // порядок (|e|·h)·|e|: сам квадрат мог бы переполниться
            let area = e * half;
            i1 = i1 + area;
            i2 = i2 + area * e;
        }
    }
    Ok((i1.to_f64(), i2.to_f64()))
}
