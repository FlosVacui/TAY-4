//! Кривые окна гармонической линеаризации: сетки и радиус показа (М-K-042).
//!
//! На поиск автоколебаний они не влияют: это только рисунок.

use super::describing::Describing;
use crate::complex::Complex;
use crate::freq::Channel;
use crate::math::exp10;

/// Число амплитуд и частот на кривых. М-K-042.
pub const AMPLITUDES: u32 = 500;
/// Число частот. М-K-042.
pub const FREQUENCIES: u32 = 1200;

/// Точка кривой: параметр и место на плоскости. `z` = `None` — точки нет:
/// кривая рвётся.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanePoint {
    /// Амплитуда a или частота ω.
    pub parameter: f64,
    /// −1/N(a) или W(jω).
    pub z: Option<Complex>,
}

/// Характерный порог закона s: от него отсчитан диапазон амплитуд. М-K-042.
#[must_use]
pub fn threshold_scale(law: &Describing) -> f64 {
    let p = law.law().params();
    let s = match law.law().kind() {
        2 | 5 | 6 => p[1].abs().max(p[2].abs()),
        3 | 4 | 9 | 11 => p[1].abs(),
        8 => (p[1] / p[0]).abs(),
        10 => p[0].abs(),
        12 => {
            // абсциссы таблицы возрастают: крайние — первая и последняя
            let last = (1..p.len() / 2).take_while(|i| p[2 * i] > p[2 * i - 2]).last();
            p[0].abs().max(p[2 * last.unwrap_or(0)].abs())
        }
        _ => 1.0,
    };
    if s < 1e-9 || !s.is_finite() { 1.0 } else { s }
}

/// Кривая −1/N(a): 500 амплитуд от 0,01·s до 10⁴·s равномерно по lg a. М-K-042.
#[must_use]
pub fn gain_curve(law: &Describing) -> Vec<PlanePoint> {
    let s = threshold_scale(law);
    let step = 6.0 / f64::from(AMPLITUDES - 1);
    let point = |k| {
        let a = 0.01 * s * exp10(f64::from(k) * step);
        PlanePoint { parameter: a, z: law.minus_inverse(a) }
    };
    (0..AMPLITUDES).map(point).collect()
}

/// Годограф W(jω): 1200 частот, lg ω от −3 до 3. М-K-042.
#[must_use]
pub fn hodograph(channel: &Channel) -> Vec<PlanePoint> {
    let step = 6.0 / f64::from(FREQUENCIES - 1);
    let point = |k| {
        let omega = exp10(-3.0 + f64::from(k) * step);
        PlanePoint { parameter: omega, z: channel.at(omega).ok().and_then(|p| p.nyquist().ok()) }
    };
    (0..FREQUENCIES).map(point).collect()
}

/// Радиус круга показа вокруг начала: 6 наибольших из медиан модулей двух
/// кривых и не меньше 3|W| в найденных точках. М-K-042.
#[must_use]
pub fn view_radius(gain: &[PlanePoint], hodograph: &[PlanePoint], found: &[Complex]) -> f64 {
    let median = |c: &[PlanePoint]| {
        let mut m: Vec<f64> = c.iter().filter_map(|p| p.z).map(Complex::abs).collect();
        m.sort_by(f64::total_cmp);
        m.get(m.len() / 2).copied().unwrap_or(1.0)
    };
    let base = 6.0 * median(gain).max(median(hodograph));
    found.iter().fold(base, |r, z| r.max(3.0 * z.abs()))
}
