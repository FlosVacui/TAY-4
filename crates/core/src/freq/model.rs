//! Канал F(p)·e^(−τp): сумма дробных слагаемых с запаздываниями над такой же
//! суммой, и его значение в точке (М-E-001…М-E-004, `e_freq.md`, §8).

use super::series::{
    EXP_TAIL, EXP_TERMS, Field, MAX_PHASE, Prep, Series, exp_series, narrow, product_error, shift,
    shift_c, turn, unit_phase,
};
use super::{Limit, NO_SIDES, Point, PointCode, Sides};
use crate::complex::{ComplexDd, Cx};
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::math::{exponent, ldexp};
use crate::poly::{Bounded, Poly, Scaled, is_negligible};
use crate::tf::{Tf, Trust};
use crate::{EPS_ZERO, U_DD};

/// Предел суммарной степени слагаемого: дальше Горнер без нормировки шагов
/// мог бы переполниться.
pub const MAX_ORDER: usize = 400;

/// Относительная ошибка значения, с которой точка получает пометку: верных
/// цифр меньше девяти. Обычная точка держит 2⁻⁹⁰.
const DOUBTFUL: f64 = 1e-9;

/// Слагаемое числителя или знаменателя: произведение многочленов и e^(−τp).
/// М-B-051, М-E-003.
#[derive(Clone, Debug, PartialEq)]
pub struct Term {
    factors: Vec<Bounded>,
    tau: Dd,
}

impl Term {
    /// Слагаемое из сомножителей и запаздывания; пустой список — единица. Сомножители не
    /// перемножаются: так точнее, и общий множитель виден по структуре.
    /// Запаздывание — точная сумма τ звеньев. М-B-051.
    ///
    /// # Errors
    /// [`Error::NotFinite`]; [`Error::DegreeTooHigh`] — степень больше
    /// [`MAX_ORDER`].
    pub fn new(factors: Vec<Bounded>, tau: Dd) -> Result<Self> {
        if !tau.is_finite() {
            return Err(Error::NotFinite);
        }
        if factors.iter().map(Bounded::degree).sum::<usize>() > MAX_ORDER {
            return Err(Error::DegreeTooHigh);
        }
        Ok(Self { factors, tau })
    }

    fn is_zero(&self) -> bool {
        self.factors.iter().any(Bounded::is_zero)
    }

    fn expand(&self) -> Result<Bounded> {
        Bounded::product(&self.factors.iter().collect::<Vec<_>>())
    }
}

/// Многочлен без шума на концах: старшие и младшие коэффициенты, неотличимые
/// от нуля, — точные нули. М-B-060, М-B-061.
fn without_edge_noise(p: &Bounded) -> Result<Bounded> {
    let p = p.reduce_degree();
    let (mut a, mut m) = (p.poly().coeffs().to_vec(), p.majorant().to_vec());
    for k in (0..a.len()).rev() {
        if !is_negligible(a[k], m[k]) {
            break;
        }
        (a[k], m[k]) = (Dd::ZERO, 0.0);
    }
    Bounded::new(Poly::new(a)?, Poly::new(m)?)
}

/// Слагаемое, готовое к счёту.
#[derive(Clone, Debug)]
pub(super) struct Group {
    pub(super) factors: Vec<Bounded>,
    prep: Vec<Prep>,
    /// Запаздывание слагаемого.
    pub(super) tau: Dd,
    /// Запаздывание после выноса общего множителя стороны.
    pub(super) rel: Dd,
}

impl Group {
    fn new(factors: Vec<Bounded>, tau: Dd) -> Self {
        let prep = factors.iter().map(Prep::from).collect();
        Self { factors, prep, tau, rel: Dd::ZERO }
    }

    /// То же слагаемое с другими сомножителями.
    pub(super) fn with_factors(&self, factors: Vec<Bounded>) -> Self {
        Self { rel: self.rel, ..Self::new(factors, self.tau) }
    }

    fn degree(&self) -> usize {
        self.prep.iter().map(Prep::degree).sum()
    }

    /// Ряд слагаемого без общего множителя стороны и граница его остатка.
    fn series<T: Field>(&self, c: Dd, s: i32, len: usize) -> (Series<T>, f64) {
        let one = Series { c: vec![Cx::ONE], m: vec![1.0], e: 0 };
        let mut r = self.prep.iter().fold(None, |acc: Option<Series<T>>, p| {
            let x = p.series(c, s, len);
            Some(match acc {
                None => x,
                Some(a) => a.mul(&x, len),
            })
        });
        let r = r.take().unwrap_or(one);
        if self.rel.is_zero() {
            return (r, 0.0);
        }
        let r = r.scale(narrow(unit_phase(turn(self.rel, c))));
        if len == 1 {
            return (r, 0.0);
        }
        let tail = EXP_TAIL * r.m.iter().sum::<f64>();
        (r.mul(&exp_series(self.rel.ldexp(s), len), len), tail)
    }

    /// Граница слагаемого и его производной на |h| ≤ 1, порядок границы.
    /// `turn` — поворот задержки: |(e^(−jxh))′| = x.
    fn bound(&self, c: Dd, s: i32, len: usize, turn: f64) -> (Loose, i32) {
        let one = (Loose { value: 1.0, slope: turn }, 0);
        self.prep.iter().fold(one, |(b, e), p| {
            let z = p.series::<f64>(c, s, len);
            // мажоранта покрывает и ошибку f64
            let f = z.c.iter().zip(&z.m).enumerate().fold(Loose::default(), |f, (k, (z, m))| {
                let size = z.abs() + m * 8.0 * len as f64 * f64::EPSILON;
                f.sum(Loose { value: size, slope: k as f64 * size })
            });
            (b.product(f), e + z.e)
        })
    }
}

/// Ряд стороны (числителя или знаменателя) около точки: Z(c + 2ˢh)/2ᵉ.
#[derive(Clone, Debug)]
pub(super) struct Local<T = Dd> {
    pub(super) z: Series<T>,
    /// Граница ошибки каждого коэффициента.
    pub(super) noise: Vec<f64>,
    /// Σ|tᵢ| в центре: сумма модулей слагаемых, М-B-051. Только у значения.
    pub(super) terms: f64,
    /// Слагаемые, которые на участке поворачиваются больше чем на радиан: в
    /// ряд они не входят, известна только граница.
    pub(super) loose: Loose,
}

/// Граница функции на |h| ≤ 1: модуль и модуль производной.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Loose {
    pub(super) value: f64,
    pub(super) slope: f64,
}

impl Loose {
    pub(super) fn scaled(self, k: f64) -> Self {
        Self { value: self.value * k, slope: self.slope * k }
    }

    pub(super) fn sum(self, b: Self) -> Self {
        Self { value: self.value + b.value, slope: self.slope + b.slope }
    }

    /// Граница произведения.
    pub(super) fn product(self, b: Self) -> Self {
        Self { value: self.value * b.value, slope: self.slope * b.value + self.value * b.slope }
    }
}

impl<T: Field> Local<T> {
    /// Σ_{k>from}(|c_k| + шум)·ρ^(k−from).
    pub(super) fn rest(&self, from: usize, rho: f64) -> f64 {
        let n = self.z.c.len();
        (from + 1..n).rev().fold(0.0, |s, k| (s + self.z.abs(k) + self.noise[k]) * rho)
    }

    /// Граница ряда вместе с шумом, без слагаемых `loose`.
    pub(super) fn bound(&self) -> Loose {
        self.z.c.iter().enumerate().fold(Loose::default(), |b, (k, z)| {
            let size = z.abs() + self.noise[k];
            b.sum(Loose { value: size, slope: k as f64 * size })
        })
    }

    /// Модуль коэффициента за вычетом шума.
    pub(super) fn sure(&self, k: usize) -> f64 {
        (self.z.abs(k) - self.noise[k]).max(0.0)
    }

    /// Отбрасывает первые k членов: деление на (h − h₀)^k при h₀ = 0.
    pub(super) fn deflate(&mut self, k: usize) {
        self.z.c.drain(..k);
        self.z.m.drain(..k);
        self.noise.drain(..k);
    }
}

/// Числитель или знаменатель: e^(−τp)·Σ P_i(p)·e^(−τ_i p), наименьшее τ_i = 0.
#[derive(Clone, Debug)]
pub(super) struct Side {
    pub(super) groups: Vec<Group>,
    pub(super) tau: Dd,
    /// Σ ≈ lead·p^order при p → 0. М-E-005.
    pub(super) order: usize,
    pub(super) lead: Scaled,
    pub(super) degree: usize,
}

impl Side {
    /// `None` — сторона тождественно нулевая.
    fn new(terms: &[Term]) -> Result<Option<Self>> {
        let mut groups: Vec<Group> = Vec::new();
        let mut taus: Vec<Dd> = Vec::new();
        for t in terms.iter().filter(|t| !t.is_zero()) {
            if !taus.contains(&t.tau) {
                taus.push(t.tau);
            }
        }
        for tau in taus {
            let same: Vec<&Term> = terms.iter().filter(|t| t.tau == tau && !t.is_zero()).collect();
            let factors = if let [one] = same.as_slice() {
                one.factors.iter().map(without_edge_noise).collect::<Result<_>>()?
            } else {
                // слагаемые с одинаковым временем собираются. М-E-001
                let mut sum = Bounded::from(Poly::zero());
                for t in same {
                    sum = sum.add(&t.expand()?)?;
                }
                if sum.is_zero() {
                    continue;
                }
                vec![without_edge_noise(&sum)?]
            };
            groups.push(Group::new(factors, tau));
        }
        let Some(first) = groups.first() else { return Ok(None) };
        let tau = groups.iter().map(|g| g.tau).fold(first.tau, |a, b| if b < a { b } else { a });
        for g in &mut groups {
            g.rel = g.tau - tau;
        }
        let mut side = Self { groups, tau, order: 0, lead: Scaled::ZERO, degree: 0 };
        side.settle()?;
        Ok(Some(side))
    }

    /// Один многочлен без запаздывания: для поиска его нулей на оси.
    pub(super) fn single(p: &Bounded) -> Self {
        let g = Group::new(vec![p.clone()], Dd::ZERO);
        let degree = g.degree();
        let mut s = Self { groups: vec![g], tau: Dd::ZERO, order: 0, lead: Scaled::ZERO, degree };
        // у нулевого многочлена порядка нет: остаётся ноль
        let _ = s.settle();
        s
    }

    /// Степень, порядок в начале координат и ведущий коэффициент. М-E-005.
    ///
    /// Если младший коэффициент суммы с разными запаздываниями неотличим от
    /// нуля, но не ноль, он вычитается из одного слагаемого: иначе у самого
    /// нуля сумма вела бы себя не так, как решено здесь.
    pub(super) fn settle(&mut self) -> Result<()> {
        self.degree = self.groups.iter().map(Group::degree).max().unwrap_or(0);
        let last = self.groups.len() - 1;
        let count = |g: &Group| g.prep.len() + usize::from(!g.rel.is_zero());
        let factors = self.groups.iter().map(count).max().unwrap_or(1).max(1) as f64;
        let limit = if last == 0 { self.degree + 1 } else { EXP_TERMS };
        for k in 0..limit {
            let s = self.unit_scale();
            let r: Local = self.local(Dd::ZERO, s, k + 1);
            // коэффициент при (jω)^k: j^k снимается поворотом
            let (z, m) = (r.z.c[k], r.z.m[k]);
            let c = match k % 4 {
                0 => z.re,
                1 => z.im,
                2 => -z.re,
                _ => -z.im,
            };
            // мера ошибки произведения считает модуль по разу на сомножитель
            if !is_negligible(c, m / factors) {
                self.order = k;
                self.lead = Scaled::new(ComplexDd::new(c, Dd::ZERO), r.z.e - s * k as i32)?;
                return Ok(());
            }
            if last > 0 && !c.is_zero() {
                let shift = r.z.e - s * k as i32;
                self.absorb(k, c.ldexp(shift))?;
            }
        }
        Err(Error::OutOfDomain)
    }

    /// Вычитает `c` из коэффициента при p^k последнего слагаемого.
    fn absorb(&mut self, k: usize, c: Dd) -> Result<()> {
        let i = self.groups.len() - 1;
        let g = &self.groups[i];
        let p = Bounded::product(&g.factors.iter().collect::<Vec<_>>())?;
        let p = p.pad_to(p.degree().max(k))?;
        let n = p.degree();
        let (mut a, mut m) = (p.poly().coeffs().to_vec(), p.majorant().to_vec());
        a[n - k] = a[n - k] - c;
        m[n - k] = m[n - k].max(a[n - k].abs().to_f64());
        let sum = Bounded::new(Poly::new(a)?, Poly::new(m)?)?;
        self.groups[i] = g.with_factors(vec![sum]);
        Ok(())
    }

    /// Порядок s, при котором 2ˢ·τ_i ≤ 1 для всех слагаемых.
    fn unit_scale(&self) -> i32 {
        exponent(self.max_rel()).map_or(0, |k| (-k - 1).min(0))
    }

    pub(super) fn degree(&self) -> usize {
        self.degree
    }

    /// Наибольшее запаздывание после выноса общего.
    pub(super) fn max_rel(&self) -> f64 {
        self.groups.iter().map(|g| g.rel.to_f64()).fold(0.0, f64::max)
    }

    /// Наибольшее запаздывание слагаемого.
    fn max_tau(&self) -> f64 {
        self.groups.iter().map(|g| g.tau.to_f64().abs()).fold(0.0, f64::max)
    }

    /// Ряд около c с шагом 2ˢ. Нужно 2ˢ·`max_rel` ≤ 1, если `len` > 1.
    pub(super) fn local<T: Field>(&self, c: Dd, s: i32, len: usize) -> Local<T> {
        let mut sum: Option<Series<T>> = None;
        let (mut tail, mut loose, mut e) = (0.0, Loose::default(), 0);
        for g in &self.groups {
            let turn = g.rel.to_f64() * ldexp(1.0, s);
            let part = if len > 1 && turn > 1.0 {
                Err(g.bound(c, s, len, turn))
            } else {
                Ok(g.series(c, s, len))
            };
            let ez = match &part {
                Ok((z, _)) => z.e,
                Err((_, e)) => *e,
            };
            // порядок пустой суммы ничего не значит
            let top = if sum.is_none() && loose.value == 0.0 { ez } else { e.max(ez) };
            let (down, up) = (e - top, ez - top);
            tail = shift(tail, down);
            loose = loose.scaled(shift(1.0, down));
            match part {
                Ok((z, t)) => {
                    tail += shift(t, up);
                    let z = match sum.take() {
                        None => z,
                        Some(a) => a.add(&z),
                    };
                    let k = z.e - top;
                    sum = Some(z.lowered(k));
                }
                Err((l, _)) => {
                    let l = l.scaled(shift(1.0, up));
                    loose = loose.sum(l);
                    if let Some(z) = sum.take() {
                        let k = z.e - top;
                        sum = Some(z.lowered(k));
                    }
                }
            }
            e = top;
        }
        let z = sum.unwrap_or(Series { c: vec![Cx::ZERO], m: vec![0.0], e });
        let eta = self.unit::<T>(c.to_f64());
        let noise = z.m.iter().map(|m| m * eta + tail).collect();
        Local { z, noise, terms: 0.0, loose }
    }

    /// Значение в точке jω: ряд из одного члена.
    pub(super) fn value(&self, omega: Dd) -> Local {
        let mut sum = (ComplexDd::ZERO, 0.0, i32::MIN);
        let mut terms = 0.0;
        for g in &self.groups {
            // пустое произведение — единица, и ошибка у неё своя
            let unit = if g.prep.is_empty() { 1.0 } else { 0.0 };
            let (mut z, mut m, mut e) = (ComplexDd::ONE, unit, 0);
            for p in &g.prep {
                let (x, mx, ex) = p.value(omega);
                m = product_error::<Dd>((z.abs(), m), (x.abs(), mx));
                (z, e) = (z * x, e + ex);
            }
            if !g.rel.is_zero() {
                z = z * unit_phase(turn(g.rel, omega));
            }
            let top = e.max(sum.2);
            let (a, b) = (sum.2.saturating_sub(top), e - top);
            terms = shift(terms, a) + shift(z.abs(), b);
            sum = (shift_c(sum.0, a) + shift_c(z, b), shift(sum.1, a) + shift(m, b), top);
        }
        let (z, m, e) = sum;
        let noise = vec![m * self.unit::<Dd>(omega.to_f64())];
        Local { z: Series { c: vec![z], m: vec![m], e }, noise, terms, loose: Loose::default() }
    }

    /// Ошибка коэффициента ряда относительно мажоранты: c_n·u, c_n = 8(n + 1)
    /// из ПД-1, а у задержек — ещё члены экспоненты и приведение ωτ.
    fn unit<T: Field>(&self, omega: f64) -> f64 {
        let n = self.degree as f64 + 1.0;
        let exact = 8.0 * n * T::UNIT;
        if self.groups.len() == 1 {
            return exact;
        }
        exact
            + 8.0 * EXP_TERMS as f64 * T::UNIT
            + 4.0 * U_DD * (1.0 + (self.max_rel() * omega).abs())
    }

    /// Предел продолжения: дальше этой частоты сумма разных задержек
    /// недостоверна.
    pub(super) fn trusted_modulus(&self) -> f64 {
        if self.groups.len() > 1 { MAX_PHASE / self.max_tau() } else { f64::INFINITY }
    }

    /// Достоверность фазы стороны и её модуля. М-B-050, М-B-051.
    fn trust(&self, omega: f64) -> (Trust, Trust) {
        let phase = self.groups.iter().map(|g| delay_trust(omega, g.tau)).max();
        let phase = phase.unwrap_or(Trust::Reliable);
        let modulus = if self.groups.len() > 1 || phase == Trust::Undefined {
            phase
        } else {
            Trust::Reliable
        };
        (phase, modulus)
    }

    /// Кратность нуля стороны в точке jω, если она подтверждена. `Some(0)` —
    /// нуля нет, `None` — сумма ниже шума, а кратность не видна. §8.
    pub(super) fn zero_order(&self, omega: f64, quick: &Local) -> Option<usize> {
        let a = quick.z.abs(0);
        // корень ближе 2⁻⁴⁹·ω оставляет от мажоранты не больше n·2⁻⁴⁸
        if a > quick.z.m[0] * ldexp(self.degree as f64 + 1.0 + self.max_rel() * omega, -40) {
            return Some(0);
        }
        let lost =
            a <= 2.0 * quick.noise[0] || (self.groups.len() > 1 && a <= EPS_ZERO * quick.terms);
        // При ωτ > 2²⁹ зона 2⁻⁴⁹ω — это заметный поворот задержки: корень в ней
        // ещё не значит, что значение неотличимо от нуля
        if EPS_ZERO * omega * self.max_rel() > ldexp(1.0, -20) {
            return if lost { None } else { Some(0) };
        }
        let s = exponent(omega).unwrap_or(0).min(-exponent(self.max_rel()).unwrap_or(-2000) - 1);
        let len = (self.degree + 1).min(MAX_MULTIPLICITY + 1) + usize::from(self.groups.len() > 1);
        let r: Local = self.local(omega.into(), s, len);
        let near = ldexp(omega, -s) * EPS_ZERO;
        if let Some(m) = multiplicity(&r, near, ldexp(omega, -s)) {
            return Some(m);
        }
        if lost { None } else { Some(0) }
    }
}

/// Наибольшая кратность нуля на оси, которую ищет счёт.
pub(super) const MAX_MULTIPLICITY: usize = 12;

fn binomial(n: usize, k: usize) -> f64 {
    (0..k).fold(1.0, |r, i| r * (n - i) as f64 / (i + 1) as f64)
}

/// Наибольшее m, при котором младшие m коэффициентов объясняются m корнями не
/// дальше `near` от центра или шумом счёта. `near` и `omega` — в единицах ряда. §8.
pub(super) fn multiplicity(r: &Local, near: f64, omega: f64) -> Option<usize> {
    let explained = |m: usize| {
        let top = r.z.abs(m);
        // Ошибка 2⁻⁸⁰ сдвигает корень кратности m на 2^(−80/m)ω. Если шум
        // допускает больше, место корня неизвестно, и нулём оси он не признан
        let spread = ldexp(omega, -(80 / m as i32).clamp(20, 46));
        top > 4.0 * r.noise[m]
            && (0..m).all(|k| {
                let d = (m - k) as i32;
                let power = |x: f64| (0..d).fold(1.0, |p, _| p * x);
                let noise = 4.0 * r.noise[k];
                r.z.abs(k) <= noise + binomial(m, k) * top * power(near)
                    && noise <= top * power(spread)
            })
    };
    (1..r.z.c.len().min(MAX_MULTIPLICITY + 1)).rev().find(|&m| explained(m))
}

fn delay_trust(omega: f64, tau: Dd) -> Trust {
    let x = omega * tau.to_f64();
    if !x.is_finite() {
        Trust::Undefined
    } else if turn(tau, omega.into()).abs() > MAX_PHASE.into() {
        Trust::Unreliable
    } else {
        Trust::Reliable
    }
}

/// Канал частотного расчёта: F(p)·e^(−τp), F — отношение двух сумм
/// многочленов с запаздываниями. М-E-001, М-E-003, М-B-051.
///
/// Общее запаздывание вынесено: на модуль оно не влияет, а в фазу входит
/// точным слагаемым −ωτ (М-E-006).
#[derive(Clone, Debug)]
pub struct Channel {
    pub(super) num: Side,
    pub(super) den: Side,
    pub(super) tau: Dd,
}

impl Point {
    fn new(
        omega: f64,
        value: core::result::Result<Scaled, PointCode>,
        (phase, modulus): (Trust, Trust),
    ) -> Self {
        Self { omega, value, phase, modulus, error: 0.0, excess: None, sides: NO_SIDES }
    }
}

impl From<Error> for PointCode {
    fn from(_: Error) -> Self {
        Self::Overflow
    }
}

impl Channel {
    /// Канал из слагаемых числителя и знаменателя.
    ///
    /// Слагаемые с одинаковым временем складываются, общие нули на мнимой оси
    /// и множители p сокращаются. Вход не меняется. М-E-001, §8.
    ///
    /// # Errors
    /// [`Error::ZeroChannel`] — числитель тождественно нулевой;
    /// [`Error::DivisionByZero`] — знаменатель тождественно нулевой;
    /// [`Error::RangeLow`], [`Error::RangeHigh`]; [`Error::OutOfDomain`] —
    /// нуль суммы в начале координат порядка больше 24.
    pub fn new(num: &[Term], den: &[Term]) -> Result<Self> {
        let num = Side::new(num)?.ok_or(Error::ZeroChannel)?;
        let den = Side::new(den)?.ok_or(Error::DivisionByZero)?;
        let tau = num.tau - den.tau;
        let mut channel = Self { num, den, tau };
        super::cancel::common_axis_zeros(&mut channel)?;
        Ok(channel)
    }

    /// Одиночная передаточная функция. М-E-001.
    ///
    /// # Errors
    /// Как у [`Channel::new`].
    pub fn from_tf(tf: &Tf) -> Result<Self> {
        let term = |p: &Poly<Dd>, tau: f64| Term::new(vec![p.clone().into()], tau.into());
        Self::new(&[term(tf.num(), tf.delay())?], &[term(tf.den(), 0.0)?])
    }

    /// Отношение двух многочленов без запаздывания: канал сборки с Паде —
    /// режим совместимости. М-E-003, М-B-052.
    ///
    /// # Errors
    /// Как у [`Channel::new`].
    pub fn from_ratio(num: &Bounded, den: &Bounded) -> Result<Self> {
        let term = |p: &Bounded| Term::new(vec![p.clone()], Dd::ZERO);
        Self::new(&[term(num)?], &[term(den)?])
    }

    /// Вынесенное общее запаздывание τ, с. М-E-006.
    #[must_use]
    pub fn delay(&self) -> Dd {
        self.tau
    }

    /// Обе стороны F — многочлены: запаздывание, если есть, вынесено целиком.
    #[must_use]
    pub fn is_rational(&self) -> bool {
        self.num.groups.len() == 1 && self.den.groups.len() == 1
    }

    /// Числитель и знаменатель F одним многочленом каждый — вход поиска корней
    /// для [`Phase::from_roots`](super::Phase::from_roots). `None` — у канала
    /// разные запаздывания.
    ///
    /// # Errors
    /// [`Error::RangeHigh`], [`Error::RangeLow`] — произведение вне диапазона.
    pub fn ratio(&self) -> Result<Option<(Bounded, Bounded)>> {
        let ([n], [d]) = (&self.num.groups[..], &self.den.groups[..]) else { return Ok(None) };
        let whole = |g: &Group| Bounded::product(&g.factors.iter().collect::<Vec<_>>());
        Ok(Some((whole(n)?, whole(d)?)))
    }

    /// Порядок в нуле q: F ~ c·p^q при p → 0; у интегратора q < 0. М-E-005.
    #[must_use]
    pub fn order_at_zero(&self) -> i32 {
        self.num.order as i32 - self.den.order as i32
    }

    /// Предел в нуле. М-K-003, §8 «Начало оси».
    ///
    /// # Errors
    /// [`Error::RangeHigh`] — предел не помещается в f64.
    pub fn limit_at_zero(&self) -> Result<Limit> {
        Ok(match self.order_at_zero() {
            0 => Limit::Finite(self.lead()?.to_complex()?.re),
            q if q > 0 => Limit::Zero,
            _ => Limit::Infinite,
        })
    }

    /// Ведущий коэффициент c.
    pub(super) fn lead(&self) -> Result<Scaled> {
        self.num.lead.div(&self.den.lead)
    }

    /// Сумма всех задержек канала: предел поворота вектора на рад/с.
    pub(super) fn total_delay(&self) -> f64 {
        let side = |s: &Side| s.groups.iter().map(|g| g.rel.to_f64()).sum::<f64>();
        self.tau.to_f64().abs() + side(&self.num) + side(&self.den)
    }

    /// Дальше этой частоты недостоверен модуль. М-B-051.
    pub(super) fn trusted_modulus(&self) -> f64 {
        self.num.trusted_modulus().min(self.den.trusted_modulus())
    }

    /// Дальше этой частоты недостоверна фаза. М-B-050.
    pub(super) fn trusted_phase(&self) -> f64 {
        MAX_PHASE / self.num.max_tau().max(self.den.max_tau())
    }

    /// Значение в точке jω, ω ≥ 0. В нуле — предел справа. М-E-002…М-E-004.
    ///
    /// Причина отсутствия значения — в самой точке, а не в отказе.
    ///
    /// # Errors
    /// [`Error::NotFinite`]; [`Error::OutOfDomain`] — ω < 0.
    pub fn at(&self, omega: f64) -> Result<Point> {
        if !omega.is_finite() {
            return Err(Error::NotFinite);
        }
        if omega < 0.0 {
            return Err(Error::OutOfDomain);
        }
        if omega == 0.0 {
            let value = match self.order_at_zero() {
                0 => self.lead().map_err(PointCode::from),
                q if q > 0 => Ok(Scaled::ZERO),
                _ => Err(PointCode::Pole),
            };
            return Ok(Point::new(omega, value, (Trust::Reliable, Trust::Reliable)));
        }
        let ((pn, mn), (pd, md)) = (self.num.trust(omega), self.den.trust(omega));
        let trust = (pn.max(pd), mn.max(md));
        if trust.1 == Trust::Undefined {
            return Ok(Point::new(omega, Err(PointCode::DelayOverflow), trust));
        }
        Ok(self.fraction(omega).and_then(|f| f.turned(turn(self.tau, omega.into()))).map_or_else(
            |code| Point::new(omega, Err(code), trust),
            |f| {
                let doubt = if f.error > DOUBTFUL { Trust::Unreliable } else { Trust::Reliable };
                let trust = (trust.0.max(doubt), trust.1.max(doubt));
                let point = Point::new(omega, Ok(f.value), trust);
                Point { error: f.error, excess: f.excess, sides: f.sides, ..point }
            },
        ))
    }

    /// F(jω) без вынесенной задержки.
    fn fraction(&self, omega: f64) -> core::result::Result<Fraction, PointCode> {
        let undetermined = PointCode::Undetermined;
        let (pn, pd) = (self.num.value(omega.into()), self.den.value(omega.into()));
        let m = self.num.zero_order(omega, &pn).ok_or(undetermined)?;
        let n = self.den.zero_order(omega, &pd).ok_or(undetermined)?;
        // Оставшиеся кратности: общие нули, которые не сократились по
        // структуре, — предел отношения ведущих членов. §8
        if m > n {
            return Ok(Fraction::ZERO);
        }
        if m < n {
            return Err(PointCode::Pole);
        }
        let side = |z: &Side, r: Local| {
            let s = z.unit_scale().min(exponent(omega).unwrap_or(0));
            let (r, s) = if m == 0 { (r, 0) } else { (z.local(omega.into(), s, m + 1), s) };
            (r.z.c[m], r.z.e - s * m as i32, r.noise[m] / r.z.abs(m))
        };
        let ((zn, en, rn), (zd, ed, rd)) = (side(&self.num, pn), side(&self.den, pd));
        let value = Scaled::new(zn, en)?.div(&Scaled::new(zd, ed)?)?;
        // слева от нуля кратности m вектор стороны — (−1)^m·c_m
        let left = |z: ComplexDd| if m % 2 == 1 { (-z).to_f64() } else { z.to_f64() };
        let sides =
            Sides { num: left(zn), den: left(zd), value: value.mantissa(), common_zero: m > 0 };
        Ok(Fraction { value, error: rn + rd, excess: excess(zn, zd, en - ed), sides })
    }
}

/// Значение F и то, что из него нужно точке.
struct Fraction {
    value: Scaled,
    /// Относительная ошибка: c_n·u_d·κ_c, ПД-1.
    error: f64,
    excess: Option<f64>,
    sides: Sides,
}

impl Fraction {
    const ZERO: Self = Self { value: Scaled::ZERO, error: 0.0, excess: None, sides: NO_SIDES };

    /// Умножение на e^(−jx) вынесенной задержки. М-E-003.
    fn turned(self, x: Dd) -> core::result::Result<Self, PointCode> {
        if x.is_zero() || self.value.is_zero() {
            return Ok(self);
        }
        let value = self.value.mul(&Scaled::new(unit_phase(x), 0)?)?;
        Ok(Self { value, ..self })
    }
}

/// |n·2ᵏ/d|² − 1 без потери цифр около единицы. М-E-004.
fn excess(n: ComplexDd, d: ComplexDd, k: i32) -> Option<f64> {
    if k.abs() > 200 {
        return None;
    }
    let n = shift_c(n, k);
    let square = |z: ComplexDd| z.re * z.re + z.im * z.im;
    let (a, b) = (square(n), square(d));
    let x = ((a - b) / b).to_f64();
    x.is_finite().then_some(x)
}
