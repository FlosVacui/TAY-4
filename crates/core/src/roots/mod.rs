//! Корни вещественного многочлена с оценкой погрешности и корневой годограф
//! (`docs/math/c_roots.md`).
//!
//! [`find`] — основной режим: степени 1 и 2 по формулам, дальше метод
//! Аберта–Эрлиха в f64 и double-double. [`compat::find`] — метод
//! Бэрстоу–Ньютона версии 1.1 (совместимость). Обе функции чистые: результат
//! зависит только от многочлена.
//!
//! У каждого корня две оценки (М-C-019): `radius` — ошибка счёта, круг этого
//! радиуса содержит точный корень; `sensitivity` — сдвиг корня при изменении
//! данных на единицу округления f64.

mod aberth;
mod cluster;
pub mod compat;
mod eval;
pub mod locus;
mod low;

#[cfg(test)]
mod tests;

use crate::EPS_ZERO;
use crate::complex::Complex;
use crate::error::{Error, Result};
use crate::math::ln;
use crate::poly::{Bounded, is_negligible};

use aberth::{Limits, Work};
use cluster::{Circle, RHO};
use eval::{LIMIT, exp_limited};

/// Наибольшая степень для поиска корней. Системы CONTROL — до 60, многочлены
/// формул — до 240; время растёт как n², а у кратных корней как n³.
pub const MAX_ROOT_DEGREE: usize = 500;

/// Порог метки «?»: τ_c = 10⁻⁹, `RootIllCondTol` (М-C-019).
pub const ILL_CONDITIONED: f64 = 1e-9;

/// Положение корня относительно мнимой оси. М-C-023.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// re < −r.
    Left,
    /// |re| ≤ r: знак re ничего не значит.
    Axis,
    /// re > r.
    Right,
}

/// Корень с оценками. М-C-001.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Root {
    /// Значение. У вещественного корня im = 0 точно, у пары im противоположны
    /// до бита.
    pub z: Complex,
    /// r — оценка ошибки счёта: точный корень лежит в круге |p − z| ≤ r.
    /// М-C-017, М-C-018.
    pub radius: f64,
    /// s — сдвиг корня, если каждый коэффициент изменится относительно на
    /// 2⁻⁵³. М-C-019.
    pub sensitivity: f64,
    /// μ — число корней в группе с этим общим значением. М-C-018.
    pub multiplicity: usize,
    /// Метка «?»: корень чувствителен к данным или поиск не удался. М-C-019.
    pub doubtful: bool,
}

impl Root {
    /// Положение относительно мнимой оси. М-C-023.
    #[must_use]
    pub fn side(&self) -> Side {
        if self.z.re > self.radius {
            Side::Right
        } else if self.z.re < -self.radius {
            Side::Left
        } else {
            Side::Axis
        }
    }
}

/// Чем закончился поиск. М-C-022.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    /// `Готово`.
    Ready,
    /// `НетСходимости`: корни — лучшие приближения, метки у всех.
    NotConverged,
    /// `НулевойМногочлен`: корней нет.
    ZeroPolynomial,
}

/// Корни многочлена по порядку М-C-021. М-C-001.
#[derive(Clone, Debug, PartialEq)]
pub struct Roots {
    roots: Vec<Root>,
    status: Status,
}

impl Roots {
    /// Корни: по убыванию re, вещественный раньше пары, im > 0 раньше im < 0.
    /// Их столько, какова действительная степень. М-C-021.
    #[must_use]
    pub fn as_slice(&self) -> &[Root] {
        &self.roots
    }

    /// Состояние. М-C-022.
    #[must_use]
    pub fn status(&self) -> Status {
        self.status
    }

    /// Число корней слева, на мнимой оси и справа. М-C-023.
    #[must_use]
    pub fn count(&self, side: Side) -> usize {
        self.roots.iter().filter(|r| r.side() == side).count()
    }

    /// Сборка ответа: метки (М-C-019, М-C-022) и порядок (М-C-021). `weight` —
    /// величина, которую метка сравнивает с τ_c|z|.
    fn assemble(mut roots: Vec<Root>, failed: bool, weight: fn(&Root) -> f64) -> Self {
        for r in &mut roots {
            // −0 в порядке не участвует
            r.z = Complex::new(r.z.re + 0.0, r.z.im + 0.0);
            r.doubtful = failed || weight(r) > ILL_CONDITIONED * r.z.abs();
        }
        roots.sort_by(|a, b| {
            let (x, y) = (a.z, b.z);
            y.re.total_cmp(&x.re)
                .then(x.im.abs().total_cmp(&y.im.abs()))
                .then(y.im.total_cmp(&x.im))
        });
        let status = if failed { Status::NotConverged } else { Status::Ready };
        Self { roots, status }
    }

    fn zero_polynomial() -> Self {
        Self { roots: Vec::new(), status: Status::ZeroPolynomial }
    }
}

/// Многочлен действительной степени (М-B-060) и γ = 8(N_c + 1) (М-C-017).
/// `None` — нулевой многочлен.
fn prepare(p: &Bounded) -> Result<Option<(Bounded, f64)>> {
    if p.is_zero() {
        return Ok(None);
    }
    let reduced = p.reduce_degree();
    if reduced.degree() > MAX_ROOT_DEGREE {
        return Err(Error::RootDegree);
    }
    Ok(Some((reduced, 8.0 * (p.degree() as f64 + 1.0))))
}

/// Корни многочлена в основном режиме. М-C-001.
///
/// Старшие коэффициенты, неотличимые от нуля, отбрасываются (М-B-060), младшие
/// дают нулевые корни (М-C-002). Запас на ошибку сборки берётся по формальной
/// степени, поэтому многочлен лучше передавать до снятия старших нулей.
/// Радиусы относятся к многочлену без отброшенного шума; отброшенный свободный
/// член сдвигает остальные корни не больше чем на 16·`sensitivity` в первом
/// порядке.
///
/// # Errors
/// [`Error::RootDegree`] — степень больше [`MAX_ROOT_DEGREE`];
/// [`Error::RangeLow`] и [`Error::RangeHigh`] — коэффициенты различаются больше
/// чем в 2⁹⁶⁹ раз или корень не представим в f64.
pub fn find(p: &Bounded) -> Result<Roots> {
    find_limited(p, Limits::SPEC)
}

fn find_limited(p: &Bounded, limits: Limits) -> Result<Roots> {
    let Some((p, gamma)) = prepare(p)? else { return Ok(Roots::zero_polynomial()) };
    let (mut a, mut m) = (p.poly().coeffs(), p.majorant());
    // М-C-002: нулевые корни
    let mut noise = 0.0_f64;
    while let ([rest_a @ .., tail], [rest_m @ .., bound]) = (a, m)
        && !rest_a.is_empty()
        && is_negligible(*tail, *bound)
    {
        noise = noise.max(*bound);
        (a, m) = (rest_a, rest_m);
    }
    let zeros = p.poly().coeffs().len() - a.len();
    let (mut circles, mut failed) = match a {
        [] | [_] => (Vec::new(), false),
        [a0, a1] => (vec![low::linear([*a0, *a1], m, gamma)?], false),
        [a0, a1, a2] => (low::quadratic([*a0, *a1, *a2], m, gamma)?, false),
        _ => {
            let work = Work::new(a, m, gamma)?;
            let nodes = work.solve(limits);
            if nodes.coincident {
                (compat::coincident(&work, &nodes.z), true)
            } else {
                let (mut circles, mut failed) = cluster::circles(&work, &nodes);
                failed |= cluster::mirror(&mut circles);
                (circles, failed)
            }
        }
    };
    if zeros > 0 {
        let last = a.last().map_or(0.0, |x| x.abs().to_f64());
        let part = |k: f64| {
            if noise == 0.0 {
                0.0
            } else {
                exp_limited((ln(k) + ln(noise) - ln(last)) / zeros as f64)
            }
        };
        failed |= part(EPS_ZERO) >= LIMIT;
        circles.push(Circle {
            z: Complex::ZERO,
            r: part(EPS_ZERO),
            s: part(RHO),
            multiplicity: zeros,
            rejected: false,
        });
    }
    let roots = circles.iter().flat_map(|c| {
        let root = Root {
            z: c.z,
            radius: c.r,
            sensitivity: c.s,
            multiplicity: c.multiplicity,
            doubtful: false,
        };
        core::iter::repeat_n(root, c.multiplicity)
    });
    Ok(Roots::assemble(roots.collect(), failed, |r| r.sensitivity))
}
