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

use core::fmt;

use crate::cancel::Cancel;
use crate::complex::{Complex, ComplexDd};
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::math::{cos, exp, expm1, exponent, ldexp, ln, sin};
use crate::poly::{Bounded, Poly};
use crate::roots::{self, Group};
use crate::{U, U_DD};

use contour::Wheel;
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
    /// Одним кратным показаны и близкие полюсы, если такая запись теряет меньше
    /// цифр, чем запись по одному.
    pub pole: Complex,
    /// Кратность m.
    pub multiplicity: usize,
    /// Коэффициенты переходной при e^(pt), t·e^(pt), …; ноль — неотличимый от нуля.
    pub step: Vec<Complex>,
    /// То же у весовой; у простого полюса — вычет r = N(p)/D′(p).
    pub residue: Vec<Complex>,
    /// Полюсы не совпадают, а записаны одним: разница больше 10⁻⁹ вклада, то есть
    /// видна. Сами h(t) и w(t) от этого не страдают.
    pub approximate: bool,
    /// Метка «?» у корня: известен неточно или чувствителен к данным. У
    /// доказанно кратного её нет: общее значение известно. М-C-019.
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

    fn value(&self, c: &[Complex], t: f64) -> f64 {
        let turn = Complex::new(cos(self.pole.im * t), sin(self.pole.im * t));
        let c = c.iter().rev().fold(Complex::ZERO, |v, c| v * t + *c) * turn;
        let twice = if self.is_pair() { 2.0 } else { 1.0 };
        twice * c.re * exp(self.pole.re * t)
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
        // множитель ниже 2⁻¹⁰²² — с точностью до младшего бита
        let error = size * (drift + 8.0 * U)
            + twice * c_error * growth * (1.0 + drift)
            + contour::TINY * c.abs();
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
    formula_error: f64,
    /// Узлы окна движения и наибольшие |w| и |h| к каждому из них.
    tops: Vec<(f64, [f64; 2])>,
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
        let points = tree::points(&poles(&d, cancel)?);
        let simples = tree::simples(&n, &d, &points)?;
        let shared = (&Wheel::default(), cancel);
        let weight = Tree::weight(&n, &d, &points, &simples, shared);
        let step = Tree::step(&n, &d, &points, &simples, shared);
        // отменённое разложение неполно
        if cancel.is_cancelled() {
            return Err(Error::Cancelled.into());
        }
        let (Some(weight), Some(step)) = (weight, step) else {
            return Err(Refusal::RootsNotSeparated);
        };
        let settles = weight.settles();
        let mut out = Self {
            constant: 0.0,
            modes: Vec::new(),
            formula_error: 0.0,
            tops: Vec::new(),
            settles,
            weight,
            step,
        };
        // момент 0 и окно движения
        let (from, to) = out.weight.window();
        let ratio = ln(to / from) / f64::from(WINDOW);
        let nodes = (0..=WINDOW).map(|k| from * exp(ratio * f64::from(k)));
        let times: Vec<f64> = core::iter::once(0.0).chain(nodes).collect();
        // кривые в этих узлах: [h, w]
        let curves: Vec<[(Dd, f64); 2]> =
            times.iter().map(|&t| [out.step.at(t), out.weight.at(t)]).collect();
        // потеря цифр — раньше диапазона: у огромного порядка бывает и то и другое
        if is_lost(&curves) {
            return Err(Refusal::ClosePoles);
        }
        // дальше растущая составляющая вне f64
        let known = curves.iter().take_while(|c| c.iter().all(|v| v.0.is_finite())).count();
        let (times, curves) = (&times[..known], &curves[..known]);
        let top = curves.iter().fold([0.0_f64; 2], |[w, h], c| {
            [w.max(c[1].0.to_f64().abs()), h.max(c[0].0.to_f64().abs())]
        });
        let dc = out.step.constant();
        (out.modes, out.constant) = out.weight.modes(dc, &points, times, top, false)?;
        out.formula_error = out.compare_formula(times, curves);
        // Потери обеих записей оценены сверху, а кривые уже есть: если выбранная заметно
        // от них отходит, решает само расхождение (R-5.6b-29)
        if out.formula_error > tree::VISIBLE
            && let Ok((modes, constant)) = out.weight.modes(dc, &points, times, top, true)
            && modes.len() > out.modes.len()
        {
            let other = Self { modes, constant, ..out.clone() };
            let error = other.compare_formula(times, curves);
            if error < out.formula_error {
                out = Self { formula_error: error, ..other };
            }
        }
        let mut most = [0.0_f64; 2];
        let running = |(&t, c): (&f64, &[(Dd, f64); 2])| {
            most = [most[0].max(c[1].0.to_f64().abs()), most[1].max(c[0].0.to_f64().abs())];
            (t, most)
        };
        out.tops = times.iter().zip(curves).map(running).collect();
        Ok(out)
    }

    /// Наибольшее расхождение показанной формулы с кривыми на окне, в долях
    /// наибольшего |h| или |w|.
    fn compare_formula(&self, times: &[f64], curves: &[[(Dd, f64); 2]]) -> f64 {
        let (mut top, mut far) = ([0.0_f64; 2], [0.0_f64; 2]);
        for (&t, [h, w]) in times.iter().zip(curves) {
            let pairs = [(h.0.to_f64(), self.formula(t)), (w.0.to_f64(), self.weight_formula(t))];
            if pairs.iter().any(|(a, b)| !(a.is_finite() && b.is_finite())) {
                break;
            }
            for (i, (a, b)) in pairs.into_iter().enumerate() {
                top[i] = top[i].max(a.abs());
                far[i] = far[i].max((a - b).abs());
            }
        }
        (far[0] / top[0]).max(far[1] / top[1])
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
        self.modes.iter().fold(self.constant, |s, m| s + m.value(&m.step, t))
    }

    /// То же для w(t).
    #[must_use]
    pub fn weight_formula(&self, t: f64) -> f64 {
        self.modes.iter().map(|m| m.value(&m.residue, t)).sum()
    }

    /// Наибольшее расхождение формулы с h(t) и w(t) в узлах окна движения и в нуле, в
    /// долях наибольшего значения. Это оценка, а не граница: между узлами оно бывает
    /// до 2,6 раза больше (R-5.6b-33). М-K-082.
    #[must_use]
    pub fn formula_error(&self) -> f64 {
        self.formula_error
    }

    /// Формулу надо пометить «приближённая»: расхождение больше 10⁻⁹. Так бывает у
    /// близких полюсов, которые ни одним кратным, ни по отдельности в f64 не
    /// записать. Сами h(t) и w(t) при этом верны.
    #[must_use]
    pub fn is_formula_approximate(&self) -> bool {
        self.formula_error > tree::VISIBLE || self.modes.iter().any(|m| m.approximate)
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
    /// значение не помещается в f64; [`Error::StepAccuracy`] — граница ошибки в этот
    /// момент больше 10⁻⁶ и от самого значения, и от наибольшего к этому моменту.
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
        // вместе с ближайшим узлом справа: в самом нуле h ещё нет
        let next = self.tops.partition_point(|x| x.0 <= t);
        let node = self.tops.get(next).or(self.tops.last());
        let top = node.map_or(0.0, |x| x.1[usize::from(!weight)]);
        let top = top.max(value.abs());
        if !value.is_finite() {
            Err(Error::RangeHigh)
        } else if error <= LOST * top + f64::MIN_POSITIVE {
            Ok(Estimate { value, error })
        } else {
            // число без верных цифр не выдаётся (R-5.6b-19, R-5.6b-27)
            Err(Error::StepAccuracy)
        }
    }

    /// Расхождение с кривой h(t), посчитанной численно, по всем её узлам. Узел, где
    /// верных цифр у суммы нет, пропускается: сверку остальных он не отменяет.
    /// М-K-084, R-5.6b-31.
    ///
    /// # Errors
    /// [`Error::LengthMismatch`] — узлов нет или массивы разной длины;
    /// [`Error::NotFinite`]; [`Error::StepAccuracy`] — верных цифр нет ни в одном узле;
    /// остальные отказы [`RootResponse::step`].
    pub fn deviation(&self, t: &[f64], h: &[f64]) -> Result<Deviation> {
        if t.is_empty() || t.len() != h.len() {
            return Err(Error::LengthMismatch);
        }
        let mut worst = Deviation { max: -1.0, at: 0.0, error: 0.0 };
        for (&t, &h) in t.iter().zip(h) {
            if !h.is_finite() {
                return Err(Error::NotFinite);
            }
            let x = match self.step(t) {
                Err(Error::StepAccuracy) => continue,
                x => x?,
            };
            let gap = (x.value - h).abs();
            if gap > worst.max {
                (worst.max, worst.at) = (gap, t);
            }
            worst.error = worst.error.max(x.error);
        }
        if worst.max < 0.0 { Err(Error::StepAccuracy) } else { Ok(worst) }
    }
}

/// Полюсы: нулевые корни сняты до поиска, и остальные те же, что без интегратора. С
/// лишней степенью поиск иногда дробит широкое скопление. R-5.6b-30.
///
/// Ноль от вычитания снимается так же: полюсы — только подсказка, а доказательство берёт
/// весь D с его ошибками. R-5.6b-34.
fn poles(d: &Bounded, cancel: &dyn Cancel) -> Result<Vec<Group>> {
    let (c, m) = (d.poly().coeffs(), d.majorant());
    let zeros = c.iter().rev().take_while(|c| c.is_zero()).count();
    let rest = c.len() - zeros;
    if zeros == 0 || rest < 2 {
        return Ok(roots::find(d, cancel)?.groups().to_vec());
    }
    let left = Bounded::new(Poly::new(c[..rest].to_vec())?, Poly::new(m[..rest].to_vec())?)?;
    let mut all = roots::find(&left, cancel)?.groups().to_vec();
    all.push(Group {
        center: Complex::ZERO,
        center_error: 0.0,
        radius: 0.0,
        multiplicity: zeros,
        sensitivity: 0.0,
        doubtful: false,
    });
    Ok(all)
}

/// Скопление полюсов, у которого граница ошибки h или w больше 10⁻⁶ от
/// наибольшего |h| или |w| на окне: вычеты уничтожаются почти целиком. М-K-083. У w
/// скопление быстрых полюсов рядом с медленным видно, а в h его закрывает
/// медленный.
fn is_lost(curves: &[[(Dd, f64); 2]]) -> bool {
    (0..2).any(|i| {
        let (mut top, mut error) = (0.0_f64, 0.0_f64);
        // дальше растущая составляющая вне f64
        for (v, e) in curves.iter().map(|c| c[i]).take_while(|c| c.0.is_finite()) {
            (top, error) = (top.max(v.to_f64().abs()), error.max(e));
        }
        error > LOST * top || error.is_nan()
    })
}

/// Наименьшая мажоранта: 2⁻⁹⁰⁰. Коэффициент, ушедший при масштабировании ниже
/// 2⁻¹⁰²², теряет цифры, а мажоранта — вместе с ним, и потеря была бы не видна. С
/// этим полом ошибка коэффициента — не меньше 2⁻¹⁰⁰⁰, то есть больше любой потери.
/// R-5.6b-17.
const FLOOR: f64 = 1.183_052_186_166_774_7e-271;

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
        let m = p.majorant().iter().enumerate().map(|(k, x)| ldexp(*x, down(k)).max(FLOOR));
        let m = m.collect();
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
    // Ньютон дошёл до точного нуля: 0/0 — не «диапазон», а не простой полюс (R-5.6b-30)
    if c.is_nan() {
        return Ok(None);
    }
    // p·c вне f64 — тот же отказ, что у коэффициентов
    let finite = step.is_finite() && residue.is_finite() && residue_error.is_finite();
    if finite { Ok(Some(out)) } else { Err(Error::RangeHigh) }
}

#[cfg(test)]
mod tests;
