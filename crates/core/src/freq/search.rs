//! Поиск вещественных корней с доказательством полноты (М-E-009, М-E-010).
//!
//! Искомый остаток на участке раскладывается в ряд Тейлора с границей ошибки.
//! Если член порядка m больше суммы всех следующих, производная порядка m не
//! обращается в нуль: при m = 0 корней нет, при m = 1 функция монотонна, при
//! больших m корни производных делят участок на монотонные куски (теорема
//! Ролля). Иначе участок делится.

use super::model::{Channel, Local, Loose, Side};
use super::phase::{MAX_STEPS, Stride, around};
use super::series::{EXP_TAIL, Field, exp_series, narrow, shift, unit_phase};
use super::{Cause, Gap};
use crate::EPS_ZERO;
use crate::U_DD;
use crate::cancel::Cancel;
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::math::{exponent, ldexp};
use crate::poly::{Bounded, Poly, is_negligible};

/// Уравнение, корни которого ищутся.
#[derive(Clone, Copy, Debug)]
pub(super) enum Equation {
    /// |N|² − λ²|D|² = 0; λ² = m·2ᵏ.
    Level(Dd, i32),
    /// Im(N·D̄) = 0: пересечение оси Re.
    RealAxis,
    /// Re(N·D̄) = 0: пересечение оси Im.
    ImaginaryAxis,
    /// d|F|²/dω = 0, числитель n′d − nd′.
    Slope,
}

/// Событие: корень и знаки остатка слева и справа.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Event {
    pub(super) omega: f64,
    pub(super) left: i8,
    pub(super) right: i8,
}

/// Нуль числителя (`num`) или знаменателя (`den`) на оси: кратности.
#[derive(Clone, Copy, Debug)]
pub(super) struct AxisZero {
    pub(super) omega: Dd,
    pub(super) num: usize,
    pub(super) den: usize,
}

/// Вещественный ряд с границей ошибки коэффициентов.
struct Real<T> {
    g: Vec<T>,
    noise: Vec<f64>,
    /// Граница части, которая в ряд не вошла: с ней доказуемо только
    /// отсутствие корней.
    loose: Loose,
}

/// Столько первых коэффициентов произведения считается в double-double;
/// остальные нужны только как оценка сверху.
const PRECISE: usize = 5;
/// Наибольший порядок производной, по которой делится участок.
const MAX_RANK: usize = 8;

/// Σ a_i·b̄_{k−i}: вещественная или мнимая часть.
fn correlate<T: Field>(a: &Local<T>, b: &Local<T>, imaginary: bool) -> Real<T> {
    let n = a.z.c.len() + b.z.c.len() - 1;
    let (mut g, mut noise) = (vec![T::ZERO; n], vec![0.0; n]);
    let mut rough = vec![0.0; n];
    let sizes: Vec<f64> = (0..b.z.c.len()).map(|k| b.z.abs(k)).collect();
    for (i, x) in a.z.c.iter().enumerate() {
        let (xf, size) = (x.to_f64(), a.z.abs(i));
        for (j, y) in b.z.c.iter().enumerate() {
            let k = i + j;
            let bound = size * sizes[j];
            noise[k] += size * b.noise[j] + a.noise[i] * (sizes[j] + b.noise[j]);
            if k < PRECISE {
                let v =
                    if imaginary { x.im * y.re - x.re * y.im } else { x.re * y.re + x.im * y.im };
                g[k] = g[k] + v;
                noise[k] += 16.0 * T::UNIT * bound;
            } else {
                let y = y.to_f64();
                rough[k] += if imaginary {
                    xf.im * y.re - xf.re * y.im
                } else {
                    xf.re * y.re + xf.im * y.im
                };
                noise[k] += f64::EPSILON * 4.0 * bound;
            }
        }
    }
    for k in PRECISE..n {
        // сумма до n слагаемых в f64
        g[k] = T::from_dd(rough[k].into());
        noise[k] *= 1.0 + n as f64 / 4.0;
    }
    let (ba, bb) = (a.bound(), b.bound());
    let loose = if a.loose.value == 0.0 && b.loose.value == 0.0 {
        Loose::default()
    } else {
        ba.product(b.loose).sum(a.loose.product(bb)).sum(a.loose.product(b.loose))
    };
    Real { g, noise, loose }
}

fn combine<T: Field>(a: Real<T>, b: &Real<T>, down: i32, factor: T) -> Real<T> {
    let n = a.g.len().max(b.g.len());
    let k = shift(1.0, down);
    let get = |r: &Real<T>, i: usize| {
        (r.g.get(i).copied().unwrap_or(T::ZERO), r.noise.get(i).copied().unwrap_or(0.0))
    };
    let (g, noise) = (0..n)
        .map(|i| {
            let ((x, nx), (y, ny)) = (get(&a, i), get(b, i));
            let y = (y * factor).times(k);
            let ny = ny * factor.approx().abs() * k
                + 8.0 * T::UNIT * (x.approx().abs() + y.approx().abs());
            (x - y, nx + ny)
        })
        .unzip();
    let loose = a.loose.sum(b.loose.scaled(factor.approx().abs() * k));
    Real { g, noise, loose }
}

/// n′d − nd′ по рядам n и d.
fn slope<T: Field>(n: &Real<T>, d: &Real<T>) -> Real<T> {
    let len = (n.g.len() + d.g.len()).saturating_sub(2).max(1);
    let (mut g, mut noise) = (vec![T::ZERO; len], vec![0.0; len]);
    let mut add = |a: &Real<T>, b: &Real<T>, sign: f64| {
        for i in 1..a.g.len() {
            let w = sign * i as f64;
            let (x, nx) = (a.g[i].times(w), a.noise[i] * i as f64);
            let size = x.approx().abs();
            for (j, y) in b.g.iter().enumerate() {
                let k = i - 1 + j;
                let ys = y.approx().abs();
                let u = if k < PRECISE { T::UNIT * 16.0 } else { f64::EPSILON * 4.0 };
                g[k] = if k < PRECISE {
                    g[k] + x * *y
                } else {
                    T::from_dd((g[k].approx() + x.approx() * y.approx()).into())
                };
                noise[k] += size * b.noise[j] + nx * (ys + b.noise[j]) + u * size * ys;
            }
        }
    };
    add(n, d, 1.0);
    add(d, n, -1.0);
    let bound = |r: &Real<T>| {
        r.g.iter().zip(&r.noise).enumerate().fold(Loose::default(), |b, (k, (g, noise))| {
            let size = g.approx().abs() + noise;
            b.sum(Loose { value: size, slope: k as f64 * size })
        })
    };
    let mut loose = Loose::default();
    if n.loose.value + d.loose.value > 0.0 {
        let (bn, bd, ln, ld) = (bound(n), bound(d), n.loose, d.loose);
        loose.value = ln.slope * bd.value
            + (bn.slope + ln.slope) * ld.value
            + ln.value * bd.slope
            + (bn.value + ln.value) * ld.slope;
    }
    Real { g, noise, loose }
}

fn binomial(n: usize, k: usize) -> f64 {
    (0..k).fold(1.0, |r, i| r * (n - i) as f64 / (i + 1) as f64)
}

impl<T: Field> Real<T> {
    /// Σ_{k>m} C(k, m)·|g_k|·ρ^(k−m) к |g_m| без шума: меньше единицы —
    /// производная порядка m не обращается в нуль.
    fn balance(&self, m: usize, rho: f64) -> f64 {
        let Some(top) = self.g.get(m) else { return f64::INFINITY };
        if m > 0 && self.loose.value > 0.0 {
            return f64::INFINITY;
        }
        let rest = (m + 1..self.g.len()).rev().fold(0.0, |s, k| {
            // C(k, m) накапливается отношением C(k, m)/C(k−1, m) = k/(k−m)
            (s + self.g[k].approx().abs() + self.noise[k]) * rho * k as f64 / (k - m) as f64
        });
        let sure = top.approx().abs() - self.noise[m];
        if sure > 0.0 { (rest + self.loose.value) / sure } else { f64::INFINITY }
    }

    /// Порядок первой производной без нулей и запас: меньше единицы — найдена.
    fn rank(&self, rho: f64) -> (usize, f64) {
        let mut best = f64::INFINITY;
        for m in 0..=MAX_RANK {
            let q = self.balance(m, rho);
            if q < 1.0 {
                return (m, q);
            }
            best = best.min(q);
        }
        (MAX_RANK + 1, best)
    }

    /// g^(m)(h)/m!; ноль — если меньше ошибки.
    fn derivative(&self, m: usize, h: f64) -> f64 {
        let (mut v, mut noise) = (T::ZERO, 0.0);
        for k in (m..self.g.len()).rev() {
            let c = binomial(k, m);
            v = v.times(h) + self.g[k].times(c);
            noise = noise * h.abs() + self.noise[k] * c;
        }
        let v = v.approx();
        if v.abs() <= noise { 0.0 } else { v }
    }
}

/// Корень непрерывной `f` на [a; b] с разными знаками на концах: ложное
/// положение; если участок не сузился вдвое, следующий шаг — середина.
/// Останов — соседние числа f64 или точный нуль. М-E-010.
fn solve(f: &mut dyn FnMut(f64) -> f64, a: f64, b: f64, fa: f64, fb: f64) -> f64 {
    let (mut a, mut b, mut fa, mut fb) = (a, b, fa, fb);
    let mut halve = false;
    for _ in 0..300 {
        let width = b - a;
        let middle = a + width * 0.5;
        if !(middle > a && middle < b) {
            break;
        }
        let mut x = middle;
        if !halve {
            let step = width * (fa / (fa - fb));
            // шаг от ближнего конца удваивается: корень попадает в узкую скобку
            x = if step < width * 0.125 {
                a + 2.0 * step
            } else if width - step < width * 0.125 {
                b - 2.0 * (width - step)
            } else {
                a + step
            };
            // корень в последнем разряде у конца
            if x <= a {
                x = a.next_up();
            } else if x >= b {
                x = b.next_down();
            }
            if !(x > a && x < b) {
                x = middle;
            }
        }
        let fx = f(x);
        if fx == 0.0 {
            return x;
        }
        if (fx > 0.0) == (fa > 0.0) {
            (a, fa) = (x, fx);
        } else {
            (b, fb) = (x, fx);
        }
        halve = b - a > width * 0.5;
    }
    if fa.abs() <= fb.abs() { a } else { b }
}

fn sign(x: f64) -> i8 {
    if x > 0.0 {
        1
    } else if x < 0.0 {
        -1
    } else {
        0
    }
}

/// Точки деления участка: корни производных порядка m − 1 … 1. `None` — знак
/// производной на краю не виден за шумом: корень у края был бы потерян.
fn stationary(g: &Real<Dd>, m: usize, rho: f64) -> Option<Vec<f64>> {
    let mut points: Vec<f64> = Vec::new();
    for j in (1..m).rev() {
        let mut nodes = vec![-rho];
        nodes.append(&mut points);
        nodes.push(rho);
        let values: Vec<f64> = nodes.iter().map(|&h| g.derivative(j, h)).collect();
        if values[0] == 0.0 || values[nodes.len() - 1] == 0.0 {
            return None;
        }
        for i in 0..nodes.len() {
            if values[i] == 0.0 && i > 0 && i + 1 < nodes.len() {
                points.push(nodes[i]);
            }
            if i + 1 < nodes.len() && values[i] * values[i + 1] < 0.0 {
                let mut f = |h: f64| g.derivative(j, h);
                points.push(solve(&mut f, nodes[i], nodes[i + 1], values[i], values[i + 1]));
            }
        }
    }
    Some(points)
}

/// Что известно об участке.
enum Verdict {
    /// События и запас: чем он меньше единицы, тем длиннее следующий участок.
    Events(Vec<Event>, f64),
    /// Доказать ничего нельзя или корень попал на край: нужен другой участок.
    Split(f64),
}

/// Поиск корней одного уравнения.
pub(super) struct Search<'a> {
    ch: &'a Channel,
    eq: Equation,
    zeros: &'a [AxisZero],
    cancel: &'a dyn Cancel,
}

/// Проверка участка до поиска: `true` — нужных событий на нём нет.
pub(super) type Skip<'s> = &'s dyn Fn(f64, f64) -> bool;

impl<'a> Search<'a> {
    pub(super) fn new(
        ch: &'a Channel,
        eq: Equation,
        zeros: &'a [AxisZero],
        cancel: &'a dyn Cancel,
    ) -> Self {
        Self { ch, eq, zeros, cancel }
    }

    fn is_axis(&self) -> bool {
        matches!(self.eq, Equation::RealAxis | Equation::ImaginaryAxis)
    }

    /// Наибольший порядок шага, при котором задержки уравнения поворачивают
    /// не больше чем на радиан.
    fn turn_limit(&self) -> f64 {
        let rel = self.ch.num.max_rel().max(self.ch.den.max_rel());
        match self.eq {
            Equation::RealAxis | Equation::ImaginaryAxis => rel.max(self.ch.tau.to_f64().abs()),
            _ => rel,
        }
    }

    /// Остаток по рядам сторон с общим центром c и шагом 2ˢ; без шага нужно
    /// только значение в центре.
    fn residual<T: Field>(&self, mut n: Local<T>, d: &Local<T>, c: Dd, s: Option<i32>) -> Real<T> {
        let tau = self.ch.tau;
        match self.eq {
            Equation::Level(m, k) => {
                let (a, b) = (correlate(&n, &n, false), correlate(d, d, false));
                let e = (2 * (d.z.e - n.z.e)).saturating_add(k);
                if e <= 0 {
                    combine(a, &b, e, T::from_dd(m))
                } else {
                    // масштаб — по большей стороне; знак тот же
                    let k = shift(1.0, -e);
                    let scaled = Real {
                        g: a.g.iter().map(|x| x.times(k)).collect(),
                        noise: a.noise.iter().map(|x| x * k).collect(),
                        loose: a.loose.scaled(k),
                    };
                    combine(scaled, &b, 0, T::from_dd(m))
                }
            }
            Equation::RealAxis | Equation::ImaginaryAxis => {
                if !tau.is_zero() {
                    let turn = unit_phase(tau * c);
                    let extra = 8.0 * T::UNIT + 4.0 * U_DD * (1.0 + (tau * c).to_f64().abs());
                    let z = n.z.clone().scale(narrow(turn));
                    let z = match s {
                        // длина ряда не подсказка: у усиления он и так из
                        // одного члена
                        Some(s) => z.mul(&exp_series(tau.ldexp(s), usize::MAX), usize::MAX),
                        None => z,
                    };
                    let tail = EXP_TAIL * z.m.iter().sum::<f64>();
                    let base = n.noise.iter().sum::<f64>();
                    n.noise = z.m.iter().map(|m| base + tail + extra * m).collect();
                    n.z = z;
                }
                correlate(&n, d, matches!(self.eq, Equation::RealAxis))
            }
            Equation::Slope => slope(&correlate(&n, &n, false), &correlate(d, d, false)),
        }
    }

    /// Остаток в одной точке, делённый на положительный масштаб. Ноль — если
    /// он меньше ошибки счёта.
    pub(super) fn value(&self, omega: Dd) -> f64 {
        let x = omega.to_f64();
        let s = exponent(x).unwrap_or(0).min(-exponent(self.turn_limit()).unwrap_or(-2000) - 1);
        let len = if matches!(self.eq, Equation::Slope) { 2 } else { 1 };
        let side = |z: &Side| if len == 1 { z.value(omega) } else { z.local::<Dd>(omega, s, len) };
        let (n, d) = (side(&self.ch.num), side(&self.ch.den));
        // масштаб не зависит от порядков: иначе ложное положение ошибётся
        let (an, ad) = (n.z.abs(0), d.z.abs(0));
        let gap = 2 * (d.z.e - n.z.e);
        let scale = match self.eq {
            Equation::Level(m, k) => {
                let e = gap.saturating_add(k);
                let m = m.to_f64();
                if e <= 0 {
                    an * an + shift(ad * ad * m, e)
                } else {
                    shift(an * an, -e) + ad * ad * m
                }
            }
            Equation::Slope => {
                let grow = (n.z.abs(1) / an).max(d.z.abs(1) / ad);
                an * an * ad * ad * if grow > 0.0 && grow.is_finite() { grow } else { 1.0 }
            }
            _ => an * ad,
        };
        let r = self.residual(n, &d, omega, (len > 1).then_some(s));
        let v = r.g[0].to_f64();
        if v.abs() <= r.noise[0] || scale == 0.0 { 0.0 } else { v / scale }
    }

    /// Разбор участка с центром c и радиусом r. `zero` — нуль стороны в центре:
    /// тогда остаток делится на вещественный множитель (ω − ω₀)^k.
    fn analyse(&self, c: Dd, r: f64, zero: Option<&AxisZero>) -> Verdict {
        let Some(e) = exponent(r) else { return Verdict::Split(2.0) };
        let s = e + 1;
        // поворот вынесенной задержки входит в сам остаток
        if self.is_axis() && self.ch.tau.to_f64().abs() * ldexp(1.0, s) > 1.0 {
            return Verdict::Split(2.0);
        }
        // Быстрая проверка в f64. Её отказ окончателен, если шум мал: тогда
        // double-double дал бы тот же ответ
        if zero.is_none() {
            let Some((g, rho)) = self.expand::<f64>(c, r, s, None) else {
                return Verdict::Split(2.0);
            };
            let (m, q) = g.rank(rho);
            if m == 0 {
                return Verdict::Events(Vec::new(), q);
            }
            // монотонная функция с одним знаком на концах корня не имеет
            if m == 1 && g.derivative(0, -rho) * g.derivative(0, rho) > 0.0 {
                return Verdict::Events(Vec::new(), q);
            }
            let clear = g.g.first().is_some_and(|x| x.abs() > 64.0 * g.noise[0]);
            let clear = clear || g.loose.value > 0.0;
            if m > MAX_RANK && clear {
                return Verdict::Split(q);
            }
        }
        let Some((g, rho)) = self.expand::<Dd>(c, r, s, zero) else {
            return Verdict::Split(2.0);
        };
        let (m, q) = g.rank(rho);
        if m == 0 {
            return Verdict::Events(Vec::new(), q);
        }
        if m > MAX_RANK {
            return Verdict::Split(q);
        }
        let omega = |h: f64| (c + Dd::from(h).ldexp(s)).to_f64();
        let Some(mut inner) = stationary(&g, m, rho) else { return Verdict::Split(1.5) };
        let mut nodes = vec![-rho];
        nodes.append(&mut inner);
        nodes.push(rho);
        // Остаток, делённый на (ω − ω₀)^k: в стороне от нуля — прямым счётом.
        // У ряда старшие члены верны лишь до f64, и вдали от центра малое
        // значение утонуло бы в этой ошибке и сошло бы за касание
        let odd = zero.is_some_and(|z| {
            let (kn, kd) = self.deflation(z);
            self.is_axis() && (kn + kd) % 2 == 1
        });
        let near = ldexp(c.to_f64(), -30 - s);
        let value = |h: f64| {
            if zero.is_some() && h.abs() < near {
                g.derivative(0, h)
            } else {
                let v = self.value(c + Dd::from(h).ldexp(s));
                if odd && h < 0.0 { -v } else { v }
            }
        };
        let values: Vec<f64> = nodes.iter().map(|&h| value(h)).collect();
        let last = nodes.len() - 1;
        if values[0] == 0.0 || values[last] == 0.0 {
            return Verdict::Split(1.5);
        }
        let mut events: Vec<Event> = Vec::new();
        let mut i = 0;
        while i < last {
            let left = values[i];
            if values[i + 1] == 0.0 {
                // касание или кратный корень; соседние нулевые узлы — одна группа
                let mut k = i + 1;
                while values[k + 1] == 0.0 {
                    k += 1;
                }
                let (from, to) = (omega(nodes[i + 1]), omega(nodes[k]));
                if to - from > ldexp(to, -26) {
                    return Verdict::Split(1.5);
                }
                let at = omega(0.5 * (nodes[i + 1] + nodes[k]));
                events.push(Event { omega: at, left: sign(left), right: sign(values[k + 1]) });
                i = k + 1;
                continue;
            }
            let right = values[i + 1];
            if left * right < 0.0 {
                let root = if zero.is_some() {
                    let h = solve(&mut |h| value(h), nodes[i], nodes[i + 1], left, right);
                    let gap = (omega(h) - c.to_f64()).abs();
                    let Some(x) = self.polish(omega(h), gap) else {
                        return Verdict::Split(1.5);
                    };
                    x
                } else {
                    let (a, b) = (omega(nodes[i]), omega(nodes[i + 1]));
                    solve(&mut |x| self.value(x.into()), a, b, left, right)
                };
                events.push(Event { omega: root, left: sign(left), right: sign(right) });
            }
            i += 1;
        }
        Verdict::Events(events, q)
    }

    /// Ряд остатка на участке радиуса r; `zero` — вынести нуль в центре.
    fn expand<T: Field>(
        &self,
        c: Dd,
        r: f64,
        s: i32,
        zero: Option<&AxisZero>,
    ) -> Option<(Real<T>, f64)> {
        let (mut n, rho) = around::<T>(&self.ch.num, c, r)?;
        let (mut d, _) = around::<T>(&self.ch.den, c, r)?;
        if let Some(z) = zero {
            let (kn, kd) = self.deflation(z);
            // слагаемое, известное лишь границей, на корень не разделить
            if n.loose.value + d.loose.value > 0.0 {
                return None;
            }
            n.deflate(kn);
            d.deflate(kd);
        }
        Some((self.residual(n, &d, c, Some(s)), rho))
    }

    /// Верхняя граница |F| на [a; b]; `None` — знаменатель может обратиться в
    /// нуль или модуль вне f64.
    pub(super) fn modulus_bound(&self, a: f64, b: f64) -> Option<f64> {
        let (c, r) = (Dd::from_sum(a, b) * 0.5, (b - a) * 0.5);
        let (n, rho) = around::<f64>(&self.ch.num, c, r)?;
        let (d, _) = around::<f64>(&self.ch.den, c, r)?;
        let top = n.z.abs(0) + n.noise[0] + n.rest(0, rho) + n.loose.value;
        let low = d.sure(0) - d.rest(0, rho) - d.loose.value;
        let bound = ldexp(top / low * (1.0 + 1e-12), n.z.e - d.z.e);
        (low > 0.0 && bound.is_finite()).then_some(bound)
    }

    /// |F| в самой вершине рядом с `omega`: шаг Ньютона по производной в
    /// double-double. У острого пика модуль в ближайшем f64 меньше на
    /// (δω/ширина)²: у R268 это 1,3·10⁻¹⁴. М-K-071.
    pub(super) fn top_near(&self, omega: f64) -> Option<f64> {
        let mut c = Dd::from(omega);
        let s = exponent(omega)?.min(-exponent(self.turn_limit()).unwrap_or(-2000) - 1);
        for _ in 0..2 {
            let side = |z: &Side| z.local::<Dd>(c, s, 3);
            let (n, d) = (side(&self.ch.num), side(&self.ch.den));
            let g = slope(&correlate(&n, &n, false), &correlate(&d, &d, false)).g;
            let h = (g[0] / *g.get(1)?).ldexp(s);
            // дальше разряда f64 вершины быть не может
            if !h.is_finite() || h.to_f64().abs() > ldexp(omega, -40) {
                return None;
            }
            c = c - h;
        }
        let (n, d) = (self.ch.num.value(c), self.ch.den.value(c));
        let top = ldexp(n.z.abs(0) / d.z.abs(0), n.z.e - d.z.e);
        top.is_finite().then_some(top)
    }

    /// Уточняет корень ряда прямым счётом остатка: у ряда старшие члены верны
    /// лишь до f64. Скобка не доходит до нуля стороны, он в стороне на `gap`.
    /// `None` — корень прямым счётом не подтверждён.
    fn polish(&self, x: f64, gap: f64) -> Option<f64> {
        let mut f = |x: f64| self.value(x.into());
        [-46, -38, -30, -22].into_iter().map(|k| ldexp(x, k)).find_map(|w| {
            let (a, b) = (x - w, x + w);
            let (fa, fb) = (f(a), f(b));
            (w < 0.5 * gap && fa * fb < 0.0).then(|| solve(&mut f, a, b, fa, fb))
        })
    }

    /// На какие степени (ω − ω₀) делить стороны.
    fn deflation(&self, z: &AxisZero) -> (usize, usize) {
        match self.eq {
            Equation::RealAxis | Equation::ImaginaryAxis => (z.num, z.den),
            // у модуля сокращается только общий множитель
            _ => (z.num.min(z.den), z.num.min(z.den)),
        }
    }

    /// Радиус r участка (0; r], на котором остаток сохраняет знак: первый
    /// ненулевой член ряда в нуле больше суммы остальных.
    pub(super) fn quiet_origin(&self) -> f64 {
        let limit = -exponent(self.turn_limit()).unwrap_or(-2000) - 1;
        let mut s = 10.min(limit);
        while s > -1000 {
            let r = ldexp(1.0, s - 1);
            let Some((g, rho)) = self.expand::<Dd>(Dd::ZERO, r, s, None) else {
                s -= 1;
                continue;
            };
            let first = (0..g.g.len()).find(|&k| g.g[k].to_f64().abs() > g.noise[k]);
            let clear = first.is_some_and(|k| {
                let rest = (k + 1..g.g.len())
                    .rev()
                    .fold(0.0, |a, i| (a + g.g[i].to_f64().abs() + g.noise[i]) * rho);
                g.g[k].to_f64().abs() - g.noise[k] > rest
            });
            if clear {
                return r;
            }
            s -= 1;
        }
        0.0
    }

    /// Проходит [lo; hi] по возрастанию и отдаёт события; `visit` возвращает
    /// `true`, чтобы остановиться. Ответ — неразрешённые участки до остановки.
    ///
    /// # Errors
    /// [`Error::Cancelled`].
    pub(super) fn scan(
        &self,
        lo: f64,
        hi: f64,
        skip: Option<Skip<'_>>,
        visit: &mut dyn FnMut(Event) -> bool,
    ) -> Result<Vec<Gap>> {
        let mut gaps: Vec<Gap> = Vec::new();
        if lo > hi {
            return Ok(gaps);
        }
        // края расширены: корень на краю диапазона остаётся внутри участка
        let edge = |k: i32| lo - ldexp(lo, k);
        let mut a = (-20..-8).map(edge).find(|&a| self.value(a.into()) != 0.0).unwrap_or(edge(-8));
        let end = hi + ldexp(hi, -20);
        let inside = |e: &Event| e.omega >= lo * (1.0 - 1e-15) && e.omega <= hi * (1.0 + 1e-15);
        let mut stride = Stride::new(a / 8.0);
        let mut budget = MAX_STEPS;
        while a < end {
            if self.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if budget == 0 {
                push_gap(&mut gaps, a.max(lo), hi);
                break;
            }
            budget -= 1;
            let zero = self.zeros.iter().find(|z| z.omega.to_f64() > a);
            // события, конец участка и запас; у обхода нуля — новый шаг
            let mut step = None;
            if let Some(z) = zero {
                let r = (z.omega - Dd::from(a)).to_f64();
                if let Verdict::Events(e, _) = self.analyse(z.omega, r, Some(z)) {
                    stride = Stride::new(r);
                    step = Some((e, (z.omega + Dd::from(r)).to_f64(), 0.4));
                } else {
                    stride.width = stride.width.min(r / 2.0);
                }
            }
            let mut lack = 1.0;
            if step.is_none() {
                let b = a + stride.width;
                if skip.is_some_and(|skip| skip(a, b)) {
                    step = Some((Vec::new(), b, 0.4));
                } else {
                    let c = Dd::from_sum(a, b) * 0.5;
                    match self.analyse(c, (b - a) * 0.5, None) {
                        Verdict::Events(e, q) => step = Some((e, b, q)),
                        Verdict::Split(q) => lack = q,
                    }
                }
            }
            if let Some((events, b, q)) = step {
                for e in events {
                    if inside(&e) && visit(e) {
                        return Ok(gaps);
                    }
                }
                a = b;
                stride.passed(q);
                stride.width = stride.width.min(b);
                continue;
            }
            stride.failed(lack);
            if stride.width < ldexp(a, -44) {
                let mut width = ldexp(a, -40);
                let mut b = a + width;
                while b < end && self.value(b.into()) == 0.0 {
                    width *= 2.0;
                    b = a + width;
                }
                if b >= lo {
                    push_gap(&mut gaps, a.max(lo), b.min(hi));
                }
                (a, stride) = (b, Stride::new(width));
            }
        }
        Ok(gaps)
    }

    /// Остаток тождественно равен нулю. М-E-010, «Совпадение на интервале».
    ///
    /// Коэффициенты собираются при одинаковых разностях задержек; тождество —
    /// когда все собранные многочлены неотличимы от нуля. Если коэффициенты
    /// вышли из диапазона, тождество не подтверждено.
    pub(super) fn is_identity(&self) -> bool {
        self.identity().unwrap_or(false)
    }

    fn identity(&self) -> Result<bool> {
        let expand = |z: &Side| -> Result<Vec<(Dd, Bounded)>> {
            z.groups
                .iter()
                .map(|g| Ok((g.rel, Bounded::product(&g.factors.iter().collect::<Vec<_>>())?)))
                .collect()
        };
        let (n, d) = (expand(&self.ch.num)?, expand(&self.ch.den)?);
        let tau = self.ch.tau;
        let mut sums: Vec<(Dd, Bounded)> = Vec::new();
        let mut add = |delay: Dd, p: Bounded| -> Result<()> {
            if let Some(s) = sums.iter_mut().find(|s| s.0 == delay) {
                s.1 = s.1.add(&p)?;
            } else {
                sums.push((delay, p));
            }
            Ok(())
        };
        match self.eq {
            Equation::Level(m, k) => {
                // у λ² свой порядок: он уходит в коэффициенты знаменателя
                let level: Bounded = Poly::new(vec![-m.ldexp(k)])?.into();
                for (a, p) in &n {
                    for (b, q) in &n {
                        add(*a - *b, p.mul(&mirrored(q)?)?)?;
                    }
                }
                for (a, p) in &d {
                    for (b, q) in &d {
                        add(*a - *b, p.mul(&mirrored(q)?)?.mul(&level)?)?;
                    }
                }
            }
            Equation::RealAxis | Equation::ImaginaryAxis => {
                let minus = matches!(self.eq, Equation::RealAxis);
                for (a, p) in &n {
                    for (b, q) in &d {
                        let delay = *a - *b + tau;
                        add(delay, p.mul(&mirrored(q)?)?)?;
                        let back = mirrored(p)?.mul(q)?;
                        add(-delay, if minus { back.neg() } else { back })?;
                    }
                }
            }
            Equation::Slope => return Ok(false),
        }
        Ok(sums.iter().all(|s| {
            let (a, m) = (s.1.poly().coeffs(), s.1.majorant());
            a.iter().zip(m).all(|(a, &m)| is_negligible(*a, m))
        }))
    }
}

/// P(−p): сопряжённое к P(jω) при вещественных коэффициентах.
fn mirrored(p: &Bounded) -> Result<Bounded> {
    let n = p.degree();
    let flip = |(k, a): (usize, &Dd)| if (n - k) % 2 == 1 { -*a } else { *a };
    let a = p.poly().coeffs().iter().enumerate().map(flip).collect();
    Bounded::new(Poly::new(a)?, Poly::new(p.majorant().to_vec())?)
}

/// Добавляет участок; соседние сливаются.
fn push_gap(gaps: &mut Vec<Gap>, from: f64, to: f64) {
    if let Some(last) = gaps.last_mut().filter(|g| g.to >= from * (1.0 - EPS_ZERO)) {
        last.to = to;
        return;
    }
    gaps.push(Gap { from, to, cause: Cause::Unresolved });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::complex::ComplexDd;
    use crate::freq::Term;

    fn term(polys: &[&[f64]], tau: f64) -> Term {
        let poly = |c: &&[f64]| Bounded::from(&Poly::new(c.to_vec()).unwrap());
        Term::new(polys.iter().map(poly).collect(), tau.into()).unwrap()
    }

    /// Каналы: рациональный, с общей задержкой, с разными задержками у каждой
    /// стороны.
    fn channels() -> Vec<Channel> {
        let t0 = term(&[&[1.0, 0.4, 1.0], &[0.3, 1.0], &[0.05, 1.0]], 0.0);
        let k = term(&[&[2.0, 5.0]], 0.0);
        vec![
            Channel::new(core::slice::from_ref(&k), core::slice::from_ref(&t0)).unwrap(),
            Channel::new(&[term(&[&[2.0, 5.0]], 1.3)], core::slice::from_ref(&t0)).unwrap(),
            Channel::new(&[k], &[t0.clone(), term(&[&[1.7], &[0.5, 1.0]], 0.9)]).unwrap(),
            Channel::new(
                &[term(&[&[3.0]], 0.7), term(&[&[0.8, 2.0]], 2.9)],
                &[t0, term(&[&[1.7], &[0.5, 1.0]], 0.9), term(&[&[-0.6, 0.2]], 2.2)],
            )
            .unwrap(),
        ]
    }

    const EQUATIONS: [Equation; 4] = [
        Equation::Level(Dd::raw(0.7, 0.0), -3),
        Equation::RealAxis,
        Equation::ImaginaryAxis,
        Equation::Slope,
    ];

    /// Остаток в точке без ряда и его порядок: прямые формулы.
    fn exact(search: &Search<'_>, omega: Dd, s: i32) -> (Dd, i32) {
        let (n, d) = (search.ch.num.value(omega), search.ch.den.value(omega));
        let square = |z: ComplexDd| z.re * z.re + z.im * z.im;
        let (zn, zd) = (n.z.c[0], d.z.c[0]);
        let turned = zn * unit_phase(search.ch.tau * omega);
        let cross = turned * zd.conj();
        match search.eq {
            Equation::Level(m, k) => {
                let v = square(zn) - (square(zd) * m).ldexp(2 * (d.z.e - n.z.e) + k);
                (v, 2 * n.z.e)
            }
            Equation::RealAxis => (cross.im, n.z.e + d.z.e),
            Equation::ImaginaryAxis => (cross.re, n.z.e + d.z.e),
            Equation::Slope => {
                // (n′d − nd′) центральной разностью по h, шаг 2⁻³⁰
                let step = Dd::from(ldexp(1.0, s - 30));
                let at = |w: Dd| {
                    let (n1, d1) = (search.ch.num.value(w), search.ch.den.value(w));
                    let n1 = square(n1.z.c[0]).ldexp(2 * (n1.z.e - n.z.e));
                    (n1, square(d1.z.c[0]).ldexp(2 * (d1.z.e - d.z.e)))
                };
                let ((np, dp), (nm, dm)) = (at(omega + step), at(omega - step));
                let v = (np - nm) * square(zd) - (dp - dm) * square(zn);
                (v.ldexp(29), 2 * (n.z.e + d.z.e))
            }
        }
    }

    /// Ряд с его границами содержит остаток во всех точках участка. Проверяются
    /// f64 и double-double, короткие и длинные участки: на длинных слагаемые с
    /// задержкой известны только границей.
    fn check<T: Field>(search: &Search<'_>, c: f64, r: f64) -> bool {
        let s = exponent(r).unwrap() + 1;
        let tau = search.ch.tau.to_f64().abs();
        if search.is_axis() && tau * ldexp(1.0, s) > 1.0 {
            return false;
        }
        let (g, rho) = search.expand::<T>(c.into(), r, s, None).unwrap();
        let (n, _) = around::<T>(&search.ch.num, c.into(), r).unwrap();
        let (d, _) = around::<T>(&search.ch.den, c.into(), r).unwrap();
        let order = match search.eq {
            Equation::Level(_, k) => 2 * n.z.e + (2 * (d.z.e - n.z.e) + k).max(0),
            Equation::Slope => 2 * (n.z.e + d.z.e),
            _ => n.z.e + d.z.e,
        };
        for i in -8..=8 {
            let h = rho * f64::from(i) / 8.0;
            let (mut v, mut noise) = (T::ZERO, 0.0);
            for k in (0..g.g.len()).rev() {
                v = v.times(h) + g.g[k];
                noise = noise * h.abs() + g.noise[k];
            }
            let (want, e) = exact(search, Dd::from(c) + Dd::from(h).ldexp(s), s);
            let want = want.ldexp(e - order).to_f64();
            // у разности в `exact` своя ошибка: h² = 2⁻⁶⁰
            let slack = 1e-15 * want.abs() + if g.loose.value > 0.0 { 0.0 } else { 1e-14 };
            let error = (v.approx() - want).abs();
            let bound = noise + g.loose.value + slack;
            assert!(error <= bound, "{:?} c={c} r={r} h={h}: {error:e} > {bound:e}", search.eq);
        }
        g.loose.value > 0.0
    }

    #[test]
    fn m_e_010_series_bounds_hold() {
        let mut loose = 0;
        for ch in channels() {
            for eq in EQUATIONS {
                let search = Search::new(&ch, eq, &[], &());
                for (c, r) in [
                    (0.02, 0.01),
                    (0.7, 0.3),
                    (1.05, 0.1),
                    (3.0, 1.0),
                    (9.0, 2.5),
                    (40.0, 0.2),
                    (300.0, 60.0),
                ] {
                    loose += usize::from(check::<f64>(&search, c, r));
                    loose += usize::from(check::<Dd>(&search, c, r));
                }
            }
        }
        assert!(loose > 30, "{loose}");
    }

    fn real(g: &[f64], noise: &[f64], loose: f64) -> Real<Dd> {
        let g = g.iter().map(|&x| x.into()).collect();
        Real { g, noise: noise.to_vec(), loose: Loose { value: loose, slope: 0.0 } }
    }

    #[test]
    fn m_e_010_rank_of_an_interval() {
        // 4 + h + h²/2, ошибка свободного члена 0,5
        let g = real(&[4.0, 1.0, 0.5], &[0.5, 0.0, 0.0], 0.0);
        assert_eq!(g.balance(0, 1.0), 1.5 / 3.5);
        assert_eq!(g.balance(0, 0.5), 0.625 / 3.5);
        assert_eq!(g.balance(1, 0.5), 0.5);
        assert_eq!(g.balance(2, 1.0), 0.0);
        assert_eq!(g.balance(3, 1.0), f64::INFINITY);
        assert_eq!(g.rank(1.0), (0, 1.5 / 3.5));
        // корень внутри: свободный член меньше ошибки, но функция монотонна
        let g = real(&[0.1, 1.0, 0.25], &[0.2, 0.0, 0.0], 0.0);
        assert_eq!((g.balance(0, 1.0), g.rank(1.0)), (f64::INFINITY, (1, 0.5)));
        // слагаемое, известное лишь границей: корня может не быть, но о
        // производной не известно ничего
        let g = real(&[4.0, 1.0, 0.0], &[0.0; 3], 1.0);
        assert_eq!((g.balance(0, 1.0), g.balance(1, 1.0)), (0.5, f64::INFINITY));
        let g = real(&[0.1, 1.0, 0.0], &[0.0; 3], 0.5);
        assert_eq!(g.rank(1.0).0, MAX_RANK + 1);
        // g′(h)/1! и g″(h)/2! у 1 + 2h + 3h² + 4h³ при h = 1/2
        let g = real(&[1.0, 2.0, 3.0, 4.0], &[0.0; 4], 0.0);
        assert_eq!([0, 1, 2].map(|m| g.derivative(m, 0.5)), [3.25, 8.0, 9.0]);
        // меньше ошибки — ноль; ошибка растёт с |h|
        let g = real(&[0.0, 1.0], &[0.25, 0.5], 0.0);
        assert_eq!([0.4, 0.75, -0.75].map(|h| g.derivative(0, h)), [0.0, 0.75, -0.75]);
    }

    #[test]
    fn m_e_010_stationary_points() {
        // h³ − h/4: производная — ноль при ±1/√12
        let g = real(&[0.0, -0.25, 0.0, 1.0], &[0.0; 4], 0.0);
        let points = stationary(&g, 3, 1.0).unwrap();
        let want = 1.0 / 12f64.sqrt();
        for x in [-want, want] {
            assert!(points.iter().any(|p| (p - x).abs() < 1e-15), "{points:?}");
        }
        assert!(stationary(&g, 1, 1.0).unwrap().is_empty());
        // (h − 1/4)⁴: кратный корень всех производных
        let g = real(&[1.0 / 256.0, -1.0 / 16.0, 3.0 / 8.0, -1.0, 1.0], &[0.0; 5], 0.0);
        let points = stationary(&g, 4, 1.0).unwrap();
        assert!(!points.is_empty() && points.iter().all(|p| (p - 0.25).abs() < 1e-7), "{points:?}");
        // знак g′ на краю тонет в шуме: участок надо менять
        let g = real(&[0.0, 2.0, 1.0], &[0.0, 0.1, 0.0], 0.0);
        assert_eq!(stationary(&g, 2, 1.0), None);
        assert_eq!(stationary(&g, 2, 0.9), Some(vec![]));
    }

    #[test]
    fn m_e_010_false_position_with_halving() {
        let run = |f: &dyn Fn(f64) -> f64, a: f64, b: f64| {
            let mut calls = 0;
            let mut g = |x: f64| {
                assert!(x > a && x < b);
                calls += 1;
                f(x)
            };
            (solve(&mut g, a, b, f(a), f(b)), calls)
        };
        // прямая, парабола в обе стороны, кубика с пологим концом
        let (x, calls) = run(&|x| x - 1.0 / 3.0, 0.0, 1.0);
        assert!((x - 1.0 / 3.0).abs() <= 1e-16 && calls < 12, "{x} {calls}");
        for (f, root) in [
            ((|x| x * x - 2.0) as fn(f64) -> f64, 2f64.sqrt()),
            (|x| 2.0 - x * x, 2f64.sqrt()),
            (|x| (x - 1.7) * (x - 1.7) * (x - 1.7), 1.7),
            (|x| x * x * x * x * x * x - 60.0, 1.978_602_446_467_926_4),
        ] {
            let (x, calls) = run(&f, 0.5, 3.0);
            assert!((x - root).abs() <= 5e-16, "{x} ≠ {root}");
            assert!(calls < 100, "{calls}");
        }
        // скачок: ответ — один из двух соседних f64
        let (x, calls) = run(&|x| if x < 1.1 { -1.0 } else { 5.0 }, 1.0, 2.0);
        assert!((x - 1.1).abs() <= f64::EPSILON && calls <= 110, "{x} {calls}");
        assert_eq!([2.5, -1.0, 0.0, f64::NAN].map(sign), [1, -1, 0, 0]);
    }

    /// Граница модуля не ниже самого модуля и близка к нему на коротком участке.
    #[test]
    fn m_k_071_modulus_bound_holds() {
        for ch in channels() {
            let search = Search::new(&ch, Equation::Slope, &[], &());
            for (a, b) in [(0.5, 0.6), (2.0, 2.02), (8.0, 9.0), (100.0, 150.0)] {
                let Some(top) = search.modulus_bound(a, b) else { continue };
                let at = |i: i32| {
                    let w = a + (b - a) * f64::from(i) / 20.0;
                    ch.at(w).unwrap().modulus().unwrap()
                };
                let highest = (0..=20).map(at).fold(0.0, f64::max);
                assert!(top >= highest, "{a} {b}: {top} < {highest}");
                assert!(b - a > 0.05 || top < 1.2 * highest, "{a} {b}: {top} ≫ {highest}");
            }
        }
    }
}
