//! Знаменатель и числитель канала на участке частот — для поиска решений
//! D(jω) + N·B(jω) = 0 в [`crate::harmonic`] (М-K-042).
//!
//! Стороны не делятся: у уравнения без дроби полюс канала — обычная точка.

use super::model::{Channel, Group, Side, Term};
use super::phase::{around, axis_zeros};
use super::series::{EXP_TAIL, Field, exp_series, narrow, shift, shift_c, turn, unit_phase};
use crate::U_DD;
use crate::complex::Complex;
#[cfg(test)]
use crate::complex::ComplexDd;
use crate::dd::Dd;
use crate::error::Result;
use crate::math::{exponent, ldexp};
use crate::poly::{Bounded, Poly};

/// Сторона канала на участке ω = c + 2ˢh, |h| ≤ ρ, делённая на 2ᵉ.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Arc {
    /// Значение в центре и граница его ошибки.
    pub(crate) center: Complex,
    pub(crate) error: f64,
    /// Производная по h в центре и граница отклонения на участке; `None` —
    /// о производной ничего не известно: слагаемое с задержкой на участке
    /// поворачивается больше чем на радиан.
    pub(crate) slope: Option<(Complex, f64)>,
    /// Граница |Z(h) − центр| на участке.
    pub(crate) spread: f64,
    /// У смеси каналов — полуразность концов: значение в центре участка лежит на
    /// отрезке center ± swing. У одного канала — ноль.
    pub(crate) swing: Complex,
}

/// Стороны канала на участке: D и B·e^(−jωτ) в общем масштабе.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Arcs {
    pub(crate) den: Arc,
    pub(crate) num: Arc,
    /// Центр участка.
    pub(crate) middle: f64,
    /// Единица h в рад/с.
    pub(crate) unit: f64,
    /// Полуширина участка в единицах h.
    pub(crate) rho: f64,
    /// Общий двоичный порядок сторон.
    exponent: i32,
}

/// Ряд стороны, повёрнутый на вынесенную задержку канала.
fn side<T: Field>(z: &Side, tau: Dd, c: Dd, r: f64) -> Option<(Arc, i32, f64)> {
    let (mut z, rho) = around::<T>(z, c, r)?;
    let mut turned = false;
    if !tau.is_zero() {
        let s = exponent(r)? + 1;
        let angle = turn(tau, c);
        let extra = 8.0 * T::UNIT + 4.0 * U_DD * (1.0 + angle.to_f64().abs());
        let base = z.noise.iter().sum::<f64>();
        let mut rotated = z.z.clone().scale(narrow(unit_phase(angle)));
        let mut tail = 0.0;
        if tau.to_f64().abs() * ldexp(1.0, s) <= 1.0 {
            rotated = rotated.mul(&exp_series(tau.ldexp(s), usize::MAX), usize::MAX);
            tail = EXP_TAIL * rotated.m.iter().sum::<f64>();
        } else {
            turned = true;
        }
        z.noise = rotated.m.iter().map(|m| base + tail + extra * m).collect();
        z.z = rotated;
    }
    let size = |k: usize| z.z.abs(k) + z.noise[k];
    let power = |k: usize| (0..k).fold(1.0, |p, _| p * rho);
    let n = z.z.c.len();
    let rest = (1..n).fold(0.0, |s, k| s + size(k) * power(k)) + z.loose.value;
    let arc = if turned {
        // на участке повёрнут на неизвестный угол: известна граница модуля
        let whole = size(0) + rest;
        Arc {
            center: Complex::ZERO,
            error: 0.0,
            slope: None,
            spread: whole * (1.0 + 1e-12),
            swing: Complex::ZERO,
        }
    } else {
        let bend = (2..n).fold(0.0, |s, k| s + k as f64 * size(k) * power(k - 1));
        let first = z.noise.get(1).copied().unwrap_or(0.0);
        let slope = (z.loose.value == 0.0)
            .then(|| (z.z.dir(1), (first + bend) * (1.0 + 1e-12) + f64::EPSILON * z.z.abs(1)));
        Arc {
            center: z.z.dir(0),
            // центр округлён до f64
            error: z.noise[0] + f64::EPSILON * z.z.abs(0),
            slope,
            spread: rest * (1.0 + 1e-12),
            swing: Complex::ZERO,
        }
    };
    Some((arc, z.z.e, rho))
}

impl Arc {
    fn scaled(self, k: i32) -> Self {
        let f = |x: f64| shift(x, k);
        Self {
            center: shift_c(self.center, k),
            error: f(self.error),
            slope: self.slope.map(|(z, e)| (shift_c(z, k), f(e))),
            spread: f(self.spread),
            swing: shift_c(self.swing, k),
        }
    }

    /// Дуга, содержащая все смеси (1 − s)·a + s·b, 0 ≤ s ≤ 1.
    fn between(self, b: Self) -> Self {
        let pad = |x: f64| x * (1.0 + 1e-12);
        let (center, swing) = ((self.center + b.center) * 0.5, (self.center - b.center) * 0.5);
        let slope = match (self.slope, b.slope) {
            (Some((x, ex)), Some((y, ey))) => {
                let (z, gap) = ((x + y) * 0.5, (x - y).abs() * 0.5);
                Some((z, pad(gap + ex.max(ey) + f64::EPSILON * z.abs())))
            }
            _ => None,
        };
        let round = f64::EPSILON * (center.abs() + swing.abs());
        let error = pad(self.error.max(b.error) + round);
        Self { center, error, slope, spread: self.spread.max(b.spread), swing }
    }

    /// Граница ошибки значения в центре вместе с разбросом смеси.
    pub(crate) fn blur(&self) -> f64 {
        self.error + self.swing.abs() * (1.0 + 1e-15)
    }
}

impl Arcs {
    /// Стороны, содержащие все смеси двух каналов на одном участке частот.
    /// Участки должны быть одинаковы.
    pub(crate) fn between(self, b: Self) -> Self {
        let e = self.exponent.max(b.exponent);
        let at = |x: &Self| (x.den.scaled(x.exponent - e), x.num.scaled(x.exponent - e));
        let ((d0, n0), (d1, n1)) = (at(&self), at(&b));
        Self { den: d0.between(d1), num: n0.between(n1), exponent: e, ..self }
    }
}

/// Членов ряда по p у начала координат.
pub(crate) const ORIGIN_TERMS: usize = 32;

/// Сторона около p = 0 в замене p = 2ˢq: вещественные коэффициенты при qᵏ с
/// ошибками и граница остатка: |остаток| ≤ tail·|q|^[`ORIGIN_TERMS`] при |q| ≤ 1.
#[derive(Clone, Debug)]
pub(crate) struct OriginSide {
    pub(crate) c: Vec<(f64, f64)>,
    pub(crate) tail: f64,
}

impl OriginSide {
    fn scaled(self, k: i32) -> Self {
        // ненулевое не должно стать точным нулём
        let lost = |x: f64, w: f64| if x != 0.0 && w.abs() < 1e-290 { 1e-290 } else { 0.0 };
        let part = |(v, e): (f64, f64)| {
            let (w, e) = (ldexp(v, k), ldexp(e, k));
            (w, e + lost(v, w))
        };
        let tail = ldexp(self.tail, k);
        Self { c: self.c.into_iter().map(part).collect(), tail: tail + lost(self.tail, tail) }
    }
}

/// Ряд стороны с общей задержкой `tau`; `None` — задержка на 2ˢ больше половины
/// радиана или число вне f64. Второе число — двоичный порядок ряда.
fn origin_side(z: &Side, tau: Dd, s: i32) -> Option<(OriginSide, i32)> {
    let mut sum = vec![(Dd::ZERO, 0.0); ORIGIN_TERMS];
    let mut tail = 0.0;
    let mut parts = Vec::new();
    let mut top = i32::MIN;
    for g in &z.groups {
        let p = Bounded::product(&g.factors.iter().collect::<Vec<_>>()).ok()?;
        let n = p.degree() as i32;
        let order = |(k, m): (usize, &f64)| exponent(*m).map(|e| e + s * (n - k as i32));
        top = top.max(p.majorant().iter().enumerate().filter_map(order).max()?);
        parts.push((p, (g.rel + tau).ldexp(s)));
    }
    for (p, x) in &parts {
        let size = x.to_f64().abs();
        if size > 0.5 {
            return None;
        }
        // (−x)ᵏ/k! и граница Σ_{l ≥ k} |x|ˡ/l! ≤ 2|x|ᵏ/k!
        let mut e = vec![Dd::ONE; ORIGIN_TERMS + 1];
        let mut rest = vec![2.0; ORIGIN_TERMS + 1];
        for k in 1..=ORIGIN_TERMS {
            e[k] = -(e[k - 1] * *x) / Dd::from(k as f64);
            rest[k] = rest[k - 1] * size / k as f64;
        }
        let unit = 8.0 * (p.degree() + ORIGIN_TERMS) as f64 * U_DD;
        let coeffs = p.poly().coeffs().iter().zip(p.majorant()).rev().enumerate();
        for (i, (a, m)) in coeffs {
            let k = s * i as i32 - top;
            let (a, m) = (a.ldexp(k), ldexp(*m, k));
            for (j, c) in sum.iter_mut().enumerate().skip(i) {
                c.0 = c.0 + a * e[j - i];
                c.1 += m * e[j - i].abs().to_f64() * unit;
            }
            tail += m * rest[ORIGIN_TERMS.saturating_sub(i)] * (1.0 + 1e-12);
        }
    }
    let round = |(k, (c, e)): (usize, (Dd, f64))| {
        let v = c.to_f64();
        // порядок нуля в начале координат решён по структуре
        if k < z.order || (v == 0.0 && e == 0.0) {
            (0.0, 0.0)
        } else {
            (v, e + f64::EPSILON * v.abs())
        }
    };
    let c: Vec<_> = sum.into_iter().enumerate().map(round).collect();
    let finite = tail.is_finite() && c.iter().all(|x| x.0.is_finite() && x.1.is_finite());
    finite.then_some((OriginSide { c, tail }, top))
}

/// Частоты, на которых D/B вещественно.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum RealPlaces {
    /// Все: Im(D·B̄) ≡ 0.
    Everywhere,
    /// Ни одной.
    Nowhere,
    /// Только между этими частотами.
    Within(f64, f64),
}

/// Старший член стороны и все остальные: |Z(jω)| у больших частот.
struct Top {
    degree: usize,
    lead: f64,
    /// Запаздывание старшего члена относительно наименьшего у стороны.
    delay: f64,
    /// (степень, значение) всех остальных коэффициентов.
    rest: Vec<(usize, f64)>,
}

impl Channel {
    /// Канал с усилением `k`: k·W(p).
    ///
    /// # Errors
    /// [`Error::ZeroChannel`](crate::Error::ZeroChannel) — k = 0;
    /// [`Error::NotFinite`](crate::Error::NotFinite); отказы диапазона.
    pub fn scaled(&self, k: f64) -> Result<Self> {
        let gain = Bounded::from(&Poly::new(vec![k])?);
        let term = |g: &Group, tau: Dd, more: Option<&Bounded>| {
            Term::new(g.factors.iter().chain(more).cloned().collect(), g.rel + tau)
        };
        let num = self.num.groups.iter().map(|g| term(g, self.tau, Some(&gain)));
        let den = self.den.groups.iter().map(|g| term(g, Dd::ZERO, None));
        Self::new(&num.collect::<Result<Vec<_>>>()?, &den.collect::<Result<Vec<_>>>()?)
    }

    /// Стороны канала на [lo; hi]; `precise` — счёт в double-double. `None` —
    /// участок вырожден.
    pub(crate) fn arcs(&self, lo: f64, hi: f64, precise: bool) -> Option<Arcs> {
        let (c, r) = (Dd::from_sum(lo, hi) * 0.5, (hi - lo) * 0.5);
        let run = |z: &Side, tau: Dd| {
            if precise { side::<Dd>(z, tau, c, r) } else { side::<f64>(z, tau, c, r) }
        };
        let (den, ed, rho) = run(&self.den, Dd::ZERO)?;
        let (num, en, _) = run(&self.num, self.tau)?;
        let e = ed.max(en);
        Some(Arcs {
            den: den.scaled(ed - e),
            num: num.scaled(en - e),
            middle: c.to_f64(),
            unit: ldexp(1.0, exponent(r)? + 1),
            rho,
            exponent: e,
        })
    }

    /// D(jω) и B(jω)·e^(−jωτ) в общем масштабе, double-double.
    #[cfg(test)]
    pub(crate) fn sides_at(&self, omega: f64) -> (ComplexDd, ComplexDd) {
        let w = Dd::from(omega);
        let (d, n) = (self.den.value(w), self.num.value(w));
        let e = d.z.e.max(n.z.e);
        let turned = n.z.c[0] * unit_phase(turn(self.tau, w));
        (shift_c(d.z.c[0], d.z.e - e), shift_c(turned, n.z.e - e))
    }

    /// Частота, выше которой |D| > `gain`·|B| при любом ω у обоих каналов и у
    /// всех их смесей. `None` — такой нет или её не доказать: степень B не
    /// меньше степени D или старший член D стоит у нескольких запаздываний.
    pub(crate) fn dominated_beyond(&self, other: &Self, gain: f64) -> Option<f64> {
        let d = [top(&self.den)?, top(&other.den)?];
        let b = [top(&self.num)?, top(&other.num)?];
        let n = d[0].degree;
        let lead = d[0].lead.abs().min(d[1].lead.abs());
        // у смеси старшие члены разных знаков могли бы сократиться
        let mixed = d[1].degree != n || d[0].lead * d[1].lead < 0.0;
        if mixed || b.iter().any(|b| b.degree >= n) || !gain.is_finite() {
            return None;
        }
        // |D|/ωⁿ не убывает, |B|/ωⁿ не растёт: достаточно одной частоты
        let holds = |k: i32| {
            let part = |&(m, a): &(usize, f64)| ldexp(a.abs(), k * (m as i32 - n as i32));
            let rest = |t: &Top| t.rest.iter().map(part).sum::<f64>();
            let whole = |t: &Top| part(&(t.degree, t.lead)) + rest(t);
            let den = rest(&d[0]).max(rest(&d[1]));
            den + gain * whole(&b[0]).max(whole(&b[1])) < lead * (1.0 - 1e-9)
        };
        // наименьшая степень двойки
        let (mut low, mut high) = (-1000 / n as i32, 1000 / n as i32);
        if !holds(high) {
            return None;
        }
        while high - low > 1 {
            let k = (low + high).div_euclid(2);
            if holds(k) { high = k } else { low = k }
        }
        Some(ldexp(1.0, high))
    }

    /// D(p) и B(p)·e^(−τp) обоих каналов около p = 0 в замене p = 2ˢq и общем
    /// для всех четырёх масштабе.
    pub(crate) fn origin(&self, other: &Self, s: i32) -> Option<[[OriginSide; 2]; 2]> {
        let of =
            |c: &Self| Some([origin_side(&c.den, Dd::ZERO, s)?, origin_side(&c.num, c.tau, s)?]);
        let (a, b) = (of(self)?, of(other)?);
        let e = a.iter().chain(&b).map(|x| x.1).max()?;
        Some([a, b].map(|c| c.map(|(x, k)| x.scaled(k - e))))
    }

    /// Частоты, между которыми лежат модули всех ненулевых корней многочленов
    /// канала. `None` — корней нет.
    pub(crate) fn root_scale(&self) -> Option<(f64, f64)> {
        let mut found: Option<(f64, f64)> = None;
        let groups = self.num.groups.iter().chain(&self.den.groups);
        for p in groups.flat_map(|g| &g.factors) {
            if let Some((lo, hi)) = root_range(p) {
                found = Some(found.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
            }
        }
        found
    }

    /// Наибольшее запаздывание слагаемых канала.
    pub(crate) fn longest_delay(&self) -> f64 {
        self.num.max_rel().max(self.den.max_rel()) + self.tau.to_f64().abs()
    }

    /// Где D/B бывает вещественным при ω > 0: у рационального канала Im(D·B̄) —
    /// многочлен от ω. `None` — у канала есть запаздывания.
    pub(crate) fn real_places(&self) -> Option<RealPlaces> {
        if !self.tau.is_zero() {
            return None;
        }
        let (b, d) = self.ratio().ok()??;
        let p = imaginary_part(&d, &b)?;
        if p.is_zero() {
            return Some(RealPlaces::Everywhere);
        }
        let range = root_range(&p.reduce_degree());
        Some(range.map_or(RealPlaces::Nowhere, |(lo, hi)| RealPlaces::Within(lo, hi)))
    }

    /// Левая часть линеаризованного контура D(p) + (q + r·p)·B(p)·e^(−τp) как
    /// канал со знаменателем 1. М-K-043.
    ///
    /// # Errors
    /// [`Error::RangeLow`], [`Error::RangeHigh`].
    pub(crate) fn closed(&self, q: f64, r: f64) -> Result<Self> {
        let gain = if r == 0.0 { vec![q] } else { vec![r, q] };
        let gain = Bounded::from(&Poly::new(gain)?);
        let common = |g: &Group, tau: Dd, more: Option<&Bounded>| {
            let factors = g.factors.iter().chain(more).cloned().collect();
            Term::new(factors, g.rel + tau)
        };
        // e^(−τ_D·p) вынесен: корни он не меняет
        let den = self.den.groups.iter().map(|g| common(g, Dd::ZERO, None));
        let num = self.num.groups.iter().map(|g| common(g, self.tau, Some(&gain)));
        let terms = den.chain(num).collect::<Result<Vec<_>>>()?;
        let one = Term::new(vec![Bounded::from(Poly::one())], Dd::ZERO)?;
        Self::new(&terms, &[one])
    }

    /// Степень числителя и частота, выше которой его старший член вдвое больше
    /// суммы остальных. `None` — старший член запаздывает или не единственный:
    /// правых корней может быть бесконечно много.
    pub(crate) fn settled_beyond(&self) -> Option<(usize, f64)> {
        let t = top(&self.num)?;
        if t.delay > 0.0 || !self.tau.is_zero() {
            return None;
        }
        let holds = |k: i32| {
            let part = |&(m, a): &(usize, f64)| ldexp(a.abs(), k * (m as i32 - t.degree as i32));
            2.0 * t.rest.iter().map(part).sum::<f64>() < t.lead.abs()
        };
        let edge = 1000 / t.degree.max(1) as i32;
        let (mut low, mut high) = (-edge, edge);
        if !holds(high) {
            return None;
        }
        while high - low > 1 {
            let k = (low + high).div_euclid(2);
            if holds(k) { high = k } else { low = k }
        }
        Some((t.degree, ldexp(1.0, high)))
    }

    /// Стороны канала `m` — смесь (1 − s)·self + s·`b`: те же запаздывания, а
    /// коэффициенты совпадают в пределах округления.
    pub(crate) fn mixes_to(&self, b: &Self, s: f64, m: &Self) -> bool {
        let sides = [(&self.den, &b.den, &m.den), (&self.num, &b.num, &m.num)];
        self.tau == b.tau
            && self.tau == m.tau
            && sides.into_iter().all(|(x, y, z)| mixture(x, y, s, z).is_some_and(|ok| ok))
    }

    /// Устройство сторон: число слагаемых, степень и порядок нуля в p = 0 у
    /// знаменателя и числителя. Если у двух каналов семейства оно разное, у
    /// одного из них сократился общий множитель, и смесью между ними семейство
    /// не является.
    pub(crate) fn shape(&self) -> [(usize, usize, usize); 2] {
        [&self.den, &self.num].map(|z| (z.groups.len(), z.degree, z.order))
    }

    /// Нули знаменателя и числителя на оси, ω ≥ 0; ноль — если множитель p. У
    /// стороны с разными запаздываниями — только ноль: остальные не ищутся.
    pub(crate) fn axis_zeros(&self) -> (Vec<f64>, Vec<f64>) {
        let list = |z: &Side| {
            let mut out: Vec<f64> = if z.order > 0 { vec![0.0] } else { Vec::new() };
            if let [g] = &z.groups[..] {
                let found = g.factors.iter().filter_map(|f| axis_zeros(f).ok()).flatten();
                out.extend(found.map(|w| w.to_f64()));
            }
            out
        };
        (list(&self.den), list(&self.num))
    }
}

/// Im(D(jω)·B̄(jω)) — многочлен от ω: слагаемые d_i·b_k·j^(i−k) с нечётным i − k.
fn imaginary_part(d: &Bounded, b: &Bounded) -> Option<Bounded> {
    let size = d.degree() + b.degree();
    let mut x = vec![Dd::ZERO; size + 1];
    let mut m = vec![0.0; size + 1];
    for (i, (di, mi)) in d.poly().coeffs().iter().zip(d.majorant()).enumerate() {
        for (k, (bk, mk)) in b.poly().coeffs().iter().zip(b.majorant()).enumerate() {
            let (pi, pk) = (d.degree() - i, b.degree() - k);
            let turns = (pi as i32 - pk as i32).rem_euclid(4);
            if turns % 2 == 1 {
                let v = *di * *bk;
                let at = size - (pi + pk);
                x[at] = x[at] + if turns == 1 { v } else { -v };
                m[at] += mi * mk;
            }
        }
    }
    Bounded::new(Poly::new(x).ok()?, Poly::new(m).ok()?).ok()
}

/// Одна сторона для [`Channel::mixes_to`].
fn mixture(x: &Side, y: &Side, s: f64, z: &Side) -> Option<bool> {
    if x.groups.len() != y.groups.len() || x.groups.len() != z.groups.len() {
        return Some(false);
    }
    for ((a, b), c) in x.groups.iter().zip(&y.groups).zip(&z.groups) {
        let whole = |g: &Group| Bounded::product(&g.factors.iter().collect::<Vec<_>>()).ok();
        let (p, q, r) = (whole(a)?, whole(b)?, whole(c)?);
        if a.rel != b.rel || a.rel != c.rel || p.degree() != q.degree() || p.degree() != r.degree()
        {
            return Some(false);
        }
        for k in 0..=p.degree() {
            let get = |p: &Bounded| p.poly().coeffs()[k];
            let mixed = get(&p) * (1.0 - s) + get(&q) * s;
            // параметры округлены до f64: у смеси своё округление
            let size = p.majorant()[k].max(q.majorant()[k]).max(r.majorant()[k]);
            if (mixed - get(&r)).abs().to_f64() > 64.0 * f64::EPSILON * size {
                return Some(false);
            }
        }
    }
    Some(true)
}

/// Границы модулей ненулевых корней (Фудзивара): 2·max|a_k/a₀|^(1/k) и
/// обратная ей.
fn root_range(p: &Bounded) -> Option<(f64, f64)> {
    let a: Vec<f64> = p.poly().coeffs().iter().map(|x| x.to_f64().abs()).collect();
    let first = a.iter().position(|&x| x > 0.0)?;
    let last = a.iter().rposition(|&x| x > 0.0)?;
    if first == last {
        return None;
    }
    let log = |x: f64| crate::math::ln(x);
    let bound = |from: usize, step: &dyn Fn(usize) -> usize| {
        (1..=last - first)
            .filter(|&k| a[step(k)] > 0.0)
            .map(|k| (log(a[step(k)]) - log(a[from])) / k as f64)
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let high = 2.0 * crate::math::exp(bound(first, &|k| first + k));
    let low = 0.5 * crate::math::exp(-bound(last, &|k| last - k));
    Some((low, high))
}

fn top(z: &Side) -> Option<Top> {
    let mut all: Vec<(usize, f64)> = Vec::new();
    let mut delays: Vec<f64> = Vec::new();
    for g in &z.groups {
        let p = Bounded::product(&g.factors.iter().collect::<Vec<_>>()).ok()?;
        let n = p.degree();
        let a = p.poly().coeffs().iter().enumerate();
        all.extend(a.map(|(k, x)| (n - k, x.to_f64())).filter(|x| x.1 != 0.0));
        delays.resize(all.len(), g.rel.to_f64());
    }
    let degree = all.iter().map(|x| x.0).max()?;
    // старший член — самый большой из членов старшей степени
    let size = |i: usize| if all[i].0 == degree { all[i].1.abs() } else { 0.0 };
    let at = (0..all.len()).max_by(|&i, &j| size(i).total_cmp(&size(j)))?;
    let (_, lead) = all.swap_remove(at);
    Some(Top { degree, lead, delay: delays[at], rest: all })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(polys: &[&[f64]], tau: f64) -> Term {
        let poly = |c: &&[f64]| Bounded::from(&Poly::new(c.to_vec()).unwrap());
        Term::new(polys.iter().map(poly).collect(), tau.into()).unwrap()
    }

    fn channels() -> Vec<Channel> {
        let t0 = term(&[&[1.0, 0.4, 1.0], &[0.3, 1.0], &[0.05, 1.0]], 0.0);
        let make = |n: &[Term], d: &[Term]| Channel::new(n, d).unwrap();
        vec![
            make(&[term(&[&[2.0, 5.0]], 0.0)], core::slice::from_ref(&t0)),
            make(&[term(&[&[2.0, 5.0]], 1.3)], core::slice::from_ref(&t0)),
            make(
                &[term(&[&[3.0]], 0.7), term(&[&[0.8, 2.0]], 2.9)],
                &[t0, term(&[&[1.7], &[0.5, 1.0]], 0.9)],
            ),
        ]
    }

    /// Дуга содержит сторону во всех точках участка, производная — тоже.
    #[test]
    fn m_k_042_arcs_enclose_the_sides() {
        let (mut sloped, mut loose) = (0, 0);
        for ch in channels() {
            for (lo, hi) in [(0.0, 0.01), (0.5, 0.7), (1.0, 1.2), (3.0, 7.0), (40.0, 40.5)] {
                for precise in [false, true] {
                    let a = ch.arcs(lo, hi, precise).unwrap();
                    let whole = |z: ComplexDd, e: i32| shift_c(z, e - a.exponent).to_f64();
                    let at = |h: f64| {
                        let w = Dd::from_sum(lo, hi) * 0.5 + Dd::from(h * a.unit);
                        let (d, n) = (ch.den.value(w), ch.num.value(w));
                        let turned = n.z.c[0] * unit_phase(turn(ch.tau, w));
                        (whole(d.z.c[0], d.z.e), whole(turned, n.z.e))
                    };
                    for i in -10..=10 {
                        let h = a.rho * f64::from(i) / 10.0;
                        let (d, n) = at(h);
                        for (arc, z) in [(a.den, d), (a.num, n)] {
                            let far = (z - arc.center).abs();
                            assert!(far <= arc.spread + arc.error + 1e-15, "{lo} {h}: {far}");
                            assert!(i != 0 || arc.slope.is_none() || far <= arc.error + 1e-15);
                        }
                        let step = 1e-6 * a.rho;
                        let ((d0, n0), (d1, n1)) = (at(h - step), at(h + step));
                        for (arc, z) in [(a.den, d1 - d0), (a.num, n1 - n0)] {
                            let Some((slope, error)) = arc.slope else {
                                loose += 1;
                                continue;
                            };
                            sloped += 1;
                            let z = z * (0.5 / step);
                            let far = (z - slope).abs();
                            assert!(far <= error + 1e-7 * (1.0 + z.abs()), "{lo} {h}: {far}");
                        }
                    }
                }
            }
        }
        assert!(sloped > 500 && loose > 50, "{sloped} {loose}");
    }

    #[test]
    fn m_k_042_beyond_the_last_frequency() {
        for ch in channels() {
            for gain in [0.5, 30.0, 1e4] {
                let edge = ch.dominated_beyond(&ch, gain).unwrap();
                for k in 0..200 {
                    let w = edge * crate::math::exp10(f64::from(k) * 0.02);
                    let (d, n) = ch.sides_at(w);
                    assert!(d.abs() > gain * n.abs(), "{gain} {w}");
                }
                // граница не слишком далека
                let (d, n) = ch.sides_at(edge / 16.0);
                assert!(d.abs() < 100.0 * gain * n.abs(), "{gain} {edge}");
            }
        }
        // 1 + 1/p: степени равны; задержка у старшего члена
        let flat = Channel::new(&[term(&[&[1.0, 1.0]], 0.0)], &[term(&[&[1.0, 0.0]], 0.0)]);
        let flat = flat.unwrap();
        assert_eq!(flat.dominated_beyond(&flat, 1.0), None);
        let d = [term(&[&[1.0, 1.0]], 0.0), term(&[&[2.0, 1.0]], 1.0)];
        let neutral = Channel::new(&[term(&[&[1.0]], 0.0)], &d).unwrap();
        assert!(neutral.dominated_beyond(&neutral, 1.0).is_some_and(f64::is_finite));
        let d = [term(&[&[1.0, 1.0]], 0.0), term(&[&[1.0, 1.0]], 1.0)];
        let neutral = Channel::new(&[term(&[&[1.0]], 0.0)], &d).unwrap();
        assert_eq!(neutral.dominated_beyond(&neutral, 1.0), None);
    }

    /// Старший член вдвое больше суммы остальных — с этой частоты и не раньше
    /// чем вдвое ниже; запаздывающий или общий старший член — отказ.
    #[test]
    fn m_k_043_leading_term_of_the_closed_loop() {
        let one = || term(&[&[1.0]], 0.0);
        let of = |n: &[Term]| Channel::new(n, &[one()]).unwrap().settled_beyond();
        // p³ + 6p² + 40p + 3 + 7e^(−2p)
        let (n, edge) = of(&[term(&[&[1.0, 6.0, 40.0, 3.0]], 0.0), term(&[&[7.0]], 2.0)]).unwrap();
        let twice = |w: f64| 2.0 * (6.0 * w * w + 40.0 * w + 10.0) < w * w * w;
        assert_eq!((n, twice(edge), twice(edge / 2.0)), (3, true, false), "{edge}");
        // отрицательный старший член — по модулю
        assert_eq!(of(&[term(&[&[-1.0, 6.0, 40.0, 10.0]], 0.0)]), Some((3, edge)));
        assert_eq!(of(&[term(&[&[5.0]], 0.0)]).map(|x| x.0), Some(0));
        assert_eq!(of(&[term(&[&[1.0, 1.0]], 2.0), term(&[&[1.0]], 0.0)]), None);
        assert_eq!(of(&[term(&[&[1.0, 1.0]], 0.0), term(&[&[1.0, 0.0]], 2.0)]), None);
        // общая задержка канала
        assert_eq!(of(&[term(&[&[1.0, 1.0]], 2.0)]), None);
    }

    #[test]
    fn m_k_042_zeros_on_the_axis() {
        let make = |n: &[&[f64]], d: &[&[f64]], tau| {
            Channel::new(&[term(n, tau)], &[term(d, 0.0)]).unwrap()
        };
        let pair = [1.0, 0.0, 4.0];
        let zeros = |c: &Channel| c.axis_zeros();
        assert_eq!(zeros(&make(&[&[1.0]], &[&pair, &[1.0, 1.0]], 0.0)), (vec![2.0], vec![]));
        assert_eq!(
            zeros(&make(&[&pair], &[&[1.0, 0.0], &[1.0, 1.0]], 0.0)),
            (vec![0.0], vec![2.0])
        );
        assert_eq!(
            zeros(&make(&[&[1.0, 0.0]], &[&[1.0, 1.0], &[1.0, 2.0]], 0.0)),
            (vec![], vec![0.0])
        );
    }

    /// Ряд у нуля с его границами содержит сторону при всех |q| ≤ 1.
    #[test]
    fn m_k_042_origin_series_enclose_the_sides() {
        let mut list = channels();
        list.push(
            Channel::new(&[term(&[&[2.0, 1.0]], 0.3)], &[term(&[&[1.0, 0.0], &[3.0, 1.0]], 0.0)])
                .unwrap(),
        );
        for ch in list {
            for s in [-3, -5, -20] {
                let [[d, b], _] = ch.origin(&ch, s).unwrap();
                let whole = |o: &OriginSide, h: f64| {
                    let p = Complex::new(0.0, h);
                    o.c.iter().rev().fold(Complex::ZERO, |z, c| z * p + Complex::new(c.0, 0.0))
                };
                for h in [1.0, 0.6, 0.1] {
                    let (x, y) = ch.sides_at(ldexp(h, s));
                    let ratio = x.to_f64() / y.to_f64();
                    let got = whole(&d, h) / whole(&b, h);
                    assert!(
                        (ratio - got).abs() <= 1e-13 * ratio.abs(),
                        "{s} {h}: {ratio:?} {got:?}"
                    );
                }
                assert!(d.tail < 1e-12 && b.tail < 1e-12, "{d:?}");
                assert!(d.c.iter().chain(&b.c).all(|c| c.1 <= 1e-15 * c.0.abs() + 1e-28), "{b:?}");
            }
        }
        // масштаб общий: у второго канала усиление втрое больше
        let gain =
            |k: f64| Channel::new(&[term(&[&[k]], 0.0)], &[term(&[&[1.0, 1.0]], 0.0)]).unwrap();
        let [[d, b], [d3, b3]] = gain(1.0).origin(&gain(3.0), -4).unwrap();
        assert_eq!((d.c[0].0, 3.0 * b.c[0].0), (d3.c[0].0, b3.c[0].0));
        let late = Channel::new(&[term(&[&[1.0]], 4.0)], &[term(&[&[1.0, 1.0]], 0.0)]).unwrap();
        assert!(late.origin(&late, -2).is_none() && late.origin(&late, -3).is_some());
    }

    /// Коэффициенты ряда у нуля против точного счёта в дробях: ошибка не больше
    /// обещанной и там, где слагаемые почти уничтожаются.
    #[test]
    fn m_k_042_origin_coefficients_against_exact_numbers() {
        use crate::poly::{RBig, exact};
        let times = |a: &[RBig], b: &[RBig]| {
            let mut out = vec![RBig::ZERO; a.len() + b.len() - 1];
            for (i, x) in a.iter().enumerate() {
                for (k, y) in b.iter().enumerate() {
                    out[i + k] += x * y;
                }
            }
            out
        };
        // младшие степени — первыми
        let list = |c: &[f64]| c.iter().rev().map(|&x| exact(x)).collect::<Vec<_>>();
        let mut worst = 0.0_f64;
        for i in 1..=300 {
            let x = |k: i32| 0.1 + (f64::from(i * k) * 0.618_033_988_749).fract();
            let factors = [[x(1), x(2)], [x(3), x(5)], [x(7), x(11)]];
            let whole = factors.iter().fold(vec![RBig::ONE], |p, f| times(&p, &list(f)));
            // минус то же, округлённое до f64: остаётся 10⁻¹⁷ доли
            let mut minus: Vec<f64> = whole.iter().rev().map(|c| -c.to_f64().value()).collect();
            // крайние не уничтожаются: по ним канал знает степень и порядок
            minus[0] += 1.0;
            minus[3] += 1.0;
            let sides = [term(&factors.each_ref().map(|f| &f[..]), 0.0), term(&[&minus], 0.0)];
            let ch = Channel::new(&[term(&[&[x(13), 1.0]], 0.0)], &sides).unwrap();
            let [[d, b], _] = ch.origin(&ch, 0).unwrap();
            // общий множитель — степень двойки; его даёт точный числитель
            let scale = exact(b.c[0].0);
            for (k, c) in whole.iter().enumerate() {
                let left = (c + exact(minus[3 - k])) * &scale;
                let far = (left - exact(d.c[k].0)).to_f64().value().abs();
                assert!(far <= d.c[k].1, "{i} {k}: {far:e} {:?}", d.c[k]);
                worst = worst.max(far / d.c[k].1);
            }
        }
        // граница не раздута на порядки: иначе углы не доказывались бы
        assert!(worst > 1e-3, "{worst:e}");
    }

    #[test]
    fn dz_2_mixtures_of_channels() {
        let make = |k: f64, t: f64, tau: f64| {
            Channel::new(&[term(&[&[k]], tau)], &[term(&[&[2.0, 1.0], &[t, 1.0]], 0.0)]).unwrap()
        };
        let (a, b) = (make(3.0, 1.0, 0.5), make(5.0, 9.0, 0.5));
        assert!(a.mixes_to(&b, 0.25, &make(3.5, 3.0, 0.5)));
        for wrong in [make(3.5, 3.1, 0.5), make(3.6, 3.0, 0.5), make(3.5, 3.0, 0.6)] {
            assert!(!a.mixes_to(&b, 0.25, &wrong));
        }
        assert!(!a.mixes_to(&make(5.0, 9.0, 0.6), 0.25, &make(3.5, 3.0, 0.5)));
        assert!(!a.mixes_to(&channels()[2], 0.25, &make(3.5, 3.0, 0.5)));
        assert!(!a.mixes_to(&channels()[0], 0.25, &make(3.5, 3.0, 0.5)));
        // сторона смеси лежит в объединённой дуге: и значение, и производная
        let at = |c: &Channel| c.arcs(0.4, 0.6, true).unwrap();
        let (both, mid) = (at(&a).between(at(&b)), at(&make(3.5, 3.0, 0.5)));
        for (x, y) in [(both.den, mid.den), (both.num, mid.num)] {
            let k = mid.exponent - both.exponent;
            let y = y.scaled(k);
            assert!((y.center - x.center).abs() <= x.blur() && x.swing.abs() > 1e-3, "{x:?} {y:?}");
            let ((sx, ex), (sy, _)) = (x.slope.unwrap(), y.slope.unwrap());
            assert!((sx - sy).abs() <= ex);
        }
        // усиление канала
        let (x, y) = (a.scaled(-2.0).unwrap().at(0.7).unwrap(), a.at(0.7).unwrap());
        let ratio = x.nyquist().unwrap() / y.nyquist().unwrap();
        assert!((ratio - Complex::new(-2.0, 0.0)).abs() < 1e-14);
        assert!(a.scaled(0.0).is_err() && a.scaled(f64::NAN).is_err());
    }

    /// Многочлен совпадает с Im(D·B̄) во всех точках: ошибка в нём сузила бы
    /// диапазон частот, и цикл потерялся бы.
    #[test]
    fn m_k_042_imaginary_part_of_the_ratio() {
        let poly = |c: &[f64]| Bounded::from(&Poly::new(c.to_vec()).unwrap());
        let value = |c: &[f64], w: f64| {
            let p = Complex::new(0.0, w);
            c.iter().fold(Complex::ZERO, |z, &a| z * p + Complex::new(a, 0.0))
        };
        let sides: [(&[f64], &[f64]); 4] = [
            (&[0.25, 1.0, 1.0, 0.0], &[2.0]),
            (&[2.0, -1.0, 3.0, 0.5, 7.0], &[3.0, 5.0]),
            (&[1.5, 0.3, -2.0], &[0.7, -4.0, 1.25]),
            (&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], &[-1.0, 0.5, 2.5, 8.0]),
        ];
        for (d, b) in sides {
            let p = imaginary_part(&poly(d), &poly(b)).unwrap();
            assert_eq!(p.degree(), d.len() + b.len() - 2);
            for w in [0.3, 1.0, 2.7] {
                let want = (value(d, w) * value(b, w).conj()).im;
                let got = p.poly().coeffs().iter().fold(0.0, |s, a| s * w + a.to_f64());
                assert!((got - want).abs() < 1e-11 * (1.0 + want.abs()), "{d:?} {w}: {got} {want}");
                // мажоранта — сумма модулей слагаемых
                let top = p.majorant().iter().fold(0.0, |s, a| s * w + a);
                assert!(top >= want.abs(), "{d:?} {w}");
            }
        }
        // 2(ω − 0,25ω³): коэффициенты и мажоранта
        let p = imaginary_part(&poly(&[0.25, 1.0, 1.0, 0.0]), &poly(&[2.0])).unwrap();
        assert_eq!(p.poly().to_f64().coeffs(), [-0.5, 0.0, 2.0, 0.0]);
        assert_eq!(p.majorant(), [0.5, 0.0, 2.0, 0.0]);
    }

    #[test]
    fn m_k_042_real_ratio_bound() {
        // 2/(p(0,5p + 1)²): вещественно только при ω = 2
        let one =
            |n: &[f64], d: &[&[f64]]| Channel::new(&[term(&[n], 0.0)], &[term(d, 0.0)]).unwrap();
        let ch = one(&[2.0], &[&[1.0, 0.0], &[0.5, 1.0], &[0.5, 1.0]]);
        let Some(RealPlaces::Within(lo, hi)) = ch.real_places() else { panic!() };
        assert!((2.0..20.0).contains(&hi) && (0.2..=2.0).contains(&lo), "{lo} {hi}");
        // K/p² вещественно всюду, K/(p + 1) — нигде
        let places = |d: &[f64]| one(&[2.0], &[d]).real_places();
        assert_eq!(places(&[1.0, 0.0, 0.0]), Some(RealPlaces::Everywhere));
        assert_eq!(places(&[1.0, 1.0]), Some(RealPlaces::Nowhere));
        assert_eq!(channels()[1].real_places(), None);
        // корни −2, −2, 0: ненулевые — 2
        let (lo, hi) = ch.root_scale().unwrap();
        assert!(lo <= 2.0 && 2.0 <= hi && lo > 0.1 && hi < 20.0, "{lo} {hi}");
    }
}
