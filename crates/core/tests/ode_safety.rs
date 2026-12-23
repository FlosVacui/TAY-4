//! Молча неверного ответа быть не должно: контрпримеры ревью RV-5.6a-1.
#![allow(
    clippy::unwrap_used,
    clippy::type_complexity,
    clippy::approx_constant,
    missing_docs,
    unreachable_pub
)]

#[path = "../examples/support/ode_systems.rs"]
mod systems;

use core::f64::consts::PI;

use systems::{grid, none};
use tay4_core::Error;
use tay4_core::math::{cos, exp, ln, sin};
use tay4_core::ode::compat::{Node, Rk4, Sampled, Side};
use tay4_core::ode::{
    Cause, Delay, Delays, Direction, Dopri5, ErrorSignal, Events, Kind, Options, Point, Probe,
    Surface, System, TimeLaw, Trajectory, WithIntegrals,
};

type Mode = (i64, i64);
type At<'a> = Point<'a, Mode>;

/// Система из замыканий: каждый ответ можно подменить.
struct Sys {
    n: usize,
    rhs: Box<dyn Fn(&At, &mut [f64])>,
    law: TimeLaw,
    delays: Vec<Delay>,
    record: Box<dyn Fn(&At) -> f64>,
    output: Box<dyn Fn(&At) -> f64>,
    guard: Option<Box<dyn Fn(&At) -> f64>>,
    fifth: f64,
    noise: Box<dyn Fn(&Probe<'_, Mode>) -> f64>,
    surfaces: Box<dyn Fn(&Mode) -> Vec<Surface>>,
    known: Box<dyn Fn(&Mode) -> Option<f64>>,
    switch: Box<dyn Fn(&At, &Cause, &mut Mode) -> bool>,
    scale: f64,
}

impl Sys {
    fn new(n: usize, law: TimeLaw, rhs: impl Fn(&At, &mut [f64]) + 'static) -> Self {
        Self {
            n,
            rhs: Box::new(rhs),
            law,
            delays: vec![],
            record: Box::new(|_| 0.0),
            output: Box::new(|_| 0.0),
            guard: None,
            fifth: 0.0,
            noise: Box::new(|_| 0.0),
            surfaces: Box::new(|_| vec![]),
            known: Box::new(|_| None),
            switch: Box::new(|_, _, _| false),
            scale: 1.0,
        }
    }

    /// Одна функция события с одной поверхностью вверх, режим не меняется.
    fn watch(mut self, level: f64, guard: impl Fn(&At) -> f64 + 'static) -> Self {
        self.guard = Some(Box::new(guard));
        self.surfaces = Box::new(move |_| vec![surface(0, level, Direction::Up)]);
        self
    }
}

impl System for Sys {
    type Mode = Mode;
    fn dim(&self) -> usize {
        self.n
    }
    fn rhs(&self, at: &At, dy: &mut [f64]) {
        (self.rhs)(at, dy);
    }
    fn time_law(&self, _: &Mode) -> TimeLaw {
        self.law
    }
    fn next_known(&self, mode: &Mode) -> Option<f64> {
        (self.known)(mode)
    }
    fn switch(&self, at: &At, cause: &Cause, next: &mut Mode) -> bool {
        (self.switch)(at, cause, next)
    }
    fn delays(&self) -> Option<&dyn Delays<Mode>> {
        (!self.delays.is_empty()).then_some(self)
    }
    fn events(&self) -> Option<&dyn Events<Mode>> {
        self.guard.is_some().then_some(self)
    }
    fn outputs(&self) -> usize {
        1
    }
    fn output(&self, at: &At, _: &[f64], out: &mut [f64]) {
        out[0] = (self.output)(at);
    }
    fn scale(&self, _: usize) -> f64 {
        self.scale
    }
}

impl Delays<Mode> for Sys {
    fn inputs(&self) -> &[Delay] {
        &self.delays
    }
    fn signals(&self) -> usize {
        1
    }
    fn record(&self, at: &At, out: &mut [f64]) {
        out[0] = (self.record)(at);
    }
}

impl Events<Mode> for Sys {
    fn guards(&self) -> usize {
        1
    }
    fn guard(&self, at: &At, out: &mut [f64]) {
        out[0] = self.guard.as_ref().unwrap()(at);
    }
    fn guard_fifth(&self, _: usize, _: f64, _: f64, _: &Mode) -> f64 {
        self.fifth
    }
    fn noise(&self, _: usize, probe: &Probe<'_, Mode>) -> f64 {
        (self.noise)(probe)
    }
    fn surfaces(&self, mode: &Mode, out: &mut Vec<Surface>) {
        out.extend((self.surfaces)(mode));
    }
}

impl ErrorSignal for Sys {
    fn error(&self, at: &At) -> f64 {
        (self.output)(at)
    }
    fn error_noise(&self, probe: &Probe<'_, Mode>) -> f64 {
        (self.noise)(probe)
    }
    fn error_fifth(&self, _: f64, _: f64, _: &Mode) -> f64 {
        self.fifth
    }
}

fn surface(id: usize, level: f64, direction: Direction) -> Surface {
    Surface { id, guard: 0, level, direction }
}

type Done = (Dopri5<Sys>, Trajectory, Result<(), Error>);

fn solve(system: Sys, y: &[f64], mode: Mode, nodes: &[f64]) -> Done {
    let mut out = Trajectory::new();
    let mut s = Dopri5::new(system, nodes[0], y, mode, Options::default()).unwrap();
    let end = s.run(nodes, &(), &mut out);
    (s, out, end)
}

fn crossings(out: &Trajectory) -> Vec<(usize, f64)> {
    let id = |k| if let Kind::Cross(s) = k { Some(s.id) } else { None };
    out.events.iter().filter_map(|e| Some((id(e.kind)?, e.t))).collect()
}

/// `SplitMix64` ревьюера: те же случаи.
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

// ------------------------------------------------------- R-5.6a-1: гармоники

/// y′ = sin(ω(t − τ) + φ) через историю: ошибка y(T) в долях размаха 2/ω;
/// `None` — отказ.
fn replayed_sine(w: f64, t: f64, n: usize, tau: f64, phase: f64, law: TimeLaw) -> Option<f64> {
    let mut s = Sys::new(1, law, |p, d| d[0] = p.delayed[0]);
    s.delays = vec![Delay { signal: 0, tau, direct: false }];
    s.record = Box::new(move |p| sin(w * p.t + phase));
    let (s, _, end) = solve(s, &[0.0], (0, 0), &grid(0.0, t, n));
    let want = (cos(phase) - cos(w * (t - tau) + phase)) / w;
    end.ok().map(|()| (s.state()[0] - want).abs() * w / 2.0)
}

#[test]
fn r_1_history_of_a_sine_is_never_grossly_wrong() {
    // Система умолчала о гармонике: запись истории обязана заметить это сама.
    let worst = [
        (24.349_444, 4.113_677, 1, 2.468_206, 4.111_265),
        (16.900_968, 19.772_107, 1, 7.932_930, 4.565_200),
        (49.369_492, 11.860_411, 5, 4.409_004, 6.210_105),
        (39.870_211, 15.987_671, 5, 8.911_184, 1.001_065),
    ];
    for (w, t, n, tau, phase) in worst {
        for law in [TimeLaw::Polynomial, TimeLaw::Harmonic(w)] {
            let e = replayed_sine(w, t, n, tau, phase, law);
            assert!(e.is_none_or(|e| e < 1e-6), "{w} {law:?}: {e:?}");
        }
    }
    // Случаи ревьюера; полный перебор — examples/ode_sweep.rs.
    let mut r = Rng(77);
    for i in 0..300 {
        let (w, t) = (r.log(0.3, 100.0), r.log(0.5, 20.0));
        let n = [1, 1, 5, 5, 20][i % 5];
        let (tau, phase) = (r.log(0.05, 10.0).min(0.6 * t), r.uniform(0.0, 6.28));
        let e = replayed_sine(w, t, n, tau, phase, TimeLaw::Polynomial);
        assert!(e.is_none_or(|e| e < 1e-3), "{w} {t} {n} {tau} {phase}: {e:?}");
    }
}

#[test]
fn r_1_declared_pulse_and_bell_are_integrated() {
    // Импульс 150 на [0,31; 0,33): граница — в режиме, площадь 3.
    for n in [1, 2, 10] {
        let mut s = Sys::new(1, TimeLaw::Polynomial, |p, d| {
            d[0] = if p.mode.0 == 1 { 150.0 } else { 0.0 };
        });
        s.known = Box::new(|m| [Some(0.31), Some(0.33), None][usize::try_from(m.0).unwrap()]);
        s.switch = Box::new(|_, cause, next| {
            if let Cause::Jump { .. } = cause {
                next.0 += 1;
            }
            false
        });
        let (s, _, end) = solve(s, &[0.0], (0, 0), &grid(0.0, 1.0, n));
        assert_eq!(end, Ok(()));
        assert!((s.state()[0] - 3.0).abs() < 1e-12, "{n}: {}", s.state()[0]);
    }
    // Колокол шириной 0,02 на окне 50 с: закон времени — «меняется с частотой 2/s».
    for n in [10, 100] {
        let (c, w) = (3.3, 0.02);
        let s = Sys::new(1, TimeLaw::Harmonic(2.0 / w), move |p, d| {
            let x = (p.t - c) / w;
            d[0] = exp(-x * x);
        });
        let (s, _, end) = solve(s, &[0.0], (0, 0), &grid(0.0, 50.0, n));
        assert_eq!(end, Ok(()));
        assert!((s.state()[0] - w * PI.sqrt()).abs() < 1e-9, "{n}: {}", s.state()[0]);
    }
}

#[test]
fn r_1_events_of_a_harmonic_and_of_a_product() {
    // sin(20πt), порог 0,5: сто переходов вверх при любой сетке, даже если
    // граница пятой производной занижена до нуля.
    let w = 20.0 * PI;
    for n in [1, 10, 100] {
        let law = TimeLaw::Harmonic(w);
        let s = Sys::new(0, law, |_, _| {}).watch(0.5, move |p| sin(w * p.t));
        let (_, out, end) = solve(s, &[], (0, 0), &grid(0.0, 10.0, n));
        assert_eq!((end, crossings(&out).len()), (Ok(()), 100), "{n}");
    }
    // g = y₀y₁ = sin(2t)/2 нелинейна по состоянию, у вершины 0,5 порог 0,49999:
    // вершины в π/4, 5π/4 и 9π/4.
    let spin = |fifth| {
        let mut s = Sys::new(2, TimeLaw::Polynomial, |p, d| {
            d[0] = -p.y[1];
            d[1] = p.y[0];
        })
        .watch(0.49999, |p| p.y[0] * p.y[1]);
        s.noise = Box::new(|p| {
            p.start.y[1].abs().max(p.end.y[1].abs()) * p.state(0)
                + p.start.y[0].abs().max(p.end.y[0].abs()) * p.state(1)
        });
        s.fifth = fifth;
        s
    };
    for n in [1, 5, 10, 50] {
        // Обещан ноль: лишняя точка заметит, что g — не многочлен, и уменьшит шаг.
        for fifth in [0.0, 17.0] {
            let (_, out, end) = solve(spin(fifth), &[1.0, 0.0], (0, 0), &grid(0.0, 10.0, n));
            assert_eq!((end, crossings(&out).len()), (Ok(()), 3), "{n} {fifth}");
        }
        // Граница неизвестна: отказ, а не пропуск.
        let (_, _, end) = solve(spin(f64::INFINITY), &[1.0, 0.0], (0, 0), &grid(0.0, 10.0, n));
        assert_eq!(end, Err(Error::EventFailure));
    }
}

#[test]
fn r_1_hidden_jump_of_a_guard_is_refused() {
    let s = Sys::new(0, TimeLaw::Polynomial, |_, _| {})
        .watch(5.0, |p| if p.t < 0.4321 { 0.0 } else { 1.0 });
    let (s, _, end) = solve(s, &[], (0, 0), &[0.0, 1.0]);
    assert_eq!(end, Err(Error::StepAccuracy));
    assert!((s.time() - 0.4321).abs() < 1e-6);
    // Проверяется каждая функция, а не только первая: скачок ошибки e, которую
    // добавляет обёртка интегралов.
    let mut s = Sys::new(1, TimeLaw::Polynomial, |_, d| d[0] = 1.0).watch(5.0, |p| p.y[0]);
    s.output = Box::new(|p| if p.t < 0.4321 { 1.0 } else { 2.0 });
    s.noise = Box::new(|_| 1e-9);
    let system = WithIntegrals::new(s);
    let mut s = Dopri5::new(system, 0.0, &[0.0; 3], (0, 0), Options::default()).unwrap();
    assert_eq!(s.run(&[0.0, 1.0], &(), &mut ()), Err(Error::StepAccuracy));
    assert!((s.time() - 0.4321).abs() < 1e-6);
}

// ----------------------------------------------- R-5.6a-2: порог шума

/// y′ = N(f − y) − y, N — насыщение kξ на уровне c. Режим 1 — насыщение.
fn saturated(f: f64, k: f64, c: f64) -> Sys {
    let mut s = Sys::new(1, TimeLaw::Polynomial, move |p, d| {
        d[0] = if p.mode.0 == 1 { c } else { k * (f - p.y[0]) } - p.y[0];
    });
    s.guard = Some(Box::new(move |p| k * (f - p.y[0])));
    s.noise = Box::new(move |p| k * p.state(0));
    s.surfaces = Box::new(move |m| {
        let direction = if m.0 == 1 { Direction::Down } else { Direction::Up };
        vec![surface(0, c, direction)]
    });
    s.switch = Box::new(|_, cause, next| {
        next.0 = match cause {
            Cause::Start { .. } => 1,
            Cause::Cross(_) => 1 - next.0,
            Cause::Jump { .. } => next.0,
        };
        matches!(cause, Cause::Cross(_))
    });
    s
}

#[test]
fn r_2_steady_state_on_a_boundary_does_not_chatter() {
    let table = [
        (1.0, 1.0, 0.5),
        (0.9, 2.0, 0.6),
        (0.3, 1.0, 0.15),
        (0.7, 3.0, 0.525),
        (1.1, 1.0, 0.55),
        (0.1, 9.0, 0.09),
    ];
    for (f, k, c) in table {
        let (s, out, end) = solve(saturated(f, k, c), &[0.0], (0, 0), &grid(0.0, 100.0, 200));
        assert_eq!((end, crossings(&out).len()), (Ok(()), 0), "{f} {k} {c}");
        assert!((s.state()[0] - c).abs() < 1e-8);
    }
}

#[test]
fn r_2_backlash_settles_without_chatter() {
    // Люфт ±0,3 на затухающем колебании: 0 — удержание, ±1 — ход. Удерживаемое
    // значение — биты в режиме.
    let a = 0.3;
    let held = |m: &Mode| f64::from_bits(m.1.cast_unsigned());
    let mut s = Sys::new(2, TimeLaw::Polynomial, |p, d| {
        d[0] = p.y[1];
        d[1] = -p.y[0] - p.y[1];
    });
    // Одна функция на обе роли: вход в удержании, его скорость на ходу.
    s.guard = Some(Box::new(|p| if p.mode.0 == 0 { p.y[0] } else { p.y[1] }));
    s.noise = Box::new(|p| p.state(usize::from(p.start.mode.0 != 0)));
    s.surfaces = Box::new(move |m| match m.0 {
        0 => vec![surface(1, held(m) + a, Direction::Up), surface(2, held(m) - a, Direction::Down)],
        1 => vec![surface(3, 0.0, Direction::Down)],
        _ => vec![surface(4, 0.0, Direction::Up)],
    });
    s.switch = Box::new(move |p, cause, next| {
        let Cause::Cross(at) = cause else { return false };
        *next = match at.id {
            1 => (1, 0),
            2 => (-1, 0),
            _ => (0, (p.y[0] - a * p.mode.0 as f64).to_bits().cast_signed()),
        };
        true
    });
    let (s, out, end) = solve(s, &[0.0, 1.0], (0, 0), &grid(0.0, 120.0, 400));
    assert_eq!((end, crossings(&out).len()), (Ok(()), 4));
    // ζ = ½: ход вверх до вершины exp(−π/(3√3)), вниз до следующей, в e^(π/√3)
    // раз меньшей; третья из зоны уже не выходит.
    let bottom = -exp(-4.0 * PI / (3.0 * 3.0_f64.sqrt()));
    assert!((held(s.mode()) - (bottom + a)).abs() < 1e-8);
}

// -------------------------------------------- R-5.6a-3: нечисла и знаки

/// Исправная система, где задействован каждый метод: y = t до 0,55, где
/// срабатывает поверхность; скачок в 0,7 разворачивает движение.
fn full() -> Sys {
    let mut s = Sys::new(1, TimeLaw::Harmonic(0.5), |p, d| {
        d[0] = if p.mode.1 == 0 { 1.0 } else { -1.0 } + 0.0 * p.delayed[0];
    });
    s.delays = vec![Delay { signal: 0, tau: 0.2, direct: false }];
    s.record = Box::new(|p| p.y[0]);
    s.output = Box::new(|p| p.y[0]);
    s.guard = Some(Box::new(|p| p.y[0]));
    s.noise = Box::new(|p| p.state(0));
    s.surfaces =
        Box::new(|m| if m.0 == 0 { vec![surface(0, 0.55, Direction::Up)] } else { vec![] });
    s.known = Box::new(|m| (m.1 == 0).then_some(0.7));
    s.switch = Box::new(|p, cause, next| {
        match cause {
            Cause::Cross(_) => next.0 = 1,
            Cause::Jump { .. } if p.t > 0.69 => next.1 = 1,
            _ => {}
        }
        false
    });
    s
}

fn outcome(change: impl FnOnce(&mut Sys)) -> Result<(f64, Mode), Error> {
    let mut s = full();
    change(&mut s);
    let mut s = Dopri5::new(s, 0.0, &[0.0], (0, 0), Options::default())?;
    s.run(&grid(0.0, 1.0, 3), &(), &mut ())?;
    Ok((s.state()[0], *s.mode()))
}

#[test]
fn r_3_wrong_numbers_from_any_method_are_refused() {
    let (y, mode) = outcome(|_| {}).unwrap();
    assert!((y - 0.4).abs() < 1e-12 && mode == (1, 1), "{y} {mode:?}");
    let nan = f64::NAN;
    let refused: [(&str, fn(&mut Sys), Error); 21] = [
        ("next_known", |s| s.known = Box::new(|_| Some(f64::NAN)), Error::NotFinite),
        ("ω = NaN", |s| s.law = TimeLaw::Harmonic(f64::NAN), Error::NotFinite),
        ("ω = ∞", |s| s.law = TimeLaw::Harmonic(f64::INFINITY), Error::NotFinite),
        ("ω < 0", |s| s.law = TimeLaw::Harmonic(-1.0), Error::OutOfDomain),
        ("noise = NaN", |s| s.noise = Box::new(|_| f64::NAN), Error::NotFinite),
        ("noise = ∞", |s| s.noise = Box::new(|_| f64::INFINITY), Error::NotFinite),
        ("noise < 0", |s| s.noise = Box::new(|_| -1.0), Error::OutOfDomain),
        ("fifth = NaN", |s| s.fifth = f64::NAN, Error::NotFinite),
        ("fifth < 0", |s| s.fifth = -1e9, Error::OutOfDomain),
        ("guard", |s| s.guard = Some(Box::new(|_| f64::NAN)), Error::NotFinite),
        (
            "guard внутри шага",
            |s| s.guard = Some(Box::new(|p| if p.t > 0.2 { f64::NAN } else { 0.0 })),
            Error::NotFinite,
        ),
        (
            "level = NaN",
            |s| s.surfaces = Box::new(|_| vec![surface(0, f64::NAN, Direction::Up)]),
            Error::NotFinite,
        ),
        (
            "level = ∞",
            |s| s.surfaces = Box::new(|_| vec![surface(0, f64::INFINITY, Direction::Up)]),
            Error::NotFinite,
        ),
        ("record", |s| s.record = Box::new(|_| f64::NAN), Error::NotFinite),
        (
            "record внутри шага",
            |s| s.record = Box::new(|p| if p.t > 0.2 { f64::NAN } else { 0.0 }),
            Error::NotFinite,
        ),
        ("output", |s| s.output = Box::new(|_| f64::NAN), Error::NotFinite),
        ("rhs", |s| s.rhs = Box::new(|_, d| d[0] = f64::NAN), Error::NotFinite),
        ("scale = NaN", |s| s.scale = f64::NAN, Error::NotFinite),
        ("scale = ∞", |s| s.scale = f64::INFINITY, Error::NotFinite),
        ("scale = 0", |s| s.scale = 0.0, Error::OutOfDomain),
        ("scale < 0", |s| s.scale = -1.0, Error::OutOfDomain),
    ];
    for (name, change, want) in refused {
        assert_eq!(outcome(change), Err(want), "{name}");
    }
    // Шум по непрямому запаздыванию — тоже нечисло.
    assert_eq!(outcome(|s| s.noise = Box::new(|p| p.delayed(0))), Err(Error::NotFinite));
    // Ошибка e — нечисло: отказывает обёртка интегралов.
    let mut s = Sys::new(1, TimeLaw::Polynomial, |_, d| d[0] = 1.0);
    s.output = Box::new(move |p| if p.t > 0.5 { nan } else { 1.0 });
    let mut s =
        Dopri5::new(WithIntegrals::new(s), 0.0, &[0.0; 3], (0, 0), Options::default()).unwrap();
    assert_eq!(s.run(&grid(0.0, 1.0, 3), &(), &mut ()), Err(Error::NotFinite));
    // Нулевая частота — постоянная, предела шага нет.
    assert!(outcome(|s| s.law = TimeLaw::Harmonic(0.0)).is_ok());
}

// --------------------------------------------------- R-5.6a-4, 12: журнал РК4

/// y′ = f − y, скачок f: 0 → 1 в узле 5; памяти нет. Выдаёт f.
struct Front;

impl Front {
    fn f(at: &Node<'_, ()>) -> f64 {
        let past = at.half > 10 || (at.half == 10 && at.side == Side::Right);
        f64::from(u8::from(past))
    }
}

impl Sampled for Front {
    type Memory = ();
    none!(commit history);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, at: &Node<'_, ()>, dy: &mut [f64]) {
        dy[0] = Self::f(at) - at.y[0];
    }
    fn front(&self, node: usize) -> bool {
        node == 5
    }
    fn outputs(&self) -> usize {
        1
    }
    fn output(&self, at: &Node<'_, ()>, out: &mut [f64]) {
        out[0] = Self::f(at);
    }
}

#[test]
fn r_4_rk4_logs_the_jump_of_an_output() {
    let mut out = Trajectory::new();
    let nodes = grid(0.0, 1.0, 10);
    Rk4::new(Front, 0.0, 0.1, &[0.0], ()).unwrap().run(&nodes, &(), &mut out).unwrap();
    assert_eq!(out.jumps(0).collect::<Vec<_>>(), [(0.5, 0.0, 1.0)]);
    assert_eq!(out.events.len(), 1);
    assert_eq!((out.events[0].kind, out.events[0].counted), (Kind::Jump, false));
}

/// Память переключается один раз, в узле `at`; выхода нет.
struct Once(usize);

impl Sampled for Once {
    type Memory = bool;
    none!(front history rows);
    fn dim(&self) -> usize {
        0
    }
    fn rhs(&self, _: &Node<'_, bool>, _: &mut [f64]) {}
    fn commit(&self, at: &Node<'_, bool>, next: &mut bool) -> bool {
        *next = at.half >= 2 * self.0;
        next != at.memory
    }
}

#[test]
fn r_12_rk4_keeps_the_start_event_and_tells_kinds_apart() {
    let log = |once, nodes: &[f64]| {
        let mut out = Trajectory::new();
        Rk4::new(Once(once), 0.0, 0.1, &[], false).unwrap().run(nodes, &(), &mut out).unwrap();
        let events: Vec<_> = out.events.iter().map(|e| (e.t, e.kind, e.counted)).collect();
        (events, out.times().len())
    };
    // Узел t = 0 не заказан, а его событие есть.
    assert_eq!(log(0, &grid(0.0, 1.0, 10)), (vec![(0.0, Kind::Start, true)], 11));
    assert_eq!(log(0, &grid(0.1, 1.0, 9)), (vec![(0.0, Kind::Start, true)], 10));
    assert_eq!(log(5, &grid(0.0, 1.0, 10)), (vec![(0.5, Kind::Sampled, true)], 11));
}

// ----------------------------------------------- R-5.6a-6, 7, 8, 10

#[test]
fn r_6_indistinguishable_crossings_follow_the_list() {
    for eps in [1e-9, 1e-12, 2e-13, 1e-14, 1e-16, 0.0] {
        for far_first in [false, true] {
            let mut s = Sys::new(1, TimeLaw::Polynomial, |_, d| d[0] = 1.0);
            s.guard = Some(Box::new(|p| p.y[0]));
            s.surfaces = Box::new(move |m| {
                let mut list =
                    vec![surface(1, 0.5, Direction::Up), surface(2, 0.5 + eps, Direction::Up)];
                if far_first {
                    list.reverse();
                }
                list.retain(|s| m.0 & s.id as i64 == 0);
                list
            });
            s.switch = Box::new(|_, cause, next| {
                if let Cause::Cross(s) = cause {
                    next.0 |= s.id as i64;
                }
                true
            });
            let (_, out, end) = solve(s, &[0.0], (0, 0), &grid(0.0, 1.0, 10));
            let ids: Vec<usize> = crossings(&out).iter().map(|c| c.0).collect();
            // Дальше ширины скобки порядок настоящий, ближе — как в списке.
            let want = if far_first && eps < 1e-13 { [2, 1] } else { [1, 2] };
            assert_eq!((end, &ids[..]), (Ok(()), &want[..]), "{eps:e} {far_first}");
        }
    }
}

#[test]
fn r_7_first_step_does_not_trust_a_zero_error_estimate() {
    // λ — корни многочлена оценки ошибки: на шаге 1 она равна нулю при ошибке
    // во весь размер решения.
    let (re, im) = (3.9, 419.0_f64.sqrt() / 10.0);
    let size = exp(10.0 * re);
    let exact = [size * cos(10.0 * im), size * sin(10.0 * im)];
    // Y(0) = 1 и то же решение со сдвигом: Z = Y − Y(0), Z(0) = 0.
    for shift in [0.0, 1.0] {
        let s = Sys::new(2, TimeLaw::Polynomial, move |p, d| {
            let y = [p.y[0] + shift, p.y[1]];
            d[0] = re * y[0] - im * y[1];
            d[1] = im * y[0] + re * y[1];
        });
        let (s, _, end) = solve(s, &[1.0 - shift, 0.0], (0, 0), &[0.0, 10.0]);
        assert_eq!(end, Ok(()));
        for (y, want) in s.state().iter().zip([exact[0] - shift, exact[1]]) {
            assert!(((y - want) / size).abs() < 1e-7, "{shift}: {y} {want}");
        }
    }
}

#[test]
fn r_8_close_zeros_of_the_error_do_not_matter() {
    // e = (t − a)(t − a − 0,05), ε = 0,01: делить шаг в такой паре можно и не
    // делить, интеграл |e| от этого не страдает.
    let mut cut = 0;
    for i in 0..90 {
        let a = 0.02 + 0.01 * f64::from(i);
        let mut s = Sys::new(0, TimeLaw::Polynomial, |_, _| {});
        s.output = Box::new(move |p| (p.t - a) * (p.t - a - 0.05));
        s.noise = Box::new(|_| 0.01);
        let system = WithIntegrals::new(s);
        let mut s = Dopri5::new(system, 0.0, &[0.0; 2], (0, 0), Options::default()).unwrap();
        s.run(&[1.0], &(), &mut ()).unwrap();
        cut += s.stats().shortened;
        let cube = |t: f64| t * t * t / 3.0 - (2.0 * a + 0.05) * t * t / 2.0 + a * (a + 0.05) * t;
        let want = cube(1.0) - 2.0 * (cube((a + 0.05).min(1.0)) - cube(a.min(1.0)));
        let i1 = WithIntegrals::<Sys>::integrals(s.state()).unwrap().0;
        assert!((i1 - want).abs() < 0.01 * 0.05, "{a}: {i1} {want}");
    }
    assert!(cut < 180, "{cut}");
}

#[test]
fn r_10_event_width_is_absolute() {
    // x′ = ω, порог 0,5: ошибка x в событии — ω на ширину скобки. До 10⁵ рад/с
    // она меньше 10⁻⁷.
    for (w, limit) in [(1.0, 1e-12), (1e3, 1e-9), (1e5, 1e-7)] {
        let s = Sys::new(1, TimeLaw::Polynomial, move |_, d| d[0] = w).watch(0.5, |p| p.y[0]);
        let (_, out, end) = solve(s, &[0.0], (0, 0), &grid(0.0, 1.0 / w, 10));
        assert_eq!(end, Ok(()));
        let x = crossings(&out)[0].1 * w - 0.5;
        assert!(x.abs() < limit, "{w}: {x:e}");
    }
}

#[test]
fn touching_within_noise_is_one_answer() {
    // x = 1 − (t − 1)²: вершина на пороге с точностью до шума — событий нет.
    for gap in [1e-8, 1e-12, 1e-15, 0.0, -1e-15, -1e-12] {
        for n in [1, 7, 10] {
            let mut s = Sys::new(2, TimeLaw::Polynomial, |p, d| {
                d[0] = p.y[1];
                d[1] = -2.0;
            })
            .watch(1.0 + gap, |p| p.y[0]);
            s.noise = Box::new(|p| p.state(0));
            let (_, out, end) = solve(s, &[0.0, 2.0], (0, 0), &grid(0.0, 2.0, n));
            assert_eq!((end, crossings(&out).len()), (Ok(()), 0), "{gap:e} {n}");
        }
    }
}

// ------------------------------------------------------- R-5.6a-5: E_тр

#[test]
fn r_5_tolerance_counts_periods() {
    // ÿ = ω²(1 − y): без затухания ошибка растёт с числом периодов n;
    // κ = max(100; 3n) не превышена ни у y, ни у ẏ.
    for (w, t) in [(1.0, 50.0), (10.0, 50.0), (30.0, 50.0)] {
        for n in [20, 200, 2000] {
            let mut s = Sys::new(2, TimeLaw::Polynomial, move |p, d| {
                d[0] = p.y[1];
                d[1] = w * w * (1.0 - p.y[0]);
            });
            s.output = Box::new(|p| p.y[0]);
            let nodes = grid(0.0, t, n);
            let mut s = Dopri5::new(s, 0.0, &[0.0; 2], (0, 0), Options::default()).unwrap();
            let mut worst = 0.0_f64;
            for &node in &nodes {
                s.run(&[node], &(), &mut ()).unwrap();
                let kappa = (3.0 * w * node / (2.0 * PI)).max(100.0);
                // Верхние грани по всем s ≤ t: 1 − cos и ω·sin.
                let half = (w * node).min(PI);
                let (y, dy) = (1.0 - cos(half), w * sin(half.min(PI / 2.0)));
                let unit = |top: f64| kappa * (1e-9 * top + 1e-12);
                worst = worst.max((s.state()[0] - 1.0 + cos(w * node)).abs() / unit(y));
                worst = worst.max((s.state()[1] - w * sin(w * node)).abs() / unit(dy));
            }
            assert!(worst < 0.5, "{w} {n}: {worst}");
        }
    }
}
