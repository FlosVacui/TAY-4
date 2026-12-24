//! Коэффициенты, снятые как неотличимые от нуля (М-B-060, М-C-002): как они
//! сдвигают остальные корни.
//!
//! Снятый коэффициент — не ноль, а малое число рядом с большой мажорантой. Его
//! вклад добавляется к радиусу и проверяется теоремой Руше по полному
//! многочлену, а мажоранта входит в чувствительность.

use super::cluster::Circle;
use super::disk::{Disk, Input};
use super::eval::{LIMIT, exp_limited, ln_product};
use crate::complex::ComplexDd;
use crate::math::ln;
use crate::poly::Bounded;

/// Полный многочлен и то, что от него осталось.
pub(super) struct Removed<'a> {
    full: Input<'a>,
    /// Снято старших коэффициентов.
    lead: usize,
    /// Снято младших: столько нулевых корней.
    zeros: usize,
}

impl<'a> Removed<'a> {
    pub(super) fn new(p: &'a Bounded, gamma: f64, lead: usize, zeros: usize) -> Self {
        Self { full: Input { a: p.poly().coeffs(), m: p.majorant(), gamma }, lead, zeros }
    }

    fn degree(&self) -> usize {
        self.full.a.len() - 1
    }

    fn is_removed(&self, k: usize) -> bool {
        k < self.lead || k > self.degree() - self.zeros
    }

    /// Σ vₖ|z|^(n − k − ν₀) по выбранным k; степени считаются в логарифмах.
    fn sum(&self, value: impl Fn(usize) -> f64, chosen: impl Fn(usize) -> bool, ln_z: f64) -> f64 {
        let low = (self.degree() - self.zeros) as f64;
        (0..self.full.a.len())
            .filter(|&k| chosen(k) && value(k) > 0.0)
            .map(|k| {
                let power = low - k as f64;
                let shift = if power == 0.0 { 0.0 } else { power * ln_z };
                exp_limited(ln(value(k)) + shift)
            })
            .sum()
    }

    /// Поправка радиусов, чувствительности и ошибок центра; ответ — признак
    /// неудачи. `circles` — корни оставшегося многочлена, без нулевых; `zero` —
    /// круг нулевых корней. Записи с одним значением — одна группа (М-C-052).
    pub(super) fn apply(&self, circles: &mut [Circle], zero: Option<&mut Circle>) -> bool {
        let size = |k: usize| self.full.a[k].hi().abs();
        let any = |v: &dyn Fn(usize) -> f64| {
            (0..self.full.a.len()).any(|k| self.is_removed(k) && v(k) > 0.0)
        };
        let majorant = |k: usize| self.full.m[k];
        if !any(&majorant) {
            return false;
        }
        for c in &mut *circles {
            let ln_z = ln(c.z.abs());
            let kept = self.sum(majorant, |k| !self.is_removed(k), ln_z);
            let all = kept + self.sum(majorant, |k| self.is_removed(k), ln_z);
            c.s = exp_limited(ln(c.s) + (ln(all) - ln(kept)) / c.multiplicity as f64);
        }
        if !any(&size) {
            return false;
        }
        let old: Vec<Circle> = circles.to_vec();
        let ln_lead = ln(size(self.lead));
        for (i, c) in circles.iter_mut().enumerate() {
            let delta = self.sum(size, |k| self.is_removed(k), ln(c.z.abs()));
            let others = old.iter().enumerate().filter(|(j, o)| *j != i && !o.same_group(&old[i]));
            // у записей с общим значением кратность стоит в каждой
            let gaps = others.flat_map(|(_, o)| {
                let copies = if o.repeated.is_some() { 1 } else { o.multiplicity };
                core::iter::repeat_n((c.z - o.z).abs(), copies)
            });
            let shift = ln_product(gaps)
                .map_or(LIMIT, |g| exp_limited((ln(delta) - ln_lead - g) / c.multiplicity as f64));
            c.r = (c.r + 2.0 * shift).min(LIMIT);
        }
        let mut failed = false;
        for c in &mut *circles {
            let disk = Disk::new(self.full, c.z.into(), c.r);
            if disk.holds(c.multiplicity, c.r) {
                c.center_error = if c.multiplicity > 1 && c.repeated.is_none() {
                    disk.center_error(c.multiplicity, c.r).min(c.r)
                } else {
                    c.r
                };
            } else {
                failed = true;
                c.center_error = c.r;
            }
        }
        let mut all: Vec<Circle> = circles.to_vec();
        if let Some(zero) = zero {
            // Радиус нуля — из порога ε₀M; снятые члены могут увести корни чуть
            // дальше, тогда круг растёт
            if (self.degree() - self.zeros + 1..=self.degree()).any(|k| size(k) > 0.0) {
                let disk = Disk::new(self.full, ComplexDd::ZERO, zero.r);
                let fit = [1.0, 2.0, 4.0, 8.0].map(|k| k * zero.r);
                match fit.into_iter().find(|&r| disk.holds(self.zeros, r)) {
                    Some(r) => zero.r = r,
                    None => failed = true,
                }
                zero.center_error = zero.r;
            }
            all.push(*zero);
        }
        let apart = |i: usize, j: usize| {
            let (a, b) = (&all[i], &all[j]);
            a.same_group(b) || (a.z - b.z).abs() > a.r + b.r
        };
        failed | !(0..all.len()).all(|i| (0..i).all(|j| apart(i, j)))
    }
}
