//! Перебор ревью RV-5.6a-1: синусы через историю и пороги у
//! вершины синуса, с верными сведениями от системы и с ложными. Код возврата 1 —
//! есть молча неверный ответ.
//!
//!     cargo run --release --example ode_sweep
// Границы случайных чисел — как у ревьюера, поэтому 6,28, а не 2π.
#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::approx_constant)]

#[path = "support/ode_systems.rs"]
mod systems;

use core::f64::consts::{PI, TAU};
use std::process::ExitCode;

use systems::{grid, none};
use tay4_core::math::{cos, exp, ln, sin};
use tay4_core::ode::{
    Delay, Delays, Direction, Dopri5, Events, Kind, Options, Point, Probe, Surface, System,
    TimeLaw, Trajectory,
};

/// `SplitMix64`.
struct Rng(u64);

impl Rng {
    fn uniform(&mut self, a: f64, b: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        a + (b - a) * ((z ^ (z >> 31)) >> 11) as f64 / 9_007_199_254_740_992.0
    }
    fn log(&mut self, a: f64, b: f64) -> f64 {
        exp(self.uniform(ln(a), ln(b)))
    }
}

/// y′ = sin(ω(t − τ) + φ), синус приходит через историю.
struct Replayed {
    w: f64,
    phase: f64,
    delay: [Delay; 1],
    law: TimeLaw,
}

impl System for Replayed {
    type Mode = ();
    none!(jumps switch events outputs);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, at: &Point<'_, ()>, dy: &mut [f64]) {
        dy[0] = at.delayed[0];
    }
    fn time_law(&self, (): &()) -> TimeLaw {
        self.law
    }
    fn delays(&self) -> Option<&dyn Delays<()>> {
        Some(self)
    }
}

impl Delays<()> for Replayed {
    fn inputs(&self) -> &[Delay] {
        &self.delay
    }
    fn signals(&self) -> usize {
        1
    }
    fn record(&self, at: &Point<'_, ()>, out: &mut [f64]) {
        out[0] = sin(self.w * at.t + self.phase);
    }
}

/// Порог для sin(ωt + φ).
struct Peak {
    w: f64,
    phase: f64,
    level: f64,
    fifth: f64,
}

impl System for Peak {
    type Mode = ();
    none!(jumps switch delays outputs);
    fn dim(&self) -> usize {
        0
    }
    fn rhs(&self, _: &Point<'_, ()>, _: &mut [f64]) {}
    fn time_law(&self, (): &()) -> TimeLaw {
        TimeLaw::Harmonic(self.w)
    }
    fn events(&self) -> Option<&dyn Events<()>> {
        Some(self)
    }
}

impl Events<()> for Peak {
    fn guards(&self) -> usize {
        1
    }
    fn guard(&self, at: &Point<'_, ()>, out: &mut [f64]) {
        out[0] = sin(self.w * at.t + self.phase);
    }
    fn guard_fifth(&self, _: usize, _: f64, _: f64, (): &()) -> f64 {
        self.fifth
    }
    fn noise(&self, _: usize, _: &Probe<'_, ()>) -> f64 {
        0.0
    }
    fn surfaces(&self, (): &(), out: &mut Vec<Surface>) {
        out.push(Surface { id: 0, guard: 0, level: self.level, direction: Direction::Up });
    }
}

fn sines(count: usize, honest: bool) -> usize {
    let mut r = Rng(77);
    let (mut gross, mut refused, mut worst) = (0, 0, 0.0_f64);
    for i in 0..count {
        let (w, t) = (r.log(0.3, 100.0), r.log(0.5, 20.0));
        let n = [1, 1, 5, 5, 20][i % 5];
        let (tau, phase) = (r.log(0.05, 10.0).min(0.6 * t), r.uniform(0.0, 6.28));
        let law = if honest { TimeLaw::Harmonic(w) } else { TimeLaw::Polynomial };
        let delay = [Delay { signal: 0, tau, direct: false }];
        let system = Replayed { w, phase, delay, law };
        let mut s = Dopri5::new(system, 0.0, &[0.0], (), Options::default()).unwrap();
        if s.run(&grid(0.0, t, n), &(), &mut ()).is_err() {
            refused += 1;
            continue;
        }
        let want = (cos(phase) - cos(w * (t - tau) + phase)) / w;
        let e = (s.state()[0] - want).abs() * w / 2.0;
        worst = worst.max(e);
        gross += usize::from(e > 1e-3);
    }
    println!(
        "синус через историю, частота объявлена: {honest}. Случаев {count}, отказов {refused}, \
              ошибок больше 0,1 % размаха {gross}, худшая {worst:.1e}"
    );
    gross
}

fn peaks(count: usize, honest: bool) -> usize {
    let (mut r, mut missed) = (Rng(5), 0);
    for i in 0..count {
        let (w, level) = (r.log(0.3, 30.0), 1.0 - r.log(1e-7, 1e-2));
        let (phase, t) = (r.uniform(0.0, 6.28), 8.0);
        let mut out = Trajectory::new();
        let fifth = if honest { w * w * w * w * w } else { 0.0 };
        let system = Peak { w, phase, level, fifth };
        let mut s = Dopri5::new(system, 0.0, &[], (), Options::default()).unwrap();
        s.run(&grid(0.0, t, [3, 10, 40][i % 3]), &(), &mut out).unwrap();
        let got = out.events.iter().filter(|e| matches!(e.kind, Kind::Cross(_))).count();
        // arcsin L через косинус малого угла: 1 − L = 2·sin²(δ/2).
        let mut angle = (2.0 * (1.0 - level)).sqrt();
        for _ in 0..4 {
            angle += (cos(angle) - level) / sin(angle);
        }
        let first = PI / 2.0 - angle - phase;
        let want = (0..200)
            .map(|k| (first + TAU * f64::from(k)) / w)
            .filter(|&q| q > 1e-9 && q < t - 1e-9)
            .count()
            + usize::from(sin(phase) > level);
        missed += usize::from(got < want);
    }
    println!(
        "порог у вершины синуса, граница производной названа: {honest}. \
              Случаев {count}, пропусков {missed}"
    );
    missed
}

fn main() -> ExitCode {
    let bad = sines(60_000, false) + sines(6000, true) + peaks(20_000, true) + peaks(2000, false);
    ExitCode::from(u8::from(bad > 0))
}
