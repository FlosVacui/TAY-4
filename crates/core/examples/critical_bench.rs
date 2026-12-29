//! Время поиска пересечений оси по готовым корням: медиана 9 прогонов, мс.
//!
//! `cargo run --release --example critical_bench [--features parallel]`. Вход —
//! D = ∏(Tᵢp + 1) + K, порядок 10, сетка с шагом 0,005 и сетка М-K-020.
// Время читает пример, не ядро.
#![allow(
    clippy::unwrap_used,
    clippy::print_stdout,
    clippy::disallowed_types,
    clippy::disallowed_methods
)]

use std::hint::black_box;
use std::time::Instant;

use tay4_core::math::{cos, exp10, pow, sin};
use tay4_core::quality::{LocusNode, RootPoint, critical};
use tay4_core::routh::NodePoly;
use tay4_core::{Complex, Error, Poly};

const ORDER: u32 = 10;

/// (p + 1)ⁿ + K: корни −1 + ⁿ√(−K) известны точно.
fn node(k: f64) -> LocusNode {
    let r = pow(k, 1.0 / f64::from(ORDER));
    let point = |i: u32| {
        let a = core::f64::consts::PI * f64::from(2 * i + 1) / f64::from(ORDER);
        let z = Complex::new(r * cos(a) - 1.0, r * sin(a));
        RootPoint { z, radius: 1e-13, multiplicity: 1, doubtful: false }
    };
    LocusNode { value: k, roots: (0..ORDER).map(point).collect() }
}

fn main() {
    let mut one = vec![1.0];
    for _ in 0..ORDER {
        let mut next = one.clone();
        next.push(0.0);
        for (i, c) in one.iter().enumerate() {
            next[i + 1] += c;
        }
        one = next;
    }
    let system = |k: f64| {
        let mut c = one.clone();
        c[ORDER as usize] += k;
        Ok::<_, Error>(NodePoly::Poly((&Poly::new(c)?).into()))
    };
    let even: Vec<f64> = (1..=10_000).map(|i| 0.005 * f64::from(i)).collect();
    let by_gain: Vec<f64> = (0..400).map(|i| exp10(-3.0 + 6.0 * f64::from(i) / 399.0)).collect();
    for (name, grid) in [("10 000 узлов", even), ("М-K-020", by_gain)] {
        let nodes: Vec<LocusNode> = grid.into_iter().map(node).collect();
        let mut times: Vec<f64> = (0..9)
            .map(|_| {
                let start = Instant::now();
                black_box(critical(&nodes, system, &()).unwrap());
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        times.sort_by(f64::total_cmp);
        let q = critical(&nodes, system, &()).unwrap();
        println!(
            "{name}: {:.2} мс, событий {}, не решено {}",
            times[4],
            q.events.len(),
            q.unresolved.len()
        );
    }
}
