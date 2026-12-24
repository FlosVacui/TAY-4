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
mod disk;
mod eval;
pub mod locus;
mod low;
mod removed;

#[cfg(test)]
mod tests;

use crate::EPS_ZERO;
use crate::cancel::Cancel;
use crate::complex::Complex;
use crate::error::{Error, Result};
use crate::math::ln;
use crate::poly::{Bounded, is_negligible};
use crate::routh::RootGroup;

use aberth::{Limits, Work};
use cluster::{Circle, RHO};
use eval::{LIMIT, exp_limited};
use removed::Removed;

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

/// Сторона круга |p − z| ≤ r. М-C-023.
fn side(z: Complex, radius: f64) -> Side {
    if z.re > radius {
        Side::Right
    } else if z.re < -radius {
        Side::Left
    } else {
        Side::Axis
    }
}

/// Группа неразличимых корней; простой корень — группа из одного.
/// М-C-018.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Group {
    /// Общее значение. У вещественного im = 0 точно, у пары im противоположны
    /// до бита.
    pub center: Complex,
    /// Ошибка самого центра: |c − среднее корней группы|. Годится там, где
    /// спрашивают о центре (М-D-009); для стороны нужен `radius`.
    pub center_error: f64,
    /// r — круг этого радиуса содержит все μ корней группы. В совместимости,
    /// где близкие корни не объединяются, — все корни компоненты
    /// пересекающихся кругов. М-C-017, М-C-018, п. 5; М-C-052, п. 1.
    pub radius: f64,
    /// μ — число корней в группе. М-C-018.
    pub multiplicity: usize,
    /// s — сдвиг корня, если каждый коэффициент изменится относительно на
    /// 2⁻⁵³. М-C-019.
    pub sensitivity: f64,
    /// Метка «?»: корень известен неточно, чувствителен к данным или поиск не
    /// удался. М-C-019.
    pub doubtful: bool,
}

impl Group {
    /// Положение всех корней группы относительно мнимой оси. М-C-023.
    #[must_use]
    pub fn side(&self) -> Side {
        side(self.center, self.radius)
    }

    /// Группа для проверки близости к оси. М-D-009.
    #[must_use]
    pub fn to_axis_group(&self) -> RootGroup {
        RootGroup {
            center: self.center,
            multiplicity: self.multiplicity,
            radius: self.center_error,
            noise: self.sensitivity,
        }
    }
}

/// Корень с оценками: одна из μ записей группы. М-C-001.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Root {
    /// Значение: центр группы.
    pub z: Complex,
    /// r — точный корень лежит в круге |p − z| ≤ r. М-C-017, М-C-018.
    pub radius: f64,
    /// s — чувствительность к данным. М-C-019.
    pub sensitivity: f64,
    /// μ — число корней в группе с этим общим значением. М-C-018.
    pub multiplicity: usize,
    /// Метка «?». М-C-019.
    pub doubtful: bool,
}

impl Root {
    /// Положение относительно мнимой оси. М-C-023.
    #[must_use]
    pub fn side(&self) -> Side {
        side(self.z, self.radius)
    }
}

/// Чем закончился поиск. М-C-022.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    /// `Готово`.
    Ready,
    /// `НетСходимости`: корни не разделены. Значения — лучшие приближения,
    /// метки у всех. Числа при этом бывают верны, но не доказаны: так
    /// заканчиваются две близкие группы высокой кратности.
    NotConverged,
    /// `НулевойМногочлен`: корней нет.
    ZeroPolynomial,
}

/// Корни многочлена по порядку М-C-021. М-C-001.
#[derive(Clone, Debug, PartialEq)]
pub struct Roots {
    groups: Vec<Group>,
    // те же группы, развёрнутые по кратности: `as_slice` отдаёт срез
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

    /// Группы в том же порядке, каждая один раз; сумма μ — степень. При
    /// [`Status::NotConverged`] неразделённые корни стоят по одному, μ = 1.
    /// М-C-018.
    #[must_use]
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// Группы для звёздочки Рауса; `None` — корни не разделены. М-D-009.
    #[must_use]
    pub fn axis_groups(&self) -> Option<Vec<RootGroup>> {
        let ready = self.status == Status::Ready;
        ready.then(|| self.groups.iter().map(Group::to_axis_group).collect())
    }

    /// Состояние. М-C-022.
    #[must_use]
    pub fn status(&self) -> Status {
        self.status
    }

    /// Число корней слева, на мнимой оси и справа. М-C-023.
    #[must_use]
    pub fn count(&self, side: Side) -> usize {
        self.groups.iter().filter(|g| g.side() == side).map(|g| g.multiplicity).sum()
    }

    /// Сборка ответа: метки (М-C-019, М-C-022) и порядок (М-C-021).
    fn assemble(circles: Vec<Circle>, failed: bool) -> Self {
        // у круга нет предела — оценки нет (М-C-017)
        let failed = failed || circles.iter().any(|c| c.r >= LIMIT);
        let mut groups: Vec<Group> = Vec::with_capacity(circles.len());
        let mut seen: Vec<usize> = Vec::new();
        for c in circles {
            // −0 в порядке не участвует
            let center = Complex::new(c.z.re + 0.0, c.z.im + 0.0);
            if let Some(group) = c.repeated {
                if seen.contains(&group) {
                    continue;
                }
                seen.push(group);
            }
            let limit = ILL_CONDITIONED * center.abs();
            groups.push(Group {
                center,
                center_error: c.center_error,
                radius: c.r,
                multiplicity: c.multiplicity,
                sensitivity: c.s,
                doubtful: failed || c.r.max(c.s) > limit,
            });
        }
        groups.sort_by(|a, b| {
            let (x, y) = (a.center, b.center);
            y.re.total_cmp(&x.re)
                .then(x.im.abs().total_cmp(&y.im.abs()))
                .then(y.im.total_cmp(&x.im))
        });
        let copies = |g: &Group| {
            let root = Root {
                z: g.center,
                radius: g.radius,
                sensitivity: g.sensitivity,
                multiplicity: g.multiplicity,
                doubtful: g.doubtful,
            };
            core::iter::repeat_n(root, g.multiplicity)
        };
        let roots = groups.iter().flat_map(copies).collect();
        let status = if failed { Status::NotConverged } else { Status::Ready };
        Self { groups, roots, status }
    }

    fn zero_polynomial() -> Self {
        Self { groups: Vec::new(), roots: Vec::new(), status: Status::ZeroPolynomial }
    }
}

/// Многочлен, готовый к поиску корней.
struct Prepared {
    /// Действительной степени (М-B-060).
    reduced: Bounded,
    /// γ = 8(N_c + 1). М-C-017.
    gamma: f64,
    /// Сколько старших коэффициентов снято.
    lead: usize,
}

/// `None` — нулевой многочлен.
fn prepare(p: &Bounded) -> Result<Option<Prepared>> {
    if p.is_zero() {
        return Ok(None);
    }
    let reduced = p.reduce_degree();
    if reduced.degree() > MAX_ROOT_DEGREE {
        return Err(Error::RootDegree);
    }
    let lead = p.degree() - reduced.degree();
    Ok(Some(Prepared { reduced, gamma: 8.0 * (p.degree() as f64 + 1.0), lead }))
}

/// Корни многочлена в основном режиме. М-C-001.
///
/// Старшие коэффициенты, неотличимые от нуля, отбрасываются (М-B-060), младшие
/// дают нулевые корни (М-C-002). Передавать лучше многочлен до снятия старших
/// нулей: снятые коэффициенты сдвигают остальные корни, и этот сдвиг входит в
/// `radius` и `sensitivity`, а запас на ошибку сборки берётся по формальной
/// степени.
///
/// Отмена опрашивается на каждом проходе итераций.
///
/// # Errors
/// [`Error::RootDegree`] — степень больше [`MAX_ROOT_DEGREE`];
/// [`Error::RangeLow`] и [`Error::RangeHigh`] — коэффициенты различаются больше
/// чем в 2⁹⁶⁹ раз или корень не представим в f64; [`Error::Cancelled`].
pub fn find(p: &Bounded, cancel: &dyn Cancel) -> Result<Roots> {
    find_limited(p, Limits::SPEC, cancel)
}

/// Группы корней для звёздочки — в форме, которую ждёт
/// [`routh_table`](crate::routh::routh_table): `level` 0 — обычный счёт, точнее
/// него ничего нет. `None` — корни не разделены или счёт прерван. М-D-009.
#[must_use]
pub fn axis_groups(d: &Bounded, level: u32, cancel: &dyn Cancel) -> Option<Vec<RootGroup>> {
    if level > 0 {
        return None;
    }
    find(d, cancel).ok()?.axis_groups()
}

fn find_limited(p: &Bounded, limits: Limits, cancel: &dyn Cancel) -> Result<Roots> {
    let Some(Prepared { reduced, gamma, lead }) = prepare(p)? else {
        return Ok(Roots::zero_polynomial());
    };
    let (mut a, mut m) = (reduced.poly().coeffs(), reduced.majorant());
    // М-C-002: нулевые корни
    let mut noise = 0.0_f64;
    while let ([rest_a @ .., tail], [rest_m @ .., bound]) = (a, m)
        && !rest_a.is_empty()
        && is_negligible(*tail, *bound)
    {
        noise = noise.max(*bound);
        (a, m) = (rest_a, rest_m);
    }
    let zeros = reduced.degree() + 1 - a.len();
    let mut rejected = false;
    let mut circles = match a {
        [] | [_] => Vec::new(),
        [a0, a1] => vec![low::linear([*a0, *a1], m, gamma)?],
        [a0, a1, a2] => low::quadratic([*a0, *a1, *a2], m, gamma)?,
        _ => {
            let work = Work::new(a, m, gamma)?;
            let nodes = work.solve(limits, cancel)?;
            if nodes.coincident {
                rejected = true;
                compat::coincident(&work, &nodes.z)
            } else {
                let (circles, failed) = cluster::circles(&work, &nodes);
                rejected = failed;
                circles
            }
        }
    };
    let mut zero = (zeros > 0).then(|| {
        let last = a.last().map_or(0.0, |x| x.abs().to_f64());
        let part = |k: f64| {
            let shift = |noise: f64| (ln(k) + ln(noise) - ln(last)) / zeros as f64;
            if noise == 0.0 { 0.0 } else { exp_limited(shift(noise)) }
        };
        let zero = Circle::simple(Complex::ZERO, part(EPS_ZERO), part(RHO));
        Circle { multiplicity: zeros, ..zero }
    });
    // Сначала окончательные радиусы, потом по ним — вещественность и пары
    let mut failed = rejected;
    failed |= Removed::new(p, gamma, lead, zeros).apply(&mut circles, zero.as_mut());
    if a.len() > 3 {
        failed |= cluster::mirror(&mut circles);
    }
    circles.extend(zero);
    Ok(Roots::assemble(circles, failed))
}
