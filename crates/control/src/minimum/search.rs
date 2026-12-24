//! Перебор: очередь вариантов, потоки, отмена. М-G-002, М-G-009; FR-MIN-009,
//! FR-MIN-010.

use core::fmt;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tay4_core::cancel::Cancel;
use tay4_core::grid::{Grid as Nodes, GridNumber};
use tay4_core::ode::Options;
use tay4_core::pade::PadeOrder;
use tay4_core::poly::RBig;

use crate::calc::Mode;
use crate::error::BuildError;
use crate::minimum::plan::{Limits, Refusal, Request, given_time, horizon, settling_time};
use crate::minimum::tally::{Record, Report, Tally, place, total};
use crate::minimum::variant::{Marks, Scores, Skip, Trace, Variant as Evaluated, intervals};
use crate::process::curve::Curve;
use crate::process::error::{Halt, ProcessError};
use crate::process::run::StepCheck;
use crate::process::{Grid, Process, ProcessModel, Quantity, Settings, poles};
use crate::scheme::BlockOrder;
use crate::value::Scalar;
use crate::variant::{LetterValues, Variant};

/// Ошибка, которая прерывает весь перебор. М-G-009.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum SearchError {
    /// Система не собралась; кроме MSG-011 — та пропускает только узел.
    Build(BuildError),
    /// MSG-014: запаздывание не помещается в историю.
    DelayTooLong,
    /// MSG-067: ошибка в программе, а не в данных.
    Internal,
}

impl SearchError {
    /// Номер сообщения.
    #[must_use]
    pub const fn message(&self) -> &'static str {
        match self {
            Self::Build(e) => e.message(),
            Self::DelayTooLong => "MSG-014",
            Self::Internal => "MSG-067",
        }
    }
}

impl fmt::Display for SearchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl core::error::Error for SearchError {}

/// Кто следит за перебором: получает каждый вариант сразу после счёта.
///
/// Вызов приходит из потока, который считал, в порядке завершения: он — ход
/// счёта, а не ответ. Если перебор прервёт ошибка сборки, варианты с номером
/// больше её номера в итог не войдут.
pub trait Watch: Sync {
    /// Вариант готов; `done` — сколько вариантов уже перебрано вместе с ним.
    fn variant(&self, variant: Evaluated, done: u64);
}

/// Никто не следит.
impl Watch for () {
    fn variant(&self, _: Evaluated, _: u64) {}
}

/// Насколько очередь может уйти вперёд от самого раннего незаконченного варианта:
/// столько записей хранится, пока неизвестно, не прервёт ли он перебор.
const AHEAD: u64 = 1 << 20;

/// Перебор вместе с тем, что уже посчитано.
///
/// ```no_run
/// # use tay4_control::minimum::{Request, Search};
/// # fn f(request: Request<'_>, cancel: &std::sync::atomic::AtomicBool) {
/// let mut search = Search::new(&request).unwrap();
/// let done = search.run(cancel, &());   // false — отмена
/// let report = search.report();         // посчитанное остаётся
/// search.run(cancel, &());              // остаток; итог тот же, что без отмены
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct Search {
    task: Task,
    state: State,
}

/// Неизменная часть: всё, что нужно одному варианту.
#[derive(Clone, Debug)]
struct Task {
    variant: Variant,
    /// C и D; A и B у каждого узла свои.
    letters: LetterValues,
    order: BlockOrder,
    mode: Mode,
    pade: PadeOrder,
    nodes: [Nodes; 2],
    /// Заданное tрег; `None` — по корням.
    settling: Option<f64>,
    intervals: usize,
    curves: bool,
    limits: Limits,
}

/// Что сделано.
#[derive(Clone, Debug, Default)]
struct State {
    /// Сложены варианты с номерами меньше `folded` — подряд, без пропусков.
    tally: Tally,
    folded: u64,
    /// Посчитанные раньше своей очереди.
    ahead: BTreeMap<u64, Record>,
    /// Первый номер, который ещё никому не отдан.
    next: u64,
    /// Отданные, но прерванные отменой.
    retry: BTreeSet<u64>,
    failure: Option<(u64, SearchError)>,
}

impl State {
    /// Записать вариант; ответ — сколько перебрано.
    fn add(&mut self, number: u64, record: Record) -> u64 {
        self.ahead.insert(number, record);
        while let Some(record) = self.ahead.remove(&self.folded) {
            self.tally.add(self.folded, record);
            self.folded += 1;
        }
        self.folded + self.ahead.len() as u64
    }

    /// Ошибка у варианта: остаётся та, что раньше по обходу.
    fn fail(&mut self, number: u64, error: SearchError) {
        if self.failure.as_ref().is_none_or(|f| number < f.0) {
            self.failure = Some((number, error));
        }
    }
}

/// Почему вариант не дал записи.
enum Stop {
    Cancelled,
    Failed(SearchError),
}

impl Search {
    /// Подготовка: сетка, число критериев, буквы. Счёт ведёт [`Search::run`].
    ///
    /// # Errors
    /// [`Refusal`]: нет букв A и B, у нелинейной системы не задано tрег.
    pub fn new(request: &Request<'_>) -> Result<Self, Refusal> {
        let variant = request.variant;
        let used = variant.letter_use().ab;
        if used == 0 {
            return Err(Refusal::NoLetters);
        }
        let settling = given_time(request.settling)?;
        if settling.is_none() && variant.is_nonlinear() {
            return Err(Refusal::NoSettlingTime);
        }
        // Буквы нет в схеме — одно значение, ноль. М-G-001, М-G-002.
        let nodes = [(1, request.a), (2, request.b)].map(|(bit, range)| {
            if used & bit == 0 { Nodes::single(&GridNumber::default()) } else { range.grid() }
        });
        let task = Task {
            variant: variant.clone(),
            letters: LetterValues::from(&variant.letters),
            order: request.order,
            mode: request.params.mode(),
            pade: request.params.pade(),
            nodes,
            settling,
            intervals: intervals(&request.params.step().exact()),
            curves: request.curves,
            limits: request.limits,
        };
        Ok(Self { task, state: State::default() })
    }

    /// Вариантов в сетке.
    #[must_use]
    pub fn total(&self) -> u64 {
        total(self.task.last_index())
    }

    /// Перебирать, пока сетка не кончится, не придёт отмена или ошибка. `true` —
    /// считать больше нечего.
    ///
    /// Отмена опрашивается и внутри варианта. Прерванный вариант не засчитан;
    /// повторный вызов досчитает его и остальные, и итог будет тот же до бита, что
    /// без отмены.
    pub fn run(&mut self, cancel: &dyn Cancel, watch: &dyn Watch) -> bool {
        let shared = Shared {
            task: &self.task,
            total: total(self.task.last_index()),
            failed: AtomicU64::new(self.state.failure.as_ref().map_or(u64::MAX, |f| f.0)),
            state: Mutex::new(core::mem::take(&mut self.state)),
            stopped: AtomicBool::new(false),
            cancel,
            watch,
        };
        everywhere(|| shared.work());
        self.state = shared.state.into_inner().unwrap_or_else(PoisonError::into_inner);
        self.is_finished()
    }

    /// Перебрана вся сетка или всё, что до ошибки.
    fn is_finished(&self) -> bool {
        let end = self.state.failure.as_ref().map_or(self.total(), |f| f.0);
        self.state.folded >= end
    }

    /// Итог по тому, что посчитано. М-G-008, М-G-009.
    #[must_use]
    pub fn report(&self) -> Report {
        let State { tally, folded, ahead, failure, .. } = &self.state;
        let end = failure.as_ref().map_or(u64::MAX, |f| f.0);
        let mut tally = tally.clone();
        for (number, record) in ahead.range(..end) {
            tally.add(*number, *record);
        }
        let criteria = if self.task.settling.is_none() { 3 } else { 2 };
        let complete = *folded == self.total();
        tally.report(self.task.last_index(), criteria, failure.clone(), complete)
    }
}

/// Работа одного потока — в каждом потоке пула вызвавшего.
#[cfg(feature = "parallel")]
fn everywhere(work: impl Fn() + Sync) {
    let work = &work;
    rayon::scope(|scope| {
        for _ in 0..rayon::current_num_threads() {
            scope.spawn(move |_| work());
        }
    });
}

/// Без признака `parallel` перебор идёт в вызвавшем потоке.
#[cfg(not(feature = "parallel"))]
fn everywhere(work: impl Fn() + Sync) {
    work();
}

/// Общее для потоков одного вызова.
struct Shared<'a> {
    task: &'a Task,
    total: u64,
    state: Mutex<State>,
    /// Наименьший номер варианта с ошибкой: дальше него считать незачем.
    failed: AtomicU64,
    /// Ответ «отменено» окончателен для всех потоков.
    stopped: AtomicBool,
    cancel: &'a dyn Cancel,
    watch: &'a dyn Watch,
}

/// Чем занять поток.
enum Next {
    Number(u64),
    /// Очередь ушла далеко вперёд: подождать отставшего.
    Wait,
    Nothing,
}

/// Отмена для одного варианта: общая или потому, что раньше него — ошибка.
struct Guard<'a> {
    shared: &'a Shared<'a>,
    number: u64,
}

impl Cancel for Guard<'_> {
    fn is_cancelled(&self) -> bool {
        self.shared.is_stopped() || self.number > self.shared.failed.load(Ordering::Relaxed)
    }
}

impl Shared<'_> {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Паник в ядре нет; если она случится у следящего, итог всё равно цел.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_stopped(&self) -> bool {
        let stopped = self.stopped.load(Ordering::Relaxed) || self.cancel.is_cancelled();
        if stopped {
            self.stopped.store(true, Ordering::Relaxed);
        }
        stopped
    }

    fn work(&self) {
        while !self.is_stopped() {
            let number = match self.take() {
                Next::Number(number) => number,
                Next::Wait => {
                    std::thread::yield_now();
                    continue;
                }
                Next::Nothing => return,
            };
            match self.task.evaluate(number, &Guard { shared: self, number }) {
                Ok((variant, marks)) => {
                    let record =
                        Record { letters: variant.letters, outcome: variant.outcome, marks };
                    let done = self.lock().add(number, record);
                    self.watch.variant(variant, done);
                }
                Err(Stop::Cancelled) => {
                    self.lock().retry.insert(number);
                }
                Err(Stop::Failed(error)) => {
                    self.failed.fetch_min(number, Ordering::Relaxed);
                    self.lock().fail(number, error);
                }
            }
        }
    }

    fn take(&self) -> Next {
        let mut state = self.lock();
        let end = state.failure.as_ref().map_or(self.total, |f| f.0);
        if let Some(number) = state.retry.first().copied().filter(|n| *n < end) {
            state.retry.remove(&number);
            return Next::Number(number);
        }
        if state.next >= end {
            return Next::Nothing;
        }
        if state.next >= state.folded + AHEAD {
            return Next::Wait;
        }
        state.next += 1;
        Next::Number(state.next - 1)
    }
}

impl Task {
    fn last_index(&self) -> [usize; 2] {
        [self.nodes[0].last(), self.nodes[1].last()]
    }

    /// Вариант с номером обхода `number`. Всё — с начала: ни состояния, ни
    /// генератора от соседних вариантов. М-G-006.
    fn evaluate(&self, number: u64, cancel: &impl Cancel) -> Result<(Evaluated, Marks), Stop> {
        let index = place(number, self.last_index()[0]);
        let node = |q: usize| self.nodes[q].node(index[q]).ok();
        let letters = [node(0), node(1)];
        let mut marks = Marks::default();
        let mut curve = None;
        let outcome = match letters {
            [Some(a), Some(b)] => self.scores([a, b], cancel, &mut marks, &mut curve),
            _ => Err(Refused::Skip(Skip::NodeOutOfRange)),
        };
        let outcome = match outcome {
            Ok(scores) => Ok(scores),
            Err(Refused::Skip(reason)) => Err(reason),
            Err(Refused::Stop(stop)) => return Err(stop),
        };
        let letters = letters.map(|x| x.unwrap_or(f64::NAN));
        Ok((Evaluated { number, index, letters, outcome, curve }, marks))
    }

    fn scores(
        &self,
        [a, b]: [f64; 2],
        cancel: &impl Cancel,
        marks: &mut Marks,
        curve: &mut Option<Curve>,
    ) -> Result<Scores, Refused> {
        let letters = LetterValues { a: Scalar::finite(a), b: Scalar::finite(b), ..self.letters };
        let model = ProcessModel::build(&self.variant, &letters, self.order)?;
        let compat = self.mode == Mode::Compat11;
        let delayed = model.delays().iter().any(|t| *t != RBig::ZERO);
        // Корни нужны для tрег, а в режиме 1.1 — ещё для проверки шага РК4.
        let checks = compat && model.nonlinearity().is_linear() && !delayed;
        let found = if self.settling.is_none() || checks {
            poles(&model, self.pade, self.mode, cancel)?
        } else {
            None
        };
        let settling = match self.settling {
            Some(t) => t,
            None => settling_time(found.as_deref().unwrap_or(&[])).map_err(Refused::Skip)?,
        };
        let end = horizon(settling).map_err(|_| Refused::internal())?;
        let to = RBig::try_from(end).map_err(|_| Refused::internal())?;
        let grid = Grid::new(&RBig::ZERO, &to, self.intervals)?;
        let settings = Settings {
            mode: self.mode,
            outputs: vec![Quantity::Error, Quantity::Y],
            integrals: true,
            poles: found,
            verify: false,
            options: Options {
                max_steps: self.limits.max_steps,
                max_switches: self.limits.max_switches,
                max_bytes: self.limits.max_bytes,
                ..Options::default()
            },
            ..Settings::default()
        };
        let mut process = Process::new(&model, &grid, &settings)?;
        let mut trace = Trace::new(self.curves.then_some(self.limits.max_bytes));
        process.run(cancel, &mut trace)?;
        // Интегралы заказаны, поэтому есть всегда.
        let (first, second) = process.integrals()?.ok_or_else(Refused::internal)?;
        if !(first.is_finite() && second.is_finite()) {
            return Err(Refused::Skip(Skip::Process(Halt::Overflow)));
        }
        *marks = Marks {
            step_unchecked: process.step_check() == StepCheck::NoPoles,
            short_pulse: !process.short_pulses().is_empty(),
            rounding: process.rounding_error().is_some(),
        };
        let step = compat.then(|| grid.step().to_f64().value());
        let errors = trace.errors(end, step);
        *curve = trace.curve.map(|t| Curve::new(&t, &[0]));
        Ok(Scores { values: [first, second, settling], errors })
    }
}

/// Почему у варианта нет оценок.
enum Refused {
    Skip(Skip),
    Stop(Stop),
}

impl Refused {
    fn internal() -> Self {
        Self::Stop(Stop::Failed(SearchError::Internal))
    }
}

impl From<BuildError> for Refused {
    fn from(e: BuildError) -> Self {
        match e {
            BuildError::DirectLoop(reason) => Self::Skip(Skip::DegenerateLoop(reason)),
            e => Self::Stop(Stop::Failed(SearchError::Build(e))),
        }
    }
}

impl From<ProcessError> for Refused {
    fn from(e: ProcessError) -> Self {
        if let Some(halt) = e.halt() {
            return Self::Skip(Skip::Process(halt));
        }
        match e {
            ProcessError::Cancelled => Self::Stop(Stop::Cancelled),
            ProcessError::DelayBelowStep => Self::Skip(Skip::DelayBelowStep),
            ProcessError::DelayTooLong => Self::Stop(Stop::Failed(SearchError::DelayTooLong)),
            ProcessError::Build(e) => e.into(),
            _ => Self::internal(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::minimum::plan::Range;
    use crate::testing::variant;
    use crate::{CalcParams, NumberText, Position};

    fn search() -> Search {
        let text = |t: &str| NumberText::parse(t).unwrap();
        let range = Range { from: text("1"), to: text("10"), step: text("1") };
        Search::new(&Request {
            variant: &variant(&[(Position::W, 21, &["A/(p+1)"])]),
            params: &CalcParams::default(),
            order: BlockOrder::RN,
            a: &range,
            b: &Range::default(),
            settling: &text("1"),
            curves: false,
            limits: Limits::default(),
        })
        .unwrap()
    }

    fn record(x: f64) -> Record {
        let scores = Scores { values: [x; 3], errors: [0.0; 3] };
        Record { letters: [x, 0.0], outcome: Ok(scores), marks: Marks::default() }
    }

    #[test]
    fn the_earliest_failure_wins_and_hides_later_variants() {
        // Потоки закончили в порядке 5, ошибка 7, 0, ошибка 3, 1, ошибка 4, 2
        let mut s = search();
        assert_eq!((s.total(), s.state.add(5, record(0.1))), (10, 1));
        s.state.fail(7, SearchError::Internal);
        assert_eq!(s.report().best[0].unwrap().number, 5);
        assert_eq!(s.state.add(0, record(3.0)), 2);
        s.state.fail(3, SearchError::DelayTooLong);
        s.state.add(1, record(2.0));
        s.state.fail(4, SearchError::Internal);
        assert!(!s.is_finished());
        assert_eq!(s.state.add(2, record(4.0)), 4);
        assert!(s.is_finished());
        // Лучший по значению — номер 5, но он после ошибки
        let r = s.report();
        assert_eq!((r.count, r.best[0].unwrap().number, r.last_done), (3, 1, Some([2, 0])));
        assert_eq!((r.failure, r.complete), (Some((3, SearchError::DelayTooLong)), false));
    }

    #[test]
    fn a_variant_after_the_failure_is_cancelled() {
        let mut s = search();
        s.state.fail(3, SearchError::Internal);
        let shared = Shared {
            task: &s.task,
            total: 10,
            state: Mutex::new(State::default()),
            failed: AtomicU64::new(3),
            stopped: AtomicBool::new(false),
            cancel: &(),
            watch: &(),
        };
        let cancelled = |number| Guard { shared: &shared, number }.is_cancelled();
        assert_eq!([2, 3, 4].map(cancelled), [false, false, true]);
        // Раньше ошибки остались 0, 1, 2: они досчитываются, дальше — нет
        assert!(s.run(&(), &()));
        assert_eq!((s.report().count, s.state.next), (3, 3));
    }
}
