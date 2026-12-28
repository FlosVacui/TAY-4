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

use core::cell::OnceCell;
use core::f64::consts::{LN_2, PI};

use super::Scaled;
use crate::cancel::Cancel;
use crate::complex::{Complex, ComplexDd};
use crate::dd::Dd;
use crate::math::{atan2, cos, exp, exponent, ldexp, ln, sin};
use crate::poly::Bounded;
use crate::{U, U_DD};

/// Степеней t в разложении на полюс: к моменту, когда вклад m полюсов наибольший,
/// существенны около e·m степеней.
const PER_POLE: usize = 3;
/// Степеней не меньше: у скопления с заметным разбросом и у точки.
const TERMS: (usize, usize) = (40, 16);
/// Степеней, когда обычного числа мало. У широкого набора полюсов к моменту t нужно
/// около 3rt степеней, а не e·m: быстрый полюс увеличивает r (R-5.6b-27).
const MANY: usize = 192;
/// Разброс, с которого скопление — уже не точка, в долях модуля.
const POINT: f64 = 1e-3;
/// Наибольшее число точек окружности.
const POINTS: usize = 1024;
/// Радиусы от расстояния до чужих полюсов, −log₂: чем больше радиус, тем точнее
/// счёт.
const NEAR: [f64; 8] = [0.0, 0.25, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0];
/// Радиусы от масштаба самого скопления, log₂: большие — точность при малых t. От
/// чужих полюсов они не зависят, иначе быстрый полюс вдали отнял бы все радиусы
/// нужного размера (R-5.6b-16). Самая большая — чтобы оценить лишние гармоники
/// остальных; промежуточные не нужны: при малых t точнее ряд в начале.
const OWN: [f64; 5] = [24.0, 3.0, 2.0, 1.0, 0.0];
/// Радиусы от разброса скопления, log₂: ошибка растёт как e^(rt), а r не меньше
/// разброса, поэтому важен каждый близкий к нему.
const WIDE: [f64; 7] = [4.0, 2.5, 1.5, 1.0, 0.75, 0.5, 0.25];
/// Наименьший радиус, −log₂ от масштаба скопления.
const LEAST: f64 = 25.0;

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

/// Корни из единицы: у каждого числа точек M — своя таблица e^(2πjk/M), k < M,
/// по требованию.
#[derive(Default)]
pub(super) struct Wheel([OnceCell<Vec<ComplexDd>>; POINTS.trailing_zeros() as usize + 1]);

/// √x, x > 0.
fn root(x: Dd) -> Dd {
    let s = x.hi().sqrt();
    let rest = x - Dd::from_prod(s, s);
    Dd::from(s) + Dd::from(rest.hi() / (2.0 * s))
}

impl Wheel {
    /// Все точки: `points` — степень двойки не меньше четырёх.
    fn table(points: usize) -> Vec<ComplexDd> {
        // половинные углы от 90°: levels[i] = e^(2πj/2^(i + 2))
        let (mut c, mut s) = (Dd::ZERO, Dd::ONE);
        let mut levels = vec![ComplexDd::new(c, s)];
        let mut m = 4;
        while m < points {
            let half = root((Dd::ONE + c) * 0.5);
            (c, s) = (half, s / (half * 2.0));
            levels.push(ComplexDd::new(c, s));
            m *= 2;
        }
        // точка — произведение по двоичным цифрам номера: не больше десяти
        // умножений, ошибка с номером не копится
        let one = ComplexDd::new(Dd::ONE, Dd::ZERO);
        let digits = points.trailing_zeros() as usize;
        let mut w = vec![one];
        for k in 1..points {
            let low = k.trailing_zeros() as usize;
            let step = if low + 1 == digits { -one } else { levels[digits - 2 - low] };
            w.push(w[k & (k - 1)] * step);
        }
        w
    }

    /// Точки окружности из m.
    fn points(&self, m: usize) -> &[ComplexDd] {
        self.0[m.trailing_zeros() as usize].get_or_init(|| Self::table(m))
    }

    /// Точка k из m.
    fn at(&self, k: usize, m: usize) -> ComplexDd {
        self.points(m)[k % m]
    }
}

/// Ошибка точек [`Wheel`] (десять половинных углов и десять умножений) и степеней
/// радиуса — с запасом.
const WHEEL_ERROR: f64 = 512.0 * U_DD;

fn shift(z: ComplexDd, k: i32) -> ComplexDd {
    ComplexDd::new(z.re.ldexp(k), z.im.ldexp(k))
}

/// Радиусы окружностей вокруг скопления, от большего к меньшему.
///
/// Малые нужны при больших t: ошибка растёт как e^(rt). Но у кратности m счёт на
/// радиусе r теряет цифры как r^(−m), поэтому чем больше m, тем чаще шаг: иначе
/// между годным радиусом и негодным осталась бы дыра.
///
/// У полюса в нуле нет ни модуля, ни разброса: его масштаб — расстояние до ближайшего
/// чужого полюса. Единица годилась бы только системе с секундами: у медленной нужных
/// радиусов не нашлось бы (R-5.6b-28). Чужих нет — масштаба нет вовсе, и единица не хуже
/// любого числа.
fn radii(size: f64, reach: f64, gap: f64, count: usize) -> Vec<f64> {
    let own = size.max(reach);
    let own = if own > 0.0 {
        own
    } else if gap.is_finite() {
        gap
    } else {
        1.0
    };
    let far = gap / 1.2;
    let near = NEAR.iter().map(|s| far * exp(-s * LN_2)).filter(|r| r.is_finite());
    let step = (12.0 / count as f64).clamp(0.5, 6.0);
    let small = (0..).map(|k| 1.0 + step * f64::from(k)).take_while(|s| *s <= LEAST);
    let scale = OWN.iter().copied().chain(small.map(|s| -s)).map(|s| own * exp(s * LN_2));
    let wide = WIDE.iter().map(|s| reach * exp(s * LN_2));
    let mut all: Vec<f64> = near.chain(scale).chain(wide).collect();
    all.retain(|&r| r > 1.1 * reach && r <= far);
    all.sort_by(|a, b| b.total_cmp(a));
    // почти одинаковые радиусы нового не дают
    all.dedup_by(|b, a| *b > 0.85 * *a);
    all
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
    /// `real` — центр вещественный: точки сопряжены, считается половина.
    fn on_circle(&self, r: Radius, m: usize, real: bool, wheel: &Wheel) -> Option<Ring> {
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
        // MIN_POSITIVE: степени, ушедшие ниже f64
        let error =
            error + 8.0 * a.len() as f64 * U_DD * size + WHEEL_ERROR * slope + f64::MIN_POSITIVE;
        let value = |i: usize| {
            let u = wheel.at(i, m);
            a.iter().rev().fold(ComplexDd::ZERO, |z, x| z * u + *x)
        };
        let values = mirrored(m, real, value, |z| z.conj());
        let coeffs = a.iter().map(|x| x.to_f64()).collect();
        Some(Ring { values, coeffs, exact: a, real, exponent: top, error, slack })
    }
}

/// Значения в m точках окружности; при вещественном центре вторая половина —
/// зеркало первой.
fn mirrored<T: Copy>(
    m: usize,
    real: bool,
    at: impl Fn(usize) -> T,
    conj: impl Fn(T) -> T,
) -> Vec<T> {
    if !real {
        return (0..m).map(at).collect();
    }
    let half: Vec<T> = (0..=m / 2).map(at).collect();
    let rest: Vec<T> = (1..m / 2).rev().map(|i| conj(half[i])).collect();
    half.into_iter().chain(rest).collect()
}

struct Ring {
    values: Vec<ComplexDd>,
    /// a_j·r^j в том же порядке.
    coeffs: Vec<Complex>,
    exact: Vec<ComplexDd>,
    real: bool,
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
        mirrored(m, self.real, at, |x| x)
    }
}

/// Окружность, на которой нулей D нет, а внутри их сколько надо.
struct Circle {
    bound: Bound,
    /// N/D в точках и средняя ошибка.
    ratio: Vec<ComplexDd>,
    error: f64,
    /// D на окружности и двоичный порядок её масштаба.
    den: Ring,
    sigma: i32,
}

/// N и D, сдвинутые в центр скопления в масштабе p = 2^sigma·x.
struct Local {
    num: Shifted,
    den: Shifted,
    /// Общий двоичный порядок N/D.
    exponent: i32,
    sigma: i32,
    /// Центр вещественный.
    real: bool,
}

impl Local {
    fn new(num: &Bounded, den: &Bounded, center: ComplexDd, sigma: i32) -> Self {
        let (n, d) = (Scaled::new(num, sigma), Scaled::new(den, sigma));
        let c = shift(center, -sigma);
        Self {
            num: Shifted::new(&n, c),
            den: Shifted::new(&d, c),
            exponent: n.exponent - d.exponent,
            sigma,
            real: center.im.is_zero(),
        }
    }
}

/// `None` — нуль близко к окружности |p − c| = r или внутри не `count` нулей.
fn circle(local: &Local, r: Radius, count: usize, terms: usize, wheel: &Wheel) -> Option<Circle> {
    let (n, d, real) = (&local.num, &local.den, local.real);
    // в масштабе x
    let x = Radius { k: r.k - local.sigma, ..r };
    // гармоники выше M − j неотличимы от нужных
    let mut m = (2 * terms).next_power_of_two();
    let (den, down) = loop {
        let ring = d.on_circle(x, m, real, wheel)?;
        // на полушаге в обе стороны D отличается от значения в точке меньше чем на
        // него само: нулей нет, поворот там меньше π/2, а между соседями — меньше π,
        // то есть главный. Полтора — запас, чтобы |N/D| не вырос между точками
        let swing = ring.swing(PI / m as f64, wheel);
        let clear = |(z, s): (&ComplexDd, &f64)| z.abs() > 1.5 * s + 2.0 * ring.error;
        if ring.values.iter().zip(&swing).all(clear) {
            break (ring, swing);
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
    let num = n.on_circle(x, m, real, wheel)?;
    let up = num.swing(PI / m as f64, wheel);
    let ratio: Vec<_> = num.values.iter().zip(&den.values).map(|(a, b)| *a / *b).collect();
    let (mut top, mut error) = (0.0_f64, 0.0);
    for i in 0..m {
        let (a, b, f) = (num.values[i].abs(), den.values[i].abs(), ratio[i].abs());
        // наибольшее на дуге вокруг точки
        top = top.max((a + up[i] + num.error) / (b - down[i] - den.error));
        error += (num.error + f * den.error) / (b - den.error) + 16.0 * U_DD * f;
    }
    let (top, error) = (top * (1.0 + 1e-9), error / m as f64);
    let exponent = num.exponent - den.exponent + local.exponent;
    (top.is_finite() && error.is_finite()).then_some(Circle {
        bound: Bound { r, top, exponent },
        ratio,
        error,
        den,
        sigma: local.sigma,
    })
}

/// Две единицы младшего разряда у денормальных чисел, 2⁻¹⁰⁷³.
pub(super) const TINY: f64 = 1e-323;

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
    /// ln(J!), J — число степеней.
    factorial: f64,
}

/// Где искать: центр, разброс полюсов вокруг него и расстояние до чужих.
#[derive(Clone, Copy, Debug, PartialEq)]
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
        Self::at_place(num, den, place, (0, wheel), cancel, false)
    }

    /// То же с [`MANY`] степенями.
    pub(super) fn long(
        num: &Bounded,
        den: &Bounded,
        place: Place,
        wheel: &Wheel,
        cancel: &dyn Cancel,
    ) -> Option<Self> {
        Self::at_place(num, den, place, (MANY, wheel), cancel, false)
    }

    fn at_place(
        num: &Bounded,
        den: &Bounded,
        place: Place,
        (asked, wheel): (usize, &Wheel),
        cancel: &dyn Cancel,
        refined: bool,
    ) -> Option<Self> {
        let Place { center, reach, gap, count } = place;
        let size = center.abs();
        // вещественная часть ниже точности среднего — ноль: пара на самой оси
        let on_axis = center.re.abs().to_f64() < 1e-24 * size;
        let center = if on_axis { ComplexDd::new(Dd::ZERO, center.im) } else { center };
        let least = if reach <= POINT * size { TERMS.1 } else { TERMS.0 };
        let length = (count * PER_POLE).max(least).max(asked);
        let mut circles: Vec<Circle> = Vec::new();
        let mut local: Option<Local> = None;
        let mut misses = 0;
        for r in radii(size, reach, gap, count) {
            // масштаб — по самой окружности: при общем для всех старшие степени
            // уходили бы ниже f64 (R-5.6b-17)
            let sigma = exponent(size + r)? + 1;
            if local.as_ref().is_none_or(|l| l.sigma != sigma) {
                local = Some(Local::new(num, den, center, sigma));
            }
            match circle(local.as_ref()?, Radius::new(r)?, count, length, wheel) {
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
        if !refined && count > 1 {
            let (first, last) = (circles[0].bound.r, circles[circles.len() - 1].bound.r);
            // ошибка счёта и гармоники, неотличимые на этих точках
            let doubt = |c: &Circle| {
                let (r, m) = (c.bound.r, c.ratio.len() as f64);
                c.error / c.bound.top + r.fraction(first, m) + last.fraction(r, m)
            };
            let best = circles.iter().map(|c| (doubt(c), c));
            let best = best.min_by(|a, b| a.0.total_cmp(&b.0))?.1;
            let mean = shift(best.den.mean(count, best.scaled(), wheel), best.sigma);
            // среднее известно с точностью до доли радиуса: ноль остаётся нулём
            if mean.abs() > 1e-15 * size.max(best.bound.r.value()) {
                let im = if center.im.is_zero() { Dd::ZERO } else { center.im + mean.im };
                let place = Place { center: ComplexDd::new(center.re + mean.re, im), ..place };
                return Self::at_place(num, den, place, (asked, wheel), cancel, true);
            }
        }
        let bounds: Vec<Bound> = circles.iter().map(|c| c.bound).collect();
        let mut terms: Vec<Term> = Vec::with_capacity(length);
        for j in 0..length {
            // сами интегралы дороги: сначала — где ошибка меньше
            let own = circles[1..circles.len() - 1].iter();
            let own = own.map(|c| (c.doubt(j, &bounds), c));
            let best = own.min_by(|a, b| a.0.rank().total_cmp(&b.0.rank()))?;
            terms.push(best.1.moment(j, &bounds, wheel));
        }
        let radius = |b: &Circle| b.bound.r.value();
        let (disk, reach) = (radius(&circles[circles.len() - 1]), radius(&circles[0]));
        let factorial = (1..=length).map(|i| ln(i as f64)).sum();
        Some(Self { center, count, disk, reach, terms, bounds, factorial })
    }

    /// Коэффициент при t^k в записи e^(ct)·Σ A_k·t^k и его ошибка.
    pub(super) fn coefficient(&self, k: usize) -> (ComplexDd, f64) {
        let Some(term) = self.terms.get(k) else { return (ComplexDd::ZERO, f64::INFINITY) };
        let factorial = (1..=k).fold(1.0, |f, i| f * i as f64);
        let up = term.exponent;
        let value = shift(term.value, up);
        let value = ComplexDd::new(value.re / Dd::from(factorial), value.im / Dd::from(factorial));
        (value, ldexp(term.error, up) / factorial + 8.0 * U_DD * value.abs())
    }

    /// Степеней t в разложении.
    pub(super) fn len(&self) -> usize {
        self.terms.len()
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
        let growth = exp(g.hi()) * (1.0 + g.lo());
        let (sum, error) = self.polynomial(t);
        let whole = twice * self.whole(t);
        let size = sum.abs();
        // TINY: множитель ниже 2⁻¹⁰²² известен с точностью до младшего бита, а
        // сумма бывает велика (R-5.6b-22)
        let known = error < size;
        let error = twice * (growth * (error + 12.0 * U * size) + TINY * (size + error));
        // само значение вне f64: это не потеря цифр, а рост
        if known && !(twice * growth * size).is_finite() {
            return (Dd::from(f64::INFINITY), f64::INFINITY);
        }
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

    /// |вклад| ≤ r·max|N/D|·e^(Re c·t + r·t): при затухании сумма не нужна.
    fn whole(&self, t: f64) -> f64 {
        let one = |b: &Bound| {
            let power = f64::from(b.exponent + b.r.k) * LN_2;
            let growth = self.center.re.to_f64() * t + t * b.r.value();
            exp(ln(b.top * b.r.m) + power + growth)
        };
        1.001 * self.bounds.iter().map(one).fold(f64::INFINITY, f64::min)
    }

    /// Степени t сверх [`Moments::len`] в момент t, по модулю.
    pub(super) fn tail(&self, t: f64) -> f64 {
        if t == 0.0 {
            return 0.0;
        }
        let terms = self.terms.len();
        let factorial = self.factorial;
        // Σ_{i ≥ j} (rt)^i/i! ≤ 2(rt)^j/j! при rt ≤ (j + 1)/2
        let one = |b: &Bound| {
            let turns = b.r.value() * t;
            if turns > 0.5 * (terms + 1) as f64 {
                return f64::INFINITY;
            }
            let size = ln(2.001 * b.top * b.r.m) + f64::from(b.exponent + b.r.k) * LN_2;
            exp(size + terms as f64 * ln(turns) - factorial + self.center.re.to_f64() * t)
        };
        let tail = self.bounds.iter().map(one).fold(f64::INFINITY, f64::min);
        if tail.is_finite() { tail } else { self.at(t).1 }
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
        let round = 16.0 * self.terms.len() as f64 * U_DD * size + f64::MIN_POSITIVE;
        (sum, (error + rest) * (1.0 + 1e-9) + round)
    }
}

impl Circle {
    /// Радиус в масштабе, в котором посчитано кольцо.
    fn scaled(&self) -> Radius {
        Radius { k: self.bound.r.k - self.sigma, ..self.bound.r }
    }

    /// Ошибка α_j по этой окружности, без самого числа. `bounds` — все окружности:
    /// по соседним видно, сколько добавляют гармоники, неотличимые на M точках.
    fn doubt(&self, j: usize, bounds: &[Bound]) -> Term {
        let m = self.ratio.len();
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
        // r^(j+1); |α_j| ≤ top·r^(j+1)
        let power = (0..=j).fold(1.0, |p, _| p * r.m);
        let error = (error + 4.0 * (j + 1) as f64 * U_DD * top) * power * (1.0 + 1e-9);
        Term { value: ComplexDd::ZERO, error, exponent: exponent + r.k * (j as i32 + 1) }
    }

    /// α_j и ошибка.
    fn moment(&self, j: usize, bounds: &[Bound], wheel: &Wheel) -> Term {
        let m = self.ratio.len();
        let part = |i: usize| self.ratio[i] * wheel.at(i * (j + 1), m);
        let sum = if self.den.real {
            // точки сопряжены: сумма вещественна
            let inner = (1..m / 2).fold(Dd::ZERO, |s, i| s + part(i).re);
            ComplexDd::new(inner * 2.0 + part(0).re + part(m / 2).re, Dd::ZERO)
        } else {
            (0..m).fold(ComplexDd::ZERO, |s, i| s + part(i))
        };
        let value = shift(sum, -(m.trailing_zeros() as i32));
        let power = (0..=j).fold(Dd::ONE, |p, _| p * self.bound.r.m);
        let value = ComplexDd::new(value.re * power, value.im * power);
        Term { value, ..self.doubt(j, bounds) }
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

    fn power(c: &[f64], n: usize) -> Bounded {
        (1..n).fold(poly(c), |p, _| p.mul(&poly(c)).unwrap())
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
        let m = Moments::new(&poly(&[1.0]), &den, place, &Wheel::default(), &()).unwrap();
        (den, m)
    }

    #[test]
    fn roots_of_unity_are_accurate() {
        let w = Wheel::default();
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
        let local = Local::new(&poly(&[1.0]), &den.unwrap(), ComplexDd::ZERO, 0);
        let wheel = Wheel::default();
        let inside = |r: f64, count: usize| {
            circle(&local, Radius::new(r).unwrap(), count, 40, &wheel).is_some()
        };
        for (r, count) in [(0.5, 0), (1.5, 1), (4.0, 2), (16.0, 3)] {
            for k in 0..=4 {
                assert_eq!(inside(r, k), k == count, "{r} {k}");
            }
        }
        // нуль на самой окружности и в 10⁻⁴ от неё
        assert!((0..=4).all(|k| !inside(1.0, k) && !inside(2.0, k)));
    }

    /// Нуль на самой окружности ровно посередине между точками: по значениям в них
    /// его не видно.
    #[test]
    fn m_k_082_zero_between_the_points_is_seen() {
        // p² + 1024²: второй нуль далеко, и около окружности D — прямая
        let half = PI / 32.0;
        let den = poly(&[1.0, 0.0, 1024.0 * 1024.0]);
        let c = Complex::new(-cos(half), 1024.0 - sin(half));
        let local = Local::new(&poly(&[1.0]), &den, c.into(), 0);
        let r = Radius::new(1.0).unwrap();
        for count in 0..=2 {
            assert!(circle(&local, r, count, 16, &Wheel::default()).is_none(), "{count}");
        }
    }

    /// Граница |N/D| на окружности верна и между точками.
    #[test]
    fn m_k_082_circle_bound_holds_between_the_points() {
        let (num, den) = (poly(&[2.0, -1.0, 3.0]), poly(&[1.0, 0.3, 2.0, 0.9, 0.2]));
        let c: ComplexDd = Complex::new(0.05, 0.1).into();
        let local = Local::new(&num, &den, c, 1);
        let (n, d) = (Scaled::new(&num, 1), Scaled::new(&den, 1));
        let up = n.exponent - d.exponent;
        for r in [2.0, 2.75, 12.0] {
            let r = Radius::new(r).unwrap();
            let x = circle(&local, r, 4, 40, &Wheel::default()).unwrap();
            let top = ldexp(x.bound.top, x.bound.exponent - up);
            let mut most = 0.0_f64;
            for i in 0..5000 {
                let f = f64::from(i) * 2.0 * PI / 5000.0;
                let z = c.to_f64() + Complex::new(cos(f), sin(f)) * r.value();
                let value = |p: &Scaled| p.at((z * 0.5).into())[0].0.to_f64().abs();
                most = most.max(value(&n) / value(&d));
            }
            assert!(most <= top && top <= 1.5 * most, "{r:?}: {most} {top}");
        }
    }

    fn ring(p: &Bounded, m: usize) -> Ring {
        let scaled = Scaled::new(p, 0);
        let shifted = Shifted::new(&scaled, ComplexDd::ZERO);
        let r = Radius::new(1.0).unwrap();
        let one = shifted.on_circle(r, m, true, &Wheel::default()).unwrap();
        Ring { exponent: one.exponent + scaled.exponent, ..one }
    }

    /// Каждая производная в границе между точками нужна: у (s − 1)ⁿ в точке s = 1
    /// первые n − 1 нулевые, и всё изменение даёт n-я.
    #[test]
    fn m_k_082_swing_needs_every_derivative() {
        let m = 64;
        let h = PI / m as f64;
        for n in 1..=4 {
            let one = ring(&power(&[1.0, -1.0], n), m);
            let step = Complex::new(cos(h) - 1.0, sin(h)).abs();
            let far = (0..n).fold(1.0, |f, _| f * step);
            let found = ldexp(one.swing(h, &Wheel::default())[0], one.exponent);
            // четвёртая — граница для всей окружности, она грубее
            let loose = if n < 4 { 2.0 } else { 50.0 };
            assert!(found >= far && found < loose * far, "{n}: {found:e} {far:e}");
        }
    }

    /// Ошибки коэффициентов входят и в значения на окружности, и в изменение между
    /// точками, а неточность самих точек — в значения.
    #[test]
    fn m_k_082_ring_carries_the_errors_of_its_data() {
        let (m, h) = (64, PI / 64.0);
        // коэффициенты ничтожны, мажоранты — единицы
        let small = Poly::new(vec![Dd::from(1e-40); 3]).unwrap();
        let loose = Bounded::new(small.clone(), Poly::new(vec![1.0; 3]).unwrap()).unwrap();
        let one = ring(&loose, m);
        assert!(ldexp(one.error, one.exponent) >= 3.0 * U_DD, "{:e}", one.error);
        let swing = one.swing(h, &Wheel::default());
        // Σ k·|δa_k| = (1 + 2)·δ
        assert!(swing.iter().all(|s| ldexp(*s, one.exponent) >= 3.0 * h * U_DD), "{swing:?}");
        // точка сдвинута на δ — s²⁰ меняется на 20δ
        let one = ring(&power(&[1.0, 0.0], 20), m);
        assert!(ldexp(one.error, one.exponent) >= 20.0 * WHEEL_ERROR, "{:e}", one.error);
        // ошибка числителя доходит до N/D
        let local = Local::new(&loose, &poly(&[1.0, 0.0, 0.0, 0.0]), ComplexDd::ZERO, 0);
        let one = circle(&local, Radius::new(1.0).unwrap(), 3, 16, &Wheel::default()).unwrap();
        assert!(ldexp(one.error, one.bound.exponent) >= 3.0 * U_DD, "{:e}", one.error);
        // и сдвиг точек — до коэффициентов
        let local = Local::new(&poly(&[1.0]), &power(&[1.0, 0.0], 3), ComplexDd::ZERO, 0);
        let one = circle(&local, Radius::new(1.0).unwrap(), 3, 16, &Wheel::default()).unwrap();
        let far = |r: f64| Bound { r: Radius::new(r).unwrap(), top: 1e-60, exponent: 0 };
        let error = one.doubt(0, &[far(1e12), one.bound, far(1e-12)]).error;
        let least = one.error + WHEEL_ERROR * one.bound.top;
        assert!(error >= least && error < 2.0 * least, "{error:e} {least:e}");
    }

    /// Наибольшее |N/D| между точками видно, даже если в самих точках его нет.
    #[test]
    fn m_k_082_circle_bound_sees_between_the_points() {
        let one = |num: &Bounded, den: &Bounded, count: usize| {
            let local = Local::new(num, den, ComplexDd::ZERO, 0);
            let r = Radius::new(1.0).unwrap();
            let x = circle(&local, r, count, 16, &Wheel::default()).unwrap();
            assert_eq!(x.ratio.len(), 32);
            ldexp(x.bound.top, x.bound.exponent)
        };
        // s³² − 1 в точках — ноль, между ними — 2
        let mut c = vec![0.0; 33];
        (c[0], c[32]) = (1.0, -1.0);
        assert!(one(&poly(&c), &poly(&[1.0, 0.0]), 1) >= 2.0);
        // 1 + 0,03·s³²: в точках 1,03, между ними 0,97
        (c[0], c[32]) = (0.03, 1.0);
        assert!(one(&poly(&[1.0]), &poly(&c), 0) >= 1.0 / 0.97);
    }

    /// Общая граница вклада включает радиус, а хвост ряда не обещает лишнего.
    #[test]
    fn m_k_082_whole_contribution_and_the_tail() {
        // 1/(p + 1)/(p + 9): вклад −1 — e^(−t)/8
        let den = poly(&[1.0, 1.0]).mul(&poly(&[1.0, 9.0])).unwrap();
        let place = at(-1.0, 0.0, 8.0, 1);
        let m = Moments::new(&poly(&[1.0]), &den, place, &Wheel::default(), &()).unwrap();
        for t in [1e-3, 0.1, 1.0, 10.0] {
            assert!(m.whole(t) >= exp(-t) / 8.0, "{t}");
        }
        // Σ_{i ≥ j}(rt)^i/i! оценивается первым слагаемым только при rt ≤ (j + 1)/2
        let least = m.bounds.iter().map(|b| b.r.value()).fold(f64::INFINITY, f64::min);
        let edge = 0.5 * (m.len() + 1) as f64 / least;
        assert!(m.polynomial(0.9 * edge).1.is_finite());
        assert_eq!(m.polynomial(1.1 * edge).1, f64::INFINITY);
    }

    /// t и t·e^(−0,1·t): mpmath, 60 знаков.
    const LONG: [(f64, f64); 3] = [
        (4999.3, 3.820048360446329e-214),
        (6001.7, 1.342007920953527e-257),
        (6999.9, 6.971037970614865e-301),
    ];

    /// Показатель −at и угол ωt не помещаются в f64: младшие слова дают 10⁻¹⁴.
    #[test]
    fn m_k_082_long_exponent_keeps_its_low_word() {
        // 1/(p + 0,1)²: w = t·e^(−at), a — двоичное 0,1
        let den = power(&[1.0, 0.1], 2);
        let m = Moments::new(
            &poly(&[1.0]),
            &den,
            at(-0.1, 0.0, f64::INFINITY, 2),
            &Wheel::default(),
            &(),
        );
        let m = m.unwrap();
        for (t, want) in LONG {
            let (v, e) = m.at(t);
            assert!(
                (v.to_f64() - want).abs() <= e + 2.0 * U * want && e < 1e-14 * want,
                "{t}: {v:?} {want:e}"
            );
        }
    }

    /// Коэффициенты против вычетов: α_j = Σ r_i·(z_i − c)^j. Каждое слагаемое
    /// границы на месте: ошибка не меньше настоящей и не раздута.
    #[test]
    fn m_k_082_moments_against_residues() {
        // 1/((p + 1)(p + 1,25)(p + 4)): вычеты 4/3; −16/11; 4/33
        let den = Bounded::product(&[&poly(&[1.0, 1.0]), &poly(&[1.0, 1.25]), &poly(&[1.0, 4.0])]);
        let place = at(-1.125, 0.125, 2.875, 2);
        let m = Moments::new(&poly(&[1.0]), &den.unwrap(), place, &Wheel::default(), &()).unwrap();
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
        let c: ComplexDd = Complex::new(-1.125, 0.0).into();
        let local = Local::new(&poly(&[1.0]), &den.unwrap(), c, 1);
        let wheel = Wheel::default();
        let radii = [0.8125, 0.75, 0.625, 0.5, 0.375, 0.25, 0.1875, 0.15625];
        let one = |r: f64| circle(&local, Radius::new(r).unwrap(), 2, 40, &wheel).unwrap();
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
                let far = (m.value.re.ldexp(m.exponent) - want).abs().to_f64();
                let error = ldexp(m.error, m.exponent);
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
        let local = Local::new(&poly(&[1e-12]), &den, Complex::new(-1.0, 0.0).into(), 1);
        let radii = [1.0, 0.75, 0.5, 0.375, 0.25, 0.1875, 0.15625];
        let one = |r: f64| circle(&local, Radius::new(r).unwrap(), 12, 40, &wheel).unwrap();
        let circles: Vec<Circle> = radii.map(one).into();
        let bounds: Vec<Bound> = circles.iter().map(|c| c.bound).collect();
        let mut large = 0;
        for c in &circles[1..circles.len() - 1] {
            for j in 0..40 {
                let m = c.moment(j, &bounds, &wheel);
                let want = if j == 11 { main } else { Dd::ZERO };
                let far = (m.value.re.ldexp(m.exponent) - want).abs().to_f64();
                assert!(far <= ldexp(m.error, m.exponent), "{:?} {j}: {far:e}", c.bound.r);
                let round = WHEEL_ERROR * c.bound.top;
                large += usize::from(far > ldexp(round, m.exponent));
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
        let wheel = Wheel::default();
        // считаем два полюса скоплением, хотя третий в 0,2
        assert!(Moments::new(&one, &den, at(-1.0, 0.15, 0.2, 2), &wheel, &()).is_none());
        // неверное число полюсов
        assert!(Moments::new(&one, &den, at(-1.07, 0.2, 2.8, 2), &wheel, &()).is_none());
        let stop = std::sync::atomic::AtomicBool::new(true);
        assert!(Moments::new(&one, &den, at(-1.07, 0.2, 2.8, 3), &wheel, &stop).is_none());
    }
}
