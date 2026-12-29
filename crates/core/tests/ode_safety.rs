//! Молча неверного ответа быть не должно: контрпримеры ревью RV-5.6a-1 и
//! RV-5.6a-2.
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
    Cause, Delay, Delays, Direction, Dopri5, ErrorSignal, Event, Events, Kind, Options, Point,
    Probe, Quartic, Sink, Step, Surface, System, TimeLaw, Trajectory, WithIntegrals, resolution,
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
    terms: f64,
    output: Box<dyn Fn(&At) -> f64>,
    guard: Option<Box<dyn Fn(&At) -> f64>>,
    fifth: f64,
    noise: Box<dyn Fn(&Probe<'_, Mode>) -> f64>,
    surfaces: Box<dyn Fn(&Mode) -> Vec<Surface>>,
    known: Box<dyn Fn(&Mode) -> Option<f64>>,
    /// Точка слева, точка справа, причина, новый режим.
    switch: Box<dyn Fn(&At, &At, &Cause, &mut Mode) -> bool>,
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
            terms: 0.0,
            output: Box::new(|_| 0.0),
            guard: None,
            fifth: 0.0,
            noise: Box::new(|_| 0.0),
            surfaces: Box::new(|_| vec![]),
            known: Box::new(|_| None),
            switch: Box::new(|_, _, _, _| false),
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
    fn switch(&self, before: &At, at: &At, cause: &Cause, next: &mut Mode) -> bool {
        (self.switch)(before, at, cause, next)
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
    fn terms(&self, _: &At, out: &mut [f64]) {
        out[0] = self.terms;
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
        s.switch = Box::new(|_, _, cause, next| {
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
fn r_1_hidden_jump_of_a_guard_is_not_missed() {
    // Скачок до порога не доходит — события нет; проходит порог — оно на своём месте
    for (level, crossed) in [(5.0, 0), (0.5, 1), (1e-3, 1), (0.999, 1)] {
        let s = Sys::new(0, TimeLaw::Polynomial, |_, _| {})
            .watch(level, |p| if p.t < 0.4321 { 0.0 } else { 1.0 });
        let (s, out, end) = solve(s, &[], (0, 0), &[0.0, 1.0]);
        assert_eq!(end, Ok(()));
        assert!(s.coarse_from().is_some_and(|t| (t - 0.4321).abs() < 1e-6));
        let found = crossings(&out);
        assert_eq!(found.len(), crossed, "{level}");
        assert!(found.iter().all(|c| (c.1 - 0.4321).abs() < 1e-12), "{found:?}");
    }
    // И у функции, которую добавляет обёртка интегралов: ошибка e прыгает с 1 на 2, нуля
    // нет, |e| проинтегрирован верно: 0,4321 + 2·0,5679
    let mut s = Sys::new(1, TimeLaw::Polynomial, |_, d| d[0] = 1.0).watch(5.0, |p| p.y[0]);
    s.output = Box::new(|p| if p.t < 0.4321 { 1.0 } else { 2.0 });
    s.noise = Box::new(|_| 1e-9);
    let system = WithIntegrals::new(s);
    let mut s = Dopri5::new(system, 0.0, &[0.0; 3], (0, 0), Options::default()).unwrap();
    assert_eq!(s.run(&[0.0, 1.0], &(), &mut ()), Ok(()));
    assert!((s.state()[1] - 1.5679).abs() < 1e-9, "{:?}", s.state());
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
    s.switch = Box::new(|_, _, cause, next| {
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
    s.switch = Box::new(move |_, p, cause, next| {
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
    s.switch = Box::new(|_, p, cause, next| {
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
            s.switch = Box::new(|_, _, cause, next| {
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

// ------------------------------------------------------- R-5.6a-13: левая точка

/// W = 1/(p + 1), G = 0,5e^(−0,5p), люфт (k = 1; a = 0,2), f = t, v — ступень 1
/// в t = 1: ξ = t + v − 0,5u(t − 0,5), u = N(ξ). Сигналы истории — u и u̇:
/// скорость нужна, чтобы заметить разворот входа.
struct Lash([Delay; 2]);

/// Применена ли ступень v; сторона контакта; удержанный выход.
type LashMode = (bool, i8, f64);

const GAP: f64 = 0.2;

impl Lash {
    fn new() -> Self {
        Self([0, 1].map(|signal| Delay { signal, tau: 0.5, direct: true }))
    }
    /// ξ, u, ξ̇, u̇.
    fn values(p: &Point<'_, LashMode>) -> [f64; 4] {
        let &(v, contact, held) = p.mode;
        let x = p.t + f64::from(u8::from(v)) - 0.5 * p.delayed[0];
        let dx = 1.0 - 0.5 * p.delayed[1];
        if contact == 0 { [x, held, dx, 0.0] } else { [x, x - GAP * f64::from(contact), dx, dx] }
    }
}

impl System for Lash {
    type Mode = LashMode;
    none!(polynomial);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, p: &Point<'_, LashMode>, dy: &mut [f64]) {
        dy[0] = Self::values(p)[1] - p.y[0];
    }
    fn next_known(&self, mode: &LashMode) -> Option<f64> {
        (!mode.0).then_some(1.0)
    }
    fn switch(
        &self,
        before: &Point<'_, LashMode>,
        at: &Point<'_, LashMode>,
        cause: &Cause,
        next: &mut LashMode,
    ) -> bool {
        let held = Self::values(before)[1];
        match cause {
            Cause::Start { until } | Cause::Jump { until } => {
                next.0 |= *until >= 1.0;
                let x = Self::values(&Point { mode: next, ..*at })[0];
                next.1 = i8::from(x - GAP >= held) - i8::from(x + GAP <= held);
            }
            Cause::Cross(s) => next.1 = [1, -1, 0, 0][s.id],
        }
        next.2 = held;
        false
    }
    fn delays(&self) -> Option<&dyn Delays<LashMode>> {
        Some(self)
    }
    fn events(&self) -> Option<&dyn Events<LashMode>> {
        Some(self)
    }
    fn outputs(&self) -> usize {
        1
    }
    fn output(&self, p: &Point<'_, LashMode>, _: &[f64], out: &mut [f64]) {
        out[0] = Self::values(p)[1];
    }
}

impl Delays<LashMode> for Lash {
    fn inputs(&self) -> &[Delay] {
        &self.0
    }
    fn signals(&self) -> usize {
        2
    }
    fn record(&self, p: &Point<'_, LashMode>, out: &mut [f64]) {
        let [_, u, _, du] = Self::values(p);
        out.copy_from_slice(&[u, du]);
    }
}

impl Events<LashMode> for Lash {
    fn guards(&self) -> usize {
        2
    }
    fn guard(&self, p: &Point<'_, LashMode>, out: &mut [f64]) {
        let [x, _, dx, _] = Self::values(p);
        out.copy_from_slice(&[x, dx]);
    }
    fn guard_fifth(&self, _: usize, _: f64, _: f64, _: &LashMode) -> f64 {
        0.0
    }
    fn noise(&self, guard: usize, probe: &Probe<'_, LashMode>) -> f64 {
        0.5 * probe.delayed(guard)
    }
    fn surfaces(&self, &(_, contact, held): &LashMode, out: &mut Vec<Surface>) {
        let mut add = |id, guard, level, direction| {
            out.push(Surface { id, guard, level, direction });
        };
        match contact {
            0 => {
                add(0, 0, held + GAP, Direction::Up);
                add(1, 0, held - GAP, Direction::Down);
            }
            1 => add(2, 1, 0.0, Direction::Down),
            _ => add(3, 1, 0.0, Direction::Up),
        }
    }
}

#[test]
fn r_13_lash_remembers_the_output_before_a_delayed_jump() {
    // u кусочно-линейна: (начало, наклон, сдвиг). В 1,5 через G приходит скачок
    // u, вход падает на 0,5, и люфт упирается с другой стороны: 1,975 → 1,875.
    let pieces = [
        (0.0, 0.0, 0.0),
        (0.2, 1.0, -0.2),
        (0.7, 0.5, 0.15),
        (1.0, 0.5, 1.15),
        (1.2, 0.75, 0.85),
        (1.5, 0.0, 1.875),
        (2.0, 0.0, 0.0),
    ];
    // y(2) = Σ ∫e^(s−2)(ks + b)ds.
    let y: f64 = pieces
        .windows(2)
        .map(|w| {
            let ((a, k, b), (end, ..)) = (w[0], w[1]);
            let part = |s: f64| exp(s - 2.0) * (k * s + b - k);
            part(end) - part(a)
        })
        .sum();
    assert!((y - 1.254_2).abs() < 5e-5);
    for n in [1, 20, 200] {
        let mut out = Trajectory::new();
        let mode = (false, 0, 0.0);
        let mut s = Dopri5::new(Lash::new(), 0.0, &[0.0], mode, Options::default()).unwrap();
        s.run(&grid(0.0, 2.0, n), &(), &mut out).unwrap();
        assert!((s.state()[0] - y).abs() < 1e-9, "{n}: {}", s.state()[0]);
        // Стороны непрерывных переключений отличаются на ошибку момента.
        let jumps: Vec<_> = out.jumps(0).filter(|j| (j.1 - j.2).abs() > 1e-6).collect();
        assert_eq!(jumps.len(), 2, "{jumps:?}");
        for (got, want) in jumps.iter().zip([(1.0, 0.65, 1.65), (1.5, 1.975, 1.875)]) {
            let off = (got.0 - want.0).abs() + (got.1 - want.1).abs() + (got.2 - want.2).abs();
            assert!(off < 1e-9, "{got:?}");
        }
    }
}

// ------------------------------------------------------- R-5.6a-15: первый шаг

/// Мода 3,9 ± j√419/10: на шаге 1 с оценка ошибки пары — ноль.
const ROOT: (f64, f64) = (3.9, 2.046_948_949_045_872_4);

fn mode(a: f64, b: f64) -> [f64; 2] {
    [ROOT.0 * a - ROOT.1 * b, ROOT.1 * a + ROOT.0 * b]
}

/// e^(Λt)·(1; 0).
fn growth(t: f64) -> [f64; 2] {
    let e = exp(ROOT.0 * t);
    [e * cos(ROOT.1 * t), e * sin(ROOT.1 * t)]
}

fn relative(got: &[f64], want: [f64; 2]) -> f64 {
    let size = (want[0] * want[0] + want[1] * want[1]).sqrt();
    let (a, b) = (got[0] - want[0], got[1] - want[1]);
    (a * a + b * b).sqrt() / size
}

/// ẏ = Λy + (t; 0) из нуля: Λ⁻²(e^(Λt) − 1 − Λt)·(1; 0).
fn ramp(t: f64) -> [f64; 2] {
    let m = ROOT.0 * ROOT.0 + ROOT.1 * ROOT.1;
    let back = |[a, b]: [f64; 2]| [(ROOT.0 * a + ROOT.1 * b) / m, (-ROOT.1 * a + ROOT.0 * b) / m];
    let [a, b] = growth(t);
    let i = back([1.0, 0.0]);
    let i2 = back(back([a - 1.0, b]));
    [i2[0] - t * i[0], i2[1] - t * i[1]]
}

#[test]
fn r_15_first_step_is_checked_twice() {
    // F(0) = 0: масштаба нет ни у состояния, ни у правой части.
    let s = Sys::new(2, TimeLaw::Polynomial, |p, d| {
        let [a, b] = mode(p.y[0], p.y[1]);
        d.copy_from_slice(&[a + p.t, b]);
    });
    let (s, _, end) = solve(s, &[0.0; 2], (0, 0), &[0.0, 10.0]);
    assert_eq!(end, Ok(()));
    assert!(relative(s.state(), ramp(10.0)) < 1e-6, "{:?}", s.stats());
    // Рядом большая медленная координата.
    for amplitude in [1.0, 1e-2, 1e-4, 1e-6] {
        let s = Sys::new(3, TimeLaw::Polynomial, |p, d| {
            d[..2].copy_from_slice(&mode(p.y[0], p.y[1]));
            d[2] = 1.0;
        });
        let (s, _, end) = solve(s, &[amplitude, 0.0, 1e3], (0, 0), &[0.0, 10.0]);
        assert_eq!(end, Ok(()));
        let want = growth(10.0).map(|x| x * amplitude);
        assert!(relative(s.state(), want) < 1e-6, "{amplitude:e}: {:?}", s.state());
    }
}

#[test]
fn r_15_step_after_an_event_is_checked_twice() {
    // До скачка в t = 1 система в покое, и шаг дорос до интервала. Первый шаг
    // после скачка — тоже 1 с: сравнить его оценку не с чем.
    for n in [2, 4] {
        let mut s = Sys::new(2, TimeLaw::Polynomial, |p, d| {
            let [a, b] = mode(p.y[0], p.y[1]);
            d.copy_from_slice(&[a + p.mode.0 as f64, b]);
        });
        s.known = Box::new(|m| (m.0 == 0).then_some(1.0));
        s.switch = Box::new(|_, _, cause, next| {
            next.0 = i64::from(matches!(cause, Cause::Jump { .. }));
            false
        });
        let (s, _, end) = solve(s, &[0.0; 2], (0, 0), &grid(0.0, n as f64, n));
        assert_eq!(end, Ok(()));
        // ∫e^(Λs)ds·(1; 0) = Λ⁻¹(e^(Λt) − 1).
        let [a, b] = growth(n as f64 - 1.0);
        let m = ROOT.0 * ROOT.0 + ROOT.1 * ROOT.1;
        let (a, b) = (a - 1.0, b);
        let want = [(ROOT.0 * a + ROOT.1 * b) / m, (-ROOT.1 * a + ROOT.0 * b) / m];
        assert!(relative(s.state(), want) < 1e-6, "{n}: {:?} {want:?}", s.state());
    }
}

// ------------------------------------------------------- R-5.6a-16…18

#[test]
fn r_16_noise_includes_the_rounding_of_large_terms() {
    // ξ = f − (y + z), f = B + a, z = B, ẏ = 1: нуль ξ — в t = a.
    for big in [1e4, 1e6, 1e8] {
        for a in [0.5, 1e-3] {
            let mut s = Sys::new(1, TimeLaw::Polynomial, |_, d| d[0] = 1.0)
                .watch(0.0, move |p| (p.y[0] + big) - (big + a));
            s.noise = Box::new(move |p| p.state(0) + p.rounding(2.0 * big));
            let (_, out, end) = solve(s, &[0.0], (0, 0), &grid(0.0, 1.0, 1000));
            assert_eq!(end, Ok(()), "{big:e} {a}");
            let t = crossings(&out)[0].1;
            assert!((t - a).abs() < 4e-16 * big + 1e-12, "{big:e} {a}: {t}");
        }
    }
}

/// Импульс площади 1 с началом `a` и шириной `d`: высота — по фронтам f64.
fn narrow_pulse(a: f64, d: f64) -> (Result<(), Error>, f64, usize) {
    let b = a + d;
    let level = 1.0 / (b - a);
    let mut s = Sys::new(1, TimeLaw::Polynomial, move |p, y| {
        y[0] = if p.mode.0 == 1 { level } else { 0.0 };
    });
    s.known = Box::new(move |m| [Some(a), Some(b), None][m.0 as usize]);
    s.switch = Box::new(move |_, _, cause, next| {
        if let Cause::Jump { until } = cause {
            next.0 = i64::from(a <= *until) + i64::from(b <= *until);
        }
        false
    });
    let (s, out, end) = solve(s, &[0.0], (0, 0), &grid(0.0, 2.0 * a, 100));
    (end, s.state()[0], out.events.len())
}

#[test]
fn r_17_pulse_wider_than_the_resolution_keeps_its_area() {
    assert_eq!((resolution(0.0), resolution(-1.0)), (resolution(1.0), resolution(1.0)));
    assert!((resolution(3.0) / 3.0 - 1.776e-15).abs() < 1e-18);
    for a in [1.0, 37.5] {
        for d in [1e-3, 1e-6, 1e-9, 1e-12, 1.3 * resolution(a)] {
            let (end, area, events) = narrow_pulse(a, d);
            assert_eq!((end, events), (Ok(()), 3), "{a} {d:e}");
            assert!((area - 1.0).abs() < 1e-14, "{a} {d:e}: {area}");
        }
        // Уже разрешения фронты сливаются — это граница, которую обязана
        // проверить система.
        assert_eq!(narrow_pulse(a, 0.7 * resolution(a)), (Ok(()), 0.0, 2));
    }
}

/// Реле ±1 с полосой ±0,1, ẏ = u, x = 0,5 − y(t − 0,2).
fn delayed_loop(noise: impl Fn(&Probe<'_, Mode>) -> f64 + 'static) -> Sys {
    let mut s = Sys::new(1, TimeLaw::Polynomial, |p, d| d[0] = p.mode.0 as f64);
    s.delays = vec![Delay { signal: 0, tau: 0.2, direct: true }];
    s.record = Box::new(|p| p.y[0]);
    s.guard = Some(Box::new(|p| 0.5 - p.delayed[0]));
    s.noise = Box::new(noise);
    s.surfaces = Box::new(|m| {
        let down = m.0 > 0;
        vec![if down { surface(0, -0.1, Direction::Down) } else { surface(1, 0.1, Direction::Up) }]
    });
    s.switch = Box::new(|_, _, cause, next| {
        next.0 = match cause {
            Cause::Start { .. } => 1,
            Cause::Cross(s) => [-1, 1][s.id],
            Cause::Jump { .. } => next.0,
        };
        matches!(cause, Cause::Cross(_))
    });
    s
}

#[test]
fn r_18_noise_that_hides_events_is_refused() {
    // Верный порог: цикл между 0,2 и 0,8 с периодом 1,2. Пересечения — в узлах
    // сетки, поэтому каждое опаздывает на время выхода из шума.
    let (s, out, end) =
        solve(delayed_loop(|p| p.delayed(0)), &[0.0], (0, 0), &grid(0.0, 10.0, 100));
    assert_eq!(end, Ok(()));
    assert_eq!(crossings(&out).len(), 16);
    assert!((s.state()[0] - 0.4).abs() < 1e-7, "{}", s.state()[0]);
    for noise in [0.02, 0.3, 10.0] {
        for n in [1, 100] {
            let s = delayed_loop(move |_| noise);
            let (s, _, end) = solve(s, &[0.0], (0, 0), &grid(0.0, 10.0, n));
            assert_eq!(end, Err(Error::EventFailure), "{noise} {n}: {}", s.state()[0]);
            assert!(s.time() < 2.5, "{}", s.time());
        }
    }
    // Порог с большим запасом, но без пропусков, — не ошибка.
    let (s, _, end) = solve(delayed_loop(|_| 1e-7), &[0.0], (0, 0), &grid(0.0, 10.0, 100));
    assert_eq!(end, Ok(()));
    assert!((s.state()[0] - 0.4).abs() < 1e-6);
}

#[test]
fn r_18_uncounted_sliding_is_refused() {
    // ẏ₀ = y₁ − u, u = sign y₀ без полосы: после нуля — скольжение. Система
    // по ошибке отвечает «в счётчик не входит».
    for (level, limit) in [(0.0, 1), (1.0, 1), (1.0, 200)] {
        let mut s = Sys::new(2, TimeLaw::Polynomial, move |p, d| {
            d[0] = p.y[1] - p.mode.0 as f64;
            d[1] = -p.y[1];
        });
        s.guard = Some(Box::new(|p| p.y[0]));
        s.noise = Box::new(|p| p.state(0));
        s.surfaces = Box::new(move |m| {
            vec![surface(0, level, if m.0 > 0 { Direction::Down } else { Direction::Up })]
        });
        s.switch = Box::new(|_, _, cause, next| {
            if matches!(cause, Cause::Cross(_)) {
                next.0 = -next.0;
            }
            false
        });
        let (s, _, end) = solve(s, &[level + 0.2, 0.1], (1, 0), &grid(0.0, 1.0, limit));
        assert_eq!(end, Err(Error::Sliding));
        assert!(s.stats().accepted < 5000, "{:?}", s.stats());
        assert!((s.time() - 0.2).abs() < 0.05, "{}", s.time());
    }
}

// ------------------------------------------------------- 5.6: короткий шаг и история

/// Два события через `gap` после t = 1 и сигнал истории `record`.
fn short_step(gap: f64, terms: f64, record: impl Fn(&At) -> f64 + 'static) -> Done {
    let mut s = Sys::new(1, TimeLaw::Polynomial, |p, d| d[0] = p.delayed[0]);
    s.delays = vec![Delay { signal: 0, tau: 0.5, direct: false }];
    s.record = Box::new(record);
    s.terms = terms;
    let times = [1.0, 1.0 + gap, f64::INFINITY];
    s.known = Box::new(move |m| Some(times[m.0 as usize]).filter(|t| t.is_finite()));
    s.switch = Box::new(move |_, _, cause, next| {
        if let Cause::Jump { until } = cause {
            next.0 = times.iter().filter(|t| *t <= until).count() as i64;
        }
        false
    });
    solve(s, &[0.0], (0, 0), &grid(0.0, 2.0, 20))
}

#[test]
fn m_f_016_instant_return_is_sliding() {
    // Функция события зависит от режима: каждый режим сразу требует другого, а
    // время не движется
    let mut s = Sys::new(1, TimeLaw::Polynomial, |_, d| d[0] = -1.0);
    s.guard = Some(Box::new(|p| p.y[0] - 0.1 * p.mode.0 as f64));
    s.noise = Box::new(|p| p.state(0));
    s.surfaces =
        Box::new(|m| vec![surface(0, 0.0, if m.0 > 0 { Direction::Down } else { Direction::Up })]);
    s.switch = Box::new(|_, _, cause, next| {
        let crossed = matches!(cause, Cause::Cross(_));
        if crossed {
            next.0 = -next.0;
        }
        crossed
    });
    let (s, _, end) = solve(s, &[0.5], (1, 0), &grid(0.0, 1.0, 10));
    assert_eq!(end, Err(Error::Sliding));
    assert!((s.time() - 0.4).abs() < 1e-9, "{}", s.time());
    assert!(s.stats().accepted < 50, "{:?}", s.stats());
}

#[test]
fn steep_signal_near_zero_on_a_short_step() {
    // Сигнал 10⁶(t − 1) на шаге в 10⁻¹³ с: время стоит с ошибкой 10⁻¹⁶, значение —
    // 10⁻¹⁰, а сам сигнал не больше 10⁻⁷. Делить шаг бесполезно.
    let record = |p: &At| 1e6 * (p.t - 1.0);
    // Слагаемые в 500 раз меньше крутизны: спасает округление времени, а не их
    for (gap, terms) in [(1e-9, 2e6), (2.3e-13, 2e6), (1e-14, 2e6), (2.3e-13, 2e3)] {
        let (s, _, end) = short_step(gap, terms, record);
        assert_eq!(end, Ok(()), "{gap:e}");
        // ∫ 10⁶(t − 1,5)dt на [0,5; 2]
        assert!((s.state()[0] + 375_000.0).abs() < 1e-6, "{}", s.state()[0]);
    }
    // Слагаемые не названы: обычный шаг не проходит, запасной учитывает округление
    // времени сам
    let (s, _, end) = short_step(2.3e-13, 0.0, record);
    assert_eq!(end, Ok(()));
    assert!((s.state()[0] + 375_000.0).abs() < 1e-6, "{}", s.state()[0]);
    assert!(s.stats().coarse > 0 && s.coarse_from().is_some_and(|t| (0.9..1.1).contains(&t)));
    assert_eq!(short_step(1e-9, 2e6, record).0.coarse_from(), None);
}

/// Крутой сигнал с необъявленным скачком. В истории он обязан остаться отказом, хотя
/// запасной шаг терпимее обычного. У функции события скачок через порог обязан дать
/// пересечение на своём месте.
#[test]
fn m_f_013_coarse_step_does_not_hide_a_jump() {
    let mut rng = Rng(7);
    for i in 0..300 {
        // Скачок — в любом месте шага и рядом с его концами
        let at = 0.2 + 1.7 * (f64::from(i) + rng.uniform(0.0, 1.0)) / 300.0;
        // Наклон, при котором без скачка нужен запасной шаг и он проходит
        let slope = rng.log(1.0, 1e6);
        // Скачок меньше обычного допуска сигнала — не скачок
        let size = slope * rng.log(1e-7, 1e3);
        let signal = move |p: &At| slope * (p.t - 1.0) + if p.t < at { 0.0 } else { size };
        let (s, _, end) = short_step(0.1, 0.0, signal);
        assert_eq!(end, Err(Error::StepAccuracy), "{at} {size:e} {slope:e}");
        assert!((s.time() - at).abs() < 1e-9 * (1.0 + slope / size), "{} {at}", s.time());
        let level = slope * (at - 1.0) + 0.5 * size;
        let watched = Sys::new(0, TimeLaw::Polynomial, |_, _| {}).watch(level, signal);
        let (_, out, end) = solve(watched, &[], (0, 0), &[0.0, 2.0]);
        assert_eq!(end, Ok(()), "{at} {size:e} {slope:e}");
        let found = crossings(&out);
        assert_eq!(found.len(), 1, "{at} {size:e} {slope:e}");
        assert!((found[0].1 - at).abs() < 1e-12, "{found:?} {at}");
    }
}

/// Необъявленный скачок правой части шаг находит сам или отказывает. Запасной шаг
/// сдвигает его меньше чем на 10⁻¹³ с — вдесятеро точнее, чем допускает момент события.
#[test]
fn m_f_013_coarse_step_keeps_a_jump_of_the_rate_in_place() {
    let mut coarse = 0;
    for (i, at) in [0.4321, 0.7, 0.123_456, 0.999, 1.5].into_iter().enumerate() {
        for size in [1e-3, 1.0, 1e6, 1e12] {
            let s = Sys::new(1, TimeLaw::Polynomial, move |p, d| {
                d[0] = if p.t < at { 0.0 } else { size };
            });
            let (s, _, end) = solve(s, &[0.0], (0, 0), &grid(0.0, 2.0, 10 + i));
            if end.is_err() {
                // Рост с нуля быстрее времени: до верного ответа не дойти
                assert_eq!((end, size > 1.0), (Err(Error::StepAccuracy), true), "{at} {size:e}");
                assert!((s.time() - at).abs() < 1e-12);
                continue;
            }
            let shift = (s.state()[0] / size - (2.0 - at)).abs();
            assert!(shift < 1e-13 + 1e-10 / size, "{at} {size:e} {shift:e}");
            coarse += s.stats().coarse;
        }
    }
    assert!(coarse > 0);
}

/// BUG-007 в чистом виде: y = 5·10⁹ − s⁶, s = 10¹⁰(t − 1). У нуля допуск координаты
/// исчезает, а скорость там 10¹⁹: за наименьший шаг y меняется на 10⁴. Пройдёт ли
/// обычный шаг, решала сетка.
#[test]
fn m_f_013_fast_pass_through_zero() {
    let mut coarse = 0;
    for n in [1, 2, 3, 5, 10, 50, 200] {
        let s = Sys::new(1, TimeLaw::Polynomial, |p, d| {
            let s = 1e10 * (p.t - 1.0);
            d[0] = -6e10 * s * s * s * s * s;
        });
        let nodes: Vec<f64> = (0..=n).map(|i| 1.0 + 1e-8 * i as f64 / n as f64).collect();
        let (s, _, end) = solve(s, &[5e9], (0, 0), &nodes);
        assert_eq!(end, Ok(()), "{n}");
        let last = 1e10 * (nodes[n] - 1.0);
        let want = 5e9 - last * last * last * last * last * last;
        assert!((s.state()[0] / want - 1.0).abs() < 1e-7, "{n}: {} {want}", s.state()[0]);
        coarse += s.stats().coarse;
    }
    assert!(coarse > 0);
}

#[test]
fn signal_with_large_terms_near_zero() {
    // Слагаемые 10⁶, сумма порядка 10⁻³: округление 10⁻¹⁰ больше допуска.
    let record = |p: &At| (p.t * 1e-3 + 1e6) - 1e6;
    assert_eq!(short_step(0.1, 0.0, record).2, Err(Error::StepAccuracy));
    let (s, _, end) = short_step(0.1, 2e6, record);
    assert_eq!(end, Ok(()));
    assert!((s.state()[0] - 1.125e-3).abs() < 1e-9);
    // Необъявленный скачок названные слагаемые не прячут
    let hidden = |p: &At| if p.t < 0.4321 { 0.0 } else { 1.0 };
    assert_eq!(short_step(0.1, 10.0, hidden).2, Err(Error::StepAccuracy));
    // …даже если он много меньше их: предел запаса — 10⁻¹¹ суммы
    let small = |p: &At| if p.t < 0.4321 { 0.0 } else { 2e-9 };
    assert_eq!(short_step(0.1, 10.0, small).2, Err(Error::StepAccuracy));
}

// ------------------------------------------------------- 5.6: шаги для приёмника

/// Запоминает шаги; `limit` — сколько ещё принять.
#[derive(Default)]
struct Steps(Vec<[Quartic; 2]>, Vec<f64>, Option<usize>);

impl Sink for Steps {
    fn node(&mut self, _: f64, _: &[f64]) -> Result<(), Error> {
        Ok(())
    }
    fn event(&mut self, e: Event) -> Result<(), Error> {
        // Шаг приходит раньше события в его конце
        assert!(self.0.last().is_none_or(|s| s[0].end == e.t));
        self.1.push(e.t);
        Ok(())
    }
    fn step(&mut self, step: &Step<'_>) -> Result<(), Error> {
        if self.2 == Some(self.0.len()) {
            return Err(Error::HistoryMemory);
        }
        assert_eq!(step.combine(7, &[1.0]).value(step.start()), 0.0);
        self.0.push([step.combine(0, &[1.0]), step.combine(0, &[2.0, -1.0])]);
        Ok(())
    }
}

#[test]
fn steps_carry_the_dense_output() {
    // Y = (sin t, cos t); порог sin t = 0,5
    let system = || {
        Sys::new(2, TimeLaw::Polynomial, |p, d| d.copy_from_slice(&[p.y[1], -p.y[0]]))
            .watch(0.5, |p| p.y[0])
    };
    let new = || Dopri5::new(system(), 0.0, &[0.0, 1.0], (0, 0), Options::default()).unwrap();
    let mut s = new();
    let mut out = Steps::default();
    s.run(&[0.0, 5.0], &(), &mut out).unwrap();
    assert_eq!((out.0.len() as u64, out.0[0][0].start), (s.stats().accepted, 0.0));
    assert_eq!(out.0.last().unwrap()[0].end, 5.0);
    assert!(out.0.windows(2).all(|w| w[0][0].end == w[1][0].start));
    // Событие стоит на границе шага
    assert!(out.1[1..].iter().all(|t| out.0.iter().any(|s| s[0].end == *t)));
    for [first, mix] in &out.0 {
        for i in 0..=8 {
            let t = first.start + (first.end - first.start) * f64::from(i) / 8.0;
            assert!((first.value(t) - sin(t)).abs() < 1e-8);
            assert!((first.rate(t) - cos(t)).abs() < 1e-6, "{t}");
            assert!((mix.value(t) - 2.0 * sin(t) + cos(t)).abs() < 2e-8);
        }
        // На концах наклон — правая часть; за краем — край
        for t in [first.start, first.end] {
            assert!((first.rate(t) - cos(t)).abs() < 1e-8);
        }
        assert_eq!(first.value(first.end + 1.0), first.value(first.end));
        assert_eq!(first.value(first.start - 1.0), first.value(first.start));
    }
    // Отказ приёмника: шаг не принят, готовое стоит на конце прошлого
    let mut s = new();
    let mut part = Steps(vec![], vec![], Some(7));
    assert_eq!(s.run(&[0.0, 5.0], &(), &mut part), Err(Error::HistoryMemory));
    assert_eq!((s.stats().accepted, s.time()), (7, part.0[6][0].end));
}
