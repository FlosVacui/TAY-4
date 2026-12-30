//! Фаззинг разбора формулы (М-B-015).
//!
//! 1. Случайное дерево действий печатается формулой и вычисляется отдельно на
//!    точных дробях, с правилом нуля М-B-003; ядро обязано дать ту же дробь или
//!    ту же причину отказа.
//! 2. Порченые строки: разбор не паникует, ответ устойчив к скобкам вокруг.
//!
//! Обычный прогон — 20 000 строк каждого вида. Долгий:
//! `FUZZ_ITER=3000000 cargo test --release -p tay4-control --test fuzz_formula`.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use tay4_control::{Formula, FormulaReason as Why, NumberText, Scalar};
use tay4_core::math::ldexp;
use tay4_core::poly::RBig;
use tay4_core::{Dd, Poly};

/// `SplitMix64`.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % n as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

fn iterations() -> usize {
    std::env::var("FUZZ_ITER").ok().and_then(|x| x.parse().ok()).unwrap_or(20_000)
}

const A: &str = "2.5";
const B: &str = "-0.75";

fn scalar(t: &str) -> Scalar {
    NumberText::parse(t).unwrap().number()
}

fn rational(t: &str) -> RBig {
    scalar(t).exact()
}

/// Дробь с запаздыванием на точных числах; степени — по возрастанию.
#[derive(Clone)]
struct Exact {
    n: Vec<RBig>,
    d: Vec<RBig>,
    tau: RBig,
    /// У нуля: сколько p было бы в числителе и отказ, если знаменателя нет.
    zeros: usize,
    late: Option<Why>,
    /// Какую ошибку вправе накопить ядро в числителе и знаменателе: сумма модулей
    /// по коэффициентам, в единицах [`UNIT`].
    error: [f64; 2],
}

/// Округление одного действия над многочленами в double-double, в долях суммы
/// модулей слагаемых: у свёртки до 241 слагаемого по 2⁻¹⁰⁵.
const UNIT: i32 = -97;

fn ratio(n: Vec<RBig>, d: Vec<RBig>, tau: RBig) -> Exact {
    Exact { n, d, tau, zeros: 0, late: None, error: [0.0; 2] }
}

/// Сумма модулей коэффициентов.
fn size(c: &[RBig]) -> f64 {
    c.iter().map(|x| x.to_f64().value().abs()).sum()
}

/// Ошибка произведения: ошибки множителей и своё округление.
fn mul_error((a, ea): (&[RBig], f64), (b, eb): (&[RBig], f64)) -> f64 {
    let (x, y) = (size(a), size(b));
    ea * y + eb * x + ea * eb * ldexp(1.0, UNIT) + x * y
}

fn low(c: &[RBig]) -> usize {
    c.iter().take_while(|x| **x == RBig::ZERO).count()
}

fn trim(mut c: Vec<RBig>) -> Vec<RBig> {
    while c.len() > 1 && c.last() == Some(&RBig::ZERO) {
        c.pop();
    }
    c
}

fn is_zero(c: &[RBig]) -> bool {
    c.iter().all(|x| *x == RBig::ZERO)
}

fn mul(a: &[RBig], b: &[RBig]) -> Vec<RBig> {
    let mut r = vec![RBig::ZERO; a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            r[i + j] += x * y;
        }
    }
    r
}

fn abs(x: &RBig) -> RBig {
    if *x < RBig::ZERO { -x.clone() } else { x.clone() }
}

/// Порог запаздываний 10⁻¹² (М-B-015).
fn eps() -> RBig {
    RBig::ONE / RBig::from(10).pow(12)
}

fn constant(x: RBig) -> Exact {
    ratio(vec![x], vec![RBig::ONE], RBig::ZERO)
}

impl Exact {
    fn normal(self) -> Result<Self, Why> {
        let (mut n, mut d) = (trim(self.n), trim(self.d));
        if is_zero(&d) {
            return Err(Why::DivisionByZero);
        }
        if is_zero(&n) {
            // М-B-015, шаг 3: отказ откладывается до итога
            let k = self.zeros.min(low(&d));
            d.drain(..k);
            let high = d.len() > 241;
            let late = self.late.or(high.then_some(Why::IntermediateDegreeTooHigh));
            if let Some(why) = late {
                return Ok(Self { late: Some(why), ..constant(RBig::ZERO) });
            }
            if d.last().is_some_and(|x| *x < RBig::ZERO) {
                d.iter_mut().for_each(|x| *x = -x.clone());
            }
            // ноль — решение, а не остаток счёта: он точный
            let error = [0.0, self.error[1]];
            return Ok(Self {
                zeros: self.zeros - k,
                error,
                ..ratio(vec![RBig::ZERO], d, self.tau)
            });
        }
        while n[0] == RBig::ZERO && d[0] == RBig::ZERO {
            n.remove(0);
            d.remove(0);
        }
        if n.len().max(d.len()) > 241 {
            return Err(Why::IntermediateDegreeTooHigh);
        }
        if d.last().is_some_and(|x| *x < RBig::ZERO) {
            n.iter_mut().chain(d.iter_mut()).for_each(|x| *x = -x.clone());
        }
        Ok(Self { error: self.error, ..ratio(n, d, self.tau) })
    }

    fn negate(mut self) -> Self {
        self.n.iter_mut().for_each(|x| *x = -x.clone());
        self
    }

    fn num(&self) -> (&[RBig], f64) {
        (&self.n, self.error[0])
    }

    fn den(&self) -> (&[RBig], f64) {
        (&self.d, self.error[1])
    }

    fn order(&self) -> usize {
        if is_zero(&self.n) { self.zeros } else { low(&self.n) }
    }

    fn times(&self, b: &Self) -> Result<Self, Why> {
        Self {
            zeros: self.order() + b.order(),
            late: self.late.or(b.late),
            error: [mul_error(self.num(), b.num()), mul_error(self.den(), b.den())],
            ..ratio(mul(&self.n, &b.n), mul(&self.d, &b.d), &self.tau + &b.tau)
        }
        .normal()
    }

    fn over(&self, b: &Self) -> Result<Self, Why> {
        if is_zero(&b.n) {
            return Err(Why::DivisionByZero);
        }
        Self {
            zeros: self.order() + low(&b.d),
            late: self.late,
            error: [mul_error(self.num(), b.den()), mul_error(self.den(), b.num())],
            ..ratio(mul(&self.n, &b.d), mul(&self.d, &b.n), &self.tau - &b.tau)
        }
        .normal()
    }

    fn plus(self, b: Self) -> Result<Self, Why> {
        let both = is_zero(&self.n) && is_zero(&b.n);
        if is_zero(&self.n) && !both {
            return Ok(b);
        }
        if is_zero(&b.n) && !both {
            return Ok(self);
        }
        let zeros = if self.d == b.d {
            self.order().min(b.order())
        } else {
            (self.order() + low(&b.d)).min(b.order() + low(&self.d))
        };
        let late = self.late.or(b.late);
        // Слагаемые могут почти сократиться: ошибка суммы — в долях слагаемых, а не её самой
        let error = if self.d == b.d {
            [self.error[0] + b.error[0] + size(&self.n) + size(&b.n), self.error[1]]
        } else {
            let (x, y) = (mul_error(self.num(), b.den()), mul_error(b.num(), self.den()));
            let terms = size(&self.n) * size(&b.d) + size(&b.n) * size(&self.d);
            [x + y + terms, mul_error(self.den(), b.den())]
        };
        if both {
            let d = if self.d == b.d { self.d } else { mul(&self.d, &b.d) };
            let tau = if self.tau == RBig::ZERO { b.tau } else { self.tau };
            return Self { zeros, late, error, ..ratio(vec![RBig::ZERO], d, tau) }.normal();
        }
        // «равны» — в пределах 10⁻¹²(1 + |τ₁| + |τ₂|)
        let limit = eps() * (RBig::ONE + abs(&self.tau) + abs(&b.tau));
        if abs(&(&self.tau - &b.tau)) > limit {
            return Err(Why::DelayMismatch);
        }
        let add = |mut x: Vec<RBig>, mut y: Vec<RBig>| {
            if x.len() < y.len() {
                core::mem::swap(&mut x, &mut y);
            }
            // правило нуля М-B-003 по паре слагаемых
            for (p, q) in x.iter_mut().zip(&y) {
                let (sum, scale) = (&*p + q, abs(p) + abs(q));
                let zero = abs(&sum) * RBig::from(1_u64 << 49) <= scale;
                *p = if zero { RBig::ZERO } else { sum };
            }
            x
        };
        let (n, d) = if self.d == b.d {
            (add(self.n, b.n), self.d)
        } else {
            (add(mul(&self.n, &b.d), mul(&b.n, &self.d)), mul(&self.d, &b.d))
        };
        Self { zeros, error, ..ratio(n, d, self.tau) }.normal()
    }

    fn exp(&self) -> Result<Self, Why> {
        if is_zero(&self.n) {
            return Ok(constant(RBig::ONE));
        }
        if abs(&self.tau) > eps() {
            return Err(Why::NestedExp);
        }
        if self.d.len() != 1 || self.n.len() != 2 || self.n[0] != RBig::ZERO {
            return Err(Why::BadExpArgument);
        }
        let a = -(&self.n[1] / &self.d[0]);
        if a < RBig::ZERO {
            return Err(Why::BadExpArgument);
        }
        Ok(ratio(vec![RBig::ONE], vec![RBig::ONE], a))
    }
}

/// Случайное выражение: текст и точное значение. `level` — старшинство, которое
/// требуется от записи: 0 — сумма, 1 — произведение, 2 — степень, 3 — атом.
fn expression(r: &mut Rng, depth: usize, level: usize) -> (String, Result<Exact, Why>) {
    let space = |r: &mut Rng| if r.below(6) == 0 { " " } else { "" };
    let kind = if depth == 0 { r.below(4) } else { r.below(14) };
    let (own, text, value) = match kind {
        0 | 1 => {
            let t = r.pick(&["1", "2", ".5", "0.25", "3.", "1,5", "4e0", "10", "0", "7.5E-1"]);
            let plain = t.replace(',', ".").to_lowercase();
            (3, t.to_owned(), Ok(constant(rational(&plain))))
        }
        2 => {
            let p = ratio(vec![RBig::ZERO, RBig::ONE], vec![RBig::ONE], RBig::ZERO);
            (3, r.pick(&["p", "P"]).to_owned(), Ok(p))
        }
        3 => {
            let (t, x) = if r.below(2) == 0 { ("A", A) } else { ("B", B) };
            (3, t.to_owned(), Ok(constant(rational(x))))
        }
        4..=6 => {
            let (a, x) = expression(r, depth - 1, 0);
            let (b, y) = expression(r, depth - 1, 1);
            let (minus, sign) = [(false, "+"), (true, "-"), (true, "−")][r.below(3)];
            let v = x.and_then(|x| y.and_then(|y| x.plus(if minus { y.negate() } else { y })));
            (0, format!("{a}{}{sign}{}{b}", space(r), space(r)), v)
        }
        7..=9 => {
            let (a, x) = expression(r, depth - 1, 1);
            let (b, y) = expression(r, depth - 1, 2);
            // неявное умножение: перед числом знак обязателен
            let digit = b.starts_with(|c: char| c.is_ascii_digit() || c == '.');
            let (over, sign) = match r.below(4) {
                0 => (true, r.pick(&["/", "÷"])),
                1 if !digit => (false, ""),
                _ => (false, r.pick(&["*", "·", "×"])),
            };
            let v = x.and_then(|x| y.and_then(|y| if over { x.over(&y) } else { x.times(&y) }));
            (1, format!("{a}{}{sign}{}{b}", space(r), space(r)), v)
        }
        10 => {
            let (a, x) = expression(r, depth - 1, 2);
            (1, format!("-{a}"), x.map(Exact::negate))
        }
        11 => {
            let (a, x) = expression(r, depth - 1, 3);
            let n = [0, 1, 2, 3, 5, 40][r.below(6)];
            let v = x.and_then(|x| {
                (0..n).try_fold(constant(RBig::ONE), |acc, i| {
                    if i == 0 { Ok(x.clone()) } else { acc.times(&x) }
                })
            });
            (
                2,
                format!("{a}^{}", if r.below(3) == 0 { format!("({n})") } else { n.to_string() }),
                v,
            )
        }
        _ => {
            let (a, x) = if r.below(4) == 0 {
                expression(r, depth - 1, 0)
            } else {
                let (t, x) =
                    [("-p/2", "0.5"), ("-1.25p", "1.25"), ("-A*p", A), ("-0p", "0")][r.below(4)];
                let n = vec![RBig::ZERO, -rational(x)];
                (t.to_owned(), Ok(ratio(n, vec![RBig::ONE], RBig::ZERO)))
            };
            (3, format!("exp({a})"), x.and_then(|x| x.exp()))
        }
    };
    // лишние скобки допустимы всегда
    if own < level || r.below(8) == 0 { (format!("({text})"), value) } else { (text, value) }
}

fn descending(c: &[RBig]) -> Vec<RBig> {
    c.iter().rev().cloned().collect()
}

/// Коэффициенты совпали с точностью счёта в double-double: `error` копится по
/// действиям, как в [`Exact::error`].
fn same(got: &Poly<Dd>, (want, error): (&[RBig], f64)) -> bool {
    let want = descending(want);
    let got = got.to_exact();
    got.coeffs().len() == want.len()
        && got
            .coeffs()
            .iter()
            .zip(&want)
            .all(|(x, y)| (x - y).to_f64().value().abs() <= ldexp(error, UNIT))
}

#[test]
fn formula_matches_exact_evaluation() {
    let mut r = Rng(0x5_2015);
    let (mut good, mut refused, mut range, mut longest, mut unknown) = (0, 0, 0, 0, 0);
    let (a, b) = (scalar(A), scalar(B));
    for i in 0..iterations() {
        let (text, want) = expression(&mut r, 1 + i % 5, 0);
        if text.chars().count() > 400 {
            continue;
        }
        longest = longest.max(text.chars().count());
        let want = want.and_then(|x| {
            if let Some(why) = x.late {
                Err(why)
            } else if x.tau < -eps() * (RBig::ONE + abs(&x.tau)) {
                Err(Why::NegativeDelay)
            } else if x.n.len().max(x.d.len()) > 61 {
                Err(Why::DegreeTooHigh)
            } else {
                Ok(x)
            }
        });
        let formula = Formula::parse(&text);
        let exact = formula.as_ref().ok().and_then(|x| x.exact_delay(a, b));
        match (formula.and_then(|x| x.eval(a, b)), want) {
            // Точные дроби диапазона не знают
            (Err(e), _) if matches!(e.reason, Why::NumberTooLarge | Why::NumberTooSmall) => {
                range += 1;
            }
            (Ok(v), Ok(x)) => {
                assert!(same(&v.num, x.num()) && same(&v.den, x.den()), "{text}: {v:?}");
                // Точное запаздывание: либо то же число, либо честное «нет»
                match exact {
                    Some(tau) => assert_eq!(tau, x.tau, "{text}"),
                    None => unknown += 1,
                }
                let tau = if abs(&x.tau) <= eps() { RBig::ZERO } else { x.tau };
                assert_eq!(v.tau, tau.to_f64().value(), "{text}");
                good += 1;
            }
            (Err(e), Err(why)) => {
                assert_eq!(e.reason, why, "{text}");
                refused += 1;
            }
            (got, want) => panic!("{text}: {got:?}, ожидалось {:?}", want.map(|_| ())),
        }
    }
    println!(
        "верных {good}, отказов {refused}, вне диапазона {range}, длина до {longest}, без точного τ {unknown}"
    );
    assert!(range < iterations() / 100 && unknown < iterations() / 1000);
    assert!(good > iterations() / 4 && refused > iterations() / 50);
}

#[test]
fn broken_text_never_panics() {
    let mut r = Rng(0xF0F0);
    let alphabet: Vec<char> =
        "0123456789.,eEpPABxp()()+-*/^−–·×÷ \t\u{a0}\0qЯё😀\u{301}".chars().collect();
    let (a, b) = (scalar(A), scalar(B));
    let mut good = 0;
    for i in 0..iterations() {
        let mut text: Vec<char> = expression(&mut r, 1 + i % 4, 0).0.chars().collect();
        for _ in 0..=r.below(4) {
            let at = r.below(text.len() + 1);
            let c = alphabet[r.below(alphabet.len())];
            match r.below(4) {
                0 if at < text.len() => {
                    text.remove(at);
                }
                1 if at < text.len() => text[at] = c,
                2 => text.truncate(at),
                _ => text.insert(at, c),
            }
        }
        let text: String = text.into_iter().collect();
        let len = text.chars().count();
        let value = Formula::parse(&text).and_then(|x| x.eval(a, b));
        match &value {
            Ok(v) => {
                assert!(v.num.degree().max(v.den.degree()) <= 60 && v.tau >= 0.0, "{text:?}");
                assert!(v.den.coeffs()[0] > Dd::ZERO, "{text:?}");
                good += 1;
                if len <= 398 {
                    let wrapped = Formula::parse(&format!("({text})")).and_then(|x| x.eval(a, b));
                    assert_eq!(wrapped.as_ref(), Ok(v), "{text:?}");
                }
            }
            Err(e) => {
                assert!(e.position.is_none_or(|p| (1..=len + 1).contains(&p)), "{text:?}: {e:?}");
            }
        }
    }
    assert!(good > iterations() / 50, "{good}");
}
