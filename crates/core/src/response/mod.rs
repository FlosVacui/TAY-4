//! Переходная и весовая характеристики по корням знаменателя
//! (М-K-082…М-K-084).
//!
//! На входе — строго правильная дробь N(p)/D(p) без запаздывания с простыми
//! полюсами. h(t) = Φ(0) + Σ (r_k/p_k)·e^(p_k·t), w(t) = Σ r_k·e^(p_k·t),
//! r_k = N(p_k)/D′(p_k). У каждого значения есть граница ошибки: у близких
//! полюсов вычеты велики и почти уничтожаются, и без неё неверные цифры не
//! отличить от верных.

use core::fmt;

use crate::cancel::Cancel;
use crate::complex::{Complex, ComplexDd};
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::math::{cos, exp, expm1, exponent, ldexp, ln, sin};
use crate::poly::Bounded;
use crate::roots::{self, Group, Side, Status};
use crate::{U, U_DD};

/// Полюсы ближе этой доли большего модуля — кратные или близкие. М-K-083.
pub const CLOSE_POLES: f64 = 1e-3;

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
    /// Полюс в нуле: Φ(0) не существует.
    PoleAtZero,
    /// Полюсы кратные или ближе [`CLOSE_POLES`] большего модуля, либо их
    /// скопление съедает верные цифры суммы.
    ClosePoles,
    /// Корни знаменателя не найдены раздельно. М-C-022.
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
            Self::PoleAtZero => "CORE-081",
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

/// Составляющая характеристики: вещественный полюс или комплексная пара.
/// М-K-082.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode {
    /// Полюс p = α + jβ; у пары — верхний, β > 0.
    pub pole: Complex,
    /// Коэффициент c = r/p переходной характеристики.
    pub step: Complex,
    /// Вычет r = N(p)/D′(p) — коэффициент весовой.
    pub residue: Complex,
    /// Метка «?» у корня: известен неточно или чувствителен к данным. М-C-019.
    pub doubtful: bool,
    exact: Exact,
}

/// Составляющая в double-double и границы ошибок.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Exact {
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

    /// A и B в записи e^(αt)(A·cos βt + B·sin βt) переходной характеристики; у
    /// вещественного полюса B = 0. М-K-082, FR-ANL-013.
    #[must_use]
    pub fn amplitudes(&self) -> (f64, f64) {
        if self.is_pair() { (2.0 * self.step.re, -2.0 * self.step.im) } else { (self.step.re, 0.0) }
    }

    /// Вклад c·e^(pt) (у пары — удвоенная вещественная часть) и его ошибка.
    fn at(&self, t: f64, weight: bool) -> (Dd, f64) {
        let x = &self.exact;
        let (c, c_error) =
            if weight { (x.residue, x.residue_error) } else { (x.step, x.step_error) };
        let twice = if self.is_pair() { 2.0 } else { 1.0 };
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
    dc: Dd,
    dc_error: f64,
    modes: Vec<Mode>,
    settles: bool,
}

impl RootResponse {
    /// Разложение дроби. Общий множитель p вызывающий сокращает сам. М-K-082,
    /// М-K-083.
    ///
    /// # Errors
    /// [`Refusal`] в порядке проверки: D ≡ 0, N ≡ 0, степень числителя, полюс в
    /// нуле, кратные или близкие полюсы, корни не найдены раздельно.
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
        let found = roots::find(den, cancel)?;
        let groups = found.groups();
        // кратный полюс — тоже причина, поэтому раньше, чем «не найдены»
        let zero = |g: &Group| g.center.abs() <= g.radius;
        if groups.iter().any(zero) {
            return Err(Refusal::PoleAtZero);
        }
        if has_close(groups) {
            return Err(Refusal::ClosePoles);
        }
        if found.status() != Status::Ready {
            return Err(Refusal::RootsNotSeparated);
        }
        let upper = groups.iter().filter(|g| g.center.im >= 0.0);
        let modes = upper.map(|g| mode(&n, &d, g)).collect::<core::result::Result<Vec<_>, _>>()?;
        let last = |p: &Bounded| {
            let k = p.degree();
            let (a, m) = (p.poly().coeffs()[k], p.majorant()[k]);
            (a, 8.0 * (k as f64 + 1.0) * U_DD * m)
        };
        let ((n0, en), (d0, ed)) = (last(&n), last(&d));
        let dc = n0.checked_div(d0)?;
        let (size, d0) = (dc.abs().to_f64(), d0.abs().to_f64());
        let dc_error = (en + size * ed) / d0 + 8.0 * U_DD * size;
        let settles = groups.iter().all(|g| g.side() == Side::Left);
        let out = Self { dc, dc_error, modes, settles };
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
        let size = self.modes.iter().map(|m| m.pole.abs());
        let (slow, fast) = size.fold((f64::INFINITY, 0.0_f64), |(a, b), p| (a.min(p), b.max(p)));
        let (from, to) = (0.1 / fast, 10.0 / slow);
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

    /// Составляющие: по убыванию вещественной части полюса.
    #[must_use]
    pub fn modes(&self) -> &[Mode] {
        &self.modes
    }

    /// Φ(0) = N(0)/D(0) — свободный член формулы, а не установившееся значение.
    #[must_use]
    pub fn constant(&self) -> f64 {
        self.dc.to_f64()
    }

    /// Установившееся значение h(∞) = Φ(0). `None` — предела нет: есть полюс
    /// справа или на мнимой оси. М-K-082.
    #[must_use]
    pub fn final_value(&self) -> Option<f64> {
        self.settles.then(|| self.constant())
    }

    /// h(t), t ≥ 0. При t = 0 точное значение — ноль, поэтому h(0) проверяет
    /// само разложение. М-K-082.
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
        let first = if weight { (Dd::ZERO, 0.0) } else { (self.dc, self.dc_error) };
        let mut size = first.0.abs().to_f64();
        let (sum, error) = self.modes.iter().fold(first, |(s, e), m| {
            let (v, dv) = m.at(t, weight);
            size += v.abs().to_f64();
            (s + v, e + dv)
        });
        let value = sum.to_f64();
        // MIN_POSITIVE: затухшая составляющая ниже диапазона f64 стала нулём
        let error = error
            + 8.0 * self.modes.len() as f64 * U_DD * size
            + U * value.abs()
            + if t > 0.0 { f64::MIN_POSITIVE } else { 0.0 };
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

/// Кратные или близкие полюсы. М-K-083.
fn has_close(groups: &[Group]) -> bool {
    groups.iter().enumerate().any(|(i, a)| {
        let near = |b: &Group| {
            let size = a.center.abs().max(b.center.abs());
            // круги ошибок тоже не должны сходиться
            (a.center - b.center).abs() - a.radius - b.radius < CLOSE_POLES * size
        };
        a.multiplicity > 1 || groups[i + 1..].iter().any(near)
    })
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

/// Составляющая полюса: уточнённый полюс, вычет и их ошибки.
fn mode(num: &Bounded, den: &Bounded, g: &Group) -> core::result::Result<Mode, Refusal> {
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
            return Err(Refusal::RootsNotSeparated);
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
    // соседние корни дальше CLOSE_POLES: корень в круге — тот самый
    if !(slope > 0.0 && radius < 0.1 * CLOSE_POLES * size) {
        return Err(Refusal::RootsNotSeparated);
    }
    let [(v, ev), (dv, edv), _] = n.at(t);
    let step = v / (t * dz);
    let c = step.abs();
    // сдвиг корня на radius меняет N, D′ и сам множитель p; запас 2 — на
    // вторые порядки
    let bend = 2.0 * (ddz.abs() + eddz);
    let error = 2.0 * ((dv.abs() + edv) * radius + ev) / (size * slope)
        + 2.0 * c * (radius / size + (bend * radius + edz) / slope)
        + 32.0 * U_DD * c;
    let up = n.exponent - d.exponent;
    let scale = |z: ComplexDd, k: i32| ComplexDd::new(z.re.ldexp(k), z.im.ldexp(k));
    let (step, step_error) = (scale(step, up), ldexp(error, up));
    let (pole, pole_error) = (scale(t, sigma), ldexp(radius, sigma));
    let residue = step * pole;
    let residue_error = step_error * (pole.abs() + pole_error) + step.abs() * pole_error;
    let exact = Exact { pole, step, residue, pole_error, step_error, residue_error };
    let mode = Mode {
        pole: pole.to_f64(),
        step: step.to_f64(),
        residue: residue.to_f64(),
        doubtful: g.doubtful,
        exact,
    };
    // p·c вне f64 — тот же отказ, что у коэффициентов
    let finite = mode.step.is_finite() && mode.residue.is_finite() && residue_error.is_finite();
    if finite { Ok(mode) } else { Err(Error::RangeHigh.into()) }
}

#[cfg(test)]
mod tests;
