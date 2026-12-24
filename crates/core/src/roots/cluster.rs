//! Группы неразличимых корней (М-C-018), чувствительность (М-C-019),
//! вещественность и сопряжённые пары (М-C-020).

use super::aberth::{Nodes, Work};
use super::disk::Disk;
use super::eval::{bound, exp_limited, ln_product, ln_scale, taylor};
use crate::complex::{Complex, ComplexDd};
use crate::dd::Dd;
use crate::math::{exponent, ldexp, ln};
use crate::{U, U_DD};

/// Относительная неопределённость исходных данных ρ = 2⁻⁵³ (М-C-019).
pub(super) const RHO: f64 = U;

/// Круг с одним корнем или с группой из `multiplicity` корней.
#[derive(Clone, Copy, Debug)]
pub(super) struct Circle {
    pub(super) z: Complex,
    /// Ошибка центра (М-D-009); у простого корня — r.
    pub(super) center_error: f64,
    pub(super) r: f64,
    pub(super) s: f64,
    pub(super) multiplicity: usize,
    /// Приближение отклонённой компоненты: пары для него не ищутся (М-C-020).
    pub(super) rejected: bool,
    /// Номер группы, если это одна из μ записей с общим значением (М-C-052), а
    /// не круг на всю группу. Само значение группу не опознаёт: разные числа
    /// double-double после округления бывают равны.
    pub(super) repeated: Option<usize>,
}

impl Circle {
    /// Записи одной группы.
    pub(super) fn same_group(&self, other: &Self) -> bool {
        self.repeated.is_some() && self.repeated == other.repeated
    }

    /// Простой корень.
    pub(super) fn simple(z: Complex, r: f64, s: f64) -> Self {
        Self { z, center_error: r, r, s, multiplicity: 1, rejected: false, repeated: None }
    }
}

/// Связные компоненты: номер компоненты каждого элемента — наименьший номер
/// её членов.
pub(super) fn components(n: usize, linked: impl Fn(usize, usize) -> bool) -> Vec<usize> {
    let mut label: Vec<usize> = (0..n).collect();
    for i in 0..n {
        for j in 0..i {
            let (a, b) = (label[i].min(label[j]), label[i].max(label[j]));
            if a != b && linked(i, j) {
                label.iter_mut().filter(|x| **x == b).for_each(|x| *x = a);
            }
        }
    }
    label
}

/// s = (ρ·B_M(c) / (|a₀|·∏|c − zⱼ|))^(1/μ); `gaps` — расстояния до корней вне
/// группы. М-C-019.
pub(super) fn sensitivity(
    work: &Work,
    c: ComplexDd,
    multiplicity: usize,
    gaps: impl Iterator<Item = f64>,
) -> f64 {
    let ac = c.abs();
    let front = ln(RHO) + ln(bound(&work.m, ac)) + ln_scale(work.degree(), ac) - ln(work.lead());
    // совпавшие узлы: чувствительность не ограничена
    ln_product(gaps).map_or(super::eval::LIMIT, |p| exp_limited((front - p) / multiplicity as f64))
}

/// Группа с общим центром.
pub(super) struct Center {
    pub(super) c: ComplexDd,
    /// Ошибка центра. М-D-009.
    pub(super) error: f64,
    /// Радиус круга, в котором лежат все корни группы. М-C-018, п. 5.
    pub(super) radius: f64,
}

/// Центр группы, его ошибка и радиус; `None` — центр не согласуется с
/// кратностью. `free(c)` — расстояние от c до ближайшего чужого круга.
/// М-C-018, п. 2–5; М-D-009.
pub(super) fn center(
    work: &Work,
    z: &[ComplexDd],
    r: &[f64],
    free: impl Fn(ComplexDd) -> f64,
) -> Option<Center> {
    let mu = z.len();
    let count = Dd::from(mu as f64);
    let sum = z.iter().fold(ComplexDd::ZERO, |s, &x| s + x);
    let mean = ComplexDd::new(sum.re / count, sum.im / count);
    let spread =
        |c: ComplexDd| z.iter().zip(r).fold(0.0_f64, |m, (x, r)| m.max((*x - c).abs() + r));
    let reach = spread(mean);
    // Замена p = 2^σ·t с |t| ≤ 1: степени |c| не выходят за диапазон. Масштаб
    // 2^(σk) у Tₖ и его порога общий, поэтому решения не меняются.
    let sigma = exponent(mean.abs()).map_or(0, |e| e + 1);
    let (a, m) = rescale(&work.a, &work.m, sigma);
    let scaled = |c: ComplexDd| ComplexDd::new(c.re.ldexp(-sigma), c.im.ldexp(-sigma));
    let mut c = mean;
    for _ in 0..6 {
        let t = taylor(&a, &m, scaled(c), mu).t;
        let step = t[mu - 1] / (t[mu] * count);
        let next = c - ComplexDd::new(step.re.ldexp(sigma), step.im.ldexp(sigma));
        if !next.is_finite() || (next - mean).abs() > reach || next == c {
            break;
        }
        c = next;
    }
    let t = taylor(&a, &m, scaled(c), mu - 1);
    let n = work.degree() as f64;
    let fits = (0..mu).all(|k| {
        let noise = U_DD * (4.0 * n * t.b[k] + work.gamma * t.bm[k]);
        t.t[k].abs() <= 16.0 * noise
    });
    if !fits {
        return None;
    }
    let cover = spread(c);
    let size = z.iter().fold(0.0_f64, |m, x| m.max((*x - c).abs()));
    let disk = Disk::new(work.input(), c, size);
    // радиус по Руше; если не доказан — радиус покрытия
    Some(match disk.radius(mu, cover, free(c)) {
        Some(r) => {
            let radius = r + U * c.abs();
            Center { c, error: disk.center_error(mu, r).min(radius), radius }
        }
        None => Center { c, error: cover, radius: cover },
    })
}

/// Коэффициенты многочлена от t, p = 2^σ·t, снова нормированные.
pub(super) fn rescale(a: &[Dd], m: &[f64], sigma: i32) -> (Vec<Dd>, Vec<f64>) {
    let n = a.len() - 1;
    let power = |k: usize| sigma * (n - k) as i32;
    let top = a.iter().enumerate().filter_map(|(k, x)| exponent(x.hi()).map(|e| e + power(k)));
    let top = top.max().unwrap_or(0) + 1;
    let a = a.iter().enumerate().map(|(k, x)| x.ldexp(power(k) - top)).collect();
    let m = m.iter().enumerate().map(|(k, &x)| ldexp(x, power(k) - top).min(f64::MAX));
    (a, m.collect())
}

/// Группы М-C-018 и чувствительность М-C-019. Второе — признак неудачи.
pub(super) fn circles(work: &Work, nodes: &Nodes) -> (Vec<Circle>, bool) {
    let Nodes { z, r, .. } = nodes;
    let n = z.len();
    let gap = |i: usize, j: usize| (z[i] - z[j]).abs();
    let label = if nodes.isolated {
        (0..n).collect()
    } else {
        components(n, |i, j| gap(i, j) <= r[i] + r[j])
    };
    let mut failed = nodes.failed;
    // центр с радиусом, кратность и отказ каждого круга
    let mut units: Vec<(Center, usize, bool)> = Vec::with_capacity(n);
    let alone = |i: usize, r: f64| Center { c: z[i], error: r, radius: r };
    for root in (0..n).filter(|&i| label[i] == i) {
        let members: Vec<usize> = (root..n).filter(|&j| label[j] == root).collect();
        if members.len() == 1 {
            units.push((alone(root, r[root]), 1, false));
            continue;
        }
        let zs: Vec<ComplexDd> = members.iter().map(|&j| z[j]).collect();
        let rs: Vec<f64> = members.iter().map(|&j| r[j]).collect();
        let free = |c: ComplexDd| {
            let strangers = (0..n).filter(|&j| label[j] != root);
            strangers.map(|j| (c - z[j]).abs() - r[j]).fold(f64::INFINITY, f64::min)
        };
        if let Some(center) = center(work, &zs, &rs, free) {
            units.push((center, members.len(), false));
        } else {
            failed = true;
            for &i in &members {
                let cover = members.iter().fold(0.0_f64, |m, &j| m.max(gap(i, j) + r[j]));
                units.push((alone(i, cover), 1, true));
            }
        }
    }
    let circle = |(i, (center, multiplicity, rejected)): (usize, &(Center, usize, bool))| {
        let (c, multiplicity) = (center.c, *multiplicity);
        let gaps = units.iter().enumerate().filter(|(j, _)| *j != i);
        let gaps = gaps.flat_map(|(_, u)| core::iter::repeat_n((c - u.0.c).abs(), u.1));
        let s = sensitivity(work, c, multiplicity, gaps);
        Circle {
            center_error: center.error,
            multiplicity,
            rejected: *rejected,
            ..Circle::simple(c.to_f64(), center.radius, s)
        }
    };
    (units.iter().enumerate().map(circle).collect(), failed)
}

/// Вещественные корни и пары по зеркальным соседям. Возвращает признак
/// неудачи. М-C-020.
pub(super) fn mirror(c: &mut [Circle]) -> bool {
    let n = c.len();
    // Sᵢ: единственный сосед или `None`
    let single = |i: usize| -> Option<usize> {
        let near = |k: &usize| (c[i].z.conj() - c[*k].z).abs() <= c[i].r + c[*k].r;
        let mut s = (0..n).filter(near);
        let first = s.next()?;
        s.next().is_none().then_some(first)
    };
    let mut failed = false;
    let mut real = vec![false; n];
    let mut partner: Vec<Option<usize>> = vec![None; n];
    for i in (0..n).filter(|&i| !c[i].rejected) {
        match single(i) {
            Some(j) if j == i => real[i] = true,
            Some(j) if !c[j].rejected && c[i].multiplicity == c[j].multiplicity => {
                for (a, b) in [(i, j), (j, i)] {
                    failed |= partner[a].is_some_and(|p| p != b);
                    partner[a].get_or_insert(b);
                }
            }
            _ => {}
        }
    }
    for i in 0..n {
        match partner[i] {
            _ if c[i].rejected => {}
            None if real[i] => c[i].z.im = 0.0,
            Some(j) if !real[i] && !real[j] && partner[j] == Some(i) => {
                if i < j {
                    let (a, b) = (c[i], c[j]);
                    let w = (a.z + b.z.conj()) * 0.5;
                    let (r, s) = (a.r.max(b.r), a.s.max(b.s));
                    let center_error = a.center_error.max(b.center_error);
                    c[i] = Circle { z: w, center_error, r, s, ..a };
                    c[j] = Circle { z: w.conj(), center_error, r, s, ..b };
                }
            }
            _ => failed = true,
        }
    }
    failed
}
