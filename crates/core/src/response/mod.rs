//! Переходная и весовая характеристики по корням знаменателя
//! (М-K-082…М-K-084).
//!
//! На входе — строго правильная дробь N(p)/D(p) без запаздывания. У простых
//! полюсов h(t) = Φ(0) + Σ (r_k/p_k)·e^(p_k·t), w(t) = Σ r_k·e^(p_k·t),
//! r_k = N(p_k)/D′(p_k); у полюса кратности m — ещё t·e^(pt)…t^(m−1)·e^(pt).
//! У каждого значения есть граница ошибки.
//!
//! У близких полюсов вычеты велики и почти уничтожаются, а при слиянии
//! бесконечны. Поэтому вклад скопления считается целиком (`contour`): эта сумма
//! не замечает, слились полюсы или нет, и ответ не прыгает. Из двух
//! представлений в каждый момент берётся то, у которого доказанная ошибка меньше
//! (`tree`).

mod contour;
mod start;
mod tree;

use core::cell::OnceCell;
use core::fmt;

use crate::cancel::Cancel;
use crate::complex::{Complex, ComplexDd};
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::math::{cos, exp, expm1, exponent, ldexp, ln, sin};
use crate::poly::Bounded;
use crate::roots::{self, Group};
use crate::{U, U_DD};

use tree::Tree;

/// Доля наибольшего |h|, с которой ошибка суммы — отказ. М-K-083.
const LOST: f64 = 1e-6;
/// Узлов окна, на котором она проверяется.
const WINDOW: u32 = 60;

/// Почему характеристики по корням нет. М-K-083.
///
/// Отдельный тип, а не варианты [`Error`]: это свойства дроби, а не ошибки
/// счёта, и интерфейс показывает их на панели окна.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Refusal {
    /// Степень числителя не меньше степени знаменателя.
    ImproperFraction,
    /// Скопление полюсов съедает верные цифры суммы: доказанная ошибка больше 10⁻⁶
    /// от наибольшего значения.
    ClosePoles,
    /// Полюсы не разделены окружностями: сколько их и где, не доказано.
    RootsNotSeparated,
    /// Отказ счёта: [`Error::ZeroPolynomial`] — D ≡ 0, [`Error::ZeroChannel`] —
    /// N ≡ 0 и h ≡ 0, диапазон, степень, отмена.
    Calc(Error),
}

impl Refusal {
    /// Постоянный код, как у [`Error::code`].
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ImproperFraction => "CORE-080",
            Self::ClosePoles => "CORE-082",
            Self::RootsNotSeparated => "CORE-083",
            Self::Calc(e) => e.code(),
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl core::error::Error for Refusal {}

impl From<Error> for Refusal {
    fn from(e: Error) -> Self {
        Self::Calc(e)
    }
}

/// Составляющая характеристик: вещественный полюс или комплексная пара, простые
/// или кратные. М-K-082.
///
/// Вклад в w(t) — `e^(pt)·Σ residue[k]·t^k`, в h(t) — `e^(pt)·Σ step[k]·t^k`; у пары —
/// удвоенная вещественная часть. Полюс в нуле (интегратор) даёт степени t; его
/// свободный член — в [`RootResponse::constant`], здесь на его месте ноль.
#[derive(Clone, Debug, PartialEq)]
pub struct Mode {
    /// Полюс p = α + jβ; у пары — верхний, β > 0. У кратного — общее значение.
    /// Кратными показаны и полюсы, разница которых в формуле меньше 10⁻¹².
    pub pole: Complex,
    /// Кратность m.
    pub multiplicity: usize,
    /// Коэффициенты переходной при e^(pt), t·e^(pt), …; ноль — неотличимый от нуля.
    pub step: Vec<Complex>,
    /// То же у весовой; у простого полюса — вычет r = N(p)/D′(p).
    pub residue: Vec<Complex>,
    /// Полюсы не совпадают, но не разделены: формула с общим значением полюса
    /// приближённая. Сами h(t) и w(t) от этого не страдают.
    pub approximate: bool,
    /// Метка «?» у корня: известен неточно или чувствителен к данным. М-C-019.
    pub doubtful: bool,
}

/// Простой полюс в double-double и границы ошибок.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Simple {
    pole: ComplexDd,
    step: ComplexDd,
    residue: ComplexDd,
    pole_error: f64,
    step_error: f64,
    residue_error: f64,
}

impl Mode {
    /// Пара сопряжённых полюсов.
    #[must_use]
    pub fn is_pair(&self) -> bool {
        self.pole.im != 0.0
    }

    /// A и B в записи t^k·e^(αt)(A·cos βt + B·sin βt) переходной характеристики; у
    /// вещественного полюса B = 0. М-K-082, FR-ANL-013.
    #[must_use]
    pub fn amplitudes(&self, k: usize) -> (f64, f64) {
        self.pair(&self.step, k)
    }

    /// То же у весовой.
    #[must_use]
    pub fn weight_amplitudes(&self, k: usize) -> (f64, f64) {
        self.pair(&self.residue, k)
    }

    fn pair(&self, c: &[Complex], k: usize) -> (f64, f64) {
        let c = c.get(k).copied().unwrap_or(Complex::ZERO);
        if self.is_pair() { (2.0 * c.re, -2.0 * c.im) } else { (c.re, 0.0) }
    }
}

impl Simple {
    /// Вклад c·e^(pt) (у пары — удвоенная вещественная часть) и его ошибка.
    fn at(&self, t: f64, weight: bool) -> (Dd, f64) {
        let x = self;
        let (c, c_error) =
            if weight { (x.residue, x.residue_error) } else { (x.step, x.step_error) };
        let twice = if x.pole.im.is_zero() { 1.0 } else { 2.0 };
        if t == 0.0 {
            return (c.re * twice, twice * c_error);
        }
        let (a, b) = (x.pole.re * t, x.pole.im * t);
        // показатель не больше 710, и младшее слово входит линейно
        let growth = exp(a.hi());
        let e = Dd::from(growth) + Dd::from(growth * a.lo());
        let (s, k) = (sin(b.hi()), cos(b.hi()));
        // при βt > 10⁸ младшее слово угла уже не мало: полная формула сложения
        let (ds, dk) = (sin(b.lo()), cos(b.lo()));
        let (s, k) = (s * dk + k * ds, k * dk - s * ds);
        let value = (c.re * k - c.im * s) * e * twice;
        // сдвиг полюса на δ меняет e^(pt) не больше чем в e^(δt) раз
        let drift = expm1(x.pole_error * t);
        let size = twice * c.abs() * growth;
        let error = size * (drift + 8.0 * U) + twice * c_error * growth * (1.0 + drift);
        (value, error)
    }
}

/// Значение с границей ошибки.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    /// Значение.
    pub value: f64,
    /// Граница |значение − точное|. Точное — для коэффициентов на входе.
    pub error: f64,
}

/// Наибольшее расхождение с кривой, посчитанной иначе. М-K-084.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deviation {
    /// Δ = max|h_аналит − h_числ|.
    pub max: f64,
    /// Момент t_Δ, с.
    pub at: f64,
    /// Наибольшая ошибка самой суммы по корням на этих узлах: расхождение
    /// меньше неё ничего не говорит о другой кривой.
    pub error: f64,
}

/// Характеристики дроби N/D по корням D. М-K-082.
#[derive(Clone, Debug, PartialEq)]
pub struct RootResponse {
    constant: f64,
    modes: Vec<Mode>,
    settles: bool,
    /// w — вычеты N/D, h — вычеты N/(p·D).
    weight: Tree,
    step: Tree,
}

impl RootResponse {
    /// Разложение дроби. Общий множитель p вызывающий сокращает сам. М-K-082,
    /// М-K-083.
    ///
    /// # Errors
    /// [`Refusal`] в порядке проверки: D ≡ 0, N ≡ 0, степень числителя, полюсы не
    /// разделены, скопление съедает верные цифры.
    pub fn new(
        num: &Bounded,
        den: &Bounded,
        cancel: &dyn Cancel,
    ) -> core::result::Result<Self, Refusal> {
        if den.is_zero() {
            return Err(Error::ZeroPolynomial.into());
        }
        if num.is_zero() {
            return Err(Error::ZeroChannel.into());
        }
        let (n, d) = (num.reduce_degree(), den.reduce_degree());
        if n.degree() >= d.degree() {
            return Err(Refusal::ImproperFraction);
        }
        let found = roots::find(&d, cancel)?;
        let points = tree::points(found.groups());
        let simples = tree::simples(&n, &d, &points)?;
        let shared = (&OnceCell::new(), cancel);
        let weight = Tree::weight(&n, &d, &points, &simples, shared);
        let step = Tree::step(&n, &d, &points, &simples, shared);
        // отменённое разложение неполно
        if cancel.is_cancelled() {
            return Err(Error::Cancelled.into());
        }
        let (Some(weight), Some(step)) = (weight, step) else {
            return Err(Refusal::RootsNotSeparated);
        };
        let (modes, constant) = weight.modes(step.constant(), &points)?;
        let settles = weight.settles();
        let out = Self { constant, modes, settles, weight, step };
        if out.is_lost() { Err(Refusal::ClosePoles) } else { Ok(out) }
    }

    /// Скопление полюсов, у которого граница ошибки h или w больше 10⁻⁶ от
    /// наибольшего |h| или |w| на окне: расстояние между соседними его не выдаёт,
    /// а вычеты уничтожаются почти целиком. М-K-083. У w скопление быстрых
    /// полюсов рядом с медленным видно, а в h его закрывает медленный.
    ///
    /// Окно — от десятой доли самого быстрого движения до десяти самых
    /// медленных, у растущих — пока значение помещается в f64.
    fn is_lost(&self) -> bool {
        let size = self.modes.iter().map(|m| m.pole.abs()).filter(|&p| p > 0.0);
        let (slow, fast) = size.fold((f64::INFINITY, 0.0_f64), |(a, b), p| (a.min(p), b.max(p)));
        // у кратности m наибольшее t^(m−1)·e^(pt) — около (m − 1)/|p|
        let many = self.modes.iter().map(|m| m.multiplicity).max().unwrap_or(1) as f64;
        let last = 10.0 + 2.0 * (many - 1.0);
        // одни интеграторы: масштаба времени нет
        let (from, to) = if fast > 0.0 { (0.1 / fast, last / slow) } else { (0.1, 10.0) };
        let ratio = to / from;
        let node = |k: u32| from * exp(ln(ratio) * f64::from(k) / f64::from(WINDOW));
        let lost = |at: &dyn Fn(f64) -> Result<Estimate>| {
            let (mut top, mut error) = (0.0_f64, 0.0_f64);
            for v in (0..=WINDOW).map_while(|k| at(node(k)).ok()) {
                (top, error) = (top.max(v.value.abs()), error.max(v.error));
            }
            error > LOST * top
        };
        lost(&|t| self.step(t)) || lost(&|t| self.weight(t))
    }

    /// Составляющие: по убыванию вещественной части полюса. Сумма их вкладов и
    /// [`RootResponse::constant`] — формула для показа; h(t) и w(t) по ней не
    /// считаются.
    #[must_use]
    pub fn modes(&self) -> &[Mode] {
        &self.modes
    }

    /// Свободный член h(t), а не установившееся значение: Φ(0) = N(0)/D(0), если
    /// полюса в нуле нет.
    #[must_use]
    pub fn constant(&self) -> f64 {
        self.constant
    }

    /// h(t) по формуле из [`RootResponse::constant`] и [`RootResponse::modes`] — в
    /// тех числах, которые показаны. При t = 0 должен получиться ноль. FR-ANL-013.
    #[must_use]
    pub fn formula(&self, t: f64) -> f64 {
        self.modes.iter().fold(self.constant, |s, m| {
            let turn = Complex::new(cos(m.pole.im * t), sin(m.pole.im * t));
            let c = m.step.iter().rev().fold(Complex::ZERO, |v, c| v * t + *c) * turn;
            let twice = if m.is_pair() { 2.0 } else { 1.0 };
            s + twice * c.re * exp(m.pole.re * t)
        })
    }

    /// Установившееся значение h(∞) = Φ(0). `None` — предела нет: есть полюс
    /// справа, на мнимой оси или в нуле. М-K-082.
    #[must_use]
    pub fn final_value(&self) -> Option<f64> {
        self.settles.then(|| self.constant())
    }

    /// h(t), t ≥ 0. М-K-082.
    ///
    /// # Errors
    /// [`Error::OutOfDomain`] — t < 0 или не число; [`Error::RangeHigh`] —
    /// значение не помещается в f64.
    pub fn step(&self, t: f64) -> Result<Estimate> {
        self.sum(t, false)
    }

    /// w(t) = dh/dt, t ≥ 0. М-K-081, М-K-082.
    ///
    /// # Errors
    /// Как у [`RootResponse::step`].
    pub fn weight(&self, t: f64) -> Result<Estimate> {
        self.sum(t, true)
    }

    fn sum(&self, t: f64, weight: bool) -> Result<Estimate> {
        if !(t >= 0.0 && t.is_finite()) {
            return Err(Error::OutOfDomain);
        }
        let (sum, error) = if weight { self.weight.at(t) } else { self.step.at(t) };
        let value = sum.to_f64();
        // MIN_POSITIVE: затухшая составляющая ниже диапазона f64 стала нулём
        let error = error + U * value.abs() + if t > 0.0 { f64::MIN_POSITIVE } else { 0.0 };
        if value.is_finite() && error.is_finite() {
            Ok(Estimate { value, error })
        } else {
            Err(Error::RangeHigh)
        }
    }

    /// Расхождение с кривой h(t), посчитанной численно, по всем её узлам.
    /// М-K-084.
    ///
    /// # Errors
    /// [`Error::LengthMismatch`] — узлов нет или массивы разной длины;
    /// [`Error::NotFinite`]; отказы [`RootResponse::step`].
    pub fn deviation(&self, t: &[f64], h: &[f64]) -> Result<Deviation> {
        if t.is_empty() || t.len() != h.len() {
            return Err(Error::LengthMismatch);
        }
        let mut worst = Deviation { max: -1.0, at: 0.0, error: 0.0 };
        for (&t, &h) in t.iter().zip(h) {
            if !h.is_finite() {
                return Err(Error::NotFinite);
            }
            let x = self.step(t)?;
            let gap = (x.value - h).abs();
            if gap > worst.max {
                (worst.max, worst.at) = (gap, t);
            }
            worst.error = worst.error.max(x.error);
        }
        Ok(worst)
    }
}

/// Многочлен в замене p = 2^σ·t: коэффициенты, мажоранта и общий порядок.
struct Scaled {
    a: Vec<Dd>,
    m: Vec<f64>,
    exponent: i32,
}

/// Значение ряда Тейлора в точке: P, P′, P″/2 и границы их ошибок.
type Taylor = [(ComplexDd, f64); 3];

impl Scaled {
    fn new(p: &Bounded, sigma: i32) -> Self {
        let n = p.degree() as i32;
        let shift = |k: usize| sigma * (n - k as i32);
        let order = |(k, m): (usize, &f64)| exponent(*m).map(|e| e + shift(k));
        let top = p.majorant().iter().enumerate().filter_map(order).max().unwrap_or(0);
        let down = |k: usize| shift(k) - top;
        let a = p.poly().coeffs().iter().enumerate().map(|(k, x)| x.ldexp(down(k))).collect();
        let m = p.majorant().iter().enumerate().map(|(k, x)| ldexp(*x, down(k))).collect();
        Self { a, m, exponent: top }
    }

    fn at(&self, t: ComplexDd) -> Taylor {
        let size = t.abs();
        let mut z = [ComplexDd::ZERO; 3];
        let mut b = [0.0; 3];
        for (a, m) in self.a.iter().zip(&self.m) {
            z[2] = z[2] * t + z[1];
            z[1] = z[1] * t + z[0];
            z[0] = z[0] * t + ComplexDd::new(*a, Dd::ZERO);
            b[2] = b[2] * size + b[1];
            b[1] = b[1] * size + b[0];
            b[0] = b[0] * size + m;
        }
        // сборка и Горнер: c_n·u_d, как в ПД-1
        let unit = 8.0 * self.a.len() as f64 * U_DD;
        [(z[0], b[0] * unit), (z[1], b[1] * unit), (z[2], b[2] * unit)]
    }
}

/// Простой полюс около `g`: уточнённое значение, вычет и их ошибки; `gap` —
/// расстояние до ближайшего соседа. `None` — сосед так близко, что корень не
/// отличить: его вклад считается вместе с соседом.
///
/// # Errors
/// [`Error::RangeHigh`] — вычет не помещается в f64.
fn simple(num: &Bounded, den: &Bounded, g: &Group, gap: f64) -> Result<Option<Simple>> {
    let sigma = exponent(g.center.abs()).map_or(0, |e| e + 1);
    let (n, d) = (Scaled::new(num, sigma), Scaled::new(den, sigma));
    let real = g.center.im == 0.0;
    let mut t: ComplexDd =
        Complex::new(ldexp(g.center.re, -sigma), ldexp(g.center.im, -sigma)).into();
    // корень известен до f64: двух шагов Ньютона хватает на double-double
    for _ in 0..4 {
        let [(z, _), (dz, _), _] = d.at(t);
        let step = z / dz;
        if !step.is_finite() {
            return Ok(None);
        }
        t = t - step;
        if real {
            t.im = Dd::ZERO;
        }
        if step.abs() <= ldexp(t.abs(), -100) {
            break;
        }
    }
    let [(z, ez), (dz, edz), (ddz, eddz)] = d.at(t);
    let slope = dz.abs() - edz;
    // в круге радиуса n·|D/D′| есть корень
    let radius = den.degree() as f64 * (z.abs() + ez) / slope;
    let size = t.abs();
    let bend = 2.0 * (ddz.abs() + eddz);
    // до соседей далеко: корень в круге — тот самый, а D′ на нём почти постоянна
    if !(slope > 0.0 && radius < 1e-4 * ldexp(gap, -sigma) && bend * radius < 1e-3 * slope) {
        return Ok(None);
    }
    let [(v, ev), (dv, edv), _] = n.at(t);
    let step = v / (t * dz);
    let c = step.abs();
    // сдвиг корня на radius меняет N, D′ и сам множитель p; запас 2 — на
    // вторые порядки
    let error = 2.0 * ((dv.abs() + edv) * radius + ev) / (size * slope)
        + 2.0 * c * (radius / size + (bend * radius + edz) / slope)
        + 32.0 * U_DD * c;
    let up = n.exponent - d.exponent;
    let scale = |z: ComplexDd, k: i32| ComplexDd::new(z.re.ldexp(k), z.im.ldexp(k));
    let (step, step_error) = (scale(step, up), ldexp(error, up));
    let (pole, pole_error) = (scale(t, sigma), ldexp(radius, sigma));
    let residue = step * pole;
    let residue_error = step_error * (pole.abs() + pole_error) + step.abs() * pole_error;
    let out = Simple { pole, step, residue, pole_error, step_error, residue_error };
    // p·c вне f64 — тот же отказ, что у коэффициентов
    let finite = step.is_finite() && residue.is_finite() && residue_error.is_finite();
    if finite { Ok(Some(out)) } else { Err(Error::RangeHigh) }
}

#[cfg(test)]
mod tests;
