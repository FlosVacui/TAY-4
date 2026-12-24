//! Метод Аберта–Эрлиха в три стадии (М-C-010…016).
//!
//! Стадия 1 — f64, стадия 2 — один проход в double-double с доказательством
//! изоляции, стадия 3 — итерация в double-double для кратных и близких корней.

use core::f64::consts::PI;

use super::disk::Input;
use super::eval::{
    LIMIT, bound, exp_limited, horner, inverse, inverse_dd, ln_product, ln_scale, value,
};
use crate::cancel::Cancel;
use crate::complex::{Complex, ComplexDd, Cx};
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::math::{cos, exp, exponent, ldexp, ln, sin};
use crate::{U, U_DD};

/// Наименьший двоичный порядок коэффициента после нормировки: ниже 2⁻⁹⁶⁹
/// младшее слово double-double уже не точно (граница М-B-040, п. 4).
const MIN_EXPONENT: i32 = -969;
/// Предел нормированной мажоранты: сумма по всем степеням остаётся конечной.
const MAJORANT_LIMIT: i32 = 900;

/// Пределы итераций. М-C-014, М-C-016.
#[derive(Clone, Copy)]
pub(super) struct Limits {
    /// `K_f` — проходы стадии 1.
    pub(super) single: usize,
    /// `K_т` — проходы стадий 1 и 3 вместе.
    pub(super) total: usize,
}

impl Limits {
    /// `K_f` = 60, `K_т` = 500.
    pub(super) const SPEC: Self = Self { single: 60, total: 500 };
}

/// Нормированный многочлен степени n ≥ 1 с ненулевыми крайними
/// коэффициентами. М-C-010.
pub(super) struct Work {
    /// Коэффициенты по убыванию степеней, наибольший модуль — в [0,5; 1).
    pub(super) a: Vec<Dd>,
    /// Мажоранты в том же масштабе.
    pub(super) m: Vec<f64>,
    /// `a`, округлённые до f64.
    c: Vec<f64>,
    /// γ = 8(N_c + 1) — запас на ошибку сборки (М-C-017).
    pub(super) gamma: f64,
}

/// Узлы и принятые ими радиусы.
pub(super) struct Nodes {
    /// Приближения.
    pub(super) z: Vec<ComplexDd>,
    /// Радиусы М-C-017 вместе с u|z|.
    pub(super) r: Vec<f64>,
    /// Круги стадии 2 уже попарно раздельны: группы искать не нужно.
    pub(super) isolated: bool,
    /// Признак неудачи М-C-016, п. 3, или М-C-017.
    pub(super) failed: bool,
    /// Узлы совпадают точно: вместо кругов — граница Коши (М-C-017).
    pub(super) coincident: bool,
    /// Проходы стадий 1 и 3.
    #[cfg(test)]
    pub(super) passes: [usize; 2],
}

impl Work {
    /// Нормировка степенью двойки. М-C-010.
    ///
    /// # Errors
    /// [`Error::RangeLow`] — отношение коэффициентов больше 2⁹⁶⁹: после
    /// нормировки меньший потерял бы точность.
    pub(super) fn new(a: &[Dd], m: &[f64], gamma: f64) -> Result<Self> {
        let top = a.iter().filter_map(|x| exponent(x.hi())).max().unwrap_or(0) + 1;
        if a.iter().filter_map(|x| exponent(x.hi())).any(|e| e - top < MIN_EXPONENT) {
            return Err(Error::RangeLow);
        }
        let a: Vec<Dd> = a.iter().map(|x| x.ldexp(-top)).collect();
        let cap = ldexp(1.0, MAJORANT_LIMIT);
        let m = m.iter().map(|&x| ldexp(x, -top).min(cap)).collect();
        let c = a.iter().map(|x| x.to_f64()).collect();
        Ok(Self { a, m, c, gamma })
    }

    pub(super) fn degree(&self) -> usize {
        self.a.len() - 1
    }

    /// Многочлен для разложения вокруг точки.
    pub(super) fn input(&self) -> Input<'_> {
        Input { a: &self.a, m: &self.m, gamma: self.gamma }
    }

    /// |a₀|.
    pub(super) fn lead(&self) -> f64 {
        self.c[0].abs()
    }

    /// `E_d(z)` в масштабе М-C-011 по уже посчитанной Bₐ. М-C-017.
    pub(super) fn error_bound(&self, b: f64, az: f64) -> f64 {
        U_DD * (4.0 * self.degree() as f64 * b + self.gamma * bound(&self.m, az))
    }

    /// Начальные приближения по многоугольнику Ньютона. М-C-012.
    pub(super) fn initial(&self) -> Vec<Complex> {
        let n = self.degree();
        let mut hull: Vec<(usize, f64)> = Vec::new();
        for (k, v) in self.c.iter().rev().enumerate().filter(|(_, v)| **v != 0.0) {
            let p = (k, ln(v.abs()));
            while let [.., o, q] = hull[..] {
                let run = |x: (usize, f64)| (x.0 - o.0) as f64;
                if run(p) * (q.1 - o.1) - (p.1 - o.1) * run(q) > 0.0 {
                    break;
                }
                hull.pop();
            }
            hull.push(p);
        }
        let mut z = Vec::with_capacity(n);
        for pair in hull.windows(2) {
            let [(k1, l1), (k2, l2)] = *pair else { continue };
            let l = k2 - k1;
            let radius = exp((l1 - l2) / l as f64);
            for t in 0..l {
                let angle = 2.0 * PI * t as f64 / l as f64 + 0.7 + 1.3 * k2 as f64;
                z.push(Cx::new(radius * cos(angle), radius * sin(angle)));
            }
        }
        z
    }

    /// Стадия 1: итерация в f64. Возвращает число проходов. М-C-014.
    pub(super) fn stage1(
        &self,
        z: &mut [Complex],
        limit: usize,
        cancel: &dyn Cancel,
    ) -> Result<usize> {
        let n = z.len();
        let nf = n as f64;
        let mut active: Vec<usize> = (0..n).collect();
        let mut passes = 0;
        while passes < limit && !active.is_empty() {
            poll(cancel)?;
            passes += 1;
            active.retain(|&i| {
                let zi = z[i];
                let v = horner(&self.c, zi, zi.abs());
                if v.p.abs() <= 4.0 * nf * U * v.b {
                    return false;
                }
                let sum = z.iter().enumerate().try_fold(Complex::ZERO, |s, (j, &zj)| {
                    if j == i {
                        return Some(s);
                    }
                    let d = zi - zj;
                    (d != Complex::ZERO).then(|| s + inverse(d))
                });
                let step = sum.and_then(|s| aberth_step(v.newton(zi, nf), s));
                let Some(step) = step.filter(|s| (zi - *s).is_finite()) else {
                    z[i] = zi + shift(zi, 1e-3);
                    return true;
                };
                z[i] = zi - step;
                step.abs() > 4.0 * U * z[i].abs()
            });
        }
        Ok(passes)
    }

    /// Стадия 2: один шаг Ньютона в double-double с доказанной изоляцией.
    /// `None` — набор не принят. М-C-015.
    pub(super) fn stage2(&self, z: &[Complex]) -> Option<Nodes> {
        let n = z.len();
        let nf = n as f64;
        let ln_front = ln(nf) - ln(self.lead());
        let derivative: Vec<f64> =
            self.c[..n].iter().enumerate().map(|(k, c)| c * (n - k) as f64).collect();
        let mut r0 = Vec::with_capacity(n);
        let mut next: Vec<Complex> = Vec::with_capacity(n);
        let mut rounding = Vec::with_capacity(n);
        for (i, &zi) in z.iter().enumerate() {
            let az = zi.abs();
            let zd = ComplexDd::from(zi);
            // п. 1: P и E_d в double-double, производная — в f64 с запасом e
            let (p, b) = value(&self.a, zd, az);
            let ed = self.error_bound(b, az);
            let (d, bd) = value(&derivative, zi, az);
            let e = 16.0 * (nf + 1.0) * U * bd;
            let low = d.abs() - e;
            if low <= 0.0 {
                return None;
            }
            // п. 2: радиус без u|z|
            let gaps = z.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, w)| (zi - *w).abs());
            r0.push(exp_limited(ln_front + ln(p.abs() + ed) + ln_scale(n, az) - ln_product(gaps)?));
            // п. 3; при |z| > 1 у числителя снято zⁿ, у производной — zⁿ⁻¹
            let (num, factor) = if az > 1.0 { (zd * p, az) } else { (p, 1.0) };
            let correction = num / d.into();
            next.push((zd - correction).to_f64());
            rounding.push((factor * ed + correction.abs() * e) / low);
        }
        let mut r = Vec::with_capacity(n);
        for i in 0..n {
            // п. 4–6
            let mut h = 0.0;
            for j in (0..n).filter(|&j| j != i) {
                let gap = (z[i] - z[j]).abs() - r0[i] - r0[j];
                if gap <= 0.0 {
                    return None;
                }
                h += 1.0 / gap;
            }
            let t = r0[i] * h;
            let az = next[i].abs();
            let exact = r0[i] * t / (1.0 - t) + rounding[i];
            // NaN тоже отправляет на стадию 3
            let precise = exact <= 4.0 * U * az;
            if t >= 1.0 || !precise {
                return None;
            }
            r.push(exact + U * az);
        }
        // п. 7
        let apart = |i: usize, j: usize| (next[i] - next[j]).abs() > r[i] + r[j];
        if !(0..n).all(|i| (0..i).all(|j| apart(i, j))) {
            return None;
        }
        Some(Nodes {
            z: next.into_iter().map(Into::into).collect(),
            r,
            isolated: true,
            failed: false,
            coincident: false,
            #[cfg(test)]
            passes: [0; 2],
        })
    }

    /// Стадия 3: итерация в double-double, уточнение, радиусы. М-C-016.
    pub(super) fn stage3(
        &self,
        start: &[Complex],
        limit: usize,
        cancel: &dyn Cancel,
    ) -> Result<Nodes> {
        let n = start.len();
        let nf = n as f64;
        let mut z: Vec<ComplexDd> = start.iter().map(|&w| w.into()).collect();
        let mut active: Vec<usize> = (0..n).collect();
        let tiny = ldexp(1.0, -100);
        let mut passes = 0;
        while passes < limit && !active.is_empty() {
            poll(cancel)?;
            passes += 1;
            active.retain(|&i| {
                let zi = z[i];
                let v = horner(&self.a, zi, zi.abs());
                if v.p.abs() <= 4.0 * nf * U_DD * v.b {
                    return false;
                }
                let sum = z.iter().enumerate().try_fold(ComplexDd::ZERO, |s, (j, &zj)| {
                    if j == i {
                        return Some(s);
                    }
                    let d = zi - zj;
                    (d != ComplexDd::ZERO).then(|| s + inverse_dd(d))
                });
                let step = sum.and_then(|s| {
                    let newton = v.newton(zi, Dd::from(nf));
                    let den = ComplexDd::ONE - newton * s;
                    let step = if den.abs() <= 1e-30 { newton } else { newton / den };
                    (newton.is_finite() && (zi - step).is_finite()).then_some(step)
                });
                let Some(step) = step else {
                    z[i] = zi + shift(zi.to_f64(), ldexp(1.0, -30)).into();
                    return true;
                };
                z[i] = zi - step;
                step.abs() > tiny * z[i].abs()
            });
        }
        let failed = active.iter().any(|&i| {
            let (p, b) = value(&self.a, z[i], z[i].abs());
            p.abs() > 64.0 * nf * U_DD * b
        });
        poll(cancel)?;
        self.polish(&mut z);
        poll(cancel)?;
        let (r, limited, coincident) = self.radii(&z);
        Ok(Nodes {
            z,
            r,
            isolated: false,
            failed: failed || limited,
            coincident,
            #[cfg(test)]
            passes: [0, passes],
        })
    }

    /// До трёх шагов Ньютона у каждого узла. М-C-016, п. 4.
    pub(super) fn polish(&self, z: &mut [ComplexDd]) {
        let n = z.len();
        for i in 0..n {
            let mut v = horner(&self.a, z[i], z[i].abs());
            for _ in 0..3 {
                let step = v.newton(z[i], Dd::from(n as f64));
                let gap = (0..n)
                    .filter(|&j| j != i)
                    .map(|j| (z[i] - z[j]).abs())
                    .fold(f64::INFINITY, f64::min);
                let next = z[i] - step;
                if !(step.abs() < 0.5 * gap && next.is_finite()) {
                    break;
                }
                let w = horner(&self.a, next, next.abs());
                if w.p.abs() / w.b >= v.p.abs() / v.b {
                    break;
                }
                z[i] = next;
                v = w;
            }
        }
    }

    /// Радиусы М-C-017 в точках `z`; затем — достигнут ли предел и есть ли
    /// точные совпадения узлов.
    pub(super) fn radii(&self, z: &[ComplexDd]) -> (Vec<f64>, bool, bool) {
        let n = z.len();
        let ln_front = ln(n as f64) - ln(self.lead());
        let (mut limited, mut coincident) = (false, false);
        let r = z.iter().enumerate().map(|(i, &zi)| {
            let az = zi.abs();
            let (p, b) = value(&self.a, zi, az);
            let gaps = z.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, w)| (zi - *w).abs());
            let Some(product) = ln_product(gaps) else {
                coincident = true;
                return LIMIT;
            };
            let front = ln_front + ln(p.abs() + self.error_bound(b, az));
            let r = exp_limited(front + ln_scale(n, az) - product) + U * az;
            limited |= r >= LIMIT;
            r.min(LIMIT)
        });
        (r.collect(), limited, coincident)
    }

    /// Общая оценка по границе Коши: |c| + 1 + max|aₖ/a₀|. М-C-017, М-C-052.
    pub(super) fn cauchy(&self, c: f64) -> f64 {
        let ratio = self.c.iter().skip(1).fold(0.0_f64, |s, x| s.max(x.abs() / self.lead()));
        (c + 1.0 + ratio).min(LIMIT)
    }

    /// Стадии 1–3. М-C-001, п. 4.
    pub(super) fn solve(&self, limits: Limits, cancel: &dyn Cancel) -> Result<Nodes> {
        let mut z = self.initial();
        let used = self.stage1(&mut z, limits.single.min(limits.total), cancel)?;
        let nodes = match self.stage2(&z) {
            Some(nodes) => nodes,
            None => self.stage3(&z, limits.total - used, cancel)?,
        };
        #[cfg(test)]
        let nodes = Nodes { passes: [used, nodes.passes[1]], ..nodes };
        Ok(nodes)
    }
}

/// Опрос отмены внутри долгого счёта.
fn poll(cancel: &dyn Cancel) -> Result<()> {
    if cancel.is_cancelled() { Err(Error::Cancelled) } else { Ok(()) }
}

/// N/(1 − N·S); `None` — N не конечна (a'(z) = 0). М-C-013.
fn aberth_step(newton: Complex, sum: Complex) -> Option<Complex> {
    if !newton.is_finite() {
        return None;
    }
    let den = Complex::ONE - newton * sum;
    Some(if den.abs() <= 1e-30 { newton } else { newton / den })
}

/// Сдвиг δ(|z| + 1)(1 + 0,7j) при совпадении узлов или нулевой производной.
/// М-C-013.
fn shift(z: Complex, delta: f64) -> Complex {
    let s = delta * (z.abs() + 1.0);
    Cx::new(s, 0.7 * s)
}
