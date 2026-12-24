//! Углы области поиска, где ω → 0 вместе с N → 0 (М-K-042).
//!
//! У канала с интеграторами D(0) = 0, поэтому D + N·B = 0 выполняется в самом
//! углу: на бесконечной амплитуде реле или на пороге люфта. Делением до угла не
//! дойти. Зато амплитуду можно исключить: из D·B̄ = −N·|B|² получаются два
//! вещественных равенства, X = Re D·B̄ и Y = Im D·B̄. Одно даёт амплитуду, другое
//! превращается в уравнение от одной частоты с множителем из известного отрезка.
//! Если младший член его ряда больше суммы всех остальных, решений ниже этой
//! частоты нет — при любом порядке первой поправки фазы.

use core::f64::consts::PI;

use super::interval::Iv;
use crate::U_DD;
use crate::freq::{Channel, ORIGIN_TERMS, OriginSide};
use crate::math::{exp, exponent, ldexp, ln};
use crate::poly::Bounded;

/// Ряд по h на (0; 1]: коэффициенты-отрезки и граница остатка при h^[`ORIGIN_TERMS`].
#[derive(Clone, Debug)]
struct Series {
    c: Vec<Iv>,
    tail: f64,
}

impl Series {
    fn size(&self) -> f64 {
        self.c.iter().map(|c| c.top()).sum::<f64>() + self.tail
    }

    fn mul(&self, b: &Self) -> Self {
        let mut c = vec![Iv::ZERO; ORIGIN_TERMS];
        let mut tail = self.tail * b.size() + self.size() * b.tail;
        for (i, x) in self.c.iter().enumerate() {
            for (k, y) in b.c.iter().enumerate() {
                let v = x.mul(*y);
                match c.get_mut(i + k) {
                    Some(c) => *c = c.add(v),
                    // h ≤ 1: старшие степени не больше
                    None => tail += v.top(),
                }
            }
        }
        Self { c, tail: tail * (1.0 + 1e-9) }
    }

    fn scale(&self, k: Iv) -> Self {
        let c = self.c.iter().map(|c| c.mul(k)).collect();
        Self { c, tail: self.tail * k.top() * (1.0 + 1e-12) }
    }

    fn add(&self, b: &Self) -> Self {
        let c = self.c.iter().zip(&b.c).map(|(x, y)| x.add(*y)).collect();
        Self { c, tail: (self.tail + b.tail) * (1.0 + 1e-12) }
    }

    /// Участок (lo; hi], на котором ряд не обращается в нуль: один член больше
    /// суммы всех остальных. Если младшие коэффициенты неотличимы от нуля, но и
    /// не нули точно, у самого начала решают они: тогда lo > 0.
    fn quiet(&self) -> Option<(f64, f64)> {
        let known = self.c.iter().position(|c| *c != Iv::ZERO)?;
        let lead = self.c.iter().position(|c| !c.has_zero())?;
        let main = self.c[lead].bottom();
        let above = |h: f64| {
            // остаток стоит при степени, на которой кончаются коэффициенты
            self.c[lead + 1..].iter().rev().fold(self.tail, |s, c| s * h + c.top()) * h
        };
        let below = |h: f64| self.c[known..lead].iter().fold(0.0, |s, c| s / h + c.top()) / h;
        let clear = |h: f64| above(h) + below(h) < main * (1.0 - 1e-9);
        let power = |k: i32| ldexp(1.0, -k);
        let first = (0..900).find(|&k| clear(power(k)))?;
        if known == lead {
            return Some((0.0, power(first)));
        }
        // оба края монотонны: участок сплошной
        let last = (first..900).take_while(|&k| clear(power(k))).last()?;
        Some((power(last), power(first)))
    }
}

/// Частоты, между которыми у всех смесей двух каналов D/B бывает вещественным:
/// там и лежат все решения вещественного N. `None` — у каналов есть запаздывания
/// или граница не видна; `Some(None)` — таких частот нет.
///
/// Y(ω) = Im D·B̄ — многочлен, коэффициенты смеси — отрезки. Положительные корни
/// ограничены отношениями к старшему (и к младшему) члену только тех
/// коэффициентов, у которых бывает другой знак.
pub(super) fn real_range(a: &Channel, b: &Channel) -> Option<Option<Quiet>> {
    if !(a.delay().is_zero() && b.delay().is_zero()) {
        return None;
    }
    let ((ba, da), (bb, db)) = (a.ratio().ok()??, b.ratio().ok()??);
    // по возрастанию степеней, общей длины
    let hull = |x: &Bounded, y: &Bounded| -> Vec<Iv> {
        let n = x.degree().max(y.degree());
        let part = |p: &Bounded, k: usize| {
            let Some(i) = p.degree().checked_sub(k) else { return Iv::ZERO };
            let v = p.poly().coeffs()[i].to_f64();
            let error = p.majorant()[i] * 8.0 * (n + 1) as f64 * U_DD + f64::EPSILON * v.abs();
            if v == 0.0 && error == 0.0 { Iv::ZERO } else { Iv::around(v, error) }
        };
        (0..=n).map(|k| part(x, k).hull(part(y, k))).collect()
    };
    let (d, b) = (hull(&da, &db), hull(&ba, &bb));
    let mut y = vec![Iv::ZERO; d.len() + b.len()];
    for (i, x) in d.iter().enumerate() {
        for (k, z) in b.iter().enumerate() {
            let v = x.mul(*z);
            match (i as i32 - k as i32).rem_euclid(4) {
                1 => y[i + k] = y[i + k].add(v),
                3 => y[i + k] = y[i + k].sub(v),
                _ => {}
            }
        }
    }
    let first = y.iter().position(|c| *c != Iv::ZERO)?;
    let last = y.iter().rposition(|c| *c != Iv::ZERO)?;
    if y[first].has_zero() || y[last].has_zero() {
        return None;
    }
    // степень 1/|k − end| отношения встречных коэффициентов к крайнему
    let bound = |end: usize| {
        let against = |c: &Iv| if y[end].lo > 0.0 { -c.lo } else { c.hi };
        let one = |k: usize| {
            let c = against(&y[k]);
            let power = k.abs_diff(end) as f64;
            (k != end && c > 0.0).then(|| (ln(c) - ln(y[end].bottom())) / power)
        };
        (first..=last).filter_map(one).fold(f64::NEG_INFINITY, f64::max)
    };
    let (low, high) = (0.5 * exp(-bound(first)), 2.0 * exp(bound(last)));
    let pad = 1e-9;
    Some(
        (low * (1.0 - pad) <= high * (1.0 + pad))
            .then_some((low * (1.0 - pad), high * (1.0 + pad))),
    )
}

/// Участок частот (lo; hi], рад/с.
pub(super) type Quiet = (f64, f64);

/// X, Y и |B|² у начала координат как ряды по h = ω/2ˢ.
pub(super) struct Origin {
    x: Series,
    y: Series,
    square: Series,
    /// 2ˢ, рад/с.
    unit: f64,
}

/// Коэффициенты смеси двух сторон.
fn hull(a: &OriginSide, b: &OriginSide) -> Series {
    let part = |&(v, e): &(f64, f64)| {
        if v == 0.0 && e == 0.0 { Iv::ZERO } else { Iv::around(v, e) }
    };
    let c = a.c.iter().zip(&b.c).map(|(x, y)| part(x).hull(part(y))).collect();
    Series { c, tail: a.tail.max(b.tail) }
}

/// Вещественная и мнимая части P(jh)·Q̄(jh): слагаемые p_i·q_k·j^(i−k)·h^(i+k).
fn product(p: &Series, q: &Series) -> [Series; 2] {
    let zero = || vec![Iv::ZERO; ORIGIN_TERMS];
    let (mut re, mut im) = (zero(), zero());
    let mut tail = p.tail * q.size() + p.size() * q.tail;
    for (i, x) in p.c.iter().enumerate() {
        for (k, y) in q.c.iter().enumerate() {
            let v = x.mul(*y);
            let turns = (i as i32 - k as i32).rem_euclid(4);
            let v = if turns >= 2 { v.neg() } else { v };
            let part = if turns % 2 == 0 { &mut re } else { &mut im };
            match part.get_mut(i + k) {
                Some(c) => *c = c.add(v),
                None => tail += v.top(),
            }
        }
    }
    let tail = tail * (1.0 + 1e-9);
    [Series { c: re, tail }, Series { c: im, tail }]
}

/// Отрезок Λ для [`Origin::threshold`] при σ ≤ `sigma` ≤ ¼.
fn threshold_factor(k: f64, sigma: f64) -> Iv {
    // φ = 4·asin√σ, θ = 6(φ − sin φ)/(4√σ)³; 1 ≤ asin(x)/x ≤ 1 + 0,19x² при
    // x ≤ ½ и φ³/6·(1 − φ²/20) ≤ φ − sin φ ≤ φ³/6
    let stretch = 1.0 + 0.19 * sigma;
    let angle = 16.0 * sigma * stretch * stretch;
    let theta = Iv::new(1.0 - angle / 20.0, stretch * stretch * stretch).padded();
    let left = 1.0 - sigma;
    let fade = Iv::new(1.0, 1.0 / (left * left * left)).padded();
    let factor = Iv::point(4.0 * PI / (9.0 * k)).padded();
    theta.mul(theta).mul(fade).mul(factor)
}

impl Origin {
    /// Ряды для всех смесей двух каналов (у одного — он сам дважды); `scale` —
    /// частота, около которой стороны ещё ведут себя как младшие члены.
    pub(super) fn new(a: &Channel, b: &Channel, scale: f64) -> Option<Self> {
        let s = exponent(scale)?;
        let [[da, ba], [db, bb]] = a.origin(b, s)?;
        let (d, b) = (hull(&da, &db), hull(&ba, &bb));
        let [x, y] = product(&d, &b);
        let [square, _] = product(&b, &b);
        Some(Self { x, y, square, unit: ldexp(1.0, s) })
    }

    fn range(&self, series: &Series) -> Option<Quiet> {
        series.quiet().map(|(lo, hi)| (lo * self.unit, hi * self.unit))
    }

    /// Частоты, на которых D/B не бывает вещественным: у вещественного N решений
    /// там нет ни при какой амплитуде.
    pub(super) fn never_real(&self) -> Option<Quiet> {
        self.range(&self.y)
    }

    /// Частоты, на которых нет решений с N = t(ρ + j·square·t), ρ из отрезка:
    /// Y·|B|²·ρ² + square·X² = 0.
    pub(super) fn far_end(&self, rho: Iv, square: f64) -> Option<Quiet> {
        self.range(&self.far_series(rho, square))
    }

    fn far_series(&self, rho: Iv, square: f64) -> Series {
        let phase = self.y.mul(&self.square).scale(rho.mul(rho));
        phase.add(&self.x.mul(&self.x).scale(Iv::point(square).padded()))
    }

    /// То же у порога люфта с наклоном k, σ = 1 − a_N/a ≤ `sigma`:
    /// X²·|B|² = Λ·Y³, Λ = 4π/(9k)·θ²/(1 − σ)³, где θ(σ) → 1 — отношение Re N к
    /// ведущему члену 16k/(3π)·σ^(3/2).
    pub(super) fn threshold(&self, k: f64, sigma: f64) -> Option<Quiet> {
        self.range(&self.threshold_series(threshold_factor(k, sigma)))
    }

    fn threshold_series(&self, lambda: Iv) -> Series {
        let cube = self.y.mul(&self.y).mul(&self.y).scale(lambda.neg());
        self.x.mul(&self.x).mul(&self.square).add(&cube)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Poly;
    use crate::complex::Complex;
    use crate::freq::Term;

    fn channel(num: &[&[f64]], den: &[&[f64]], tau: f64) -> Channel {
        let poly = |c: &&[f64]| Bounded::from(&Poly::new(c.to_vec()).unwrap());
        let term = |f: &[&[f64]], tau: f64| Term::new(f.iter().map(poly).collect(), tau.into());
        Channel::new(&[term(num, tau).unwrap()], &[term(den, 0.0).unwrap()]).unwrap()
    }

    fn origin(ch: &Channel) -> Origin {
        Origin::new(ch, ch, 0.01).unwrap()
    }

    #[test]
    fn quiet_part_of_a_series() {
        let series = |c: &[f64], tail: f64| {
            let c = c.iter().map(|&x| if x == 0.0 { Iv::ZERO } else { Iv::point(x) });
            let c: Vec<_> = c.chain(core::iter::repeat(Iv::ZERO)).take(ORIGIN_TERMS).collect();
            Series { c, tail }
        };
        assert_eq!(series(&[0.0, 0.0, 1.0, -3.0], 0.0).quiet(), Some((0.0, 0.25)));
        assert_eq!(series(&[0.0, 1.0, 0.5], 0.0).quiet(), Some((0.0, 1.0)));
        // остаток стоит при h^32: на единице он решает, на половине — нет
        assert_eq!(series(&[1.0], 2.0).quiet(), Some((0.0, 0.5)));
        assert_eq!(series(&[], 0.0).quiet(), None);
        let mut lost = series(&[0.0, 1.0], 0.0);
        lost.c[1] = Iv::new(-1e-30, 1.0);
        assert_eq!(lost.quiet(), None);
        // младший коэффициент — 2⁻²⁰ неизвестного знака: ниже 2⁻¹⁹ решает он
        let mut lost = series(&[0.0, 0.0, 1.0, 1.0], 0.0);
        lost.c[1] = Iv::new(-ldexp(1.0, -20), ldexp(1.0, -20));
        assert_eq!(lost.quiet(), Some((ldexp(1.0, -19), 0.5)));
        // (1 + h)(1 − h) = 1 − h²
        let p = series(&[1.0, 1.0], 0.0).mul(&series(&[1.0, -1.0], 0.0));
        assert!(p.c[0].contains(1.0) && p.c[1].contains(0.0) && p.c[2].contains(-1.0));
        assert!(p.c[1].top() < 1e-15 && p.tail < 1e-300);
        // старшие степени уходят в остаток
        let mut top = vec![0.0; ORIGIN_TERMS];
        top[ORIGIN_TERMS - 1] = 3.0;
        let q = series(&top, 0.0).mul(&series(&[0.0, 2.0], 0.5));
        assert!(q.tail >= 7.5 && q.tail < 7.6, "{q:?}");
    }

    #[test]
    fn m_k_042_real_ratio_near_the_origin() {
        // e^(−p)/(p + 1): вещественно впервые при ω = 2,0288
        let ch = channel(&[&[1.0]], &[&[1.0, 1.0]], 1.0);
        let quiet = Origin::new(&ch, &ch, 0.4).unwrap().never_real().unwrap();
        assert!(quiet.0 == 0.0 && (0.05..2.0288).contains(&quiet.1), "{quiet:?}");
        // K/p² вещественно везде: ряда Y нет
        assert_eq!(origin(&channel(&[&[1.0]], &[&[1.0, 0.0, 0.0]], 0.0)).never_real(), None);
        // смесь усилений разных знаков: ведущий член проходит ноль
        let gain = |k: f64| channel(&[&[k]], &[&[1.0, 0.0], &[1.0, 1.0]], 0.0);
        assert!(Origin::new(&gain(1.0), &gain(3.0), 0.01).unwrap().never_real().is_some());
        assert!(Origin::new(&gain(-1.0), &gain(3.0), 0.01).unwrap().never_real().is_none());
    }

    #[test]
    fn m_k_042_real_range_of_a_family() {
        let range = |a: &Channel, b: &Channel| real_range(a, b);
        let int: &[f64] = &[1.0, 0.0];
        let ch = |k: f64, t: f64| channel(&[&[k]], &[int, &[t, 1.0], &[1.5, 1.0]], 0.0);
        // Im = K(ω − 1,5t·ω³): корень ω = 1/√(1,5t)
        for (a, b) in [(ch(1.0, 2.2), ch(1.0, 2.2)), (ch(1.0, 2.0), ch(1.5, 3.0))] {
            let (lo, hi) = range(&a, &b).unwrap().unwrap();
            for t in [2.0, 2.2, 3.0_f64] {
                let w = 1.0 / (1.5 * t).sqrt();
                assert!(lo < w && w < hi && hi < 8.0 * w && lo > w / 8.0, "{lo} {hi} {w}");
            }
        }
        // встречных коэффициентов нет — и частот нет
        let lead = |k: f64| channel(&[&[k], &[3.0, 1.0]], &[int, int, &[1.5, 1.0]], 0.0);
        assert_eq!(range(&lead(1.0), &lead(1.5)), Some(None));
        assert_eq!(range(&lead(1.0), &lead(9.0)), None);
        assert_eq!(range(&ch(-1.0, 1.0), &ch(1.0, 1.0)), None);
        // K/p²: Y ≡ 0; запаздывание
        let square = channel(&[&[2.0]], &[int, int], 0.0);
        assert_eq!(range(&square, &square), None);
        let late = channel(&[&[2.0]], &[int], 0.5);
        assert_eq!(range(&late, &late), None);
    }

    /// Ниже найденной частоты решений нет, а самое медленное решение — выше.
    #[test]
    fn m_k_042_corners_stay_below_the_cycles() {
        // двойной интегратор: a = 14530, ω = 2,41·10⁻³ у опережающего реле
        let ch = channel(&[&[0.33166684578153527]], &[&[0.0423058779029374, 1.0, 0.0, 0.0]], 0.0);
        let whole = 0.8 / PI;
        let edge = 1.4821446986803481 - 1e-4;
        let quiet = origin(&ch).far_end(Iv::new(0.8 * whole, whole), whole * edge).unwrap();
        assert!(quiet.0 == 0.0 && (1e-5..2.41e-3).contains(&quiet.1), "{quiet:?}");
        // первая поправка фазы — ноль: Σ нулей = Σ полюсов; цикл ω = 9,9288·10⁻⁶
        let num: [&[f64]; 3] = [&[1.0, 1.0]; 3];
        let den: [&[f64]; 4] = [&[1.0, 0.0], &[1.0, 0.0], &[0.01, 1.0], &[2.99, 1.0]];
        let ch = channel(&num, &den, 0.0);
        let whole = 4.0 / PI;
        let o = origin(&ch);
        let quiet = o.far_end(Iv::new(0.8 * whole, whole), -whole * 1e-4).unwrap();
        // 0,01 + 2,99 − 3 в f64 неотличимо от нуля: у самого начала решает оно
        assert!(quiet.0 < 1e-9 && (1e-8..9.9288e-6).contains(&quiet.1), "{quiet:?}");
        // люфт с интегратором: σ = 1,1·10⁻⁷ при ω = 3,86·10⁻⁵
        let ch = channel(&[&[165.0]], &[&[1.0, 0.0], &[10.0, 1.0]], 1.7);
        let quiet = origin(&ch).threshold(1.6, 1.0 / 16.0).unwrap();
        assert!(quiet.0 == 0.0 && (1e-7..3.86e-5).contains(&quiet.1), "{quiet:?}");
    }

    /// Ведущий член Re N у порога люфта: отрезок θ его содержит.
    #[test]
    fn m_k_042_backlash_near_the_threshold() {
        use crate::harmonic::Describing;
        use crate::nonlin::{MAX_PARAMS, Nonlinearity};
        let mut p = [0.0; MAX_PARAMS];
        p[..2].copy_from_slice(&[2.5, 0.4]);
        let n = Describing::new(&Nonlinearity::new(11, p).unwrap()).unwrap();
        for sigma in [1e-6, 1e-3, 0.02, 1.0 / 16.0] {
            let z = n.at(0.4 / (1.0 - sigma)).unwrap();
            let theta = z.re / (2.5 * 16.0 / (3.0 * PI) * sigma * sigma.sqrt());
            let stretch = 1.0 + 0.19 * sigma;
            let low = 1.0 - 16.0 * sigma * stretch * stretch / 20.0;
            assert!(theta >= low - 1e-8 && theta <= stretch * stretch * stretch + 1e-8, "{theta}");
            assert!((z.im + 10.0 / PI * sigma * (1.0 - sigma)).abs() < 1e-15);
        }
    }

    /// Уравнения без амплитуды верны вместе со знаками: на настоящем цикле ряд
    /// обращается в нуль, а его слагаемые — нет.
    #[test]
    fn m_k_042_corner_equations_vanish_at_a_cycle() {
        use crate::harmonic::{Describing, cycles};
        use crate::nonlin::{MAX_PARAMS, Nonlinearity};
        let law = |kind: u8, q: [f64; 2]| {
            let mut p = [0.0; MAX_PARAMS];
            p[..2].copy_from_slice(&q);
            Describing::new(&Nonlinearity::new(kind, p).unwrap()).unwrap()
        };
        let slowest = |ch: &Channel, law: &Describing| {
            let r = cycles(ch, law, 100.0, &()).unwrap();
            r.found.into_iter().min_by(|a, b| a.omega.total_cmp(&b.omega)).unwrap()
        };
        let at = |s: &Series, h: f64| s.c.iter().rev().fold(0.0, |v, c| v * h + c.middle());
        let vanishes = |s: &Series, part: &Series, h: f64| {
            let (v, size) = (at(s, h), at(part, h).abs());
            assert!(size > 0.0 && v.abs() < 1e-6 * size, "{v:e} {size:e}");
        };
        // опережающее реле, двойной интегратор: Im N > 0
        let ch = channel(&[&[0.33166684578153527]], &[&[0.0423058779029374, 1.0, 0.0, 0.0]], 0.0);
        let c = slowest(&ch, &law(4, [0.2, 1.4821446986803481]));
        let o = origin(&ch);
        let (rho, square) = (c.gain.re * c.amplitude, c.gain.im * c.amplitude * c.amplitude);
        let own = o.x.mul(&o.x).scale(Iv::point(square));
        vanishes(&o.far_series(Iv::point(rho), square), &own, c.omega / o.unit);
        // люфт с интегратором у порога
        let ch = channel(&[&[30.0]], &[&[1.0, 0.0], &[10.0, 1.0]], 1.7);
        let c = slowest(&ch, &law(11, [1.6, 0.02]));
        let o = origin(&ch);
        let sigma = 1.0 - 0.02 / c.amplitude;
        let theta = c.gain.re / (1.6 * 16.0 / (3.0 * PI) * sigma * sigma.sqrt());
        let left = 1.0 - sigma;
        let lambda = 4.0 * PI / (9.0 * 1.6) * theta * theta / (left * left * left);
        let own = o.x.mul(&o.x).mul(&o.square);
        vanishes(&o.threshold_series(Iv::point(lambda)), &own, c.omega / o.unit);
    }

    /// Числа от −1 до 1 по порядку, одни и те же в каждом прогоне.
    struct Random(u64);

    impl Random {
        fn unit(&mut self) -> f64 {
            // SplitMix64
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 52) as f64 - 1.0
        }

        /// Ряд, у которого часть коэффициентов — точные нули, часть — точки.
        fn series(&mut self) -> Series {
            let c = |r: &mut Self| match (r.unit() * 3.0) as i32 {
                0 => Iv::ZERO,
                1 => Iv::point(r.unit()),
                _ => Iv::around(r.unit(), 0.1 * r.unit().abs()),
            };
            let c = (0..ORIGIN_TERMS).map(|_| c(self)).collect();
            Series { c, tail: 2.0 * self.unit().abs() }
        }

        /// Одна из функций, которые ряд описывает, в точке h: коэффициенты — из
        /// отрезков, остаток — любого направления; `turn` — множитель при h.
        fn sample(&mut self, s: &Series, h: f64, turn: Complex) -> Complex {
            let p = turn * h;
            let rest =
                [Complex::new(1.0, 0.0), Complex::new(0.0, 1.0)][(self.unit() > 0.0) as usize];
            let rest = if turn.im == 0.0 { Complex::ONE } else { rest };
            let rest = rest * (s.tail * self.unit().signum());
            s.c.iter().rev().fold(rest, |z, c| {
                let x = 0.5 * self.unit() + 0.5;
                z * p + Complex::new(c.lo + (c.hi - c.lo) * x, 0.0)
            })
        }
    }

    /// Значение не дальше от ряда, чем он обещает.
    fn holds(s: &Series, h: f64, value: f64) {
        let ends =
            s.c.iter().rev().fold((-s.tail, s.tail), |(lo, hi), c| (lo * h + c.lo, hi * h + c.hi));
        let slack = 1e-13 * s.size();
        assert!(ends.0 - slack <= value && value <= ends.1 + slack, "{h}: {value} {ends:?}");
    }

    /// Действия над рядами содержат то же действие над любыми функциями из них —
    /// вместе с остатками и отброшенными степенями (R-5.6b-12).
    #[test]
    fn m_k_042_series_operations_enclose() {
        let mut r = Random(1);
        let real = Complex::ONE;
        for round in 0..400 {
            let (a, b) = (r.series(), r.series());
            let h = if round % 2 == 0 { 1.0 } else { 0.5 + 0.5 * r.unit().abs() };
            let k = Iv::around(r.unit(), 0.2);
            let (x, y) = (r.sample(&a, h, real).re, r.sample(&b, h, real).re);
            holds(&a.mul(&b), h, x * y);
            holds(&a.add(&b), h, x + y);
            holds(&a.scale(k), h, x * k.hi);
            // P(jh)·Q̄(jh)
            let j = Complex::new(0.0, 1.0);
            let z = r.sample(&a, h, j) * r.sample(&b, h, j).conj();
            let [re, im] = product(&a, &b);
            holds(&re, h, z.re);
            holds(&im, h, z.im);
        }
    }

    /// Смесь двух сторон лежит в их общей оболочке: коэффициенты с ошибками и
    /// остатки обоих концов.
    #[test]
    fn m_k_042_hull_encloses_every_mixture() {
        let mut r = Random(2);
        for _ in 0..200 {
            let mut side = || {
                let c = (0..ORIGIN_TERMS)
                    .map(|i| if i == 3 { (0.0, 0.0) } else { (r.unit(), 0.05 * r.unit().abs()) });
                OriginSide { c: c.collect(), tail: r.unit().abs() }
            };
            let (a, b) = (side(), side());
            let s = hull(&a, &b);
            assert_eq!(s.c[3], Iv::ZERO);
            for m in [0.0, 0.3, 1.0] {
                let mix = |x: f64, y: f64| (1.0 - m) * x + m * y;
                for (i, c) in s.c.iter().enumerate() {
                    let ((v, e), (w, f)) = (a.c[i], b.c[i]);
                    for sign in [-1.0, 1.0] {
                        let x = mix(v + sign * e, w + sign * f);
                        assert!(c.lo - 1e-15 <= x && x <= c.hi + 1e-15, "{i} {m}: {x} {c:?}");
                    }
                }
                assert!(s.tail >= mix(a.tail, b.tail) - 1e-15);
            }
        }
    }

    /// Множители, с которыми углы считаются, верны для самого N во всём угле:
    /// ρ и κ у реле, Λ у порога люфта.
    #[test]
    fn m_k_042_corner_factors_enclose_the_law() {
        use crate::harmonic::Describing;
        use crate::nonlin::{MAX_PARAMS, Nonlinearity};
        let mut corners = 0;
        let laws: [(u8, &[f64]); 8] = [
            (2, &[2.1, 1.8, 1.8]),
            (3, &[1.3, 0.0]),
            (3, &[0.4, 0.7]),
            (4, &[1.0, 0.5]),
            (5, &[2.0, 0.3, 0.9]),
            (5, &[2.0, 1000.0, 1000.0]),
            (6, &[2.0, 0.3, 0.9]),
            (11, &[1.6, 0.02]),
        ];
        for (kind, q) in laws {
            let mut p = [0.0; MAX_PARAMS];
            p[..q.len()].copy_from_slice(q);
            let law = Describing::new(&Nonlinearity::new(kind, p).unwrap()).unwrap();
            for piece in law.pieces() {
                let part = |i: i32| f64::from(i) / 50.0;
                if let Some((t, rho, square)) = piece.far_corner() {
                    corners += 1;
                    for i in 1..=50 {
                        let x = t.hi * part(i);
                        let n = law.at(1.0 / x).unwrap();
                        assert!(rho.contains(n.re / x), "{kind} {x}: {:?} {rho:?}", n.re / x);
                        assert!((n.im / (x * x) - square).abs() <= 1e-12 * square.abs());
                    }
                }
                if let Some((t, k, sigma)) = piece.threshold_corner() {
                    corners += 1;
                    assert!(sigma <= 0.25 && t.lo >= piece.hi * (1.0 - sigma));
                    let factor = threshold_factor(k, sigma);
                    for i in 1..=50 {
                        // Λ = Re²N/|Im N|³ при |B| = 1
                        let s = sigma * part(i);
                        let n = law.at(1.0 / (piece.hi * (1.0 - s))).unwrap();
                        let x = n.re * n.re / (-n.im * n.im * n.im);
                        assert!(factor.contains(x), "{s}: {x} {factor:?}");
                    }
                }
            }
        }
        assert_eq!(corners, 8);
    }
}
