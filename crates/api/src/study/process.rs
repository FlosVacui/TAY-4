//! Процесс регулирования: кривая, скачки, показатели, «Продолжить» (FR-PRC-002…019,
//! FR-QLT-001, 002, 009). Считает `control::process`, показатели — `core::quality`.

use core::f64::consts::PI;
use std::sync::{Mutex, PoisonError};

use tay4_control::harmonic::is_lossless;
use tay4_control::process::curve::JumpNode as Node;
use tay4_control::process::window::{DurationSource, cells, clamp_range};
use tay4_control::process::{Curve as Track, Dense, StepCheck, duration, is_switch, poles};
use tay4_control::quality::{
    SteadyState, has_unit_feedback, inputs_constant_from, is_on_boundary, steady_state,
};
use tay4_control::slider::shortest_text;
use tay4_control::{
    BlockOrder, Grid, Halt, Mode, Nonlinearity, Process, ProcessError, ProcessModel,
    Quantity as Output, Settings, Side,
};
use tay4_core::cancel::Cancel;
use tay4_core::ode::{self, Event, Options, Trajectory};
use tay4_core::poly::RBig;
use tay4_core::quality::{self, Basis, Missing, Model, Steady, StepQuality, step_quality};

use super::cycle::{Swing, swing};
use super::plot::{Columns, axis, curve, fitted, mark, number_text};
use super::roots::{absent, five, item, why};
use super::routh::grid_number;
use super::{Task, done, subject};
use crate::Envelope;
use crate::diagram::{
    Curve, CurveRole, Diagram, DiagramKind, Frame, Guide, Jump, JumpNode, Mark, MarkKind,
    MarkValue, Quantity, Range, Scale, Subject, Viewport, Zoom,
};
use crate::number::{Unit, Value};
use crate::problem::{MsgCode, Place, Problem, ReasonCode, Severity, from_core};
use crate::reply::{
    Chunk, ChunkPoints, Indicator, IndicatorGroup, IndicatorId, IndicatorSource, PlotPlace,
    ProcessPath, StudyResult,
};
use crate::request::{Band, CalcMode, JobRequest, Signal, SteadyRef, SystemInput};
use crate::run::{Outcome, Sink};
use crate::system::from_build;
use crate::translate::doubt;

/// Правее этого времени «Выбор области» не пускает, с. М-H-011.
const LAST: f64 = 50.0;

/// Отмена задачи для вызовов, которым нужен свой тип.
pub(super) struct Stop<'a>(pub(super) &'a dyn Cancel);

impl Cancel for Stop<'_> {
    fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }
}

impl From<CalcMode> for Mode {
    fn from(mode: CalcMode) -> Self {
        match mode {
            CalcMode::Main => Self::Main,
            CalcMode::Compat11 => Self::Compat11,
        }
    }
}

/// Отказ процесса словами каталога. `part` — готовая часть кривой есть.
/// `f_process.md`, раздел 8; FR-PRC-018.
pub(super) fn refusal(error: &ProcessError, part: bool) -> Problem {
    let reason = error.halt().map(|halt| match halt {
        Halt::StepBudget => ReasonCode::StepLimit,
        Halt::Memory => ReasonCode::MemoryLimit,
        Halt::StepAccuracy => ReasonCode::StepAccuracy,
        Halt::Event => ReasonCode::TooManySwitches,
        Halt::Switches => ReasonCode::SwitchLimit,
        Halt::Sliding => ReasonCode::SlidingMode,
        Halt::Rk4Unstable => ReasonCode::UnstableStep,
        Halt::NotFinite | Halt::Overflow => ReasonCode::ProcessOverflow,
    });
    if let Some(reason) = reason {
        // «Показана готовая часть» — только если она есть
        let msg = if part { MsgCode::M065 } else { MsgCode::M048 };
        let problem = Problem::new(msg).because(reason);
        return match error {
            ProcessError::TooManyEdges(e) => problem.at(Place {
                position: Some(e.element.position.into()),
                kind: Some(e.element.kind.into()),
                param: e.element.param.map(|p| p as u32),
                ..Place::default()
            }),
            _ => problem,
        };
    }
    match error {
        ProcessError::Build(e) => from_build(e),
        ProcessError::DelayTooLong => Problem::new(MsgCode::M014),
        ProcessError::DelayBelowStep => Problem::new(MsgCode::M072),
        ProcessError::Interval => Problem::new(MsgCode::M050),
        ProcessError::Cancelled => from_core(tay4_core::Error::Cancelled),
        _ => Problem::internal(),
    }
}

// --------------------------------------------------------------------- окно

/// Начало счёта: система, окно и всё, что о них надо сказать.
pub(super) struct Setup {
    pub(super) model: ProcessModel,
    pub(super) grid: Grid,
    pub(super) settings: Settings,
    /// Границы первого окна точным текстом.
    from: String,
    to: String,
    pub(super) notes: Vec<Problem>,
    /// Кривую надо бы проверить вторым расчётом, но ползунок ещё движется.
    pub(super) draft: bool,
}

/// Окно, заданное человеком.
type Window<'a> = Option<(&'a str, &'a str)>;

/// Точное число поля.
fn exact(text: &str) -> Result<RBig, Problem> {
    Ok(grid_number(text)?.exact().clone())
}

impl Setup {
    /// Собрать систему и окно. `path` — границы уже подобраны, их не меняют.
    pub(super) fn new(
        task: &Task<'_>,
        window: Window<'_>,
        path: Option<&ProcessPath>,
        intervals: Option<usize>,
    ) -> Result<Self, Problem> {
        let model = ProcessModel::build(&task.variant, &task.values, BlockOrder::default())
            .map_err(|e| from_build(&e))?;
        let mode = Mode::from(task.mode);
        let mut notes = Vec::new();
        // Корни нужны длительности окна и проверке шага РК4
        let linear = model.nonlinearity().is_linear();
        let known = window.is_some() || path.is_some();
        let roots = if linear && (!known || mode == Mode::Compat11) {
            poles(&model, task.pade, mode, task.cancel).map_err(|e| refusal(&e, false))?
        } else {
            None
        };
        let (from, to) = match (path, window) {
            (Some(p), _) => (exact(&p.from)?, exact(&p.to)?),
            (None, Some((from, to))) => {
                let wanted = exact(to)?;
                let (from, to) = clamp_range(&exact(from)?, &wanted)
                    .ok_or_else(|| Problem::new(MsgCode::M050))?;
                if to < wanted {
                    notes.push(
                        Problem::note(ReasonCode::WindowLimited).count("limit", LAST as usize),
                    );
                }
                cells(&from, &to).map_err(|e| refusal(&e, false))?
            }
            (None, None) => {
                let (to, source) = duration(&model, roots.as_deref());
                if source == DurationSource::NoPoles {
                    notes.push(Problem::note(ReasonCode::WindowGuessed));
                }
                cells(&RBig::ZERO, &to).map_err(|e| refusal(&e, false))?
            }
        };
        let grid = match intervals {
            Some(n) => Grid::new(&from, &to, n),
            None => Grid::window(&from, &to, &exact(&task.step)?),
        };
        let grid = grid.map_err(|e| refusal(&e, false))?;
        let text = |x: &RBig| shortest_text(x.to_f64().value());
        // У линейной схемы второго расчёта нет: её черновик — уже ответ
        let draft = task.draft && !linear && mode == Mode::Main;
        if draft {
            notes.push(Problem::note(ReasonCode::CurveDraft));
        }
        let settings = Settings { mode, poles: roots, verify: !draft, ..Settings::default() };
        Ok(Self { from: text(&from), to: text(&to), model, grid, settings, notes, draft })
    }
}

// --------------------------------------------------------------- «Продолжить»

/// Расчёт вместе с выданной кривой: от начала первого окна.
struct Run {
    process: Process,
    out: Trajectory,
    /// Сколько раз окно сдвигалось.
    shifts: u32,
    /// Столбец выхода N и модуль, с которого он уже не пропорционален входу.
    law: Option<(usize, f64)>,
    /// Кривая не проверена: ползунок ещё движется.
    draft: bool,
}

impl Run {
    /// Почему числам, взятым с кривой, верить нельзя; `None` — можно.
    fn doubt(&self) -> Option<ReasonCode> {
        let found = self.process.sensitivity().map(|_| ReasonCode::CurveUnreliable);
        found.or(self.draft.then_some(ReasonCode::CurveDraft))
    }

    /// Начало нынешнего окна.
    fn start(&self) -> f64 {
        self.process.grid().nodes()[0]
    }

    /// Узлов нынешнего окна пройдено, вместе с его левой границей.
    fn passed(&self) -> usize {
        let start = self.start();
        let t = self.out.times();
        t.len() - t.partition_point(|&t| t < start)
    }

    /// Переключалась ли N после момента `t`.
    fn switched_after(&self, t: f64) -> bool {
        let out = &self.out;
        let events = out.events.iter().rev().take_while(|e| e.t >= t);
        let from = out.times().partition_point(|&v| v < t);
        let beyond = |(column, level): (usize, f64)| {
            (from..out.times().len())
                .filter_map(|k| out.row(k)?.get(column))
                .any(|x| x.abs() >= level)
        };
        events.into_iter().any(is_switch) || self.law.is_some_and(beyond)
    }

    fn path(&self, setup: &Setup) -> ProcessPath {
        let all = self.process.grid().intervals() + 1;
        // У досчитанного окна — все; у прерванного на проверке — на один меньше
        let nodes = if self.process.is_complete() { all } else { self.passed().min(all - 1) };
        // узлов не больше двух миллионов
        let nodes = nodes as u32;
        ProcessPath { from: setup.from.clone(), to: setup.to.clone(), shifts: self.shifts, nodes }
    }

    fn bytes(&self) -> usize {
        let numbers = self.out.times().len() * (1 + self.out.row(0).map_or(0, <[f64]>::len));
        let events = self.out.events.len() * size_of::<Event>();
        self.process.snapshot_bytes() + 8 * numbers + events
    }
}

/// Состояния для «Продолжить»: ключ — система, параметры и путь (ADR-0003,
/// раздел 5). Нет состояния — счёт идёт заново по тому же пути, биты те же.
static STATES: Mutex<Vec<(Key, Run)>> = Mutex::new(Vec::new());
/// Состояний в кэше и их общий объём, байт.
const KEPT: usize = 4;
const KEPT_BYTES: usize = 256 << 20;
/// Меньшее состояние копируется, а не забирается: к нему вернутся при смене полосы.
const SMALL: usize = 8 << 20;

/// Всё, от чего зависит кривая. Полоса и число знаков на неё не влияют.
#[derive(Clone, PartialEq)]
struct Key {
    system: SystemInput,
    calc: (CalcMode, u32, String, u32),
    second: Option<Signal>,
    path: ProcessPath,
    /// Черновик с проверенным расчётом не путать.
    draft: bool,
}

impl Key {
    fn new(request: &JobRequest, second: Option<Signal>, path: ProcessPath) -> Self {
        let c = &request.calc;
        let calc = (c.mode, c.pade, c.step.clone(), c.history_mb);
        Self { system: request.system.clone(), calc, second, path, draft: request.draft }
    }
}

fn keep(key: Key, run: Run) {
    let mut all = STATES.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|(k, _)| *k != key);
    all.push((key, run));
    // Новые — в конце: старые выпадают первыми
    let extra = all.len() - fitting(all.iter().rev().map(|(_, r)| r.bytes()));
    all.drain(..extra);
}

/// Сколько состояний, начиная с новых, помещается в кэш.
fn fitting(sizes: impl Iterator<Item = usize>) -> usize {
    let mut total = 0;
    let fits = sizes.take(KEPT).take_while(|size| {
        total += size;
        total <= KEPT_BYTES
    });
    fits.count()
}

fn recall(key: &Key) -> Option<Run> {
    let mut all = STATES.lock().unwrap_or_else(PoisonError::into_inner);
    let at = all.iter().position(|(k, _)| k == key)?;
    if all[at].1.bytes() > SMALL {
        return Some(all.remove(at).1);
    }
    let Run { process, out, shifts, law, draft } = &all[at].1;
    let (shifts, law, draft) = (*shifts, *law, *draft);
    Some(Run { process: process.clone(), out: out.clone(), shifts, law, draft })
}

/// Забыть всё: как после перезапуска служебного процесса.
#[cfg(test)]
fn forget() {
    STATES.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

// ---------------------------------------------------------------- кривая по ходу

/// Кривые одного окна: подписи, роль и номер столбца.
#[derive(Clone, Copy)]
struct Line {
    id: &'static str,
    role: CurveRole,
}

/// Имя кривой и величина ядра.
fn signal(s: Signal) -> (&'static str, Output) {
    match s {
        Signal::Y => ("y", Output::Y),
        Signal::F => ("f", Output::F),
        Signal::G => ("g", Output::G),
        Signal::H => ("h", Output::H),
        Signal::U => ("u", Output::U),
        Signal::V => ("v", Output::V),
        Signal::X => ("x", Output::X),
        Signal::Z => ("z", Output::Z),
    }
}

/// Готовая кривая от начала первого окна и номер точки, с которой начинается
/// нынешнее.
struct Shown {
    track: Track,
    first: usize,
}

impl Shown {
    fn new(out: &Trajectory, lines: usize, start: f64) -> Self {
        let all: Vec<usize> = (0..lines).collect();
        let track = Track::new(out, &all);
        // У скачка в самом начале окна левая сторона — от прежнего
        let first = track.t.partition_point(|&t| t < start);
        let jump = track.jumps.iter().any(|j| j.at == first);
        Self { first: first + usize::from(jump && start > 0.0), track }
    }

    fn time(&self) -> &[f64] {
        &self.track.t[self.first..]
    }

    fn column(&self, i: usize) -> &[f64] {
        &self.track.column(i)[self.first..]
    }

    /// Скачки кривой `i`: только там, где меняется она сама. Номера — от начала
    /// окна.
    fn jumps(&self, i: usize) -> Vec<Jump> {
        let y = self.track.column(i);
        let own = self.track.jumps.iter().filter(|j| j.at >= self.first && y[j.at] != y[j.at + 1]);
        own.map(|j| Jump {
            // точек у окна не больше нескольких миллионов
            at: (j.at - self.first) as u32,
            node: match j.node {
                Node::Right => JumpNode::Right,
                Node::None => JumpNode::None,
            },
        })
        .collect()
    }
}

/// Приёмник счёта: копит траекторию и отдаёт в окно готовые куски.
struct Feed<'a> {
    out: &'a mut Trajectory,
    sink: &'a mut dyn Sink,
    lines: &'a [Line],
    range: Range,
    /// Кусок — раз в столько узлов.
    every: usize,
    fresh: usize,
    /// Точек окна отдано.
    sent: usize,
    done: u32,
    total: u32,
}

impl Feed<'_> {
    fn flush(&mut self) {
        self.fresh = 0;
        let shown = Shown::new(self.out, self.lines.len(), self.range.from);
        let t = shown.time();
        // Последний узел подождёт следующего: у скачка в нём может прийти сторона
        let ready = t.last().map_or(0, |&last| t.partition_point(|&t| t < last));
        if ready <= self.sent {
            return;
        }
        let mut columns = vec![t[self.sent..ready].to_vec()];
        let mut points = Vec::new();
        let mut all = Vec::new();
        for (i, line) in self.lines.iter().enumerate() {
            columns.push(shown.column(i)[self.sent..ready].to_vec());
            let inside = |j: &Jump| (self.sent..ready).contains(&(j.at as usize + 1));
            points.push(ChunkPoints {
                curve: line.id.into(),
                from: self.sent as u32,
                x: 0,
                y: i as u32 + 1,
                param: None,
                runs: Vec::new(),
                jumps: shown.jumps(i).into_iter().filter(inside).collect(),
            });
            all.push((&t[..ready], &shown.column(i)[..ready], 0));
        }
        let home = crate::area::fit(&all, 1, Scale::Linear, false, None);
        let home = Some(Viewport { x: self.range, ..home });
        let meta = Chunk { points, home, ..Chunk::default() };
        self.sink.chunk(Envelope { meta, columns, blobs: Vec::new() });
        self.sent = ready;
    }
}

impl ode::Sink for Feed<'_> {
    fn begin(&mut self, nodes: usize, width: usize) -> tay4_core::Result<()> {
        self.out.begin(nodes, width)
    }

    fn node(&mut self, t: f64, row: &[f64]) -> tay4_core::Result<()> {
        self.out.node(t, row)?;
        self.done += 1;
        self.fresh += 1;
        if self.fresh >= self.every {
            self.sink.progress(self.done.min(self.total), self.total);
            self.flush();
        }
        Ok(())
    }

    fn event(&mut self, event: Event) -> tay4_core::Result<()> {
        self.out.event(event)
    }
}

/// Диаграмма процесса без точек или с ними.
fn diagram(curves: Vec<Curve>, home: Viewport) -> Diagram {
    // «Выбор области» не пускает правее 50 с, а сдвинутое окно туда уходит
    let zoom = if home.x.to > LAST { Zoom::Free } else { Zoom::Process };
    Diagram {
        kind: DiagramKind::Process,
        frame: Frame::Plain,
        x: axis(Quantity::Time, Unit::S),
        y: vec![axis(Quantity::Signal, Unit::None)],
        curves,
        marks: Vec::new(),
        guides: Vec::new(),
        home,
        zoom,
    }
}

// --------------------------------------------------------------------- расчёт

/// Что просили.
pub(super) struct Wish<'a> {
    pub(super) window: Window<'a>,
    pub(super) second: Option<Signal>,
    pub(super) band: Band,
    pub(super) resume: Option<&'a ProcessPath>,
}

/// Процесс регулирования. FR-PRC-002…019.
pub(super) fn process(
    task: &Task<'_>,
    request: &JobRequest,
    wish: &Wish<'_>,
    sink: &mut dyn Sink,
) -> Outcome {
    let setup = match Setup::new(task, wish.window, wish.resume, None) {
        Ok(setup) => setup,
        Err(p) if p.reason == Some(ReasonCode::Interrupted) => return Outcome::Cancelled(None),
        Err(p) => return Outcome::Failed(p, None),
    };
    // y уже есть: вторая такая же не нужна
    let second = wish.second.filter(|s| *s != Signal::Y);
    let mut lines = vec![Line { id: "y", role: CurveRole::Main }];
    lines.extend(second.map(|s| Line { id: signal(s).0, role: CurveRole::Second }));

    let stored = wish.resume.and_then(|path| recall(&Key::new(request, second, path.clone())));
    let mut run = match stored {
        Some(run) => run,
        None => match begin(task, &setup, second.map(|s| signal(s).1).as_slice(), full(request)) {
            Ok(run) => run,
            Err(e) => return Outcome::Failed(refusal(&e, false), None),
        },
    };
    // До какого окна вести: прерванное — досчитать, готовое — сдвинуть
    let last = match wish.resume {
        Some(p) => p.shifts + u32::from(p.nodes as usize > setup.grid.intervals()),
        None => 0,
    };
    let end = advance(task, &setup, &mut run, last, &lines, sink);
    let part = !run.out.times().is_empty();
    let failed = matches!(&end, Err(e) if *e != ProcessError::Cancelled);
    let answer = |run: &Run| shown(task, &setup, run, &lines, wish.band, (end.is_ok(), failed));
    let outcome = match &end {
        Err(ProcessError::Cancelled) if !part => return Outcome::Cancelled(None),
        Err(ProcessError::Cancelled) => Outcome::Cancelled(Some(answer(&run))),
        Err(e) if !part => return Outcome::Failed(refusal(e, false), None),
        Err(e) => return Outcome::Failed(refusal(e, true), Some(answer(&run))),
        Ok(()) => Outcome::Done(answer(&run)),
    };
    keep(Key::new(request, second, run.path(&setup)), run);
    outcome
}

/// Предел запроса — на историю; плотному выводу — ещё треть сверх неё.
fn full(request: &JobRequest) -> Options {
    let history = (request.calc.history_mb as usize).max(1) << 20;
    Options { max_bytes: history / 3 * 4, ..Options::default() }
}

/// Пределы процесса, который считается попутно, для сравнения. У автоколебаний на 50 с
/// переключений сотни; у дрожи около порога — сотни тысяч, и ждать её нечего. На числа
/// пределы не влияют.
const BRIEF: Options = Options {
    rtol: 1e-9,
    atol: 1e-12,
    max_steps: 1_000_000,
    max_bytes: 96 << 20,
    max_switches: 5_000,
};

fn begin(
    task: &Task<'_>,
    setup: &Setup,
    more: &[Output],
    options: Options,
) -> Result<Run, ProcessError> {
    let mut outputs = vec![Output::Y];
    outputs.extend(more);
    // Режим 1.1 пишет в журнал не все переходы N: о них говорит её выход
    let compat = task.mode == CalcMode::Compat11;
    let law = law_level(setup.model.nonlinearity()).filter(|_| compat);
    let law = law.map(|level| (outputs.len(), level));
    if law.is_some() {
        outputs.push(match setup.model.block_order() {
            BlockOrder::RN => Output::U,
            BlockOrder::NR => Output::X,
        });
    }
    let settings = Settings {
        outputs,
        integrals: true,
        dense: task.mode == CalcMode::Main,
        options,
        ..setup.settings.clone()
    };
    let process = Process::new(&setup.model, &setup.grid, &settings)?;
    Ok(Run { process, out: Trajectory::new(), shifts: 0, law, draft: setup.draft })
}

/// С какого модуля выход N не пропорционален входу: насыщение — с уровня, реле, зона,
/// люфт и квантователь — как только выход не ноль. У ломаной уровня нет: она считается
/// нелинейной всюду.
fn law_level(law: &Nonlinearity) -> Option<f64> {
    match law.kind() {
        1 | 7 => None,
        8 => Some(law.params()[1].abs() * (1.0 - 1e-9)),
        12 => Some(0.0),
        _ => Some(f64::MIN_POSITIVE),
    }
}

/// Вести счёт до конца окна номер `last`.
fn advance(
    task: &Task<'_>,
    setup: &Setup,
    run: &mut Run,
    last: u32,
    lines: &[Line],
    sink: &mut dyn Sink,
) -> Result<(), ProcessError> {
    let stop = Stop(task.cancel);
    let mut opened = false;
    loop {
        let more = run.process.is_complete();
        if more && run.shifts >= last {
            return Ok(());
        }
        let grid = if more { run.process.grid().next()? } else { run.process.grid().clone() };
        let shifts = run.shifts + u32::from(more);
        let f = |x: &RBig| x.to_f64().value();
        let range = Range { from: f(grid.from()), to: f(grid.to()) };
        // узлов не больше двух миллионов
        let total = grid.intervals() as u32 + 1;
        // Прежние окна пути досчитываются молча: показывают последнее
        if shifts >= last && !opened {
            opened = true;
            sink.begin(frame(task, lines, range));
        }
        let start = run.out.times().partition_point(|&t| t < range.from);
        let mut feed = Feed {
            done: (run.out.times().len() - start) as u32,
            out: &mut run.out,
            sink,
            lines,
            range,
            every: if opened { (grid.intervals() / 20).max(1) } else { usize::MAX },
            fresh: 0,
            sent: 0,
            total,
        };
        if opened {
            feed.flush();
        }
        let end = if more {
            run.process.resume(&setup.model, &stop, &mut feed)
        } else {
            run.process.run(&stop, &mut feed)
        };
        // Окно сдвинуто, даже если счёт в нём прерван
        if run.process.grid().from() == grid.from() {
            run.shifts = shifts;
        }
        end?;
    }
}

/// Кривые без точек: перед первым куском. Область — исходная, М-F-001.
fn frame(task: &Task<'_>, lines: &[Line], x: Range) -> Envelope<StudyResult> {
    let mut c = Columns::default();
    let t = c.add(Vec::new());
    let own = subjects(task);
    let one = |line: &Line| {
        let y = c.add(Vec::new());
        Curve { subject: own.clone(), ..curve(line.id, line.role, t, y) }
    };
    let curves = lines.iter().map(one).collect();
    let home = Viewport { x, y: vec![Range { from: -2.0, to: 3.0 }] };
    let meta = StudyResult {
        diagrams: vec![diagram(curves, home)],
        subject: own,
        ..StudyResult::default()
    };
    Envelope { meta, columns: c.0, blobs: Vec::new() }
}

/// При каких буквах посчитано: в процесс входят и буквы воздействий и N.
pub(super) fn subjects(task: &Task<'_>) -> Vec<Subject> {
    use tay4_control::Letter as L;
    let used = task.variant.letter_use();
    [(L::A, used.ab & 1), (L::B, used.ab & 2), (L::C, used.cd & 1), (L::D, used.cd & 2)]
        .into_iter()
        .filter(|(_, bit)| *bit != 0)
        .map(|(letter, _)| {
            let text = task.variant.letters.get(letter).text();
            subject(letter, if text.is_empty() { "0" } else { text })
        })
        .collect()
}

/// Ответ: кривые нынешнего окна, показатели — от начала опыта.
fn shown(
    task: &Task<'_>,
    setup: &Setup,
    run: &Run,
    lines: &[Line],
    band: Band,
    (complete, failed): (bool, bool),
) -> Envelope<StudyResult> {
    let own = subjects(task);
    let shown = Shown::new(&run.out, lines.len(), run.start());
    let mut c = Columns::default();
    let t = c.add(shown.time().to_vec());
    let mut curves = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let y = c.add(shown.column(i).to_vec());
        let jumps = shown.jumps(i);
        curves.push(Curve { jumps, subject: own.clone(), ..curve(line.id, line.role, t, y) });
    }
    let f = |x: &RBig| x.to_f64().value();
    let grid = run.process.grid();
    let x = Range { from: f(grid.from()), to: f(grid.to()) };
    let home = Viewport { x, ..fitted(&curves, &c, 1, Scale::Linear) };
    let mut d = diagram(curves, home);
    let mut notes = setup.notes.clone();
    notes.extend(warnings(&run.process));
    let items = if complete {
        let panel = Panel::new(task, run, &shown.track, band, x);
        d.marks = panel.marks;
        d.guides = panel.guides;
        notes.extend(panel.notes);
        panel.items
    } else {
        // Показатели неполной траектории не публикуются (`f_process.md`, раздел 8)
        ITEMS.iter().map(|&id| absent(id, Problem::note(ReasonCode::Interrupted))).collect()
    };
    let meta = StudyResult {
        diagrams: vec![d],
        indicators: vec![IndicatorGroup { subject: own.clone(), cycle: None, items }],
        notes,
        subject: own,
        complete,
        // После отказа продолжать нельзя
        path: (!failed).then(|| run.path(setup)),
        ..StudyResult::default()
    };
    Envelope { meta, columns: c.0, blobs: Vec::new() }
}

/// Чему в готовой кривой нельзя верить до конца. М-F-010, М-F-011, М-F-016.
pub(super) fn warnings(process: &Process) -> Vec<Problem> {
    let mut notes = Vec::new();
    if process.step_check() == StepCheck::NoPoles {
        notes.push(Problem::note(ReasonCode::StepUnchecked));
    }
    if !process.short_pulses().is_empty() {
        let inputs: Vec<_> = process.short_pulses().iter().map(ToString::to_string).collect();
        notes.push(Problem::note(ReasonCode::ShortPulse).text("inputs", inputs.join(", ")));
    }
    notes.extend(process.sensitivity().map(|s| doubt(&s)));
    if let Some(e) = process.rounding_error() {
        notes.push(Problem::note(ReasonCode::CurveRounding).text("error", number_text(e, 2)));
    }
    notes.into_iter().map(|n| n.severity(Severity::Warning)).collect()
}

// ----------------------------------------------------------------- показатели

const ITEMS: [IndicatorId; 10] = {
    use IndicatorId as I;
    [
        I::SteadyState,
        I::Maximum,
        I::Overshoot,
        I::PeakTime,
        I::RiseTime,
        I::SettlingTime,
        I::Oscillations,
        I::SteadyError,
        I::Integral1,
        I::Integral2,
    ]
};

/// Кривая между узлами: плотный вывод интегратора. М-K-094, R-5.8-5.
struct Between<'a> {
    dense: Dense<'a>,
    steps: Vec<f64>,
}

impl Model for Between<'_> {
    fn at(&self, t: f64) -> Option<(f64, f64)> {
        self.dense.at(t, Side::At)
    }

    fn steps(&self) -> &[f64] {
        &self.steps
    }
}

/// Что меняет слова у показателей, а не числа.
#[derive(Clone, Copy)]
struct Words {
    /// Система на границе устойчивости, а не неустойчива.
    border: bool,
    /// Обратная связь единичная.
    unit: bool,
    /// Предела нет из-за установившихся колебаний: каких.
    cycle: Option<ReasonCode>,
}

/// Колебания нелинейной системы и что о них известно. М-K-124.
struct Seen {
    /// `None` — система линейная: автоколебаний у неё не бывает.
    swing: Option<Swing>,
    /// С какого момента воздействия постоянны.
    since: quality::Indicator,
    /// N в этих колебаниях работает, а не только включена.
    engaged: bool,
    /// В контуре нет потерь: размах задали условия, а не схема. Правило одно с
    /// гармонической линеаризацией. R-4.3d-2.
    lossless: bool,
}

impl Seen {
    fn new(
        run: &Run,
        curve: &quality::Curve,
        since: quality::Indicator,
        model: Option<&dyn Model>,
    ) -> Self {
        let law = run.process.model().nonlinearity();
        if is_proportional(law) {
            return Self { swing: None, since, engaged: false, lossless: false };
        }
        let (t, start) = (curve.times(), since.unwrap_or(0.0));
        let found = swing(t, curve.values(), start, model);
        // Полином нелинеен всюду, у остальных законов работа N — это события
        let works = |from: f64| law.kind() == 7 || run.switched_after(from);
        let end = t.last().copied().unwrap_or(0.0);
        let late = start + (end - start) * 2.0 / 3.0;
        let (swing, engaged) = match found {
            Swing::Steady(c) => (found, works(c.from)),
            Swing::Changing { from, .. }
            | Swing::Repeating { from, .. }
            | Swing::Jittering { from, .. } => (found, works(from)),
            // Полного периода нет, а N ещё переключается: это начало колебаний, а не их
            // отсутствие (R-4.3c-43)
            Swing::Few | Swing::None if run.switched_after(late) => (Swing::Few, true),
            // Воздействие успокоилось поздно: «колебаний нет» по остатку не сказать
            Swing::None if start > 0.5 * end && run.switched_after(start) => (Swing::Few, true),
            Swing::Few | Swing::None => (found, false),
        };
        let lossless = is_lossless(run.process.model().links(), law);
        Self { swing: Some(swing), since, engaged, lossless }
    }

    /// Колебания уже не прекратятся: предела у процесса нет.
    fn lasts(&self) -> bool {
        let stays = match self.swing {
            Some(Swing::Steady(_) | Swing::Repeating { .. } | Swing::Jittering { .. }) => true,
            // Пятая часть нынешнего размаха: затухание даёт почти ноль
            Some(Swing::Changing { limit, .. }) => limit > 0.2,
            _ => false,
        };
        stays && self.engaged && self.since.is_ok()
    }

    /// Говорить ли о колебаниях: у процесса, который установился, — только если они
    /// остаются.
    fn shown(&self, settled: bool) -> bool {
        self.swing.is_some() && (!settled || self.lasts())
    }
}

/// Закон на деле линеен: тип 1 или полином из одной первой степени (R-4.3c-41).
fn is_proportional(law: &Nonlinearity) -> bool {
    law.is_linear() || (law.kind() == 7 && law.params()[1..].iter().all(|a| *a == 0.0))
}

/// Панель процесса и отметки к ней. М-K-120.
struct Panel {
    items: Vec<Indicator>,
    marks: Vec<Mark>,
    guides: Vec<Guide>,
    notes: Vec<Problem>,
}

impl Panel {
    fn new(task: &Task<'_>, run: &Run, track: &Track, band: Band, window: Range) -> Self {
        let process = &run.process;
        let end = window.to;
        // Отказ счёта предела — его просто нет: кривая от этого не хуже
        let steady = steady_state(process.model(), task.pade, end, task.cancel).unwrap_or({
            let none = Err(Missing::NotFinite);
            SteadyState { output: none, reference: none, error: none }
        });
        let between =
            process.dense().map(|dense| Between { steps: dense.moments().collect(), dense });
        let y = track.column(0);
        let mut nodes = vec![true; y.len()];
        for j in &track.jumps {
            nodes[j.at] = false;
            nodes[j.at + 1] = j.node == Node::Right;
        }
        let width = match band {
            Band::Five => quality::Band::FIVE,
            Band::Two => quality::Band::TWO,
        };
        // Без начала опыта вершина могла остаться левее окна
        let whole = track.t.first() == Some(&0.0);
        let since = inputs_constant_from(process.model(), end);
        let basis = match (whole, steady.basis(), since) {
            (false, ..) => Steady::Absent(Missing::NotOnCurve),
            // Воздействие меняется и в конце окна: хвост кривой — не предел (R-4.3c-34)
            (_, Steady::Tail, Err(reason)) => Steady::Absent(reason),
            (_, basis, _) => basis,
        };
        let model = between.as_ref().map(|b| b as &dyn Model);
        let mut out =
            Self { items: Vec::new(), marks: Vec::new(), guides: Vec::new(), notes: Vec::new() };
        // Длины столбцов равны всегда: отказать нечему
        let Ok(curve) = quality::Curve::with_nodes(&track.t, y, &nodes) else { return out };
        let own = process.model();
        let seen = Seen::new(run, &curve, since, model);
        let mut q = step_quality(&curve, basis, width, model);
        // Колебания остаются, сколько ни жди: предела у процесса нет, какой бы узкой
        // рядом со средним ни была их полоса (R-4.3c-40)
        if seen.lasts() {
            q = step_quality(&curve, Steady::Absent(Missing::Departing), width, model);
        }
        let at = |t: f64| -> Option<f64> {
            let exact = model.and_then(|m| m.at(t)).map(|p| p.0);
            exact.or_else(|| between_nodes(&track.t, y, t))
        };
        // Кривая не гарантирована до конца окна: числа, взятые с неё, не публикуются
        let doubt = run.doubt();
        let trusted = doubt.is_none();
        if !trusted {
            q.distrust();
        }
        // Отказ счёта — причина остаётся прежней: корни справа или на оси
        let border = steady.output == Err(Missing::Unstable)
            && is_on_boundary(own, task.pade, task.cancel).unwrap_or(false);
        // Размах ещё меняется — причина прежняя, «не установился»
        let cycle = seen.lasts() && !matches!(seen.swing, Some(Swing::Changing { .. }));
        let why = if seen.lossless { ReasonCode::CycleLossless } else { ReasonCode::CycleLasts };
        let cycle = (cycle && trusted).then_some(why);
        let words = Words { border, unit: has_unit_feedback(own), cycle };
        out.fill(&q, &steady, width, &at, window, words);
        out.integrals(process, trusted);
        if let Some(doubt) = doubt {
            if seen.swing.is_some() {
                let none = |id| absent(id, Problem::note(doubt));
                let cycle = [IndicatorId::CycleAmplitude, IndicatorId::CycleFrequency];
                out.items.extend(cycle.map(none));
            }
            for reason in out.items.iter_mut().filter_map(|i| i.reason.as_mut()) {
                if reason.reason == Some(ReasonCode::CurveUnreliable) {
                    *reason = Problem::note(doubt);
                }
            }
            return out;
        }
        // У колебаний среднее хвоста и дрейф ничего не значат (R-4.3c-37)
        if !seen.shown(q.settled.is_ok()) || !out.swing(&seen) {
            out.tail(&q);
        }
        out
    }

    fn fill(
        &mut self,
        q: &StepQuality,
        steady: &SteadyState,
        band: quality::Band,
        at: &dyn Fn(f64) -> Option<f64>,
        window: Range,
        words: Words,
    ) {
        use IndicatorId as I;
        let source = q.basis.map(|b| match b {
            Basis::Exact => IndicatorSource::ExactLimit,
            Basis::Tail => IndicatorSource::Tail,
        });
        let place = |t: f64| {
            let y = at(t).filter(|_| (window.from..=window.to).contains(&t))?;
            Some(PlotPlace { diagram: DiagramKind::Process, x: t, y })
        };
        let put = |id, value: Result<Value, Missing>, t: Option<f64>| match value {
            Ok(v) => Indicator { source, at: t.and_then(place), ..item(id, v) },
            Err(m) if words.cycle.is_some() => {
                absent(id, Problem::note(words.cycle.unwrap_or(why(m))))
            }
            Err(Missing::Unstable) if words.border => {
                absent(id, Problem::note(ReasonCode::OnBoundary))
            }
            Err(m) => absent(id, Problem::note(why(m))),
        };
        let plain = |x: quality::Indicator| x.map(|v| five(v, Unit::None));
        let seconds = |x: quality::Indicator| x.map(|v| five(v, Unit::S));
        let percent = |x: quality::Indicator| x.map(|v| Value::fixed(v, Unit::Percent, 1));
        // «По окну»: дальше кривая может подняться выше
        let window_only = |mut i: Indicator| {
            if q.by_window && i.value.is_some() {
                i.reason = Some(Problem::note(ReasonCode::ByWindow));
            }
            i
        };
        let peak = q.peak_time.ok();
        let count = q.oscillations.map(|n| Value::fixed(n as f64, Unit::None, 0));
        let mut error = put(I::SteadyError, percent(steady.error_for(q)), None);
        if error.value.is_some() && !words.unit {
            error.reason = Some(Problem::note(ReasonCode::FeedbackNotUnit));
        }
        self.items = vec![
            put(I::SteadyState, plain(q.y_inf), None),
            window_only(put(I::Maximum, plain(q.y_max), peak)),
            window_only(put(I::Overshoot, percent(q.overshoot), peak)),
            put(I::PeakTime, seconds(q.peak_time), peak),
            put(I::RiseTime, seconds(q.rise_time), None),
            put(I::SettlingTime, seconds(q.settling_time), q.settling_time.ok()),
            put(I::Oscillations, count, None),
            error,
        ];
        for (kind, t) in [(MarkKind::Peak, q.peak_time), (MarkKind::Settling, q.settling_time)] {
            let Some(p) = t.ok().and_then(place) else { continue };
            let digits = |n, unit| Value::significant(n, unit, 4);
            let value = if kind == MarkKind::Peak {
                MarkValue { quantity: Quantity::Maximum, value: digits(p.y, Unit::None) }
            } else {
                MarkValue { quantity: Quantity::SettlingTime, value: digits(p.x, Unit::S) }
            };
            let curve = Some("y".into());
            self.marks.push(Mark { value: Some(value), curve, ..mark(kind, p.x, p.y) });
        }
        if let Ok(y) = q.y_inf {
            let (a, b) = (y * (1.0 - band.value()), y * (1.0 + band.value()));
            if a != b {
                self.guides.push(Guide::Band { axis: 0, from: a.min(b), to: a.max(b) });
            }
            self.guides.push(Guide::Level { axis: 0, y });
        }
    }

    /// Хвост — диагностика: что он показывает, когда показателей по нему нет или
    /// когда он спорит с точным пределом. М-K-090, М-K-095.
    fn tail(&mut self, q: &StepQuality) {
        let Some(tail) = q.tail else { return };
        let mean = number_text(tail.mean, 5);
        if q.basis == Some(Basis::Tail) && q.y_inf.is_err() {
            let note = Problem::note(ReasonCode::TailUnsettled).text("mean", mean);
            self.notes.push(match tail.drift {
                Ok(d) => note.text("drift", number_text(100.0 * d, 3)),
                Err(_) => note.text("drift", "—"),
            });
        } else if tail.deviates
            && let Ok(y) = q.y_inf
        {
            let note = Problem::note(ReasonCode::TailDeviates).text("mean", mean);
            self.notes.push(note.text("value", number_text(y, 5)));
        }
    }

    /// I₁ и I₂ на [0; T]. М-K-098. `trusted` — кривая гарантирована до конца окна.
    fn integrals(&mut self, process: &Process, trusted: bool) {
        let found = process.integrals();
        let source = Some(if process.dense().is_some() {
            IndicatorSource::States
        } else {
            IndicatorSource::Archive
        });
        for (id, pick) in [(IndicatorId::Integral1, 0), (IndicatorId::Integral2, 1)] {
            self.items.push(match found {
                _ if !trusted => absent(id, Problem::note(ReasonCode::CurveUnreliable)),
                Ok(Some((a, b))) => {
                    let value = five(if pick == 0 { a } else { b }, Unit::None);
                    Indicator { source, ..item(id, value) }
                }
                _ => absent(id, Problem::note(ReasonCode::Overflow)),
            });
        }
    }

    /// Колебания нелинейной системы. «Автоколебания» — только установившиеся, при
    /// постоянных воздействиях и когда нелинейность в них участвует; иначе причина.
    /// `true` — колебания есть. R-4.3c-30, R-4.3c-31.
    fn swing(&mut self, seen: &Seen) -> bool {
        use IndicatorId as I;
        let note = Problem::note;
        let found = seen.swing.unwrap_or(Swing::None);
        let reason = match found {
            Swing::None => note(ReasonCode::NoCycle),
            _ if seen.since.is_err() => note(ReasonCode::CycleForced),
            _ if seen.lossless => note(ReasonCode::CycleLossless),
            Swing::Few => note(ReasonCode::CycleTooFew),
            Swing::Repeating { count, .. } => note(ReasonCode::CycleRepeats).count("count", count),
            Swing::Jittering { wander, .. } => {
                note(ReasonCode::CycleJitters).text("change", number_text(wander, 2))
            }
            Swing::Changing { change, .. } => {
                // «Изменился на 6,5·10⁻⁸ %» рядом с «не установились» только сбивает
                let slow = if change.abs() < 0.01 { "yes" } else { "no" };
                note(ReasonCode::CycleChanging)
                    .text("slow", slow)
                    .text("change", number_text(change, 2))
            }
            Swing::Steady(_) if !seen.engaged => note(ReasonCode::CycleLinear),
            Swing::Steady(cycle) => {
                let digits = |n, unit| Value::significant(n, unit, 3);
                self.items.push(item(I::CycleAmplitude, digits(cycle.amplitude, Unit::None)));
                // Меньше процента — та же точность, с какой установились сами колебания
                if cycle.middle.abs() > 0.01 * cycle.amplitude {
                    self.items.push(item(I::CycleMean, five(cycle.middle, Unit::None)));
                }
                self.items.push(item(I::CycleFrequency, digits(cycle.omega, Unit::RadPerS)));
                return true;
            }
        };
        for id in [I::CycleAmplitude, I::CycleFrequency] {
            self.items.push(absent(id, reason.clone()));
        }
        found != Swing::None
    }
}

/// Значение между узлами прямой. Время не убывает.
fn between_nodes(t: &[f64], y: &[f64], at: f64) -> Option<f64> {
    let k = t.partition_point(|&v| v < at);
    let (Some(&t1), Some(&y1)) = (t.get(k), y.get(k)) else { return None };
    if k == 0 || t1 == at {
        return Some(y1);
    }
    let (t0, y0) = (t[k - 1], y[k - 1]);
    Some(y0 + (y1 - y0) * (at - t0) / (t1 - t0))
}

/// Автоколебания процесса, посчитанного для сравнения с линеаризацией.
pub(super) struct Own {
    /// Числа и причины — те же, что в окне «Процесс».
    pub(super) items: Vec<Indicator>,
    /// Вход N за последний период: середина и полуразмах. `None` — колебаний нет.
    pub(super) drive: Option<(f64, f64)>,
    /// До какого момента этот процесс гарантирован; пусто — весь.
    pub(super) notes: Vec<Problem>,
}

/// Середина и полуразмах столбца за последние `period` секунд.
fn last_period(t: &[f64], x: &[f64], period: f64) -> Option<(f64, f64)> {
    let from = t.last()? - period;
    let (low, high) = x[t.partition_point(|&v| v < from)..]
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
    let found = (f64::midpoint(low, high), (high - low) / 2.0);
    (found.0.is_finite() && found.1.is_finite()).then_some(found)
}

/// Автоколебания процесса той же схемы на 0…`to`: те же числа и причины, что в окне
/// «Процесс». Для сравнения с гармонической линеаризацией, FR-ANL-006.
pub(super) fn cycle(task: &Task<'_>, to: &str) -> Result<Own, Problem> {
    use IndicatorId as I;
    struct Silent;
    impl Sink for Silent {
        fn begin(&mut self, _: Envelope<StudyResult>) {}
        fn progress(&mut self, _: u32, _: u32) {}
        fn chunk(&mut self, _: Envelope<Chunk>) {}
    }
    let setup = Setup::new(task, Some(("0", to)), None, None)?;
    let lines = [Line { id: "y", role: CurveRole::Main }];
    let failed = |e: ProcessError| match e.halt() {
        Some(Halt::StepBudget | Halt::Memory | Halt::Event | Halt::Switches) => {
            Problem::note(ReasonCode::CycleProcessLong)
        }
        _ => refusal(&e, false),
    };
    let mut run = begin(task, &setup, &[Output::Drive], BRIEF).map_err(failed)?;
    advance(task, &setup, &mut run, 0, &lines, &mut Silent).map_err(failed)?;
    let track = Shown::new(&run.out, 1, run.start()).track;
    let grid = run.process.grid();
    let window = Range { from: grid.from().to_f64().value(), to: grid.to().to_f64().value() };
    let panel = Panel::new(task, &run, &track, Band::Five, window);
    let own = [I::CycleAmplitude, I::CycleMean, I::CycleFrequency];
    let mut items: Vec<_> = panel.items.into_iter().filter(|i| own.contains(&i.id)).collect();
    if items.is_empty() {
        // Процесс установился: колебаний нет
        let none = |id| absent(id, Problem::note(ReasonCode::NoCycle));
        items.extend([I::CycleAmplitude, I::CycleFrequency].map(none));
    }
    let omega = items.iter().find(|i| i.id == I::CycleFrequency).and_then(|i| i.value);
    let drive = omega.and_then(|w| {
        // y, вход N и, в режиме 1.1, выход N
        let all = Shown::new(&run.out, 2, run.start()).track;
        last_period(&all.t, all.column(1), 2.0 * PI / w.n)
    });
    let mut notes: Vec<_> = run.process.sensitivity().map(|s| doubt(&s)).into_iter().collect();
    notes.extend(setup.draft.then(|| Problem::note(ReasonCode::CurveDraft)));
    Ok(Own { items, drive, notes })
}

/// Показатели готовой кривой без модели: столбцы 0 (t) и 1 (y). Скачок — две точки с
/// одним t. Опора — предел, с которым кривая посчитана, или хвост. FR-QLT-001.
pub(super) fn of_points(
    diagram: DiagramKind,
    band: Band,
    steady: SteadyRef,
    columns: &[Vec<f64>],
) -> Result<Envelope<StudyResult>, Problem> {
    if diagram != DiagramKind::Process {
        return Err(Problem::new(MsgCode::M034).because(ReasonCode::PointsOnlyProcess));
    }
    let [t, y, ..] = columns else { return Err(Problem::bad_request()) };
    let known = t.iter().chain(y).all(|v| v.is_finite()) && t.is_sorted();
    let basis = match steady {
        SteadyRef::Exact { value } if value.is_finite() => Steady::Exact(value),
        SteadyRef::Exact { .. } => return Err(Problem::bad_request()),
        SteadyRef::Tail => Steady::Tail,
    };
    if t.len() != y.len() || t.len() < 2 || !known {
        return Err(Problem::bad_request());
    }
    // Правая точка скачка — узел, левая — нет
    let nodes: Vec<bool> = (0..t.len()).map(|k| t.get(k + 1) != Some(&t[k])).collect();
    let curve = quality::Curve::with_nodes(t, y, &nodes).map_err(from_core)?;
    let width = match band {
        Band::Five => quality::Band::FIVE,
        Band::Two => quality::Band::TWO,
    };
    // Без начала опыта вершина могла остаться левее первой точки
    let basis = if t[0] == 0.0 { basis } else { Steady::Absent(Missing::NotOnCurve) };
    let q = step_quality(&curve, basis, width, None);
    let none = Err(Missing::NotOnCurve);
    let limits = SteadyState {
        output: if let Steady::Exact(v) = basis { Ok(v) } else { none },
        reference: none,
        error: none,
    };
    let mut panel =
        Panel { items: Vec::new(), marks: Vec::new(), guides: Vec::new(), notes: Vec::new() };
    let window = Range { from: t[0], to: t[t.len() - 1] };
    let words = Words { border: false, unit: true, cycle: None };
    panel.fill(&q, &limits, width, &|at| between_nodes(t, y, at), window, words);
    panel.tail(&q);
    let no_error = |id| absent(id, Problem::note(ReasonCode::PointsNoError));
    panel.items.retain(|i| i.id != IndicatorId::SteadyError);
    use IndicatorId as I;
    panel.items.extend([I::SteadyError, I::Integral1, I::Integral2].map(no_error));
    let group = IndicatorGroup { subject: Vec::new(), cycle: None, items: panel.items };
    Ok(done(StudyResult { indicators: vec![group], notes: panel.notes, ..StudyResult::default() }))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use serde_json::json;

    use super::*;

    /// Отмена после стольких опросов.
    struct After(AtomicUsize);
    impl Cancel for After {
        fn is_cancelled(&self) -> bool {
            self.0.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1)).is_err()
        }
    }

    #[derive(Default)]
    struct Log(Vec<Envelope<Chunk>>, usize);
    impl Sink for Log {
        fn begin(&mut self, _: Envelope<StudyResult>) {
            self.1 += 1;
        }
        fn progress(&mut self, _: u32, _: u32) {}
        fn chunk(&mut self, part: Envelope<Chunk>) {
            self.0.push(part);
        }
    }

    /// Кэш один на процесс: тесты, которые его чистят, идут по очереди.
    static ALONE: Mutex<()> = Mutex::new(());

    /// UC-07, τ = 2,15: реле, порядок N → R → W; g — случайные ступени.
    fn relay(resume: Option<&ProcessPath>) -> Envelope<JobRequest> {
        let one = |position: &str, kind: u32, params: &[&str]| json!({ "position": position, "type": kind, "params": params });
        let system = json!({
            "order": "N", "letters": { "A": "2.15" }, "randomSeed": 7,
            "elements": [
                one("W", 5, &["15", "0.02", "2.2", "1.5"]), one("R", 3, &["1", "A"]),
                one("H", 1, &["1"]), one("G", 1, &[]), one("N", 2, &["2.1", "1.8", "1.8", "0"]),
                one("f", 4, &["10", "9"]), one("g", 5, &["0.3", "0.1"]),
                one("v", 1, &[]), one("z", 1, &[]),
            ],
        });
        let mut study =
            json!({ "kind": "process", "from": "0", "to": "10", "second": "x", "band": "five" });
        if let Some(path) = resume {
            study["resume"] = serde_json::to_value(path).unwrap();
        }
        let calc =
            json!({ "mode": "main", "pade": 4, "step": "0.01", "digits": 5, "historyMb": 192 });
        let request = json!({ "system": system, "calc": calc, "study": study });
        Envelope::new(serde_json::from_value(request).unwrap())
    }

    fn done(resume: Option<&ProcessPath>) -> Envelope<StudyResult> {
        match crate::run(&relay(resume), &mut Log::default(), &()) {
            Outcome::Done(r) => r,
            other => panic!("{other:?}"),
        }
    }

    fn bits(r: &Envelope<StudyResult>) -> Vec<Vec<u64>> {
        r.columns.iter().map(|c| c.iter().map(|x| x.to_bits()).collect()).collect()
    }

    /// Стоп и «Продолжить» дают те же биты, что счёт без остановки; и после
    /// перезапуска служебного процесса — тоже (ADR-0003, раздел 5).
    #[test]
    fn stopped_and_resumed_is_the_same_curve() {
        let _alone = ALONE.lock();
        let whole = done(None);
        assert_eq!(whole.columns[0].last(), Some(&10.0));
        let path = whole.meta.path.clone().unwrap();
        assert_eq!((path.shifts, path.nodes, path.to.as_str()), (0, 2001, "10"));
        let mut stops = 0;
        for polls in [30, 400, 2500] {
            for lost in [false, true] {
                forget();
                let stop = After(AtomicUsize::new(polls));
                let Outcome::Cancelled(Some(part)) =
                    crate::run(&relay(None), &mut Log::default(), &stop)
                else {
                    continue;
                };
                stops += 1;
                let n = part.columns[0].len();
                // Остановить могли и проверку: кривая тогда уже вся
                assert!(n <= whole.columns[0].len() && !part.meta.complete);
                // Готовая часть — начало той же кривой
                for (a, b) in part.columns.iter().zip(&whole.columns) {
                    assert_eq!(a[..n - 1], b[..n - 1]);
                }
                let reasons =
                    part.meta.indicators[0].items.iter().map(|i| i.reason.clone().unwrap().reason);
                assert!(reasons.clone().all(|r| r == Some(ReasonCode::Interrupted)));
                let path = part.meta.path.unwrap();
                assert!(path.shifts == 0 && (1..2001).contains(&path.nodes), "{path:?}");
                if lost {
                    forget();
                }
                let mut log = Log::default();
                let Outcome::Done(rest) = crate::run(&relay(Some(&path)), &mut log, &()) else {
                    panic!()
                };
                assert_eq!(bits(&rest), bits(&whole), "{polls} {lost}");
                assert_eq!(rest.meta.indicators, whole.meta.indicators);
                assert_eq!(rest.meta.path, whole.meta.path);
                // Готовая часть приходит первым же куском: кривая не мигает
                let first = &log.0[0].meta.points[0];
                let shown = log.0[0].columns[first.x as usize].len();
                assert!(first.from == 0 && (lost || shown + 2 >= n), "{shown} из {n}");
            }
        }
        assert!(stops >= 4, "{stops}");
    }

    /// После конца окна «Продолжить» сдвигает его на ту же ширину: та же физика, что
    /// у одного длинного счёта; случайные ступени не начинаются заново (О-8).
    #[test]
    fn the_window_moves_on() {
        let _alone = ALONE.lock();
        forget();
        let first = done(None);
        let path = first.meta.path.clone().unwrap();
        let second = done(Some(&path));
        let t = &second.columns[0];
        assert_eq!((t[0], t[t.len() - 1]), (10.0, 20.0));
        let home = &second.meta.diagrams[0].home;
        assert_eq!((home.x.from, home.x.to), (10.0, 20.0));
        let path = second.meta.path.clone().unwrap();
        assert_eq!((path.shifts, path.nodes), (1, 2001));
        // Общий узел — один и тот же
        assert_eq!(second.columns[1][0], *first.columns[1].last().unwrap());
        let third = done(Some(&path));
        forget();
        // Кэша нет — путь проходится заново, биты те же
        let mut log = Log::default();
        let Outcome::Done(again) = crate::run(&relay(Some(&path)), &mut log, &()) else { panic!() };
        assert_eq!(bits(&again), bits(&third));
        assert_eq!(again.meta.indicators, third.meta.indicators);
        // В окно ушло только последнее окно
        assert!(log.1 == 1 && log.0.iter().all(|c| c.columns[0].iter().all(|&t| t >= 20.0)));
    }

    /// Кусков столько, чтобы видеть ход; вместе они — начало готовой кривой.
    #[test]
    fn chunks_build_the_same_curve() {
        let _alone = ALONE.lock();
        forget();
        let mut log = Log::default();
        let Outcome::Done(whole) = crate::run(&relay(None), &mut log, &()) else { panic!() };
        assert!((10..=25).contains(&log.0.len()), "{}", log.0.len());
        for (i, curve) in whole.meta.diagrams[0].curves.iter().enumerate() {
            let (mut t, mut y): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
            let mut jumps = Vec::new();
            for part in &log.0 {
                let p = &part.meta.points[i];
                assert_eq!((p.curve.as_str(), p.from as usize), (curve.id.as_str(), t.len()));
                t.extend(&part.columns[p.x as usize]);
                y.extend(&part.columns[p.y as usize]);
                jumps.extend(p.jumps.clone());
            }
            let n = t.len();
            assert!(n > 1500, "{n}");
            assert_eq!(t, whole.columns[curve.x as usize][..n]);
            assert_eq!(y, whole.columns[curve.y as usize][..n]);
            let own = curve.jumps.iter().filter(|j| (j.at as usize) + 1 < n).copied();
            assert_eq!(jumps, own.collect::<Vec<_>>());
            assert!(!jumps.is_empty(), "{}", curve.id);
        }
    }

    /// Чужое состояние не берётся: другой режим и другая вторая кривая — другой счёт,
    /// хотя путь тот же.
    #[test]
    fn a_state_belongs_to_its_request() {
        let _alone = ALONE.lock();
        let first = done(None);
        let path = first.meta.path.clone().unwrap();
        for change in ["mode", "second"] {
            let mut own = relay(Some(&path));
            match &mut own.meta.study {
                crate::request::Study::Process { second, .. } if change == "second" => {
                    *second = Some(Signal::U);
                }
                _ => own.meta.calc.mode = CalcMode::Compat11,
            }
            let ask = |own: &Envelope<JobRequest>| match crate::run(own, &mut Log::default(), &()) {
                Outcome::Done(r) => r,
                other => panic!("{other:?}"),
            };
            forget();
            let wanted = ask(&own);
            forget();
            done(None);
            let got = ask(&own);
            assert_eq!(bits(&got), bits(&wanted), "{change}");
            assert_eq!(got.meta, wanted.meta, "{change}");
        }
    }

    #[test]
    fn the_cache_is_bounded_in_bytes() {
        let part = KEPT_BYTES / 3;
        assert_eq!(fitting([1; 9].into_iter()), KEPT);
        assert_eq!(fitting([part; 4].into_iter()), 3);
        // Одно слишком большое не хранится вовсе и не мешает прежним выпасть
        assert_eq!(fitting([KEPT_BYTES + 1, 1].into_iter()), 0);
        assert_eq!(fitting([1, KEPT_BYTES, 1].into_iter()), 1);
    }

    #[test]
    fn old_states_leave_the_cache() {
        let _alone = ALONE.lock();
        forget();
        for a in 1..=6 {
            let mut r = relay(None);
            r.meta.system.letters.a = Some(a.to_string());
            let _ = crate::run(&r, &mut Log::default(), &());
        }
        let states = STATES.lock().unwrap();
        let left: Vec<_> =
            states.iter().map(|(k, _)| k.system.letters.a.clone().unwrap()).collect();
        assert_eq!(left, ["3", "4", "5", "6"]);
    }
}
