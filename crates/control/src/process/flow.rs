//! Основной режим: схема как система для Дормана–Принса (М-F-003…М-F-010,
//! М-F-015…М-F-018).
//!
//! Дискретное состояние — [`Phase`]: применённые фронты воздействий, память N и
//! её ветвь. Внутри шага оно постоянно. Поэтому пределы слева и справа выходят
//! сами: до фронта сигнал читается по старому участку, после — по новому.

use core::array::from_fn;

use tay4_core::nonlin::{Branch, Line, Memory, Nonlinearity};
use tay4_core::ode::{
    Cause, Delay, Delays, Direction, ErrorSignal, Events, Point, Probe, Surface, System, TimeLaw,
};
use tay4_core::{ETA, Result};

use crate::process::ProcessModel;
use crate::process::drive::Drive;
use crate::process::net::{NO_RATES, Net, Past, Wires};
use crate::process::run::Quantity;
use crate::scheme::Position;
use crate::signal::{Side, Timeline};

/// Поверхности: нижний и верхний край ветви N.
const LOW: usize = 0;
const HIGH: usize = 1;
/// Разворот входа у люфта на ходу: ξ̇ = 0.
const TURN: usize = 2;

/// Функции событий: ξ и ξ̇.
const LEVEL: usize = 0;
const SPEED: usize = 1;

/// Что пишется в историю: u, y + z и их скорости. Чётные — от u, нечётные — от
/// y + z.
const FROM_U: usize = 0;
const FROM_Y: usize = 1;
const RATES: usize = 2;

/// Столько фронтов в пределах одного разрешения по времени применяются по
/// одному; остальные — сразу. Обычно их один-два: частые отсекает проверка до
/// счёта.
const MAX_MERGED: u32 = 64;

/// Зона люфта уже этой доли входа меньше его точности (rtol): внутри неё счёт не
/// отличил бы упор от упора. Так бывает у расходящегося процесса.
const THIN_ZONE: f64 = 1e-9;

/// Дискретное состояние процесса.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Phase {
    /// Опыт ещё не начат: воздействия — ноль (М-F-003).
    rest: bool,
    /// Последний применённый фронт.
    since: f64,
    /// Следующий; бесконечность — фронтов больше нет.
    next: f64,
    /// Уровни воздействий, постоянных между фронтами.
    levels: [f64; 4],
    memory: Memory,
    branch: Branch,
    /// Люфт на ходу: +1 — упор сверху, −1 — снизу, 0 — удержание.
    contact: i8,
}

impl Phase {
    /// Момент и сторона, с которой читать гладкое воздействие.
    fn moment(&self, t: f64) -> (f64, Side) {
        if t <= self.since {
            (self.since, Side::Right)
        } else if t >= self.next {
            (self.next, Side::Left)
        } else {
            (t, Side::At)
        }
    }
}

/// Производные линейной функции по состояниям, запаздываниям, воздействиям и их
/// скоростям.
#[derive(Clone, Debug)]
pub(crate) struct Gain {
    pub(crate) states: Vec<f64>,
    delayed: Vec<f64>,
    inputs: [f64; 4],
    slopes: [f64; 4],
}

/// Входы линейной функции: по ним снимаются производные.
pub(crate) struct Unit {
    pub(crate) states: Vec<f64>,
    pub(crate) delayed: Vec<f64>,
    pub(crate) inputs: [f64; 4],
    slopes: [f64; 4],
}

impl Gain {
    /// Производные `f` — разности на единичных входах: в нуле `f` равна нулю.
    pub(crate) fn of(states: usize, delayed: usize, f: impl Fn(&Unit) -> f64) -> Self {
        let zero = || Unit {
            states: vec![0.0; states],
            delayed: vec![0.0; delayed],
            inputs: [0.0; 4],
            slopes: [0.0; 4],
        };
        let at = |set: &dyn Fn(&mut Unit)| {
            let mut unit = zero();
            set(&mut unit);
            f(&unit)
        };
        Self {
            states: (0..states).map(|j| at(&|u| u.states[j] = 1.0)).collect(),
            delayed: (0..delayed).map(|j| at(&|u| u.delayed[j] = 1.0)).collect(),
            inputs: from_fn(|i| at(&|u| u.inputs[i] = 1.0)),
            slopes: from_fn(|i| at(&|u| u.slopes[i] = 1.0)),
        }
    }

    /// Погрешность функции от записи чисел в f64: до 16 округлений на сумму модулей
    /// слагаемых. Столько дают запись десятичных чисел схемы и порога, произведения и
    /// сложения. `inputs` — модули воздействий. М-F-009.
    pub(crate) fn rounding(&self, states: &[f64], delayed: &[f64], inputs: [f64; 4]) -> f64 {
        let own = |gain: &[f64], x: &[f64]| -> f64 {
            gain.iter().zip(x).map(|(c, x)| (c * x).abs()).sum()
        };
        let terms = own(&self.states, states) + own(&self.delayed, delayed);
        8.0 * f64::EPSILON * (terms + own(&self.inputs, &inputs))
    }
}

/// Куда идёт запаздывающее значение: место в списке входов истории.
#[derive(Clone, Copy, Debug, Default)]
struct Slots {
    g: Option<usize>,
    h: Option<usize>,
    w: Option<usize>,
    /// Скорости входов G и H: нужны развороту люфта.
    g_rate: Option<usize>,
    h_rate: Option<usize>,
}

/// Процесс в основном режиме.
#[derive(Clone, Debug)]
pub(crate) struct Flow {
    net: Net,
    law: Nonlinearity,
    line: Timeline,
    drives: [Drive; 4],
    /// Веса воздействий в y и предел их величины: см. [`System::sizes`].
    weights: [(f64, f64); 4],
    /// Все воздействия ступенчатые.
    stepped: bool,
    /// u постоянно, пока постоянен выход N.
    shelf: bool,
    /// У R есть прямой коэффициент: скачок на его входе — скачок на выходе.
    through_r: bool,
    delays: Vec<Delay>,
    slots: Slots,
    /// Сигналы истории, которые кто-нибудь читает; их места — номера в `Delay`.
    signals: Vec<usize>,
    /// Множители сигналов истории и обратные им: степени двойки.
    history: [f64; 2],
    unscale: [f64; 2],
    /// Множители atol состояний.
    scales: Vec<f64>,
    outputs: Vec<Quantity>,
    /// Люфт с ненулевой зоной: у него есть ветвь «на ходу».
    lash: bool,
    /// ξ, ξ̇ на ходу и e.
    xi: Gain,
    speed: Gain,
    error: Gain,
}

impl Flow {
    /// `line` — воздействия, готовые хотя бы в нуле.
    pub(crate) fn new(
        model: &ProcessModel,
        line: Timeline,
        outputs: Vec<Quantity>,
    ) -> Result<Self> {
        let net = Net::new(model)?;
        let law = *model.nonlinearity();
        let lash = law.kind() == 11 && law.params()[1] > 0.0;
        let [w, _, h, g] = model.links();
        let mut delays = Vec::new();
        let mut signals = Vec::new();
        let mut add = |tau: f64, what: usize, direct: bool| {
            // Скорости люфта берут все запаздывания прямо.
            let direct = direct || lash;
            (tau > 0.0).then(|| {
                let place = signals.iter().position(|s| *s == what);
                let signal = place.unwrap_or_else(|| {
                    signals.push(what);
                    signals.len() - 1
                });
                delays.push(Delay { signal, tau, direct });
                delays.len() - 1
            })
        };
        let through = |k: f64| k != 0.0;
        let (kg, kh) = (model.direct()[3].to_f64(), model.direct()[2].to_f64());
        let slots = Slots {
            w: add(w.delay(), FROM_U, false),
            g: add(g.delay(), FROM_U, through(kg)),
            h: add(h.delay(), FROM_Y, through(kh)),
            g_rate: if lash && through(kg) { add(g.delay(), RATES + FROM_U, true) } else { None },
            h_rate: if lash && through(kh) { add(h.delay(), RATES + FROM_Y, true) } else { None },
        };
        let drives = Position::SIGNALS.map(|p| model.signal(p).map_or(Drive::Level, Drive::new));
        let history = net.history_scales();
        // Порядок N → R: u постоянно, если R статическое, а v ступенчатое.
        let shelf = !law.is_linear()
            && !lash
            && (net.ends_with_n() || (net.has_static_r() && drives[2].is_level()));
        let weights = net.input_weights();
        let weights = from_fn(|i| (weights[i], area(model, i)));
        let none = Gain::of(0, 0, |_| 0.0);
        let mut flow = Self {
            scales: net.scales(),
            history,
            unscale: history.map(|x| 1.0 / x),
            net,
            law,
            line,
            weights,
            stepped: drives.iter().all(Drive::is_level),
            shelf,
            through_r: through(model.direct()[1].to_f64()),
            drives,
            delays,
            slots,
            signals,
            outputs,
            lash,
            xi: none.clone(),
            speed: none.clone(),
            error: none,
        };
        let (n, m) = (flow.net.dim(), flow.delays.len());
        let still = |_| 0.0;
        let wires = |u: &Unit, law: &dyn Fn(f64) -> f64| {
            flow.net.wires(&u.states, u.inputs, &flow.past(&u.delayed), law)
        };
        let xi = Gain::of(n, m, |u| wires(u, &still).xi);
        let error = Gain::of(n, m, |u| wires(u, &still).error());
        // На ходу u = k(ξ ∓ a): свободный член в производные не входит.
        let slope = law.params()[0];
        if lash {
            flow.speed = Gain::of(n, m, |u| {
                let w = wires(u, &|x| slope * x);
                flow.speeds(&u.states, &w, &u.delayed, u.slopes, slope).1.xi
            });
        }
        (flow.xi, flow.error) = (xi, error);
        Ok(flow)
    }

    /// Календарь случайных ступеней дальше: на пройденную часть не влияет.
    pub(crate) fn timeline_mut(&mut self) -> &mut Timeline {
        &mut self.line
    }

    /// Сдвинуть всё, что приходит из истории, на несколько единиц последнего разряда.
    /// Когда u кусочно-постоянно, два расчёта с разными допусками округляют одинаково и
    /// совпадают до бита, даже если верной цифры не осталось. М-F-016.
    pub(crate) fn nudge(&mut self) {
        self.unscale = self.unscale.map(|x| x * NUDGE);
    }

    /// Как y складывается из состояний W.
    pub(crate) fn output_weights(&self) -> (usize, &[f64]) {
        self.net.w.weights()
    }

    /// Есть ли у N пороги: у типов 1 и 7 и у люфта без зоны границ нет.
    pub(crate) fn has_thresholds(&self) -> bool {
        !(matches!(self.law.kind(), 1 | 7) || (self.law.kind() == 11 && !self.lash))
    }

    /// Наклон N не ограничен: ошибка вправе расти сколь угодно быстро и без событий.
    pub(crate) fn is_curved(&self) -> bool {
        self.law.is_curved()
    }

    /// Воздействие g: значения и закон.
    pub(crate) fn disturbance(&self) -> (&Timeline, &Drive) {
        (&self.line, &self.drives[1])
    }

    /// Состояние до начала опыта. М-F-003.
    pub(crate) fn initial(&self) -> Phase {
        let memory = self.law.initial_memory();
        let mut phase = Phase {
            rest: true,
            since: 0.0,
            next: 0.0,
            levels: [0.0; 4],
            branch: self.law.branch(0.0, &memory),
            memory,
            contact: 0,
        };
        if self.lash {
            phase.branch = self.hold(memory.output);
        }
        phase
    }

    /// Запаздывающие входы из прочитанной истории.
    #[inline]
    fn past(&self, delayed: &[f64]) -> Past {
        let read =
            |slot: Option<usize>, signal: usize| slot.map(|i| delayed[i] * self.unscale[signal]);
        Past {
            g: read(self.slots.g, FROM_U),
            h: read(self.slots.h, FROM_Y),
            w: read(self.slots.w, FROM_U),
        }
    }

    #[inline]
    fn inputs(&self, t: f64, phase: &Phase) -> [f64; 4] {
        if phase.rest {
            return [0.0; 4];
        }
        if self.stepped {
            return phase.levels;
        }
        let (at, side) = phase.moment(t);
        from_fn(|i| {
            if self.drives[i].is_level() {
                phase.levels[i]
            } else {
                self.line.value(Position::SIGNALS[i], at, side)
            }
        })
    }

    fn slopes(&self, t: f64, phase: &Phase) -> [f64; 4] {
        if phase.rest {
            return [0.0; 4];
        }
        let (at, side) = phase.moment(t);
        from_fn(|i| {
            if self.drives[i].is_level() {
                0.0
            } else {
                self.line.slope(Position::SIGNALS[i], at, side)
            }
        })
    }

    /// Выход N на текущей ветви.
    #[inline]
    fn through(&self, phase: &Phase, xi: f64) -> f64 {
        match &phase.branch.line {
            Some(line) => line.output(xi),
            None => self.law.output(xi, &phase.memory),
        }
    }

    /// Слагаемые самого закона: у куска таблицы y₀ и k·x₀ сокращаются у нуля
    /// выхода, у многочлена — его члены. Ошибка входа растёт в многочлене не
    /// больше чем впятеро.
    fn law_size(&self, phase: &Phase, xi: f64) -> f64 {
        match &phase.branch.line {
            Some(l) if l.slope == 0.0 => 0.0,
            Some(l) => l.value.abs() + (l.slope * l.at).abs(),
            None => {
                let p = &self.law.params()[..5];
                5.0 * p.iter().rev().fold(0.0, |sum, a| (sum + a.abs()) * xi.abs())
            }
        }
    }

    #[inline]
    fn wires(&self, p: &Point<'_, Phase>) -> (Wires, Past) {
        let past = self.past(p.delayed);
        let w = self.net.wires(p.y, self.inputs(p.t, p.mode), &past, |x| self.through(p.mode, x));
        (w, past)
    }

    /// Правая часть и скорости сигналов; `slope` — наклон ветви N.
    fn speeds(
        &self,
        s: &[f64],
        w: &Wires,
        delayed: &[f64],
        slopes: [f64; 4],
        slope: f64,
    ) -> ([f64; NO_RATES.len()], Wires) {
        let past = self.past(delayed);
        let mut ds = NO_RATES;
        self.net.rates(s, w, &past, &mut ds);
        let read =
            |slot: Option<usize>, signal: usize| slot.map(|i| delayed[i] * self.unscale[signal]);
        // Есть запаздывание — нет мгновенного входа, даже если скорость не нужна.
        let rates = Past {
            g: past.g.map(|_| read(self.slots.g_rate, FROM_U).unwrap_or(0.0)),
            h: past.h.map(|_| read(self.slots.h_rate, FROM_Y).unwrap_or(0.0)),
            w: None,
        };
        let dw = self.net.wires(&ds, slopes, &rates, |x| slope * x);
        (ds, dw)
    }

    /// Скорости сигналов в точке.
    fn speeds_at(&self, p: &Point<'_, Phase>, w: &Wires) -> Wires {
        let slope = p.mode.branch.line.map_or(0.0, |l| l.slope);
        self.speeds(p.y, w, p.delayed, self.slopes(p.t, p.mode), slope).1
    }

    /// Применить все фронты не позже `until`: уровни — правые.
    fn apply_edges(&self, until: f64, phase: &mut Phase) {
        phase.rest = false;
        let mut left = MAX_MERGED;
        while phase.next <= until {
            // Уровням нужны только последние фронты: дальше перебирать нечего.
            phase.since = if left > 0 { phase.next } else { until };
            left = left.saturating_sub(1);
            let settled = self.drives.iter().map(Drive::settled).filter(|&t| t > phase.since);
            let edge = self.line.next_edge(phase.since).unwrap_or(f64::INFINITY);
            // Нечисло — календарь кончился: ядро откажет.
            phase.next = settled.fold(edge, |a, b| if b < a { b } else { a });
        }
        for (i, level) in phase.levels.iter_mut().enumerate() {
            if self.drives[i].is_level() {
                *level = self.line.value(Position::SIGNALS[i], phase.since, Side::Right);
            }
        }
    }

    /// Нужны ли истории скорости сигналов.
    fn has_rates(&self) -> bool {
        self.slots.g_rate.is_some() || self.slots.h_rate.is_some()
    }

    /// Закон меняет выход скачком?
    fn is_stepped(&self) -> bool {
        self.law.is_relay() || self.law.kind() == 10
    }

    /// Удержание люфта с выходом `held`.
    fn hold(&self, held: f64) -> Branch {
        let [k, a, ..] = *self.law.params();
        let z = held / k;
        Branch { low: z - a, high: z + a, line: Some(Line { at: z, value: held, slope: 0.0 }) }
    }

    /// Люфт на ходу у края `contact`.
    fn drag(&self, contact: i8) -> Branch {
        let [k, a, ..] = *self.law.params();
        let line = Line { at: a * f64::from(contact), value: 0.0, slope: k };
        Branch { low: f64::NEG_INFINITY, high: f64::INFINITY, line: Some(line) }
    }

    /// Вход N, который стоит в точке `p`: неотличимый от порога — на самом пороге. М-F-009.
    fn standing(&self, xi: f64, p: &Point<'_, Phase>) -> f64 {
        let size = |i: usize| self.drives[i].size(p.t, p.mode.levels[i]);
        let noise = self.xi.rounding(p.y, p.delayed, from_fn(size));
        self.law.at_threshold(xi, noise, &p.mode.memory)
    }

    /// Память и ветвь после скачка входа: `left` — вход и выход слева и память о них.
    fn jump(
        &self,
        left: Option<((f64, f64), Memory)>,
        at: &Point<'_, Phase>,
        next: &mut Phase,
    ) -> bool {
        let memory = left.map_or(next.memory, |(_, memory)| memory);
        let left = left.map(|(left, _)| left);
        let point = Point { mode: next, ..*at };
        // ξ от выхода N не зависит: прежняя ветвь годится.
        let xi = self.wires(&point).0.xi;
        if self.lash {
            self.jump_lash(left, xi, at, next);
            return false;
        }
        // Квантователь смотрит и на вход, который пришёл к порогу сам и на нём встал:
        // реле в этом случае держит выход
        if left.is_some_and(|(x, _)| x == xi) && self.law.kind() != 10 {
            return false;
        }
        let old = self.through(next, xi);
        // Скачок меньше η — тот же вход с округлением: память остаётся
        let landed = left.is_none_or(|(x, _)| (x - xi).abs() >= ETA);
        // Вход, неотличимый от порога, стоит на пороге: решает закон, а не запись f64
        let x = self.standing(xi, &Point { mode: next, ..*at });
        let y =
            if landed { self.law.output_landed(x, &memory) } else { self.law.output(x, &memory) };
        self.settle_memory(x, y, &memory, next);
        // Край ветви — не дальше самого входа: иначе его уход обратно не заметить
        next.branch.low = next.branch.low.min(xi);
        next.branch.high = next.branch.high.max(xi);
        self.is_stepped() && y != old
    }

    /// Зафиксировать память и взять ветвь, которой принадлежит вход `xi`.
    fn settle_memory(&self, xi: f64, y: f64, memory: &Memory, next: &mut Phase) {
        if self.law.has_memory() {
            next.memory = self.law.remember(xi, y, memory);
        }
        next.branch = self.law.branch(xi, &next.memory);
    }

    fn jump_lash(
        &self,
        left: Option<(f64, f64)>,
        xi: f64,
        at: &Point<'_, Phase>,
        next: &mut Phase,
    ) {
        let [k, a, ..] = *self.law.params();
        let held = left.map_or(next.memory.output, |(_, y)| y);
        let z = held / k;
        // Вход не прыгнул — упор прежний. Стороны одного и того же значения
        // различаются на ширину скобки события, и сравнение с краем ошиблось бы.
        let same = left.is_some_and(|(x, _)| (x - xi).abs() <= 1e-12 * xi.abs().max(1.0));
        let contact = if same && next.contact != 0 {
            next.contact
        } else {
            i8::from(xi >= z + a) - i8::from(xi <= z - a)
        };
        next.contact = contact;
        next.branch = if contact == 0 { self.hold(held) } else { self.drag(contact) };
        next.memory.output = held;
        if contact != 0 {
            let output = self.through(next, xi);
            let point = Point { mode: next, ..*at };
            let (w, _) = self.wires(&point);
            let speed = self.speeds_at(&point, &w).xi;
            // На краю, но вход уходит внутрь или стоит: выход удерживается.
            if speed * f64::from(contact) <= 0.0 {
                next.contact = 0;
                next.branch = self.hold(output);
                next.memory.output = output;
            }
        }
    }

    /// Непрерывное пересечение края ветви. М-F-016.
    fn cross(&self, before: &Point<'_, Phase>, s: &Surface, next: &mut Phase) -> bool {
        if self.lash {
            if s.id == TURN {
                let (w, _) = self.wires(before);
                let held = self.through(before.mode, w.xi);
                let [_, zone, ..] = *self.law.params();
                if 2.0 * zone <= THIN_ZONE * w.xi.abs() {
                    // Зона тоньше точности входа: проходится сразу, упор — другой.
                    next.contact = -before.mode.contact;
                    next.branch = self.drag(next.contact);
                    return false;
                }
                next.contact = 0;
                next.branch = self.hold(held);
                next.memory.output = held;
            } else {
                next.contact = if s.id == HIGH { 1 } else { -1 };
                next.branch = self.drag(next.contact);
            }
            return false;
        }
        let up = s.id == HIGH;
        let (inside, outside) = if up {
            (s.level.next_down(), s.level.next_up())
        } else {
            (s.level.next_up(), s.level.next_down())
        };
        let old = self.through(before.mode, s.level);
        // Край ветви — сам вход, который стоял на пороге: запоминается порог, а не вход
        // рядом с ним. У обычного края порог — он сам
        let stood = self.standing(s.level, before);
        let inside = if stood == s.level { inside } else { stood };
        let memory = self.law.remember(inside, old, &next.memory);
        let y = self.law.output(outside, &memory);
        self.settle_memory(outside, y, &memory, next);
        self.is_stepped() && y != old
    }

    /// Порог шума линейной функции: допуски состояний и истории, округление
    /// слагаемых. М-F-015.
    fn noise_of(&self, gain: &Gain, probe: &Probe<'_, Phase>) -> f64 {
        let (mut unit, mut terms) = (0.0, 0.0);
        let mut add = |c: f64, a: f64, b: f64, scale: f64| {
            if c != 0.0 {
                // Не `f64::max`: нечисло обязано остаться нечислом.
                let size = if a.abs() > b.abs() || a.is_nan() { a.abs() } else { b.abs() };
                unit += c.abs() * (probe.atol * scale + probe.rtol * size);
                terms += c.abs() * size;
            }
        };
        for (j, &c) in gain.states.iter().enumerate() {
            add(c, probe.start.y[j], probe.end.y[j], self.scales[j]);
        }
        // Производная взята по записанному сигналу: его множитель в ней уже есть.
        for (i, &c) in gain.delayed.iter().enumerate() {
            add(c, probe.start.delayed[i], probe.end.delayed[i], 1.0);
        }
        let phase = probe.end.mode;
        for (i, drive) in self.drives.iter().enumerate() {
            let size = |t: f64| drive.size(t, phase.levels[i]);
            let slope = |t: f64| drive.slope_size(t);
            let (a, b) = (probe.start.t, probe.end.t);
            terms += gain.inputs[i].abs() * size(a).max(size(b));
            terms += gain.slopes[i].abs() * slope(a).max(slope(b));
        }
        unit + probe.rounding(terms)
    }

    /// Граница пятой производной линейной функции. М-F-015.
    fn fifth_of(&self, gain: &Gain, t0: f64, t1: f64) -> f64 {
        let one = |i: usize| {
            let part =
                |c: f64, n| if c == 0.0 { 0.0 } else { c.abs() * self.drives[i].bound(n, t0, t1) };
            part(gain.inputs[i], 5) + part(gain.slopes[i], 6)
        };
        (0..4).map(one).sum()
    }
}

/// Сдвиг запаздывающих сигналов в проверочном расчёте: 1 + 2⁻⁵⁰. Больше округления f64
/// в несколько раз и в миллион раз меньше допуска шага. М-F-016.
const NUDGE: f64 = 1.0 + 4.0 * f64::EPSILON;

/// Предел величины воздействия `i` при оценке округления: у импульса типа 9 — его
/// площадь. Короткий импульс высок, но округление высоты действует столько же,
/// сколько он сам. У остальных предела нет.
fn area(model: &ProcessModel, i: usize) -> f64 {
    let pulse = model.signal(Position::SIGNALS[i]).filter(|s| s.kind() == 9);
    pulse.map_or(f64::INFINITY, |s| s.params()[0].value().abs())
}

impl System for Flow {
    type Mode = Phase;

    fn dim(&self) -> usize {
        self.net.dim()
    }

    fn rhs(&self, at: &Point<'_, Phase>, dy: &mut [f64]) {
        let (w, past) = self.wires(at);
        self.net.rates(at.y, &w, &past, dy);
    }

    fn time_law(&self, phase: &Phase) -> TimeLaw {
        let omega = self.drives.iter().map(|d| d.omega(phase.since)).fold(0.0, f64::max);
        if omega == 0.0 { TimeLaw::Polynomial } else { TimeLaw::Harmonic(omega) }
    }

    fn next_known(&self, phase: &Phase) -> Option<f64> {
        Some(phase.next).filter(|t| *t != f64::INFINITY)
    }

    fn switch(
        &self,
        before: &Point<'_, Phase>,
        at: &Point<'_, Phase>,
        cause: &Cause,
        next: &mut Phase,
    ) -> bool {
        match cause {
            Cause::Start { until } => {
                self.apply_edges(*until, next);
                self.jump(None, at, next)
            }
            Cause::Jump { until } => {
                let (w, _) = self.wires(before);
                let left = (w.xi, self.through(before.mode, w.xi));
                // В память прежний вход уходит по тому же правилу порога, по которому на
                // нём решал закон
                let stood = self.standing(w.xi, before);
                if next.next <= *until {
                    self.apply_edges(*until, next);
                }
                let memory = self.law.remember(stood, left.1, &next.memory);
                self.jump(Some((left, memory)), at, next)
            }
            Cause::Cross(s) => self.cross(before, s, next),
        }
    }

    fn delays(&self) -> Option<&dyn Delays<Phase>> {
        (!self.delays.is_empty()).then_some(self)
    }

    fn events(&self) -> Option<&dyn Events<Phase>> {
        self.has_thresholds().then_some(self)
    }

    fn outputs(&self) -> usize {
        self.outputs.len()
    }

    fn output(&self, at: &Point<'_, Phase>, dy: &[f64], out: &mut [f64]) {
        let (w, _) = self.wires(at);
        for (o, q) in out.iter_mut().zip(&self.outputs) {
            *o = match q {
                Quantity::Error => w.error(),
                Quantity::Rate => self.net.w.output(dy) + self.slopes(at.t, at.mode)[1],
                Quantity::Drive => w.xi,
                q => w.all[q.wire()],
            };
        }
    }

    fn sizes(&self, at: &Point<'_, Phase>) -> [f64; 2] {
        let phase = at.mode;
        let [_, g, ..] = self.inputs(at.t, phase);
        let y = (self.net.w.output(at.y) + g).abs();
        let one = |i: usize| {
            let (weight, limit) = self.weights[i];
            weight * self.drives[i].size(at.t, phase.levels[i]).min(limit)
        };
        [y + (0..4).map(one).sum::<f64>(), y]
    }

    fn scale(&self, j: usize) -> f64 {
        self.scales[j]
    }
}

impl Delays<Phase> for Flow {
    fn inputs(&self) -> &[Delay] {
        &self.delays
    }

    fn signals(&self) -> usize {
        self.signals.len()
    }

    fn record(&self, at: &Point<'_, Phase>, out: &mut [f64]) {
        let (w, _) = self.wires(at);
        let rates = self.has_rates().then(|| self.speeds_at(at, &w));
        for (o, &what) in out.iter_mut().zip(&self.signals) {
            let w = if what < RATES { &w } else { rates.as_ref().unwrap_or(&w) };
            let value = if what % RATES == FROM_U { w.u() } else { w.h_input() };
            *o = value * self.history[what % RATES];
        }
    }

    fn constant(&self, signal: usize, phase: &Phase) -> bool {
        // Выход N на площадке — одно число. До u он доходит без изменений, если N
        // стоит второй, а если первой — то через статическое R при ступенчатом v.
        let flat = phase.branch.line.is_some_and(|l| l.slope == 0.0);
        flat && self.shelf && self.signals[signal] == FROM_U
    }

    fn terms(&self, at: &Point<'_, Phase>, out: &mut [f64]) {
        let (w, _) = self.wires(at);
        let phase = at.mode;
        let slope = phase.branch.line.map_or(0.0, |l| l.slope);
        let sum = |f: &dyn Fn(usize) -> f64| (0..4).map(f).sum::<f64>();
        let inputs = sum(&|i| self.drives[i].size(at.t, phase.levels[i]));
        let own = self.law_size(phase, w.xi) * self.net.after_law();
        let mut sizes = [self.net.size(at.y, &w, slope) + inputs * (1.0 + slope.abs()) + own, 0.0];
        if self.has_rates() {
            let (ds, dw) = self.speeds(at.y, &w, at.delayed, self.slopes(at.t, phase), slope);
            let slopes = sum(&|i| self.drives[i].slope_size(at.t));
            let rates = self.net.rate_size(at.y, &w, &ds, &dw, slope);
            sizes[1] = rates + slopes * (1.0 + slope.abs());
        }
        for (o, &what) in out.iter_mut().zip(&self.signals) {
            *o = sizes[what / RATES] * self.history[what % RATES];
        }
    }

    fn passes(&self, delay: usize, signal: usize) -> bool {
        // y зависит только от состояний и g, поэтому мимо R запаздывание в
        // y + z не попадает. До u оно доходит через R: без прямого коэффициента R —
        // сглаженным, и эхо прошлых переключений гаснет. У скоростей люфта ответ —
        // всегда «да».
        let direct = self.delays[delay].direct && self.through_r;
        self.lash || (direct && self.signals[signal] == FROM_U)
    }
}

impl Events<Phase> for Flow {
    fn guards(&self) -> usize {
        1 + usize::from(self.lash)
    }

    fn guard(&self, at: &Point<'_, Phase>, out: &mut [f64]) {
        let (w, _) = self.wires(at);
        out[LEVEL] = w.xi;
        if self.lash {
            out[SPEED] = self.speeds_at(at, &w).xi;
        }
    }

    fn guard_fifth(&self, guard: usize, t0: f64, t1: f64, _: &Phase) -> f64 {
        self.fifth_of(if guard == LEVEL { &self.xi } else { &self.speed }, t0, t1)
    }

    fn noise(&self, guard: usize, probe: &Probe<'_, Phase>) -> f64 {
        self.noise_of(if guard == LEVEL { &self.xi } else { &self.speed }, probe)
    }

    fn surfaces(&self, phase: &Phase, out: &mut Vec<Surface>) {
        let mut add = |id, guard, level: f64, direction| {
            if level.is_finite() {
                out.push(Surface { id, guard, level, direction });
            }
        };
        match phase.contact {
            0 => {
                add(LOW, LEVEL, phase.branch.low, Direction::Down);
                add(HIGH, LEVEL, phase.branch.high, Direction::Up);
            }
            c => add(TURN, SPEED, 0.0, if c > 0 { Direction::Down } else { Direction::Up }),
        }
    }
}

impl ErrorSignal for Flow {
    fn error(&self, at: &Point<'_, Phase>) -> f64 {
        // Сигналы дальше y не нужны.
        let [f, g, ..] = self.inputs(at.t, at.mode);
        f - (self.net.w.output(at.y) + g)
    }

    fn error_noise(&self, probe: &Probe<'_, Phase>) -> f64 {
        self.noise_of(&self.error, probe)
    }

    fn error_fifth(&self, t0: f64, t1: f64, _: &Phase) -> f64 {
        self.fifth_of(&self.error, t0, t1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheme::Position::{G, H, InF, InG, InV, N, R, W};
    use crate::testing::{Cell, process};

    fn flow(cells: &[Cell<'_>]) -> Flow {
        let m = process(cells).unwrap();
        let line = m.signals().timeline(10.0).unwrap();
        Flow::new(&m, line, vec![Quantity::Y]).unwrap()
    }

    /// Состояние сразу после начала опыта.
    fn started(f: &Flow) -> Phase {
        let mut phase = f.initial();
        f.apply_edges(0.0, &mut phase);
        phase
    }

    fn close(got: f64, want: f64) {
        assert!((got / want - 1.0).abs() < 1e-9, "{got:e} ≠ {want:e}");
    }

    #[test]
    fn m_f_008_a_tiny_jump_is_the_same_input() {
        // Полоса вокруг нуля. Вход встал в ноль скачком — реле гаснет; сдвиг меньше
        // η — округление, память цела
        let f = flow(&[
            (W, 3, &["1", "1"]),
            (H, 1, &["0"]),
            (N, 5, &["1", "5e-5", "6e-5"]),
            (InF, 1, &["0"]),
        ]);
        let mut phase = started(&f);
        phase.memory.output = 1.0;
        let at = |from: f64| {
            let mut next = phase.clone();
            let point = Point { t: 0.0, y: &[0.0], delayed: &[], mode: &phase };
            let memory = f.law.remember(from, 1.0, &next.memory);
            f.jump(Some(((from, 1.0), memory)), &point, &mut next);
            next.memory.output
        };
        assert_eq!((at(5e-11), at(1e-3)), (1.0, 0.0));
    }

    #[test]
    fn m_f_010_terms_of_the_law() {
        // Кусок таблицы у нуля выхода: −1 и k·4,25·10⁵ сокращаются; у многочлена
        // сокращаются члены. Без них допуск записи меньше округления
        let size = |n: Cell<'_>, xi: f64| {
            let f = flow(&[(W, 3, &["1", "1"]), n]);
            f.law_size(&started(&f), xi)
        };
        let table = size((N, 12, &["-425240", "-1", "42524", "0.1"]), 0.0);
        assert!((table - 1.0 - 1.1 * 425_240.0 / 467_764.0).abs() < 1e-12, "{table}");
        assert_eq!(size((N, 7, &["1", "-1"]), 1.0), 10.0);
        assert_eq!(size((N, 3, &["1", "0.1"]), 7.0), 0.0);
    }

    #[test]
    fn m_f_017_noise_of_the_error() {
        // W = 1000/p: ε_e = 1000(atol/1000 + rtol·10⁻³) и округление f и y
        let f = flow(&[(W, 21, &["1000/p"]), (InF, 1, &["1"])]);
        let phase = started(&f);
        let at = |t, y| Point { t, y, delayed: &[], mode: &phase };
        let (start, end) = (at(0.0, &[0.0]), at(0.01, &[1e-3]));
        let probe = Probe { start, end, rtol: 1e-9, atol: 1e-12 };
        close(f.error_noise(&probe), 1.001e-9 + 4.0 * tay4_core::U * 2.0);
        assert_eq!(f.error(&end), 0.0);
        assert_eq!(f.error_fifth(0.0, 1.0, &phase), 0.0);
    }

    #[test]
    fn m_f_015_noise_and_fifth_derivative_of_the_input_of_n() {
        // ξ = 2(f − 3V) + v, V = y(t − 1): f = 5sin(2t), v = 7(t − 0)
        let f = flow(&[
            (W, 3, &["1", "1"]),
            (R, 1, &["2"]),
            (H, 20, &["3", "1"]),
            (N, 3, &["1", "0.1"]),
            (InF, 3, &["5", "2"]),
            (InV, 7, &["7", "0"]),
        ]);
        let phase = started(&f);
        assert_eq!(f.time_law(&phase), TimeLaw::Harmonic(2.0));
        assert_eq!((f.delays.len(), f.slots.h, f.delays[0].direct), (1, Some(0), true));
        // Усиление от y + z до y — 3·2: ближайшая снизу степень двойки
        assert_eq!(f.history[FROM_Y], 4.0);
        let at = |t, d| Point { t, y: &[0.0], delayed: d, mode: &phase };
        let (start, end) = (at(1.0, &[-40.0]), at(2.0, &[8.0]));
        let probe = Probe { start, end, rtol: 1e-9, atol: 1e-12 };
        // Слагаемые: 6·|V| = 60, 2·5(1 + 2t) = 50, 7t = 14
        let rounding = 4.0 * tay4_core::U * (60.0 + 50.0 + 14.0);
        close(f.noise(LEVEL, &probe), 6.0 * (0.25e-12 + 1e-8) + rounding);
        // d⁵ξ/dt⁵ ≤ 2·5·2⁵
        assert_eq!(f.guard_fifth(LEVEL, 0.0, 1.0, &phase), 320.0);
        // Нечисло на входе — нечисло в пороге: ядро откажет
        let bad = Probe { start: at(1.0, &[f64::NAN]), ..probe };
        assert!(f.noise(LEVEL, &bad).is_nan());
        let bad = Probe { end: at(1.0, &[f64::NAN]), ..probe };
        assert!(f.noise(LEVEL, &bad).is_nan());
    }

    #[test]
    fn delayed_inputs_and_their_flags() {
        let lash: Cell<'_> = (N, 11, &["2", "0.1", "0"]);
        let links: [Cell<'_>; 3] = [
            (W, 5, &["1", "0.3", "1", "0"]),
            (G, 21, &["0.5exp(-0.2p)/(p+1)"]),
            (H, 20, &["1", "0.1"]),
        ];
        // G без прямого члена: значение в сигналы напрямую не входит
        let f = flow(&links);
        let flags = |f: &Flow| f.delays.iter().map(|d| (d.signal, d.direct)).collect::<Vec<_>>();
        assert_eq!(flags(&f), [(0, false), (0, false), (1, true)]);
        assert_eq!((&f.signals[..], f.guards()), (&[FROM_U, FROM_Y][..], 1));
        assert_eq!([0, 1, 2].map(|i| f.passes(i, FROM_U)), [false, false, true]);
        assert!(!f.passes(2, FROM_Y) && f.events().is_none());
        // R без прямого коэффициента сглаживает и прямые запаздывания
        let g: Cell<'_> = (G, 20, &["0.5", "0.2"]);
        let through = |r: &str| {
            let f = flow(&[links[0], g, links[2], (R, 21, &[r])]);
            assert_eq!(flags(&f), [(0, false), (0, true), (1, true)]);
            [0, 1, 2].map(|i| f.passes(i, FROM_U))
        };
        assert_eq!(through("1/(0.1p+1)"), [false; 3]);
        assert_eq!(through("(0.2p+1)/(0.1p+1)"), [false, true, true]);
        // Люфту нужны скорости входов с прямым проходом
        let f = flow(&[links[0], links[1], links[2], lash]);
        assert_eq!(flags(&f), [(0, true), (0, true), (1, true), (2, true)]);
        assert_eq!(f.signals, [FROM_U, FROM_Y, RATES + FROM_Y]);
        assert_eq!((f.guards(), f.passes(0, 1)), (2, true));
        // Непрочитанный сигнал не пишется
        assert_eq!(flow(&[(W, 3, &["1", "1"]), links[2]]).signals, [FROM_Y]);
        // Люфт без зоны — просто усиление
        let f = flow(&[links[0], (N, 11, &["2", "0", "0"])]);
        assert!(f.events().is_none());
        assert_eq!(f.through(&f.initial(), 3.0), 6.0);
    }

    #[test]
    fn terms_cover_the_recorded_signals() {
        let f = flow(&[
            (W, 21, &["(p+1000)/(p^2+3p+5)"]),
            (R, 1, &["3"]),
            (H, 20, &["1", "0.1"]),
            (G, 20, &["0.1", "0.2"]),
            (N, 11, &["2", "0.1", "0"]),
            (InF, 1, &["10", "1"]),
            (InG, 3, &["4", "2", "0"]),
        ]);
        let mut phase = started(&f);
        phase.contact = 1;
        phase.branch = f.drag(1);
        let p = Point { t: 1.0, y: &[1.0, -1000.0], delayed: &[5.0, 6.0, 7.0, 8.0], mode: &phase };
        assert_eq!(f.signals, [0, 1, 2, 3]);
        let (mut out, mut terms) = ([0.0; 4], [0.0; 4]);
        f.record(&p, &mut out);
        f.terms(&p, &mut terms);
        for (o, t) in out.iter().zip(terms) {
            assert!(t >= o.abs(), "{out:?} {terms:?}");
        }
        // y: слагаемые 1000 и −1000 сокращаются, их сумма модулей — нет
        assert!(terms[1] >= 2000.0 * f.history[FROM_Y]);
        // ẏ: 1·ṡ₂, ṡ₂ = u − 5 + 3000, и 1000·s₂
        assert!(terms[3] >= 1_003_000.0 * f.history[FROM_Y]);
    }
}
