//! Интервалы с округлением наружу: счёт, по которому поиск доказывает, что
//! решений нет или оно одно (М-K-042).

use crate::complex::Complex;

/// Отрезок [lo; hi]. Края бесконечны, если о числе ничего не известно.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Iv {
    pub(super) lo: f64,
    pub(super) hi: f64,
}

impl Iv {
    pub(super) const ZERO: Self = Self { lo: 0.0, hi: 0.0 };
    pub(super) const ONE: Self = Self { lo: 1.0, hi: 1.0 };
    pub(super) const WHOLE: Self = Self { lo: f64::NEG_INFINITY, hi: f64::INFINITY };

    pub(super) fn point(x: f64) -> Self {
        Self { lo: x, hi: x }
    }

    /// Отрезок, где верны оба конца; NaN — ничего не известно.
    pub(super) fn new(lo: f64, hi: f64) -> Self {
        if lo <= hi { Self { lo, hi } } else { Self::WHOLE }
    }

    /// x ± r.
    pub(super) fn around(x: f64, r: f64) -> Self {
        Self::new((x - r).next_down(), (x + r).next_up())
    }

    /// Расширяет края на 2⁻⁴⁹ доли: ошибка нескольких функций [`crate::math`].
    pub(super) fn padded(self) -> Self {
        let pad = |x: f64| x.abs() * crate::EPS_ZERO;
        Self::new(self.lo - pad(self.lo), self.hi + pad(self.hi))
    }

    fn is_zero(self) -> bool {
        self.lo == 0.0 && self.hi == 0.0
    }

    fn is_finite(self) -> bool {
        self.lo.is_finite() && self.hi.is_finite()
    }

    pub(super) fn has_zero(self) -> bool {
        // NaN на краю — ноль не исключён
        !(self.lo > 0.0 || self.hi < 0.0)
    }

    /// Наибольший модуль.
    pub(super) fn top(self) -> f64 {
        self.lo.abs().max(self.hi.abs())
    }

    /// Наименьший модуль.
    pub(super) fn bottom(self) -> f64 {
        if self.has_zero() { 0.0 } else { self.lo.abs().min(self.hi.abs()) }
    }

    pub(super) fn middle(self) -> f64 {
        0.5 * self.lo + 0.5 * self.hi
    }

    pub(super) fn contains(self, x: f64) -> bool {
        self.lo <= x && x <= self.hi
    }

    /// Внутри `b`, края не касаются.
    pub(super) fn is_inside(self, b: Self) -> bool {
        self.lo > b.lo && self.hi < b.hi
    }

    pub(super) fn hull(self, b: Self) -> Self {
        Self::new(self.lo.min(b.lo), self.hi.max(b.hi))
    }

    /// Общая часть двух границ одного числа.
    pub(super) fn meet(self, b: Self) -> Self {
        Self::new(self.lo.max(b.lo), self.hi.min(b.hi))
    }

    pub(super) fn neg(self) -> Self {
        Self { lo: -self.hi, hi: -self.lo }
    }

    pub(super) fn add(self, b: Self) -> Self {
        // ноль прибавляется точно
        if self.is_zero() {
            return b;
        }
        if b.is_zero() {
            return self;
        }
        Self::new((self.lo + b.lo).next_down(), (self.hi + b.hi).next_up())
    }

    pub(super) fn sub(self, b: Self) -> Self {
        self.add(b.neg())
    }

    pub(super) fn mul(self, b: Self) -> Self {
        if self.is_zero() || b.is_zero() {
            return Self::ZERO;
        }
        if !self.is_finite() || !b.is_finite() {
            return Self::WHOLE;
        }
        let p = [self.lo * b.lo, self.lo * b.hi, self.hi * b.lo, self.hi * b.hi];
        if p.iter().any(|x| !x.is_finite()) {
            return Self::WHOLE;
        }
        let lo = p.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = p.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        Self::new(lo.next_down(), hi.next_up())
    }

    /// Частное; делитель с нулём — ничего не известно.
    pub(super) fn div(self, b: Self) -> Self {
        if b.has_zero() || !b.is_finite() {
            return Self::WHOLE;
        }
        self.mul(Self::new((1.0 / b.hi).next_down(), (1.0 / b.lo).next_up()))
    }
}

/// Прямоугольник на комплексной плоскости.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Civ {
    pub(super) re: Iv,
    pub(super) im: Iv,
}

impl Civ {
    pub(super) const ZERO: Self = Self { re: Iv::ZERO, im: Iv::ZERO };

    /// Круг с центром z и радиусом r.
    pub(super) fn disk(z: Complex, r: f64) -> Self {
        Self { re: Iv::around(z.re, r), im: Iv::around(z.im, r) }
    }

    pub(super) fn point(z: Complex) -> Self {
        Self { re: Iv::point(z.re), im: Iv::point(z.im) }
    }

    pub(super) fn has_zero(self) -> bool {
        self.re.has_zero() && self.im.has_zero()
    }

    pub(super) fn middle(self) -> Complex {
        Complex::new(self.re.middle(), self.im.middle())
    }

    /// Граница модуля сверху.
    pub(super) fn top(self) -> f64 {
        let (x, y) = (self.re.top(), self.im.top());
        // бесконечность не должна стать NaN
        if x.is_finite() && y.is_finite() {
            Complex::new(x, y).abs() * (1.0 + 1e-15)
        } else {
            f64::INFINITY
        }
    }

    /// Граница модуля снизу.
    pub(super) fn bottom(self) -> f64 {
        Complex::new(self.re.bottom(), self.im.bottom()).abs() * (1.0 - 1e-15)
    }

    pub(super) fn add(self, b: Self) -> Self {
        Self { re: self.re.add(b.re), im: self.im.add(b.im) }
    }

    pub(super) fn scale(self, k: Iv) -> Self {
        Self { re: self.re.mul(k), im: self.im.mul(k) }
    }

    pub(super) fn mul(self, b: Self) -> Self {
        Self {
            re: self.re.mul(b.re).sub(self.im.mul(b.im)),
            im: self.re.mul(b.im).add(self.im.mul(b.re)),
        }
    }

    /// Векторное произведение Re a·Im b − Im a·Re b.
    pub(super) fn cross(self, b: Self) -> Iv {
        self.re.mul(b.im).sub(self.im.mul(b.re))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operations_round_outwards() {
        let (a, b) = (Iv::new(-1.0, 2.0), Iv::new(3.0, 5.0));
        let near = |x: Iv, lo: f64, hi: f64| {
            assert!(x.lo < lo && x.lo > lo - 1e-14 && x.hi > hi && x.hi < hi + 1e-14, "{x:?}");
        };
        near(a.add(b), 2.0, 7.0);
        near(a.sub(b), -6.0, -1.0);
        near(a.mul(b), -5.0, 10.0);
        near(a.div(b), -1.0 / 3.0, 2.0 / 3.0);
        assert_eq!((a.top(), a.bottom(), b.bottom(), a.neg().bottom()), (2.0, 0.0, 3.0, 0.0));
        assert_eq!((b.neg().bottom(), b.middle()), (3.0, 4.0));
        assert_eq!(a.hull(b), Iv::new(-1.0, 5.0));
        assert_eq!(a.meet(Iv::new(0.0, 5.0)), Iv::new(0.0, 2.0));
        // третье 0,1 не представимо: истинная сумма внутри
        let s = Iv::point(0.1).add(Iv::point(0.2));
        assert!(s.lo <= 0.3 && s.hi > 0.300_000_000_000_000_04);
        let p = Iv::new(-2.0, 8.0).padded();
        assert!(p.lo < -2.0 && p.lo > -2.1 && p.hi > 8.0 && p.hi < 8.1);
        let r = Iv::around(1.0, 0.5);
        assert!(r.contains(0.5) && r.contains(1.5) && !r.contains(1.6));
    }

    #[test]
    fn zero_is_exact_and_unknown_stays_unknown() {
        let a = Iv::new(-1.0, 2.0);
        assert_eq!((a.add(Iv::ZERO), Iv::ZERO.add(a), a.mul(Iv::ZERO)), (a, a, Iv::ZERO));
        assert_eq!(Iv::ZERO.mul(Iv::WHOLE), Iv::ZERO);
        assert_eq!(
            (Iv::WHOLE.mul(a), Iv::point(1e200).mul(Iv::point(1e200))),
            (Iv::WHOLE, Iv::WHOLE)
        );
        assert_eq!((a.div(a), Iv::ONE.div(Iv::WHOLE)), (Iv::WHOLE, Iv::WHOLE));
        assert_eq!(Iv::ONE.div(Iv::new(1.0, f64::INFINITY)), Iv::WHOLE);
        assert_eq!(Iv::new(f64::NAN, 1.0), Iv::WHOLE);
        assert!(a.has_zero() && Iv::WHOLE.has_zero() && !Iv::new(1.0, 2.0).has_zero());
        assert!(!Iv::new(-2.0, -1.0).has_zero() && Iv::new(0.0, 1.0).has_zero());
        assert!(Iv::new(0.1, 0.9).is_inside(Iv::new(0.0, 1.0)));
        assert!(!Iv::new(0.0, 0.9).is_inside(Iv::new(0.0, 1.0)));
        assert!(!Iv::new(0.1, 1.0).is_inside(Iv::new(0.0, 1.0)));
    }

    #[test]
    fn complex_rectangles() {
        let z = |re, im| Civ::point(Complex::new(re, im));
        let p = z(1.0, 2.0).mul(z(3.0, -1.0));
        assert!((p.middle() - Complex::new(5.0, 5.0)).abs() < 1e-14);
        assert!(p.re.contains(5.0) && p.im.contains(5.0) && !p.has_zero());
        assert!(z(1.0, 2.0).cross(z(3.0, -1.0)).contains(-7.0));
        let d = Civ::disk(Complex::new(3.0, 4.0), 0.5);
        assert!(d.top() > 5.5 && d.top() < 5.8 && d.bottom() < 4.5 && d.bottom() > 4.2);
        assert!(Civ::disk(Complex::new(0.3, 0.4), 0.5).has_zero() && !d.has_zero());
        // ноль исключён хотя бы по одной части
        assert!(!Civ::disk(Complex::new(0.0, 4.0), 0.5).has_zero());
        assert_eq!(Civ { re: Iv::WHOLE, im: Iv::ZERO }.top(), f64::INFINITY);
        assert!(z(1.0, 2.0).scale(Iv::point(2.0)).im.contains(4.0));
    }
}
