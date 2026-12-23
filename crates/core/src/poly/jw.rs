//! Значение многочлена в jω с отдельным двоичным порядком (М-B-006).

use super::Poly;
use crate::complex::{Complex, ComplexDd};
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::math::{LOG10_2, exponent, hypot, ldexp, log10};

/// Дальше этой разности порядков меньшее слагаемое не влияет на double-double.
const NEGLIGIBLE_SHIFT: i64 = 220;

/// Комплексное число m·2ᵉ: мантисса в double-double и целый порядок. М-B-006.
///
/// max(|re|, |im|) мантиссы лежит в [1/2; 1); у нуля мантисса и порядок — нули.
/// Порядок отдельный, потому что (p+1)⁶⁰ при ω = 10⁶ больше предела f64.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scaled {
    m: ComplexDd,
    e: i32,
}

/// Предел модуля двоичного порядка [`Scaled`]: 2³⁰. Наибольший порядок у
/// значения системы порядка 60 — около 6·10⁴.
const MAX_EXPONENT: i64 = 1 << 30;

impl Scaled {
    /// Ноль.
    pub const ZERO: Self = Self { m: ComplexDd::ZERO, e: 0 };

    /// Число m·2ᵉ, приведённое к нормальному виду. М-B-006.
    ///
    /// # Errors
    /// [`Error::NotFinite`] — мантисса не конечна; [`Error::RangeHigh`],
    /// [`Error::RangeLow`] — порядок результата по модулю больше 2³⁰.
    pub fn new(m: ComplexDd, e: i32) -> Result<Self> {
        if m.is_finite() { Self::normalized(m, e.into()) } else { Err(Error::NotFinite) }
    }

    /// Мантисса конечна. Порядок считается в i64: переполнения нет, а выход за
    /// предел — отказ, одинаковый в отладке и релизе.
    fn normalized(m: ComplexDd, e: i64) -> Result<Self> {
        let top = m.re.hi().abs().max(m.im.hi().abs());
        let Some(k) = exponent(top) else { return Ok(Self::ZERO) };
        let k = k + 1;
        let e = e + i64::from(k);
        if e > MAX_EXPONENT {
            return Err(Error::RangeHigh);
        }
        if e < -MAX_EXPONENT {
            return Err(Error::RangeLow);
        }
        // |e| ≤ 2³⁰, приведение точно
        Ok(Self { m: Self::shift(m, -k), e: e as i32 })
    }

    fn shift(m: ComplexDd, k: i32) -> ComplexDd {
        ComplexDd::new(m.re.ldexp(k), m.im.ldexp(k))
    }

    /// Мантисса. М-B-006.
    #[must_use]
    pub fn mantissa(&self) -> ComplexDd {
        self.m
    }

    /// Двоичный порядок, по модулю не больше 2³⁰. М-B-006.
    #[must_use]
    pub fn exponent(&self) -> i32 {
        self.e
    }

    /// Точный ноль? Ноль в пределах шума распознаёт [`ScaledSum`].
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.m == ComplexDd::ZERO
    }

    /// Сумма: меньшее слагаемое сдвигается к большему порядку. М-B-006.
    ///
    /// # Errors
    /// [`Error::RangeHigh`], [`Error::RangeLow`] — порядок вне предела.
    pub fn add(&self, b: &Self) -> Result<Self> {
        if self.is_zero() {
            return Ok(*b);
        }
        if b.is_zero() {
            return Ok(*self);
        }
        let (big, small) = if self.e >= b.e { (self, b) } else { (b, self) };
        // разность порядков не больше 2³¹ — в i32 не помещается
        let d = i64::from(big.e) - i64::from(small.e);
        if d > NEGLIGIBLE_SHIFT {
            return Ok(*big);
        }
        Self::normalized(big.m + Self::shift(small.m, -(d as i32)), big.e.into())
    }

    /// Произведение: мантиссы перемножаются, порядки складываются. М-B-006.
    ///
    /// # Errors
    /// [`Error::RangeHigh`], [`Error::RangeLow`] — порядок вне предела.
    pub fn mul(&self, b: &Self) -> Result<Self> {
        Self::normalized(self.m * b.m, i64::from(self.e) + i64::from(b.e))
    }

    /// Частное. М-B-006.
    ///
    /// # Errors
    /// [`Error::DivisionByZero`] — делитель ноль; [`Error::RangeHigh`],
    /// [`Error::RangeLow`] — порядок вне предела.
    pub fn div(&self, b: &Self) -> Result<Self> {
        if b.is_zero() {
            return Err(Error::DivisionByZero);
        }
        Self::normalized(self.m / b.m, i64::from(self.e) - i64::from(b.e))
    }

    /// lg|z|; у нуля — −∞. М-B-006.
    #[must_use]
    pub fn log10_abs(&self) -> f64 {
        let m = self.m.to_f64();
        let a = hypot(m.re, m.im);
        // В пределах f64 — один логарифм: у |z| ≈ 1 сумма lg m + e·lg 2
        // потеряла бы относительную точность.
        if self.e.abs() < 1000 {
            log10(ldexp(a, self.e))
        } else {
            log10(a) + f64::from(self.e) * LOG10_2
        }
    }

    /// Аргумент в (−π; π], рад. М-B-006.
    #[must_use]
    pub fn arg(&self) -> f64 {
        self.m.arg()
    }

    /// Значение в f64: только для показа и сверки. М-B-006.
    ///
    /// Часть меньше 2⁻¹⁰⁷⁵ становится нулём, часть меньше 2⁻¹⁰²² теряет биты —
    /// это обычное округление до f64, не отказ. Точный ноль отличает
    /// [`Scaled::is_zero`], модуль и фаза берутся из [`Scaled::log10_abs`] и
    /// [`Scaled::arg`].
    ///
    /// # Errors
    /// [`Error::RangeHigh`], если значение больше предела f64.
    pub fn to_complex(&self) -> Result<Complex> {
        let m = self.m.to_f64();
        let z = Complex::new(ldexp(m.re, self.e), ldexp(m.im, self.e));
        if z.is_finite() { Ok(z) } else { Err(Error::RangeHigh) }
    }
}

/// Сумма значений в одной точке jω вместе с суммой модулей слагаемых: по ней
/// решается, отличима ли сумма от нуля (знаменатели Φ и Wраз, числитель W_x).
/// М-B-051, М-B-003.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaledSum {
    value: Scaled,
    /// Σ|tᵢ|; вещественное неотрицательное.
    majorant: Scaled,
}

impl From<Scaled> for ScaledSum {
    /// Одно слагаемое: мажоранта — его модуль. М-B-051.
    fn from(value: Scaled) -> Self {
        // модуль мантиссы лежит в [1/2; √2]: порядок растёт не больше чем на
        // единицу, а предел есть у следующего действия
        let m = value.m.abs();
        let majorant = Scaled { m: ComplexDd::new(m.into(), Dd::ZERO), e: value.e };
        Self { value, majorant }
    }
}

impl ScaledSum {
    /// Сумма вместе с мажорантой. М-B-051.
    ///
    /// # Errors
    /// Как у [`Scaled::add`].
    pub fn add(&self, b: &Self) -> Result<Self> {
        let (value, majorant) = (self.value.add(&b.value)?, self.majorant.add(&b.majorant)?);
        Ok(Self { value, majorant })
    }

    /// Значение суммы. М-B-051.
    #[must_use]
    pub fn value(&self) -> &Scaled {
        &self.value
    }

    /// Сумма неотличима от нуля: |S| ≤ ε₀·Σ|tᵢ|, ε₀ = 2⁻⁴⁹. М-B-051, М-B-003.
    #[must_use]
    pub fn is_negligible(&self) -> bool {
        if self.value.is_zero() {
            return true;
        }
        // |S|·2^(e_S − e_M + 49) ≤ M; при разности от 2 левая часть уже больше
        let d = i64::from(self.value.e) - i64::from(self.majorant.e) + 49;
        d < 2 && ldexp(self.value.m.abs(), d.max(-1000) as i32) <= self.majorant.m.re.to_f64()
    }
}

/// Многочлен, подготовленный для счёта на многих частотах: мантиссы и порядки
/// коэффициентов. М-B-006.
#[derive(Clone, Debug)]
pub struct JwPoly {
    c: Vec<Scaled>,
}

impl From<&Poly<Dd>> for JwPoly {
    fn from(p: &Poly<Dd>) -> Self {
        let split = |&a: &Dd| {
            let k = exponent(a.hi()).map_or(0, |k| k + 1);
            Scaled { m: ComplexDd::new(a.ldexp(-k), Dd::ZERO), e: k }
        };
        Self { c: p.c.iter().map(split).collect() }
    }
}

impl JwPoly {
    /// Значение в точке jω: Горнер в double-double, после каждого шага
    /// мантисса приводится к [1/2; 1). М-B-006.
    ///
    /// # Errors
    /// [`Error::NotFinite`], если частота — NaN или бесконечность. Порядок за
    /// предел не выходит: при степени до 10⁴ он меньше 2²⁵.
    pub fn at(&self, omega: f64) -> Result<Scaled> {
        if !omega.is_finite() {
            return Err(Error::NotFinite);
        }
        let ew = exponent(omega).unwrap_or(0);
        let w = ldexp(omega, -ew);
        let step = |z: Scaled, a: &Scaled| -> Result<Scaled> {
            // jω·(re + j·im) = −ω·im + j·ω·re
            let m = ComplexDd::new(z.m.im * -w, z.m.re * w);
            Scaled::normalized(m, i64::from(z.e) + i64::from(ew))?.add(a)
        };
        self.c.iter().try_fold(Scaled::ZERO, step)
    }
}
