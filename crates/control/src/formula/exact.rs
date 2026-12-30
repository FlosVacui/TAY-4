//! Точное запаздывание формулы: счёту узлов РК4 нужна десятичная запись, а не
//! ближайшее f64 (М-F-012, М-B-015).

use tay4_core::EPS_ZERO;
use tay4_core::poly::RBig;

use super::{Op, ratio};
use crate::value::{Letter, Scalar};

/// Наибольшая степень точного многочлена. Аргументу exp хватает первой; запас —
/// на записи вроде `(p+1)^2-p^2-1`.
const MAX_DEGREE: usize = 8;
/// Наибольшая длина всех чисел дроби, байт: степень 1000 от степени 1000 заняла
/// бы счёт на минуты.
const MAX_BYTES: usize = 8192;

/// Многочлен по возрастанию степеней без старших нулей; нулевой — пустой.
type Poly = Vec<RBig>;

/// Точное значение подвыражения.
#[derive(Clone)]
struct Value {
    /// Дробь; `None` — превышены [`MAX_DEGREE`] или [`MAX_BYTES`].
    ratio: Option<(Poly, Poly)>,
    /// Ноль ли это — по счёту `ratio`, а не по точной дроби: от ответа зависит,
    /// чьё запаздывание у суммы.
    is_zero: bool,
    /// Запаздывание; `None` — точно не найдено.
    tau: Option<RBig>,
}

fn trim(mut p: Poly) -> Poly {
    while p.last().is_some_and(|c| *c == RBig::ZERO) {
        p.pop();
    }
    p
}

fn product(a: &Poly, b: &Poly) -> Poly {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    let mut out = vec![RBig::ZERO; a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            out[i + j] += x * y;
        }
    }
    trim(out)
}

fn abs(x: &RBig) -> RBig {
    if *x < RBig::ZERO { -x.clone() } else { x.clone() }
}

/// Сумма с правилом нуля М-B-003 по каждой паре слагаемых, как в `ratio::sum`.
fn sum(a: &Poly, b: &Poly) -> Poly {
    let eps = RBig::try_from(EPS_ZERO).unwrap_or(RBig::ZERO);
    let at = |p: &Poly, i: usize| p.get(i).cloned().unwrap_or(RBig::ZERO);
    let one = |i: usize| {
        let (x, y) = (at(a, i), at(b, i));
        let limit = &eps * (abs(&x) + abs(&y));
        let s = x + y;
        if abs(&s) <= limit { RBig::ZERO } else { s }
    };
    trim((0..a.len().max(b.len())).map(one).collect())
}

impl Value {
    /// Дробь n/d; общая степень p сокращается, как в `ratio::normalize`.
    fn new(mut n: Poly, mut d: Poly, tau: Option<RBig>) -> Self {
        if n.is_empty() {
            // знаменатель нуля запаздыванию не нужен
            return Self { ratio: Some((n, vec![RBig::ONE])), is_zero: true, tau };
        }
        while n[0] == RBig::ZERO && d.first() == Some(&RBig::ZERO) {
            n.remove(0);
            d.remove(0);
        }
        let bytes =
            |c: &RBig| c.numerator().to_le_bytes().len() + c.denominator().to_le_bytes().len();
        // пустой знаменатель: в точных дробях он сократился, в счёте `ratio` — нет
        let short = !d.is_empty()
            && n.len().max(d.len()) <= MAX_DEGREE + 1
            && n.iter().chain(&d).map(bytes).sum::<usize>() <= MAX_BYTES;
        Self { ratio: short.then_some((n, d)), is_zero: false, tau }
    }

    fn constant(x: RBig) -> Self {
        Self::new(trim(vec![x]), vec![RBig::ONE], Some(RBig::ZERO))
    }

    /// То же значение с ответом `ratio`, ноль ли оно.
    fn settle(self, is_zero: bool) -> Self {
        if is_zero { Self::new(Vec::new(), Vec::new(), self.tau) } else { Self { is_zero, ..self } }
    }

    fn negate(mut self) -> Self {
        if let Some((n, _)) = &mut self.ratio {
            n.iter_mut().for_each(|c| *c = -core::mem::take(c));
        }
        self
    }

    fn times(&self, b: &Self, divide: bool) -> Self {
        let tau = self.tau.as_ref().zip(b.tau.as_ref());
        let tau = tau.map(|(x, y)| if divide { x - y } else { x + y });
        if self.is_zero || b.is_zero {
            return Self::new(Vec::new(), vec![RBig::ONE], tau);
        }
        let Some(((n, d), (p, q))) = self.ratio.as_ref().zip(b.ratio.as_ref()) else {
            return Self { ratio: None, is_zero: false, tau };
        };
        let (p, q) = if divide { (q, p) } else { (p, q) };
        Self::new(product(n, p), product(d, q), tau)
    }

    /// Степень возведением в квадрат.
    fn pow(self, mut n: u32) -> Self {
        let (mut base, mut out) = (self, Self::constant(RBig::ONE));
        while n > 0 {
            if n % 2 == 1 {
                out = out.times(&base, false);
            }
            n /= 2;
            if n > 0 {
                base = base.times(&base, false);
            }
        }
        out
    }

    fn add(self, b: Self) -> Self {
        // запаздывание — у ненулевого слагаемого, у двух нулей — то, что есть
        if self.is_zero && (!b.is_zero || self.tau == Some(RBig::ZERO)) {
            return b;
        }
        if b.is_zero {
            return self;
        }
        let Some(((n, d), (p, q))) = self.ratio.as_ref().zip(b.ratio.as_ref()) else {
            return Self { ratio: None, is_zero: false, tau: self.tau };
        };
        let n = if d == q { sum(n, p) } else { sum(&product(n, q), &product(p, d)) };
        let d = if d == q { d.clone() } else { product(d, q) };
        Self::new(n, d, self.tau)
    }

    /// exp(−a·p) → запаздывание a.
    fn exp(&self) -> Self {
        let tau = match &self.ratio {
            Some((n, _)) if n.is_empty() => Some(RBig::ZERO),
            Some((n, d)) => match (&n[..], &d[..]) {
                ([zero, a], [b]) if *zero == RBig::ZERO => Some(-(a / b)),
                _ => None,
            },
            None => None,
        };
        Self { tau, ..Self::constant(RBig::ONE) }
    }
}

/// Запаздывание формулы точно. Формула верна: её уже посчитал `ratio::eval`.
///
/// Рядом идёт тот же счёт `ratio`: ноль ли подвыражение, решает он. Иначе у суммы
/// `(p+1)^9-(p+1)^9+exp(-p)` или `1-1e-16-1+exp(-p)` запаздывание бралось бы у
/// слагаемого, которого в звене нет (BUG-016).
/// `None` — аргумент exp сокращается до −a·p только через степени выше
/// [`MAX_DEGREE`] или числа длиннее [`MAX_BYTES`].
pub(super) fn delay(ops: &[Op], numbers: &[RBig], a: Scalar, b: Scalar) -> Option<RBig> {
    let mut stack: Vec<Value> = Vec::new();
    let mut rounded = ratio::Stack::default();
    let mut numbers = numbers.iter();
    for op in ops {
        let mut pop = || stack.pop().unwrap_or_else(|| Value::constant(RBig::ZERO));
        let v = match op {
            Op::Number(_) => Value::constant(numbers.next()?.clone()),
            Op::Letter(Letter::A) => Value::constant(a.exact()),
            Op::Letter(_) => Value::constant(b.exact()),
            Op::P => Value::new(vec![RBig::ZERO, RBig::ONE], vec![RBig::ONE], Some(RBig::ZERO)),
            Op::Negate => pop().negate(),
            Op::Pow(n, _) => pop().pow(*n),
            Op::Exp(_) => pop().exp(),
            Op::Add(_) | Op::Sub(_) | Op::Mul(_) | Op::Div(_) => {
                let (right, left) = (pop(), pop());
                match op {
                    Op::Add(_) => left.add(right),
                    Op::Sub(_) => left.add(right.negate()),
                    Op::Mul(_) => left.times(&right, false),
                    _ => left.times(&right, true),
                }
            }
        };
        rounded.apply(*op, a, b).ok()?;
        stack.push(v.settle(rounded.is_zero()));
    }
    stack.pop()?.tau
}
