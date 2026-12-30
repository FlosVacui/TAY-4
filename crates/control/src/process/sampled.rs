//! Режим совместимости 1.1: схема как система для РК4 с постоянным шагом
//! (М-F-003, М-F-011, М-F-012). Отдельно от основного режима (ADR-0002,
//! правило 5); общие только уравнения схемы.

use tay4_core::Result;
use tay4_core::nonlin::{Memory, Nonlinearity};
use tay4_core::ode::compat::{Node, Sampled, Side as Stage, StepDelay};
use tay4_core::poly::RBig;

use crate::error::BadElement;
use crate::process::ProcessModel;
use crate::process::drive::Drive;
use crate::process::flow::Gain;
use crate::process::net::{NO_RATES, Net, Past, Wires};
use crate::process::run::Quantity;
use crate::random::{MAX_STEPS, TooManySteps};
use crate::scheme::Position;
use crate::signal::{Side, Signal, Signals, Timeline};

/// Ступенчатое воздействие на сетке: фронты — в половинах шага.
#[derive(Clone, Debug)]
struct Steps {
    /// Удвоенное положение фронта: чётное — ровно в точке сетки с номером
    /// `at/2`, нечётное — между точками. Сравнение точное (М-F-002).
    at: Vec<usize>,
    /// Уровень до первого фронта и после каждого.
    levels: Vec<f64>,
    /// До какого момента фронты уже найдены.
    until: f64,
}

impl Steps {
    /// Уровни слева и справа от точки с номером `half`.
    fn sides(&self, half: usize) -> [f64; 2] {
        let point = 2 * half;
        let left = self.at.partition_point(|&e| e < point);
        let right = left + self.at[left..].iter().take_while(|&&e| e == point).count();
        [self.levels[left], self.levels[right]]
    }

    fn has_front(&self, half: usize) -> bool {
        self.at.binary_search(&(2 * half)).is_ok()
    }
}

/// Уровень воздействия сразу после момента `t`. М-F-006.
///
/// Высота импульса — S/d. Основной режим берёт её по фронтам в f64, потому что по
/// ним шагает; здесь фронт стоит на сетке точно, и ширина — ровно d.
fn level(signals: &mut Signals, p: Position, t: f64, pulse: Option<f64>) -> Answer<f64> {
    let level = signals.value(p, t, Side::Right)?;
    Ok(pulse.filter(|_| level != 0.0).unwrap_or(level))
}

type Answer<T> = core::result::Result<T, TooManySteps>;

/// Фронтов за один вызов [`Grid11::extend`]: около миллисекунды.
const PORTION: usize = 1000;

/// Процесс на сетке 1.1.
#[derive(Clone, Debug)]
pub(crate) struct Grid11 {
    net: Net,
    law: Nonlinearity,
    /// Гладкие воздействия.
    line: Timeline,
    drives: [Drive; 4],
    steps: [Option<Steps>; 4],
    signals: Signals,
    /// Типы воздействий.
    kinds: [u8; 4],
    /// Высота импульса типа 9.
    pulses: [Option<f64>; 4],
    /// Половина шага, точно.
    half: RBig,
    delays: Vec<StepDelay>,
    /// Места входов G, H, W в списке запаздываний.
    slots: [Option<usize>; 3],
    outputs: Vec<Quantity>,
    /// Вес сигналов во входе N, если от состояний он не зависит: такой вход ставят на
    /// порог только числа схемы. М-F-009.
    xi: Option<Gain>,
}

impl Grid11 {
    /// `h` — шаг; `steps` — запаздывания W, R, H, G в шагах (М-F-012).
    pub(crate) fn new(
        model: &ProcessModel,
        line: Timeline,
        h: &RBig,
        steps: [usize; 4],
        outputs: Vec<Quantity>,
    ) -> Result<Answer<Self>> {
        let mut delays = Vec::new();
        let mut add = |steps: usize, signal: usize| {
            (steps > 0).then(|| {
                delays.push(StepDelay { signal, steps });
                delays.len() - 1
            })
        };
        let slots = [add(steps[3], 0), add(steps[2], 1), add(steps[0], 0)];
        let mut signals = model.signals();
        let drives = Position::SIGNALS.map(|p| model.signal(p).map_or(Drive::Level, Drive::new));
        let pulses = Position::SIGNALS.map(|p| {
            let pulse = model.signal(p).filter(|s| s.kind() == 9);
            pulse.map(|s| s.params()[0].value() / s.params()[1].value())
        });
        let mut tracks = [const { None }; 4];
        for (i, p) in Position::SIGNALS.into_iter().enumerate() {
            if drives[i].is_level() {
                match level(&mut signals, p, 0.0, pulses[i]) {
                    Ok(level) => {
                        tracks[i] = Some(Steps { at: Vec::new(), levels: vec![level], until: 0.0 });
                    }
                    Err(e) => return Ok(Err(e)),
                }
            }
        }
        let net = Net::new(model)?;
        let xi = Gain::of(net.dim(), delays.len(), |u| {
            net.wires(&u.states, u.inputs, &past(slots, &u.delayed), |_| 0.0).xi
        });
        Ok(Ok(Self {
            net,
            law: *model.nonlinearity(),
            line,
            drives,
            steps: tracks,
            signals,
            kinds: Position::SIGNALS.map(|p| model.signal(p).map_or(1, Signal::kind)),
            pulses,
            half: h / RBig::from(2),
            delays,
            slots,
            outputs,
            xi: Some(xi).filter(|xi| xi.states.iter().all(|c| *c == 0.0)),
        }))
    }

    /// Найти фронты до момента `until`, не больше [`PORTION`] за вызов. `false` —
    /// остались ещё: между вызовами проверяется отмена. М-F-006, М-F-007.
    pub(crate) fn extend(&mut self, until: f64) -> Answer<bool> {
        let mut left = PORTION;
        for (i, p) in Position::SIGNALS.into_iter().enumerate() {
            let Some(track) = &mut self.steps[i] else { continue };
            while let Some(edge) =
                self.signals.next_edge(p, track.until)?.filter(|e| e.time <= until)
            {
                if track.at.len() >= MAX_STEPS {
                    let kind = self.kinds[i];
                    let param = Some(usize::from(kind != 5));
                    return Err(TooManySteps { element: BadElement { position: p, kind, param } });
                }
                if left == 0 {
                    return Ok(false);
                }
                left -= 1;
                let place = &edge.exact / &self.half;
                let whole = place.floor();
                let odd = place != RBig::from(whole.clone());
                // Дальше 2⁶² половин шага счёт не доходит.
                let whole = usize::try_from(&whole).unwrap_or(usize::MAX / 4).min(usize::MAX / 4);
                track.at.push(2 * whole + usize::from(odd));
                track.levels.push(level(&mut self.signals, p, edge.time, self.pulses[i])?);
                track.until = edge.time;
            }
            track.until = track.until.max(until);
        }
        Ok(true)
    }

    fn inputs(&self, at: &Node<'_, Memory>) -> [f64; 4] {
        // До начала опыта — покой (М-F-003).
        if at.half == 0 && at.side == Stage::Left {
            return [0.0; 4];
        }
        core::array::from_fn(|i| match &self.steps[i] {
            None => self.line.value(Position::SIGNALS[i], at.t, Side::At),
            Some(s) => {
                let [left, right] = s.sides(at.half);
                match at.side {
                    Stage::Left => left,
                    Stage::Right => right,
                    // Фронт в середине шага — полусумма (М-F-011).
                    Stage::Middle if left == right => left,
                    Stage::Middle => 0.5 * (left + right),
                }
            }
        })
    }

    fn wires(&self, at: &Node<'_, Memory>) -> (Wires, Past) {
        let past = past(self.slots, at.delayed);
        let law = |x: f64| self.law.output_sampled(self.input_of_n(x, at), at.memory);
        (self.net.wires(at.y, self.inputs(at), &past, law), past)
    }

    /// Вход N: неотличимый от порога стоит на пороге, как в основном режиме. М-F-009.
    fn input_of_n(&self, x: f64, at: &Node<'_, Memory>) -> f64 {
        let Some(gain) = &self.xi else { return x };
        let noise = gain.rounding(at.y, at.delayed, self.inputs(at).map(f64::abs));
        self.law.at_threshold(x, noise, at.memory)
    }
}

/// Запаздывающие входы G, H, W.
fn past([g, h, w]: [Option<usize>; 3], delayed: &[f64]) -> Past {
    let read = |slot: Option<usize>| slot.map(|i| delayed[i]);
    Past { g: read(g), h: read(h), w: read(w) }
}

/// Знак с порогом: зона, положительная или отрицательная ветвь.
fn zone(y: f64) -> i8 {
    i8::from(y > tay4_core::ETA) - i8::from(y < -tay4_core::ETA)
}

impl Sampled for Grid11 {
    type Memory = Memory;

    fn dim(&self) -> usize {
        self.net.dim()
    }

    fn rhs(&self, at: &Node<'_, Memory>, dy: &mut [f64]) {
        let (w, past) = self.wires(at);
        self.net.rates(at.y, &w, &past, dy);
    }

    fn front(&self, node: usize) -> bool {
        self.steps.iter().flatten().any(|s| s.has_front(2 * node))
    }

    fn commit(&self, at: &Node<'_, Memory>, next: &mut Memory) -> bool {
        if !self.law.has_memory() && self.law.kind() != 10 {
            return false;
        }
        let (w, _) = self.wires(at);
        let xi = self.input_of_n(w.xi, at);
        let y = self.law.output_sampled(xi, at.memory);
        *next = self.law.remember(xi, y, at.memory);
        match self.law.kind() {
            // Люфт меняет выход в каждом узле: это не переключение.
            11 => false,
            // За порогом выход меняется и без переключения.
            2 => zone(y) != zone(at.memory.output),
            _ => y != at.memory.output,
        }
    }

    fn delays(&self) -> &[StepDelay] {
        &self.delays
    }

    fn signals(&self) -> usize {
        if self.delays.is_empty() { 0 } else { 2 }
    }

    fn record(&self, at: &Node<'_, Memory>, out: &mut [f64]) {
        if let [u, v] = out {
            let (w, _) = self.wires(at);
            (*u, *v) = (w.u(), w.h_input());
        }
    }

    fn outputs(&self) -> usize {
        self.outputs.len()
    }

    fn output(&self, at: &Node<'_, Memory>, out: &mut [f64]) {
        let (w, past) = self.wires(at);
        for (o, q) in out.iter_mut().zip(&self.outputs) {
            *o = match q {
                Quantity::Error => w.error(),
                Quantity::Drive => w.xi,
                // Скорость — по правой части той же стороны узла (М-F-018).
                Quantity::Rate => {
                    let mut ds = NO_RATES;
                    self.net.rates(at.y, &w, &past, &mut ds);
                    let side = if at.side == Stage::Left { Side::Left } else { Side::Right };
                    let slope = if self.drives[1].is_level() {
                        0.0
                    } else {
                        self.line.slope(Position::SIGNALS[1], at.t, side)
                    };
                    self.net.w.output(&ds) + slope
                }
                q => w.all[q.wire()],
            };
        }
    }
}
