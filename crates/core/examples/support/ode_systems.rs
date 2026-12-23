//! Системы для проверки `tay4_core::ode`: общие для тестов и примеров.
#![allow(dead_code, unused_imports, unreachable_pub, clippy::unwrap_used)]

use tay4_core::ode::{
    Cause, Delay, Delays, Direction, ErrorSignal, Events, Point, Probe, Surface, System, TimeLaw,
    compat, compat::Sampled, compat::StepDelay,
};

/// Ответы «этого у системы нет» — явные, но в одну строку.
macro_rules! none {
    ($($what:ident)*) => { $($crate::systems::none!(@$what);)* };
    (@polynomial) => {
        fn time_law(&self, _: &Self::Mode) -> tay4_core::ode::TimeLaw {
            tay4_core::ode::TimeLaw::Polynomial
        }
    };
    (@jumps) => {
        fn next_known(&self, _: &Self::Mode) -> Option<f64> {
            None
        }
    };
    (@switch) => {
        fn switch(
            &self,
            _: &tay4_core::ode::Point<'_, Self::Mode>,
            _: &tay4_core::ode::Point<'_, Self::Mode>,
            _: &tay4_core::ode::Cause,
            _: &mut Self::Mode,
        ) -> bool {
            false
        }
    };
    (@delays) => {
        fn delays(&self) -> Option<&dyn tay4_core::ode::Delays<Self::Mode>> {
            None
        }
    };
    (@events) => {
        fn events(&self) -> Option<&dyn tay4_core::ode::Events<Self::Mode>> {
            None
        }
    };
    (@outputs) => {
        fn outputs(&self) -> usize {
            0
        }
        fn output(&self, _: &tay4_core::ode::Point<'_, Self::Mode>, _: &[f64], _: &mut [f64]) {}
    };
    // То же для `Sampled`.
    (@front) => {
        fn front(&self, _: usize) -> bool {
            false
        }
    };
    (@commit) => {
        fn commit(
            &self,
            _: &tay4_core::ode::compat::Node<'_, Self::Memory>,
            _: &mut Self::Memory,
        ) -> bool {
            false
        }
    };
    (@history) => {
        fn delays(&self) -> &[tay4_core::ode::compat::StepDelay] {
            &[]
        }
        fn signals(&self) -> usize {
            0
        }
        fn record(&self, _: &tay4_core::ode::compat::Node<'_, Self::Memory>, _: &mut [f64]) {}
    };
    (@rows) => {
        fn outputs(&self) -> usize {
            0
        }
        fn output(&self, _: &tay4_core::ode::compat::Node<'_, Self::Memory>, _: &mut [f64]) {}
    };
}
pub(crate) use none;

/// Строго правильное звено num/den в форме М-F-004.
#[derive(Clone, Debug)]
pub struct Plant {
    num: Vec<f64>,
    den: Vec<f64>,
}

impl Plant {
    pub fn new(num: &[f64], den: &[f64]) -> Self {
        assert!(num.len() < den.len());
        let mut full = vec![0.0; den.len() - num.len()];
        full.extend(num);
        Self { num: full, den: den.to_vec() }
    }

    pub fn order(&self) -> usize {
        self.den.len() - 1
    }

    /// y или, на производных состояния, ẏ.
    pub fn y(&self, s: &[f64]) -> f64 {
        self.num[1..].iter().zip(s.iter().rev()).fold(0.0, |a, (n, s)| a + n * s)
    }

    pub fn rhs(&self, s: &[f64], input: f64, ds: &mut [f64]) {
        let q = self.order();
        ds[..q - 1].copy_from_slice(&s[1..q]);
        let rest = self.den[1..].iter().zip(s.iter().rev()).fold(0.0, |a, (d, s)| a + d * s);
        ds[q - 1] = (input - rest) / self.den[0];
    }

    /// Допуск интегратора, перенесённый на y (М-F-017).
    pub fn noise<M>(&self, probe: &Probe<'_, M>) -> f64 {
        let q = self.order();
        (1..=q).map(|l| self.num[l].abs() * probe.state(q - l)).sum()
    }
}

/// Гладкая система без событий: правая часть — функция состояния и многочлена
/// времени.
pub struct Smooth<F>(pub usize, pub F);

/// То же с гармоникой частоты не выше заданной.
pub struct Wavy<F>(pub usize, pub F, pub f64);

macro_rules! closure_system {
    ($name:ident, |$s:ident| $law:expr) => {
        impl<F: Fn(f64, &[f64], &mut [f64])> System for $name<F> {
            type Mode = ();
            none!(jumps switch delays events);

            fn dim(&self) -> usize {
                self.0
            }

            fn rhs(&self, at: &Point<'_, ()>, dy: &mut [f64]) {
                (self.1)(at.t, at.y, dy);
            }

            fn time_law(&self, (): &()) -> TimeLaw {
                let $s = self;
                $law
            }

            fn outputs(&self) -> usize {
                self.0
            }

            fn output(&self, at: &Point<'_, ()>, _: &[f64], out: &mut [f64]) {
                out.copy_from_slice(at.y);
            }
        }
    };
}
closure_system!(Smooth, |_s| TimeLaw::Polynomial);
closure_system!(Wavy, |s| TimeLaw::Harmonic(s.2));

/// Единичная обратная связь e = 1 − y, y = W·e(t − τ); τ = 0 — без запаздывания.
/// Выдаёт y и ẏ.
#[derive(Clone, Debug)]
pub struct Feedback {
    pub plant: Plant,
    delays: Vec<Delay>,
}

impl Feedback {
    pub fn new(plant: Plant, tau: f64) -> Self {
        let delays =
            if tau > 0.0 { vec![Delay { signal: 0, tau, direct: false }] } else { Vec::new() };
        Self { plant, delays }
    }
}

impl System for Feedback {
    type Mode = ();
    none!(polynomial jumps switch events);

    fn dim(&self) -> usize {
        self.plant.order()
    }

    fn rhs(&self, at: &Point<'_, ()>, dy: &mut [f64]) {
        let input = at.delayed.first().copied().unwrap_or_else(|| self.error(at));
        self.plant.rhs(at.y, input, dy);
    }

    fn delays(&self) -> Option<&dyn Delays<()>> {
        (!self.delays.is_empty()).then_some(self)
    }

    fn outputs(&self) -> usize {
        2
    }

    fn output(&self, at: &Point<'_, ()>, dy: &[f64], out: &mut [f64]) {
        out[0] = self.plant.y(at.y);
        out[1] = self.plant.y(dy);
    }
}

impl Delays<()> for Feedback {
    fn inputs(&self) -> &[Delay] {
        &self.delays
    }

    fn signals(&self) -> usize {
        1
    }

    fn record(&self, at: &Point<'_, ()>, out: &mut [f64]) {
        out[0] = self.error(at);
    }
}

impl ErrorSignal for Feedback {
    fn error(&self, at: &Point<'_, ()>) -> f64 {
        1.0 - self.plant.y(at.y)
    }

    fn error_noise(&self, probe: &Probe<'_, ()>) -> f64 {
        self.plant.noise(probe)
    }

    fn error_fifth(&self, _: f64, _: f64, (): &()) -> f64 {
        0.0
    }
}

/// Реле: включение при |x| > on, выключение при |x| < off, выход ±b.
/// При off < 0 оно двухпозиционное: из +1 сразу в −1.
#[derive(Clone, Copy, Debug)]
pub struct RelayLaw {
    pub on: f64,
    pub off: f64,
    pub b: f64,
}

/// Состояние реле и число применённых скачков f.
pub type RelayMode = (i8, usize);

/// Релейная система: x = f − y(t − τ_h), u = b·s(x), y = W·u(t − τ_w).
/// Режим — состояние реле −1, 0, 1 и число применённых скачков f. Выдаёт y, ẏ,
/// x, u.
#[derive(Clone, Debug)]
pub struct RelayLoop {
    pub plant: Plant,
    pub law: RelayLaw,
    /// Скачки f: время и новое значение.
    f: Vec<(f64, f64)>,
    delays: Vec<Delay>,
    w: Option<usize>,
    h: Option<usize>,
}

impl RelayLoop {
    pub fn new(plant: Plant, law: RelayLaw, f: f64, tau_w: f64, tau_h: f64) -> Self {
        let mut delays = Vec::new();
        let mut add = |signal, tau, direct| {
            (tau > 0.0).then(|| {
                delays.push(Delay { signal, tau, direct });
                delays.len() - 1
            })
        };
        let (w, h) = (add(0, tau_w, false), add(1, tau_h, true));
        Self { plant, law, f: vec![(f64::NEG_INFINITY, f)], delays, w, h }
    }

    /// Добавить скачок f до значения `value` в момент `t`.
    #[must_use]
    pub fn with_jump(mut self, t: f64, value: f64) -> Self {
        self.f.push((t, value));
        self
    }

    pub fn delays_wh(&self) -> (f64, f64) {
        let tau = |i: Option<usize>| i.map_or(0.0, |i| self.delays[i].tau);
        (tau(self.w), tau(self.h))
    }

    fn x(&self, at: &Point<'_, RelayMode>) -> f64 {
        self.f[at.mode.1].1 - self.h.map_or_else(|| self.plant.y(at.y), |i| at.delayed[i])
    }

    fn u(&self, s: i8) -> f64 {
        self.law.b * f64::from(s)
    }
}

impl System for RelayLoop {
    type Mode = RelayMode;
    none!(polynomial);

    fn dim(&self) -> usize {
        self.plant.order()
    }

    fn rhs(&self, at: &Point<'_, RelayMode>, dy: &mut [f64]) {
        let input = self.w.map_or_else(|| self.u(at.mode.0), |i| at.delayed[i]);
        self.plant.rhs(at.y, input, dy);
    }

    fn delays(&self) -> Option<&dyn Delays<RelayMode>> {
        (!self.delays.is_empty()).then_some(self)
    }

    fn events(&self) -> Option<&dyn Events<RelayMode>> {
        Some(self)
    }

    fn outputs(&self) -> usize {
        4
    }

    fn output(&self, at: &Point<'_, RelayMode>, dy: &[f64], out: &mut [f64]) {
        out[0] = self.plant.y(at.y);
        out[1] = self.plant.y(dy);
        out[2] = self.x(at);
        out[3] = self.u(at.mode.0);
    }

    fn next_known(&self, mode: &RelayMode) -> Option<f64> {
        self.f.get(mode.1 + 1).map(|j| j.0)
    }

    fn switch(
        &self,
        _: &Point<'_, RelayMode>,
        at: &Point<'_, RelayMode>,
        cause: &Cause,
        next: &mut RelayMode,
    ) -> bool {
        let RelayLaw { on, off, .. } = self.law;
        let two = off < 0.0;
        let old = at.mode.0;
        next.0 = match cause {
            Cause::Cross(s) => match s.id {
                1 => 1,
                2 => -1,
                3 => -i8::from(two),
                _ => i8::from(two),
            },
            Cause::Start { until } | Cause::Jump { until } => {
                next.1 = self.f.iter().rposition(|j| j.0 <= *until).unwrap_or(0);
                let x = self.x(&Point { mode: next, ..*at });
                let s = f64::from(old);
                if x.abs() > on {
                    if x > 0.0 { 1 } else { -1 }
                } else if old != 0 && x * s >= off {
                    old
                } else if two && old != 0 {
                    -old
                } else {
                    0
                }
            }
        };
        next.0 != old
    }
}

impl Delays<RelayMode> for RelayLoop {
    fn inputs(&self) -> &[Delay] {
        &self.delays
    }

    /// u задаёт режим, y — состояние: напрямую запаздывание в них не входит.
    fn passes(&self, _: usize, _: usize) -> bool {
        false
    }

    fn signals(&self) -> usize {
        2
    }

    fn record(&self, at: &Point<'_, RelayMode>, out: &mut [f64]) {
        out[0] = self.u(at.mode.0);
        out[1] = self.plant.y(at.y);
    }
}

impl Events<RelayMode> for RelayLoop {
    fn guards(&self) -> usize {
        1
    }

    fn guard(&self, at: &Point<'_, RelayMode>, out: &mut [f64]) {
        out[0] = self.x(at);
    }

    fn guard_fifth(&self, _: usize, _: f64, _: f64, _: &RelayMode) -> f64 {
        0.0
    }

    fn noise(&self, _: usize, probe: &Probe<'_, RelayMode>) -> f64 {
        self.h.map_or_else(|| self.plant.noise(probe), |i| probe.delayed(i))
    }

    fn surfaces(&self, mode: &RelayMode, out: &mut Vec<Surface>) {
        let RelayLaw { on, off, .. } = self.law;
        let mut add = |id, level, direction| out.push(Surface { id, guard: 0, level, direction });
        match mode.0 {
            0 => {
                add(1, on, Direction::Up);
                add(2, -on, Direction::Down);
            }
            1 => add(3, off, Direction::Down),
            _ => add(4, -off, Direction::Up),
        }
    }
}

/// e = f − y.
impl ErrorSignal for RelayLoop {
    fn error(&self, at: &Point<'_, RelayMode>) -> f64 {
        self.f[at.mode.1].1 - self.plant.y(at.y)
    }

    fn error_noise(&self, probe: &Probe<'_, RelayMode>) -> f64 {
        self.plant.noise(probe)
    }

    fn error_fifth(&self, _: f64, _: f64, _: &RelayMode) -> f64 {
        0.0
    }
}

/// Релейная система 1.1 без запаздывания на РК4: тот же закон прямо на стадиях.
#[derive(Clone, Debug)]
pub struct SampledRelay(pub RelayLoop);

/// y по состоянию: вместо запаздывающего значения.
fn y0(system: &RelayLoop, y: &[f64]) -> f64 {
    system.plant.y(y)
}

impl SampledRelay {
    fn state(&self, y: &[f64], s: i8) -> i8 {
        // Закон без запаздываний: x по текущему y.
        let at = Point { t: 0.0, y, delayed: &[y0(&self.0, y); 2], mode: &(s, 0) };
        let mut next = (s, 0);
        self.0.switch(&at, &at, &Cause::Jump { until: 0.0 }, &mut next);
        next.0
    }
}

impl Sampled for SampledRelay {
    type Memory = i8;
    none!(front history);

    fn dim(&self) -> usize {
        self.0.dim()
    }

    fn rhs(&self, at: &compat::Node<'_, i8>, dy: &mut [f64]) {
        let u = self.0.u(self.state(at.y, *at.memory));
        self.0.plant.rhs(at.y, u, dy);
    }

    fn commit(&self, at: &compat::Node<'_, i8>, next: &mut i8) -> bool {
        *next = self.state(at.y, *at.memory);
        next != at.memory
    }

    fn outputs(&self) -> usize {
        2
    }

    fn output(&self, at: &compat::Node<'_, i8>, out: &mut [f64]) {
        out[0] = self.0.plant.y(at.y);
        out[1] = self.0.u(self.state(at.y, *at.memory));
    }
}

/// Узлы a + k(b − a)/n.
pub fn grid(a: f64, b: f64, n: usize) -> Vec<f64> {
    (0..=n).map(|k| if k == n { b } else { a + (b - a) * k as f64 / n as f64 }).collect()
}
