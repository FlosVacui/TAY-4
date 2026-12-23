//! Многочлен с мажорантой: правило «неотличимо от нуля» (М-B-003), степень
//! (М-B-060) и сокращение общего p (М-B-061).

use super::Poly;
use crate::EPS_ZERO;
use crate::dd::Dd;
use crate::error::{Error, Result};

/// Сумма неотличима от нуля: |s| ≤ ε₀·Σ|tᵢ|, ε₀ = 2⁻⁴⁹. М-B-003.
///
/// `majorant` — сумма модулей слагаемых. Если сумма или мажоранта — NaN или
/// бесконечность, ответ — «нет»: такое число нулём не объявляется.
#[must_use]
pub fn is_negligible(sum: Dd, majorant: f64) -> bool {
    majorant.is_finite() && sum.abs() <= Dd::from(EPS_ZERO * majorant)
}

/// Запас на округление при проверке M ≥ |a|: у мажоранты, собранной в f64 за
/// 2¹² действий, относительная ошибка меньше.
const MAJORANT_SLACK: f64 = 1.0 + f64::EPSILON * 4096.0;

/// Многочлен в double-double и мажоранта его коэффициентов. М-B-040, п. 6.
///
/// Мажоранта Mₖ — та же формула по модулям: она показывает, из каких по
/// величине слагаемых собран коэффициент. Без неё шум округления не отличить
/// от малого, но настоящего коэффициента.
#[derive(Clone, Debug, PartialEq)]
pub struct Bounded {
    p: Poly<Dd>,
    m: Poly<f64>,
}

impl From<Poly<Dd>> for Bounded {
    /// Коэффициенты без сокращений: Mₖ = |aₖ|. М-B-040, п. 6.
    fn from(p: Poly<Dd>) -> Self {
        let m = Poly { c: p.c.iter().map(|x| x.abs().to_f64()).collect() };
        Self { p, m }
    }
}

impl From<&Poly<f64>> for Bounded {
    fn from(p: &Poly<f64>) -> Self {
        p.to_dd().into()
    }
}

impl Bounded {
    /// Многочлен с заданной мажорантой: коэффициенты, которые сами были
    /// суммами (тип 2, М-B-011). М-B-040, п. 6.
    ///
    /// # Errors
    /// [`Error::LengthMismatch`] — длины различаются; [`Error::OutOfDomain`] —
    /// мажоранта меньше модуля коэффициента (с запасом 2⁻⁴⁰ на округление):
    /// такой коэффициент был бы ошибочно принят за ноль или за настоящий.
    pub fn new(p: Poly<Dd>, majorant: Poly<f64>) -> Result<Self> {
        if p.degree() != majorant.degree() {
            return Err(Error::LengthMismatch);
        }
        // У верной мажоранты |a| ≤ M; отрицательная не проходит тоже.
        let covers = |(a, &m): (&Dd, &f64)| a.abs().to_f64() <= m * MAJORANT_SLACK;
        if !p.c.iter().zip(&majorant.c).all(covers) {
            return Err(Error::OutOfDomain);
        }
        Ok(Self { p, m: majorant })
    }

    /// Многочлен. М-B-040, п. 8.
    #[must_use]
    pub fn poly(&self) -> &Poly<Dd> {
        &self.p
    }

    /// Мажоранта коэффициентов, по убыванию степеней. М-B-040, п. 6.
    #[must_use]
    pub fn majorant(&self) -> &[f64] {
        &self.m.c
    }

    /// Формальная степень. М-B-001.
    #[must_use]
    pub fn degree(&self) -> usize {
        self.p.degree()
    }

    /// Произведение вместе с мажорантой. М-B-002, М-B-040.
    ///
    /// # Errors
    /// Отказы диапазона М-B-040, п. 4 и 7 — у значения или у мажоранты.
    pub fn mul(&self, b: &Self) -> Result<Self> {
        Ok(Self { p: self.p.mul(&b.p)?, m: self.m.mul(&b.m)? })
    }

    /// Произведение слева направо. М-B-035, М-B-040.
    ///
    /// # Errors
    /// Как у [`Bounded::mul`].
    pub fn product(factors: &[&Self]) -> Result<Self> {
        let mut it = factors.iter();
        let first = it.next().map_or_else(|| Poly::one().into(), |&f| f.clone());
        it.try_fold(first, |acc, f| acc.mul(f))
    }

    /// Сумма вместе с мажорантой. М-B-003, М-B-040.
    ///
    /// # Errors
    /// [`Error::RangeHigh`] при переполнении.
    pub fn add(&self, b: &Self) -> Result<Self> {
        Ok(Self { p: self.p.add(&b.p)?, m: self.m.add(&b.m)? })
    }

    /// Обратный знак; мажоранта та же.
    #[must_use]
    pub fn neg(&self) -> Self {
        Self { p: self.p.neg(), m: self.m.clone() }
    }

    /// Без ведущих точных нулей, вместе с мажорантой. Сравнение точное: шум
    /// сначала убирает [`Bounded::flush_noise`]. М-B-004.
    #[must_use]
    pub fn trim(&self) -> Self {
        self.drop_leading(self.p.leading_zeros())
    }

    /// Дополнение ведущими нулями до степени `degree`; их мажоранта — ноль.
    /// М-B-005.
    ///
    /// # Errors
    /// Как у [`Poly::pad_to`].
    pub fn pad_to(&self, degree: usize) -> Result<Self> {
        Ok(Self { p: self.p.pad_to(degree)?, m: self.m.pad_to(degree)? })
    }

    /// Все коэффициенты, неотличимые от нуля, заменены точным нулём; степень и
    /// мажоранта прежние. Если неотличимы все, результат — канонический `[0]`.
    /// М-B-003; М-B-011, п. 1; М-B-015; М-D-003, п. 1.
    ///
    /// Мажоранта остаётся: она и дальше говорит, из чего собран коэффициент.
    #[must_use]
    pub fn flush_noise(&self) -> Self {
        if self.is_zero() {
            return Poly::zero().into();
        }
        let clean = |k: usize| if self.negligible(k) { Dd::ZERO } else { self.p.c[k] };
        Self { p: Poly { c: (0..=self.degree()).map(clean).collect() }, m: self.m.clone() }
    }

    /// Без первых `lead` коэффициентов.
    fn drop_leading(&self, lead: usize) -> Self {
        Self { p: Poly { c: self.p.c[lead..].to_vec() }, m: Poly { c: self.m.c[lead..].to_vec() } }
    }

    /// Коэффициент k неотличим от нуля? М-B-003.
    fn negligible(&self, k: usize) -> bool {
        is_negligible(self.p.c[k], self.m.c[k])
    }

    /// Все коэффициенты неотличимы от нуля? М-B-060, п. 1; М-B-061, п. 1.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        (0..=self.degree()).all(|k| self.negligible(k))
    }

    /// Многочлен действительной степени: старшие коэффициенты, неотличимые от
    /// нуля, отброшены. Нулевой многочлен — `[0]`. М-B-060.
    #[must_use]
    pub fn reduce_degree(&self) -> Self {
        // Сначала — все коэффициенты: иначе от нулевого многочлена остался бы
        // шум в свободном члене (М-B-060, п. 1).
        if self.is_zero() {
            return Poly::zero().into();
        }
        let lead = (0..self.degree()).find(|&k| !self.negligible(k)).unwrap_or(self.degree());
        self.drop_leading(lead)
    }

    fn constant_negligible(&self) -> bool {
        self.negligible(self.degree())
    }

    fn without_constant(mut self) -> Self {
        self.p.c.pop();
        self.m.c.pop();
        self
    }
}

/// Дробь после сокращения общего множителя p. М-B-061.
#[derive(Clone, Debug, PartialEq)]
pub enum Reduced {
    /// Числитель тождественно нулевой (в CONTROL — MSG-013).
    ZeroNumerator,
    /// Числитель не ноль, а знаменатель тождественно нулевой: дроби нет
    /// (в CONTROL — MSG-011).
    ZeroDenominator,
    /// Дробь без общего множителя p.
    Ratio {
        /// Числитель.
        num: Bounded,
        /// Знаменатель.
        den: Bounded,
        /// Сколько раз сокращён множитель p.
        cancelled: usize,
    },
}

/// Нулевой числитель и сокращение общего p у дроби `num/den`. М-B-061.
///
/// Свободный член берётся у каждого многочлена по его собственной длине:
/// длины могут не совпадать. Исходные многочлены не меняются. У дроби 0/0
/// первым проверяется числитель.
#[must_use]
pub fn reduce_ratio(num: &Bounded, den: &Bounded) -> Reduced {
    if num.is_zero() {
        return Reduced::ZeroNumerator;
    }
    if den.is_zero() {
        return Reduced::ZeroDenominator;
    }
    let (mut num, mut den, mut cancelled) = (num.clone(), den.clone(), 0);
    while num.degree() > 0
        && den.degree() > 0
        && num.constant_negligible()
        && den.constant_negligible()
    {
        num = num.without_constant();
        den = den.without_constant();
        cancelled += 1;
    }
    Reduced::Ratio { num, den, cancelled }
}
