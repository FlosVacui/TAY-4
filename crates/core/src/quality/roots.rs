//! Показатели по корням: устойчивость, η, μ, ψ (М-K-110…112).

use super::{Indicator, Missing, finite};
use crate::complex::Complex;
use crate::error::{Error, Result};
use crate::math::expm1;
use crate::roots::Group;
use crate::routh::{RootCount, Stability};

/// Корень или группа неразличимых корней с оценкой погрешности. М-C-017…019.
///
/// Группа из μ корней — **одна** запись с кратностью μ, а не μ записей: иначе
/// счётчики умножатся.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RootPoint {
    /// Значение; у группы — её центр.
    pub z: Complex,
    /// r: в круге |p − z| ≤ r лежат все корни записи.
    pub radius: f64,
    /// Кратность μ ≥ 1.
    pub multiplicity: usize,
    /// Метка «?»: корень известен неточно или чувствителен к данным.
    pub doubtful: bool,
}

/// Положение корня относительно мнимой оси. М-C-023, М-K-011.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RootSide {
    /// re < −r.
    Left,
    /// |re| ≤ r: знак re ничего не значит.
    Axis,
    /// re > r.
    Right,
}

impl From<&Group> for RootPoint {
    fn from(g: &Group) -> Self {
        Self { z: g.center, radius: g.radius, multiplicity: g.multiplicity, doubtful: g.doubtful }
    }
}

impl RootPoint {
    /// Простой корень без метки.
    #[must_use]
    pub fn simple(re: f64, im: f64, radius: f64) -> Self {
        Self { z: Complex::new(re, im), radius, multiplicity: 1, doubtful: false }
    }

    /// Положение относительно мнимой оси. М-C-023.
    #[must_use]
    pub fn side(&self) -> RootSide {
        if self.z.re > self.radius {
            RootSide::Right
        } else if self.z.re < -self.radius {
            RootSide::Left
        } else {
            RootSide::Axis
        }
    }

    /// Запись годится: числа конечны, радиус не отрицателен, кратность не ноль.
    pub(super) fn check(&self) -> Result<()> {
        if !self.z.is_finite() || !self.radius.is_finite() {
            return Err(Error::NotFinite);
        }
        if self.radius < 0.0 || self.multiplicity == 0 {
            return Err(Error::OutOfDomain);
        }
        Ok(())
    }
}

/// Число корней слева, на мнимой оси и справа, с кратностями. М-K-011.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Counts {
    /// Слева.
    pub left: usize,
    /// На мнимой оси.
    pub axis: usize,
    /// Справа.
    pub right: usize,
}

impl Counts {
    /// Счёт по сторонам кругов. М-K-011.
    #[must_use]
    pub fn of(roots: &[RootPoint]) -> Self {
        let of = |side| roots.iter().filter(|r| r.side() == side).map(|r| r.multiplicity).sum();
        Self { left: of(RootSide::Left), axis: of(RootSide::Axis), right: of(RootSide::Right) }
    }
}

impl From<Counts> for RootCount {
    fn from(c: Counts) -> Self {
        Self { right: c.right, axis: c.axis }
    }
}

/// Число, посчитанное по корням, вместе с его погрешностью. М-K-110, М-K-111.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    /// Значение.
    pub value: f64,
    /// Точное число отличается не больше чем на `error`, если корни лежат в
    /// своих кругах. Без учёта последнего округления; у ψ — не больше 1.
    pub error: f64,
    /// Число определяется корнем с меткой «?».
    pub doubtful: bool,
}

/// Показатели по корням. М-K-110…112.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RootQuality {
    /// Счётчики корней.
    pub counts: Counts,
    /// Устойчивость.
    pub stability: Indicator<Stability>,
    /// Степень устойчивости η = −max Re, 1/с.
    pub eta: Indicator<Estimate>,
    /// Колебательность μ = max |Im/Re| по левым корням.
    pub mu: Indicator<Estimate>,
    /// Затухание за период ψ.
    pub psi: Indicator<Estimate>,
}

/// Затухание за период по колебательности: ψ = 1 − e^(−2π/μ). М-K-112.
///
/// При μ → 0 она стремится к единице; у самой μ = 0 периода нет, и показатель
/// не выводится ([`Missing::NoOscillation`]).
#[must_use]
pub fn damping(mu: f64) -> f64 {
    -expm1(-core::f64::consts::TAU / mu)
}

/// Наибольшее по корням: `bounds` даёт у корня значение и границы, между
/// которыми лежит точное число.
fn largest<'a>(
    roots: impl Iterator<Item = &'a RootPoint> + Clone,
    bounds: impl Fn(&RootPoint) -> [f64; 3],
) -> Option<Estimate> {
    let [value, low, high] = roots
        .clone()
        .map(&bounds)
        .reduce(|a, b| [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])])?;
    // наибольшим может оказаться любой корень, чья верхняя граница не ниже low
    let doubtful = roots.filter(|r| bounds(r)[2] >= low).any(|r| r.doubtful);
    // у η и μ верхняя граница отстоит от значения не меньше нижней
    Some(Estimate { value, error: high - value, doubtful })
}

/// Показатели по корням характеристического многочлена. М-K-110…112.
///
/// Пустой срез — корней нет или они не найдены: у показателей причина
/// [`Missing::NoRoots`]. Класс корня решает его круг, а не постоянный порог
/// (М-C-023). В μ и ψ входят только левые корни: рядом с ними надо показывать
/// устойчивость.
///
/// # Errors
/// [`Error::NotFinite`], [`Error::OutOfDomain`] — запись корня негодна.
pub fn root_quality(roots: &[RootPoint]) -> Result<RootQuality> {
    roots.iter().try_for_each(RootPoint::check)?;
    let counts = Counts::of(roots);
    let stability = if roots.is_empty() {
        Err(Missing::NoRoots)
    } else {
        Ok(RootCount::from(counts).stability())
    };
    let eta = largest(roots.iter(), |r| [r.z.re, r.z.re - r.radius, r.z.re + r.radius])
        .map(|x| {
            if stability == Ok(Stability::Boundary) {
                // самый правый корень на оси: знак его Re — шум
                Estimate { value: 0.0, error: x.error + x.value.abs(), ..x }
            } else {
                Estimate { value: -x.value, ..x }
            }
        })
        .ok_or(Missing::NoRoots);
    let left = roots.iter().filter(|r| r.side() == RootSide::Left);
    let mu = largest(left, |r| {
        let (re, im) = (-r.z.re, r.z.im.abs());
        // отделённый простой корень с im = 0 вещественный точно: его круг
        // симметричен относительно вещественной оси
        let real = im == 0.0 && r.multiplicity == 1 && !r.doubtful;
        let spread = if real { 0.0 } else { r.radius };
        [im / re, (im - spread).max(0.0) / (re + r.radius), (im + spread) / (re - r.radius)]
    })
    .ok_or(if roots.is_empty() { Missing::NoRoots } else { Missing::NoLeftRoots })
    .and_then(|x| finite(x.value).and(finite(x.error)).map(|_| x));
    let psi = mu.and_then(|m| {
        if m.value == 0.0 {
            return Err(Missing::NoOscillation);
        }
        let value = damping(m.value);
        // ψ убывает с ростом μ; при μ → 0 она стремится к единице
        let high = if m.error < m.value { damping(m.value - m.error) } else { 1.0 };
        let error = (high - value).max(value - damping(m.value + m.error));
        Ok(Estimate { value, error, doubtful: m.doubtful })
    });
    Ok(RootQuality { counts, stability, eta, mu, psi })
}
