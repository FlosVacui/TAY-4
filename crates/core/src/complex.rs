//! Комплексные числа: f64 и double-double. Без FMA и без функций ОС.
//!
//! Внутренний блок: на нём стоят значения в jω (М-B-006) и корни (`c_roots.md`).

use core::ops::{Add, Div, Mul, Neg, Sub};

use crate::dd::Dd;
use crate::math::{atan2, hypot};

/// Вещественное поле под комплексным числом: f64 или [`Dd`]. Закрыт от внешних
/// реализаций.
pub trait Real:
    crate::sealed::Sealed
    + Copy
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
{
    /// Ноль.
    const ZERO: Self;
    /// Единица.
    const ONE: Self;
    /// Округление до f64.
    fn approx(self) -> f64;
    /// Смена знака.
    fn negate(self) -> Self;
    /// Конечно? У [`Dd`] проверяются оба слова: разбиение Вельткампа при
    /// переполнении портит только младшее.
    fn finite(self) -> bool;
}

impl Real for f64 {
    const ZERO: Self = 0.0;
    const ONE: Self = 1.0;
    #[inline]
    fn approx(self) -> f64 {
        self
    }
    #[inline]
    fn negate(self) -> Self {
        -self
    }
    #[inline]
    fn finite(self) -> bool {
        self.is_finite()
    }
}

impl Real for Dd {
    const ZERO: Self = Self::ZERO;
    const ONE: Self = Self::ONE;
    #[inline]
    fn approx(self) -> f64 {
        self.to_f64()
    }
    #[inline]
    fn negate(self) -> Self {
        -self
    }
    #[inline]
    fn finite(self) -> bool {
        self.is_finite()
    }
}

/// Комплексное число re + j·im.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cx<T> {
    /// Вещественная часть.
    pub re: T,
    /// Мнимая часть.
    pub im: T,
}

/// Комплексное f64.
pub type Complex = Cx<f64>;
/// Комплексное double-double.
pub type ComplexDd = Cx<Dd>;

impl<T: Real> Cx<T> {
    /// Ноль.
    pub const ZERO: Self = Self { re: T::ZERO, im: T::ZERO };
    /// Единица.
    pub const ONE: Self = Self { re: T::ONE, im: T::ZERO };

    /// Число по частям.
    #[inline]
    #[must_use]
    pub const fn new(re: T, im: T) -> Self {
        Self { re, im }
    }

    /// Сопряжённое.
    #[inline]
    #[must_use]
    pub fn conj(self) -> Self {
        Self::new(self.re, self.im.negate())
    }

    /// Округление частей до f64.
    #[inline]
    #[must_use]
    pub fn to_f64(self) -> Complex {
        Cx::new(self.re.approx(), self.im.approx())
    }

    /// Модуль в f64, ошибка около 1 ULP (по замеру — до 1,08).
    #[must_use]
    pub fn abs(self) -> f64 {
        let z = self.to_f64();
        let q = z.re * z.re + z.im * z.im;
        // sqrt задана IEEE 754 точно; у краёв диапазона — hypot с масштабом
        if (1e-290..1e300).contains(&q) { q.sqrt() } else { hypot(z.re, z.im) }
    }

    /// Аргумент в (−π; π], рад.
    #[inline]
    #[must_use]
    pub fn arg(self) -> f64 {
        atan2(self.im.approx(), self.re.approx())
    }

    /// Обе части конечны?
    #[inline]
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.re.finite() && self.im.finite()
    }
}

impl From<Complex> for ComplexDd {
    #[inline]
    fn from(z: Complex) -> Self {
        Self::new(z.re.into(), z.im.into())
    }
}

impl<T: Real> Neg for Cx<T> {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::new(self.re.negate(), self.im.negate())
    }
}

impl<T: Real> Add for Cx<T> {
    type Output = Self;
    #[inline]
    fn add(self, b: Self) -> Self {
        Self::new(self.re + b.re, self.im + b.im)
    }
}

impl<T: Real> Sub for Cx<T> {
    type Output = Self;
    #[inline]
    fn sub(self, b: Self) -> Self {
        Self::new(self.re - b.re, self.im - b.im)
    }
}

impl<T: Real> Mul for Cx<T> {
    type Output = Self;
    #[inline]
    fn mul(self, b: Self) -> Self {
        Self::new(self.re * b.re - self.im * b.im, self.re * b.im + self.im * b.re)
    }
}

impl<T: Real> Mul<T> for Cx<T> {
    type Output = Self;
    #[inline]
    fn mul(self, k: T) -> Self {
        Self::new(self.re * k, self.im * k)
    }
}

impl<T: Real> Div for Cx<T> {
    type Output = Self;
    /// Деление по Смиту: без квадрата модуля делителя, поэтому без лишнего
    /// переполнения.
    #[inline]
    fn div(self, b: Self) -> Self {
        if b.re.approx().abs() >= b.im.approx().abs() {
            let r = b.im / b.re;
            let d = b.re + b.im * r;
            Self::new((self.re + self.im * r) / d, (self.im - self.re * r) / d)
        } else {
            let r = b.re / b.im;
            let d = b.re * r + b.im;
            Self::new((self.re * r + self.im) / d, (self.im * r - self.re) / d)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic() {
        let (a, b) = (Complex::new(1.0, 2.0), Complex::new(3.0, -4.0));
        assert_eq!(a + b, Complex::new(4.0, -2.0));
        assert_eq!(a - b, Complex::new(-2.0, 6.0));
        assert_eq!(a * b, Complex::new(11.0, 2.0));
        assert_eq!(a * 2.0, Complex::new(2.0, 4.0));
        assert_eq!(-a, Complex::new(-1.0, -2.0));
        assert_eq!(a.conj(), Complex::new(1.0, -2.0));
        assert_eq!(b.abs(), 5.0);
        assert_eq!(a * Complex::ONE + Complex::ZERO, a);
        assert!(a.is_finite());
        assert!(!Complex::new(1.0, f64::NAN).is_finite());
        assert!(!Complex::new(f64::INFINITY, 1.0).is_finite());
    }

    #[test]
    fn division_both_branches() {
        // (1 + 2j)/(4 − 2j) = 0,5j; (1 + 2j)/(2 + 4j) = 0,5
        let a = Complex::new(1.0, 2.0);
        assert_eq!(a / Complex::new(4.0, -2.0), Complex::new(0.0, 0.5));
        assert_eq!(a / Complex::new(2.0, 4.0), Complex::new(0.5, 0.0));
        assert_eq!(a / Complex::new(-2.0, 4.0), Complex::new(0.3, -0.4));
        // Квадрат модуля делителя вне диапазона f64.
        let big = Complex::new(3e200, 4e200);
        let q = big / big;
        assert!((q.re - 1.0).abs() < 1e-15 && q.im.abs() < 1e-15);
        // То же в double-double: 2/(3 + j) = 0,6 − 0,2j
        let w = ComplexDd::from(Complex::new(2.0, 0.0)) / Complex::new(3.0, 1.0).into();
        let six = Dd::from(3.0) / Dd::from(5.0);
        let two = Dd::from(-1.0) / Dd::from(5.0);
        assert!((w.re - six).abs().to_f64() < crate::U_DD);
        assert!((w.im - two).abs().to_f64() < crate::U_DD);
    }

    #[test]
    fn division_chooses_the_larger_part() {
        // Другая ветвь делила бы на малую часть и дала бы переполнение.
        for (re, im) in [(1e200, 1e-200), (1e-200, 1e200)] {
            let b = Complex::new(re, im);
            assert_eq!(b / b, Complex::ONE, "{re:e} {im:e}");
            let b = ComplexDd::from(Complex::new(re.sqrt(), im.sqrt()));
            assert!((b / b - ComplexDd::ONE).abs() < 1e-30);
        }
    }

    #[test]
    fn low_word_is_checked() {
        // 2¹⁰⁰⁰·1: старшее слово конечно, младшее — NaN.
        let broken = Dd::from_prod(crate::math::ldexp(1.0, 1000), 1.0);
        assert!(broken.hi().is_finite() && !broken.is_finite());
        assert!(!ComplexDd::new(broken, Dd::ZERO).is_finite());
        assert!(!ComplexDd::new(Dd::ZERO, broken).is_finite());
    }

    #[test]
    fn modulus_and_argument() {
        for scale in [1e200, 1e-200] {
            let r = Complex::new(3.0 * scale, -4.0 * scale).abs();
            assert!((r / (5.0 * scale) - 1.0).abs() <= f64::EPSILON, "{r:e}");
        }
        assert_eq!(Complex::ZERO.abs(), 0.0);
        assert_eq!(Complex::new(-1.0, 0.0).arg(), core::f64::consts::PI);
        assert_eq!(Complex::new(0.0, -2.0).arg(), -core::f64::consts::FRAC_PI_2);
        let z = ComplexDd::new(Dd::from_sum(3.0, 1e-20), Dd::from(4.0));
        assert_eq!((-z).conj().to_f64(), Complex::new(-3.0, 4.0));
        assert_eq!(z.abs(), 5.0);
        assert_eq!((z * Dd::from(2.0)).im, Dd::from(8.0));
    }
}
