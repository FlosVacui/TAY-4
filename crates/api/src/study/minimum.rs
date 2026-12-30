//! Поиск минимума: перебор A × B, лучшие варианты, кривые e(t) (FR-MIN-001…012,
//! `g_minimum.md`). Считает `control::minimum`; здесь — запрос, ход счёта и слова.
//!
//! Итог не зависит ни от числа потоков, ни от остановок: прерванный перебор лежит в
//! кэше, и тот же запрос досчитывает остаток. Кэша нет — счёт с начала, биты те же.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tay4_control::calc::STEPS;
use tay4_control::minimum::table::{Remark, remarks};
use tay4_control::minimum::{
    Best, Limits, Range as Field, Refusal, Report, Request, Scores, Search, SearchError, Skip,
    Variant as Evaluated, Watch,
};
use tay4_control::process::curve::JumpNode as Node;
use tay4_control::process::{Curve as Track, Halt, Sensitivity};
use tay4_control::slider::shortest_text;
use tay4_control::{BlockOrder, CalcParams, Letter, NumberText};
use tay4_core::grid::LOCUS_LAST;

use super::plot::{Columns, axis, curve, fitted, number_text};
use super::roots::{five, item};
use super::routh::steps;
use super::{Task, subject};
use crate::Envelope;
use crate::diagram::{
    Curve, CurveRole, Diagram, DiagramKind, Frame, Jump, JumpNode, Quantity, Range, Scale, Subject,
    Viewport, Zoom,
};
use crate::number::Unit;
use crate::problem::{MsgCode, Place, Problem, ReasonCode, Severity};
use crate::reply::{
    Cell, CellCode, Chunk, ColumnSpec, IndicatorGroup, IndicatorId, IndicatorSource, Row,
    StudyResult, Table, TableKind,
};
use crate::request::{CalcMode, JobRequest, StepGrid, SystemInput};
use crate::run::{Outcome, Sink};
use crate::system::{NodeError, loop_reason};
use crate::translate::{doubtful_best, doubtful_variant};

/// Что просили.
pub(super) struct Wish<'a> {
    pub(super) a: &'a StepGrid,
    pub(super) b: Option<&'a StepGrid>,
    pub(super) settling: &'a str,
    /// Вариант, чью кривую показать вместе с лучшими.
    pub(super) show: Option<u32>,
}

/// Поиск минимума. FR-MIN-003…012.
pub(super) fn minimum(
    task: &Task<'_>,
    request: &JobRequest,
    wish: &Wish<'_>,
    sink: &mut dyn Sink,
) -> Outcome {
    let key = Key::new(request, wish);
    let mut run = match recall(&key).map_or_else(|| begin(task, wish), Ok) {
        Ok(run) => run,
        Err(problem) => return Outcome::Failed(problem, None),
    };
    let total = run.total();
    sink.begin(frame(task));
    let finished = {
        let follow =
            Follow { shown: Mutex::new((&mut run.shown, sink)), told: AtomicU32::new(0), total };
        follow.resume();
        run.search.run(task.cancel, &follow)
    };
    let asked = if finished { wish.show.map(|n| ask(task, &run, n)) } else { None };
    // Отмена пришла уже после перебора: итог готов, не хватает только кривой
    if matches!(asked, Some(Err(Asked::Cancelled))) {
        let outcome = Outcome::Cancelled(Some(answer(task, wish, &run, None, false)));
        keep(key, run);
        return outcome;
    }
    let asked = asked.and_then(Result::ok);
    let outcome = finish(task, wish, &run, asked.as_ref(), finished);
    keep(key, run);
    outcome
}

/// Чем кончился перебор. М-G-009, FR-MIN-009, FR-MIN-012.
fn finish(
    task: &Task<'_>,
    wish: &Wish<'_>,
    run: &Run,
    asked: Option<&Picked>,
    finished: bool,
) -> Outcome {
    let report = run.search.report();
    let part = || answer(task, wish, run, None, false);
    if let Some((number, error)) = &report.failure {
        let place = letters_of(task, node(wish, *number, report.last_index[0]));
        return Outcome::Failed(failure(error, place), Some(part()));
    }
    if !finished {
        // Ни одного варианта — показывать нечего: прежний ответ остаётся
        return Outcome::Cancelled((report.count > 0).then(part));
    }
    if report.count == 0 {
        return Outcome::Failed(nothing(&report), Some(part()));
    }
    Outcome::Done(answer(task, wish, run, asked, true))
}

/// Значения A и B варианта с номером обхода `number`: внутренний цикл — по A.
fn node(wish: &Wish<'_>, number: u64, last_a: usize) -> [f64; 2] {
    let row = last_a as u64 + 1;
    // Оба не больше 10 000
    let index = [(number % row) as usize, (number / row) as usize];
    [(Some(wish.a), index[0]), (wish.b, index[1])].map(|(grid, i)| {
        let value = || steps(grid?, LOCUS_LAST).ok()?.node(i).ok();
        value().unwrap_or(f64::NAN)
    })
}

fn failure(error: &SearchError, place: Vec<Subject>) -> Problem {
    match error {
        SearchError::Build(e) => NodeError::Build(e.clone(), place).problem(),
        SearchError::DelayTooLong => Problem::new(MsgCode::M014),
        _ => Problem::internal(),
    }
}

/// Таблицы нет: не посчитан ни один вариант.
fn nothing(report: &Report) -> Problem {
    match report.message() {
        "MSG-011" => {
            let problem = Problem::new(MsgCode::M011);
            report.loop_reason().map_or(problem.clone(), |r| problem.because(loop_reason(r)))
        }
        "MSG-072" => Problem::new(MsgCode::M072),
        _ => Problem::new(MsgCode::M015),
    }
}

// --------------------------------------------------------------------- начало

fn number(text: &str, field: &str) -> Result<NumberText, Problem> {
    let place = Place { field: Some(field.into()), ..Place::default() };
    NumberText::parse(text).map_err(|_| Problem::bad_request().at(place))
}

fn field(grid: Option<&StepGrid>, letter: &str) -> Result<Field, Problem> {
    let Some(g) = grid else { return Ok(Field::default()) };
    let one = |text, part| number(text, &format!("{letter}.{part}"));
    Ok(Field { from: one(&g.from, "from")?, to: one(&g.to, "to")?, step: one(&g.step, "step")? })
}

/// Режим и шаг. Перебор знает пять шагов меню 1.1 (FR-INP-018); другой шаг —
/// отказ, а не молчаливая замена.
fn calc(task: &Task<'_>) -> Result<CalcParams, Problem> {
    let mut params = CalcParams::default();
    params.set_mode(task.mode.into());
    let wanted = number(&task.step, "step")?.number().value();
    let same = |text: &&&str| text.parse::<f64>() == Ok(wanted);
    let step = STEPS.iter().find(same).is_some_and(|text| params.set_step(text));
    if !step {
        return Err(Problem::new(MsgCode::M034).because(ReasonCode::SearchStep));
    }
    if !params.set_pade(task.pade) {
        return Err(Problem::internal());
    }
    Ok(params)
}

fn begin(task: &Task<'_>, wish: &Wish<'_>) -> Result<Run, Problem> {
    let settling = match wish.settling {
        "" => NumberText::default(),
        text => number(text, "settling")?,
    };
    let request = Request {
        variant: &task.variant,
        params: &calc(task)?,
        order: BlockOrder::default(),
        a: &field(Some(wish.a), "a")?,
        b: &field(wish.b, "b")?,
        settling: &settling,
        curves: true,
        limits: Limits::default(),
    };
    let search = Search::new(&request).map_err(|e| match e {
        Refusal::NoLetters => Problem::new(MsgCode::M006),
        Refusal::NoSettlingTime => {
            Problem::new(MsgCode::M015).because(ReasonCode::SettlingRequired)
        }
        Refusal::NegativeSettlingTime => {
            Problem::bad_request().at(Place { field: Some("settling".into()), ..Place::default() })
        }
    })?;
    Ok(Run { search, shown: BTreeMap::new() })
}

// ------------------------------------------------------------------------ кэш

/// Перебор и кривые, которые уже показаны.
#[derive(Clone)]
struct Run {
    search: Search,
    /// Прореженные кривые по номеру варианта.
    shown: Shown,
}

type Shown = BTreeMap<u64, Thin>;

impl Run {
    fn total(&self) -> u32 {
        // вариантов не больше 10 001²
        self.search.total() as u32
    }
}

/// Всё, от чего зависит итог. Значения A и B перебор берёт из диапазонов, а не из
/// схемы, поэтому «Принять» его не отменяет.
#[derive(Clone, PartialEq)]
struct Key {
    system: SystemInput,
    calc: (CalcMode, u32, String),
    a: StepGrid,
    b: Option<StepGrid>,
    settling: String,
}

impl Key {
    fn new(request: &JobRequest, wish: &Wish<'_>) -> Self {
        let mut system = request.system.clone();
        (system.letters.a, system.letters.b) = (None, None);
        let c = &request.calc;
        Self {
            system,
            calc: (c.mode, c.pade, c.step.clone()),
            a: wish.a.clone(),
            b: wish.b.cloned(),
            settling: wish.settling.to_owned(),
        }
    }
}

/// Переборы: прерванные ждут продолжения, готовые — просьбы о кривой. Кривые одного
/// занимают до 4 МБ.
static RUNS: Mutex<Vec<(Key, Run)>> = Mutex::new(Vec::new());
const KEPT: usize = 4;

fn runs() -> MutexGuard<'static, Vec<(Key, Run)>> {
    RUNS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn keep(key: Key, run: Run) {
    let mut all = runs();
    all.retain(|(k, _)| *k != key);
    all.push((key, run));
    let extra = all.len().saturating_sub(KEPT);
    all.drain(..extra);
}

fn recall(key: &Key) -> Option<Run> {
    let mut all = runs();
    let at = all.iter().position(|(k, _)| k == key)?;
    Some(all.remove(at).1)
}

// ----------------------------------------------------------------- ход счёта

/// Точек у кривой фона, не считая скачков: на графике их сотни, и дробь мельче
/// точки экрана не видна. У лучших и у выбранной кривой точки все.
const THIN: usize = 400;

/// Кривая варианта: точки и скачки.
#[derive(Clone, Debug, PartialEq)]
struct Thin {
    letters: [f64; 2],
    index: [usize; 2],
    t: Vec<f64>,
    e: Vec<f64>,
    jumps: Vec<Jump>,
}

impl Thin {
    /// Каждая k-я точка, обе стороны каждого скачка и конец.
    fn new(variant: &Evaluated, track: &Track, most: usize) -> Self {
        let n = track.t.len();
        let every = n.div_ceil(most).max(1);
        let y = track.column(0);
        let mut side = vec![false; n];
        for j in &track.jumps {
            side[j.at] = true;
            side[j.at + 1] = true;
        }
        let kept: Vec<usize> =
            (0..n).filter(|&i| i % every == 0 || i + 1 == n || side[i]).collect();
        let jumps = track.jumps.iter().map(|j| Jump {
            // точек не больше десяти тысяч
            at: kept.partition_point(|&i| i < j.at) as u32,
            node: if j.node == Node::Right { JumpNode::Right } else { JumpNode::None },
        });
        Self {
            letters: variant.letters,
            index: variant.index,
            t: kept.iter().map(|&i| track.t[i]).collect(),
            e: kept.iter().map(|&i| y[i]).collect(),
            jumps: jumps.collect(),
        }
    }
}

/// Кто следит за перебором: сюда приходят варианты из всех потоков счёта.
struct Follow<'a> {
    shown: Mutex<(&'a mut Shown, &'a mut dyn Sink)>,
    /// Наибольшее из сказанных чисел: потоки приходят сюда не по порядку счёта, а ход
    /// назад не идёт.
    told: AtomicU32,
    total: u32,
}

impl Follow<'_> {
    /// Посчитанное до остановки — снова на экран.
    fn resume(&self) {
        let (shown, sink) = &mut *self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        for (number, thin) in shown.iter() {
            sink.chunk(piece(*number, thin));
        }
    }
}

impl Watch for Follow<'_> {
    fn prepared(&self, _: u64) {
        // Кривых ещё нет, но счёт идёт
        let (_, sink) = &mut *self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        sink.progress(0, self.total);
    }

    fn variant(&self, variant: Evaluated, done: u64) {
        let thin = variant.curve.as_ref().map(|track| Thin::new(&variant, track, THIN));
        let (shown, sink) = &mut *self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(thin) = thin {
            sink.chunk(piece(variant.number, &thin));
            shown.insert(variant.number, thin);
        }
        // готово не больше, чем всего
        let done = self.told.fetch_max(done as u32, Ordering::Relaxed).max(done as u32);
        sink.progress(done, self.total);
    }
}

fn background(number: u64, thin: &Thin, c: &mut Columns) -> Curve {
    let (t, e) = (c.add(thin.t.clone()), c.add(thin.e.clone()));
    let id = format!("variant-{number}");
    Curve { jumps: thin.jumps.clone(), ..curve(&id, CurveRole::Branch, t, e) }
}

/// Кривая одного варианта куском. Подписи у неё нет до конца счёта: буквы ставит
/// итог.
fn piece(number: u64, thin: &Thin) -> Envelope<Chunk> {
    let mut c = Columns::default();
    let curves = vec![background(number, thin, &mut c)];
    let to = thin.t.last().copied().unwrap_or(1.0);
    let x = Range { from: 0.0, to };
    let home = (to > 0.0).then(|| Viewport { x, y: vec![FIELD] });
    let meta = Chunk { curves, home, ..Chunk::default() };
    Envelope { meta, columns: c.0, blobs: Vec::new() }
}

/// Поле e по ходу счёта: −2…3, как в 1.1. М-G-010.
const FIELD: Range = Range { from: -2.0, to: 3.0 };

fn diagram(curves: Vec<Curve>, home: Viewport) -> Diagram {
    Diagram {
        kind: DiagramKind::MinimumError,
        frame: Frame::Plain,
        x: axis(Quantity::Time, Unit::S),
        y: vec![axis(Quantity::Error, Unit::None)],
        curves,
        marks: Vec::new(),
        guides: Vec::new(),
        home,
        zoom: Zoom::Process,
    }
}

fn frame(task: &Task<'_>) -> Envelope<StudyResult> {
    let home = Viewport { x: Range { from: 0.0, to: 10.0 }, y: vec![FIELD] };
    let meta = StudyResult {
        diagrams: vec![diagram(Vec::new(), home)],
        subject: others(task),
        ..StudyResult::default()
    };
    Envelope::new(meta)
}

// ----------------------------------------------------------------------- итог

/// C и D: перебор их не меняет, значения — из схемы. FR-MIN-011.
fn others(task: &Task<'_>) -> Vec<Subject> {
    super::process::subjects(task)
        .into_iter()
        .filter(|s| matches!(s.letter, crate::diagram::Letter::C | crate::diagram::Letter::D))
        .collect()
}

/// A и B варианта точным текстом; буквы, которой в схеме нет, нет и здесь.
fn letters_of(task: &Task<'_>, letters: [f64; 2]) -> Vec<Subject> {
    let used = task.variant.letter_use().ab;
    [(Letter::A, 1), (Letter::B, 2)]
        .into_iter()
        .zip(letters)
        .filter(|((_, bit), x)| used & bit != 0 && x.is_finite())
        .map(|((letter, _), x)| subject(letter, &shortest_text(x)))
        .collect()
}

/// Выбранный по номеру вариант и до какого момента его кривая гарантирована.
type Picked = (Evaluated, Option<Sensitivity>);

/// Почему кривой выбранного варианта нет.
enum Asked {
    Cancelled,
    Unknown,
}

/// Посчитать кривую выбранного варианта: те же биты, что в переборе. М-G-010.
fn ask(task: &Task<'_>, run: &Run, number: u32) -> Result<Picked, Asked> {
    use tay4_control::minimum::CurveError;
    run.search.curve(number.into(), task.cancel).map_err(|e| match e {
        CurveError::Cancelled => Asked::Cancelled,
        CurveError::NotReady => Asked::Unknown,
    })
}

fn answer(
    task: &Task<'_>,
    wish: &Wish<'_>,
    run: &Run,
    asked: Option<&Picked>,
    complete: bool,
) -> Envelope<StudyResult> {
    let report = run.search.report();
    let mut c = Columns::default();
    let mut curves = Vec::new();
    let best = distinct(&report);
    // Вариант после ошибки сборки в итог не входит, хотя кривая у него уже была
    let end = report.failure.as_ref().map_or(u64::MAX, |f| f.0);
    let front =
        |n: u64| best.iter().any(|b| b.0.number == n) || asked.is_some_and(|(v, _)| v.number == n);
    // Рисуются с конца: лучшие — поверх остальных
    let tracks = run.search.best_curves();
    for (b, criteria) in &best {
        // У варианта, лучшего сразу по двум критериям, кривая одна
        let Some(track) = criteria.iter().find_map(|&k| tracks[k]) else { continue };
        let names: String = criteria.iter().map(|k| char::from(b'1' + *k as u8)).collect();
        let id = format!("best-{names}");
        curves.push(front_curve(task, &id, CurveRole::Main, b.letters, track, &mut c));
    }
    if let Some((v, _)) = asked
        && let Some(track) = &v.curve
        && !best.iter().any(|b| b.0.number == v.number)
    {
        curves.push(front_curve(task, "asked", CurveRole::Second, v.letters, track, &mut c));
    }
    for (&number, thin) in run.shown.range(..end).filter(|(n, _)| !front(**n)) {
        let own = letters_of(task, thin.letters);
        curves.push(Curve { subject: own, ..background(number, thin, &mut c) });
    }
    let to = report.horizons.map_or(1.0, |h| h[1]);
    let x = Range { from: 0.0, to };
    let y = fitted(&curves, &c, 1, Scale::Linear).y;
    // Ни одной кривой — и диаграммы нет: пустое поле читалось бы как ответ
    let diagrams =
        if curves.is_empty() { Vec::new() } else { vec![diagram(curves, Viewport { x, y })] };
    let mut notes = progress_notes(&report, complete);
    notes.extend(report_notes(task, &report));
    if let Some(note) = asked_note(task, wish, run, asked, complete) {
        notes.push(note);
    }
    // О лучшем по критерию уже сказано
    if let (Some(number), Some((v, Some(s)))) = (wish.show, asked)
        && v.outcome.is_ok()
        && !best.iter().any(|b| b.0.number == v.number)
    {
        notes.push(doubtful_variant(number, s));
    }
    let meta = StudyResult {
        diagrams,
        tables: if report.count > 0 { vec![table(task, &report)] } else { Vec::new() },
        indicators: best.iter().map(|(b, _)| indicators(task, b)).collect(),
        notes,
        subject: others(task),
        complete,
        ..StudyResult::default()
    };
    Envelope { meta, columns: c.0, blobs: Vec::new() }
}

fn front_curve(
    task: &Task<'_>,
    id: &str,
    role: CurveRole,
    letters: [f64; 2],
    track: &Track,
    c: &mut Columns,
) -> Curve {
    let (t, e) = (c.add(track.t.clone()), c.add(track.column(0).to_vec()));
    let jumps = track.jumps.iter().map(|j| Jump {
        // точек не больше нескольких сотен тысяч
        at: j.at as u32,
        node: if j.node == Node::Right { JumpNode::Right } else { JumpNode::None },
    });
    Curve { jumps: jumps.collect(), subject: letters_of(task, letters), ..curve(id, role, t, e) }
}

/// Лучшие варианты без повторов и критерии, по которым каждый лучший.
fn distinct(report: &Report) -> Vec<(&Best, Vec<usize>)> {
    let mut out: Vec<(&Best, Vec<usize>)> = Vec::new();
    for (k, best) in report.best.iter().take(report.criteria).enumerate() {
        let Some(best) = best else { continue };
        match out.iter_mut().find(|(b, _)| b.number == best.number) {
            Some((_, criteria)) => criteria.push(k),
            None => out.push((best, vec![k])),
        }
    }
    out
}

/// Таблица: по строке на критерий, наименьшее значение помечено. Номер варианта — тот
/// же, что в замечаниях и в поле «Вариант №». FR-MIN-011.
fn table(task: &Task<'_>, report: &Report) -> Table {
    let column = |quantity, unit| ColumnSpec { quantity, unit, value: None, subject: Vec::new() };
    let used = task.variant.letter_use().ab;
    let mut columns =
        vec![column(Quantity::Criterion, Unit::None), column(Quantity::Variant, Unit::None)];
    for (bit, quantity) in [(1, Quantity::LetterA), (2, Quantity::LetterB)] {
        if used & bit != 0 {
            columns.push(column(quantity, Unit::None));
        }
    }
    columns.extend([
        column(Quantity::Integral1, Unit::None),
        column(Quantity::Integral2, Unit::None),
        column(Quantity::SettlingTime, Unit::S),
    ]);
    let plain = |value| Cell::Value { value, code: None, near: None };
    let row = |(k, best): (usize, &Best)| {
        let whole = |n: f64| plain(crate::number::Value::fixed(n, Unit::None, 0));
        let mut cells = vec![whole(k as f64 + 1.0), whole(best.number as f64)];
        for (bit, x) in [1, 2].into_iter().zip(best.letters) {
            if used & bit != 0 {
                cells.push(plain(task.number(x)));
            }
        }
        for (i, x) in best.scores.values.into_iter().enumerate() {
            let value = task.number(x);
            cells.push(Cell::Value { value, code: (i == k).then_some(CellCode::Best), near: None });
        }
        Row { cells, subject: letters_of(task, best.letters) }
    };
    let best = report.best.iter().take(report.criteria).enumerate();
    Table {
        kind: TableKind::Minimum,
        columns,
        rows: best.filter_map(|(k, b)| b.as_ref().map(|b| row((k, b)))).collect(),
        preamble: others(task),
    }
}

/// I₁ и I₂ лучшего варианта рядом с его кривой.
fn indicators(task: &Task<'_>, best: &Best) -> IndicatorGroup {
    let Scores { values: [first, second, _], .. } = best.scores;
    let source = Some(match task.mode {
        CalcMode::Main => IndicatorSource::States,
        CalcMode::Compat11 => IndicatorSource::Archive,
    });
    // Число остаётся: по нему выбран вариант. Но оно с пометкой
    let reason = best.sensitivity.map(|_| Problem::note(ReasonCode::CurveUnreliable));
    let one = |id, x| crate::reply::Indicator {
        source,
        reason: reason.clone(),
        ..item(id, five(x, Unit::None))
    };
    IndicatorGroup {
        subject: letters_of(task, best.letters),
        cycle: None,
        items: vec![one(IndicatorId::Integral1, first), one(IndicatorId::Integral2, second)],
    }
}

// ---------------------------------------------------------------------- слова

fn count(reason: ReasonCode, n: u64) -> Problem {
    // не больше 10 001² вариантов
    Problem::note(reason).count("count", n as usize)
}

/// Сколько посчитано и на чём остановились.
fn progress_notes(report: &Report, complete: bool) -> Vec<Problem> {
    let mut notes = vec![
        count(ReasonCode::VariantsCounted, report.count).count("total", report.total as usize),
    ];
    if let (false, Some([i, j])) = (complete, report.last_done) {
        notes.push(Problem::note(ReasonCode::SearchStoppedAt).count("a", i).count("b", j));
    }
    notes
}

/// Строки рядом с таблицей: пропуски, отрезок, края диапазона. М-G-011, М-G-008.
fn report_notes(task: &Task<'_>, report: &Report) -> Vec<Problem> {
    let warn = |p: Problem| p.severity(Severity::Warning);
    let mut notes = Vec::new();
    for remark in remarks(report) {
        match remark {
            Remark::Skipped { unstable, degenerate, uncounted } => {
                let total = unstable + degenerate + uncounted;
                notes.push(
                    count(ReasonCode::VariantsSkipped, total)
                        .count("unstable", unstable as usize)
                        .count("degenerate", degenerate as usize)
                        .count("uncounted", uncounted as usize),
                );
                let own = report.skipped.iter().filter(|s| s.reason.is_uncounted());
                notes.extend(own.map(|s| count(skipped(s.reason), s.count)));
            }
            Remark::OnlyAmongCounted => {
                notes.push(warn(Problem::note(ReasonCode::OnlyAmongCounted)));
            }
            Remark::TryCompat => notes.push(Problem::note(ReasonCode::SearchTryCompat)),
            // Отрезок упёрся в предел: «его задал самый медленный» — уже неправда
            Remark::CommonHorizon(slowest) if let Some(letters) = report.cut => {
                notes.push(
                    Problem::note(ReasonCode::LongestHorizon)
                        .text("to", number_text(slowest.horizon, 5))
                        .at(at_node(letters_of(task, letters))),
                );
            }
            Remark::CommonHorizon(slowest) => {
                notes.push(
                    Problem::note(ReasonCode::CommonHorizon)
                        .text("to", number_text(slowest.horizon, 5))
                        .at(at_node(letters_of(task, slowest.letters))),
                );
            }
            Remark::OwnHorizons => notes.push(warn(Problem::note(ReasonCode::OwnHorizons))),
        }
    }
    let criteria = ["first", "second", "settling"].into_iter().zip(report.best);
    let best: Vec<_> = criteria.filter_map(|(name, b)| Some((name, b?))).collect();
    for (q, name) in ["A", "B"].into_iter().enumerate() {
        let at: Vec<_> = best.iter().filter(|(_, b)| b.edge[q].is_some()).map(|b| b.0).collect();
        // Все на краю — одна строка вместо трёх
        let said = if at.len() == best.len() && at.len() > 1 { vec!["all"] } else { at };
        notes.extend(said.into_iter().map(|criterion| {
            Problem::note(ReasonCode::BestAtEdge).text("criterion", criterion).text("name", name)
        }));
    }
    notes.extend(doubtful_best(report));
    for (criterion, best) in best {
        if let Some(rival) = best.rival.filter(|r| r.close) {
            let note = Problem::note(ReasonCode::BestIsClose).text("criterion", criterion);
            notes.push(note.count("number", rival.number as usize));
        }
    }
    let tally = report.notes;
    for (reason, n) in [
        (ReasonCode::VariantsStepUnchecked, tally.step_unchecked),
        (ReasonCode::VariantsShortPulse, tally.short_pulses),
        (ReasonCode::VariantsRounding, tally.rounding),
    ] {
        if n > 0 {
            notes.push(warn(count(reason, n)));
        }
    }
    if let Some(curves) = report.curves.filter(|c| c.every > 1 || c.given < report.count) {
        notes.push(
            count(ReasonCode::CurvesShown, curves.given).count("total", report.count as usize),
        );
    }
    notes
}

/// Место на сетке: при каких A и B.
fn at_node(node: Vec<Subject>) -> Place {
    Place { node: Some(node), ..Place::default() }
}

/// Почему вариант не посчитан, словами. М-G-009.
fn skipped(reason: Skip) -> ReasonCode {
    match reason {
        Skip::OnThreshold => ReasonCode::SkipOnThreshold,
        Skip::NoRoots => ReasonCode::SkipNoRoots,
        Skip::NodeOutOfRange => ReasonCode::SkipOutOfRange,
        Skip::DegenerateLoop(_) => ReasonCode::SkipNonlinearLoop,
        Skip::DelayBelowStep => ReasonCode::SkipDelayBelowStep,
        Skip::Process(halt) => match halt {
            Halt::StepBudget => ReasonCode::SkipStepLimit,
            Halt::Memory => ReasonCode::SkipMemory,
            Halt::StepAccuracy => ReasonCode::SkipStepAccuracy,
            Halt::Event => ReasonCode::SkipEvent,
            Halt::Switches => ReasonCode::SkipSwitches,
            Halt::Sliding => ReasonCode::SkipSliding,
            Halt::Rk4Unstable => ReasonCode::SkipUnstableStep,
            Halt::NotFinite | Halt::Overflow => ReasonCode::SkipOverflow,
        },
        // Неустойчивые сюда не попадают, а перечисление ядра открыто
        _ => ReasonCode::SkipOther,
    }
}

/// Что с кривой, которую просили.
fn asked_note(
    task: &Task<'_>,
    wish: &Wish<'_>,
    run: &Run,
    asked: Option<&Picked>,
    complete: bool,
) -> Option<Problem> {
    let number = wish.show.filter(|_| complete)?;
    let Some((v, _)) = asked else {
        let last = run.total().saturating_sub(1) as usize;
        return Some(
            Problem::note(ReasonCode::NoSuchVariant)
                .count("number", number as usize)
                .count("last", last),
        );
    };
    let place =
        |p: Problem| p.count("number", number as usize).at(at_node(letters_of(task, v.letters)));
    match &v.outcome {
        Ok(scores) => {
            let [first, second, settling] = scores.values.map(|x| number_text(x, 5));
            let note = place(Problem::note(ReasonCode::VariantShown));
            Some(note.text("first", first).text("second", second).text("settling", settling))
        }
        Err(reason) if reason.is_unstable() => {
            Some(place(Problem::note(ReasonCode::VariantUnstable)))
        }
        Err(_) => Some(place(Problem::note(ReasonCode::VariantUncounted))),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use serde_json::json;
    use tay4_core::cancel::Cancel;

    use super::*;

    struct After(AtomicUsize);
    impl Cancel for After {
        fn is_cancelled(&self) -> bool {
            self.0.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1)).is_err()
        }
    }

    #[derive(Default)]
    struct Log {
        curves: Vec<String>,
        progress: Vec<(u32, u32)>,
    }
    impl Sink for Log {
        fn begin(&mut self, _: Envelope<StudyResult>) {}
        fn progress(&mut self, done: u32, total: u32) {
            self.progress.push((done, total));
        }
        fn chunk(&mut self, part: Envelope<Chunk>) {
            self.curves.extend(part.meta.curves.into_iter().map(|c| c.id));
        }
    }

    /// Просит остановиться, когда готово столько вариантов.
    struct Until<'a> {
        ready: u32,
        stop: &'a AtomicBool,
    }
    impl Sink for Until<'_> {
        fn begin(&mut self, _: Envelope<StudyResult>) {}
        fn progress(&mut self, done: u32, _: u32) {
            if done >= self.ready {
                self.stop.store(true, Ordering::Relaxed);
            }
        }
        fn chunk(&mut self, _: Envelope<Chunk>) {}
    }

    /// Кэш один на процесс: тесты, которые его чистят, идут по очереди.
    static ALONE: Mutex<()> = Mutex::new(());

    /// W = A/((p + 1)(Bp + 1)) с реле: сетка 7 × 3, tрег задано.
    fn job(show: Option<u32>) -> Envelope<JobRequest> {
        let one = |position: &str, kind: u32, params: &[&str]| json!({ "position": position, "type": kind, "params": params });
        let system = json!({
            "order": "R", "letters": { "A": "1", "B": "1" }, "randomSeed": 3,
            "elements": [
                one("W", 5, &["A", "0", "1", "B"]), one("R", 1, &["1"]), one("H", 1, &["1"]),
                one("G", 1, &[]), one("N", 2, &["2.1", "0.2", "0.2", "0"]), one("f", 1, &["1"]),
                one("g", 5, &["0.3", "0.1"]), one("v", 1, &[]), one("z", 1, &[]),
            ],
        });
        let grid =
            |from: &str, to: &str, step: &str| json!({ "from": from, "to": to, "step": step });
        let mut study = json!({
            "kind": "minimum", "a": grid("1", "4", "0.5"), "b": grid("0.5", "1.5", "0.5"),
            "settling": "4",
        });
        if let Some(n) = show {
            study["show"] = n.into();
        }
        let calc =
            json!({ "mode": "main", "pade": 4, "step": "0.025", "digits": 5, "historyMb": 192 });
        let request = json!({ "system": system, "calc": calc, "study": study });
        Envelope::new(serde_json::from_value(request).unwrap())
    }

    fn done(show: Option<u32>) -> Envelope<StudyResult> {
        match crate::run(&job(show), &mut Log::default(), &()) {
            Outcome::Done(r) => r,
            other => panic!("{other:?}"),
        }
    }

    /// Стоп и повторный запрос дают то же, что счёт без остановки, — и из кэша, и
    /// без него. Посчитанное заново не считается.
    #[test]
    fn stopped_and_continued_is_the_same_answer() {
        let _alone = ALONE.lock();
        runs().clear();
        let whole = done(None);
        assert_eq!(whole.meta.diagrams[0].curves.len(), 21);
        let mut parts = 0;
        for ready in [2, 7, 15] {
            for lost in [false, true] {
                runs().clear();
                // Стоп — по числу готовых вариантов: опросы отмены зависят от потоков
                let stop = AtomicBool::new(false);
                let end = crate::run(&job(None), &mut Until { ready, stop: &stop }, &stop);
                let Outcome::Cancelled(part) = end else { continue };
                if let Some(part) = &part {
                    parts += 1;
                    assert!(!part.meta.complete && part.meta.tables[0].rows.len() == 2);
                    let last = part.meta.notes[1].reason;
                    assert_eq!(last, Some(ReasonCode::SearchStoppedAt));
                }
                let before = part.map_or(0, |p| p.meta.diagrams[0].curves.len());
                if lost {
                    runs().clear();
                }
                let mut log = Log::default();
                let Outcome::Done(rest) = crate::run(&job(None), &mut log, &()) else { panic!() };
                assert_eq!(rest, whole, "{ready} {lost}");
                // Из кэша досчитывается только остаток, а кривые приходят все
                assert_eq!(log.curves.len(), 21);
                let steps = log.progress.len();
                assert!(if lost { steps == 21 } else { steps <= 21 - before }, "{steps} {before}");
                assert!(log.progress.is_sorted(), "ход не идёт назад: {:?}", log.progress);
                assert_eq!(log.progress.last(), Some(&(21, 21)));
            }
        }
        assert!(parts >= 3, "{parts}");
    }

    /// Просьба о кривой готового перебора ничего не пересчитывает.
    #[test]
    fn a_curve_of_a_finished_search_is_cheap() {
        let _alone = ALONE.lock();
        runs().clear();
        let whole = done(None);
        let mut log = Log::default();
        let Outcome::Done(r) = crate::run(&job(Some(5)), &mut log, &()) else { panic!() };
        assert!(log.progress.is_empty());
        // И «Принять» — тоже: значения букв схемы в ключ не входят
        let mut accepted = job(None);
        accepted.meta.system.letters.a = Some("3".into());
        assert_eq!(crate::run(&accepted, &mut log, &()), Outcome::Done(whole.clone()));
        assert!(log.progress.is_empty());
        assert_eq!(
            (&r.meta.tables, &r.meta.indicators),
            (&whole.meta.tables, &whole.meta.indicators)
        );
        // Прореженная кривая фона — точки той же полной кривой
        let of = |r: &Envelope<StudyResult>, id: &str| -> Vec<(u64, u64)> {
            let c = r.meta.diagrams[0].curves.iter().find(|c| c.id == id).unwrap();
            let (x, y) = (&r.columns[c.x as usize], &r.columns[c.y as usize]);
            x.iter().zip(y).map(|(a, b)| (a.to_bits(), b.to_bits())).collect()
        };
        let (thin, full) = (of(&whole, "variant-5"), of(&r, "asked"));
        assert!(thin.len() < full.len() && thin.iter().all(|p| full.contains(p)));
        // Отмена посреди просьбы: итог перебора остаётся
        let stop = After(AtomicUsize::new(3));
        let Outcome::Cancelled(Some(part)) = crate::run(&job(Some(6)), &mut Log::default(), &stop)
        else {
            panic!()
        };
        assert_eq!(part.meta.tables, whole.meta.tables);
    }
}
