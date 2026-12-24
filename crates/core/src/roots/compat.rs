//! Совместимость 1.1: метод Бэрстоу–Ньютона с защитами (М-C-050…052).
//!
//! Повторяется метод — 12 цифр, 100 итераций, те же решения у порогов, — а не
//! его сбои: ложный множитель, деление на ноль и нечисловой корень (Р-1).
//! Метод может молча ошибиться, поэтому каждый корень получает круг.

use super::aberth::Work;
use super::cluster::{Circle, components, sensitivity};
use super::disk::Disk;
use super::eval::{LIMIT, exp_limited, ln_product, ln_scale, sqrt, value};
use super::removed::Removed;
use super::{Prepared, Roots, prepare};
use crate::U;
use crate::cancel::Cancel;
use crate::complex::ComplexDd;
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::math::{exp, ln};
use crate::poly::Bounded;

/// Верных цифр: K = 12.
const DIGITS: i32 = 12;
/// Итераций на одно начальное приближение: `MaxIt` = 100.
const MAX_ITERATIONS: usize = 100;

/// Корни методом 1.1. М-C-050…052.
///
/// Значения — как у метода, без приведения к парам; порядок — М-C-021.
///
/// # Errors
/// Как у [`super::find`].
pub fn find(p: &Bounded, cancel: &dyn Cancel) -> Result<Roots> {
    let Some(Prepared { reduced, gamma, lead }) = prepare(p)? else {
        return Ok(Roots::zero_polynomial());
    };
    let (a, m) = (reduced.poly().coeffs(), reduced.majorant());
    if a.len() == 1 {
        return Ok(Roots::assemble(Vec::new(), false));
    }
    let work = Work::new(a, m, gamma)?;
    let mut solver = Bairstow::new(a);
    solver.run(cancel)?;
    let (mut circles, mut failed) = estimate(&work, &solver.z);
    failed |= Removed::new(p, gamma, lead, 0).apply(&mut circles, None);
    cover(&mut circles);
    Ok(Roots::assemble(circles, failed || solver.failed))
}

/// Порог R = 10^`digits` и ε = 1/R. М-C-050.
#[derive(Clone, Copy)]
struct Threshold {
    digits: i32,
    r: Dd,
    eps: Dd,
}

impl Threshold {
    fn new(digits: i32) -> Self {
        let r = Dd::from(crate::math::pow10i(digits));
        Self { digits, r, eps: Dd::ONE / r }
    }
}

/// Состояние метода. Массивы — по убыванию степеней, лишний хвост отброшен.
pub(super) struct Bairstow {
    a: Vec<Dd>,
    /// Массив обращён (rev = −1).
    reversed: bool,
    pub(super) z: Vec<ComplexDd>,
    pub(super) failed: bool,
    /// Проверка bₙ₋₁ пропускается, как в 1.1: левый столбец таблицы М-C-051.
    #[cfg(test)]
    pub(super) original: bool,
    #[cfg(test)]
    pub(super) iterations: usize,
}

/// Чем закончилась серия итераций.
enum Outcome {
    /// Вещественный корень x и частное dᵢ.
    Real(Vec<Dd>),
    /// Квадратичный множитель и частное bᵢ.
    Quadratic(Vec<Dd>),
    /// `MaxIt` итераций без сходимости.
    Stalled,
}

/// Элемент массива с номером k ≥ −2: до нуля — нули.
fn at(v: &[Dd], k: isize) -> Dd {
    usize::try_from(k).ok().and_then(|k| v.get(k)).copied().unwrap_or(Dd::ZERO)
}

impl Bairstow {
    pub(super) fn new(a: &[Dd]) -> Self {
        Self {
            a: a.to_vec(),
            reversed: false,
            z: Vec::with_capacity(a.len()),
            failed: false,
            #[cfg(test)]
            original: false,
            #[cfg(test)]
            iterations: 0,
        }
    }

    fn degree(&self) -> usize {
        self.a.len() - 1
    }

    /// Запись корня. Нечисловой заменяется нулём (М-C-051, п. 5).
    fn push(&mut self, re: Dd, im: Dd) {
        let z = ComplexDd::new(re, im);
        if z.is_finite() {
            self.z.push(z);
        } else {
            self.failed = true;
            self.z.push(ComplexDd::ZERO);
        }
    }

    /// −a₁/a₀: корень линейного остатка.
    fn linear(&self) -> Dd {
        -self.a[1] / self.a[0]
    }

    /// Шаги Б0…Б7. М-C-050.
    pub(super) fn run(&mut self, cancel: &dyn Cancel) -> Result<()> {
        // Б0: порог абсолютный, это метод 1.1
        let eps = Threshold::new(DIGITS).eps;
        while self.degree() > 0 && at(&self.a, self.degree() as isize).abs() < eps {
            self.push(Dd::ZERO, Dd::ZERO);
            self.a.pop();
        }
        // Б1
        while self.degree() > 0 {
            if self.degree() == 1 {
                self.real_root(self.linear());
                self.a.pop();
            } else {
                self.factor(cancel)?;
            }
        }
        Ok(())
    }

    /// Б2: масштаб; ответ — нужно ли обращение Б3.
    fn scale(&mut self, eps: Dd) -> bool {
        let n = self.degree();
        let logs = self.a.iter().map(|x| x.abs()).filter(|x| *x > eps).map(|x| ln(x.to_f64()));
        let s = Dd::from(exp(logs.sum::<f64>() / (n as f64 + 1.0)));
        for x in &mut self.a {
            *x = *x / s;
        }
        (self.a[n - 1] * self.a[0]).abs() > (self.a[n] * self.a[1]).abs()
    }

    /// Б3.
    fn reverse(&mut self) {
        self.reversed = !self.reversed;
        self.a.reverse();
    }

    /// Б1…Б7 для одного квадратичного множителя; вещественные корни, найденные
    /// по пути, снимаются без сброса состояния.
    fn factor(&mut self, cancel: &dyn Cancel) -> Result<()> {
        let mut limit = Threshold::new(DIGITS);
        // pp, qq и p′, q′
        let (mut older, mut previous) = ((Dd::ZERO, Dd::ZERO), (Dd::ZERO, Dd::ZERO));
        let mut alternate = false;
        let mut x = Dd::ZERO;
        if self.scale(limit.eps) {
            self.reverse();
        }
        loop {
            // Б4
            let (mut p, mut q) = older;
            if q.abs() <= limit.eps {
                (p, q) = self.guess(limit.eps);
                if self.degree() == 2 {
                    self.quadratic(p, q, vec![Dd::ONE]);
                    return Ok(());
                }
                x = Dd::ZERO;
            }
            // Б5, Б6
            loop {
                match self.iterate(&mut p, &mut q, &mut x, limit, cancel)? {
                    Outcome::Quadratic(rest) => {
                        self.quadratic(p, q, rest);
                        return Ok(());
                    }
                    Outcome::Stalled => break,
                    Outcome::Real(rest) => {
                        x = self.real_root(x);
                        self.a = rest;
                        if self.degree() == 0 {
                            return Ok(());
                        }
                        // М-C-051, п. 2: формула вместо итераций
                        if self.degree() == 1 {
                            self.real_root(self.linear());
                            self.a.pop();
                            return Ok(());
                        }
                    }
                }
            }
            // Б5, шаг 7
            older = previous;
            previous = (p, q);
            if alternate {
                limit = Threshold::new(limit.digits - 1);
            }
            alternate = !alternate;
            if limit.digits < 0 {
                // М-C-051, п. 4: принимается текущий множитель
                self.failed = true;
                let mut rest = Vec::new();
                self.divide(p, q, &mut rest);
                rest.truncate(self.degree() - 1);
                self.quadratic(p, q, rest);
                return Ok(());
            }
            self.reverse();
        }
    }

    /// Б4: начальный множитель x² + px + q.
    fn guess(&self, eps: Dd) -> (Dd, Dd) {
        let n = self.degree() as isize;
        let a = |k: isize| at(&self.a, k);
        if a(n - 2).abs() < eps {
            return (Dd::from(-2.0), Dd::ONE);
        }
        let q = a(n) / a(n - 2);
        let p = (a(n - 1) - q * a(n - 3)) / a(n - 2);
        (if n > 2 && p.abs() < eps { eps } else { p }, q)
    }

    /// bᵢ = aᵢ − p·bᵢ₋₁ − q·bᵢ₋₂.
    fn divide(&self, p: Dd, q: Dd, b: &mut Vec<Dd>) {
        b.clear();
        for (i, &a) in self.a.iter().enumerate() {
            let i = i as isize;
            b.push(a - p * at(b, i - 1) - q * at(b, i - 2));
        }
    }

    /// Б5: до `MaxIt` итераций.
    fn iterate(
        &mut self,
        p: &mut Dd,
        q: &mut Dd,
        x: &mut Dd,
        limit: Threshold,
        cancel: &dyn Cancel,
    ) -> Result<Outcome> {
        let Threshold { r, eps, .. } = limit;
        let n = self.degree();
        let k = n as isize;
        let (mut b, mut c, mut d) = (Vec::new(), Vec::new(), Vec::new());
        let small = |v: Dd| v.abs() < eps;
        for _ in 0..MAX_ITERATIONS {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            #[cfg(test)]
            {
                self.iterations += 1;
            }
            // 1
            self.divide(*p, *q, &mut b);
            c.clear();
            for i in 0..=n as isize {
                c.push(at(&b, i) - *p * at(&c, i - 1) - *q * at(&c, i - 2));
            }
            // 2: при |a_{N−1}| < ε версия 1.1 проверку пропускает (М-C-051, п. 1)
            let (last, tail) = (self.a[n - 1], b[n - 1]);
            #[cfg(test)]
            let skipped = self.original;
            #[cfg(not(test))]
            let skipped = false;
            let passed = if small(last) {
                skipped || small(tail)
            } else if small(tail) {
                true
            } else if (last / tail).abs() >= r {
                b[n] = self.a[n] - *q * at(&b, k - 2);
                true
            } else {
                false
            };
            // 3
            if passed && (small(b[n]) || (self.a[n] / b[n]).abs() > r) {
                b.truncate(n - 1);
                return Ok(Outcome::Quadratic(b));
            }
            // 4
            d.clear();
            let mut e_prev = Dd::ZERO;
            for (i, &a) in self.a.iter().enumerate() {
                let v = *x * at(&d, i as isize - 1) + a;
                d.push(v);
                if i < n {
                    e_prev = *x * e_prev + v;
                }
            }
            if small(d[n]) || (self.a[n] / d[n]).abs() > r {
                d.truncate(n);
                return Ok(Outcome::Real(d));
            }
            // 5: поправка Бэрстоу
            let (c2, c3) = (at(&c, k - 2), at(&c, k - 3));
            let c1 = -*p * c2 - *q * c3;
            let t = c2 * c2 - c1 * c3;
            if small(t) {
                *p = *p - Dd::from(2.0);
                let next = *q + 1.0;
                *q = if q.abs() < Dd::from(1000.0) { next * *q } else { *q / next };
            } else {
                (*p, *q) =
                    ((b[n - 1] * c2 - b[n] * c3) / t + *p, (b[n] * c2 - b[n - 1] * c1) / t + *q);
            }
            // 6
            *x = if small(e_prev) { *x + -1.0 } else { *x - d[n] / e_prev };
        }
        Ok(Outcome::Stalled)
    }

    /// Б6: запись вещественного корня; возвращает x после обращения.
    fn real_root(&mut self, x: Dd) -> Dd {
        let x = if !self.reversed {
            x
        } else if x.is_zero() {
            // М-C-051, п. 3
            self.failed = true;
            x
        } else {
            Dd::ONE / x
        };
        self.push(x, Dd::ZERO);
        x
    }

    /// Б7: два корня множителя x² + px + q; `rest` — частное.
    fn quadratic(&mut self, p: Dd, q: Dd, rest: Vec<Dd>) {
        let (p, q) = if !self.reversed {
            (p, q)
        } else if q.is_zero() {
            // М-C-051, п. 3: p и q не меняются
            self.failed = true;
            (p, q)
        } else {
            (p / q, Dd::ONE / q)
        };
        let half = p * 0.5;
        let g = q - half * half;
        let t = sqrt(g.abs());
        if g > Dd::ZERO {
            self.push(-half, t);
            self.push(-half, -t);
        } else {
            let first = if p < Dd::ZERO { t - half } else { -half - t };
            self.push(first, Dd::ZERO);
            if first.is_zero() {
                // двойной нуль законен, если q = 0; иначе второй корень неизвестен
                self.failed = true;
                self.push(Dd::ZERO, Dd::ZERO);
            } else {
                self.push(q / first, Dd::ZERO);
            }
        }
        self.a = rest;
    }
}

/// Круг каждой записи расширяется на всю компоненту пересекающихся кругов.
/// М-C-052, п. 1.
///
/// Компонента из k кругов содержит ровно k корней, но отдельный круг в ней
/// бывает пуст: тогда ни «корень в круге», ни сторона оси для него не верны.
fn cover(circles: &mut [Circle]) {
    let old = circles.to_vec();
    let gap = |i: usize, j: usize| (old[i].z - old[j].z).abs();
    let label = components(old.len(), |i, j| gap(i, j) <= old[i].r + old[j].r);
    for (i, c) in circles.iter_mut().enumerate() {
        let members = (0..old.len()).filter(|&j| label[j] == label[i] && !old[j].same_group(c));
        let r = members.fold(c.r, |r, j| r.max(gap(i, j) + old[j].r)).min(LIMIT);
        // у записей одной группы круг общий: расширять нечего
        if r > c.r {
            (c.r, c.center_error) = (r, r);
        }
    }
}

/// Оценки r и s для готовых значений, по одной на запись. М-C-052, п. 1.
fn estimate(work: &Work, z: &[ComplexDd]) -> (Vec<Circle>, bool) {
    let (r, limited, coincident) = work.radii(z);
    if coincident {
        return grouped(work, z);
    }
    let gaps = |i: usize| z.iter().enumerate().filter(move |(j, _)| *j != i);
    let circle = |(i, (&c, r)): (usize, (&ComplexDd, f64))| {
        let s = sensitivity(work, c, 1, gaps(i).map(|(_, w)| (c - *w).abs()));
        Circle::simple(c.to_f64(), r, s)
    };
    (z.iter().zip(r).enumerate().map(circle).collect(), limited)
}

/// Оценки при точных совпадениях: группа — равные значения, круг проверяется
/// теоремой Руше. М-C-052, п. 1.
pub(super) fn grouped(work: &Work, z: &[ComplexDd]) -> (Vec<Circle>, bool) {
    let n = z.len();
    let label = components(n, |i, j| z[i] == z[j]);
    let count = |i: usize| label.iter().filter(|x| **x == label[i]).count();
    let label = &label;
    let gaps =
        |i: usize| (0..n).filter(move |&j| label[j] != label[i]).map(move |j| (z[i] - z[j]).abs());
    let structural = |i: usize| {
        let tail = n + 1 - count(i);
        z[i] == ComplexDd::ZERO
            && work.a[tail..].iter().all(|x| x.is_zero())
            && work.m[tail..].iter().all(|x| *x == 0.0)
    };
    let circle = |(i, &c): (usize, &ComplexDd)| {
        let mu = count(i);
        let ac = c.abs();
        let (r, s) = if structural(i) {
            (0.0, 0.0)
        } else {
            let (p, b) = value(&work.a, c, ac);
            let front = ln(n as f64) + ln(p.abs() + work.error_bound(b, ac)) + ln_scale(n, ac)
                - ln(work.lead());
            let r = ln_product(gaps(i)).map_or(LIMIT, |g| exp_limited((front - g) / mu as f64));
            ((r + U * ac).min(LIMIT), sensitivity(work, c, mu, gaps(i)))
        };
        let repeated = (mu > 1).then_some(label[i]);
        Circle { multiplicity: mu, repeated, ..Circle::simple(c.to_f64(), r, s) }
    };
    let mut circles: Vec<Circle> = z.iter().enumerate().map(circle).collect();
    let apart = (0..n).all(|i| {
        (0..i).all(|j| label[i] == label[j] || (z[i] - z[j]).abs() > circles[i].r + circles[j].r)
    });
    let proven = apart
        && (0..n).filter(|&i| label[i] == i && !structural(i)).all(|i| {
            let r = circles[i].r;
            r < LIMIT && Disk::new(work.input(), z[i], r).holds(count(i), r)
        });
    if !proven {
        for c in &mut circles {
            c.r = work.cauchy(c.z.abs());
            c.center_error = c.r;
        }
    }
    (circles, !proven)
}

/// Точно совпавшие узлы основного режима: s — по группам совпадений, r — общая
/// оценка по границе Коши. М-C-017, М-C-052.
pub(super) fn coincident(work: &Work, z: &[ComplexDd]) -> Vec<Circle> {
    let (circles, _) = grouped(work, z);
    let bounded = circles
        .into_iter()
        .map(|c| Circle { rejected: true, ..Circle::simple(c.z, work.cauchy(c.z.abs()), c.s) });
    bounded.collect()
}
