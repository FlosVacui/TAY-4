//! Значение формулы: дробь N(p)/D(p)·e^(−τp) в double-double (М-B-015).

use tay4_core::poly::is_negligible;
use tay4_core::{Dd, Error, Poly};

use super::{FormulaError, FormulaReason, MAX_INTERMEDIATE_DEGREE, Op};
use crate::MAX_ORDER;
use crate::value::{Letter, Scalar};

type Result<T> = core::result::Result<T, FormulaError>;

/// Порог равенства запаздываний. М-B-015.
const TAU_EPS: f64 = 1e-12;

/// Приведённый вид формулы. М-B-015, «Итог разбора».
#[derive(Clone, Debug, PartialEq)]
pub struct FormulaValue {
    /// Числитель N(p), степень не больше предела порядка.
    pub num: Poly<Dd>,
    /// Знаменатель D(p), старший коэффициент положителен.
    pub den: Poly<Dd>,
    /// Запаздывание τ, с; отрицательным бывает только в пределах 10⁻¹².
    pub tau: f64,
}

/// Дробь с запаздыванием — значение подвыражения.
#[derive(Clone)]
struct Ratio {
    n: Poly<Dd>,
    d: Poly<Dd>,
    tau: Dd,
}

impl Ratio {
    fn new(n: Poly<Dd>, d: Poly<Dd>, tau: Dd) -> Self {
        Self { n, d, tau }
    }

    fn constant(x: f64) -> Self {
        Self::new(polynomial(vec![x.into()]), Poly::one(), Dd::ZERO)
    }

    fn negate(mut self) -> Self {
        self.n = self.n.neg();
        self
    }

    /// Нормализация после действия. М-B-015, шаги 1–6.
    fn normalize(self, place: usize) -> Result<Self> {
        let fail = |reason| Err(FormulaError::at(reason, place));
        let (mut n, mut d) = (self.n.trim(), self.d.trim());
        if d.is_zero() {
            return fail(FormulaReason::DivisionByZero);
        }
        if n.is_zero() {
            // τ у нуля не важно
            return Ok(Self::constant(0.0));
        }
        let low = |p: &Poly<Dd>| p.coeffs().iter().rev().take_while(|c| c.is_zero()).count();
        let k = low(&n).min(low(&d));
        if k > 0 {
            n = without_low(&n, k);
            d = without_low(&d, k);
        }
        if n.degree().max(d.degree()) > MAX_INTERMEDIATE_DEGREE {
            return fail(FormulaReason::IntermediateDegreeTooHigh);
        }
        if d.coeffs()[0] < Dd::ZERO {
            n = n.neg();
            d = d.neg();
        }
        Ok(Self::new(n, d, self.tau))
    }

    fn mul(&self, b: &Self, place: usize) -> Result<Self> {
        let n = product(&self.n, &b.n, place)?;
        let d = product(&self.d, &b.d, place)?;
        Self::new(n, d, delay(self.tau + b.tau, place)?).normalize(place)
    }

    fn div(&self, b: &Self, place: usize) -> Result<Self> {
        if b.n.is_zero() {
            return Err(FormulaError::at(FormulaReason::DivisionByZero, place));
        }
        let n = product(&self.n, &b.d, place)?;
        let d = product(&self.d, &b.n, place)?;
        Self::new(n, d, delay(self.tau - b.tau, place)?).normalize(place)
    }

    fn add(self, b: Self, place: usize) -> Result<Self> {
        // 0 + B = B, A + 0 = A: запаздывание — у ненулевого слагаемого
        if self.n.is_zero() {
            return Ok(b);
        }
        if b.n.is_zero() {
            return Ok(self);
        }
        let scale = 1.0 + self.tau.abs().to_f64() + b.tau.abs().to_f64();
        if (self.tau - b.tau).abs().to_f64() > TAU_EPS * scale {
            return Err(FormulaError::at(FormulaReason::DelayMismatch, place));
        }
        let (n, d) = if self.d == b.d {
            (sum(&self.n, &b.n, place)?, self.d)
        } else {
            let left = product(&self.n, &b.d, place)?;
            let right = product(&b.n, &self.d, place)?;
            (sum(&left, &right, place)?, product(&self.d, &b.d, place)?)
        };
        Self::new(n, d, self.tau).normalize(place)
    }

    fn pow(&self, exponent: u32, place: usize) -> Result<Self> {
        if exponent == 0 {
            return Ok(Self::constant(1.0));
        }
        (1..exponent).try_fold(self.clone(), |acc, _| acc.mul(self, place))
    }

    /// exp(−a·p) → запаздывание a. М-B-015, «Аргумент exp».
    fn exp(&self, place: usize) -> Result<Self> {
        let fail = |reason| Err(FormulaError::at(reason, place));
        if self.tau.abs().to_f64() > TAU_EPS {
            return fail(FormulaReason::NestedExp);
        }
        if self.n.is_zero() {
            return Ok(Self::constant(1.0));
        }
        let ([n0, last], [d0]) = (self.n.coeffs(), self.d.coeffs()) else {
            return fail(FormulaReason::BadExpArgument);
        };
        if !last.is_zero() {
            return fail(FormulaReason::BadExpArgument);
        }
        let a = (-*n0).checked_div(*d0).map_err(|e| range(e, place))?;
        if a < Dd::ZERO {
            return fail(FormulaReason::BadExpArgument);
        }
        Ok(Self::new(Poly::one(), Poly::one(), a))
    }
}

/// Отказ диапазона М-B-040 в действии формулы.
fn range(e: Error, place: usize) -> FormulaError {
    let reason = if e == Error::RangeLow {
        FormulaReason::NumberTooSmall
    } else {
        FormulaReason::NumberTooLarge
    };
    FormulaError::at(reason, place)
}

fn product(a: &Poly<Dd>, b: &Poly<Dd>, place: usize) -> Result<Poly<Dd>> {
    a.mul(b).map_err(|e| range(e, place))
}

fn delay(tau: Dd, place: usize) -> Result<Dd> {
    if tau.is_finite() { Ok(tau) } else { Err(range(Error::RangeHigh, place)) }
}

/// Сумма с правилом нуля М-B-003 по каждой паре слагаемых.
fn sum(a: &Poly<Dd>, b: &Poly<Dd>, place: usize) -> Result<Poly<Dd>> {
    let degree = a.degree().max(b.degree());
    let pad = |p: &Poly<Dd>| p.pad_to(degree);
    let add = || {
        let (a, b) = (pad(a)?, pad(b)?);
        let one = |(&x, &y): (&Dd, &Dd)| {
            let s = x.checked_add(y)?;
            let majorant = x.abs().to_f64() + y.abs().to_f64();
            Ok(if is_negligible(s, majorant) { Dd::ZERO } else { s })
        };
        Poly::new(a.coeffs().iter().zip(b.coeffs()).map(one).collect::<tay4_core::Result<_>>()?)
    };
    add().map_err(|e| range(e, place))
}

/// Многочлен из конечных коэффициентов; список не пуст.
fn polynomial(c: Vec<Dd>) -> Poly<Dd> {
    // отказ возможен только у NaN и ∞: числа формулы и буквы конечны
    Poly::new(c).unwrap_or_else(|_| Poly::zero())
}

/// Многочлен без k младших коэффициентов: деление на pᵏ.
fn without_low(p: &Poly<Dd>, k: usize) -> Poly<Dd> {
    let c = p.coeffs();
    polynomial(c[..c.len() - k].to_vec())
}

pub(super) fn eval(ops: &[Op], a: Scalar, b: Scalar) -> Result<FormulaValue> {
    let mut stack: Vec<Ratio> = Vec::new();
    for &op in ops {
        // Разбор кладёт операнды до действия: стек пустым не бывает.
        let mut pop = || stack.pop().unwrap_or_else(|| Ratio::constant(0.0));
        let r = match op {
            Op::Number(x) => Ratio::constant(x),
            Op::Letter(Letter::A) => Ratio::constant(a.value()),
            Op::Letter(_) => Ratio::constant(b.value()),
            Op::P => Ratio::new(polynomial(vec![Dd::ONE, Dd::ZERO]), Poly::one(), Dd::ZERO),
            Op::Negate => pop().negate(),
            Op::Pow(n, at) => pop().pow(n, at)?,
            Op::Exp(at) => pop().exp(at)?,
            Op::Add(at) | Op::Sub(at) | Op::Mul(at) | Op::Div(at) => {
                let (right, left) = (pop(), pop());
                match op {
                    Op::Add(_) => left.add(right, at)?,
                    Op::Sub(_) => left.add(right.negate(), at)?,
                    Op::Mul(_) => left.mul(&right, at)?,
                    _ => left.div(&right, at)?,
                }
            }
        };
        stack.push(r);
    }
    let r = stack.pop().unwrap_or_else(|| Ratio::constant(0.0));
    let tau = r.tau.to_f64();
    if tau < -TAU_EPS * (1.0 + tau.abs()) {
        return Err(FormulaError::whole(FormulaReason::NegativeDelay));
    }
    if r.n.degree().max(r.d.degree()) > MAX_ORDER {
        return Err(FormulaError::whole(FormulaReason::DegreeTooHigh));
    }
    Ok(FormulaValue { num: r.n, den: r.d, tau: if tau.abs() <= TAU_EPS { 0.0 } else { tau } })
}
