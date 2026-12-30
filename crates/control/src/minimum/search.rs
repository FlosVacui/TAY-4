//! Перебор: очередь вариантов, потоки, отмена. М-G-002, М-G-009; FR-MIN-009,
//! FR-MIN-010.

use core::fmt;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tay4_core::cancel::Cancel;
use tay4_core::grid::{Grid as Nodes, GridNumber};
use tay4_core::ode::Options;
use tay4_core::pade::PadeOrder;
use tay4_core::poly::RBig;

use crate::calc::Mode;
use crate::error::BuildError;
use crate::minimum::plan::{
    Limits, MAX_CURVE_POINTS, ONE_CURVE_BYTES, Refusal, Request, given_time, horizon, settling_time,
};
use crate::minimum::tally::{Curves, Record, Report, Slowest, Tally, place, total};
use crate::minimum::variant::{Marks, Scores, Skip, Trace, Variant as Evaluated, intervals};
use crate::process::curve::Curve;
use crate::process::error::{Halt, ProcessError};
use crate::process::run::StepCheck;
use crate::process::twin::Sensitivity;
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
/// Вызовы приходят из потоков, которые считают, в порядке событий: это ход счёта,
/// а не ответ. Если перебор прервёт ошибка сборки, варианты с номером больше её
/// номера в итог не войдут.
pub trait Watch: Sync {
    /// Первый проход основного режима: у скольких вариантов уже найдено T. Кривых и
    /// оценок ещё нет. М-G-005.
    fn prepared(&self, done: u64) {
        let _ = done;
    }

    /// Поток взялся за вариант. Конец — [`Watch::variant`] или отмена. По этому
    /// вызову окно показывает «вариант №…, считается N с»: вариант, который застрял в
    /// начале отрезка, о доле пути не сообщает. Номер, который уже был, — пересчёт
    /// ради кривой лучшего варианта.
    fn started(&self, number: u64) {
        let _ = number;
    }

    /// Доля отрезка [0; T], пройденная внутри варианта: растёт до 1, приходит не чаще
    /// ста раз, первый — когда пройден один процент.
    fn progress(&self, number: u64, share: f64) {
        let _ = (number, share);
    }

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

/// Очередь вариантов одного прохода: каждый номер отдаётся и складывается один раз.
#[derive(Clone, Debug)]
struct Queue<R> {
    /// Сложены варианты с номерами меньше `folded` — подряд, без пропусков.
    folded: u64,
    /// Посчитанные раньше своей очереди.
    ahead: BTreeMap<u64, R>,
    /// Первый номер, который ещё никому не отдан.
    next: u64,
    /// Отданные, но прерванные отменой.
    retry: BTreeSet<u64>,
}

impl<R> Default for Queue<R> {
    fn default() -> Self {
        Self { folded: 0, ahead: BTreeMap::new(), next: 0, retry: BTreeSet::new() }
    }
}

impl<R> Queue<R> {
    /// Следующий номер меньше `end`.
    fn take(&mut self, end: u64) -> Next {
        if let Some(number) = self.retry.first().copied().filter(|n| *n < end) {
            self.retry.remove(&number);
            return Next::Number(number);
        }
        if self.next >= end {
            return Next::Nothing;
        }
        if self.next >= self.folded + AHEAD {
            return Next::Wait;
        }
        self.next += 1;
        Next::Number(self.next - 1)
    }

    /// Записать ответ; `fold` получает их по порядку номеров. Ответ — сколько готово.
    fn add(&mut self, number: u64, record: R, mut fold: impl FnMut(u64, R)) -> u64 {
        self.ahead.insert(number, record);
        while let Some(record) = self.ahead.remove(&self.folded) {
            fold(self.folded, record);
            self.folded += 1;
        }
        self.folded + self.ahead.len() as u64
    }
}

/// Кривая варианта, который пока лучший по одному критерию.
#[derive(Clone, Debug)]
struct Kept {
    number: u64,
    value: f64,
    /// `None` — скачки не поместились в память.
    curve: Option<Arc<Curve>>,
}

/// Что сделано.
#[derive(Clone, Debug, Default)]
struct State {
    /// Первый проход: T каждого варианта, у пропущенных — ноль.
    horizons: Queue<f64>,
    /// Наибольшее из сложенных T и номер первого варианта с ним.
    longest: Option<(f64, u64)>,
    /// Второй проход.
    variants: Queue<Record>,
    tally: Tally,
    /// Кривые лучших среди всех посчитанных, в том числе после ошибки.
    kept: [Option<Kept>; 3],
    /// Лучшие, проверенные вторым расчётом, и что он сказал. М-F-016.
    checked: BTreeMap<u64, Option<Sensitivity>>,
    /// Ошибка с наименьшим номером из любого прохода.
    failure: Option<(u64, SearchError)>,
}

impl State {
    /// Записать вариант; ответ — сколько перебрано.
    fn add(&mut self, number: u64, record: Record) -> u64 {
        self.variants.add(number, record, |m, r| self.tally.add(m, r))
    }

    fn add_horizon(&mut self, number: u64, t: f64) -> u64 {
        self.horizons.add(number, t, |m, t| {
            // Ноль — вариант пропущен
            if t > self.longest.map_or(0.0, |l| l.0) {
                self.longest = Some((t, m));
            }
        })
    }

    /// Запомнить кривую, если вариант лучше прежних. Порядок вызовов не важен.
    fn keep(&mut self, number: u64, values: &[f64], curve: Option<&Curve>) {
        let better = |kept: &Option<Kept>, value: f64| {
            kept.as_ref().is_none_or(|k| (value, number) < (k.value, k.number))
        };
        if self.kept.iter().zip(values).any(|(kept, x)| better(kept, *x)) {
            let curve = curve.cloned().map(Arc::new);
            for (kept, &value) in self.kept.iter_mut().zip(values) {
                if better(kept, value) {
                    *kept = Some(Kept { number, value, curve: curve.clone() });
                }
            }
        }
    }

    /// Ошибка у варианта: остаётся та, что раньше по обходу.
    fn fail(&mut self, number: u64, error: SearchError) {
        if self.failure.as_ref().is_none_or(|f| number < f.0) {
            self.failure = Some((number, error));
        }
    }

    /// Дальше этого номера считать незачем.
    fn end(&self, total: u64) -> u64 {
        self.failure.as_ref().map_or(total, |f| f.0)
    }
}

/// Проход перебора.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pass {
    /// Только T по корням.
    Horizons,
    /// Варианты: общий T или, если его нет, свой у каждого.
    Variants(Option<f64>),
}

/// Почему кривой варианта нет.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurveError {
    /// Прервано.
    Cancelled,
    /// Такого варианта в переборе нет, он после ошибки или ещё неизвестен общий
    /// отрезок: первый проход не закончен.
    NotReady,
}

/// Как считать вариант.
#[derive(Clone, Copy)]
struct Wish {
    /// Общий отрезок; `None` — свой.
    common: Option<f64>,
    /// Предел памяти скачков кривой; `None` — кривая не нужна.
    draw: Option<usize>,
    /// Проверить вторым расчётом.
    verify: bool,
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
    ///
    /// Последними проверяются вторым расчётом лучшие варианты: проверять каждый —
    /// в два с половиной раза дольше, а верить надо именно этим.
    pub fn run(&mut self, cancel: &dyn Cancel, watch: &dyn Watch) -> bool {
        if self.task.shares_horizon() {
            self.pass(Pass::Horizons, cancel, watch);
        }
        let Some(pass) = self.variants() else { return false };
        self.pass(pass, cancel, watch);
        self.is_finished() && self.draw_best(cancel, watch) && self.check_best(cancel, watch)
    }

    /// Второй проход; `None` — общий отрезок ещё не известен.
    fn variants(&self) -> Option<Pass> {
        if !self.task.shares_horizon() {
            return Some(Pass::Variants(None));
        }
        let known = self.state.horizons.folded >= self.state.end(self.total());
        // Пропущены все — отрезок никому не нужен
        known.then(|| Pass::Variants(Some(self.state.longest.map_or(0.0, |l| l.0))))
    }

    /// Кривая и оценки варианта с номером обхода `number` — те же биты, что в
    /// переборе, на том же отрезке. Годится для любого варианта: и пропущенного при
    /// прореживании, и со слишком длинной кривой. Счёт занимает столько же, сколько
    /// этот вариант в переборе. М-G-010.
    ///
    /// Второй в паре — до какого момента кривая гарантирована: как и лучшие варианты,
    /// вариант с законом N проверяется вторым расчётом, если ещё не проверен. М-F-016.
    ///
    /// # Errors
    /// [`CurveError`].
    pub fn curve(
        &self,
        number: u64,
        cancel: &dyn Cancel,
    ) -> Result<(Evaluated, Option<Sensitivity>), CurveError> {
        let known = self.state.checked.get(&number);
        let (variant, marks) = self.recount(number, known.is_none(), cancel, &|_| {})?;
        Ok((variant, known.copied().unwrap_or(marks.sensitivity)))
    }

    fn recount(
        &self,
        number: u64,
        verify: bool,
        cancel: &dyn Cancel,
        tell: &dyn Fn(f64),
    ) -> Result<(Evaluated, Marks), CurveError> {
        let common = match self.variants() {
            Some(Pass::Variants(common)) if number < self.state.end(self.total()) => common,
            _ => return Err(CurveError::NotReady),
        };
        let wish = Wish { common, draw: Some(ONE_CURVE_BYTES), verify };
        match self.task.evaluate(number, wish, &Asked(cancel), tell) {
            Ok(found) => Ok(found),
            Err(Stop::Cancelled) => Err(CurveError::Cancelled),
            Err(Stop::Failed(_)) => Err(CurveError::NotReady),
        }
    }

    /// Кривые лучших вариантов по I₁, I₂ и tрег, если кривые заказаны: какой бы ни
    /// была сетка и [`Limits::max_curves`]. Есть и у прерванного перебора — по тому,
    /// что посчитано. М-G-010, FR-MIN-008.
    #[must_use]
    pub fn best_curves(&self) -> [Option<&Curve>; 3] {
        let best = self.report().best;
        [0, 1, 2].map(|k: usize| {
            let kept = self.state.kept[k].as_ref()?;
            let same = best[k].is_some_and(|b| b.number == kept.number);
            kept.curve.as_deref().filter(|_| same)
        })
    }

    /// Досчитать кривые лучших, которых нет: лучший сменился из-за ошибки или скачки
    /// не поместились в предел одного варианта. `false` — отмена.
    fn draw_best(&mut self, cancel: &dyn Cancel, watch: &dyn Watch) -> bool {
        if !self.task.curves {
            return true;
        }
        for (k, best) in self.report().best.iter().enumerate() {
            let Some(best) = best else { continue };
            let ready = |x: &Kept| x.number == best.number && x.curve.is_some();
            if self.state.kept[k].as_ref().is_some_and(ready) {
                continue;
            }
            let shared = self.state.kept.iter().flatten().find(|x| ready(x));
            let curve = match shared.map(|x| x.curve.clone()) {
                Some(curve) => curve,
                None => {
                    watch.started(best.number);
                    let tell = |share| watch.progress(best.number, share);
                    match self.recount(best.number, false, cancel, &tell) {
                        Ok((variant, _)) => variant.curve.map(Arc::new),
                        Err(CurveError::Cancelled) => return false,
                        Err(CurveError::NotReady) => None,
                    }
                }
            };
            let value = best.scores.values[k];
            self.state.kept[k] = Some(Kept { number: best.number, value, curve });
        }
        true
    }

    /// Проверить лучших вторым расчётом. `false` — отмена. Линейной системе он не нужен,
    /// а режим 1.1 о точности не судит.
    fn check_best(&mut self, cancel: &dyn Cancel, watch: &dyn Watch) -> bool {
        if self.task.mode == Mode::Compat11 || !self.task.variant.is_nonlinear() {
            return true;
        }
        for best in self.report().best.iter().flatten() {
            if self.state.checked.contains_key(&best.number) {
                continue;
            }
            watch.started(best.number);
            let tell = |share| watch.progress(best.number, share);
            let found = match self.recount(best.number, true, cancel, &tell) {
                Ok((_, marks)) => marks.sensitivity,
                Err(CurveError::Cancelled) => return false,
                Err(CurveError::NotReady) => continue,
            };
            self.state.checked.insert(best.number, found);
        }
        true
    }

    fn pass(&mut self, pass: Pass, cancel: &dyn Cancel, watch: &dyn Watch) {
        let shared = Shared {
            task: &self.task,
            pass,
            total: total(self.task.last_index()),
            failed: AtomicU64::new(self.state.end(u64::MAX)),
            state: Mutex::new(core::mem::take(&mut self.state)),
            stopped: AtomicBool::new(false),
            cancel,
            watch,
        };
        everywhere(|| shared.work());
        self.state = shared.state.into_inner().unwrap_or_else(PoisonError::into_inner);
    }

    /// Перебрана вся сетка или всё, что до ошибки.
    fn is_finished(&self) -> bool {
        self.state.variants.folded >= self.state.end(self.total())
    }

    /// Итог по тому, что посчитано. М-G-008, М-G-009.
    #[must_use]
    pub fn report(&self) -> Report {
        let State { tally, variants, failure, .. } = &self.state;
        let mut tally = tally.clone();
        for (number, record) in variants.ahead.range(..self.state.end(u64::MAX)) {
            tally.add(*number, *record);
        }
        let criteria = self.task.criteria();
        let complete = variants.folded == self.total();
        let curves = self.task.every().map(|every| Curves { given: tally.curves, every });
        let mut report = tally.report(self.task.last_index(), criteria, failure.clone(), complete);
        report.curves = curves;
        for best in report.best.iter_mut().flatten() {
            best.sensitivity = self.state.checked.get(&best.number).copied().flatten();
        }
        // Пока первый проход не закончен, отрезок не известен
        let longest = self.state.longest.filter(|_| self.variants().is_some());
        report.slowest = longest.map(|(horizon, number)| {
            let (index, letters) = self.task.node(number);
            // У непропущенного варианта оба узла есть
            Slowest { number, index, letters: letters.map(|x| x.unwrap_or(f64::NAN)), horizon }
        });
        report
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
    pass: Pass,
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

/// Отмена того, кто просит одну кривую.
struct Asked<'a>(&'a dyn Cancel);

impl Cancel for Asked<'_> {
    fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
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
            let guard = Guard { shared: self, number };
            let end = match self.pass {
                Pass::Horizons => self.task.horizon(number, &guard).map(|t| {
                    let done = self.lock().add_horizon(number, t);
                    self.watch.prepared(done);
                }),
                Pass::Variants(common) => {
                    self.watch.started(number);
                    let tell = |share| self.watch.progress(number, share);
                    let draw = self.task.curves.then_some(self.task.limits.max_bytes);
                    let wish = Wish { common, draw, verify: false };
                    self.task.evaluate(number, wish, &guard, &tell).map(|(mut v, marks)| {
                        let done = self.finish(&mut v, marks);
                        self.watch.variant(v, done);
                    })
                }
            };
            match end {
                Ok(()) => {}
                Err(Stop::Cancelled) => {
                    let state = &mut *self.lock();
                    match self.pass {
                        Pass::Horizons => state.horizons.retry.insert(number),
                        Pass::Variants(_) => state.variants.retry.insert(number),
                    };
                }
                Err(Stop::Failed(error)) => {
                    self.failed.fetch_min(number, Ordering::Relaxed);
                    self.lock().fail(number, error);
                }
            }
        }
    }

    /// Записать вариант и решить, отдавать ли его кривую; ответ — сколько перебрано.
    fn finish(&self, variant: &mut Evaluated, marks: Marks) -> u64 {
        let &mut Evaluated { number, letters, outcome, ref mut curve, .. } = variant;
        let state = &mut *self.lock();
        if let (true, Ok(scores)) = (self.task.curves, outcome) {
            state.keep(number, &scores.values[..self.task.criteria()], curve.as_ref());
        }
        let fits = |c: &Curve| self.task.draws(number) && c.t.len() <= MAX_CURVE_POINTS;
        *curve = curve.take().filter(fits);
        state.add(number, Record { letters, outcome, marks, drawn: curve.is_some() })
    }

    fn take(&self) -> Next {
        let state = &mut *self.lock();
        let end = state.end(self.total);
        match self.pass {
            Pass::Horizons => state.horizons.take(end),
            Pass::Variants(_) => state.variants.take(end),
        }
    }
}

impl Task {
    fn last_index(&self) -> [usize; 2] {
        [self.nodes[0].last(), self.nodes[1].last()]
    }

    /// Нужен ли один отрезок на все варианты: в основном режиме, когда tрег у каждого
    /// своё. М-G-005.
    fn shares_horizon(&self) -> bool {
        self.settling.is_none() && self.mode == Mode::Main
    }

    /// Критериев: 3, если tрег не задано. М-G-003.
    fn criteria(&self) -> usize {
        if self.settling.is_none() { 3 } else { 2 }
    }

    /// k: кривую по ходу перебора отдаёт каждый k-й вариант, чтобы их было не больше
    /// предела. Выбор — по номеру: от потоков он не зависит. Ноль — ни один, `None` —
    /// кривые не заказаны.
    fn every(&self) -> Option<u64> {
        let most = u64::from(self.limits.max_curves);
        let every = if most == 0 { 0 } else { total(self.last_index()).div_ceil(most) };
        self.curves.then_some(every)
    }

    fn draws(&self, number: u64) -> bool {
        self.every().is_some_and(|k| k > 0 && number.is_multiple_of(k))
    }

    /// Номера узлов и значения букв; узла вне f64 — `None`.
    fn node(&self, number: u64) -> ([usize; 2], [Option<f64>; 2]) {
        let index = place(number, self.last_index()[0]);
        (index, [0, 1].map(|q: usize| self.nodes[q].node(index[q]).ok()))
    }

    fn model(&self, letters: [Option<f64>; 2]) -> Result<ProcessModel, Refused> {
        let [Some(a), Some(b)] = letters else {
            return Err(Refused::Skip(Skip::NodeOutOfRange));
        };
        let letters = LetterValues { a: Scalar::finite(a), b: Scalar::finite(b), ..self.letters };
        Ok(ProcessModel::build(&self.variant, &letters, self.order)?)
    }

    /// T варианта по корням; у пропущенного — ноль. М-G-005.
    fn horizon(&self, number: u64, cancel: &impl Cancel) -> Result<f64, Stop> {
        let find = || {
            let model = self.model(self.node(number).1)?;
            let found = poles(&model, self.pade, self.mode, cancel)?;
            let settling = settling_time(found.as_deref().unwrap_or(&[]))?;
            horizon(settling).map_err(|_| Refused::internal())
        };
        match find() {
            Ok(t) => Ok(t),
            Err(Refused::Skip(_)) => Ok(0.0),
            Err(Refused::Stop(stop)) => Err(stop),
        }
    }

    /// Вариант с номером обхода `number`. Всё — с начала: ни состояния, ни
    /// генератора от соседних вариантов. М-G-006.
    fn evaluate(
        &self,
        number: u64,
        wish: Wish,
        cancel: &impl Cancel,
        tell: &dyn Fn(f64),
    ) -> Result<(Evaluated, Marks), Stop> {
        let (index, letters) = self.node(number);
        let (outcome, marks, curve) = match self.scores(letters, wish, cancel, tell) {
            Ok((scores, marks, curve)) => (Ok(scores), marks, curve),
            Err(Refused::Skip(reason)) => (Err(reason), Marks::default(), None),
            Err(Refused::Stop(stop)) => return Err(stop),
        };
        let letters = letters.map(|x| x.unwrap_or(f64::NAN));
        Ok((Evaluated { number, index, letters, outcome, curve }, marks))
    }

    fn scores(
        &self,
        letters: [Option<f64>; 2],
        wish: Wish,
        cancel: &impl Cancel,
        tell: &dyn Fn(f64),
    ) -> Result<(Scores, Marks, Option<Curve>), Refused> {
        let model = self.model(letters)?;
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
            None => settling_time(found.as_deref().unwrap_or(&[]))?,
        };
        let end =
            wish.common.map_or_else(|| horizon(settling), Ok).map_err(|_| Refused::internal())?;
        let to = RBig::try_from(end).map_err(|_| Refused::internal())?;
        let grid = Grid::new(&RBig::ZERO, &to, self.intervals)?;
        let settings = Settings {
            mode: self.mode,
            outputs: vec![Quantity::Error, Quantity::Y],
            integrals: true,
            poles: found,
            verify: wish.verify,
            options: Options {
                max_steps: self.limits.max_steps,
                max_switches: self.limits.max_switches,
                max_bytes: self.limits.max_bytes,
                ..Options::default()
            },
            ..Settings::default()
        };
        let mut process = Process::new(&model, &grid, &settings)?;
        let mut trace = Trace::new(wish.draw, end, tell);
        process.run(cancel, &mut trace)?;
        // Интегралы заказаны, поэтому есть всегда.
        let (first, second) = process.integrals()?.ok_or_else(Refused::internal)?;
        // Запасная проверка: переполнение отказывает уже в процессе. Нечисловая оценка
        // испортила бы выбор лучшего.
        if !(first.is_finite() && second.is_finite()) {
            return Err(Refused::Skip(Skip::Process(Halt::Overflow)));
        }
        let marks = Marks {
            step_unchecked: process.step_check() == StepCheck::NoPoles,
            short_pulse: !process.short_pulses().is_empty(),
            rounding: process.rounding_error().is_some(),
            sensitivity: process.sensitivity(),
        };
        let step = compat.then(|| grid.step().to_f64().value());
        let errors = trace.errors(step);
        let scores = Scores { values: [first, second, settling], errors, horizon: end };
        Ok((scores, marks, trace.curve()))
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

impl From<Skip> for Refused {
    fn from(reason: Skip) -> Self {
        Self::Skip(reason)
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
        let scores = Scores { values: [x; 3], errors: [0.0; 3], horizon: 1.0 };
        Record { letters: [x, 0.0], outcome: Ok(scores), marks: Marks::default(), drawn: false }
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
            pass: Pass::Variants(None),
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
        assert_eq!((s.report().count, s.state.variants.next), (3, 3));
    }
    #[test]
    fn a_cancelled_variant_after_the_failure_is_dropped() {
        // Вариант 5 отменён, потом ошибка у варианта 1: пятый не возвращается
        let retry = BTreeSet::from([0, 5]);
        let mut queue = Queue::<f64> { next: 6, retry, ..Queue::default() };
        assert!(matches!(queue.take(1), Next::Number(0)));
        assert!(matches!(queue.take(1), Next::Nothing));
        assert!(matches!(queue.take(10), Next::Number(5)));
        // Очередь далеко ушла вперёд от незаконченного нуля
        queue.next = AHEAD;
        assert!(matches!(queue.take(u64::MAX), Next::Wait));
        queue.add(0, 1.0, |_, _| {});
        assert!(matches!(queue.take(u64::MAX), Next::Number(AHEAD)));
        // То же целиком: перебор кончается, а не ходит по кругу
        let mut s = search();
        s.state.variants.next = 6;
        s.state.variants.retry = BTreeSet::from([0, 1, 2, 3, 4, 5]);
        s.state.fail(2, SearchError::Internal);
        assert!(s.run(&(), &()));
        assert_eq!(s.report().count, 2);
    }

    #[test]
    fn a_missing_curve_of_the_best_is_drawn_again() {
        let mut s = search();
        s.task.curves = true;
        // Вариант 5 был лучшим, но раньше него нашлась ошибка
        s.state.keep(5, &[0.0; 2], Some(&Curve::default()));
        s.state.fail(3, SearchError::Internal);
        assert_eq!(s.best_curves(), [None; 3]);
        assert!(s.run(&(), &()));
        let best = s.report().best[0].unwrap().number;
        let want = s.curve(best, &()).unwrap().0.curve;
        assert!(best < 3 && want.is_some());
        assert_eq!(s.best_curves(), [want.as_ref(), want.as_ref(), None]);
        assert_eq!(s.curve(3, &()), Err(CurveError::NotReady));
        // Отмена на этом пересчёте: перебор не закончен, следующий вызов досчитает
        s.state.kept = [None, None, None];
        assert!(!s.run(&AtomicBool::new(true), &()));
        assert_eq!(s.best_curves(), [None; 3]);
        assert!(s.run(&(), &()));
        assert_eq!(s.best_curves()[1], want.as_ref());
    }

    #[test]
    fn the_slowest_is_the_first_of_equals_and_known_at_the_end() {
        let mut s = search();
        s.task.settling = None;
        for (number, t) in (0..).zip([2.0, 3.0, 0.0, 3.0, 3.0, 1.0, 3.0, 2.0, 3.0]) {
            s.state.add_horizon(number, t);
            // Первый проход не закончен: наибольшее ещё может смениться
            assert_eq!(s.report().slowest, None);
        }
        s.state.add_horizon(9, 3.0);
        let want = Slowest { number: 1, index: [1, 0], letters: [2.0, 0.0], horizon: 3.0 };
        assert_eq!(s.report().slowest, Some(want));
    }

    #[test]
    fn curves_are_kept_in_any_order() {
        // Равные значения: лучший — с меньшим номером, кто бы ни закончил первым
        let named = |t: f64| Curve { t: vec![t], ..Curve::default() };
        for order in [[5, 2, 7], [7, 5, 2], [2, 7, 5]] {
            let mut s = State::default();
            for number in order {
                s.keep(number, &[1.0, number as f64], Some(&named(number as f64)));
            }
            s.keep(1, &[2.0, 9.0], Some(&named(1.0)));
            let kept = s.kept.map(|k| k.map(|k| (k.number, k.curve.unwrap().t[0])));
            assert_eq!(kept, [Some((2, 2.0)), Some((2, 2.0)), None]);
        }
    }

    #[test]
    fn horizons_after_the_failure_do_not_count() {
        let mut s = State::default();
        s.add_horizon(2, 50.0);
        s.fail(1, SearchError::Internal);
        s.add_horizon(0, 3.0);
        assert_eq!((s.horizons.folded, s.longest, s.end(9)), (1, Some((3.0, 0)), 1));
    }
}
