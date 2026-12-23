//! Естественный кубический сплайн и таблица декады курсора ЛАЧХ (М-H-016).

use crate::error::{Error, Result};
use crate::math::{LN_10, exponent, ldexp, ln};

/// Естественный кубический сплайн: S″ на краях равна нулю. М-H-016.
///
/// Узлы хранятся умноженными на степени двойки, чтобы наибольшие |x| и |y| были
/// порядка единицы: h² и h³ тогда не выходят за диапазон f64. Формулы однородны,
/// поэтому на обычных данных масштаб не меняет ни одного бита.
#[derive(Clone, Debug, PartialEq)]
pub struct NaturalSpline {
    x: Vec<f64>,
    y: Vec<f64>,
    /// Вторые производные в узлах, в том же масштабе.
    m: Vec<f64>,
    /// Двоичные порядки: истинные x и y — это x·2^kx и y·2^ky.
    kx: i32,
    ky: i32,
}

/// Числа, умноженные на 2⁻ᵏ, и сам k: наибольший модуль попадает в [1; 2).
fn normalize(v: Vec<f64>) -> (Vec<f64>, i32) {
    let top = v.iter().fold(0.0, |t: f64, x| t.max(x.abs()));
    let k = exponent(top).unwrap_or(0);
    (v.into_iter().map(|x| ldexp(x, -k)).collect(), k)
}

impl NaturalSpline {
    /// Сплайн по узлам: прогонка в порядке действий М-H-016, п. 1–3.
    ///
    /// # Errors
    /// [`Error::LengthMismatch`]; [`Error::NotFinite`];
    /// [`Error::SplineNodes`] — узлов меньше двух или x не возрастают строго;
    /// [`Error::RangeLow`] — шаг в 2¹⁰⁰⁰ раз меньше наибольшего |x|;
    /// [`Error::RangeHigh`] — наклон между узлами не представим.
    pub fn new(x: Vec<f64>, y: Vec<f64>) -> Result<Self> {
        Self::rounded(x, y, |v| v)
    }

    /// Прогонка, в которой каждое присваивание проходит через `r`: у 1.1 это
    /// округление до Single.
    fn rounded(x: Vec<f64>, y: Vec<f64>, r: fn(f64) -> f64) -> Result<Self> {
        let n = x.len();
        if n != y.len() {
            return Err(Error::LengthMismatch);
        }
        if !x.iter().chain(&y).all(|v| v.is_finite()) {
            return Err(Error::NotFinite);
        }
        if n < 2 || x.windows(2).any(|w| w[0] >= w[1]) {
            return Err(Error::SplineNodes);
        }
        let ((x, kx), (y, ky)) = (normalize(x), normalize(y));
        if x.windows(2).any(|w| w[0] >= w[1]) {
            return Err(Error::RangeLow);
        }
        let (mut d1, mut d2) = (vec![0.0; n], vec![0.0; n]);
        let mut h = r(x[1] - x[0]);
        let mut s = r((y[1] - y[0]) / h);
        for i in 1..n - 1 {
            let (hp, sp) = (h, s);
            h = r(x[i + 1] - x[i]);
            s = r((y[i + 1] - y[i]) / h);
            d1[i] = r(h / (h + hp));
            d2[i] = r((s - sp) * 6.0 / (h + hp));
        }
        for i in 1..n - 1 {
            let t = r(1.0 - d1[i]);
            let w = r(1.0 / (d1[i - 1] * t + 2.0));
            d1[i] = r(-d1[i] * w);
            d2[i] = r((d2[i] - d2[i - 1] * t) * w);
        }
        let mut m = vec![0.0; n];
        for i in (1..n - 1).rev() {
            m[i] = r(d1[i] * m[i + 1] + d2[i]);
        }
        if !m.iter().all(|v| v.is_finite()) {
            return Err(Error::RangeHigh);
        }
        Ok(Self { x, y, m, kx, ky })
    }

    /// Значение S(t). На правом конце — значение в последнем узле. М-H-016, п. 4.
    ///
    /// # Errors
    /// [`Error::OutOfDomain`] — t вне отрезка узлов (в том числе NaN);
    /// [`Error::RangeHigh`] — значение не представимо в f64.
    pub fn eval(&self, t: f64) -> Result<f64> {
        let t = ldexp(t, -self.kx);
        let last = self.x.len() - 1;
        if !(self.x[0] <= t && t <= self.x[last]) {
            return Err(Error::OutOfDomain);
        }
        // k: x[k] ≤ t < x[k+1]; для правого конца — последний отрезок
        let k = self.x.partition_point(|&v| v <= t).clamp(1, last) - 1;
        let (a, b, h) = (t - self.x[k], self.x[k + 1] - t, self.x[k + 1] - self.x[k]);
        let (m0, m1) = (self.m[k], self.m[k + 1]);
        let cubic = (m0 * (b * b * b) + m1 * (a * a * a)) / (6.0 * h);
        let square = h * h / 6.0;
        let linear = (self.y[k] - m0 * square) * b + (self.y[k + 1] - m1 * square) * a;
        let value = ldexp(cubic + linear / h, self.ky);
        if value.is_finite() { Ok(value) } else { Err(Error::RangeHigh) }
    }
}

/// Наибольшее число пикселей на декаду. М-H-016, п. 5.
pub const MAX_PIXELS_PER_DECADE: u32 = 1000;

/// Таблица декады `LahT[p]` ≈ 10^(p/q), p = 0…q: сплайн через узлы
/// (Round(lg i·q), i), i = 1…10. Основной режим, f64. М-H-016.
///
/// Отличие от точной степени — свойство метода 1.1 (до 0,0126 в середине), а не
/// ошибка счёта.
///
/// # Errors
/// [`Error::SplineNodes`] — q больше 1000 или так мало, что узлы сливаются.
pub fn decade_table(q: u32) -> Result<Vec<f64>> {
    tabulate(q, |v| v)
}

/// Та же таблица с прогонкой в Single — режим совместимости 1.1. М-H-016.
///
/// # Errors
/// Как у [`decade_table`].
pub fn decade_table_single(q: u32) -> Result<Vec<f32>> {
    // сужение до Single — суть метода 1.1
    let t = tabulate(q, |v| f64::from(v as f32))?;
    Ok(t.into_iter().map(|v| v as f32).collect())
}

fn tabulate(q: u32, r: fn(f64) -> f64) -> Result<Vec<f64>> {
    if q == 0 || q > MAX_PIXELS_PER_DECADE {
        return Err(Error::SplineNodes);
    }
    let digits = || (1..=10).map(f64::from);
    let x = digits().map(|i| (ln(i) * f64::from(q) / LN_10).round_ties_even()).collect();
    let spline = NaturalSpline::rounded(x, digits().collect(), r)?;
    let mut table = (0..q).map(|p| spline.eval(p.into()).map(r)).collect::<Result<Vec<_>>>()?;
    // правый край задан присваиванием (М-H-016, п. 4)
    table.push(10.0);
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} {b}");
    }

    #[test]
    fn m_h_016_main_mode() {
        let t = decade_table(100).unwrap();
        assert_eq!(t.len(), 101);
        assert_eq!((t[0], t[100]), (1.0, 10.0));
        close(t[50], 3.149_654_057, 5e-10);
        close(t[30], 2.0, 1e-15);
        close(t[10], 1.291_280, 5e-7);
        // Ошибка метода относительно 10^0,5.
        close(3.162_277_660_168_379_5 - t[50], 0.0126, 5e-5);
        let t = decade_table(45).unwrap();
        close(t[22], 3.143_946, 5e-7);
        assert_eq!((t[0], t[45]), (1.0, 10.0));
        let t = decade_table(200).unwrap();
        close(t[100], 3.179_780, 5e-7);
        assert_eq!((t[0], t[200]), (1.0, 10.0));
    }

    #[test]
    fn m_h_016_single_mode() {
        let s = decade_table_single(100).unwrap();
        close(f64::from(s[50]), 3.149_654, 5e-7);
        close(f64::from(s[10]), 1.291_280, 5e-7);
        assert_eq!((s[0], s[30], s[100]), (1.0, 2.0, 10.0));
        // Прогонка в Single отличается от f64 не больше допуска спецификации.
        for q in [45, 100, 200, 266, 1000] {
            let d = decade_table(q).unwrap();
            let s = decade_table_single(q).unwrap();
            let worst = d.iter().zip(&s).map(|(a, &b)| (a / f64::from(b) - 1.0).abs());
            let worst = worst.fold(0.0, f64::max);
            assert!(worst > 1e-8 && worst < 1.9e-6, "q = {q}: {worst:e}");
        }
    }

    #[test]
    fn m_h_016_size_limits() {
        assert!(decade_table(1000).is_ok());
        for q in [0, 1, 10, 1001, u32::MAX] {
            assert_eq!(decade_table(q), Err(Error::SplineNodes), "{q}");
            assert_eq!(decade_table_single(q), Err(Error::SplineNodes), "{q}");
        }
    }

    #[test]
    fn hand_computed_three_nodes() {
        // Узлы (0; 0), (1; 1), (2; 0): M₁ = −3, S(1/2) = 11/16.
        let s = NaturalSpline::new(vec![0.0, 1.0, 2.0], vec![0.0, 1.0, 0.0]).unwrap();
        // масштаб x — 2: M₁·h² не меняется
        assert_eq!((s.m.as_slice(), s.kx, s.ky), (&[0.0, -12.0, 0.0][..], 1, 0));
        assert_eq!(s.eval(0.5), Ok(0.6875));
        assert_eq!(s.eval(1.5), Ok(0.6875));
        assert_eq!(s.eval(1.0), Ok(1.0));
        assert_eq!(s.eval(2.0), Ok(0.0));
        assert_eq!(s.eval(0.0), Ok(0.0));
        // Неравные шаги 1 и 3: 2(h₀+h₁)M₁ = 6(s₁ − s₀), M₁ = 6(−1/3 − 1)/8 = −1.
        let s = NaturalSpline::new(vec![0.0, 1.0, 4.0], vec![0.0, 1.0, 0.0]).unwrap();
        close(s.m[1], -16.0, 1e-14);
        // Прямая воспроизводится точно, в том числе по двум узлам.
        let s = NaturalSpline::new(vec![0.0, 2.0], vec![1.0, 5.0]).unwrap();
        assert_eq!(s.eval(0.5), Ok(2.0));
    }

    #[test]
    fn four_nodes_satisfy_the_system() {
        let (x, y) = (vec![-2.0, -1.0, 1.0, 2.0], vec![1.0, 2.0, 0.0, 5.0]);
        let s = NaturalSpline::new(x.clone(), y.clone()).unwrap();
        // истинные производные: m·2^(ky − 2kx) = m·2²⁻²
        assert_eq!((s.kx, s.ky), (1, 2));
        for i in 1..3 {
            let (h0, h1) = (x[i] - x[i - 1], x[i + 1] - x[i]);
            let lhs = h0 * s.m[i - 1] + 2.0 * (h0 + h1) * s.m[i] + h1 * s.m[i + 1];
            let rhs = 6.0 * ((y[i + 1] - y[i]) / h1 - (y[i] - y[i - 1]) / h0);
            close(lhs, rhs, 1e-13);
        }
    }

    #[test]
    fn extreme_scales_stay_finite() {
        // Раньше — Ok(NaN) или бесконечность: h³ и h² выходили за диапазон.
        let half = |x: &[f64], y: &[f64], t: f64| {
            NaturalSpline::new(x.to_vec(), y.to_vec()).and_then(|s| s.eval(t))
        };
        assert_eq!(half(&[0.0, 1e110], &[0.0, 1.0], 5e109), Ok(0.5));
        assert_eq!(half(&[-1e308, 1e308], &[0.0, 1.0], 0.0), Ok(0.5));
        assert_eq!(half(&[0.0, 1e-200], &[0.0, 1.0], 5e-201), Ok(0.5));
        assert_eq!(half(&[0.0, 5e-324], &[0.0, 1.0], 5e-324), Ok(1.0));
        let (low, high) = (f64::MIN, f64::MAX);
        assert_eq!(half(&[0.0, 1.0], &[low, high], 0.5), Ok(0.0));
        assert_eq!(half(&[0.0, 1.0, 2.0], &[0.0, 1e300, 0.0], 0.5), Ok(0.6875e300));
        // Выброс сплайна над узлами больше предела f64.
        assert_eq!(
            half(&[0.0, 1.0, 2.0, 3.0], &[low, high, high, low], 1.5),
            Err(Error::RangeHigh)
        );
        // Шаг неразличим рядом с размахом; наклон не представим.
        assert_eq!(half(&[0.0, 1e-20, 1e308], &[0.0; 3], 1.0), Err(Error::RangeLow));
        assert_eq!(half(&[0.0, 1e-308, 1.0], &[0.0, 1.0, 0.0], 0.5), Err(Error::RangeHigh));
    }

    #[test]
    fn rejects_bad_input() {
        let new = |x: &[f64], y: &[f64]| NaturalSpline::new(x.to_vec(), y.to_vec());
        assert_eq!(new(&[0.0], &[1.0]), Err(Error::SplineNodes));
        assert_eq!(new(&[], &[]), Err(Error::SplineNodes));
        assert_eq!(new(&[0.0, 0.0], &[1.0, 2.0]), Err(Error::SplineNodes));
        assert_eq!(new(&[0.0, 1.0], &[1.0]), Err(Error::LengthMismatch));
        assert_eq!(new(&[0.0, f64::NAN], &[1.0, 2.0]), Err(Error::NotFinite));
        assert_eq!(new(&[0.0, 1.0], &[1.0, f64::INFINITY]), Err(Error::NotFinite));
        let s = new(&[0.0, 1.0], &[1.0, 2.0]).unwrap();
        for t in [-0.1, 1.1, f64::NAN] {
            assert_eq!(s.eval(t), Err(Error::OutOfDomain));
        }
    }
}
