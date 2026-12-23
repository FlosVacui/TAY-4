//! Многочлены в f64, double-double и точных дробях (М-B-001…006, 060, 061).
//!
//! Коэффициенты хранятся по убыванию степеней: индекс 0 — старший.
//! [`Poly`] — просто многочлен. [`Bounded`] — многочлен в double-double вместе
//! с мажорантой коэффициентов: по ней решается, какой коэффициент неотличим от
//! нуля. [`JwPoly`] — тот же многочлен, подготовленный для счёта в jω.

mod bounded;
mod jw;

pub use bounded::{Bounded, Reduced, is_negligible, reduce_ratio};
pub use dashu_ratio::RBig;
pub use jw::{JwPoly, Scaled, ScaledSum};

use dashu_base::Approximation;

use crate::dd::Dd;
use crate::error::{Error, Result};

/// Наибольшая степень многочлена. Системы CONTROL ограничены порядком 60, а
/// промежуточные многочлены формул — 240; предел защищает от случайно огромной
/// степени, на которой не хватит памяти.
pub const MAX_DEGREE: usize = 10_000;

/// Коэффициент многочлена: f64, [`Dd`] или точная дробь [`RBig`].
///
/// Сложение и умножение возвращают отказ вместо бесконечности или молчаливой
/// потери точности внизу диапазона. Закрыт от внешних реализаций.
pub trait Coeff: crate::sealed::Sealed + Clone + PartialEq {
    /// Ноль.
    fn zero() -> Self;
    /// Единица.
    fn one() -> Self;
    /// Точный ноль?
    fn is_zero(&self) -> bool;
    /// Конечное число?
    fn is_finite(&self) -> bool;
    /// Сумма.
    ///
    /// # Errors
    /// [`Error::RangeHigh`] при переполнении, [`Error::NotFinite`] при NaN или
    /// бесконечности на входе.
    fn try_add(&self, b: &Self) -> Result<Self>;
    /// Произведение.
    ///
    /// # Errors
    /// [`Error::RangeHigh`] при переполнении; [`Error::RangeLow`], если
    /// произведение ненулевых чисел по модулю меньше 2⁻⁹⁶⁹ (М-B-040, п. 4 и 6;
    /// граница одна у f64 и double-double); [`Error::NotFinite`].
    fn try_mul(&self, b: &Self) -> Result<Self>;
    /// Смена знака.
    #[must_use]
    fn negate(&self) -> Self;
}

/// 2⁻⁹⁶⁹: ниже неё младшее слово `TwoProd` теряет точность, а порог нуля
/// ε₀·M подходит к субнормальным числам. М-B-040, п. 4 и 6.
const MIN_PRODUCT: f64 = f64::from_bits((1023 - 969) << 52);

impl Coeff for f64 {
    fn zero() -> Self {
        0.0
    }
    fn one() -> Self {
        1.0
    }
    fn is_zero(&self) -> bool {
        *self == 0.0
    }
    fn is_finite(&self) -> bool {
        Self::is_finite(*self)
    }
    fn try_add(&self, b: &Self) -> Result<Self> {
        if !self.is_finite() || !b.is_finite() {
            return Err(Error::NotFinite);
        }
        let s = self + b;
        if s.is_finite() { Ok(s) } else { Err(Error::RangeHigh) }
    }
    fn try_mul(&self, b: &Self) -> Result<Self> {
        if !self.is_finite() || !b.is_finite() {
            return Err(Error::NotFinite);
        }
        let p = self * b;
        if !p.is_finite() {
            Err(Error::RangeHigh)
        } else if p.abs() < MIN_PRODUCT && *self != 0.0 && *b != 0.0 {
            Err(Error::RangeLow)
        } else {
            Ok(p)
        }
    }
    fn negate(&self) -> Self {
        -self
    }
}

impl Coeff for Dd {
    fn zero() -> Self {
        Self::ZERO
    }
    fn one() -> Self {
        Self::ONE
    }
    fn is_zero(&self) -> bool {
        Self::is_zero(*self)
    }
    fn is_finite(&self) -> bool {
        Self::is_finite(*self)
    }
    fn try_add(&self, b: &Self) -> Result<Self> {
        self.checked_add(*b)
    }
    fn try_mul(&self, b: &Self) -> Result<Self> {
        self.checked_mul(*b)
    }
    fn negate(&self) -> Self {
        -*self
    }
}

impl Coeff for RBig {
    fn zero() -> Self {
        Self::ZERO
    }
    fn one() -> Self {
        Self::ONE
    }
    fn is_zero(&self) -> bool {
        self == &Self::ZERO
    }
    fn is_finite(&self) -> bool {
        true
    }
    fn try_add(&self, b: &Self) -> Result<Self> {
        Ok(self + b)
    }
    fn try_mul(&self, b: &Self) -> Result<Self> {
        Ok(self * b)
    }
    fn negate(&self) -> Self {
        -self.clone()
    }
}

/// Многочлен a₀pᵐ + a₁pᵐ⁻¹ + … + aₘ. М-B-001.
///
/// Коэффициентов всегда хотя бы один, все конечны. Нулевой многочлен — `[0]`;
/// ведущие нули допустимы (выровненный числитель, М-B-005), убирает их
/// [`Poly::trim`].
#[derive(Clone, Debug, PartialEq)]
pub struct Poly<T> {
    c: Vec<T>,
}

impl<T: Coeff> Poly<T> {
    /// Многочлен из коэффициентов по убыванию степеней. М-B-001.
    ///
    /// # Errors
    /// [`Error::EmptyPolynomial`] — массив пуст; [`Error::NotFinite`] — среди
    /// коэффициентов есть NaN или бесконечность; [`Error::DegreeTooHigh`] —
    /// степень больше [`MAX_DEGREE`].
    pub fn new(coeffs: Vec<T>) -> Result<Self> {
        if coeffs.is_empty() {
            return Err(Error::EmptyPolynomial);
        }
        if coeffs.len() - 1 > MAX_DEGREE {
            return Err(Error::DegreeTooHigh);
        }
        if !coeffs.iter().all(Coeff::is_finite) {
            return Err(Error::NotFinite);
        }
        Ok(Self { c: coeffs })
    }

    /// Нулевой многочлен `[0]`. М-B-001.
    #[must_use]
    pub fn zero() -> Self {
        Self { c: vec![T::zero()] }
    }

    /// Единица `[1]`. М-B-001.
    #[must_use]
    pub fn one() -> Self {
        Self { c: vec![T::one()] }
    }

    /// Коэффициенты по убыванию степеней. М-B-001.
    #[must_use]
    pub fn coeffs(&self) -> &[T] {
        &self.c
    }

    /// Формальная степень: длина массива без единицы. М-B-001.
    #[must_use]
    pub fn degree(&self) -> usize {
        self.c.len() - 1
    }

    /// Все коэффициенты — точные нули? М-B-004.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.c.iter().all(Coeff::is_zero)
    }

    /// Произведение: свёртка коэффициентов. М-B-002.
    ///
    /// # Errors
    /// Отказы диапазона из [`Coeff`]: М-B-040, п. 4 и 7;
    /// [`Error::DegreeTooHigh`] — степень больше [`MAX_DEGREE`].
    pub fn mul(&self, b: &Self) -> Result<Self> {
        let degree = self.degree() + b.degree();
        if degree > MAX_DEGREE {
            return Err(Error::DegreeTooHigh);
        }
        let mut r = vec![T::zero(); degree + 1];
        for (i, x) in self.c.iter().enumerate() {
            for (s, y) in r[i..].iter_mut().zip(&b.c) {
                *s = s.try_add(&x.try_mul(y)?)?;
            }
        }
        Ok(Self { c: r })
    }

    /// Произведение многочленов слева направо: порядок задаёт биты
    /// (М-B-035). Пустой список даёт единицу. М-B-002.
    ///
    /// # Errors
    /// Как у [`Poly::mul`].
    pub fn product(factors: &[Self]) -> Result<Self> {
        let mut it = factors.iter();
        let first = it.next().cloned().unwrap_or_else(Self::one);
        it.try_fold(first, |acc, f| acc.mul(f))
    }

    /// Сумма с выравниванием по младшим степеням. М-B-003.
    ///
    /// Ведущие нули, возникшие при сокращении, остаются: решение «ноль или
    /// нет» принимает [`Bounded`].
    ///
    /// # Errors
    /// [`Error::RangeHigh`] при переполнении.
    pub fn add(&self, b: &Self) -> Result<Self> {
        let (long, short) = if self.c.len() >= b.c.len() { (self, b) } else { (b, self) };
        let mut c = long.c.clone();
        let shift = c.len() - short.c.len();
        for (s, y) in c[shift..].iter_mut().zip(&short.c) {
            *s = s.try_add(y)?;
        }
        Ok(Self { c })
    }

    /// Многочлен с обратным знаком.
    #[must_use]
    pub fn neg(&self) -> Self {
        Self { c: self.c.iter().map(Coeff::negate).collect() }
    }

    /// Число ведущих точных нулей; у нулевого многочлена последний остаётся.
    fn leading_zeros(&self) -> usize {
        self.c.iter().position(|x| !x.is_zero()).unwrap_or(self.degree())
    }

    /// Без ведущих точных нулей; нулевой многочлен — `[0]`. М-B-004.
    #[must_use]
    pub fn trim(&self) -> Self {
        Self { c: self.c[self.leading_zeros()..].to_vec() }
    }

    /// Дополнение ведущими нулями до степени `degree`. М-B-005.
    ///
    /// # Errors
    /// [`Error::LengthMismatch`], если степень уже больше;
    /// [`Error::DegreeTooHigh`], если `degree` больше [`MAX_DEGREE`].
    pub fn pad_to(&self, degree: usize) -> Result<Self> {
        if degree > MAX_DEGREE {
            return Err(Error::DegreeTooHigh);
        }
        let extra = degree.checked_sub(self.degree()).ok_or(Error::LengthMismatch)?;
        let mut c = vec![T::zero(); extra];
        c.extend_from_slice(&self.c);
        Ok(Self { c })
    }

    /// Значение в точке x схемой Горнера. Внутренний блок: значения в p = 0 и
    /// проверки; для jω есть [`JwPoly`] (М-B-006).
    ///
    /// # Errors
    /// Отказы диапазона из [`Coeff`].
    pub fn eval(&self, x: &T) -> Result<T> {
        self.c.iter().try_fold(T::zero(), |s, a| s.try_mul(x)?.try_add(a))
    }
}

impl Poly<f64> {
    /// Те же коэффициенты в double-double, точно. М-B-040, п. 2.
    #[must_use]
    pub fn to_dd(&self) -> Poly<Dd> {
        Poly { c: self.c.iter().map(|&x| x.into()).collect() }
    }
}

impl Poly<Dd> {
    /// Коэффициенты, округлённые до f64: для показа. М-B-040, п. 8.
    #[must_use]
    pub fn to_f64(&self) -> Poly<f64> {
        Poly { c: self.c.iter().map(|x| x.to_f64()).collect() }
    }

    /// Точные дроби: hi + lo без потерь (вход точного Рауса, М-D-008).
    #[must_use]
    pub fn to_exact(&self) -> Poly<RBig> {
        Poly { c: self.c.iter().map(|x| exact(x.hi()) + exact(x.lo())).collect() }
    }
}

impl Poly<RBig> {
    /// Точный многочлен из f64. Внутренний блок: эталон в тестах и вход Рауса.
    ///
    /// # Errors
    /// Как у [`Poly::new`].
    pub fn from_f64(coeffs: &[f64]) -> Result<Self> {
        if !coeffs.iter().all(|x| x.is_finite()) {
            return Err(Error::NotFinite);
        }
        Self::new(coeffs.iter().map(|&x| exact(x)).collect())
    }

    /// Ближайшие double-double: сначала верно округлённое старшее слово, затем
    /// верно округлённый остаток. М-B-040, п. 8.
    ///
    /// # Errors
    /// [`Error::RangeHigh`] и [`Error::RangeLow`], если коэффициент вне
    /// диапазона М-B-040.
    pub fn to_dd(&self) -> Result<Poly<Dd>> {
        self.c.iter().map(round_dd).collect::<Result<_>>().map(|c| Poly { c })
    }
}

/// Точная дробь из конечного f64.
pub(crate) fn exact(x: f64) -> RBig {
    // отказ возможен только у NaN и бесконечности, а Poly их не хранит
    RBig::try_from(x).unwrap_or(RBig::ZERO)
}

pub(crate) fn nearest(x: &RBig) -> f64 {
    match x.to_f64() {
        Approximation::Exact(v) | Approximation::Inexact(v, _) => v,
    }
}

pub(crate) fn round_dd(x: &RBig) -> Result<Dd> {
    let hi = nearest(x);
    if !hi.is_finite() {
        return Err(Error::RangeHigh);
    }
    if !x.is_zero() && crate::math::exponent(hi).is_none_or(|e| e < -969) {
        return Err(Error::RangeLow);
    }
    Ok(Dd::from_sum(hi, nearest(&(x - exact(hi)))))
}

#[cfg(test)]
mod tests;
