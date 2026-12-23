//! Контрольные величины ядра для сверки с оракулом mpmath.
//!
//! Каждая строка — `вид поля…`; f64 записаны битами в hex, поэтому обе стороны
//! берут один и тот же вход (правило Э-5 `tolerances.md`). Читает
//! `crates/core/scripts/oracle_check.py`.
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use tay4_core::axis::nice_ticks;
use tay4_core::math::{exp10, ldexp};
use tay4_core::pade::{PadeOrder, pade_fraction, phase_error};
use tay4_core::poly::JwPoly;
use tay4_core::spline::decade_table;
use tay4_core::{Bounded, Dd, Poly};

/// Линейный конгруэнтный генератор: входы — десятичные дроби из трёх цифр.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 =
            self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
    fn milli(&mut self, from: u64, to: u64) -> f64 {
        (from + self.below(to - from)) as f64 / 1000.0
    }
}

fn hex(v: impl IntoIterator<Item = f64>) -> String {
    v.into_iter().map(|x| format!("{:016x}", x.to_bits())).collect::<Vec<_>>().join(",")
}

fn words(v: &[Dd]) -> String {
    hex(v.iter().flat_map(|x| [x.hi(), x.lo()]))
}

fn bounded(c: &[f64]) -> Bounded {
    (&Poly::new(c.to_vec()).unwrap()).into()
}

/// Система a + b, где a и b — произведения множителей (Tp + 1) и K, оба с
/// дробью Паде: так собираются знаменатель и числитель петли.
fn system(gains: [f64; 2], lags: [&[f64]; 2], order: PadeOrder, tau: f64) {
    let pade = pade_fraction(order, tau).unwrap();
    let mut parts = Vec::new();
    for ((k, t), q) in gains.iter().zip(lags).zip([pade.den, pade.num]) {
        let start = bounded(&[*k]);
        let p = t.iter().fold(start, |p, &t| p.mul(&bounded(&[t, 1.0])).unwrap());
        parts.push(p.mul(&q.into()).unwrap());
    }
    let d = parts[0].add(&parts[1]).unwrap();
    println!(
        "poly {} {} {} {} {} {} {}",
        hex(gains),
        hex(lags[0].iter().copied()),
        hex(lags[1].iter().copied()),
        order.order(),
        hex([tau]),
        words(d.poly().coeffs()),
        hex(d.majorant().iter().copied())
    );
    let jw = JwPoly::from(d.poly());
    for i in -4..=4 {
        let w = exp10(f64::from(i) / 2.0);
        let z = jw.at(w).unwrap();
        println!("jw {} {} {}", hex([w]), words(&[z.mantissa().re, z.mantissa().im]), z.exponent());
    }
}

fn main() {
    let mut r = Rng(51);
    for i in 0..60 {
        let count = 1 + r.below(if i < 50 { 9 } else { 45 });
        let a: Vec<f64> = (0..count).map(|_| r.milli(20, 3000)).collect();
        let b: Vec<f64> = (0..r.below(count)).map(|_| r.milli(20, 3000)).collect();
        let gains = [1.0, r.milli(10, 9000)];
        system(gains, [&a, &b], PadeOrder::ALL[i % 5], r.milli(10, 2000));
    }
    for order in PadeOrder::ALL {
        for i in 1..=40 {
            let x = f64::from(i) * 0.41;
            println!(
                "phase {} {} {}",
                order.order(),
                hex([x]),
                hex([phase_error(order, x).unwrap()])
            );
        }
    }
    for q in [45, 100, 200, 266] {
        println!("decade {q} {}", hex(decade_table(q).unwrap()));
    }
    for _ in 0..4000 {
        let scale = exp10(r.below(24) as f64 - 12.0);
        let a = (r.milli(0, 20_000) - 10.0) * scale;
        let width = r.milli(1, 20_000) * ldexp(1.0, r.below(20) as i32 - 10) * scale;
        let n = 1 + r.below(12) as u32;
        let t = nice_ticks(a, a + width, n).unwrap();
        let labels: Vec<_> = t.labels().collect();
        println!(
            "ticks {} {n} {} {} {}",
            hex([a, a + width]),
            hex([t.step()]),
            t.first_index(),
            labels.join(",")
        );
    }
}
