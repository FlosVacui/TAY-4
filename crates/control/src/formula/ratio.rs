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
    /// У нулевого числителя — сколько множителей p стояло бы в нём, не будь он
    /// нулём: на них сокращается знаменатель.
    zeros: usize,
    /// У нулевого числителя — отказ, из-за которого знаменатель не посчитан.
    /// Важен, только если нулём оказался итог: ноль в сумме исчезает без следа.
    late: Option<FormulaError>,
}

/// Число младших нулевых коэффициентов — множителей p.
fn low(p: &Poly<Dd>) -> usize {
    p.coeffs().iter().rev().take_while(|c| c.is_zero()).count()
}

impl Ratio {
    fn new(n: Poly<Dd>, d: Poly<Dd>, tau: Dd) -> Self {
        Self { n, d, tau, zeros: 0, late: None }
    }

    /// Нулевой числитель: знаменатель, запаздывание и отказы — те же, что были
    /// бы у ненулевого. М-B-015, шаг 3.
    fn vanished(
        d: Result<Poly<Dd>>,
        tau: Result<Dd>,
        zeros: usize,
        late: Option<FormulaError>,
        place: usize,
    ) -> Self {
        let build = || {
            late.map_or(Ok(()), Err)?;
            let (mut d, tau) = (d?.trim(), tau?);
            if d.is_zero() {
                return Err(FormulaError::at(FormulaReason::DivisionByZero, place));
            }
            let k = zeros.min(low(&d));
            if k > 0 {
                d = without_low(&d, k);
            }
            if d.degree() > MAX_INTERMEDIATE_DEGREE {
                return Err(FormulaError::at(FormulaReason::IntermediateDegreeTooHigh, place));
            }
            if d.coeffs()[0] < Dd::ZERO {
                d = d.neg();
            }
            Ok(Self { zeros: zeros - k, ..Self::new(Poly::zero(), d, tau) })
        };
        build().unwrap_or_else(|e| Self { late: Some(e), ..Self::constant(0.0) })
    }

    /// Множителей p в числителе.
    fn order(&self) -> usize {
        if self.n.is_zero() { self.zeros } else { low(&self.n) }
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
            return Ok(Self::vanished(Ok(d), Ok(self.tau), self.zeros, self.late, place));
        }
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
        if self.n.is_zero() || b.n.is_zero() {
            let (d, tau) = (product(&self.d, &b.d, place), delay(self.tau + b.tau, place));
            let late = self.late.or(b.late);
            return Ok(Self::vanished(d, tau, self.order() + b.order(), late, place));
        }
        let n = product(&self.n, &b.n, place)?;
        let d = product(&self.d, &b.d, place)?;
        Self::new(n, d, delay(self.tau + b.tau, place)?).normalize(place)
    }

    fn div(&self, b: &Self, place: usize) -> Result<Self> {
        if b.n.is_zero() {
            return Err(FormulaError::at(FormulaReason::DivisionByZero, place));
        }
        if self.n.is_zero() {
            let (d, tau) = (product(&self.d, &b.n, place), delay(self.tau - b.tau, place));
            return Ok(Self::vanished(d, tau, self.zeros + low(&b.d), self.late, place));
        }
        let n = product(&self.n, &b.d, place)?;
        let d = product(&self.d, &b.n, place)?;
        Self::new(n, d, delay(self.tau - b.tau, place)?).normalize(place)
    }

    fn add(self, b: Self, place: usize) -> Result<Self> {
        if self.n.is_zero() && b.n.is_zero() {
            return Ok(self.add_vanished(&b, place));
        }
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
        let zeros = self.common_zeros(&b);
        let (n, d) = if self.d == b.d {
            (sum(&self.n, &b.n, place)?, self.d)
        } else {
            let left = product(&self.n, &b.d, place)?;
            let right = product(&b.n, &self.d, place)?;
            (sum(&left, &right, place)?, product(&self.d, &b.d, place)?)
        };
        Self { zeros, ..Self::new(n, d, self.tau) }.normalize(place)
    }

    /// Множители p, общие у слагаемых числителя суммы.
    fn common_zeros(&self, b: &Self) -> usize {
        if self.d == b.d {
            return self.order().min(b.order());
        }
        (self.order() + low(&b.d)).min(b.order() + low(&self.d))
    }

    /// Сумма двух нулей: знаменатель — общий, как у ненулевых слагаемых.
    fn add_vanished(self, b: &Self, place: usize) -> Self {
        let zeros = self.common_zeros(b);
        let tau = if self.tau.is_zero() { b.tau } else { self.tau };
        let d = if self.d == b.d { Ok(self.d) } else { product(&self.d, &b.d, place) };
        Self::vanished(d, Ok(tau), zeros, self.late.or(b.late), place)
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
        if self.n.is_zero() {
            return Ok(Self::constant(1.0));
        }
        if self.tau.abs().to_f64() > TAU_EPS {
            return fail(FormulaReason::NestedExp);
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

/// Значения подвыражений по ходу счёта.
#[derive(Default)]
pub(super) struct Stack(Vec<Ratio>);

impl Stack {
    /// Одно действие формулы.
    pub(super) fn apply(&mut self, op: Op, a: Scalar, b: Scalar) -> Result<()> {
        // Разбор кладёт операнды до действия: стек пустым не бывает.
        let mut pop = || self.0.pop().unwrap_or_else(|| Ratio::constant(0.0));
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
        self.0.push(r);
        Ok(())
    }

    /// Ноль ли значение последнего действия.
    pub(super) fn is_zero(&self) -> bool {
        self.0.last().is_some_and(|r| r.n.is_zero())
    }
}

pub(super) fn eval(ops: &[Op], a: Scalar, b: Scalar) -> Result<FormulaValue> {
    let mut stack = Stack::default();
    ops.iter().try_for_each(|&op| stack.apply(op, a, b))?;
    let r = stack.0.pop().unwrap_or_else(|| Ratio::constant(0.0));
    if let Some(refusal) = r.late {
        return Err(refusal);
    }
    let tau = r.tau.to_f64();
    if tau < -TAU_EPS * (1.0 + tau.abs()) {
        return Err(FormulaError::whole(FormulaReason::NegativeDelay));
    }
    if r.n.degree().max(r.d.degree()) > MAX_ORDER {
        return Err(FormulaError::whole(FormulaReason::DegreeTooHigh));
    }
    Ok(FormulaValue { num: r.n, den: r.d, tau: if tau.abs() <= TAU_EPS { 0.0 } else { tau } })
}
