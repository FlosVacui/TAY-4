//! Double-double без FMA (М-B-040): число как точная сумма двух f64.
//!
//! Операторы `+ − × ÷` — быстрые, для внутренних циклов: они не следят за
//! краями диапазона. Сборка многочленов берёт проверенные [`Dd::checked_mul`]
//! и [`Dd::checked_add`]: те масштабируют операнды и отказывают вместо
//! молчаливой потери точности.

use core::ops::{Add, Div, Mul, Neg, Sub};

use crate::error::{Error, Result};
use crate::math::{exponent, ldexp};

/// Наименьший двоичный порядок произведения, при котором младшее слово
/// `TwoProd` ещё точно: 2⁻⁹⁶⁹ (М-B-040, п. 4).
const MIN_PRODUCT_EXPONENT: i32 = -969;

/// Границы середины диапазона, 2⁻⁴⁰⁰ и 2⁴⁰⁰: произведение таких чисел и все его
/// части далеки от обоих краёв, масштаб операндов ничего не меняет.
const SAFE_LOW: f64 = f64::from_bits((1023 - 400) << 52);
const SAFE_HIGH: f64 = f64::from_bits((1023 + 400) << 52);

/// Множитель разбиения Вельткампа 2²⁷ + 1.
const SPLITTER: f64 = 134_217_729.0;

/// Точная сумма (Кнут): `a + b = s + e`, `s` — округлённая сумма. М-B-040, п. 2.
#[inline]
#[must_use]
pub fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    (s, (a - (s - bb)) + (b - bb))
}

/// Точная сумма при |a| ≥ |b| или a = 0 (Деккер). М-B-040, п. 2.
#[inline]
#[must_use]
pub fn quick_two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    (s, b - (s - a))
}

/// Разбиение Вельткампа: `a = hi + lo`, в каждой части не больше 26 бит.
/// М-B-040, п. 2. При |a| > 2⁹⁹⁶ переполняется.
#[inline]
#[must_use]
pub fn split(a: f64) -> (f64, f64) {
    let t = SPLITTER * a;
    let hi = t - (t - a);
    (hi, a - hi)
}

/// Точное произведение без FMA (Деккер): `a·b = p + e`. М-B-040, п. 2.
///
/// Точно, если разбиение не переполняется, а |a·b| ≥ 2⁻⁹⁶⁹. На краях
/// диапазона нужен [`two_prod_scaled`].
#[inline]
#[must_use]
pub fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    let (ah, al) = split(a);
    let (bh, bl) = split(b);
    (p, ((ah * bh - p) + ah * bl + al * bh) + al * bl)
}

/// Точное произведение с масштабом операндов к [1; 2). М-B-040, п. 3–4.
///
/// # Errors
/// [`Error::RangeLow`] — произведение ненулевых чисел по модулю меньше 2⁻⁹⁶⁹;
/// [`Error::RangeHigh`] — переполнение; [`Error::NotFinite`] — NaN или
/// бесконечность на входе.
pub fn two_prod_scaled(a: f64, b: f64) -> Result<(f64, f64)> {
    if !a.is_finite() || !b.is_finite() {
        return Err(Error::NotFinite);
    }
    let (Some(ka), Some(kb)) = (exponent(a), exponent(b)) else {
        return Ok((0.0, 0.0));
    };
    let (p, e) = two_prod(ldexp(a, -ka), ldexp(b, -kb));
    rescale(Dd { hi: p, lo: e }, ka + kb).map(|x| (x.hi, x.lo))
}

/// `x·2^k` с проверкой диапазона М-B-040, п. 4 и 7. `x.hi` порядка единицы.
fn rescale(x: Dd, k: i32) -> Result<Dd> {
    let Some(kx) = exponent(x.hi) else { return Ok(Dd::ZERO) };
    if k + kx < MIN_PRODUCT_EXPONENT {
        return Err(Error::RangeLow);
    }
    let r = Dd { hi: ldexp(x.hi, k), lo: ldexp(x.lo, k) };
    if r.hi.is_finite() { Ok(r) } else { Err(Error::RangeHigh) }
}

/// Число double-double: точная сумма `hi + lo`, где `hi` — эта сумма,
/// округлённая до f64.
///
/// Относительная ошибка одной операции — не больше 5u² ≈ 2⁻¹⁰³·⁷ у умножения
/// (Joldes, Muller, Popescu, 2017; здесь нет FMA и члена lo·lo) и не больше
/// 4u² = 2⁻¹⁰⁴ у сложения, деления и умножения на f64. У суммы с f64 граница —
/// относительно слагаемых. [`crate::U_DD`] — не граница операции, а единица для
/// допусков.
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct Dd {
    // Порядок полей важен: сравнение нормализованных чисел лексикографическое.
    hi: f64,
    lo: f64,
}

impl Dd {
    /// Ноль.
    pub const ZERO: Self = Self { hi: 0.0, lo: 0.0 };
    /// Единица.
    pub const ONE: Self = Self { hi: 1.0, lo: 0.0 };

    /// Пара, уже нормализованная: |lo| ≤ ulp(hi)/2. Для таблиц констант.
    pub(crate) const fn raw(hi: f64, lo: f64) -> Self {
        Self { hi, lo }
    }

    /// Точная сумма двух f64. М-B-040, п. 2.
    #[inline]
    #[must_use]
    pub fn from_sum(a: f64, b: f64) -> Self {
        let (hi, lo) = two_sum(a, b);
        Self { hi, lo }
    }

    /// Точное произведение двух f64 вдали от краёв диапазона. М-B-040, п. 2.
    #[inline]
    #[must_use]
    pub fn from_prod(a: f64, b: f64) -> Self {
        let (hi, lo) = two_prod(a, b);
        Self { hi, lo }
    }

    /// Старшее слово — ближайшее f64 к значению.
    #[inline]
    #[must_use]
    pub const fn hi(self) -> f64 {
        self.hi
    }

    /// Младшее слово — остаток.
    #[inline]
    #[must_use]
    pub const fn lo(self) -> f64 {
        self.lo
    }

    /// Округление до f64. М-B-040, п. 8.
    #[inline]
    #[must_use]
    pub const fn to_f64(self) -> f64 {
        self.hi
    }

    /// Точный ноль?
    #[inline]
    #[must_use]
    pub fn is_zero(self) -> bool {
        self.hi == 0.0
    }

    /// Оба слова конечны?
    #[inline]
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.hi.is_finite() && self.lo.is_finite()
    }

    /// Модуль.
    #[inline]
    #[must_use]
    pub fn abs(self) -> Self {
        if self.hi < 0.0 { -self } else { self }
    }

    /// `self·2^k`; точно, пока оба слова остаются в нормальном диапазоне.
    #[inline]
    #[must_use]
    pub fn ldexp(self, k: i32) -> Self {
        Self { hi: ldexp(self.hi, k), lo: ldexp(self.lo, k) }
    }

    /// Сумма с проверкой на переполнение. М-B-040, п. 7.
    ///
    /// # Errors
    /// [`Error::NotFinite`] — NaN или бесконечность на входе;
    /// [`Error::RangeHigh`] — сумма не представима.
    pub fn checked_add(self, b: Self) -> Result<Self> {
        if !self.is_finite() || !b.is_finite() {
            return Err(Error::NotFinite);
        }
        let s = self + b;
        if s.is_finite() { Ok(s) } else { Err(Error::RangeHigh) }
    }

    /// Произведение с масштабом и проверкой диапазона. М-B-040, п. 3, 4, 7.
    ///
    /// # Errors
    /// Как у [`two_prod_scaled`].
    pub fn checked_mul(self, b: Self) -> Result<Self> {
        // Частый случай без масштаба; биты те же
        if self.is_mid_range() && b.is_mid_range() {
            return Ok(self * b);
        }
        self.checked_scaled(b, |x, y| x * y, 1)
    }

    /// Частное с масштабом и проверкой диапазона. М-B-040, п. 1, 3, 4, 7.
    ///
    /// # Errors
    /// [`Error::DivisionByZero`]; остальное — как у [`two_prod_scaled`].
    pub fn checked_div(self, b: Self) -> Result<Self> {
        if b.is_zero() {
            return Err(Error::DivisionByZero);
        }
        self.checked_scaled(b, |x, y| x / y, -1)
    }

    /// Оба слова внутри [2⁻⁴⁰⁰; 2⁴⁰⁰] по модулю; младшее может быть нулём.
    #[inline]
    fn is_mid_range(self) -> bool {
        let lo = self.lo.abs();
        (SAFE_LOW..=SAFE_HIGH).contains(&self.hi.abs()) && (lo == 0.0 || lo >= SAFE_LOW)
    }

    /// Операция над мантиссами с порядком `k_a + sign·k_b`.
    fn checked_scaled(self, b: Self, op: fn(Self, Self) -> Self, sign: i32) -> Result<Self> {
        if !self.is_finite() || !b.is_finite() {
            return Err(Error::NotFinite);
        }
        let (Some(ka), Some(kb)) = (exponent(self.hi), exponent(b.hi)) else {
            return Ok(Self::ZERO);
        };
        rescale(op(self.ldexp(-ka), b.ldexp(-kb)), ka + sign * kb)
    }
}

impl From<f64> for Dd {
    #[inline]
    fn from(x: f64) -> Self {
        Self { hi: x, lo: 0.0 }
    }
}

impl Neg for Dd {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self { hi: -self.hi, lo: -self.lo }
    }
}

impl Add for Dd {
    type Output = Self;
    /// Сложение с относительной ошибкой результата, а не слагаемых:
    /// две TwoSum и две нормализации.
    #[inline]
    fn add(self, b: Self) -> Self {
        let (s, e) = two_sum(self.hi, b.hi);
        let (t, f) = two_sum(self.lo, b.lo);
        let (s, e) = quick_two_sum(s, e + t);
        let (hi, lo) = quick_two_sum(s, e + f);
        Self { hi, lo }
    }
}

impl Add<f64> for Dd {
    type Output = Self;
    #[inline]
    fn add(self, b: f64) -> Self {
        let (s, e) = two_sum(self.hi, b);
        let (hi, lo) = quick_two_sum(s, e + self.lo);
        Self { hi, lo }
    }
}

impl Sub for Dd {
    type Output = Self;
    #[inline]
    fn sub(self, b: Self) -> Self {
        self + (-b)
    }
}

impl Mul for Dd {
    type Output = Self;
    #[inline]
    fn mul(self, b: Self) -> Self {
        let (p, e) = two_prod(self.hi, b.hi);
        let (hi, lo) = quick_two_sum(p, e + (self.hi * b.lo + self.lo * b.hi));
        Self { hi, lo }
    }
}

impl Mul<f64> for Dd {
    type Output = Self;
    #[inline]
    fn mul(self, b: f64) -> Self {
        let (p, e) = two_prod(self.hi, b);
        let (hi, lo) = quick_two_sum(p, e + self.lo * b);
        Self { hi, lo }
    }
}

impl Div for Dd {
    type Output = Self;
    /// Деление столбиком: три цифры частного по f64.
    #[inline]
    fn div(self, b: Self) -> Self {
        let q1 = self.hi / b.hi;
        let r = self - b * q1;
        let q2 = r.hi / b.hi;
        let r = r - b * q2;
        let q3 = r.hi / b.hi;
        let (hi, lo) = quick_two_sum(q1, q2);
        Self { hi, lo } + q3
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0x1.fffffffffffffp+511 — ближайшее f64 ниже 2⁵¹².
    const NEAR_2_512: f64 = f64::from_bits(0x5FEF_FFFF_FFFF_FFFF);

    #[test]
    fn m_b_040_square_near_2_512() {
        // Без масштаба старшие части дают 2¹⁰²⁴ и младшее слово портится.
        assert!(!two_prod(NEAR_2_512, NEAR_2_512).1.is_finite());
        for (a, b, sign) in [
            (NEAR_2_512, NEAR_2_512, 1.0),
            (-NEAR_2_512, NEAR_2_512, -1.0),
            (-NEAR_2_512, -NEAR_2_512, 1.0),
        ] {
            let (p, e) = two_prod_scaled(a, b).unwrap();
            assert_eq!(p, sign * f64::from_bits(0x7FEF_FFFF_FFFF_FFFE));
            assert_eq!(e, sign * ldexp(1.0, 918));
        }
    }

    #[test]
    fn m_b_040_product_1e301_1e_5() {
        let (p, e) = two_prod_scaled(1e301, 1e-5).unwrap();
        assert_eq!(p, 1.000_000_000_000_000_2e296);
        assert!((e / -2.856_148_226e279 - 1.0).abs() < 1e-9, "{e:e}");
    }

    #[test]
    fn m_b_040_low_limit() {
        assert!(two_prod_scaled(1e-145, 1e-145).is_ok());
        for a in [1e-146, 1e-150, 1e-155, 1e-160] {
            assert_eq!(two_prod_scaled(a, a), Err(Error::RangeLow), "{a:e}");
        }
        // Ровно 2⁻⁹⁶⁹ — ещё допустимо, вдвое меньше — отказ.
        assert_eq!(two_prod_scaled(ldexp(1.0, -969), 1.0), Ok((ldexp(1.0, -969), 0.0)));
        assert_eq!(two_prod_scaled(ldexp(1.0, -485), ldexp(1.0, -485)), Err(Error::RangeLow));
        // Произведение субнормального на большое — внутри диапазона.
        assert_eq!(
            two_prod_scaled(ldexp(1.0, -1074), ldexp(1.0, 1000)),
            Ok((ldexp(1.0, -74), 0.0))
        );
    }

    #[test]
    fn m_b_040_overflow_zero_and_non_finite() {
        assert_eq!(two_prod_scaled(1e200, 1e200), Err(Error::RangeHigh));
        assert_eq!(two_prod_scaled(0.0, 1e-300), Ok((0.0, 0.0)));
        assert_eq!(two_prod_scaled(1e300, -0.0), Ok((0.0, 0.0)));
        for bad in [f64::NAN, f64::INFINITY] {
            assert_eq!(two_prod_scaled(bad, 0.0), Err(Error::NotFinite));
            assert_eq!(two_prod_scaled(1.0, bad), Err(Error::NotFinite));
        }
        let max = Dd::from(f64::MAX);
        assert_eq!(max.checked_add(max), Err(Error::RangeHigh));
        assert_eq!(max.checked_mul(Dd::from(2.0)), Err(Error::RangeHigh));
        assert_eq!(Dd::from(f64::NAN).checked_mul(Dd::ONE), Err(Error::NotFinite));
        assert_eq!(Dd::ONE.checked_div(Dd::ZERO), Err(Error::DivisionByZero));
        assert_eq!(Dd::ONE.checked_div(Dd::from(f64::INFINITY)), Err(Error::NotFinite));
        assert_eq!(Dd::ZERO.checked_div(max), Ok(Dd::ZERO));
        assert_eq!(Dd::from(1e-200).checked_div(Dd::from(1e200)), Err(Error::RangeLow));
        assert_eq!(max.checked_div(max), Ok(Dd::ONE));
    }

    #[test]
    fn checked_mul_shortcut_keeps_bits() {
        // Короткий путь и путь с масштабом — одни и те же биты, у краёв тоже
        let mut s = 1_u64;
        let mut next = || {
            s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            s ^ (s >> 29)
        };
        let bits = |x: Result<Dd>| x.map(|x| (x.hi.to_bits(), x.lo.to_bits()));
        let (mut short, mut long) = (0, 0);
        for i in 0..200_000_u64 {
            let mut number = || {
                let m = f64::from_bits((next() >> 12) | (1023 << 52));
                let span = if i % 2 == 0 { 820 } else { 60 };
                let hi = ldexp(
                    if next() & 1 == 0 { m } else { -m },
                    (next() % span) as i32 - (span / 2) as i32,
                );
                let lo = if next() % 4 == 0 { 0.0 } else { hi * 1e-17 * (m - 1.5) };
                Dd::from_sum(hi, lo)
            };
            let (a, b) = (number(), number());
            let scaled = a.checked_scaled(b, |x, y| x * y, 1);
            assert_eq!(bits(a.checked_mul(b)), bits(scaled), "{a:?} · {b:?}");
            if a.is_mid_range() && b.is_mid_range() { short += 1 } else { long += 1 }
        }
        assert!(short > 100_000 && long > 1000, "{short}, {long}");
        // Сами границы и нули
        for x in [SAFE_LOW, SAFE_LOW.next_down(), SAFE_HIGH, SAFE_HIGH.next_up(), 0.0, -0.0] {
            for y in [1.0, -3.0, SAFE_LOW, SAFE_HIGH] {
                let (a, b) = (Dd::from(x), Dd::from(y));
                let scaled = a.checked_scaled(b, |x, y| x * y, 1);
                assert_eq!(bits(a.checked_mul(b)), bits(scaled), "{x:e} · {y:e}");
            }
        }
    }

    #[test]
    fn one_third() {
        let t = Dd::ONE / Dd::from(3.0);
        assert_eq!((t.hi(), t.lo()), (0.333_333_333_333_333_3, 1.850_371_707_708_594e-17));
        let back = t * 3.0 - Dd::ONE;
        assert!(back.abs().to_f64() <= crate::U_DD);
    }

    #[test]
    fn cancellation_keeps_low_words() {
        // (1 + 2⁻⁸⁰) − 1 = 2⁻⁸⁰ точно.
        let x = Dd::from_sum(1.0, ldexp(1.0, -80));
        assert_eq!(x - Dd::ONE, Dd::from(ldexp(1.0, -80)));
        assert_eq!(x + -1.0, Dd::from(ldexp(1.0, -80)));
        assert_eq!(Dd::from_prod(3.0, 0.5), Dd::from(1.5));
    }

    #[test]
    fn order_and_abs() {
        let tiny = ldexp(1.0, -80);
        assert!(Dd::from_sum(1.0, tiny) > Dd::ONE);
        assert!(Dd::from_sum(1.0, -tiny) < Dd::ONE);
        assert_eq!(Dd::from_sum(-1.0, tiny).abs(), Dd::from_sum(1.0, -tiny));
        assert_eq!(Dd::from(2.0).abs(), Dd::from(2.0));
        assert!(Dd::ZERO.is_zero() && !Dd::ONE.is_zero());
        assert_eq!(Dd::from_sum(1.0, tiny).ldexp(3), Dd::from_sum(8.0, 8.0 * tiny));
        assert_eq!(Dd::from_sum(1.0, tiny).to_f64(), 1.0);
    }
}
