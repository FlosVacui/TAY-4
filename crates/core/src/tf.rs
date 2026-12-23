//! Передаточная функция общего вида n(p)/d(p)·e^(−τp): степени, прямой
//! коэффициент, подстановка Паде, множитель запаздывания в jω
//! (М-B-004, М-B-005, М-B-020, М-B-022, М-B-033, М-B-050).

use crate::complex::Complex;
use crate::dd::{Dd, two_prod_scaled};
use crate::error::{Error, Result};
use crate::math::{cos, sin};
use crate::pade::{Delay, PadeOrder, classify_delay, pade_fraction};
use crate::poly::{Bounded, Poly};

/// Передаточная функция с запаздыванием. Старшие коэффициенты обоих
/// многочленов не нули (кроме нулевого числителя `[0]`).
#[derive(Clone, Debug, PartialEq)]
pub struct Tf {
    num: Poly<Dd>,
    den: Poly<Dd>,
    tau: f64,
}

impl Tf {
    /// Дробь из числителя, знаменателя и запаздывания. Точные старшие нули
    /// отбрасываются (М-B-004), |τ| < η считается нулём (М-B-020). Других
    /// сокращений нет.
    ///
    /// # Errors
    /// [`Error::DivisionByZero`] — знаменатель тождественно нулевой;
    /// [`Error::Delay`] — τ ≤ −η; [`Error::NotFinite`].
    pub fn new(num: &Poly<Dd>, den: &Poly<Dd>, tau: f64) -> Result<Self> {
        let tau = match classify_delay(tau)? {
            Delay::None => 0.0,
            Delay::Present(tau) => tau,
            Delay::Negative => return Err(Error::Delay),
        };
        let (num, den) = (num.trim(), den.trim());
        if den.is_zero() {
            return Err(Error::DivisionByZero);
        }
        Ok(Self { num, den, tau })
    }

    /// Числитель. Нулевой — `[0]`.
    #[must_use]
    pub fn num(&self) -> &Poly<Dd> {
        &self.num
    }

    /// Знаменатель.
    #[must_use]
    pub fn den(&self) -> &Poly<Dd> {
        &self.den
    }

    /// Степень знаменателя q — число состояний звена.
    #[must_use]
    pub fn order(&self) -> usize {
        self.den.degree()
    }

    /// Запаздывание τ, с: ноль или не меньше η. М-B-020.
    #[must_use]
    pub fn delay(&self) -> f64 {
        self.tau
    }

    /// Степень числителя не больше степени знаменателя? М-B-030.
    #[must_use]
    pub fn is_proper(&self) -> bool {
        self.num.degree() <= self.den.degree()
    }

    /// Степень числителя меньше степени знаменателя? М-B-030.
    #[must_use]
    pub fn is_strictly_proper(&self) -> bool {
        self.num.degree() < self.den.degree()
    }

    /// Числитель, дополненный нулями до степени знаменателя. М-B-005.
    ///
    /// # Errors
    /// [`Error::LengthMismatch`] — степень числителя больше.
    pub fn aligned_num(&self) -> Result<Poly<Dd>> {
        self.num.pad_to(self.order())
    }

    /// Прямой коэффициент K∞ — предел рациональной части при p → ∞, а не
    /// статический коэффициент. У строго правильной дроби — ноль. М-B-033.
    ///
    /// # Errors
    /// [`Error::LengthMismatch`] — степень числителя больше: предела нет;
    /// [`Error::RangeLow`], [`Error::RangeHigh`] — частное вне диапазона.
    pub fn direct(&self) -> Result<Dd> {
        self.aligned_num()?.coeffs()[0].checked_div(self.den.coeffs()[0])
    }

    /// Выровненный числитель и знаменатель с дробью Паде порядка ν вместо
    /// запаздывания; без запаздывания — как есть. М-B-005, М-B-022.
    ///
    /// Мажоранты — произведения модулей коэффициентов. М-B-040, п. 6.
    ///
    /// # Errors
    /// [`Error::LengthMismatch`] — степень числителя больше;
    /// [`Error::RangeLow`], [`Error::RangeHigh`] — М-B-040, п. 4 и 7.
    pub fn with_pade(&self, order: PadeOrder) -> Result<(Bounded, Bounded)> {
        let (num, den) = (self.aligned_num()?.into(), self.den.clone().into());
        if self.tau == 0.0 {
            return Ok((num, den));
        }
        let f = pade_fraction(order, self.tau)?;
        Ok((Bounded::mul(&num, &f.num.into())?, Bounded::mul(&den, &f.den.into())?))
    }
}

/// Можно ли верить фазе или модулю точки. М-B-050, М-B-051.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Trust {
    /// Достоверно.
    Reliable,
    /// |ωτ| > 2⁵⁰: на остаток по модулю 2π не хватает точности.
    Unreliable,
    /// Произведение ωτ переполнилось: величина не определена.
    Undefined,
}

/// 2⁵⁰: дальше остаток ωτ по модулю 2π недостоверен. М-B-050.
const MAX_PHASE: f64 = 1_125_899_906_842_624.0;

/// 2π в double-double.
const TWO_PI: Dd = Dd::raw(core::f64::consts::TAU, 2.449_293_598_294_706_4e-16);

/// Множитель запаздывания e^(−jωτ) и достоверность его фазы. М-B-050.
///
/// ωτ берётся точно и приводится по модулю 2π в double-double; косинус и синус
/// — в f64. При переполнении ωτ множитель не определён, возвращается единица.
///
/// # Errors
/// [`Error::NotFinite`].
pub fn delay_factor(omega: f64, tau: f64) -> Result<(Complex, Trust)> {
    let x = match two_prod_scaled(omega, tau) {
        Ok((p, e)) => Dd::from_sum(p, e),
        // |ωτ| < 2⁻⁹⁶⁹: младшее слово не нужно
        Err(Error::RangeLow) => Dd::from(omega * tau),
        Err(Error::RangeHigh) => return Ok((Complex::ONE, Trust::Undefined)),
        Err(e) => return Err(e),
    };
    let turns = (x / TWO_PI).to_f64().round_ties_even();
    let r = (x - TWO_PI * turns).to_f64();
    let trust = if x.abs() > MAX_PHASE.into() { Trust::Unreliable } else { Trust::Reliable };
    Ok((Complex::new(cos(r), -sin(r)), trust))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{atan2, ldexp};

    fn tf(num: &[f64], den: &[f64], tau: f64) -> Result<Tf> {
        let dd = |c: &[f64]| Poly::new(c.iter().map(|&x| x.into()).collect::<Vec<Dd>>()).unwrap();
        Tf::new(&dd(num), &dd(den), tau)
    }

    fn f(p: &Poly<Dd>) -> Vec<f64> {
        p.to_f64().coeffs().to_vec()
    }

    #[test]
    fn degrees_and_direct_gain() {
        // R = −(p+1)/(0,5p+1): K∞ = −2; G = 0,5/(0,2p+1): 0; тип 7: 0,6/0,5
        assert_eq!(tf(&[-1.0, -1.0], &[0.5, 1.0], 0.0).unwrap().direct(), Ok((-2.0).into()));
        let g = tf(&[0.0, 0.0, 0.5], &[0.0, 0.2, 1.0], 0.0).unwrap();
        assert_eq!((g.num().degree(), g.order(), g.direct()), (0, 1, Ok(Dd::ZERO)));
        assert_eq!(f(&g.aligned_num().unwrap()), [0.0, 0.5]);
        assert!(g.is_proper() && g.is_strictly_proper());
        let t7 = tf(&[0.6, 2.3, 1.0], &[0.5, 1.0, 0.0], 0.0).unwrap();
        assert_eq!(t7.direct().unwrap().to_f64(), 1.2);
        assert!(t7.is_proper() && !t7.is_strictly_proper());
        // p/1: предела нет
        let p = tf(&[1.0, 0.0], &[0.0, 1.0], 0.0).unwrap();
        assert!(!p.is_proper());
        assert_eq!(p.direct(), Err(Error::LengthMismatch));
        assert_eq!(p.with_pade(PadeOrder::P2), Err(Error::LengthMismatch));
        assert_eq!(tf(&[1e-200], &[1e200], 0.0).unwrap().direct(), Err(Error::RangeLow));
    }

    #[test]
    fn delay_classes_and_zero_denominator() {
        for tau in [5e-11, -5e-11, 0.0] {
            assert_eq!(tf(&[1.0], &[1.0], tau).unwrap().delay(), 0.0);
        }
        assert_eq!(tf(&[1.0], &[1.0], 1e-10).unwrap().delay(), 1e-10);
        assert_eq!(tf(&[1.0], &[1.0], -1e-10), Err(Error::Delay));
        assert_eq!(tf(&[1.0], &[1.0], f64::NAN), Err(Error::NotFinite));
        assert_eq!(tf(&[1.0], &[0.0, 0.0], 0.0), Err(Error::DivisionByZero));
        assert_eq!(f(tf(&[0.0, 0.0], &[1.0], 0.0).unwrap().num()), [0.0]);
    }

    #[test]
    fn m_b_022_pade_in_a_link() {
        let (n, d) = tf(&[3.0], &[1.0], 0.5).unwrap().with_pade(PadeOrder::P2).unwrap();
        assert_eq!((f(n.poly()), f(d.poly())), (vec![0.75, -9.0, 36.0], vec![0.25, 3.0, 12.0]));
        // Без запаздывания дробь не подставляется
        let (n, d) = tf(&[3.0], &[2.0, 1.0], 0.0).unwrap().with_pade(PadeOrder::P10).unwrap();
        assert_eq!((f(n.poly()), f(d.poly())), (vec![0.0, 3.0], vec![2.0, 1.0]));
        // Мажоранта — по модулям: (p − 1)·Q₂(p) = p³ + 5p² + 6p − 12
        let (_, d) = tf(&[1.0], &[1.0, -1.0], 1.0).unwrap().with_pade(PadeOrder::P2).unwrap();
        assert_eq!(f(d.poly()), [1.0, 5.0, 6.0, -12.0]);
        assert_eq!(d.majorant(), [1.0, 7.0, 18.0, 12.0]);
    }

    #[test]
    fn m_b_050_exact_phase() {
        let phase = |omega, tau| {
            let (e, trust) = delay_factor(omega, tau).unwrap();
            (-atan2(e.im, e.re), trust)
        };
        // Обычная точка
        let (e, trust) = delay_factor(2.0, 0.5).unwrap();
        assert_eq!((e, trust), (Complex::new(cos(1.0), -sin(1.0)), Trust::Reliable));
        // ω — ближайшее f64 к 1,1, τ = 10¹⁵. Точное произведение отличается от
        // f64-произведения на 2486418967/68719476736 рад по модулю
        let (exact, trust) = phase(1.1, 1e15);
        let (rounded, _) = phase(1.1 * 1e15, 1.0);
        assert_eq!(trust, Trust::Reliable);
        let shift = (exact - rounded).abs();
        assert!((shift - 2_486_418_967.0 / 68_719_476_736.0).abs() < 1e-14, "{shift}");
        // Само значение — против mpmath, 80 знаков: ошибка младшего слова 2π в
        // разности выше сокращается (R-5.2-6)
        let (e, _) = delay_factor(1.1, 1e15).unwrap();
        assert!((e.re - 0.743_767_733_294_735_1).abs() < 5e-16, "{e:?}");
        assert!((e.im - 0.668_438_148_903_555_5).abs() < 5e-16, "{e:?}");
        // Дальше 2⁵⁰ — «фаза недостоверна»; ровно 2⁵⁰ — ещё нет
        assert_eq!(phase(1.1, 1e16).1, Trust::Unreliable);
        assert_eq!(phase(ldexp(1.0, 50), 1.0).1, Trust::Reliable);
        assert_eq!(phase(ldexp(1.0, 50), 1.0 + f64::EPSILON).1, Trust::Unreliable);
        // Края диапазона
        assert_eq!(delay_factor(1e300, 1e300), Ok((Complex::ONE, Trust::Undefined)));
        assert_eq!(delay_factor(1e-300, 1e-10), Ok((Complex::new(1.0, -1e-310), Trust::Reliable)));
        assert_eq!(delay_factor(f64::NAN, 1.0), Err(Error::NotFinite));
        assert_eq!(delay_factor(1.0, 0.0), Ok((Complex::ONE, Trust::Reliable)));
    }
}
