//! Комплексное f64 без FMA и без функций ОС (модуль — libm::hypot).

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct C {
    pub re: f64,
    pub im: f64,
}

impl C {
    pub const ZERO: C = C { re: 0.0, im: 0.0 };
    pub const ONE: C = C { re: 1.0, im: 0.0 };
    #[inline(always)]
    pub const fn new(re: f64, im: f64) -> C {
        C { re, im }
    }
    #[inline(always)]
    pub fn add(self, b: C) -> C {
        C::new(self.re + b.re, self.im + b.im)
    }
    #[inline(always)]
    pub fn sub(self, b: C) -> C {
        C::new(self.re - b.re, self.im - b.im)
    }
    #[inline(always)]
    pub fn mul(self, b: C) -> C {
        C::new(self.re * b.re - self.im * b.im, self.re * b.im + self.im * b.re)
    }
    #[inline(always)]
    pub fn scale(self, s: f64) -> C {
        C::new(self.re * s, self.im * s)
    }
    /// Деление по Смиту.
    #[inline]
    pub fn div(self, b: C) -> C {
        if b.re.abs() >= b.im.abs() {
            let r = b.im / b.re;
            let d = b.re + b.im * r;
            C::new((self.re + self.im * r) / d, (self.im - self.re * r) / d)
        } else {
            let r = b.re / b.im;
            let d = b.re * r + b.im;
            C::new((self.re * r + self.im) / d, (self.im * r - self.re) / d)
        }
    }
    #[inline(always)]
    pub fn inv(self) -> C {
        C::ONE.div(self)
    }
    /// 1/z как conj(z)/|z|² (одно деление); вне безопасного диапазона —
    /// деление по Смиту.
    #[inline(always)]
    pub fn inv_fast(self) -> C {
        let q = self.re * self.re + self.im * self.im;
        if q < 1e300 && q > 1e-290 {
            let r = 1.0 / q;
            C::new(self.re * r, -self.im * r)
        } else {
            self.inv()
        }
    }
    /// |z|: √(re² + im²) — sqrt точна по IEEE 754 на всех платформах;
    /// при переполнении или потере точности внизу — libm::hypot.
    #[inline(always)]
    pub fn abs(self) -> f64 {
        let s = self.re * self.re + self.im * self.im;
        if s < 1e300 && s > 1e-290 { s.sqrt() } else { libm::hypot(self.re, self.im) }
    }
    #[inline(always)]
    pub fn conj(self) -> C {
        C::new(self.re, -self.im)
    }
    #[inline(always)]
    pub fn is_finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }
}
