//! Вклад скопления полюсов: разложение по степеням t (М-K-082).
//!
//! Сумма вычетов N/D·e^(pt) по полюсам внутри окружности |p − c| = r равна
//! e^(ct)·Σ α_j·t^j/j!, α_j = (1/2πi)∮ N/D·(p − c)^j dp. Она не замечает, кратные
//! полюсы, почти кратные или просто близкие: у m-кратного α_j = 0 при j ≥ m, у
//! скопления они малы. Отдельные вычеты при слиянии полюсов растут без предела,
//! а эта сумма меняется плавно.
//!
//! Интеграл считается по M равноотстоящим точкам в double-double. Доказательство
//! не опирается на найденные корни: D на окружности не обращается в нуль, а
//! число нулей внутри даёт поворот аргумента — между соседними точками D не
//! уходит дальше, чем позволяет граница производной.

use core::f64::consts::{LN_2, PI};

use super::Scaled;
use crate::cancel::Cancel;
use crate::complex::{Complex, ComplexDd};
use crate::dd::Dd;
use crate::math::{atan2, cos, exp, exponent, ldexp, ln, sin};
use crate::poly::Bounded;
use crate::{U, U_DD};

/// Степеней t в разложении: на полюс и всего не меньше. К моменту, когда вклад
/// m полюсов наибольший, существенны около e·m степеней.
const TERMS: (usize, usize) = (3, 40);
/// Наибольшее число точек окружности.
const POINTS: usize = 1024;
/// Радиусы от доли расстояния до чужих полюсов: степени √2, дальше реже. Большие
/// точнее, малые дают границы при больших t.
const NEAR: [f64; 16] =
    [0.0, 0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 7.0, 9.0, 12.0, 16.0, 24.0];
/// Чужих нет: радиусы от масштаба скопления, log₂.
const ALONE: [f64; 18] = [
    -24.0, -16.0, -10.0, -7.0, -5.0, -4.0, -3.0, -2.5, -2.0, -1.5, -1.0, -0.5, 0.0, 1.0, 3.0, 6.0,
    12.0, 24.0,
];

/// Радиус m·2ᵏ, m — от 1 до 2 с шагом ⅛: умножение на него почти точное.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Radius {
    m: f64,
    k: i32,
}

impl Radius {
    /// Не больше x.
    fn new(x: f64) -> Option<Self> {
        let k = exponent(x)?;
        Some(Self { m: (ldexp(x, -k) * 8.0).floor() / 8.0, k })
    }

    fn value(self) -> f64 {
        ldexp(self.m, self.k)
    }

    /// (self/b)^n с запасом, self ≤ b.
    fn fraction(self, b: Self, n: f64) -> f64 {
        exp(n * (ln(self.m / b.m) + f64::from(self.k - b.k) * LN_2)) * (1.0 + 1e-9)
    }
}

/// Корни из единицы: e^(2πjk/[`POINTS`]).
pub(super) struct Wheel(Vec<ComplexDd>);

/// √x, x > 0.
fn root(x: Dd) -> Dd {
    let s = x.hi().sqrt();
    let rest = x - Dd::from_prod(s, s);
    Dd::from(s) + Dd::from(rest.hi() / (2.0 * s))
}

impl Wheel {
    pub(super) fn new() -> Self {
        // половинные углы от 90°: levels[i] = e^(2πj/2^(i + 2))
        let (mut c, mut s) = (Dd::ZERO, Dd::ONE);
        let mut levels = vec![ComplexDd::new(c, s)];
        let mut m = 4;
        while m < POINTS {
            let half = root((Dd::ONE + c) * 0.5);
            (c, s) = (half, s / (half * 2.0));
            levels.push(ComplexDd::new(c, s));
            m *= 2;
        }
        // точка — произведение по двоичным цифрам номера: не больше десяти
        // умножений, ошибка с номером не копится
        let one = ComplexDd::new(Dd::ONE, Dd::ZERO);
        let digits = POINTS.trailing_zeros() as usize;
        let mut w = vec![one];
        for k in 1..POINTS {
            let low = k.trailing_zeros() as usize;
            let step = if low + 1 == digits { -one } else { levels[digits - 2 - low] };
            w.push(w[k & (k - 1)] * step);
        }
        Self(w)
    }

    /// Точка k из m.
    fn at(&self, k: usize, m: usize) -> ComplexDd {
        self.0[(k % m) * (POINTS / m)]
    }
}

/// Ошибка точек [`Wheel`] (десять половинных углов и десять умножений) и степеней
/// радиуса — с запасом.
const WHEEL_ERROR: f64 = 512.0 * U_DD;

fn shift(z: ComplexDd, k: i32) -> ComplexDd {
    ComplexDd::new(z.re.ldexp(k), z.im.ldexp(k))
}

/// P(c + s) = Σ a_j·s^j: коэффициенты по возрастанию степеней и их ошибки.
struct Shifted {
    a: Vec<ComplexDd>,
    e: Vec<f64>,
}

impl Shifted {
    fn new(p: &Scaled, c: ComplexDd) -> Self {
        let mut a: Vec<_> = p.a.iter().map(|x| ComplexDd::new(*x, Dd::ZERO)).collect();
        let mut e = p.m.clone();
        let (n, size) = (a.len(), c.abs());
        // повторное деление на p − c
        for last in (1..n).rev() {
            for k in 1..=last {
                a[k] = a[k] + a[k - 1] * c;
                e[k] += e[k - 1] * size;
            }
        }
        a.reverse();
        e.reverse();
        let unit = 32.0 * n as f64 * U_DD;
        e.iter_mut().for_each(|x| *x *= unit);
        Self { a, e }
    }

    /// Значения на окружности |s| = r, общий двоичный порядок и ошибка значения.
    fn on_circle(&self, r: Radius, m: usize, wheel: &Wheel) -> Option<Ring> {
        // m < 2, степень не больше 61: в f64 помещается
        let next = |p: &Dd| Some(*p * r.m);
        let powers: Vec<Dd> =
            core::iter::successors(Some(Dd::ONE), next).take(self.a.len()).collect();
        let order = |(j, x): (usize, f64)| exponent(x).map(|e| e + r.k * j as i32);
        let sizes =
            self.a.iter().zip(&self.e).zip(&powers).map(|((a, e), p)| (a.abs() + e) * p.hi());
        let top = sizes.enumerate().filter_map(order).max()?;
        let at = |j: usize| r.k * j as i32 - top;
        let one = |(j, (x, p)): (usize, (&ComplexDd, &Dd))| {
            shift(ComplexDd::new(x.re * *p, x.im * *p), at(j))
        };
        let a: Vec<_> = self.a.iter().zip(&powers).enumerate().map(one).collect();
        let (mut size, mut error, mut slope, mut slack) = (0.0, 0.0, 0.0, 0.0);
        for (j, ((a, e), p)) in a.iter().zip(&self.e).zip(&powers).enumerate() {
            let (a, e) = (a.abs(), ldexp(*e * p.hi(), at(j)));
            size += a;
            error += e;
            slope += j as f64 * (a + e);
            slack += j as f64 * e;
        }
        let error = error + 8.0 * a.len() as f64 * U_DD * size + WHEEL_ERROR * slope;
        let value = |i: usize| {
            let u = wheel.at(i, m);
            a.iter().rev().fold(ComplexDd::ZERO, |z, x| z * u + *x)
        };
        let values = (0..m).map(value).collect();
        let coeffs = a.iter().map(|x| x.to_f64()).collect();
        Some(Ring { values, coeffs, exact: a, exponent: top, error, slack })
    }
}

struct Ring {
    values: Vec<ComplexDd>,
    /// a_j·r^j в том же порядке.
    coeffs: Vec<Complex>,
    exact: Vec<ComplexDd>,
    exponent: i32,
    error: f64,
    /// Ошибка |dP/dφ| от ошибок коэффициентов.
    slack: f64,
}

/// |N/D| ≤ top·2^exponent на |p − c| = r, поэтому |α_j| ≤ top·2^exponent·r^(j+1).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bound {
    r: Radius,
    top: f64,
    exponent: i32,
}

impl Ring {
    /// Среднее нулей внутри: (1/2πi·n)∮ s·P′/P ds.
    fn mean(&self, count: usize, r: Radius, wheel: &Wheel) -> ComplexDd {
        let m = self.values.len();
        let sum = self.values.iter().enumerate().fold(ComplexDd::ZERO, |s, (i, z)| {
            let u = wheel.at(i, m);
            // u·dP/du
            let slope = self.exact.iter().enumerate().rev().fold(ComplexDd::ZERO, |v, (j, a)| {
                let j = Dd::from(j as f64);
                v * u + ComplexDd::new(a.re * j, a.im * j)
            });
            s + slope / *z * u
        });
        let by = Dd::from(r.m / (count * m) as f64);
        shift(ComplexDd::new(sum.re * by, sum.im * by), r.k)
    }

    /// Насколько значение на дуге длины `h` рад в обе стороны от каждой точки может
    /// отличаться от значения в ней: три производные в точке и граница четвёртой.
    fn swing(&self, h: f64, wheel: &Wheel) -> Vec<f64> {
        let m = self.values.len();
        // Σ jⁱ|a_j|
        let whole = |i: i32| -> f64 {
            let power = |j: usize| (0..i).fold(1.0, |p, _| p * j as f64);
            self.coeffs.iter().enumerate().map(|(j, a)| power(j) * a.abs()).sum()
        };
        let steps = [h, h * h / 2.0, h * h * h / 6.0];
        // погрешность самих производных в f64 — с запасом
        let noise: f64 = steps.iter().zip(1..).map(|(s, i)| 1e-12 * s * whole(i)).sum();
        let rest = h * h * h * h / 24.0 * whole(4) + noise + h * self.slack;
        let at = |i: usize| {
            let u = wheel.at(i, m).to_f64();
            let mut sums = [Complex::ZERO; 3];
            let mut power = Complex::ONE;
            for (j, a) in self.coeffs.iter().enumerate() {
                let (mut v, j) = (*a * power, j as f64);
                for s in &mut sums {
                    v = v * j;
                    *s = *s + v;
                }
                power = power * u;
            }
            let local: f64 = sums.iter().zip(steps).map(|(d, s)| d.abs() * s).sum();
            (local + rest) * (1.0 + 1e-9)
        };
        (0..m).map(at).collect()
    }
}

/// Окружность, на которой нулей D нет, а внутри их сколько надо.
struct Circle {
    bound: Bound,
    /// N/D в точках и средняя ошибка.
    ratio: Vec<ComplexDd>,
    error: f64,
    /// Среднее полюсов внутри относительно центра.
    mean: ComplexDd,
}

/// `None` — нуль близко к окружности или внутри не `count` нулей.
fn circle(
    (n, d): (&Shifted, &Shifted),
    r: Radius,
    count: usize,
    terms: usize,
    wheel: &Wheel,
) -> Option<Circle> {
    // гармоники выше M − j неотличимы от нужных
    let mut m = (2 * terms).next_power_of_two();
    let den = loop {
        let ring = d.on_circle(r, m, wheel)?;
        // между соседними точками D не доходит до нуля: поворот — главный
        let swing = ring.swing(2.0 * PI / m as f64, wheel);
        let clear = |(z, s): (&ComplexDd, &f64)| z.abs() > s + 2.0 * ring.error;
        if ring.values.iter().zip(&swing).all(clear) {
            break ring;
        }
        // нуль в пределах ошибки: гуще не поможет
        let lost = ring.values.iter().any(|z| z.abs() <= 2.0 * ring.error);
        if lost || m == POINTS {
            return None;
        }
        m *= 2;
    };
    let turn = |i: usize| {
        let (a, b) = (den.values[i].to_f64(), den.values[(i + 1) % m].to_f64());
        let z = b * a.conj();
        atan2(z.im, z.re)
    };
    let inside = ((0..m).map(turn).sum::<f64>() / (2.0 * PI)).round_ties_even();
    if inside != count as f64 {
        return None;
    }
    let num = n.on_circle(r, m, wheel)?;
    let step = PI / m as f64;
    let (up, down) = (num.swing(step, wheel), den.swing(step, wheel));
    let ratio: Vec<_> = num.values.iter().zip(&den.values).map(|(a, b)| *a / *b).collect();
    let (mut top, mut error) = (0.0_f64, 0.0);
    for i in 0..m {
        let (a, b, f) = (num.values[i].abs(), den.values[i].abs(), ratio[i].abs());
        // наибольшее на дуге вокруг точки
        top = top.max((a + up[i] + num.error) / (b - down[i] - den.error));
        error += (num.error + f * den.error) / (b - den.error) + 16.0 * U_DD * f;
    }
    let (top, error) = (top * (1.0 + 1e-9), error / m as f64);
    let exponent = num.exponent - den.exponent;
    let mean = den.mean(count, r, wheel);
    (top.is_finite() && error.is_finite()).then_some(Circle {
        bound: Bound { r, top, exponent },
        ratio,
        error,
        mean,
    })
}

/// α_j = value·2^exponent, ошибка error·2^exponent.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Term {
    value: ComplexDd,
    error: f64,
    exponent: i32,
}

impl Term {
    /// Логарифм ошибки: сравнивать ошибки с разными порядками.
    fn rank(&self) -> f64 {
        ln(self.error) + f64::from(self.exponent) * LN_2
    }
}

/// Разложение вклада скопления.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Moments {
    /// c. У вещественного скопления im = 0; у верхнего из пары — im > 0.
    pub(super) center: ComplexDd,
    /// Полюсов внутри.
    pub(super) count: usize,
    /// Внутри этого круга — все они и никаких других.
    pub(super) disk: f64,
    /// И внутри этого — тоже.
    pub(super) reach: f64,
    terms: Vec<Term>,
    bounds: Vec<Bound>,
    /// p = 2^sigma·x: степени t берутся от 2^sigma·t.
    sigma: i32,
}

/// Где искать: центр, разброс полюсов вокруг него и расстояние до чужих.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub(super) center: ComplexDd,
    pub(super) reach: f64,
    pub(super) gap: f64,
    pub(super) count: usize,
}

impl Moments {
    /// `None` — подходящих окружностей меньше трёх: чужие полюсы близко.
    pub(super) fn new(
        num: &Bounded,
        den: &Bounded,
        place: Place,
        wheel: &Wheel,
        cancel: &dyn Cancel,
    ) -> Option<Self> {
        Self::at_place(num, den, place, wheel, cancel, false)
    }

    fn at_place(
        num: &Bounded,
        den: &Bounded,
        place: Place,
        wheel: &Wheel,
        cancel: &dyn Cancel,
        refined: bool,
    ) -> Option<Self> {
        let Place { center, reach, gap, count } = place;
        let size = center.abs();
        let (base, steps) = if gap.is_finite() {
            (gap / 1.2, &NEAR[..])
        } else {
            let own = reach.max(size);
            (if own > 0.0 { own } else { 1.0 }, &ALONE[..])
        };
        let radii = steps.iter().map(|s| base * exp(-s * LN_2)).filter(|&r| r > 1.1 * reach);
        let radii: Vec<f64> = radii.collect();
        let sigma = exponent(size + *radii.first()?)? + 1;
        let (n, d) = (Scaled::new(num, sigma), Scaled::new(den, sigma));
        let c = shift(center, -sigma);
        let up = sigma + n.exponent - d.exponent;
        let (n, d) = (Shifted::new(&n, c), Shifted::new(&d, c));
        let length = (count * TERMS.0).max(TERMS.1);
        let mut circles: Vec<Circle> = Vec::new();
        let mut misses = 0;
        for r in radii {
            let r = Radius::new(ldexp(r, -sigma))?;
            match circle((&n, &d), r, count, length, wheel) {
                Some(c) => circles.push(c),
                None if circles.is_empty() => {}
                None => misses += 1,
            }
            if cancel.is_cancelled() {
                return None;
            }
            if misses == 2 {
                break;
            }
        }
        if circles.len() < 3 {
            return None;
        }
        // центр по приближённым корням неточен: в формуле для показа это видно
        let (first, last) = (circles[0].bound.r, circles[circles.len() - 1].bound.r);
        // ошибка счёта и гармоники, неотличимые на этих точках
        let doubt = |c: &Circle| {
            let (r, m) = (c.bound.r, c.ratio.len() as f64);
            c.error / c.bound.top + r.fraction(first, m) + last.fraction(r, m)
        };
        let best = circles.iter().map(|c| (doubt(c), c.mean));
        let mean = best.min_by(|a, b| a.0.total_cmp(&b.0))?.1;
        if !refined && count > 1 && mean.abs() > 1e-15 * c.abs().max(circles[0].bound.r.value()) {
            let mean = shift(mean, sigma);
            let im = if center.im.is_zero() { Dd::ZERO } else { center.im + mean.im };
            let place = Place { center: ComplexDd::new(center.re + mean.re, im), ..place };
            return Self::at_place(num, den, place, wheel, cancel, true);
        }
        let bounds: Vec<Bound> = circles.iter().map(|c| c.bound).collect();
        let mut terms: Vec<Term> = Vec::with_capacity(length);
        for j in 0..length {
            let own = circles[1..circles.len() - 1].iter().map(|c| c.moment(j, &bounds, wheel));
            let mut best = own.min_by(|a, b| a.rank().total_cmp(&b.rank()))?;
            if center.im.is_zero() {
                best.value.im = Dd::ZERO;
            }
            best.exponent += up;
            terms.push(best);
        }
        let bounds = bounds.iter().map(|b| Bound { exponent: b.exponent + up, ..*b }).collect();
        let radius = |b: &Circle| ldexp(b.bound.r.value(), sigma);
        let (disk, reach) = (radius(&circles[circles.len() - 1]), radius(&circles[0]));
        Some(Self { center, count, disk, reach, terms, bounds, sigma })
    }

    /// Коэффициент при t^k в записи e^(ct)·Σ A_k·t^k и его ошибка.
    pub(super) fn coefficient(&self, k: usize) -> (ComplexDd, f64) {
        let Some(term) = self.terms.get(k) else { return (ComplexDd::ZERO, f64::INFINITY) };
        let factorial = (1..=k).fold(1.0, |f, i| f * i as f64);
        let up = term.exponent + self.sigma * k as i32;
        let value = shift(term.value, up);
        let value = ComplexDd::new(value.re / Dd::from(factorial), value.im / Dd::from(factorial));
        (value, ldexp(term.error, up) / factorial + 8.0 * U_DD * value.abs())
    }

    /// Вклад в момент t (у верхнего из пары — вместе с сопряжённым) и его ошибка.
    pub(super) fn at(&self, t: f64) -> (Dd, f64) {
        let twice = if self.center.im.is_zero() { 1.0 } else { 2.0 };
        if t == 0.0 {
            let first = &self.terms[0];
            let value = first.value.re.ldexp(first.exponent) * twice;
            return (value, twice * ldexp(first.error, first.exponent));
        }
        let (g, angle) = (self.center.re * t, self.center.im * t);
        let time = ldexp(t, self.sigma);
        let growth = exp(g.hi()) * (1.0 + g.lo());
        let (sum, error) = self.polynomial(time);
        // |вклад| ≤ r·max|N/D|·e^(Re c·t + r·t): при затухании сумма не нужна
        let whole = |b: &Bound| {
            let power = f64::from(b.exponent + b.r.k) * LN_2;
            exp(ln(b.top * b.r.m) + power + g.hi() + time * b.r.value())
        };
        let whole = 1.001 * twice * self.bounds.iter().map(whole).fold(f64::INFINITY, f64::min);
        let size = sum.abs();
        let error = twice * growth * (error + 12.0 * U * size);
        // при переполнении ошибка — NaN
        if error.is_nan() || error >= whole {
            return (Dd::ZERO, whole);
        }
        let (s, k) = (sin(angle.hi()), cos(angle.hi()));
        let (ds, dk) = (sin(angle.lo()), cos(angle.lo()));
        let turn = Complex::new(k * dk - s * ds, s * dk + k * ds);
        let value = (sum.re * turn.re - sum.im * turn.im) * growth * twice;
        (value, error)
    }

    /// Σ α_j·x^j/j! и ошибка вместе с отброшенными степенями.
    fn polynomial(&self, x: f64) -> (ComplexDd, f64) {
        let first = exponent(x).unwrap_or(0);
        let x = ldexp(x, -first);
        // x^j/j! = power·2^order
        let (mut power, mut order) = (Dd::ONE, 0);
        let (mut sum, mut error, mut size) = (ComplexDd::ZERO, 0.0, 0.0);
        let mut rest = f64::INFINITY;
        // r^(j+1) без двоичного порядка
        let mut radii: Vec<f64> = self.bounds.iter().map(|_| 1.0).collect();
        for j in 0..=self.terms.len() {
            if j > 0 {
                power = power * x / Dd::from(j as f64);
                let e = exponent(power.hi()).unwrap_or(0);
                power = power.ldexp(-e);
                order += first + e;
            }
            radii.iter_mut().zip(&self.bounds).for_each(|(p, b)| *p *= b.r.m);
            if j >= self.count {
                // Σ_{i ≥ j} (rx)^i/i! ≤ 2(rx)^j/j! при rx ≤ (j + 1)/2
                let tail = |(b, p): (&Bound, &f64)| {
                    let far = ldexp(x * b.r.m, first + b.r.k) > 0.5 * (j + 1) as f64;
                    let up = b.exponent + b.r.k * (j as i32 + 1) + order;
                    if far { f64::INFINITY } else { 2.0 * ldexp(b.top * p * power.hi(), up) }
                };
                rest = self.bounds.iter().zip(&radii).map(tail).fold(f64::INFINITY, f64::min);
                if rest <= 1e-4 * (U * sum.abs() + error) {
                    break;
                }
            }
            let Some(term) = self.terms.get(j) else { break };
            let up = term.exponent + order;
            let v = shift(ComplexDd::new(term.value.re * power, term.value.im * power), up);
            sum = sum + v;
            size += v.abs();
            error += ldexp(term.error * power.hi(), up);
        }
        (sum, (error + rest) * (1.0 + 1e-9) + 16.0 * self.terms.len() as f64 * U_DD * size)
    }
}

impl Circle {
    /// α_j по этой окружности. `bounds` — все окружности: по соседним видно,
    /// сколько добавляют гармоники, неотличимые на M точках.
    fn moment(&self, j: usize, bounds: &[Bound], wheel: &Wheel) -> Term {
        let m = self.ratio.len();
        let sum = self
            .ratio
            .iter()
            .enumerate()
            .fold(ComplexDd::ZERO, |s, (i, f)| s + *f * wheel.at(i * (j + 1), m));
        let value = shift(sum, -(m.trailing_zeros() as i32));
        let Bound { r, top, exponent } = self.bound;
        let (outer, inner) = ((m - j - 1) as f64, (m + j + 1) as f64);
        let alias = |b: &Bound| {
            let far = b.r.value() > r.value();
            let part = if far { r.fraction(b.r, outer) } else { b.r.fraction(r, inner) };
            4.0 * ldexp(b.top * part, b.exponent - exponent)
        };
        let least = |far: bool| {
            let side = bounds
                .iter()
                .filter(|b| if far { b.r.value() > r.value() } else { b.r.value() < r.value() });
            side.map(alias).fold(f64::INFINITY, f64::min)
        };
        let round = (WHEEL_ERROR + 4.0 * m as f64 * U_DD) * top;
        let error = self.error + round + least(true) + least(false);
        // r^(j+1)
        let power = (0..=j).fold(Dd::ONE, |p, _| p * r.m);
        let value = ComplexDd::new(value.re * power, value.im * power);
        let error = error * power.hi() * (1.0 + 1e-9) + 4.0 * (j + 1) as f64 * U_DD * value.abs();
        Term { value, error, exponent: exponent + r.k * (j as i32 + 1) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Poly;
    use crate::math::{exp10, expm1};

    fn poly(c: &[f64]) -> Bounded {
        Bounded::from(&Poly::new(c.to_vec()).unwrap())
    }

    fn at(center: f64, reach: f64, gap: f64, count: usize) -> Place {
        Place { center: Complex::new(center, 0.0).into(), reach, gap, count }
    }

    /// 1/((p + 1)²(p + 1 + d)(p + 4)) около −1.
    fn cluster(d: f64) -> (Bounded, Moments) {
        let den = Bounded::product(&[
            &poly(&[1.0, 1.0]),
            &poly(&[1.0, 1.0]),
            &poly(&[1.0, 1.0 + d]),
            &poly(&[1.0, 4.0]),
        ])
        .unwrap();
        let place = at(-1.0 - d / 3.0, d, 3.0 - d, 3);
        let m = Moments::new(&poly(&[1.0]), &den, place, &Wheel::new(), &()).unwrap();
        (den, m)
    }

    #[test]
    fn roots_of_unity_are_accurate() {
        let w = Wheel::new();
        // √½ в 32 знака и 10-я степень двойки точек
        let half = w.at(1, 8);
        let want = Dd::from_sum(core::f64::consts::FRAC_1_SQRT_2, -4.833_646_656_726_457e-17);
        assert!([half.re, half.im].iter().all(|x| (*x - want).abs().to_f64() < 1e-31));
        // произведение точек k и M − k — единица, соседние отличаются на первую:
        // ошибка с номером не растёт
        let one = ComplexDd::new(Dd::ONE, Dd::ZERO);
        for k in 1..POINTS {
            let unit = w.at(k, POINTS) * w.at(POINTS - k, POINTS) - one;
            let next = w.at(k, POINTS) * w.at(1, POINTS) - w.at(k + 1, POINTS);
            assert!(unit.abs() < 0.1 * WHEEL_ERROR && next.abs() < 0.1 * WHEEL_ERROR, "{k}");
        }
        assert_eq!(w.at(POINTS / 4, POINTS), ComplexDd::new(Dd::ZERO, Dd::ONE));
    }

    /// Радиус не больше заданного и отличается меньше чем на восьмую.
    #[test]
    fn radii_are_rounded_down() {
        for x in [1.0, 1.1, 1.99, 0.3, 7e-20, 5e30] {
            let r = Radius::new(x).unwrap().value();
            assert!(r <= x && r > x * 0.88, "{x} {r}");
        }
        let (a, b) = (Radius::new(0.75).unwrap(), Radius::new(3.0).unwrap());
        assert!((a.fraction(b, 5.0) * 1024.0 - 1.0).abs() < 1e-8);
    }

    /// Окружность доказывает число нулей и отказывается, если нуль на ней или
    /// рядом, а не гадает.
    #[test]
    fn m_k_082_circle_counts_the_poles() {
        let den = Bounded::product(&[&poly(&[1.0, 1.0]), &poly(&[1.0, 2.0]), &poly(&[1.0, 8.0])]);
        let (n, d) = (Scaled::new(&poly(&[1.0]), 0), Scaled::new(&den.unwrap(), 0));
        let c = ComplexDd::ZERO;
        let (n, d) = (Shifted::new(&n, c), Shifted::new(&d, c));
        let wheel = Wheel::new();
        let inside = |r: f64, count: usize| {
            circle((&n, &d), Radius::new(r).unwrap(), count, 40, &wheel).is_some()
        };
        for (r, count) in [(0.5, 0), (1.5, 1), (4.0, 2), (16.0, 3)] {
            for k in 0..=4 {
                assert_eq!(inside(r, k), k == count, "{r} {k}");
            }
        }
        // нуль на самой окружности и в 10⁻⁴ от неё
        assert!((0..=4).all(|k| !inside(1.0, k) && !inside(2.0, k)));
    }

    /// Граница |N/D| на окружности верна и между точками.
    #[test]
    fn m_k_082_circle_bound_holds_between_the_points() {
        let (num, den) = (poly(&[2.0, -1.0, 3.0]), poly(&[1.0, 0.3, 2.0, 0.9, 0.2]));
        let (n, d) = (Scaled::new(&num, 1), Scaled::new(&den, 1));
        let c: ComplexDd = Complex::new(0.05, 0.1).into();
        let (a, b) = (Shifted::new(&n, c), Shifted::new(&d, c));
        for r in [1.0, 1.375, 6.0] {
            let r = Radius::new(r).unwrap();
            let x = circle((&a, &b), r, 4, 40, &Wheel::new()).unwrap();
            let top = ldexp(x.bound.top, x.bound.exponent);
            let mut most = 0.0_f64;
            for i in 0..5000 {
                let f = f64::from(i) * 2.0 * PI / 5000.0;
                let z = c.to_f64() + Complex::new(cos(f), sin(f)) * r.value();
                let value = |p: &Scaled| p.at(z.into())[0].0.to_f64().abs();
                most = most.max(value(&n) / value(&d));
            }
            assert!(most <= top && top <= 1.5 * most, "{r:?}: {most} {top}");
        }
    }

    /// Коэффициенты против вычетов: α_j = Σ r_i·(z_i − c)^j. Каждое слагаемое
    /// границы на месте: ошибка не меньше настоящей и не раздута.
    #[test]
    fn m_k_082_moments_against_residues() {
        // 1/((p + 1)(p + 1,25)(p + 4)): вычеты 4/3; −16/11; 4/33
        let den = Bounded::product(&[&poly(&[1.0, 1.0]), &poly(&[1.0, 1.25]), &poly(&[1.0, 4.0])]);
        let place = at(-1.125, 0.125, 2.875, 2);
        let m = Moments::new(&poly(&[1.0]), &den.unwrap(), place, &Wheel::new(), &()).unwrap();
        let (first, second) = (Dd::from(4.0) / Dd::from(3.0), Dd::from(-16.0) / Dd::from(11.0));
        let mut factorial = 1.0;
        let mut powers = (Dd::ONE, Dd::ONE);
        for j in 0..24 {
            factorial *= if j > 0 { j as f64 } else { 1.0 };
            let want = (first * powers.0 + second * powers.1) / Dd::from(factorial);
            powers = (powers.0 * 0.125, powers.1 * -0.125);
            let (c, e) = m.coefficient(j);
            let far = (c.re - want).abs().to_f64();
            assert!(far <= e && c.im.is_zero(), "{j}: {far:e} {e:e}");
            assert!(j > 8 || e < 1e-20 * want.abs().to_f64(), "{j}: {e:e}");
        }
        assert!(m.disk > 0.125 && m.disk < m.reach && m.reach < 2.875);
    }

    /// Граница α_j верна у каждой окружности, а не только у лучшей: близкий чужой
    /// полюс добавляет гармоники, неотличимые на этих точках, и они учтены.
    #[test]
    fn m_k_082_every_circle_bounds_its_own_error() {
        // 1/((p + 1)(p + 1,25)(p + 2)): вычеты 4; −16/3; 4/3
        let den = Bounded::product(&[&poly(&[1.0, 1.0]), &poly(&[1.0, 1.25]), &poly(&[1.0, 2.0])]);
        let (n, d) = (Scaled::new(&poly(&[1.0]), 0), Scaled::new(&den.unwrap(), 0));
        let up = n.exponent - d.exponent;
        let c: ComplexDd = Complex::new(-1.125, 0.0).into();
        let (n, d) = (Shifted::new(&n, c), Shifted::new(&d, c));
        let wheel = Wheel::new();
        let radii = [0.8125, 0.75, 0.625, 0.5, 0.375, 0.25, 0.1875, 0.15625];
        let one = |r: f64| circle((&n, &d), Radius::new(r).unwrap(), 2, 40, &wheel).unwrap();
        let circles: Vec<Circle> = radii.map(one).into();
        let bounds: Vec<Bound> = circles.iter().map(|c| c.bound).collect();
        let second = Dd::from(-16.0) / Dd::from(3.0);
        let mut large = 0;
        for c in &circles[1..circles.len() - 1] {
            let mut powers = (Dd::ONE, Dd::ONE);
            for j in 0..40 {
                let want = powers.0 * 4.0 + second * powers.1;
                powers = (powers.0 * 0.125, powers.1 * -0.125);
                let m = c.moment(j, &bounds, &wheel);
                let far = (m.value.re.ldexp(m.exponent + up) - want).abs().to_f64();
                let error = ldexp(m.error, m.exponent + up);
                assert!(far <= error, "{:?} {j}: {far:e} {error:e}", c.bound.r);
                // у больших окружностей и степеней гармоники заметны
                large += usize::from(far > 1e-26);
            }
        }
        assert!(large > 20, "{large}");
        // (p + 1)¹² около −1: коэффициенты D почти уничтожаются, и главное — ошибка
        // самого D. α₁₁ = 10⁻¹²/0,1¹², остальные — нули
        let den = Bounded::product(&[&poly(&[0.1, 0.1]); 12]).unwrap();
        let main = Dd::from(1e-12) / (0..12).fold(Dd::ONE, |p, _| p * 0.1);
        let (n, d) = (Scaled::new(&poly(&[1e-12]), 0), Scaled::new(&den, 0));
        let up = n.exponent - d.exponent;
        let c: ComplexDd = Complex::new(-1.0, 0.0).into();
        let (n, d) = (Shifted::new(&n, c), Shifted::new(&d, c));
        let radii = [1.0, 0.75, 0.5, 0.375, 0.25, 0.1875, 0.15625];
        let one = |r: f64| circle((&n, &d), Radius::new(r).unwrap(), 12, 40, &wheel).unwrap();
        let circles: Vec<Circle> = radii.map(one).into();
        let bounds: Vec<Bound> = circles.iter().map(|c| c.bound).collect();
        let mut large = 0;
        for c in &circles[1..circles.len() - 1] {
            for j in 0..40 {
                let m = c.moment(j, &bounds, &wheel);
                let want = if j == 11 { main } else { Dd::ZERO };
                let far = (m.value.re.ldexp(m.exponent + up) - want).abs().to_f64();
                assert!(far <= ldexp(m.error, m.exponent + up), "{:?} {j}: {far:e}", c.bound.r);
                let round = WHEEL_ERROR * c.bound.top;
                large += usize::from(far > ldexp(round, m.exponent + up));
            }
        }
        assert!(large > 5, "{large}");
    }

    /// Ошибка суммы при всех t: и когда ряд обрывается, и когда всё затухло.
    #[test]
    fn m_k_082_cluster_error_holds_at_any_time() {
        for d in [0.0, 1e-12, 1e-3, 0.2] {
            let (_, m) = cluster(d);
            let d = (1.0 + d) - 1.0;
            for k in 0..=80 {
                let t = exp10(-4.0 + f64::from(k) / 10.0);
                let (v, e) = m.at(t);
                assert!(e.is_finite() && e >= 0.0, "{d} {t}");
                if d != 0.0 && d < 0.1 {
                    continue;
                }
                // вычеты: при −1 — кратный, при −1 − d и −4 — простые
                let want = if d == 0.0 {
                    // 1/((p + 1)³(p + 4)): (t²/6 − t/9 + 1/27)·e^(−t)
                    (t * t / 6.0 - t / 9.0 + 1.0 / 27.0) * exp(-t)
                } else {
                    // F = 1/((p + 1 + d)(p + 4)): F(−1) = 1/3d, F′(−1) = −(3 + d)/(9d²)
                    let own = t / (3.0 * d) - (3.0 + d) / (9.0 * d * d);
                    (own + (exp(-d * t)) / (d * d * (3.0 - d))) * exp(-t)
                };
                let noise = 1e-13 * exp(-t) * (1.0 + t * t);
                assert!((v.to_f64() - want).abs() <= e + noise, "{d} {t}: {v:?} {e:e} {want}");
            }
        }
        // мало t: значение скопления — не ноль, а граница мала относительно него
        let (_, m) = cluster(1e-9);
        let (v, e) = m.at(1e-3);
        assert!(e < 1e-14 * v.to_f64().abs() && expm1(e) >= 0.0);
    }

    /// Чужой полюс рядом — разложения нет; отмена останавливает счёт.
    #[test]
    fn m_k_082_no_room_for_circles() {
        let (den, _) = cluster(0.2);
        let one = poly(&[1.0]);
        let wheel = Wheel::new();
        // считаем два полюса скоплением, хотя третий в 0,2
        assert!(Moments::new(&one, &den, at(-1.0, 0.15, 0.2, 2), &wheel, &()).is_none());
        // неверное число полюсов
        assert!(Moments::new(&one, &den, at(-1.07, 0.2, 2.8, 2), &wheel, &()).is_none());
        let stop = std::sync::atomic::AtomicBool::new(true);
        assert!(Moments::new(&one, &den, at(-1.07, 0.2, 2.8, 3), &wheel, &stop).is_none());
    }
}
