//! Интеграторы `core::ode` на случайных входах: точные решения, отмена в любом
//! месте, отсутствие паники и зависания.
#![allow(clippy::unwrap_used, missing_docs, unreachable_pub)]

#[path = "../examples/support/ode_systems.rs"]
mod systems;

use std::sync::atomic::{AtomicU64, Ordering};

use proptest::prelude::*;
use systems::{Feedback, Plant, RelayLaw, RelayLoop, Smooth, grid};
use tay4_core::cancel::Cancel;
use tay4_core::math::{cos, exp, ln, sin};
use tay4_core::ode::compat::{rk4_factor, rk4_is_unstable};
use tay4_core::ode::{Dopri5, Kind, Options, Trajectory, WithIntegrals, round_ratio};
use tay4_core::poly::RBig;
use tay4_core::{Complex, Error};

fn tolerance(top: f64) -> f64 {
    100.0 * (1e-9 * top + 1e-12)
}

fn cases(cases: u32) -> ProptestConfig {
    ProptestConfig { cases, ..ProptestConfig::default() }
}

/// Реле с гистерезисом ±c и K·e^(−τp)/(Tp + 1), старт из u = +1: точные моменты
/// переключений, пока они раньше `end`.
fn relay_moments(k: f64, lag: f64, tau: f64, c: f64, end: f64) -> Vec<f64> {
    // y стремится к ±K; у порога ∓c переключение, ещё τ движение прежнее.
    let mut out = vec![];
    let (mut t, mut y, mut sign) = (tau, 0.0, 1.0);
    loop {
        // Время от y до порога sign·c при входе sign·K.
        let cross = t + lag * ln((k - sign * y) / (k - c));
        if cross >= end {
            return out;
        }
        out.push(cross);
        y = sign * (k - (k - c) * exp(-tau / lag));
        t = cross + tau;
        sign = -sign;
    }
}

struct After(AtomicU64);

impl Cancel for After {
    fn is_cancelled(&self) -> bool {
        self.0.fetch_sub(1, Ordering::Relaxed) == 0
    }
}

proptest! {
    #![proptest_config(cases(128))]

    #[test]
    fn oscillator_is_within_the_trajectory_tolerance(
        w in 0.2..4.0_f64, z in -0.02..0.9_f64, n in 5_usize..200,
    ) {
        // ÿ + 2ζωẏ + ω²y = 0, y(0) = 1, ẏ(0) = 0.
        let f = move |_: f64, y: &[f64], d: &mut [f64]| {
            d[0] = y[1];
            d[1] = -w * (w * y[0] + 2.0 * z * y[1]);
        };
        let mut s = Dopri5::new(Smooth(2, f), 0.0, &[1.0, 0.0], (), Options::default()).unwrap();
        let mut out = Trajectory::new();
        s.run(&grid(0.0, 20.0, n), &(), &mut out).unwrap();
        let wd = w * (1.0 - z * z).sqrt();
        let mut top = 0.0_f64;
        for (&t, y) in out.times().iter().zip(out.column(0)) {
            let want = exp(-z * w * t) * (cos(wd * t) + z * w / wd * sin(wd * t));
            top = top.max(want.abs());
            prop_assert!((y - want).abs() <= tolerance(top), "{t}: {y} {want}");
        }
    }

    #[test]
    fn relay_with_delay_matches_the_exact_moments(
        k in 0.5..3.0_f64, lag in 0.2..3.0_f64, tau in 0.05..1.0_f64, part in 0.05..0.8_f64,
        n in 10_usize..300, at_w in any::<bool>(),
    ) {
        let c = part * k;
        let end = 15.0;
        let law = RelayLaw { on: c, off: -c, b: 1.0 };
        let (tw, th) = if at_w { (tau, 0.0) } else { (0.0, tau) };
        let system = RelayLoop::new(Plant::new(&[k], &[lag, 1.0]), law, 0.0, tw, th);
        let mut s = Dopri5::new(system, 0.0, &[0.0], (1, 0), Options::default()).unwrap();
        let mut out = Trajectory::new();
        s.run(&grid(0.0, end, n), &(), &mut out).unwrap();
        let got: Vec<f64> = out.events.iter()
            .filter(|e| matches!(e.kind, Kind::Cross(_))).map(|e| e.t).collect();
        // Задержка в H: реле видит y(t − τ), моменты те же, y отстаёт меньше.
        let want = relay_moments(k, lag, tau, c, end);
        prop_assert!(got.len().abs_diff(want.len()) <= 1);
        if got.len() != want.len() {
            // Лишнее или недостающее событие — только у самого конца окна.
            let last = got.iter().chain(&want).copied().fold(0.0, f64::max);
            prop_assert!(end - last < 1e-6);
        }
        // Скорость у порога — (K − c)/T; сдвиги делят один бюджет E_тр (ПД-24).
        for (a, b) in got.iter().zip(&want) {
            prop_assert!((a - b).abs() * (k - c) / lag <= tolerance(c), "{a} {b}");
        }
    }

    #[test]
    fn cancel_anywhere_keeps_the_bits(first in 0_u64..400, then in 101_u64..300, seed in 0_u8..4) {
        // Остановка посреди шага теряет его пробы. Поэтому между остановками
        // опросов больше, чем проб в одном шаге (не больше 100).
        let law = RelayLaw { on: 0.2, off: 0.12, b: 1.0 };
        let (tw, th) = [(0.0, 0.0), (0.3, 0.0), (0.0, 0.25), (0.3, 0.11)][usize::from(seed)];
        let make = || {
            let plant = Plant::new(&[2.0], &[1.0, 1.4, 1.0]);
            let system = RelayLoop::new(plant, law, 0.5, tw, th).with_jump(2.0, -0.3);
            Dopri5::new(system, 0.0, &[0.0; 2], (0, 0), Options::default()).unwrap()
        };
        let nodes = grid(0.0, 5.0, 40);
        let (mut want, mut got) = (Trajectory::new(), Trajectory::new());
        make().run(&nodes, &(), &mut want).unwrap();
        let mut s = make();
        let mut wait = first;
        while let Err(e) = s.run(&nodes[got.times().len()..], &After(AtomicU64::new(wait)), &mut got) {
            prop_assert_eq!(e, Error::Cancelled);
            // Снимок переживает копирование.
            s = s.clone();
            wait = then;
        }
        prop_assert_eq!(got, want);
    }

    #[test]
    fn any_bits_end_without_panic(
        num in any::<u64>(), den in prop::array::uniform3(any::<u64>()),
        y in prop::array::uniform2(any::<u64>()), tau in any::<u64>(), mild in any::<bool>(),
    ) {
        // Половина случаев — числа обычной величины со случайной мантиссой.
        let f = |b: u64| if mild { f64::from_bits((b & !(0x7F << 56)) | (0x3F << 56)) } else { f64::from_bits(b) };
        let plant = Plant::new(&[f(num)], &den.map(f));
        let options = Options { max_steps: 300, ..Options::default() };
        let system = WithIntegrals::new(Feedback::new(plant, f(tau)));
        let start = [f(y[0]), f(y[1]), 0.0, 0.0];
        if let Ok(mut s) = Dopri5::new(system, 0.0, &start, (), options) {
            let mut out = Trajectory::new();
            let end = s.run(&grid(0.0, 2.0, 10), &(), &mut out);
            prop_assert_eq!(end.is_ok(), out.times().len() == 11);
            let good = out.column(0).chain(out.column(1)).all(f64::is_finite);
            prop_assert!(good && s.state().iter().all(|v| v.is_finite()));
        }
    }
}

proptest! {
    #![proptest_config(cases(2048))]

    #[test]
    fn rounding_is_exact(a in 0_u64..1 << 40, b in 1_u64..1 << 20) {
        let (q, r) = (a / b, a % b);
        let want = if 2 * r > b || (2 * r == b && q % 2 == 1) { q + 1 } else { q };
        prop_assert_eq!(round_ratio(&RBig::from(a), &RBig::from(b)), Ok(want));
    }

    #[test]
    fn rk4_verdict_matches_the_factor(re in -4.0..0.5_f64, im in -4.0..4.0_f64, h in 0.1..2.0_f64) {
        let size = rk4_factor(Complex::new(re * h, im * h)).abs();
        let unstable = rk4_is_unstable(Complex::new(re, im), h).unwrap();
        if (size - 1.0).abs() > 1e-12 {
            prop_assert_eq!(unstable, re <= 0.0 && size > 1.0);
        }
    }
}
