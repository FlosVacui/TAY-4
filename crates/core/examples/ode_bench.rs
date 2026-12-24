//! Скорость интеграторов: ЭС-1 (NFR-PRF-001, не больше 20 мс) и её варианты.
//!
//!     cargo run --release --example ode_bench
//!
//! Печатает медиану, наименьшее и наибольшее время 20 прогонов, мс.
#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::disallowed_types)]

#[path = "support/ode_systems.rs"]
mod systems;

use std::hint::black_box;
use std::time::Instant;

use systems::{Feedback, Plant, RelayLaw, RelayLoop, RelayMode, SampledRelay, grid, none};
use tay4_core::ode::compat::Rk4;
use tay4_core::ode::{
    Dopri5, Events, Options, Point, Probe, Surface, System, Trajectory, WithIntegrals,
};
use tay4_core::pade::{PadeOrder, pade_fraction};
use tay4_core::{Dd, Poly};

const T: f64 = 50.0;
const N: usize = 10_000;

/// Звено ЭС-1: 2/∏(Tᵢp + 1), шестой порядок; с `pade` — запаздывание 0,5 с
/// дробью Паде 4, порядок 10.
fn plant(pade: bool) -> Plant {
    let mut den = Poly::new(vec![Dd::ONE]).unwrap();
    let mut num = Poly::new(vec![Dd::from(2.0)]).unwrap();
    for lag in [1.0, 0.5, 0.25, 0.125, 2.0, 0.75] {
        den = den.mul(&Poly::new(vec![Dd::from(lag), Dd::ONE]).unwrap()).unwrap();
    }
    if pade {
        let p = pade_fraction(PadeOrder::P4, 0.5).unwrap();
        num = num.mul(&p.num).unwrap();
        den = den.mul(&p.den).unwrap();
    }
    let f = |p: &Poly<Dd>| p.coeffs().iter().map(|c| c.to_f64()).collect::<Vec<_>>();
    Plant::new(&f(&num), &f(&den))
}

fn relay(plant: Plant, tau: f64) -> RelayLoop {
    let law = RelayLaw { on: 0.1001, off: 0.0499, b: 1.0 };
    RelayLoop::new(plant, law, 1.0, tau, 0.0)
}

/// ЭС-1, у которой функция события не имеет оценки: поиск исчерпывает предел
/// делений. Это самая долгая работа между двумя опросами отмены.
struct Blind(RelayLoop);

impl System for Blind {
    type Mode = RelayMode;
    none!(polynomial jumps switch delays outputs);
    fn dim(&self) -> usize {
        self.0.dim()
    }
    fn rhs(&self, at: &Point<'_, RelayMode>, dy: &mut [f64]) {
        self.0.rhs(at, dy);
    }
    fn events(&self) -> Option<&dyn Events<RelayMode>> {
        Some(self)
    }
}

impl Events<RelayMode> for Blind {
    fn guards(&self) -> usize {
        1
    }
    fn guard(&self, at: &Point<'_, RelayMode>, out: &mut [f64]) {
        self.0.guard(at, out);
    }
    fn guard_fifth(&self, _: usize, _: f64, _: f64, _: &RelayMode) -> f64 {
        f64::INFINITY
    }
    fn noise(&self, guard: usize, probe: &Probe<'_, RelayMode>) -> f64 {
        self.0.noise(guard, probe)
    }
    fn surfaces(&self, mode: &RelayMode, out: &mut Vec<Surface>) {
        self.0.surfaces(mode, out);
    }
}

fn time(name: &str, mut f: impl FnMut() -> String) {
    let mut note = f();
    let mut ms: Vec<f64> = (0..20)
        .map(|_| {
            let start = Instant::now();
            note = black_box(f());
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    let median = 0.5 * (ms[9] + ms[10]);
    println!("{name:<44} {median:8.2} {:8.2} {:8.2}   {note}", ms[0], ms[19]);
}

fn main() {
    let nodes = grid(0.0, T, N);
    println!("{:<44} {:>8} {:>8} {:>8}", "случай", "медиана", "мин", "макс");
    time("ЭС-1: РК4, Паде 4, порядок 10", || {
        let mut out = Trajectory::new();
        let system = SampledRelay(relay(plant(true), 0.0));
        let mut s = Rk4::new(system, 0.0, T / N as f64, &[0.0; 10], 0).unwrap();
        s.run(&nodes, &(), &mut out).unwrap();
        format!("{} переключений", out.events.len())
    });
    let main = |name: &str, pade, tau, nodes: &[f64]| {
        time(name, || {
            let system = relay(plant(pade), tau);
            let mut out = Trajectory::new();
            let y = vec![0.0; if pade { 10 } else { 6 }];
            let mut s = Dopri5::new(system, 0.0, &y, (0, 0), Options::default()).unwrap();
            s.run(nodes, &(), &mut out).unwrap();
            let k = s.stats();
            format!("{} событий, {} шагов", out.events.len(), k.accepted)
        });
    };
    main("ЭС-1: ДП5, Паде 4, порядок 10, 10 001 узел", true, 0.0, &nodes);
    main("ЭС-1: ДП5, точная задержка, 10 001 узел", false, 0.5, &nodes);
    main("ЭС-1: ДП5, точная задержка, 2001 узел", false, 0.5, &grid(0.0, T, 2000));
    time("Поиск: I₁, I₂ с задержкой, 2001 узел", || {
        let system = WithIntegrals::new(Feedback::new(plant(false), 0.5));
        let y = WithIntegrals::<Feedback>::initial(&[0.0; 6]);
        let mut s = Dopri5::new(system, 0.0, &y, (), Options::default()).unwrap();
        s.run(&grid(0.0, T, 2000), &(), &mut ()).unwrap();
        format!("{} шагов", s.stats().accepted)
    });
    time("Худшая проба: предел делений поверхности", || {
        let system = Blind(relay(plant(true), 0.0));
        let mut s = Dopri5::new(system, 0.0, &[0.0; 10], (1, 0), Options::default()).unwrap();
        let end = s.run(&[0.0, 1.0], &(), &mut ());
        format!("{end:?}")
    });
}
