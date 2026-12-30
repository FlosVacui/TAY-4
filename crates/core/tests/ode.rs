//! Интеграторы `core::ode` против аналитики (М-F-010…017, 019).
#![allow(clippy::unwrap_used, clippy::excessive_precision, missing_docs, unreachable_pub)]

#[path = "../examples/support/ode_systems.rs"]
mod systems;

use std::sync::atomic::{AtomicU64, Ordering};

use systems::{Feedback, Plant, RelayLaw, RelayLoop, SampledRelay, Smooth, Wavy, grid, none};
use tay4_core::cancel::Cancel;
use tay4_core::math::{exp, sin};
use tay4_core::ode::compat::{
    Node, RightSums, Rk4, Sampled, Side, StepDelay, check_rk4_step, delay_steps, rk4_factor,
    rk4_is_unstable,
};
use tay4_core::ode::{
    Cause, Delay, Delays, Direction, Dopri5, ErrorSignal, Event, Events, Kind, Options, Point,
    Probe, Sink, Step, Surface, System, TimeLaw, Trajectory, WithIntegrals,
};
use tay4_core::poly::RBig;
use tay4_core::{Complex, Error, Result};

/// Допуск траектории E_тр (`tolerances.md`, таблица 5.1).
fn tolerance(top: f64) -> f64 {
    100.0 * (1e-9 * top + 1e-12)
}

fn start<S: System>(system: S, y: &[f64], mode: S::Mode) -> Dopri5<S> {
    Dopri5::new(system, 0.0, y, mode, Options::default()).unwrap()
}

fn run<S: System>(system: S, y: &[f64], mode: S::Mode, nodes: &[f64]) -> (Dopri5<S>, Trajectory) {
    let mut out = Trajectory::new();
    let mut solver = start(system, y, mode);
    solver.run(nodes, &(), &mut out).unwrap();
    (solver, out)
}

/// Наибольшее отношение |y − точное| к E_тр.
fn worst(out: &Trajectory, exact: impl Fn(f64) -> f64) -> f64 {
    let (mut top, mut worst) = (0.0_f64, 0.0_f64);
    for (&t, y) in out.times().iter().zip(out.column(0)) {
        let want = exact(t);
        top = top.max(want.abs());
        worst = worst.max((y - want).abs() / tolerance(top));
    }
    worst
}

fn switches(out: &Trajectory) -> Vec<f64> {
    out.events.iter().filter(|e| matches!(e.kind, Kind::Cross(_))).map(|e| e.t).collect()
}

#[test]
fn m_f_003_autonomous_control_number() {
    let (s, out) =
        run(Smooth(1, |_, y: &[f64], d: &mut [f64]| d[0] = -y[0]), &[2.0], (), &grid(0.0, 1.0, 10));
    assert!((s.state()[0] - 0.735_758_882_343).abs() < 1e-9);
    assert_eq!((out.times().len(), out.row(0), out.row(11)), (11, Some(&[2.0][..]), None));
    assert_eq!((s.time(), s.stats().rejected), (1.0, 0));
}

#[test]
fn m_f_013_first_step() {
    // Первый принятый шаг: расчёт, которому разрешён один.
    let first = |c: f64, k: f64, y: f64, t: f64, nodes: &[f64]| {
        let f = move |_: f64, y: &[f64], d: &mut [f64]| d[0] = c + k * y[0];
        let options = Options { max_steps: 1, ..Options::default() };
        let mut s = Dopri5::new(Smooth(1, f), t, &[y], (), options).unwrap();
        assert_eq!(s.run(nodes, &(), &mut ()), Err(Error::StepBudget));
        s.time() - t
    };
    let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 1e-6, "{a} {b}");
    // Постоянная скорость из нуля: h₀ = h_в/10, где бы расчёт ни начался.
    near(first(1.0, 0.0, 0.0, 0.0, &[0.0, 2.0]), 0.2);
    near(first(1.0, 0.0, 0.0, 5.0, &[5.0, 7.0]), 0.2);
    near(first(1.0, 0.0, 0.0, 5.0, &[7.0]), 0.2);
    near(first(-1.0, 0.0, 0.0, -5.0, &[-3.0, 0.0]), 0.2);
    // Ни состояние, ни правая часть масштаба не задают.
    near(first(4.0, 0.0, -2.0, 0.0, &[0.0, 2.0]), 0.2);
    near(first(0.0, -1.0, 0.0, 0.0, &[0.0, 2.0]), 0.2);
    // Правая часть меняется быстро: шаг делится пополам, пока не примут оба.
    near(first(3.0, -8.0, 0.0, 0.0, &[0.0, 2.0]), 0.2 / 64.0);
    // Проба h₀/2, проба h₀, дальше — по одной: 6 + 6 и ещё 6. Правая часть в
    // начале считается дважды: до события начала и после него.
    let calls = |max_steps| {
        let count = core::cell::Cell::new(0);
        let f = |_: f64, _: &[f64], d: &mut [f64]| {
            count.set(count.get() + 1);
            d[0] = 1.0;
        };
        let options = Options { max_steps, ..Options::default() };
        let mut s = Dopri5::new(Smooth(1, f), 0.0, &[0.0], (), options).unwrap();
        assert_eq!(s.run(&[0.0, 1e3], &(), &mut ()), Err(Error::StepBudget));
        count.get()
    };
    assert_eq!((calls(1), calls(2)), (14, 20));
    let grow = |_: f64, y: &[f64], d: &mut [f64]| d[0] = y[0] + 1.0;
    let (s, _) = run(Smooth(1, grow), &[0.0], (), &[0.0, 10.0]);
    assert!((s.state()[0] / (exp(10.0) - 1.0) - 1.0).abs() < 1e-7);
}

/// Шаг, равный шагу выдачи: контроль отключён огромным допуском.
fn fixed_step(n: usize) -> f64 {
    let f = |t: f64, y: &[f64], d: &mut [f64]| {
        d[0] = y[1];
        d[1] = -y[0] + sin(2.0 * t);
    };
    let options = Options { atol: 1e9, ..Options::default() };
    let mut s = Dopri5::new(Wavy(2, f, 2.0), 0.0, &[1.0, 0.0], (), options).unwrap();
    // Первый интервал короткий: шаг h₀ успевает вырасти до шага сетки.
    s.run(&[0.0, 1e-3], &(), &mut ()).unwrap();
    s.run(&grid(1e-3, 4.0, n)[1..], &(), &mut ()).unwrap();
    let t = 4.0;
    let want = tay4_core::math::cos(t) + (2.0 * sin(t) - sin(2.0 * t)) / 3.0;
    (s.state()[0] - want).abs()
}

#[test]
fn m_f_013_order_five() {
    let e: Vec<f64> = [40, 80, 160].map(fixed_step).to_vec();
    for w in e.windows(2) {
        let order = tay4_core::math::ln(w[0] / w[1]) / tay4_core::math::ln(2.0);
        assert!((4.7..5.4).contains(&order), "{order} {e:?}");
    }
}

#[test]
fn m_f_018_unit_feedback_control_number() {
    let (_, out) =
        run(Feedback::new(Plant::new(&[2.0], &[1.0, 1.0]), 0.0), &[0.0], (), &grid(0.0, 2.0, 2000));
    let last = out.row(2000).unwrap();
    assert!((last[0] - 0.665_014_165_216).abs() < 1e-11);
    assert!((last[1] - 0.004_957_504_353).abs() < 1e-10);
    assert_eq!(out.row(0), Some(&[0.0, 2.0][..]));
}

/// Реакция разомкнутого W = e^(−τp)/(p + 1): вход f = 1 приходит через историю.
struct OpenDelay([Delay; 1]);

impl System for OpenDelay {
    type Mode = ();
    none!(polynomial jumps switch events);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, at: &Point<'_, ()>, dy: &mut [f64]) {
        dy[0] = at.delayed[0] - at.y[0];
    }
    fn outputs(&self) -> usize {
        2
    }
    fn output(&self, at: &Point<'_, ()>, dy: &[f64], out: &mut [f64]) {
        out.copy_from_slice(&[at.y[0], dy[0]]);
    }
    fn delays(&self) -> Option<&dyn Delays<()>> {
        Some(self)
    }
}

impl Delays<()> for OpenDelay {
    fn inputs(&self) -> &[Delay] {
        &self.0
    }
    fn signals(&self) -> usize {
        1
    }
    fn record(&self, _: &Point<'_, ()>, out: &mut [f64]) {
        out[0] = 1.0;
    }
}

#[test]
fn m_f_010_open_loop_delay() {
    let open = |tau| OpenDelay([Delay { signal: 0, tau, direct: false }]);
    let (_, out) = run(open(0.035), &[0.0], (), &[0.0, 0.035, 0.1, 0.2, 1.0]);
    assert_eq!(out.row(0), Some(&[0.0, 0.0][..]));
    // В момент прихода y = 0, правая производная 1.
    assert_eq!(out.row(1), Some(&[0.0, 1.0][..]));
    assert!((out.row(2).unwrap()[0] - 0.062_932_536_62).abs() < 1e-11);
    assert!((out.row(4).unwrap()[0] - (1.0 - exp(-0.965))).abs() < 1e-10);
    // Журнал: начало и приход скачка со сторонами 0 и 1.
    let arrival = &out.events[1];
    assert_eq!((arrival.t, arrival.left[1], arrival.right[1]), (0.035, 0.0, 1.0));
    // Метод шагов: шаг не длиннее запаздывания.
    let (s, _) = run(open(0.01), &[0.0], (), &[0.0, 1.0]);
    assert!(s.stats().accepted >= 100);
}

/// Реакция 1/(p + 1)^m на единичную ступеньку.
fn lag_step(m: u32, t: f64) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    let (mut term, mut sum) = (1.0, 0.0);
    for i in 0..m {
        sum += term;
        term *= t / f64::from(i + 1);
    }
    1.0 - exp(-t) * sum
}

/// Замкнутая система с W = K·e^(−τp)/(p + 1): ряд по числу проходов петли.
fn delayed_loop(k: f64, tau: f64, t: f64) -> f64 {
    let mut gain = k;
    let mut y = 0.0;
    let mut n = 1;
    while t > f64::from(n) * tau {
        y += gain * lag_step(n, t - f64::from(n) * tau);
        gain *= -k;
        n += 1;
    }
    y
}

#[test]
fn m_f_010_closed_loop_delay() {
    for (k, tau) in [(1.5, 0.5), (0.7, 0.3), (2.0, 1.0)] {
        let system = Feedback::new(Plant::new(&[k], &[1.0, 1.0]), tau);
        let (s, out) = run(system, &[0.0], (), &grid(0.0, 6.0, 120));
        let w = worst(&out, |t| delayed_loop(k, tau, t));
        assert!(w < 0.05, "K = {k}, τ = {tau}: {w}");
        // Память — только на глубину запаздывания.
        assert!(s.stats().history < 200, "{}", s.stats().history);
    }
}

#[test]
fn m_f_010_history_converges_with_the_step() {
    let e: Vec<f64> = [6, 60, 600]
        .iter()
        .map(|&n| {
            let system = Feedback::new(Plant::new(&[1.5], &[1.0, 1.0]), 0.5);
            let (_, out) = run(system, &[0.0], (), &grid(0.0, 6.0, n));
            worst(&out, |t| delayed_loop(1.5, 0.5, t))
        })
        .collect();
    assert!(e.iter().all(|&x| x < 0.05), "{e:?}");
}

#[test]
fn m_f_013_step_control_is_exact() {
    // Y′ = 1: ошибка — округление, шаг растёт впятеро. Из h₀ = 0,1: шаги 0,1;
    // 0,5; остаток 0,4 — и так же с узлами [0; 1], [1] и от t = 5.
    let line = || Smooth(1, |_, _: &[f64], d: &mut [f64]| d[0] = 1.0);
    let steps = |t: f64, nodes: &[f64]| {
        let mut s = Dopri5::new(line(), t, &[t], (), Options::default()).unwrap();
        s.run(nodes, &(), &mut ()).unwrap();
        assert!((s.state()[0] - nodes[nodes.len() - 1]).abs() < 1e-14);
        (s.stats().accepted, s.stats().rejected)
    };
    assert_eq!(steps(0.0, &[0.0, 1.0]), (3, 0));
    assert_eq!(steps(0.0, &[1.0]), (3, 0));
    assert_eq!(steps(5.0, &[5.0, 6.0]), (3, 0));
    assert_eq!(steps(5.0, &[6.0]), (3, 0));
    // Проба 0,1 отклонена (стадия в 0,08), шаг 0,05 принят, и следующий не
    // больше его; затем снова рост: 0,05; 0,05; 0,25; 0,65.
    let gap = |t: f64, _: &[f64], d: &mut [f64]| {
        d[0] = if (0.075..0.085).contains(&t) { f64::NAN } else { 1.0 };
    };
    let (s, _) = run(Smooth(1, gap), &[0.0], (), &[0.0, 1.0]);
    assert_eq!((s.stats().accepted, s.stats().rejected), (4, 1));
    // Отказ: 50 делений подряд либо шаг короче 16u.
    let wall = |t: f64, _: &[f64], d: &mut [f64]| d[0] = if t > 0.0 { f64::NAN } else { 1.0 };
    for (end, rejected) in [(1e6, 50), (1.0, 46)] {
        let mut s = start(Smooth(1, wall), &[0.0], ());
        assert_eq!(s.run(&[0.0, end], &(), &mut ()), Err(Error::NotFinite));
        assert_eq!((s.stats().accepted, s.stats().rejected), (0, rejected));
    }
}

#[test]
fn m_f_013_state_is_summed_with_compensation() {
    // Сто тысяч слагаемых по 10⁻⁶ к единице: без остатка набежало бы 10⁻¹³.
    let slow = || Smooth(1, |_, _: &[f64], d: &mut [f64]| d[0] = 0.1);
    let nodes = grid(0.0, 1.0, 100_000);
    let mut s = start(slow(), &[1.0], ());
    s.run(&nodes, &(), &mut ()).unwrap();
    assert!((s.state()[0] - 1.1).abs() < 3e-16, "{:e}", s.state()[0] - 1.1);
    let plain = Steps {
        dim: 1,
        delays: vec![],
        rhs: |_: &Node<'_, ()>, d: &mut [f64]| d[0] = 0.1,
        signal: |_: &Node<'_, ()>| 0.0,
    };
    let mut s = Rk4::new(plain, 0.0, 1e-5, &[1.0], ()).unwrap();
    s.run(&nodes, &(), &mut ()).unwrap();
    assert!((s.state()[0] - 1.1).abs() < 3e-16, "{:e}", s.state()[0] - 1.1);
}

/// y′ = 0; выход — число применённых событий с заданными временами.
struct Schedule(Vec<f64>);

impl System for Schedule {
    type Mode = usize;
    none!(polynomial delays events);
    fn dim(&self) -> usize {
        0
    }
    fn rhs(&self, _: &Point<'_, usize>, _: &mut [f64]) {}
    fn outputs(&self) -> usize {
        1
    }
    fn output(&self, at: &Point<'_, usize>, _: &[f64], out: &mut [f64]) {
        out[0] = *at.mode as f64;
    }
    fn next_known(&self, mode: &usize) -> Option<f64> {
        self.0.get(*mode).copied()
    }
    fn switch(
        &self,
        _: &Point<'_, usize>,
        _: &Point<'_, usize>,
        cause: &Cause,
        next: &mut usize,
    ) -> bool {
        if let Cause::Start { until } | Cause::Jump { until } = *cause {
            *next = self.0.iter().take_while(|&&t| t <= until).count();
        }
        false
    }
}

#[test]
fn m_f_016_simultaneous_times_are_merged() {
    // 0,1 + 0,2 на единицу последнего разряда больше узла 0,3: один момент, в
    // узле — правый предел. Событие на 10⁻¹² позже узла — уже другой момент.
    let (_, out) = run(Schedule(vec![0.0, 0.1 + 0.2, 0.6 + 1e-12]), &[], 0, &[0.0, 0.3, 0.6, 1.0]);
    assert_eq!(out.column(0).collect::<Vec<_>>(), [1.0, 2.0, 2.0, 3.0]);
    let t: Vec<f64> = out.events.iter().map(|e| e.t).collect();
    assert_eq!(t, [0.0, 0.3, 0.6 + 1e-12]);
    // Событие в самом начале входит в транзакцию старта, и при t₀ ≠ 0 тоже.
    let mut out = Trajectory::new();
    let mut s = Dopri5::new(Schedule(vec![2.0]), 2.0, &[], 0, Options::default()).unwrap();
    s.run(&[2.0, 3.0], &(), &mut out).unwrap();
    assert_eq!((out.events.len(), out.row(0)), (1, Some(&[1.0][..])));
    // При больших временах разряд крупнее.
    let late = 1000.0_f64;
    let events = vec![late.next_up().next_up(), 1500.0 + 1e-9];
    let (_, out) = run(Schedule(events), &[], 0, &[0.0, late, 1500.0, 2000.0]);
    assert_eq!(out.column(0).collect::<Vec<_>>(), [0.0, 1.0, 1.0, 2.0]);
}

#[test]
fn m_f_010_smoothed_breaks_do_not_multiply() {
    // Две задержки: порядок разрыва растёт с каждым проходом, и деления шага
    // кончаются. Иначе приходов было бы десятки тысяч.
    let law = RelayLaw { on: 0.3, off: 0.1, b: 1.0 };
    let plant = Plant::new(&[1.0], &[1.0, 1.0, 0.0]);
    let system = RelayLoop::new(plant, law, 1.0, 0.125, 0.21).with_jump(7.3, -0.5);
    let (s, _) = run(system, &[0.0; 2], (0, 0), &grid(0.0, 40.0, 100));
    assert!((1000..1700).contains(&s.stats().accepted), "{:?}", s.stats());
}

/// Прямой проход через запаздывание: u = 1 − a·u(t − τ), y′ = u. Разрывы не
/// сглаживаются, u кусочно-постоянна.
struct Echo([Delay; 1], f64);

impl System for Echo {
    type Mode = ();
    none!(polynomial jumps switch events);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, at: &Point<'_, ()>, dy: &mut [f64]) {
        dy[0] = 1.0 - self.1 * at.delayed[0];
    }
    fn outputs(&self) -> usize {
        1
    }
    fn output(&self, at: &Point<'_, ()>, _: &[f64], out: &mut [f64]) {
        out[0] = at.y[0];
    }
    fn delays(&self) -> Option<&dyn Delays<()>> {
        Some(self)
    }
}

impl Delays<()> for Echo {
    fn inputs(&self) -> &[Delay] {
        &self.0
    }
    fn signals(&self) -> usize {
        1
    }
    fn record(&self, at: &Point<'_, ()>, out: &mut [f64]) {
        self.rhs(at, out);
    }
}

#[test]
fn m_f_010_direct_pass_keeps_the_jump() {
    let (tau, a) = (0.3, 0.5);
    let echo = Echo([Delay { signal: 0, tau, direct: true }], a);
    let (_, out) = run(echo, &[0.0], (), &grid(0.0, 5.0, 50));
    let exact = |t: f64| {
        let (mut y, mut u, mut left) = (0.0, 1.0, t);
        while left > tau {
            y += u * tau;
            left -= tau;
            u = 1.0 - a * u;
        }
        y + u * left
    };
    assert!(worst(&out, exact) < 1e-3);
    // Приходы 0,3; 0,6; …; 4,8 — все со скачком, плюс начало.
    assert_eq!(out.events.len(), 17);
    assert!((out.events[16].t - 4.8).abs() < 1e-14);
}

/// y′ = v(t − τ), v — заданная функция времени; `law` — что система о ней сообщает.
struct Tape<F>([Delay; 1], F, TimeLaw);

impl<F: Fn(f64) -> f64> System for Tape<F> {
    type Mode = ();
    none!(jumps switch events outputs);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, at: &Point<'_, ()>, dy: &mut [f64]) {
        dy[0] = at.delayed[0];
    }
    fn time_law(&self, (): &()) -> TimeLaw {
        self.2
    }
    fn delays(&self) -> Option<&dyn Delays<()>> {
        Some(self)
    }
}

impl<F: Fn(f64) -> f64> Delays<()> for Tape<F> {
    fn inputs(&self) -> &[Delay] {
        &self.0
    }
    fn signals(&self) -> usize {
        1
    }
    fn record(&self, at: &Point<'_, ()>, out: &mut [f64]) {
        out[0] = (self.1)(at.t);
    }
}

#[test]
fn m_f_010_history_is_split_until_it_fits() {
    let delay = [Delay { signal: 0, tau: 1.0, direct: false }];
    // Десять периодов за запаздывание: участки делятся, пока не опишут синус.
    let w = 20.0 * core::f64::consts::PI;
    let (s, _) =
        run(Tape(delay, |t| sin(w * t), TimeLaw::Polynomial), &[0.0], (), &grid(0.0, 2.3, 23));
    let want = (1.0 - tay4_core::math::cos(w * 1.3)) / w;
    assert!((s.state()[0] - want).abs() < tolerance(1.0), "{}", s.state()[0]);
    // На первой секунде вход нулевой, шаги по 0,1 с, а участков — сотни.
    assert!(s.stats().history > 300, "{:?}", s.stats());
    // Делится участок истории, а не шаг.
    let (s, _) =
        run(Tape(delay, |t| sin(w * t), TimeLaw::Polynomial), &[0.0], (), &grid(0.0, 1.0, 10));
    assert!(s.stats().accepted < 20 && s.stats().history > 300, "{:?}", s.stats());
    // Малый сигнал описан с той же относительной точностью.
    let small = |t: f64| 1e-5 * sin(3.0 * t);
    let (s, _) = run(Tape(delay, small, TimeLaw::Polynomial), &[0.0], (), &[0.0, 1.0, 2.0]);
    let want = 1e-5 * (1.0 - tay4_core::math::cos(3.0)) / 3.0;
    assert!((s.state()[0] / want - 1.0).abs() < 1e-7, "{}", s.state()[0] / want - 1.0);
    // Ограничение шага четвертью периода.
    let law = TimeLaw::Harmonic(w);
    let (s, _) = run(Tape(delay, |t| sin(w * t), law), &[0.0], (), &[0.0, 2.3]);
    assert!(s.stats().accepted >= 92);
    // Необъявленный скачок сигнала: отказ, а не сглаженная история.
    let hidden = |t: f64| if t < 0.4321 { 0.0 } else { 1.0 };
    let mut s = start(Tape(delay, hidden, TimeLaw::Polynomial), &[0.0], ());
    assert_eq!(s.run(&grid(0.0, 2.0, 4), &(), &mut ()), Err(Error::StepAccuracy));
    assert!((s.time() - 0.4321).abs() < 1e-6, "{}", s.time());
    assert!(s.stats().rejected >= 20, "{:?}", s.stats());
    let mut s = start(Tape(delay, |t| 1.0 / (0.3 - t), TimeLaw::Polynomial), &[0.0], ());
    assert!(s.run(&[0.0, 0.3], &(), &mut ()).is_err());
}

/// Два сигнала истории. Первый постоянен всегда. Второй — 1 + k·(t − 1): до события в
/// t = 1 наклон первый, после — второй. Само событие значений не меняет: биты
/// сигналов слева и справа одни.
///
/// Второе запаздывание, 0,07, лишь ограничивает шаг: иначе он сам кончался бы в 1,3.
struct Kink([Delay; 2], [f64; 2]);

impl Kink {
    fn slope(&self, late: bool) -> f64 {
        self.1[usize::from(late)]
    }
}

impl System for Kink {
    type Mode = bool;
    none!(polynomial events outputs);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, at: &Point<'_, bool>, dy: &mut [f64]) {
        dy[0] = at.delayed[0];
    }
    fn next_known(&self, mode: &bool) -> Option<f64> {
        (!mode).then_some(1.0)
    }
    fn switch(
        &self,
        _: &Point<'_, bool>,
        at: &Point<'_, bool>,
        cause: &Cause,
        next: &mut bool,
    ) -> bool {
        *next |= matches!(cause, Cause::Jump { .. }) && at.t >= 1.0;
        false
    }
    fn delays(&self) -> Option<&dyn Delays<bool>> {
        Some(self)
    }
}

impl Delays<bool> for Kink {
    fn inputs(&self) -> &[Delay] {
        &self.0
    }
    fn signals(&self) -> usize {
        2
    }
    fn record(&self, at: &Point<'_, bool>, out: &mut [f64]) {
        out.copy_from_slice(&[1.0, 1.0 + self.slope(*at.mode) * (at.t - 1.0)]);
    }
    fn constant(&self, signal: usize, late: &bool) -> bool {
        signal == 0 || self.slope(*late) == 0.0
    }
}

/// Концы шагов.
struct Ends(Vec<f64>);

impl Sink for Ends {
    fn node(&mut self, _: f64, _: &[f64]) -> Result<()> {
        Ok(())
    }
    fn event(&mut self, _: Event) -> Result<()> {
        Ok(())
    }
    fn step(&mut self, step: &Step<'_>) -> Result<()> {
        self.0.push(step.end());
        Ok(())
    }
}

#[test]
fn m_f_010_kink_of_a_constant_signal_is_kept() {
    let arrives = |slopes| {
        let delays = [0.3, 0.07].map(|tau| Delay { signal: 1, tau, direct: false });
        let kink = Kink(delays, slopes);
        let mut ends = Ends(vec![]);
        start(kink, &[0.0], false).run(&[0.0, 3.0], &(), &mut ends).unwrap();
        // Начало истории отмечено всегда
        assert!(ends.0.contains(&0.3) && ends.0.contains(&1.0), "{:?}", ends.0);
        ends.0.contains(&1.3)
    };
    // Излом есть, хотя сигнал постоянен с одной из сторон: шаг в момент прихода режется
    assert!(arrives([0.0, 2.0]) && arrives([2.0, 0.0]) && arrives([1.0, 2.0]));
    // Постоянен с обеих сторон и не изменился: разрыва нет
    assert!(!arrives([0.0, 0.0]));
}

/// Событие по запаздывающему сигналу sin(ωt): за один шаг читатель проходит
/// много участков истории.
struct Replay([Delay; 1], f64);

impl System for Replay {
    type Mode = bool;
    none!(outputs);
    fn dim(&self) -> usize {
        0
    }
    fn rhs(&self, _: &Point<'_, bool>, _: &mut [f64]) {}
    /// Сигнал меняется только при t < 1; дальше шаг не ограничен.
    fn time_law(&self, mode: &bool) -> TimeLaw {
        if *mode { TimeLaw::Polynomial } else { TimeLaw::Harmonic(self.1) }
    }
    fn next_known(&self, mode: &bool) -> Option<f64> {
        (!mode).then_some(1.0)
    }
    fn switch(
        &self,
        _: &Point<'_, bool>,
        at: &Point<'_, bool>,
        cause: &Cause,
        next: &mut bool,
    ) -> bool {
        *next |= matches!(cause, Cause::Jump { .. }) && at.t >= 1.0;
        false
    }
    fn delays(&self) -> Option<&dyn Delays<bool>> {
        Some(self)
    }
    fn events(&self) -> Option<&dyn Events<bool>> {
        Some(self)
    }
}

impl Delays<bool> for Replay {
    fn inputs(&self) -> &[Delay] {
        &self.0
    }
    fn passes(&self, _: usize, _: usize) -> bool {
        false
    }
    fn signals(&self) -> usize {
        1
    }
    fn record(&self, at: &Point<'_, bool>, out: &mut [f64]) {
        out[0] = sin(self.1 * at.t);
    }
}

impl Events<bool> for Replay {
    fn guards(&self) -> usize {
        1
    }
    fn guard(&self, at: &Point<'_, bool>, out: &mut [f64]) {
        out[0] = at.delayed[0];
    }
    fn guard_fifth(&self, _: usize, _: f64, _: f64, _: &bool) -> f64 {
        0.0
    }
    fn noise(&self, _: usize, probe: &Probe<'_, bool>) -> f64 {
        probe.delayed(0)
    }
    fn surfaces(&self, _: &bool, out: &mut Vec<Surface>) {
        out.push(Surface { id: 0, guard: 0, level: 0.5, direction: Direction::Up });
    }
}

#[test]
fn m_f_015_event_on_a_delayed_signal() {
    let w = 20.0 * core::f64::consts::PI;
    let delay = [Delay { signal: 0, tau: 1.0, direct: true }];
    let (_, out) = run(Replay(delay, w), &[], false, &[0.0, 1.0, 2.0]);
    let t = switches(&out);
    assert_eq!(t.len(), 10);
    for (k, t) in t.iter().enumerate() {
        let want = 1.0 + core::f64::consts::PI * (1.0 / 6.0 + 2.0 * k as f64) / w;
        assert!((t - want).abs() < 1e-10, "{k}: {t} {want}");
    }
}

/// Колокол exp(−((t − c)/s)²): сам по себе или через запаздывание.
struct Bump {
    delays: Vec<Delay>,
    center: f64,
    width: f64,
}

impl System for Bump {
    type Mode = bool;
    none!(outputs);
    fn dim(&self) -> usize {
        0
    }
    fn rhs(&self, _: &Point<'_, bool>, _: &mut [f64]) {}
    /// Сигнал меняется только при t < 1; дальше шаг не ограничен.
    fn time_law(&self, mode: &bool) -> TimeLaw {
        if *mode || self.delays.is_empty() {
            TimeLaw::Polynomial
        } else {
            TimeLaw::Harmonic(1.6 / self.width)
        }
    }
    fn next_known(&self, mode: &bool) -> Option<f64> {
        (!mode).then_some(1.0)
    }
    fn switch(
        &self,
        _: &Point<'_, bool>,
        at: &Point<'_, bool>,
        cause: &Cause,
        next: &mut bool,
    ) -> bool {
        *next |= matches!(cause, Cause::Jump { .. }) && at.t >= 1.0;
        false
    }
    fn delays(&self) -> Option<&dyn Delays<bool>> {
        (!self.delays.is_empty()).then_some(self)
    }
    fn events(&self) -> Option<&dyn Events<bool>> {
        Some(self)
    }
}

impl Delays<bool> for Bump {
    fn inputs(&self) -> &[Delay] {
        &self.delays
    }
    fn passes(&self, _: usize, _: usize) -> bool {
        false
    }
    fn signals(&self) -> usize {
        1
    }
    fn record(&self, at: &Point<'_, bool>, out: &mut [f64]) {
        let x = (at.t - self.center) / self.width;
        out[0] = exp(-x * x);
    }
}

impl Events<bool> for Bump {
    fn guards(&self) -> usize {
        1
    }
    fn guard(&self, at: &Point<'_, bool>, out: &mut [f64]) {
        self.record(at, out);
        if let Some(&v) = at.delayed.first() {
            out[0] = v;
        }
    }
    fn guard_fifth(&self, _: usize, _: f64, _: f64, _: &bool) -> f64 {
        // max |H₅(x)·exp(−x²)| < 100.
        let s = self.width;
        if self.delays.is_empty() { 100.0 / (s * s * s * s * s) } else { 0.0 }
    }
    fn noise(&self, _: usize, _: &Probe<'_, bool>) -> f64 {
        1e-9
    }
    fn surfaces(&self, _: &bool, out: &mut Vec<Surface>) {
        out.push(Surface { id: 0, guard: 0, level: 0.5, direction: Direction::Up });
    }
}

#[test]
fn m_f_015_short_pulse_inside_a_long_step() {
    let edge = |c: f64, s: f64| c - s * tay4_core::math::ln(2.0).sqrt();
    // Колокол шириной 0,3 с внутри шага в десятки секунд: видна только через
    // границу пятой производной.
    let bump = Bump { delays: vec![], center: 63.0, width: 0.3 };
    let (_, out) = run(bump, &[], false, &[0.0, 100.0]);
    assert_eq!(switches(&out).len(), 1);
    assert!((switches(&out)[0] - edge(63.0, 0.3)).abs() < 1e-10);
    // Он же, но узкий и прочитанный из истории: решает деление по её участкам.
    for center in [0.3, 0.45, 0.6, 0.75, 0.83, 0.87, 0.95] {
        let delays = vec![Delay { signal: 0, tau: 1.0, direct: true }];
        let (_, out) = run(Bump { delays, center, width: 0.01 }, &[], false, &[0.0, 2.0]);
        assert_eq!(switches(&out).len(), 1, "{center}");
        assert!((switches(&out)[0] - 1.0 - edge(center, 0.01)).abs() < 1e-10);
    }
}

fn double_integrator_relay(on: f64, off: f64) -> RelayLoop {
    let plant = Plant::new(&[1.0], &[1.0, 1.0, 0.0]);
    RelayLoop::new(plant, RelayLaw { on, off, b: 1.0 }, 0.0, 0.0, 0.0)
}

/// Моменты примера 4 `tolerances.md`: тип 3, c = 1, a = 0,2, полоса 10⁻⁴.
const EXAMPLE_4: [(f64, f64); 6] = [
    (0.706_957_889_125, 4.0e-8),
    (2.311_019_604_175, 4.3e-8),
    (4.134_114_861_970, 5.1e-8),
    (5.990_581_134_545, 5.2e-8),
    (7.852_226_942_144, 5.2e-8),
    (9.714_676_962_540, 5.2e-8),
];

#[test]
fn m_f_016_relay_moments_of_example_4() {
    let law = double_integrator_relay(0.2001, -0.2001);
    let (_, out) = run(law, &[0.0; 2], (1, 0), &grid(0.0, 10.0, 2000));
    let t = switches(&out);
    assert_eq!(t.len(), 6);
    let mut budget = 0.0;
    for (got, (want, tol)) in t.iter().zip(EXAMPLE_4) {
        budget += (got - want).abs() / tol;
    }
    assert!(budget < 0.05, "{budget}");
    // u меняет знак, y непрерывна.
    for e in out.events.iter().skip(1) {
        assert!(e.counted && e.left[3] == -e.right[3] && e.left[0] == e.right[0]);
    }
}

#[test]
fn m_f_016_rk4_switches_at_nodes() {
    // Отклонения узлов РК4 из примера 4, h = 0,005.
    let law = SampledRelay(double_integrator_relay(0.2001, -0.2001));
    let mut s = Rk4::new(law, 0.0, 0.005, &[0.0; 2], 1).unwrap();
    let mut out = Trajectory::new();
    s.run(&grid(0.0, 10.0, 2000), &(), &mut out).unwrap();
    let shift = [0.0030, -0.0010, 0.0009, 0.0044, 0.0078, 0.0103];
    assert_eq!(out.events.len(), 6);
    for ((e, (want, _)), d) in out.events.iter().zip(EXAMPLE_4).zip(shift) {
        assert!((e.t - want - d).abs() < 6e-5, "{} {want} {d}", e.t);
    }
    assert_eq!((s.time(), *s.memory()), (10.0, 1));
}

#[test]
fn m_f_016_relay_with_delay_is_exact() {
    // y′ = u(t − τ), реле ±1 с порогом ±a: пила. Моменты τ + a + 2k(τ + a).
    let (tau, a) = (0.37, 0.25);
    for (tau_w, tau_h) in [(tau, 0.0), (0.0, tau), (0.2, tau - 0.2)] {
        let law = RelayLaw { on: a, off: -a, b: 1.0 };
        let system = RelayLoop::new(Plant::new(&[1.0], &[1.0, 0.0]), law, 0.0, tau_w, tau_h);
        let (_, out) = run(system, &[0.0], (1, 0), &grid(0.0, 20.0, 400));
        let t = switches(&out);
        assert_eq!(t.len(), 16, "{tau_w} {tau_h}");
        let mut bias = 0.0;
        for (k, t) in t.iter().enumerate() {
            let want = (tau + a) * (2 * k + 1) as f64;
            // Заступ за границу — до ширины скобки; он входит и в приходящий, и в
            // уходящий ход пилы.
            bias += 5e-13 * want.max(1.0);
            assert!((t - want).abs() < bias, "{k}: {t} {want}");
        }
        // Размах пилы: a + τ.
        let top = out.column(0).fold(0.0, f64::max);
        assert!(top <= a + tau + 1e-10 && top > a + tau - 0.05);
    }
}

#[test]
fn m_f_016_dead_zone_relay_uses_all_states() {
    // Включение 0,5, выключение 0,3: режимы 0 → 1 → 0 → −1 → …
    let plant = Plant::new(&[1.0], &[1.0, 0.2, 1.0]);
    let law = RelayLaw { on: 0.5, off: 0.3, b: 1.0 };
    let system = RelayLoop::new(plant, law, 0.0, 0.0, 0.0);
    let (_, out) = run(system, &[2.0, 0.0], (0, 0), &grid(0.0, 4.0, 40));
    let ids: Vec<usize> = out
        .events
        .iter()
        .filter_map(|e| if let Kind::Cross(s) = e.kind { Some(s.id) } else { None })
        .collect();
    assert_eq!(ids[..4], [4, 1, 3, 2], "{ids:?}");
    // Начальное условие: x = −2 за порогом, реле включается сразу.
    assert_eq!((out.events[0].left[3], out.events[0].right[3]), (0.0, -1.0));
}

/// x′ = 1; поверхность k пересекается в t = (k + ½)/n и меняет режим.
struct Ladder {
    n: f64,
    changes: bool,
    noise: f64,
}

impl System for Ladder {
    type Mode = u32;
    none!(polynomial jumps delays outputs);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, _: &Point<'_, u32>, dy: &mut [f64]) {
        dy[0] = 1.0;
    }
    fn switch(
        &self,
        _: &Point<'_, u32>,
        _: &Point<'_, u32>,
        cause: &Cause,
        next: &mut u32,
    ) -> bool {
        let crossed = matches!(cause, Cause::Cross(_));
        if crossed && self.changes {
            *next += 1;
        }
        crossed
    }
    fn events(&self) -> Option<&dyn Events<u32>> {
        Some(self)
    }
}

impl Events<u32> for Ladder {
    fn guards(&self) -> usize {
        1
    }
    fn guard(&self, at: &Point<'_, u32>, out: &mut [f64]) {
        out[0] = at.y[0];
    }
    fn guard_fifth(&self, _: usize, _: f64, _: f64, _: &u32) -> f64 {
        0.0
    }
    fn noise(&self, _: usize, _: &Probe<'_, u32>) -> f64 {
        self.noise
    }
    fn surfaces(&self, mode: &u32, out: &mut Vec<Surface>) {
        let level = (f64::from(*mode) + 0.5) / self.n;
        out.push(Surface { id: 0, guard: 0, level, direction: Direction::Up });
    }
}

#[test]
fn m_f_016_switch_limit_is_per_window() {
    // Предел — на окно, а не на интервал выдачи: от сетки исход не зависит
    let options = Options { max_switches: 100, ..Options::default() };
    let ladder =
        |n| Dopri5::new(Ladder { n, changes: true, noise: 0.0 }, 0.0, &[0.0], 0, options).unwrap();
    for nodes in [&[0.0, 1.0][..], &[0.0, 0.5, 1.0], &grid(0.0, 1.0, 1000)] {
        let mut s = ladder(100.0);
        s.run(nodes, &(), &mut ()).unwrap();
        assert_eq!(*s.mode(), 100);
        let mut s = ladder(101.0);
        assert_eq!(s.run(nodes, &(), &mut ()), Err(Error::SwitchBudget));
        assert!((s.time() - 100.5 / 101.0).abs() < 1e-9, "{}", s.time());
    }
    // Следующее окно начинает новый счёт
    let mut s = ladder(101.0);
    s.run(&[0.0, 0.5], &(), &mut ()).unwrap();
    s.run(&[1.0], &(), &mut ()).unwrap();
    assert_eq!(*s.mode(), 101);
    assert_eq!(Options::default().max_switches, 500_000);
}

#[test]
fn m_f_016_tightened_copy_is_the_strict_run() {
    // Двойник с допусками вдесятеро строже — те же биты, что у расчёта, который так
    // и начат
    let strict = Options {
        rtol: 1e-9 * 0.1,
        atol: 1e-12 * 0.1,
        max_switches: 7,
        max_steps: 900,
        ..Options::default()
    };
    let pair = |tau: f64, to: f64| {
        let system = || OpenDelay([Delay { signal: 0, tau, direct: false }]);
        let mut a = start(system(), &[0.0], ());
        a.tighten(0.1, 7, 900);
        let mut b = Dopri5::new(system(), 0.0, &[0.0], (), strict).unwrap();
        assert_eq!(a.options(), b.options());
        let (mut x, mut y) = (Trajectory::new(), Trajectory::new());
        a.run(&grid(0.0, to, 3), &(), &mut x).unwrap();
        b.run(&grid(0.0, to, 3), &(), &mut y).unwrap();
        // Ослабить допуски нельзя
        a.tighten(10.0, 1, 1);
        assert_eq!(a.options(), b.options());
        ((x, a.stats()), (y, b.stats()))
    };
    let (copy, own) = pair(0.9, 3.0);
    assert_eq!(copy, own);
    assert_eq!(own.1.capped, 0);
    // Шаг держит запаздывание: у копии он в 10^(1/5) раз короче, и ошибка меньше
    // вдесятеро. Иначе два расчёта разошлись бы только в допуске, который не действует
    let (copy, own) = pair(0.02, 1.0);
    let error = |x: &Trajectory| (x.row(3).unwrap()[0] - (1.0 - exp(-0.98))).abs();
    let [few, many] = [&own, &copy].map(|r| r.1.capped);
    assert!(few > 20 && (1.4..1.8).contains(&(many as f64 / few as f64)), "{few} {many}");
    let ratio = error(&own.0) / error(&copy.0);
    assert!((5.0..15.0).contains(&ratio), "{ratio}");
}

#[test]
fn m_f_016_processed_surface_stays_silent() {
    // Поверхность без смены режима: одна запись, хотя уровень остаётся позади.
    let mut out = Trajectory::new();
    let mut s = start(Ladder { n: 1.0, changes: false, noise: 0.0 }, &[0.0], 0);
    s.run(&grid(0.0, 3.0, 30), &(), &mut out).unwrap();
    assert_eq!(switches(&out).len(), 1);
    assert!((switches(&out)[0] - 0.5).abs() < 1e-12);
}

/// Допуск, при котором шум 0,1 правдоподобен.
fn coarse() -> Options {
    Options { atol: 1e-7, ..Options::default() }
}

#[test]
fn m_f_016_noise_delays_the_verdict_not_the_moment() {
    // Пересечение подтверждается уходом за шум; момент — всё равно нуль ψ.
    let mut out = Trajectory::new();
    let noisy = Ladder { n: 4.0, changes: true, noise: 1e-3 };
    let mut s = Dopri5::new(noisy, 0.0, &[0.0], 0, coarse()).unwrap();
    s.run(&grid(0.0, 1.0, 20), &(), &mut out).unwrap();
    let t = switches(&out);
    assert_eq!(t.len(), 4);
    for (k, t) in t.iter().enumerate() {
        assert!((t - (k as f64 + 0.5) / 4.0).abs() < 1e-12, "{k}: {t}");
    }
    // Конец окна раньше, чем ψ вышла из шума: переключения ещё нет.
    let noisy = Ladder { n: 4.0, changes: true, noise: 1e-3 };
    let mut s = Dopri5::new(noisy, 0.0, &[0.0], 0, coarse()).unwrap();
    s.run(&[0.0, 0.1255], &(), &mut ()).unwrap();
    assert_eq!(*s.mode(), 0);
    // Дальше оно происходит с опозданием не больше шума.
    s.run(&[0.2], &(), &mut out).unwrap();
    assert_eq!(*s.mode(), 1);
    assert!((switches(&out)[4] - 0.1255).abs() < 1e-12);
}

/// x′ = 1 и две поверхности без смены режима; первая в списке — дальняя.
struct Pair;

impl System for Pair {
    type Mode = ();
    none!(polynomial jumps switch delays outputs);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, _: &Point<'_, ()>, dy: &mut [f64]) {
        dy[0] = 1.0;
    }
    fn events(&self) -> Option<&dyn Events<()>> {
        Some(self)
    }
}

impl Events<()> for Pair {
    fn guards(&self) -> usize {
        2
    }
    fn guard(&self, at: &Point<'_, ()>, out: &mut [f64]) {
        out.copy_from_slice(&[at.y[0], -at.y[0]]);
    }
    fn guard_fifth(&self, _: usize, _: f64, _: f64, _: &()) -> f64 {
        0.0
    }
    fn noise(&self, _: usize, probe: &Probe<'_, ()>) -> f64 {
        probe.state(0)
    }
    fn surfaces(&self, (): &(), out: &mut Vec<Surface>) {
        out.push(Surface { id: 6, guard: 0, level: 0.6, direction: Direction::Up });
        out.push(Surface { id: 3, guard: 1, level: -0.3, direction: Direction::Down });
        out.push(Surface { id: 8, guard: 0, level: 0.8, direction: Direction::Up });
    }
}

#[test]
fn m_f_015_first_of_several_crossings_wins() {
    // Все три пересечения — на одной пробе.
    let mut out = Trajectory::new();
    start(Pair, &[0.0], ()).run(&[0.0, 10.0], &(), &mut out).unwrap();
    let ids: Vec<usize> = out
        .events
        .iter()
        .filter_map(|e| if let Kind::Cross(s) = e.kind { Some(s.id) } else { None })
        .collect();
    assert_eq!(ids, [3, 6, 8]);
    for (t, want) in switches(&out).iter().zip([0.3, 0.6, 0.8]) {
        assert!((t - want).abs() < 1e-12);
    }
}

/// x′ = 1; у двух функций события свой шум, поверхности — у обеих и вперемешку.
struct Noises([f64; 2], [f64; 3]);

impl System for Noises {
    type Mode = ();
    none!(polynomial jumps switch delays outputs);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, _: &Point<'_, ()>, dy: &mut [f64]) {
        dy[0] = 1.0;
    }
    fn events(&self) -> Option<&dyn Events<()>> {
        Some(self)
    }
}

impl Events<()> for Noises {
    fn guards(&self) -> usize {
        2
    }
    fn guard(&self, at: &Point<'_, ()>, out: &mut [f64]) {
        out.copy_from_slice(&[at.y[0], at.y[0]]);
    }
    fn guard_fifth(&self, _: usize, _: f64, _: f64, (): &()) -> f64 {
        0.0
    }
    fn noise(&self, guard: usize, _: &Probe<'_, ()>) -> f64 {
        self.0[guard]
    }
    fn surfaces(&self, (): &(), out: &mut Vec<Surface>) {
        for (id, guard) in [(0, 0), (1, 1), (2, 0)] {
            out.push(Surface { id, guard, level: self.1[id], direction: Direction::Up });
        }
    }
}

#[test]
fn m_f_015_every_guard_has_its_own_noise() {
    let ids = |out: &Trajectory| -> Vec<usize> {
        let id = |k| if let Kind::Cross(s) = k { Some(s.id) } else { None };
        out.events.iter().filter_map(|e| id(e.kind)).collect()
    };
    let seen = |system: Noises, nodes: &[f64]| {
        let mut out = Trajectory::new();
        let mut s = Dopri5::new(system, 0.0, &[0.0], (), coarse()).unwrap();
        s.run(nodes, &(), &mut out).unwrap();
        out
    };
    // x доходит до 0,55: порог 0,5 пройден на 0,05, шум 0,1 больше.
    for (noise, want) in [([0.0, 0.1], &[0, 2][..]), ([0.1, 0.0], &[1])] {
        let out = seen(Noises(noise, [0.5; 3]), &[0.0, 0.55]);
        assert_eq!(ids(&out), want);
    }
    // Поверхность 0 сработала и молчит. Поверхность 1 к узлу 0,52 пройдена, но
    // ещё в шуме: молчать она не должна, событие будет в начале следующей пробы.
    let system = Noises([0.0, 0.05], [0.2, 0.5, 9.0]);
    let out = seen(system, &[0.0, 0.52, 1.0]);
    assert_eq!(ids(&out), [0, 1]);
    assert!((switches(&out)[1] - 0.52).abs() < 1e-12);
}

/// x′ = −s, s = sign x без полосы: после нуля движение заперто на поверхности.
struct Sliding;

impl System for Sliding {
    type Mode = i8;
    none!(polynomial jumps delays outputs);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, at: &Point<'_, i8>, dy: &mut [f64]) {
        dy[0] = -f64::from(*at.mode);
    }
    fn switch(&self, _: &Point<'_, i8>, _: &Point<'_, i8>, cause: &Cause, next: &mut i8) -> bool {
        if matches!(cause, Cause::Cross(_)) {
            *next = -*next;
            return true;
        }
        false
    }
    fn events(&self) -> Option<&dyn Events<i8>> {
        Some(self)
    }
}

impl Events<i8> for Sliding {
    fn guards(&self) -> usize {
        1
    }
    fn guard(&self, at: &Point<'_, i8>, out: &mut [f64]) {
        out[0] = at.y[0];
    }
    fn guard_fifth(&self, _: usize, _: f64, _: f64, _: &i8) -> f64 {
        0.0
    }
    fn noise(&self, _: usize, probe: &Probe<'_, i8>) -> f64 {
        probe.state(0)
    }
    fn surfaces(&self, mode: &i8, out: &mut Vec<Surface>) {
        let direction = if *mode > 0 { Direction::Down } else { Direction::Up };
        out.push(Surface { id: 0, guard: 0, level: 0.0, direction });
    }
}

#[test]
fn m_f_016_sliding_is_refused() {
    let mut out = Trajectory::new();
    let mut s = start(Sliding, &[0.5], 1);
    assert_eq!(s.run(&grid(0.0, 1.0, 10), &(), &mut out), Err(Error::Sliding));
    // Готовый префикс — до t = 0,5 включительно.
    assert_eq!(out.times().len(), 6);
    assert!((s.time() - 0.5).abs() < 1e-9);
}

/// Гармонический вход ξ = sin(ωt) в чистом виде: g не многочлен.
struct Wave {
    w: f64,
    fifth: f64,
}

impl System for Wave {
    type Mode = i8;
    none!(polynomial jumps delays outputs);
    fn dim(&self) -> usize {
        0
    }
    fn rhs(&self, _: &Point<'_, i8>, _: &mut [f64]) {}
    fn switch(&self, _: &Point<'_, i8>, at: &Point<'_, i8>, _: &Cause, next: &mut i8) -> bool {
        if at.t > 0.0 {
            *next = -*next;
        }
        true
    }
    fn events(&self) -> Option<&dyn Events<i8>> {
        Some(self)
    }
}

impl Events<i8> for Wave {
    fn guards(&self) -> usize {
        1
    }
    fn guard(&self, at: &Point<'_, i8>, out: &mut [f64]) {
        out[0] = sin(self.w * at.t);
    }
    fn guard_fifth(&self, _: usize, _: f64, _: f64, _: &i8) -> f64 {
        self.fifth
    }
    fn noise(&self, _: usize, _: &Probe<'_, i8>) -> f64 {
        0.0
    }
    fn surfaces(&self, mode: &i8, out: &mut Vec<Surface>) {
        let (level, direction) =
            if *mode > 0 { (-0.5, Direction::Down) } else { (0.5, Direction::Up) };
        out.push(Surface { id: 0, guard: 0, level, direction });
    }
}

#[test]
fn m_f_015_fast_harmonic_is_not_missed() {
    // Десять периодов на один шаг выдачи; шаг в системе без координат не ограничен.
    let w = 20.0 * core::f64::consts::PI;
    let fifth = w * w * w * w * w;
    let mut out = Trajectory::new();
    start(Wave { w, fifth }, &[], -1).run(&grid(0.0, 2.0, 2), &(), &mut out).unwrap();
    let t = switches(&out);
    assert_eq!(t.len(), 40);
    for (k, t) in t.iter().enumerate() {
        let phase = core::f64::consts::PI * (1.0 / 6.0 + k as f64);
        assert!((t - phase / w).abs() < 3e-12, "{k}: {t}");
    }
}

/// Импульсная система: такты и вход экстраполятора — в режиме. y′ = −y + u,
/// u фиксируется в момент k·T₀ как 1 − y.
#[derive(Clone)]
struct Clocked(f64);

impl System for Clocked {
    type Mode = (u32, f64);
    none!(polynomial delays events);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, at: &Point<'_, (u32, f64)>, dy: &mut [f64]) {
        dy[0] = at.mode.1 - at.y[0];
    }
    fn outputs(&self) -> usize {
        1
    }
    fn output(&self, at: &Point<'_, (u32, f64)>, _: &[f64], out: &mut [f64]) {
        out[0] = at.y[0];
    }
    fn next_known(&self, mode: &(u32, f64)) -> Option<f64> {
        Some(f64::from(mode.0) * self.0)
    }
    fn switch(
        &self,
        _: &Point<'_, (u32, f64)>,
        at: &Point<'_, (u32, f64)>,
        _: &Cause,
        next: &mut (u32, f64),
    ) -> bool {
        *next = (next.0 + 1, 1.0 - at.y[0]);
        false
    }
}

#[test]
fn m_f_016_clock_ticks_are_mandatory_nodes() {
    let period = 0.3;
    let (_, out) = run(Clocked(period), &[0.25], (0, 0.0), &grid(0.0, 3.0, 7));
    assert_eq!(out.events.len(), 11);
    let q = exp(-period);
    let mut y = 0.25;
    for (k, e) in out.events.iter().enumerate() {
        assert!((e.t - period * k as f64).abs() < 1e-14);
        assert!((e.right[0] - y).abs() < tolerance(1.0), "{k}: {} {y}", e.right[0]);
        y = y * q + (1.0 - y) * (1.0 - q);
    }
    // Система, которая не снимает своё событие, получает отказ, а не зависание.
    struct Stuck;
    impl System for Stuck {
        type Mode = ();
        none!(polynomial switch delays events outputs);
        fn dim(&self) -> usize {
            0
        }
        fn rhs(&self, _: &Point<'_, ()>, _: &mut [f64]) {}
        fn next_known(&self, (): &()) -> Option<f64> {
            Some(0.5)
        }
    }
    let mut s = start(Stuck, &[], ());
    assert_eq!(s.run(&[0.0, 1.0], &(), &mut ()), Err(Error::EventFailure));
    assert_eq!(s.time(), 0.5);
}

// ------------------------------------------------------------ интегралы

fn integrals(num: &[f64], den: &[f64], t: f64, n: usize) -> (f64, f64, usize) {
    let plant = Plant::new(num, den);
    let zero = vec![0.0; plant.order()];
    let system = WithIntegrals::new(Feedback::new(plant, 0.0));
    let y = WithIntegrals::<Feedback>::initial(&zero);
    let (s, _) = run(system, &y, (), &grid(0.0, t, n));
    let (i1, i2) = WithIntegrals::<Feedback>::integrals(s.state()).unwrap();
    (i1, i2, usize::try_from(s.stats().shortened).unwrap())
}

#[test]
fn m_f_017_table_of_systems() {
    // М-G-007, S1…S5: точные I₁, I₂ и число нулей e.
    type Row = (&'static [f64], &'static [f64], f64, usize, f64, f64);
    let table: [Row; 6] = [
        (&[1.0], &[1.0, 0.0], 3.0, 0, 0.950_212_931_632_136_1, 0.498_760_623_911_666_8),
        (&[1.0], &[1.0, 1.0, 0.0], 6.0, 1, 1.645_474_942_573_240_6, 0.998_816_261_849_035_9),
        (&[1.0], &[1.0, 2.0, 0.0], 3.0, 0, 1.751_064_658_160_680_3, 1.224_592_790_189_169_8),
        (&[1.0], &[0.5, 1.5, 1.0, 0.0], 12.5, 3, 3.020_251_414_642_328_4, 1.622_675_591_343_570_9),
        (&[1.0], &[1.0, 3.0, 3.0, 1.0], 6.0, 0, 3.734_561_711_255_313, 2.582_499_712_286_885_4),
        (&[4.0], &[1.0, 0.4, 0.0], 15.0, 9, 3.064_848_931_489_869_7, 1.296_960_212_635_911_5),
    ];
    for (num, den, t, zeros, i1, i2) in table {
        let (a, b, cuts) = integrals(num, den, t, 2000);
        assert!((a / i1 - 1.0).abs() < 4e-12 && (b / i2 - 1.0).abs() < 4e-12, "{den:?}: {a} {b}");
        assert_eq!(cuts, zeros, "{den:?}");
    }
}

#[test]
fn m_f_017_stiff_mode() {
    // e′ = −1000e: I₁ = 10⁻³, I₂ = 5·10⁻⁴; РК4 с этим шагом неустойчив.
    let y = WithIntegrals::<Growth>::initial(&[1.0]);
    let (s, _) = run(WithIntegrals::new(Growth(-1000.0)), &y, (), &grid(0.0, 3.0, 200));
    let (i1, i2) = WithIntegrals::<Growth>::integrals(s.state()).unwrap();
    assert!((i1 - 1e-3).abs() < 1e-11 && (i2 - 5e-4).abs() < 1e-12, "{i1} {i2}");
    // Та же мода как W = 1000/p: e = 1 − y известна с шумом 2·10⁻⁹, и он весь
    // входит в I₁. Допуск — перенос T·E_тр.
    let (i1, i2, _) = integrals(&[1000.0], &[1.0, 0.0], 3.0, 200);
    assert!((i1 - 1e-3).abs() < 3.0 * tolerance(1.0), "{i1}");
    assert!((i2 - 5e-4).abs() < 6.0 * tolerance(1.0), "{i2}");
}

#[test]
fn m_f_017_cuts_keep_the_order_of_i1() {
    // На шагах 0,1 без деления ошибка I₁ была бы 10⁻⁸…10⁻⁷.
    let (i1, _, cuts) = integrals(&[4.0], &[1.0, 0.4, 0.0], 15.0, 15);
    assert!((i1 / 3.064_848_931_489_869_7 - 1.0).abs() < 2e-9, "{i1}");
    assert_eq!(cuts, 9);
}

#[test]
fn m_f_017_wrapped_system_is_unchanged() {
    // Реле с двумя задержками: события те же, интегралы равны сумме по узлам.
    let nodes = grid(0.0, 10.0, 4000);
    let (plain, want) = run(delayed_relay(), &[0.0; 2], (0, 0), &nodes);
    let system = WithIntegrals::new(delayed_relay());
    let y = WithIntegrals::<RelayLoop>::initial(&[0.0; 2]);
    let (s, out) = run(system, &y, (0, 0), &nodes);
    let (a, b) = (switches(&out), switches(&want));
    assert!(a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-8));
    assert_eq!(s.system().inner().outputs(), 4);
    // Деления в нулях e — единственная разница в шагах.
    let extra = s.stats().accepted.abs_diff(plain.stats().accepted);
    assert!(extra < 60, "{extra}");
    // Трапеции по гладким участкам: второй порядок, h = 0,0025.
    let error: Vec<f64> = out
        .times()
        .iter()
        .zip(out.column(0))
        .map(|(&t, y)| if t < 4.321 { 0.5 - y } else { -0.4 - y })
        .collect();
    let sum = |f: fn(f64) -> f64| {
        error.windows(2).map(|w| 0.5 * (f(w[0]) + f(w[1])) * 0.0025).sum::<f64>()
    };
    let (i1, i2) = WithIntegrals::<RelayLoop>::integrals(s.state()).unwrap();
    assert!((i1 - sum(f64::abs)).abs() < 3e-3, "{i1}");
    assert!((i2 - sum(|e| e * e)).abs() < 3e-3, "{i2}");
    assert_eq!(WithIntegrals::<RelayLoop>::integrals(&[1.0, f64::MAX]), Err(Error::RangeHigh));
    assert_eq!(WithIntegrals::<RelayLoop>::integrals(&[f64::INFINITY, 1.0]), Err(Error::RangeHigh));
}

#[test]
fn m_f_017_wrapper_passes_everything_through() {
    /// Все необязательные функции отвечают приметными числами.
    struct Marked([Delay; 1]);
    impl System for Marked {
        type Mode = ();
        none!(switch outputs);
        fn dim(&self) -> usize {
            2
        }
        fn rhs(&self, _: &Point<'_, ()>, _: &mut [f64]) {}
        fn time_law(&self, (): &()) -> TimeLaw {
            TimeLaw::Harmonic(4.0)
        }
        fn next_known(&self, (): &()) -> Option<f64> {
            Some(7.0)
        }
        fn scale(&self, j: usize) -> f64 {
            (j + 3) as f64
        }
        fn delays(&self) -> Option<&dyn Delays<()>> {
            Some(self)
        }
        fn events(&self) -> Option<&dyn Events<()>> {
            Some(self)
        }
    }

    impl Delays<()> for Marked {
        fn inputs(&self) -> &[Delay] {
            &self.0
        }
        fn passes(&self, delay: usize, signal: usize) -> bool {
            (delay, signal) == (0, 1)
        }
        fn constant(&self, signal: usize, (): &()) -> bool {
            signal == 1
        }
        fn signals(&self) -> usize {
            2
        }
        fn record(&self, at: &Point<'_, ()>, out: &mut [f64]) {
            out.copy_from_slice(&[at.t, at.y.len() as f64]);
        }
    }

    impl Events<()> for Marked {
        fn guards(&self) -> usize {
            1
        }
        fn guard(&self, _: &Point<'_, ()>, _: &mut [f64]) {}
        fn guard_fifth(&self, _: usize, _: f64, _: f64, (): &()) -> f64 {
            5.0
        }
        fn noise(&self, _: usize, probe: &Probe<'_, ()>) -> f64 {
            (10 * probe.start.y.len() + probe.end.y.len()) as f64
        }
        fn surfaces(&self, _: &(), _: &mut Vec<Surface>) {}
    }
    impl ErrorSignal for Marked {
        fn error(&self, _: &Point<'_, ()>) -> f64 {
            0.0
        }
        fn error_noise(&self, probe: &Probe<'_, ()>) -> f64 {
            probe.start.y.len() as f64 / 8.0
        }
        fn error_fifth(&self, _: f64, _: f64, (): &()) -> f64 {
            6.0
        }
    }
    let s = WithIntegrals::new(Marked([Delay { signal: 0, tau: 1.0, direct: true }]));
    let (e, d) = (s.events().unwrap(), s.delays().unwrap());
    assert_eq!((s.dim(), e.guards(), d.inputs().len(), d.signals()), (4, 2, 1, 2));
    assert_eq!((d.passes(0, 0), d.passes(0, 1)), (false, true));
    assert_eq!((d.constant(0, &()), d.constant(1, &())), (false, true));
    let at = Point { t: 3.0, y: &[0.0; 4], delayed: &[0.0], mode: &() };
    let mut row = [0.0; 2];
    d.record(&at, &mut row);
    // Исходная система видит только свои координаты.
    assert_eq!(row, [3.0, 2.0]);
    assert_eq!([0, 1].map(|g| e.guard_fifth(g, 0.0, 1.0, &())), [5.0, 6.0]);
    let probe = Probe { start: at, end: at, rtol: 1e-9, atol: 1e-12 };
    assert_eq!([0, 1].map(|g| e.noise(g, &probe)), [22.0, 0.25]);
    assert_eq!((s.time_law(&()), s.next_known(&())), (TimeLaw::Harmonic(4.0), Some(7.0)));
    let unit = 1.0 / 18_446_744_073_709_551_616.0;
    assert_eq!([0, 1, 2, 3].map(|j| s.scale(j)), [3.0, 4.0, 1.0, unit]);
    // Без запаздываний их нет и у обёртки.
    assert!(WithIntegrals::new(Growth(1.0)).delays().is_none());
}

#[test]
fn m_f_013_scaled_coordinate_gives_the_same_steps() {
    // Координата, умноженная на 2⁻²⁰ вместе со своим atol: те же шаги и биты.
    struct Scaled(f64);
    impl System for Scaled {
        type Mode = ();
        none!(polynomial jumps switch delays events outputs);
        fn dim(&self) -> usize {
            1
        }
        fn rhs(&self, at: &Point<'_, ()>, dy: &mut [f64]) {
            dy[0] = -3.0 * at.y[0];
        }
        fn scale(&self, _: usize) -> f64 {
            self.0
        }
    }
    let go = |k: f64| {
        let (s, _) = run(Scaled(k), &[k], (), &grid(0.0, 9.0, 9));
        (s.state()[0] / k, s.stats())
    };
    assert_eq!(go(1.0), go(1.0 / 1_048_576.0));
}

/// e задана состоянием: e′ = λe.
struct Growth(f64);

impl System for Growth {
    type Mode = ();
    none!(polynomial jumps switch delays events outputs);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, at: &Point<'_, ()>, dy: &mut [f64]) {
        dy[0] = self.0 * at.y[0];
    }
}

impl ErrorSignal for Growth {
    fn error(&self, at: &Point<'_, ()>) -> f64 {
        at.y[0]
    }
    fn error_noise(&self, probe: &Probe<'_, ()>) -> f64 {
        probe.state(0)
    }
    fn error_fifth(&self, _: f64, _: f64, (): &()) -> f64 {
        0.0
    }
}

#[test]
fn m_f_017_large_error_keeps_a_representable_integral() {
    let y = WithIntegrals::<Growth>::initial(&[2e154]);
    let (s, _) = run(WithIntegrals::new(Growth(-1.0)), &y, (), &grid(0.0, 0.1, 200));
    let (i1, i2) = WithIntegrals::<Growth>::integrals(s.state()).unwrap();
    assert!((i1 / 1.903_251_639_280_81e153 - 1.0).abs() < 1e-9);
    assert!((i2 / 3.625_384_938_440_36e307 - 1.0).abs() < 1e-9);
    // e = e²⁰ᵗ, T = 20: истинное I₂ = 6,8·10³⁴⁵.
    let mut s = start(WithIntegrals::new(Growth(20.0)), &[1.0, 0.0, 0.0], ());
    let nodes = grid(0.0, 20.0, 2000);
    let end = s.run(&nodes, &(), &mut ());
    let total = end.and_then(|()| WithIntegrals::<Growth>::integrals(s.state()));
    assert_eq!(total, Err(Error::RangeHigh));
    assert_eq!(WithIntegrals::<Growth>::integrals(&[1.0]), Err(Error::LengthMismatch));
}

#[test]
fn m_f_017_right_rectangles() {
    // М-G-007: таблица на точных отсчётах e = e⁻ᵗ, T = 3.
    let table = [
        (200, 0.943_104_151_070_551_8, 0.491_316_621_038_691_67),
        (2000, 0.949_500_450_098_329_4, 0.498_012_857_046_210_7),
        (4000, 0.949_856_646_324_004_5, 0.498_386_646_961_346),
    ];
    for (n, i1, i2) in table {
        let h = 3.0 / f64::from(n);
        let mut s = RightSums::default();
        for k in 1..=n {
            s.add(h, -exp(-h * f64::from(k))).unwrap();
        }
        assert!((s.i1 / i1 - 1.0).abs() < 1e-13 && (s.i2 / i2 - 1.0).abs() < 1e-13, "{s:?}");
    }
    let mut s = RightSums::default();
    s.add(0.0005, 2e154).unwrap();
    assert!((s.i2 / 2e305 - 1.0).abs() < 1e-15);
    let kept = s;
    assert_eq!(s.add(1.0, 1e200), Err(Error::RangeHigh));
    assert_eq!(s.add(1.0, f64::NAN), Err(Error::NotFinite));
    assert_eq!(s, kept);
}

// ------------------------------------------------------- отказы и пределы

#[test]
fn m_f_013_step_budget() {
    let open = |tau| OpenDelay([Delay { signal: 0, tau, direct: false }]);
    // L = 50 с, τ = 10⁻⁶ с: 5·10⁷ шагов — отказ до старта.
    let mut out = Trajectory::new();
    let mut s = start(open(1e-6), &[0.0], ());
    assert_eq!(s.run(&[0.0, 50.0], &(), &mut out), Err(Error::StepBudget));
    assert_eq!((out.times().len(), s.stats().accepted), (0, 0));
    // Ровно предел проходит, на один шаг больше — нет.
    let options = Options { max_steps: 64, ..Options::default() };
    let limited = |tau| Dopri5::new(open(tau), 0.0, &[0.0], (), options).unwrap();
    assert_eq!(limited(1.0 / 65.0).run(&[0.0, 1.0], &(), &mut ()), Err(Error::StepBudget));
    let mut s = limited(1.0 / 64.0);
    assert_eq!(s.run(&[0.0, 1.0], &(), &mut ()), Ok(()));
    assert_eq!(s.stats().accepted, 64);
    // Продолжение: длина считается от текущего времени.
    let options = Options { max_steps: 25, ..Options::default() };
    let mut s = Dopri5::new(open(0.1), 0.0, &[0.0], (), options).unwrap();
    s.run(&[0.0, 1.0], &(), &mut ()).unwrap();
    s.run(&[2.0], &(), &mut ()).unwrap();
    // Готовый префикс при исчерпании в ходе счёта.
    let options = Options { max_steps: 64, ..Options::default() };
    let decay = Smooth(1, |_, y: &[f64], d: &mut [f64]| d[0] = -y[0]);
    let mut s = Dopri5::new(decay, 0.0, &[1.0], (), options).unwrap();
    let mut out = Trajectory::new();
    assert_eq!(s.run(&grid(0.0, 1.0, 100), &(), &mut out), Err(Error::StepBudget));
    assert!(out.times().len() > 50 && out.times().len() < 65);
}

#[test]
fn m_f_013_accuracy_and_overflow_are_reported() {
    // Y′ = Y² уходит в бесконечность при t = 1.
    let mut s = start(Smooth(1, |_, y: &[f64], d: &mut [f64]| d[0] = y[0] * y[0]), &[1.0], ());
    let mut out = Trajectory::new();
    let end = s.run(&grid(0.0, 2.0, 20), &(), &mut out);
    assert!(matches!(end, Err(Error::StepAccuracy | Error::RangeHigh)), "{end:?}");
    assert_eq!(out.times().len(), 10);
    assert!((s.time() - 1.0).abs() < 1e-6);
    // Рост до переполнения.
    let mut s = start(Smooth(1, |_, y: &[f64], d: &mut [f64]| d[0] = 100.0 * y[0]), &[1.0], ());
    assert_eq!(s.run(&grid(0.0, 10.0, 100), &(), &mut ()), Err(Error::RangeHigh));
    // Нечисло из правой части.
    let mut s =
        start(Smooth(1, |t: f64, _: &[f64], d: &mut [f64]| d[0] = (0.5 - t).sqrt()), &[1.0], ());
    assert_eq!(s.run(&grid(0.0, 1.0, 10), &(), &mut ()), Err(Error::NotFinite));
    assert!(s.time() <= 0.5);
    let mut s = start(Smooth(1, |_, _: &[f64], d: &mut [f64]| d[0] = f64::NAN), &[1.0], ());
    assert_eq!(s.run(&[0.0, 1.0], &(), &mut ()), Err(Error::NotFinite));
}

#[test]
fn m_f_010_history_memory_limit() {
    let system = || Feedback::new(Plant::new(&[1.0], &[1.0, 1.0]), 1.0);
    // Участок — 7 чисел; 50 участков меньше сотни шагов на глубину τ.
    let options = Options { max_bytes: 50 * 56, ..Options::default() };
    let mut s = Dopri5::new(system(), 0.0, &[0.0], (), options).unwrap();
    let mut out = Trajectory::new();
    assert_eq!(s.run(&grid(0.0, 3.0, 300), &(), &mut out), Err(Error::HistoryMemory));
    assert!(out.times().len() > 30 && out.times().len() < 51);
}

#[test]
fn wrong_input_is_refused() {
    let make = |y: &[f64], t| {
        let f = |_: f64, _: &[f64], d: &mut [f64]| d[0] = 0.0;
        Dopri5::new(Smooth(1, f), t, y, (), Options::default()).map(|_| ())
    };
    assert_eq!(make(&[], 0.0), Err(Error::LengthMismatch));
    assert_eq!(make(&[f64::NAN], 0.0), Err(Error::NotFinite));
    assert_eq!(make(&[0.0], f64::INFINITY), Err(Error::NotFinite));
    for (rtol, atol) in [(-1e-9, 1e-12), (1e-9, 0.0), (f64::NAN, 1e-12), (1e-9, f64::INFINITY)] {
        let f = |_: f64, _: &[f64], d: &mut [f64]| d[0] = 0.0;
        let options = Options { rtol, atol, ..Options::default() };
        let made = Dopri5::new(Smooth(1, f), 0.0, &[0.0], (), options).map(|_| ());
        assert_eq!(made, Err(Error::OutOfDomain));
    }
    let echo = |signal, tau| {
        let d = Delay { signal, tau, direct: true };
        Dopri5::new(Echo([d], 0.5), 0.0, &[0.0], (), Options::default()).map(|_| ())
    };
    assert_eq!(echo(1, 1.0), Err(Error::LengthMismatch));
    assert_eq!(echo(0, 0.0), Err(Error::Delay));
    assert_eq!(echo(0, f64::NAN), Err(Error::NotFinite));
    let mut s = start(Ladder { n: 1.0, changes: true, noise: 0.0 }, &[0.0], 0);
    for (nodes, e) in [
        (&[-1.0, 1.0][..], Error::TimeGrid),
        (&[0.0, 1.0, 1.0], Error::TimeGrid),
        (&[0.0, f64::NAN], Error::NotFinite),
    ] {
        assert_eq!(s.run(nodes, &(), &mut ()), Err(e));
    }
    assert_eq!(s.run(&[], &(), &mut ()), Ok(()));
    // Прямой проход, объявленный непрямым, даёт отказ, а не чужие числа.
    let d = Delay { signal: 0, tau: 0.5, direct: false };
    let mut hidden = start(Echo([d], 0.5), &[0.0], ());
    assert_eq!(hidden.run(&grid(0.0, 2.0, 10), &(), &mut ()), Err(Error::NotFinite));
    // Поверхность ссылается на несуществующую функцию.
    struct Bad;
    impl System for Bad {
        type Mode = ();
        none!(polynomial jumps switch delays outputs);
        fn dim(&self) -> usize {
            0
        }
        fn rhs(&self, _: &Point<'_, ()>, _: &mut [f64]) {}
        fn events(&self) -> Option<&dyn Events<()>> {
            Some(self)
        }
    }

    impl Events<()> for Bad {
        fn guards(&self) -> usize {
            0
        }
        fn guard(&self, _: &Point<'_, ()>, _: &mut [f64]) {}
        fn guard_fifth(&self, _: usize, _: f64, _: f64, _: &()) -> f64 {
            0.0
        }
        fn noise(&self, _: usize, _: &Probe<'_, ()>) -> f64 {
            0.0
        }
        fn surfaces(&self, (): &(), out: &mut Vec<Surface>) {
            out.push(Surface { id: 0, guard: 0, level: 0.0, direction: Direction::Up });
        }
    }
    let bad = Dopri5::new(Bad, 0.0, &[], (), Options::default()).map(|_| ());
    assert_eq!(bad, Err(Error::LengthMismatch));
}

#[test]
fn trait_defaults_describe_a_plain_system() {
    struct Bare;
    impl System for Bare {
        type Mode = u8;
        none!(polynomial jumps switch delays events outputs);
        fn dim(&self) -> usize {
            1
        }
        fn rhs(&self, at: &Point<'_, u8>, dy: &mut [f64]) {
            dy[0] = -at.y[0];
        }
    }
    assert_eq!(Bare.scale(0), 1.0);
    let delay = |direct| [Delay { signal: 0, tau: 1.0, direct }];
    assert!(Delays::passes(&Echo(delay(true), 0.5), 0, 0));
    assert!(!Delays::passes(&OpenDelay(delay(false)), 0, 0));
    // Траектория без выходов — только времена.
    let mut out = Trajectory::new();
    let mut solver = Dopri5::new(Bare, 0.0, &[1.0], 7, Options::default()).unwrap();
    solver.run(&[0.0, 1.0], &(), &mut out).unwrap();
    assert_eq!((out.times(), out.row(1), out.row(2)), (&[0.0, 1.0][..], Some(&[][..]), None));
    // Начало — тоже запись журнала; она не входит в счётчик дребезга.
    assert_eq!((out.events.len(), out.events[0].counted), (1, false));
    assert_eq!((*solver.mode(), solver.system().dim(), solver.stats().shortened), (7, 1, 0));

    struct Plain;
    impl Sampled for Plain {
        type Memory = ();
        none!(front commit history rows);
        fn dim(&self) -> usize {
            1
        }
        fn rhs(&self, _: &Node<'_, ()>, dy: &mut [f64]) {
            dy[0] = 1.0;
        }
    }
    assert_eq!((Plain.delays().len(), Plain.signals(), Plain.outputs()), (0, 0, 0));
    let mut out = Trajectory::new();
    let mut rk = Rk4::new(Plain, 0.0, 0.5, &[0.0], ()).unwrap();
    rk.run(&[0.0, 0.5, 1.0], &(), &mut out).unwrap();
    assert_eq!((rk.state()[0], rk.time(), out.times().len()), (1.0, 1.0, 3));
    assert!(out.events.is_empty());
}

// ------------------------------------------ продолжение, отмена, приёмник

/// Отмена на n-м опросе.
struct After(AtomicU64);

impl Cancel for After {
    fn is_cancelled(&self) -> bool {
        self.0.fetch_sub(1, Ordering::Relaxed) == 0
    }
}

fn delayed_relay() -> RelayLoop {
    let law = RelayLaw { on: 0.2, off: 0.1, b: 1.0 };
    RelayLoop::new(Plant::new(&[2.0], &[1.0, 1.4, 1.0]), law, 0.5, 0.3, 0.11).with_jump(4.321, -0.4)
}

fn bits(out: &Trajectory) -> Vec<u64> {
    let events = out.events.iter().flat_map(|e| [&[e.t], &e.left[..], &e.right[..]].concat());
    out.times()
        .iter()
        .copied()
        .chain((0..4).flat_map(|j| out.column(j)))
        .chain(events)
        .map(f64::to_bits)
        .collect()
}

#[test]
fn m_f_019_cancel_and_resume_give_the_same_bits() {
    let nodes = grid(0.0, 10.0, 100);
    let (whole, want) = run(delayed_relay(), &[0.0; 2], (0, 0), &nodes);
    assert!(want.events.len() > 10);
    let mut out = Trajectory::new();
    let mut s = start(delayed_relay(), &[0.0; 2], (0, 0));
    let mut stops = 0;
    // Каждый 7-й опрос — отмена: в том числе посреди локализации события.
    loop {
        let left = &nodes[out.times().len()..];
        match s.run(left, &After(AtomicU64::new(7)), &mut out) {
            Ok(()) => break,
            Err(e) => assert_eq!(e, Error::Cancelled),
        }
        stops += 1;
    }
    assert!(stops > 40, "{stops}");
    assert_eq!(bits(&out), bits(&want));
    assert_eq!(s.stats().accepted, whole.stats().accepted);
}

#[test]
fn m_f_019_two_windows_equal_one() {
    let (a, b) = (grid(0.0, 10.0, 2000), grid(10.0, 20.0, 2000));
    let all: Vec<f64> = a.iter().chain(&b[1..]).copied().collect();
    let (_, want) = run(delayed_relay(), &[0.0; 2], (0, 0), &all);
    assert_eq!(want.times().len(), 4001);
    let mut out = Trajectory::new();
    let mut s = start(delayed_relay(), &[0.0; 2], (0, 0));
    s.run(&a, &(), &mut out).unwrap();
    // Копия — независимый расчёт: её продолжение не портит исходный.
    let mut copy = s.clone();
    copy.run(&[11.0, 15.0], &(), &mut ()).unwrap();
    s.run(&b[1..], &(), &mut out).unwrap();
    assert_eq!(bits(&out), bits(&want));
}

#[test]
fn m_f_019_stopped_run_demands_the_same_nodes() {
    let nodes = grid(0.0, 10.0, 100);
    let mut out = Trajectory::new();
    let mut s = start(delayed_relay(), &[0.0; 2], (0, 0));
    assert_eq!(s.run(&nodes, &After(AtomicU64::new(60)), &mut out), Err(Error::Cancelled));
    let left = &nodes[out.times().len()..];
    let before = s.time();
    // Другая сетка дала бы другие биты: отказ, расчёт не тронут.
    let mut denser = left.to_vec();
    denser.insert(1, 0.5 * (left[0] + left[1]));
    for other in [&left[1..], &left[..left.len() - 1], &denser[..]] {
        assert_eq!(s.run(other, &(), &mut out), Err(Error::TimeGrid));
    }
    assert_eq!(s.time(), before);
    s.run(left, &(), &mut out).unwrap();
    assert_eq!(bits(&out), bits(&run(delayed_relay(), &[0.0; 2], (0, 0), &nodes).1));
    // Законченное окно продолжается с любой сеткой; биты от сетки зависят.
    s.run(&[11.0], &(), &mut ()).unwrap();
    let state = |n| run(delayed_relay(), &[0.0; 2], (0, 0), &grid(0.0, 10.0, n)).0.state()[0];
    assert!(state(100) != state(99) && (state(100) - state(99)).abs() < tolerance(1.0));
}

#[test]
fn m_f_019_event_log_limit() {
    // Запись с двумя сторонами по четыре числа.
    let size = size_of::<Event>() + 64;
    let events = |bytes| {
        let mut out = Trajectory::with_log_limit(bytes);
        let end = start(delayed_relay(), &[0.0; 2], (0, 0)).run(&[0.0, 10.0], &(), &mut out);
        (end, out.events.len())
    };
    assert_eq!(events(3 * size), (Err(Error::HistoryMemory), 3));
    assert_eq!(events(4 * size - 1), (Err(Error::HistoryMemory), 3));
    assert_eq!(events(1000 * size).0, Ok(()));
}

#[test]
fn m_f_019_snapshot_counts_every_array() {
    let nodes = grid(0.0, 1.0, 10);
    let decay =
        Smooth(3, |_, y: &[f64], d: &mut [f64]| d.iter_mut().zip(y).for_each(|(d, y)| *d = -y));
    let mut s = start(decay, &[1.0; 3], ());
    // Десять массивов по n, стадии 7n, плотный вывод 4n, выходы n: 22n чисел.
    let own = size_of_val(&s) + 22 * 3 * 8;
    assert_eq!(s.snapshot_bytes(), own);
    let mut out = Trajectory::new();
    assert_eq!(s.run(&nodes, &After(AtomicU64::new(5)), &mut out), Err(Error::Cancelled));
    assert_eq!(s.snapshot_bytes(), own + 8 * (11 - out.times().len()));
}

#[test]
fn m_f_019_snapshot_size_and_jumps() {
    let nodes = grid(0.0, 10.0, 100);
    let mut out = Trajectory::new();
    let mut s = start(delayed_relay(), &[0.0; 2], (0, 0));
    let empty = s.snapshot_bytes();
    assert_eq!(s.run(&nodes, &After(AtomicU64::new(200)), &mut out), Err(Error::Cancelled));
    // История: 12 чисел на участок, глубина — τ = 0,3 с при шаге до 0,1 с; ещё
    // оставшиеся узлы.
    let grown = s.snapshot_bytes() - empty;
    let left = 8 * (nodes.len() - out.times().len());
    assert!(grown > left + 3 * 96 && grown < left + 100 * 96, "{grown} {left}");
    // Скачки u и ẏ — списком сторон, у y скачков нет.
    assert_eq!(out.jumps(0).count(), 0);
    let u: Vec<_> = out.jumps(3).collect();
    assert_eq!(u[0], (0.0, 0.0, 1.0));
    assert!(u.windows(2).all(|w| w[0].2 == w[1].1 && w[0].0 < w[1].0));
    assert_eq!(out.jumps(9).count(), 0);
    let ring = Rk4::new(SampledRelay(delayed_relay()), 0.0, 0.1, &[0.0; 2], 0).unwrap();
    assert!(ring.snapshot_bytes() > 32 && ring.snapshot_bytes() < 1000);
}

/// Приёмник, который складывает куски и считает вызовы.
#[derive(Default)]
struct Chunks {
    nodes: Vec<(f64, f64)>,
    events: Vec<f64>,
    limit: usize,
}

impl Sink for Chunks {
    fn node(&mut self, t: f64, row: &[f64]) -> Result<()> {
        // Событие с тем же временем уже получено.
        assert!(self.events.iter().all(|&e| e <= t + 1e-14));
        self.nodes.push((t, row[0]));
        if self.nodes.len() == self.limit { Err(Error::HistoryMemory) } else { Ok(()) }
    }
    fn event(&mut self, event: Event) -> Result<()> {
        assert!(self.nodes.last().is_none_or(|n| n.0 <= event.t));
        self.events.push(event.t);
        Ok(())
    }
}

#[test]
fn m_f_019_numbers_do_not_depend_on_the_sink() {
    let nodes = grid(0.0, 10.0, 100);
    let (s, want) = run(delayed_relay(), &[0.0; 2], (0, 0), &nodes);
    let mut chunks = Chunks::default();
    let mut a = start(delayed_relay(), &[0.0; 2], (0, 0));
    a.run(&nodes, &(), &mut chunks).unwrap();
    let mut b = start(delayed_relay(), &[0.0; 2], (0, 0));
    b.run(&nodes, &(), &mut ()).unwrap();
    assert_eq!((a.state(), b.state()), (s.state(), s.state()));
    let y: Vec<f64> = chunks.nodes.iter().map(|n| n.1).collect();
    assert_eq!(y, want.column(0).collect::<Vec<_>>());
    assert_eq!(chunks.events.len(), want.events.len());
    // Отказ приёмника прекращает счёт.
    let mut full = Chunks { limit: 5, ..Chunks::default() };
    let mut c = start(delayed_relay(), &[0.0; 2], (0, 0));
    assert_eq!(c.run(&nodes, &(), &mut full), Err(Error::HistoryMemory));
    assert_eq!(full.nodes.len(), 5);
    // Траектория другой ширины не дописывается.
    let mut out = want;
    let decay = Smooth(1, |_, y: &[f64], d: &mut [f64]| d[0] = -y[0]);
    assert_eq!(start(decay, &[1.0], ()).run(&nodes, &(), &mut out), Err(Error::LengthMismatch));
}

// ------------------------------------------------------ совместимость 1.1

/// Линейная система 1.1: правая часть — функция от состояния и входов истории.
struct Steps<F, G> {
    dim: usize,
    delays: Vec<StepDelay>,
    rhs: F,
    signal: G,
}

impl<F, G> Sampled for Steps<F, G>
where
    F: Fn(&Node<'_, ()>, &mut [f64]),
    G: Fn(&Node<'_, ()>) -> f64,
{
    type Memory = ();
    none!(front commit);
    fn dim(&self) -> usize {
        self.dim
    }
    fn rhs(&self, at: &Node<'_, ()>, dy: &mut [f64]) {
        (self.rhs)(at, dy);
    }
    fn delays(&self) -> &[StepDelay] {
        &self.delays
    }
    fn signals(&self) -> usize {
        1
    }
    fn record(&self, at: &Node<'_, ()>, out: &mut [f64]) {
        out[0] = (self.signal)(at);
    }
    fn outputs(&self) -> usize {
        self.dim
    }
    fn output(&self, at: &Node<'_, ()>, out: &mut [f64]) {
        out.copy_from_slice(at.y);
    }
}

#[test]
fn m_f_011_factor_and_stability() {
    let z = |re, im| Complex::new(re, im);
    assert_eq!(rk4_factor(z(-1.0, 0.0)), z(0.375, 0.0));
    assert!((rk4_factor(z(-15.0, 0.0)).re - 1645.375).abs() < 1e-11);
    // i = 1, z = i: 1 − ½ + 1/24 + i(1 − 1/6).
    let r = rk4_factor(z(0.0, 1.0));
    assert!((r.re - 13.0 / 24.0).abs() < 1e-15 && (r.im - 5.0 / 6.0).abs() < 1e-15);
    let bad = |l, h| rk4_is_unstable(l, h).unwrap();
    assert!(bad(z(-1000.0, 0.0), 0.015) && !bad(z(-1000.0, 0.0), 0.0025));
    // Граница на оси: |R₄(jx)|² = 1 − x⁶/72 + x⁸/576 > 1 при x > 2√2.
    let edge = 8.0_f64.sqrt();
    assert!(!bad(z(0.0, edge.next_down()), 1.0) && bad(z(0.0, edge.next_up()), 1.0));
    assert!(!bad(z(0.0, 0.0), 1.0));
    // Физически неустойчивая мода растёт законно.
    assert!(!bad(z(3.0, 0.0), 1.0));
    assert_eq!(check_rk4_step(&[z(-1.0, 2.0), z(-1000.0, 0.0)], 0.015), Err(Error::Rk4Unstable));
    assert_eq!(check_rk4_step(&[z(-1.0, 2.0), z(-100.0, 0.0)], 0.015), Ok(()));
    assert_eq!(rk4_is_unstable(z(f64::NAN, 0.0), 1.0), Err(Error::NotFinite));
    assert_eq!(rk4_is_unstable(z(1.0, 0.0), f64::INFINITY), Err(Error::NotFinite));
}

fn rk4_decay(n: usize) -> f64 {
    let s = Steps {
        dim: 1,
        delays: vec![],
        rhs: |at: &Node<'_, ()>, d: &mut [f64]| d[0] = -at.y[0],
        signal: |_: &Node<'_, ()>| 0.0,
    };
    let mut s = Rk4::new(s, 0.0, 1.0 / n as f64, &[1.0], ()).unwrap();
    s.run(&grid(0.0, 1.0, n), &(), &mut ()).unwrap();
    s.state()[0] - exp(-1.0)
}

#[test]
fn m_f_011_order_four() {
    assert!((rk4_decay(1) + exp(-1.0) - 0.375).abs() < 1e-16);
    let (a, b) = (rk4_decay(20), rk4_decay(40));
    assert!((15.0..17.5).contains(&(a / b)), "{}", a / b);
}

#[test]
fn m_f_012_linear_history() {
    // U(t) = t, d = 1, шаг от 3 до 4: стадии 2; 2,5; 2,5; 3, приращение 2,5.
    let seen = std::cell::RefCell::new(vec![]);
    let s = Steps {
        dim: 1,
        delays: vec![StepDelay { signal: 0, steps: 1 }],
        rhs: |at: &Node<'_, ()>, d: &mut [f64]| {
            seen.borrow_mut().push((at.t, at.side, at.delayed[0]));
            d[0] = at.delayed[0];
        },
        signal: |at: &Node<'_, ()>| at.t,
    };
    let mut s = Rk4::new(s, 0.0, 1.0, &[0.0], ()).unwrap();
    s.run(&[0.0, 1.0, 2.0, 3.0], &(), &mut ()).unwrap();
    let before = s.state()[0];
    s.run(&[4.0], &(), &mut ()).unwrap();
    assert_eq!(s.state()[0] - before, 2.5);
    let stage = seen.borrow()[12..].to_vec();
    use Side::{Left, Middle, Right};
    assert_eq!(
        stage,
        [(3.0, Right, 2.0), (3.5, Middle, 2.5), (3.5, Middle, 2.5), (4.0, Left, 3.0)]
    );
}

#[test]
fn m_f_012_jump_at_a_node_and_ring_wrap() {
    // U = 1 с момента 0: через d шагов интеграл растёт ровно с узла d.
    for d in [1, 700, 1022] {
        let s = Steps {
            dim: 1,
            delays: vec![StepDelay { signal: 0, steps: d }],
            rhs: |at: &Node<'_, ()>, y: &mut [f64]| y[0] = at.delayed[0],
            signal: |_: &Node<'_, ()>| 1.0,
        };
        let mut out = Trajectory::new();
        let mut s = Rk4::new(s, 0.0, 1.0, &[0.0], ()).unwrap();
        s.run(&grid(0.0, 3000.0, 3000), &(), &mut out).unwrap();
        for (k, y) in out.column(0).enumerate() {
            assert_eq!(y, k.saturating_sub(d) as f64, "{d} {k}");
        }
    }
    let q = |a: u32, b: u32| RBig::from_parts(a.into(), b.into());
    assert_eq!(delay_steps(&q(512, 100), &q(5, 1000)), Err(Error::DelayTooLong));
    assert_eq!(delay_steps(&q(1022, 1), &q(1, 1)), Ok(1022));
    assert_eq!(delay_steps(&q(1023, 1), &q(1, 1)), Err(Error::DelayTooLong));
    assert_eq!(delay_steps(&q(1, 2), &q(1, 1)), Ok(0));
}

/// y′ = N(ξ)(t − d·h), ξ(t) — заданный вход с фронтом в точке `front` (номер в
/// половинах шага): (доля шага, сторона) → ξ. Память — число, закон — функция.
struct Shaped<X, N> {
    xi: X,
    law: N,
    front: usize,
    delays: Vec<StepDelay>,
}

impl<X, N> Sampled for Shaped<X, N>
where
    X: Fn(f64, bool) -> f64,
    N: Fn(f64, f64) -> f64,
{
    type Memory = f64;
    none!(rows);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, at: &Node<'_, f64>, dy: &mut [f64]) {
        self.record(at, dy);
        if let Some(&u) = at.delayed.first() {
            dy[0] = u;
        }
    }
    fn front(&self, node: usize) -> bool {
        self.front == 2 * node
    }
    fn commit(&self, at: &Node<'_, f64>, next: &mut f64) -> bool {
        let mut u = [0.0];
        self.record(at, &mut u);
        *next = u[0];
        false
    }
    fn delays(&self) -> &[StepDelay] {
        &self.delays
    }
    fn signals(&self) -> usize {
        1
    }
    fn record(&self, at: &Node<'_, f64>, out: &mut [f64]) {
        let n = |after| (self.law)((self.xi)(at.t, after), *at.memory);
        out[0] = match (at.half.cmp(&self.front), at.side) {
            (std::cmp::Ordering::Equal, Side::Middle) => 0.5 * (n(false) + n(true)),
            (std::cmp::Ordering::Equal, Side::Left) | (std::cmp::Ordering::Less, _) => n(false),
            _ => n(true),
        };
    }
}

fn shaped<X, N>(system: Shaped<X, N>, h: f64, end: f64, memory: f64) -> f64
where
    X: Fn(f64, bool) -> f64,
    N: Fn(f64, f64) -> f64,
{
    let n = (end / h).round() as usize;
    let mut s = Rk4::new(system, 0.0, h, &[0.0], memory).unwrap();
    s.run(&grid(0.0, end, n), &(), &mut ()).unwrap();
    s.state()[0]
}

#[test]
fn m_f_011_front_at_a_node_and_in_the_middle() {
    // y′ = f, f: 0 → 2. Фронт в узле 0,3 или в середине шага — вклад точен.
    for (front, area) in [(6, 2.0 * 0.7), (7, 2.0 * 0.65)] {
        let xi = |_: f64, after: bool| if after { 2.0 } else { 0.0 };
        let s = Shaped { xi, law: |x, _| x, front, delays: vec![] };
        assert!((shaped(s, 0.1, 1.0, 0.0) - area).abs() < 1e-14, "{front}");
    }
}

#[test]
fn m_f_011_memory_is_fixed_on_both_sides() {
    // R-5.6m-5: люфт (1; 0,2; 0), ξ = t и скачок −0,1 в t = 1, W = 1/p. Без левой
    // части узла путь последнего шага терялся бы. u = t − 0,2 на [0,2; 1], затем
    // 0,8, пока ξ − 0,2 < 0,8, то есть до t = 1,1; дальше t − 0,3.
    let exact = 0.32 + 0.08 + 0.8 * 0.4 + 0.08;
    for h in [0.05, 0.025, 0.0125] {
        let xi = |t: f64, after: bool| if after { t - 0.1 } else { t };
        let law = |x: f64, z: f64| z.max(x - 0.2).min(x + 0.2);
        let front = 2 * (1.0 / h) as usize;
        let y = shaped(Shaped { xi, law, front, delays: vec![] }, h, 1.5, 0.0);
        assert!((y - exact).abs() < 1e-12, "{h}: {:e}", y - exact);
    }
}

#[test]
fn m_f_012_left_value_is_the_law_itself() {
    // R-5.6m-1: реле с наклоном (1; 0,5; 0,5; 45°), вход 1 + t, задержка 0,1:
    // u = 1,5 + t. Удержание прошлого выхода дало бы ошибку первого порядка.
    for (h, steps) in [(0.05, 2), (0.025, 4), (0.0125, 8)] {
        let law = |x: f64, _: f64| if x > 0.5 { 1.0 + (x - 0.5) } else { 0.0 };
        let delays = vec![StepDelay { signal: 0, steps }];
        let s = Shaped { xi: |t, _| 1.0 + t, law, front: usize::MAX, delays };
        let y = shaped(s, h, 1.0, 1.0);
        assert!((y - (1.5 * 0.9 + 0.405)).abs() < 1e-13, "{h}: {y}");
    }
    // Реле сменило ветвь между узлами 3 и 4: стадии ½ получают полусумму, всего
    // за шаг — ½·h, что бы ни было внутри него.
    let law = |x: f64, p: f64| if x > 0.35 { 1.0 } else { p };
    let delays = vec![StepDelay { signal: 0, steps: 2 }];
    let s = Shaped { xi: |t, _| t, law, front: usize::MAX, delays };
    let y = shaped(s, 0.1, 1.0, 0.0);
    assert!((y - 0.1 * (0.5 + 4.0)).abs() < 1e-14, "{y}");
}

/// Прямой проход на сетке: u = 1 − u(t − 3h)/2, y′ = u. Выдаёт y и u.
struct GridEcho([StepDelay; 1]);

impl Sampled for GridEcho {
    type Memory = ();
    none!(front commit);
    fn dim(&self) -> usize {
        1
    }
    fn rhs(&self, at: &Node<'_, ()>, dy: &mut [f64]) {
        dy[0] = 1.0 - 0.5 * at.delayed[0];
    }
    fn delays(&self) -> &[StepDelay] {
        &self.0
    }
    fn signals(&self) -> usize {
        1
    }
    fn record(&self, at: &Node<'_, ()>, out: &mut [f64]) {
        self.rhs(at, out);
    }
    fn outputs(&self) -> usize {
        2
    }
    fn output(&self, at: &Node<'_, ()>, out: &mut [f64]) {
        out[0] = at.y[0];
        self.rhs(at, &mut out[1..]);
    }
}

#[test]
fn m_f_012_history_front_splits_the_node() {
    // Скачки u приходят ровно в узлы 3, 6, 9…: обе стороны узла различны, и
    // площадь точна.
    let mut out = Trajectory::new();
    let echo = GridEcho([StepDelay { signal: 0, steps: 3 }]);
    let mut s = Rk4::new(echo, 0.0, 0.1, &[0.0], ()).unwrap();
    s.run(&grid(0.0, 1.5, 15), &(), &mut out).unwrap();
    let (mut y, mut u) = (0.0, 1.0);
    for k in 0..=15 {
        if k > 0 {
            y += 0.1 * u;
            if k % 3 == 0 {
                u = 1.0 - 0.5 * u;
            }
        }
        let row = out.row(k).unwrap();
        assert!((row[0] - y).abs() < 1e-14 && (row[1] - u).abs() < 1e-15, "{k}: {row:?}");
    }
}

/// Реле с порогом 1 и вход 0 → 5 в узле 3. Выдаёт вход и выход реле.
struct Kick;

impl Kick {
    fn input(at: &Node<'_, f64>) -> f64 {
        if at.half > 6 || (at.half == 6 && at.side == Side::Right) { 5.0 } else { 0.0 }
    }
}

impl Sampled for Kick {
    type Memory = f64;
    none!(history);
    fn dim(&self) -> usize {
        0
    }
    fn rhs(&self, _: &Node<'_, f64>, _: &mut [f64]) {}
    fn front(&self, node: usize) -> bool {
        node == 3
    }
    fn commit(&self, at: &Node<'_, f64>, next: &mut f64) -> bool {
        *next = if Self::input(at) > 1.0 { 1.0 } else { *at.memory };
        next != at.memory
    }
    fn outputs(&self) -> usize {
        2
    }
    fn output(&self, at: &Node<'_, f64>, out: &mut [f64]) {
        let x = Self::input(at);
        out.copy_from_slice(&[x, if x > 1.0 { 1.0 } else { *at.memory }]);
    }
}

#[test]
fn m_f_011_event_at_a_front_has_two_sides() {
    let mut out = Trajectory::new();
    let mut s = Rk4::new(Kick, 0.0, 0.1, &[], -1.0).unwrap();
    s.run(&grid(0.0, 0.6, 6), &(), &mut out).unwrap();
    assert_eq!(out.events.len(), 1);
    let e = &out.events[0];
    assert_eq!((e.t, e.counted), (grid(0.0, 0.6, 6)[3], true));
    assert_eq!((&e.left[..], &e.right[..]), (&[0.0, -1.0][..], &[5.0, 1.0][..]));
    assert_eq!(out.column(1).collect::<Vec<_>>(), [-1.0, -1.0, -1.0, 1.0, 1.0, 1.0, 1.0]);
    assert_eq!(out.jumps(1).collect::<Vec<_>>(), [(e.t, -1.0, 1.0)]);
}

/// Два сигнала с разными сдвигами: y₁′ = U(t − 1), y₂′ = V(t − 2), U = t, V = 10t.
struct TwoSignals([StepDelay; 2]);

impl Sampled for TwoSignals {
    type Memory = ();
    none!(front commit rows);
    fn dim(&self) -> usize {
        2
    }
    fn rhs(&self, at: &Node<'_, ()>, dy: &mut [f64]) {
        dy.copy_from_slice(at.delayed);
    }
    fn delays(&self) -> &[StepDelay] {
        &self.0
    }
    fn signals(&self) -> usize {
        2
    }
    fn record(&self, at: &Node<'_, ()>, out: &mut [f64]) {
        out.copy_from_slice(&[at.t, 10.0 * at.t]);
    }
}

fn two_signals() -> Rk4<TwoSignals> {
    let d = [StepDelay { signal: 0, steps: 1 }, StepDelay { signal: 1, steps: 2 }];
    Rk4::new(TwoSignals(d), 0.0, 1.0, &[0.0; 2], ()).unwrap()
}

#[test]
fn m_f_012_signals_are_stored_apart() {
    let mut s = two_signals();
    let own = size_of_val(&s) + 8 * (2 + 2 + 4 * 1024 + 8 + 2 + 2);
    assert_eq!(s.snapshot_bytes(), own);
    // Свежий расчёт без узла t = 0: начало записывается само.
    s.run(&[1.0, 2.0, 3.0, 4.0, 5.0], &(), &mut ()).unwrap();
    // ∫ (t − 1) на [1; 5] = 8, ∫ 10(t − 2) на [2; 5] = 45.
    assert_eq!(s.state(), [8.0, 45.0]);
    let stop = s.run(&[6.0, 7.0, 8.0], &After(AtomicU64::new(1)), &mut ());
    assert_eq!((stop, s.time()), (Err(Error::Cancelled), 6.0));
    assert_eq!(s.snapshot_bytes(), own + 16);
    assert_eq!(s.run(&[7.0], &(), &mut ()), Err(Error::TimeGrid));
    s.run(&[7.0, 8.0], &(), &mut ()).unwrap();
}

#[test]
fn m_f_011_nodes_must_follow_the_step() {
    let go = |node: f64| two_signals().run(&[0.0, node], &(), &mut ());
    assert_eq!((go(1.0 + 5e-7), go(1.0 - 5e-7)), (Ok(()), Ok(())));
    assert_eq!((go(1.0 + 2e-6), go(1.0 - 2e-6)), (Err(Error::TimeGrid), Err(Error::TimeGrid)));
    // Далеко от нуля узел округлён грубее, чем шаг.
    let plain = || Steps {
        dim: 1,
        delays: vec![],
        rhs: |_: &Node<'_, ()>, d: &mut [f64]| d[0] = 1.0,
        signal: |_: &Node<'_, ()>| 0.0,
    };
    let (t, h) = (1e6, 1e-5);
    let mut s = Rk4::new(plain(), t, h, &[0.0], ()).unwrap();
    s.run(&[t, t + h, t + 2.0 * h], &(), &mut ()).unwrap();
}

/// Секция 2 golden: W = e^(−0,5p)/((p + 1)(2p + 1)), R = 1 + 2/p, H = 1, f = 1.
fn golden_2(n: usize) -> f64 {
    let h = 1.25 / n as f64;
    let steps = delay_steps(&RBig::try_from(0.5).unwrap(), &(RBig::from(5) / RBig::from(4 * n)));
    let u = |at: &Node<'_, ()>| (1.0 - at.y[0]) + 2.0 * at.y[2];
    let s = Steps {
        dim: 3,
        delays: vec![StepDelay { signal: 0, steps: steps.unwrap() }],
        rhs: |at: &Node<'_, ()>, d: &mut [f64]| {
            d[0] = at.y[1];
            d[1] = (at.delayed[0] - 3.0 * at.y[1] - at.y[0]) / 2.0;
            d[2] = 1.0 - at.y[0];
        },
        signal: u,
    };
    let mut s = Rk4::new(s, 0.0, h, &[0.0; 3], ()).unwrap();
    s.run(&grid(0.0, 1.25, n), &(), &mut ()).unwrap();
    s.state()[0]
}

#[test]
fn m_f_012_golden_section_2() {
    let exact = 0.151_326_580_122;
    let (a, b) = (golden_2(250), golden_2(500));
    assert!((a - 0.151_326_562_670).abs() < 1e-12, "{a}");
    assert!((a - exact + 1.745e-8).abs() < 2e-11, "{}", a - exact);
    // Среднее двух соседних записей: второй порядок.
    assert!((3.9..4.1).contains(&((a - exact) / (b - exact))));
}

#[test]
fn rk4_refuses_wrong_input_and_can_be_cancelled() {
    let make = |h, steps| {
        let s = Steps {
            dim: 1,
            delays: vec![StepDelay { signal: 0, steps }],
            rhs: |at: &Node<'_, ()>, d: &mut [f64]| d[0] = at.y[0] * at.y[0],
            signal: |_: &Node<'_, ()>| 0.0,
        };
        Rk4::new(s, 0.0, h, &[1.0], ())
    };
    assert_eq!(make(0.0, 1).err(), Some(Error::TimeGrid));
    assert_eq!(make(f64::NAN, 1).err(), Some(Error::NotFinite));
    assert_eq!(make(0.1, 0).err(), Some(Error::Delay));
    assert_eq!(make(0.1, 1023).err(), Some(Error::DelayTooLong));
    let mut s = make(0.1, 1).unwrap();
    assert_eq!(s.run(&[0.0, 0.2], &(), &mut ()), Err(Error::TimeGrid));
    // Y′ = Y²: РК4 проскакивает полюс и переполняется.
    let mut out = Trajectory::new();
    assert_eq!(s.run(&grid(0.0, 5.0, 50), &(), &mut out), Err(Error::RangeHigh));
    assert!(out.times().len() > 10 && out.times().len() < 51);
    // Отмена и продолжение по частям: те же биты.
    let relay = || {
        let law = SampledRelay(double_integrator_relay(0.2001, -0.2001));
        Rk4::new(law, 0.0, 0.05, &[0.0; 2], 1).unwrap()
    };
    let nodes = grid(0.0, 10.0, 200);
    let (mut want, mut got) = (Trajectory::new(), Trajectory::new());
    relay().run(&nodes, &(), &mut want).unwrap();
    let mut s = relay();
    while let Err(e) = s.run(&nodes[got.times().len()..], &After(AtomicU64::new(9)), &mut got) {
        assert_eq!(e, Error::Cancelled);
    }
    assert_eq!(got, want);
}
