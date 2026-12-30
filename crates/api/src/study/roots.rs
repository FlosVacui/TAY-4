//! Корни: таблица, карта нулей и полюсов, годографы по A и по K (FR-ROO-001…014,
//! FR-ANL-002, FR-ANL-003). Корни ищет `core::roots`.

use tay4_control::quality::{QualityError, critical_gain};
use tay4_control::slider::shortest_text;
use tay4_control::{BuildError, Channel, CharacteristicFamily, Letter, LetterValues, Scalar};
use tay4_core::grid::LOCUS_LAST;
use tay4_core::math::{exp10, log10};
use tay4_core::poly::{Bounded, Poly};
use tay4_core::quality::{
    Boundary, Critical, Crossing, Direction, Escape, Estimate, LocusNode, Missing, RootPoint,
    RootQuality, StepView, critical, root_quality, survey,
};
use tay4_core::roots::locus::{Branch, Finder, Locus, locus_in_portions};
use tay4_core::roots::{Root, Roots, Side, Status, compat, find};
use tay4_core::routh::{NodePoly, Stability};
use tay4_core::{Complex, Dd};

use super::plot::{Columns, complex_plane, curve, fitted, mark};
use super::{Task, done, routh, subject};
use crate::Envelope;
use crate::diagram::{
    Curve, CurveRole, Diagram, DiagramKind, Guide, Join, Mark, MarkKind, MarkValue, Param,
    Quantity, Range, Scale, Subject, Viewport,
};
use crate::number::{NumberFormat, Unit, Value};
use crate::problem::{MsgCode, Problem, ReasonCode, Severity, from_core};
use crate::reply::{
    Cell, CellCode, Chunk, ChunkPoints, ColumnSpec, Indicator, IndicatorGroup, IndicatorId,
    NodeColumn, NodeIndicators, NodeNote, PlotPlace, Row, StudyResult, Table, TableKind,
};
use crate::request::{CalcMode, JobRequest, OpenAt, RootsOf, StepGrid};
use crate::run::{Outcome, Sink};
use crate::system::{NodeError, from_build};

impl Task<'_> {
    /// Метод поиска корней по режиму счёта. FR-ROO-005, FR-ROO-006.
    fn finder(&self) -> Finder {
        match self.mode {
            CalcMode::Main => find,
            CalcMode::Compat11 => compat::find,
        }
    }

    fn roots(&self, p: &Bounded) -> Result<Roots, Problem> {
        self.finder()(p, self.cancel).map_err(from_core)
    }
}

/// Пять значащих цифр панели. М-K-121.
pub(super) fn five(n: f64, unit: Unit) -> Value {
    Value::significant(n, unit, 5)
}

pub(super) fn item(id: IndicatorId, value: Value) -> Indicator {
    Indicator { id, value: Some(value), reason: None, at: None, source: None }
}

/// Показатель без значения: причина — для сведения, а не ошибка.
pub(super) fn missing(id: IndicatorId, reason: ReasonCode) -> Indicator {
    absent(id, Problem::note(reason))
}

pub(super) fn absent(id: IndicatorId, reason: Problem) -> Indicator {
    Indicator { id, value: None, reason: Some(reason), at: None, source: None }
}

/// Почему показателя нет — словами контракта.
pub(super) fn why(missing: Missing) -> ReasonCode {
    use Missing as M;
    match missing {
        M::NoRoots => ReasonCode::NoRootsAtAll,
        M::NoLeftRoots => ReasonCode::NoLeftRoots,
        M::NoOscillation => ReasonCode::NoOscillation,
        M::NoCrossing => ReasonCode::NoCriticalValue,
        M::BoundaryAtEdge => ReasonCode::CriticalAtEdge,
        M::Unresolved => ReasonCode::CriticalUnresolved,
        M::UndampedPair => ReasonCode::UndampedPair,
        M::NotFinite => ReasonCode::Overflow,
        M::Unstable => ReasonCode::Unstable,
        M::NoOvershoot => ReasonCode::NoOvershoot,
        M::LateExit | M::Drift | M::Departing => ReasonCode::NotSettled,
        M::NearZero => ReasonCode::NearZeroSteady,
        M::Interrupted => ReasonCode::Interrupted,
        M::LevelNotReached => ReasonCode::LevelNotReached,
        M::MaximumAtEdge => ReasonCode::MaximumAtEdge,
        M::NoInputLimit => ReasonCode::NoInputLimit,
        M::ZeroReference => ReasonCode::ZeroReference,
        M::Unreliable => ReasonCode::CurveUnreliable,
        M::TooFewPoints | M::TimeNotIncreasing | M::Nonlinear | M::NotOnCurve => {
            ReasonCode::NotDefined
        }
    }
}

/// Показатели по корням; `None` — корни не разделены. М-K-110…112.
pub(super) fn qualities(roots: &Roots) -> Option<RootQuality> {
    if roots.status() == Status::NotConverged {
        return None;
    }
    let points: Vec<RootPoint> = roots.groups().iter().map(RootPoint::from).collect();
    root_quality(&points).ok()
}

/// Показатели по корням, порядок — как на панели.
const QUALITY: [IndicatorId; 4] = [
    IndicatorId::StabilityDegree,
    IndicatorId::OscillationIndex,
    IndicatorId::Damping,
    IndicatorId::RightRoots,
];

/// η, μ, ψ и число корней справа для панели. FR-QLT-005.
fn quality(roots: &Roots) -> Vec<Indicator> {
    use IndicatorId as I;
    let Some(q) = qualities(roots) else {
        return QUALITY.map(|id| missing(id, ReasonCode::RootsNotSeparated)).into();
    };
    let one = |id, found: Result<Estimate, Missing>, unit| match found {
        // «+ 0» убирает минус нуль; у корня с «?» — пометка к числу
        Ok(e) => Indicator {
            reason: e.doubtful.then(|| Problem::note(ReasonCode::RootDoubtful)),
            ..item(id, five(e.value + 0.0, unit))
        },
        Err(m) => missing(id, why(m)),
    };
    vec![
        one(I::StabilityDegree, q.eta, Unit::PerS),
        one(I::OscillationIndex, q.mu, Unit::None),
        one(I::Damping, q.psi, Unit::None),
        item(I::RightRoots, Value::fixed(q.counts.right as f64, Unit::None, 0)),
    ]
}

/// Вывод об устойчивости по корням замкнутой системы. FR-ANL-002, М-K-023.
fn verdict(roots: &Roots) -> Option<Problem> {
    let q = qualities(roots)?;
    Some(match q.stability.ok()? {
        Stability::Stable => Problem::note(ReasonCode::SystemStable),
        Stability::Boundary => {
            Problem::note(ReasonCode::SystemOnBorder).count("count", q.counts.axis)
        }
        Stability::Unstable(right) => {
            Problem::note(ReasonCode::SystemUnstable).count("count", right)
        }
    })
}

/// Замечания о самом поиске: не разделены или известны неточно.
fn doubts(roots: &Roots) -> Vec<Problem> {
    let doubtful = roots.as_slice().iter().filter(|r| r.doubtful).count();
    match roots.status() {
        Status::NotConverged => vec![Problem::note(ReasonCode::RootsNotSeparated)],
        _ if doubtful > 0 => {
            vec![Problem::note(ReasonCode::RootsDoubtful).count("count", doubtful)]
        }
        _ => Vec::new(),
    }
}

// ----------------------------------------------------------------- таблица

/// Таблица корней: знаменатель и числитель. FR-ROO-010, FR-ROO-014.
pub(super) fn table(task: &Task<'_>, of: RootsOf) -> Result<Envelope<StudyResult>, Problem> {
    let model = task.model()?;
    let channel = match of {
        RootsOf::Closed => Channel::Closed,
        RootsOf::OpenH => Channel::Open(OpenAt::H.into()),
        RootsOf::OpenX => Channel::Open(OpenAt::X.into()),
    };
    let (num, den) = model.channel(channel).map_err(|e| from_build(&e))?;
    let mut notes = Vec::new();
    let mut indicators = Vec::new();
    let mut tables = Vec::new();
    for (kind, p) in [(TableKind::Roots, den), (TableKind::Zeros, num)] {
        let p = p.reduce_degree();
        let roots = task.roots(&p)?;
        super::plot::say(&mut notes, doubts(&roots));
        if roots.status() == Status::ZeroPolynomial {
            // Числитель — тождественный нуль: корней у него нет
            notes.push(Problem::new(MsgCode::M013).severity(Severity::Info));
        }
        if kind == TableKind::Roots && of == RootsOf::Closed {
            let items = quality(&roots);
            indicators.push(IndicatorGroup { subject: task.subject(), cycle: None, items });
        }
        tables.push(half(task, kind, &p, &roots));
    }
    notes.extend(task.pade_note());
    Ok(done(StudyResult { tables, notes, indicators, ..StudyResult::default() }))
}

/// Половина таблицы: строка на степень — коэффициент, корень и его точность.
/// Корней на один меньше, чем коэффициентов: у последней строки корня нет.
fn half(task: &Task<'_>, kind: TableKind, p: &Bounded, roots: &Roots) -> Table {
    let column =
        |quantity| ColumnSpec { quantity, unit: Unit::None, value: None, subject: Vec::new() };
    let columns = [
        Quantity::Power,
        Quantity::Coefficient,
        Quantity::Re,
        Quantity::Im,
        Quantity::RootError,
        Quantity::Multiplicity,
    ];
    let value = |x: f64| Cell::Value { value: task.number(x), code: None, near: None };
    let whole = |n: usize| Cell::Value {
        value: Value::fixed(n as f64, Unit::None, 0),
        code: None,
        near: None,
    };
    let separated = roots.status() == Status::Ready;
    let coeffs = p.poly().coeffs();
    let rows = coeffs.iter().enumerate().map(|(i, c)| {
        let mut cells = vec![whole(coeffs.len() - 1 - i), value(c.to_f64())];
        let Some(r) = roots.as_slice().get(i) else {
            cells.extend([const { Cell::Blank {} }; 4]);
            return Row { cells, subject: Vec::new() };
        };
        let mark = r.doubtful.then_some(CellCode::Doubtful);
        let part = |x: f64, code| Cell::Value { value: task.number(x), code, near: None };
        // Знак «?» — справа от корня: у вещественного после Re
        if r.z.im == 0.0 {
            cells.extend([part(r.z.re, mark), Cell::Blank {}]);
        } else {
            cells.extend([part(r.z.re, None), part(r.z.im, mark)]);
        }
        cells.push(if separated {
            let value = Value::significant(r.radius, Unit::None, 2);
            Cell::Value { value, code: None, near: None }
        } else {
            Cell::Empty { reason: Problem::note(ReasonCode::RootsNotSeparated) }
        });
        cells.push(if separated {
            whole(r.multiplicity)
        } else {
            Cell::Empty { reason: Problem::note(ReasonCode::RootsNotSeparated) }
        });
        Row { cells, subject: Vec::new() }
    });
    Table {
        kind,
        columns: columns.map(column).into(),
        rows: rows.collect(),
        preamble: task.subject(),
    }
}

// ------------------------------------------------------------------- карта

/// Нули и полюсы разомкнутой системы и корни замкнутой. FR-ANL-002, М-K-010.
pub(super) fn pole_zero(task: &Task<'_>, open: OpenAt) -> Result<Envelope<StudyResult>, Problem> {
    let model = task.model()?;
    let (num, den) = model.channel(Channel::Open(open.into())).map_err(|e| from_build(&e))?;
    let mut c = Columns::default();
    let (mut curves, mut marks, mut notes) = (Vec::new(), Vec::new(), Vec::new());
    let mut indicators = Vec::new();
    let closed = model.characteristic().clone();
    for (id, kind, p, counted) in [
        ("poles", MarkKind::Pole, den, ReasonCode::MapPoles),
        ("zeros", MarkKind::Zero, num, ReasonCode::MapZeros),
        ("closed", MarkKind::Root, closed, ReasonCode::MapRoots),
    ] {
        let roots = task.roots(&p.reduce_degree())?;
        let all = roots.as_slice();
        let count = |side| roots.count(side);
        notes.push(
            Problem::note(counted)
                .count("count", all.len())
                .count("left", count(Side::Left))
                .count("axis", count(Side::Axis))
                .count("right", count(Side::Right)),
        );
        super::plot::say(&mut notes, doubts(&roots));
        if kind == MarkKind::Root {
            notes.extend(verdict(&roots));
            let items = quality(&roots);
            indicators.push(IndicatorGroup { subject: task.subject(), cycle: None, items });
        }
        marks.extend(
            all.iter().map(|r| Mark { curve: Some(id.into()), ..mark(kind, r.z.re, r.z.im) }),
        );
        let x = c.add(all.iter().map(|r| r.z.re).collect());
        let y = c.add(all.iter().map(|r| r.z.im).collect());
        let role = if kind == MarkKind::Root { CurveRole::Second } else { CurveRole::Main };
        curves.push(Curve { join: Join::None, subject: task.subject(), ..curve(id, role, x, y) });
    }
    notes.extend(task.pade_note());
    let home = fitted(&curves, &c, 1, Scale::Linear);
    let mut diagram = complex_plane(DiagramKind::PoleZero, curves, home);
    diagram.marks = marks;
    diagram.guides = vec![Guide::Vertical { x: 0.0 }];
    let meta = StudyResult {
        diagrams: vec![diagram],
        notes,
        indicators,
        subject: task.subject(),
        ..StudyResult::default()
    };
    Ok(Envelope { columns: c.0, ..done(meta) })
}

// ---------------------------------------------------------------- годографы

/// Имя кривой, в которую точки приходят по ходу счёта: ветви известны только в
/// конце.
const CLOUD: &str = "roots";

/// При стольких узлах каждый корень — ещё и точка (FR-ROO-003); дальше точки
/// слились бы в ту же линию.
const DOTS: usize = 200;

/// Что меняется вдоль годографа.
struct Along<'a> {
    kind: DiagramKind,
    /// Величина параметра; нет — параметра нет, корни одни.
    quantity: Option<Quantity>,
    values: &'a [f64],
    /// При каких буквах построен.
    subject: Vec<Subject>,
}

fn limits(locus: &Locus) -> Viewport {
    let l = locus.axis_limits();
    Viewport {
        x: Range { from: l.x_min, to: l.x_max },
        y: vec![Range { from: l.y_min, to: l.y_max }],
    }
}

/// Кривая без точек: перед первым куском.
fn frame(along: &Along<'_>) -> Envelope<StudyResult> {
    let mut c = Columns::default();
    let (x, y, p) = (c.add(Vec::new()), c.add(Vec::new()), c.add(Vec::new()));
    let param = along.quantity.map(|quantity| Param { quantity, col: p });
    let cloud = Curve { param, join: Join::None, ..curve(CLOUD, CurveRole::Branch, x, y) };
    let home =
        Viewport { x: Range { from: -3.0, to: 2.0 }, y: vec![Range { from: -0.5, to: 2.0 }] };
    let mut diagram = complex_plane(along.kind, vec![cloud], home);
    diagram.guides = vec![Guide::Vertical { x: 0.0 }];
    let meta = StudyResult {
        diagrams: vec![diagram],
        subject: along.subject.clone(),
        ..StudyResult::default()
    };
    Envelope { meta, columns: c.0, blobs: Vec::new() }
}

/// Корни вдоль параметра порциями: точки уходят в окно по ходу счёта, ветви —
/// с ответом. М-C-031.
fn trace(
    task: &Task<'_>,
    along: &Along<'_>,
    system: impl Fn(f64) -> Result<Bounded, NodeError> + Sync,
    sink: &mut dyn Sink,
) -> Result<Locus, Problem> {
    sink.begin(frame(along));
    // узлов не больше 10 001, корней у узла — 60
    let total = along.values.len() as u32;
    let mut sent = 0_u32;
    let found =
        locus_in_portions(along.values, system, task.finder(), task.cancel, |start, portion| {
            let mut points = [const { Vec::new() }; 3];
            for (&a, roots) in along.values[start..].iter().zip(portion) {
                for r in roots.as_slice() {
                    points[0].push(r.z.re);
                    points[1].push(r.z.im);
                    points[2].push(a);
                }
            }
            let more = points[0].len() as u32;
            let part = ChunkPoints {
                curve: CLOUD.into(),
                from: sent,
                x: 0,
                y: 1,
                param: along.quantity.map(|_| 2),
                runs: Vec::new(),
                jumps: Vec::new(),
            };
            sent += more;
            let meta = Chunk { points: vec![part], ..Chunk::default() };
            sink.chunk(Envelope { meta, columns: points.into(), blobs: Vec::new() });
            sink.progress((start + portion.len()) as u32, total);
        });
    found.map_err(|e| e.problem())
}

/// Ветви кривыми: у каждой свой параметр. Ветвь кончается раньше, если порядок
/// упал, и начинается позже, если вырос: на рисунке все корни всех узлов.
/// М-K-021, FR-ROO-003.
fn branches(locus: &Locus, quantity: Option<Quantity>, c: &mut Columns) -> Vec<Curve> {
    let whole = locus.values().len();
    let shared = c.add(locus.values().to_vec());
    let one = |(j, branch): (usize, &Branch)| {
        let part = |f: fn(&Root) -> f64| branch.roots.iter().map(f).collect::<Vec<_>>();
        let (x, y) = (c.add(part(|r| r.z.re)), c.add(part(|r| r.z.im)));
        let n = branch.roots.len();
        let own = branch.start..branch.start + n;
        let col = if n == whole { shared } else { c.add(locus.values()[own].to_vec()) };
        let param = quantity.map(|quantity| Param { quantity, col });
        let id = format!("branch-{}", j + 1);
        Curve { param, ..curve(&id, CurveRole::Branch, x, y) }
    };
    locus.branches().iter().enumerate().map(one).collect()
}

/// Все точки одной кривой, без ветвей: так выглядит прерванный годограф.
fn cloud(locus: &Locus, quantity: Option<Quantity>, c: &mut Columns) -> Vec<Curve> {
    let mut points = [const { Vec::new() }; 3];
    for (_, a, r) in locus.points() {
        points[0].push(r.z.re);
        points[1].push(r.z.im);
        points[2].push(a);
    }
    let [x, y, col] = points.map(|p| c.add(p));
    let param = quantity.map(|quantity| Param { quantity, col });
    vec![Curve { param, join: Join::None, ..curve(CLOUD, CurveRole::Branch, x, y) }]
}

/// Работа по назначению ветвей (узлы × порядок²), после которой ответ на Esc
/// опоздал бы: у прерванного годографа вместо ветвей — точки.
const BRANCH_WORK: usize = 4_000_000;

/// События на мнимой оси и узлы, между которыми их искали.
struct Events {
    critical: Critical,
    /// По возрастанию.
    nodes: Vec<f64>,
    /// Узлов у годографа: поиск бывает и не по всем.
    total: usize,
    /// Шаг по запаздыванию велик: часть пересечений могла остаться незамеченной.
    coarse: Option<Problem>,
    /// Уходы корня, при которых вырождена прямая петля: 1 + R·G = 0.
    loops: Vec<f64>,
    /// При нуле параметра схема не собирается.
    no_zero: bool,
}

/// События или причина, по которой их нет. М-K-113, М-K-114.
type Found = Result<Events, Problem>;

/// Поиск событий дороже этого идёт не по всем узлам, мкс в одном потоке. Цена —
/// оценка [`search_cost`], а не время: ответ от скорости машины не зависит.
const SEARCH_BUDGET: u64 = 20_000_000;
/// Предел на поиск у самих событий; дороже — «не определено». Столько стоят 500
/// шагов порядка 60 или 100 000 порядка 20.
const EVENTS_BUDGET: u64 = 10 * SEARCH_BUDGET;
/// Шагов упрощённой сетки. Шаги, где корень мог дойти до оси, остаются сверх них.
const COARSE_STEPS: usize = 250;

/// Ответ годографа: готовый или прерванный. FR-ROO-008.
fn answer(
    task: &Task<'_>,
    along: Along<'_>,
    locus: &Locus,
    found: &Found,
    extra: impl FnOnce(&Locus, &mut StudyResult, &mut Columns),
) -> Outcome {
    if locus.values().is_empty() {
        return Outcome::Cancelled(None);
    }
    let whole = locus.values().len() == along.values.len();
    // Корни посчитаны все, а поиск событий прерван: ответ тоже неполный
    let interrupted = |p: &Problem| p.reason == Some(ReasonCode::Interrupted);
    let complete = whole && !found.as_ref().is_err_and(interrupted);
    let mut c = Columns::default();
    let order = locus.roots().iter().map(|r| r.as_slice().len()).max().unwrap_or(0);
    let work = locus.values().len() * order * order;
    let mut curves = if complete || work <= BRANCH_WORK {
        branches(locus, along.quantity, &mut c)
    } else {
        cloud(locus, along.quantity, &mut c)
    };
    for k in &mut curves {
        k.subject.clone_from(&along.subject);
    }
    let mut marks = Vec::new();
    if along.kind == DiagramKind::RootLocus && locus.values().len() <= DOTS {
        for k in &curves {
            let (x, y) = (c.get(k.x), c.get(k.y));
            marks.extend(
                x.iter().zip(y).map(|(&x, &y)| Mark {
                    curve: Some(k.id.clone()),
                    ..mark(MarkKind::Root, x, y)
                }),
            );
        }
    }
    let mut notes = Vec::new();
    if !locus.converged() {
        notes.push(Problem::note(ReasonCode::RootsNotSeparated));
    }
    if let (Some(quantity), Ok(events)) = (along.quantity, found) {
        marks.extend(event_marks(&events.critical, quantity));
        notes.extend(event_notes(events, quantity));
    }
    // Поиска не было: без этих слов график без отметок читался бы как «пересечений нет»
    notes.extend(found.as_ref().err().filter(|p| !interrupted(p)).cloned());
    let mut diagram = complex_plane(along.kind, curves, limits(locus));
    diagram.marks = marks;
    diagram.guides = vec![Guide::Vertical { x: 0.0 }];
    let mut meta = StudyResult {
        diagrams: vec![diagram],
        notes,
        subject: along.subject,
        ..StudyResult::default()
    };
    extra(locus, &mut meta, &mut c);
    meta.notes.extend(task.pade_note());
    meta.complete = complete;
    let result = Envelope { meta, columns: c.0, blobs: Vec::new() };
    if complete { Outcome::Done(result) } else { Outcome::Cancelled(Some(result)) }
}

// --------------------------------------------------------------------- Kкр

/// Узлы для поиска событий: значения — по возрастанию, хотя сетку можно задать и
/// по убыванию.
fn locus_nodes(locus: &Locus) -> Vec<LocusNode> {
    let pairs = locus.values().iter().zip(locus.roots());
    let mut nodes: Vec<_> = pairs.map(|(&a, roots)| LocusNode::new(a, roots)).collect();
    if nodes.len() > 1 && nodes[0].value > nodes[nodes.len() - 1].value {
        nodes.reverse();
    }
    nodes
}

fn order_of(node: &LocusNode) -> usize {
    node.roots.iter().map(|r| r.multiplicity).sum()
}

/// Цена поиска событий на шагах, мкс в одном потоке. Решений на шаг даёт осмотр
/// корней ([`survey`]), цену решения — порядок ([`node_cost`]). Сборки стоят и на
/// спокойном шаге ([`step_cost`]).
fn search_cost<'a>(steps: impl Iterator<Item = (&'a LocusNode, &'a StepView)>) -> u64 {
    let one = |(node, view): (&LocusNode, &StepView)| {
        let order = order_of(node);
        view.solves as u64 * node_cost(order) as u64 + step_cost(order) as u64
    };
    steps.map(one).sum()
}

/// Узлы для поиска событий. Если полный поиск дороже [`SEARCH_BUDGET`], остаются
/// [`COARSE_STEPS`] равных шагов, края и каждый узел полной сетки, у которого
/// корень мог дойти до оси. Без последних пропали бы пары «ушёл и вернулся»
/// внутри крупного шага: по его концам их не видно. R-4.3c-16.
///
/// # Errors
/// Число таких шагов, если и они не по карману.
fn chosen(nodes: Vec<LocusNode>, views: &[StepView]) -> Result<Vec<LocusNode>, usize> {
    let last = nodes.len().saturating_sub(1);
    let steps = || nodes.iter().zip(views);
    if last <= COARSE_STEPS || search_cost(steps()) <= SEARCH_BUDGET {
        return Ok(nodes);
    }
    if search_cost(steps().filter(|(_, v)| v.event)) > EVENTS_BUDGET {
        return Err(views.iter().filter(|v| v.event).count());
    }
    let mut kept = vec![false; nodes.len()];
    for k in 0..=COARSE_STEPS {
        kept[k * last / COARSE_STEPS] = true;
    }
    for (k, _) in views.iter().enumerate().filter(|(_, v)| v.event) {
        (kept[k], kept[k + 1]) = (true, true);
    }
    Ok(nodes.into_iter().zip(kept).filter(|(_, k)| *k).map(|(n, _)| n).collect())
}

/// События оси. `refine` ищет их по самой системе; совместимость 1.1 — линейно
/// между узлами (М-K-113). Прерванный годограф событий не ищет.
fn events(
    task: &Task<'_>,
    along: &Along<'_>,
    locus: &Locus,
    refine: impl FnOnce(&[LocusNode]) -> Result<Critical, QualityError>,
) -> Found {
    if locus.values().len() < along.values.len() {
        return Err(Problem::note(ReasonCode::Interrupted));
    }
    let mut nodes = locus_nodes(locus);
    let total = nodes.len();
    let found = match task.mode {
        CalcMode::Main => {
            let views =
                survey(&nodes, task.cancel).map_err(|e| from_core(e).severity(Severity::Info))?;
            nodes = chosen(nodes, &views).map_err(|count| {
                Problem::note(ReasonCode::SearchTooCostly)
                    .text("name", if along.kind == DiagramKind::RootLocusK { "K" } else { "A" })
                    .count("count", count)
                    .count("total", total - 1)
            })?;
            refine(&nodes)
        }
        CalcMode::Compat11 => tay4_core::quality::compat::critical(&nodes).map_err(Into::into),
    };
    let nodes = nodes.iter().map(|n| n.value).collect();
    found
        .map(|critical| Events {
            critical,
            nodes,
            total,
            coarse: None,
            loops: Vec::new(),
            no_zero: false,
        })
        .map_err(|e| match e {
            QualityError::Build(e) => from_build(&e).severity(Severity::Info),
            QualityError::Core(e) => from_core(e).severity(Severity::Info),
        })
}

/// Запаздывания главной и местной петли при значении A.
fn loop_delays(task: &Task<'_>, a: f64) -> Option<[f64; 2]> {
    let a = Scalar::try_from(a).ok()?;
    let model = task.build(&LetterValues { a, ..task.values }).ok()?;
    let [w, _, h, g] = model.links();
    Some([w.delay() + h.delay(), g.delay()])
}

/// Не слишком ли редок шаг A для запаздывания. Пересечения по τ на одной частоте
/// повторяются через 2π/ω, и шаг, на который приходится больше половины оборота,
/// часть их пропускает. ω — наибольшая частота найденных событий, а если их нет —
/// наибольшая Im слабо затухающего корня (ζ ≤ 0,2). М-K-114, R-4.3c-23.
fn too_coarse(task: &Task<'_>, locus: &Locus, critical: &Critical) -> Option<Problem> {
    let values = locus.values();
    let last = values.len().checked_sub(1).filter(|&n| n > 0)?;
    let at = |k: usize| loop_delays(task, values[k]);
    let apart = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
    let (first, middle, end) = (at(0)?, at(last / 2)?, at(last)?);
    let whole = apart(first, end);
    // Обычно τ — сама буква или линейна по ней: хватает трёх узлов
    let share = (last / 2) as f64 / last as f64;
    let line = [0, 1].map(|i| first[i] + (end[i] - first[i]) * share);
    let shift = if apart(line, middle) <= 1e-9 * whole.max(apart(first, middle)) {
        whole / last as f64
    } else {
        let all: Option<Vec<_>> = (0..=last).map(at).collect();
        all?.windows(2).map(|w| apart(w[0], w[1])).fold(0.0, f64::max)
    };
    if shift == 0.0 {
        return None;
    }
    let found = critical.events.iter().map(|e| e.omega).fold(0.0, f64::max);
    let light = || {
        let roots = locus.roots().iter().flat_map(|r| r.as_slice());
        roots.filter(|r| r.z.re.abs() <= 0.2 * r.z.abs()).map(|r| r.z.im.abs()).fold(0.0, f64::max)
    };
    let omega = if found > 0.0 { found } else { light() };
    let turn = omega * shift;
    let step = (values[last] - values[0]).abs() / last as f64;
    // Совет — с запасом: округление вниз до двух цифр
    let wanted = core::f64::consts::PI / turn * step;
    (turn > core::f64::consts::PI).then(|| {
        Problem::note(ReasonCode::StepTooCoarse)
            .severity(Severity::Warning)
            .text("turn", super::plot::number_text(turn, 2))
            .text("step", super::plot::number_text(below(wanted), 2))
    })
}

/// Наибольшее число с двумя значащими цифрами не больше `x` > 0.
fn below(x: f64) -> f64 {
    let unit = exp10((log10(x)).floor() - 1.0);
    (x / unit).floor() * unit
}

/// Показатели Kкр и ω. FR-QLT-006.
fn critical_items(found: &Found, letter: bool) -> Vec<Indicator> {
    use IndicatorId as I;
    let gain = if letter { I::CriticalA } else { I::CriticalGain };
    let ids = [gain, I::CriticalFrequency];
    let coarse = found.as_ref().ok().and_then(|e| e.coarse.clone());
    let loops = found.as_ref().map_or(&[][..], |e| &e.loops);
    let (name, looped) = (if letter { "A" } else { "K" }, |x: f64| loops.contains(&x));
    let reason = match found.as_ref().map(|e| (&e.critical, e.critical.first())) {
        Err(problem) => problem.clone(),
        Ok((_, Ok(e))) => {
            let kind = if letter { DiagramKind::RootLocus } else { DiagramKind::RootLocusK };
            let at = Some(PlotPlace { diagram: kind, x: 0.0, y: e.omega });
            let values = [five(e.value, Unit::None), five(e.omega, Unit::RadPerS)];
            return ids
                .into_iter()
                .zip(values)
                // Найденное первым могло им не быть: об этом — у самого числа
                .map(|(id, v)| Indicator { at, reason: coarse.clone(), ..item(id, v) })
                .collect();
        }
        Ok((c, Err(m))) => {
            let note = Problem::note(why(m));
            // «Не пересекают» — не вся правда, если корень ушёл через бесконечность
            // или шаг велик
            if let (Missing::NoCrossing, Some(better)) =
                (m, coarse.or_else(|| escape_notes(&c.escapes, name, looped).into_iter().next()))
            {
                return ids.map(|id| absent(id, better.clone())).into();
            }
            match c.edge() {
                Some(e) if m == Missing::BoundaryAtEdge => note.text("value", plain(e.value)),
                _ => note,
            }
        }
    };
    ids.map(|id| absent(id, reason.clone())).into()
}

/// Число сообщения: шесть цифр окна «Анализ» (М-K-121).
fn plain(x: f64) -> String {
    super::plot::number_text(x, 6)
}

fn event_marks(critical: &Critical, quantity: Quantity) -> Vec<Mark> {
    let mut marks = Vec::new();
    for e in critical.events.iter().filter(|e| e.is_critical()) {
        let value = Some(MarkValue { quantity, value: five(e.value, Unit::None) });
        let own = if quantity == Quantity::LetterA {
            vec![subject(Letter::A, &shortest_text(e.value))]
        } else {
            Vec::new()
        };
        let at =
            |y, value| Mark { value, subject: own.clone(), ..mark(MarkKind::Critical, 0.0, y) };
        marks.push(at(e.omega, value));
        if e.omega > 0.0 {
            // Подпись — у верхней точки пары
            marks.push(at(-e.omega, None));
        }
    }
    marks
}

/// Столько событий названо словами; остальные — числом и отметками.
const EVENTS: usize = 6;

/// События словами: значение, частота, направление и что дальше с системой.
/// М-K-022, М-K-023, М-K-114.
fn event_notes(events: &Events, quantity: Quantity) -> Vec<Problem> {
    let Events { critical, nodes, total, coarse, loops, no_zero } = events;
    let name = if quantity == Quantity::LetterA { "A" } else { "K" };
    // Нулевой корень при нулевом значении — начало годографа любого интегратора
    let start = |e: &Crossing| e.value == 0.0 && e.omega == 0.0 && !e.is_critical();
    let named: Vec<_> = critical.events.iter().filter(|e| !start(e)).collect();
    let mut notes: Vec<Problem> = named
        .iter()
        .take(EVENTS)
        .map(|e| {
            let reason = match e.direction {
                Direction::Right | Direction::Left => ReasonCode::AxisCrossed,
                Direction::Touch => ReasonCode::AxisTouched,
                Direction::OnAxis => ReasonCode::AxisHeld,
            };
            let side = if e.direction == Direction::Left { "left" } else { "right" };
            Problem::note(reason)
                .text("name", name)
                .text("value", plain(e.value))
                .text("omega", plain(e.omega))
                .text("direction", side)
                .text("next", next(e.boundary()))
                .count("right", e.after.right)
        })
        .collect();
    if named.len() > EVENTS {
        notes.push(Problem::note(ReasonCode::MoreEvents).count("count", named.len() - EVENTS));
    }
    notes.extend(escape_notes(&critical.escapes, name, |x| loops.contains(&x)));
    // Соседние нерешённые шаги — один участок
    for (steps, reason) in [
        (&critical.unresolved, ReasonCode::CriticalUnresolvedAt),
        (&critical.undamped, ReasonCode::UndampedAt),
    ] {
        let mut parts: Vec<(usize, usize)> = Vec::new();
        for &(a, b) in steps {
            match parts.last_mut() {
                Some(last) if last.1 >= a => last.1 = b,
                _ => parts.push((a, b)),
            }
        }
        notes.extend(parts.iter().take(3).map(|&(a, b)| {
            // Мельче шаг не поможет: дело в самом нуле
            if *no_zero && nodes[a] < 0.0 && nodes[b] > 0.0 && b == a + 1 {
                return Problem::note(ReasonCode::ZeroNotAssembled).text("name", name);
            }
            Problem::note(reason)
                .text("name", name)
                .text("from", plain(nodes[a]))
                .text("to", plain(nodes[b]))
        }));
    }
    if nodes.len() < *total {
        let note = Problem::note(ReasonCode::SearchThinned);
        notes.push(note.text("name", name).count("count", nodes.len()).count("total", *total));
    }
    notes.extend(coarse.clone());
    notes
}

/// Что дальше с системой.
fn next(boundary: Option<Boundary>) -> &'static str {
    match boundary {
        Some(Boundary::Destabilizes) => "unstable",
        Some(Boundary::Stabilizes) => "stable",
        None => "same",
    }
}

/// Уходы корня через бесконечность — не больше трёх; те же слова у годографа и у
/// D-разбиения. `looped` — вырождена ли при этом значении прямая петля.
pub(super) fn escape_notes(
    escapes: &[Escape],
    name: &str,
    looped: impl Fn(f64) -> bool,
) -> Vec<Problem> {
    escapes.iter().take(3).map(|e| escape_note(e, name, looped(e.value))).collect()
}

/// Корень ушёл через бесконечность: на оси его нет, но устойчивость смениться могла.
/// R-4.3c-22.
fn escape_note(e: &Escape, name: &str, looped: bool) -> Problem {
    // Место найдено делением пополам: у нуля от него остаётся 10⁻³³
    let value = if e.value.abs() < 1e-15 { 0.0 } else { e.value };
    Problem::note(if looped { ReasonCode::LoopEscapes } else { ReasonCode::RootEscapes })
        .text("name", name)
        .text("value", plain(value))
        .text("next", next(e.boundary()))
        .count("right", e.after.right)
}

/// Цена узла годографа порядка `n` в одном потоке, мкс: корни и поиск событий.
/// Замер 24.12.2026 (i9-14900HX): порядок 4 — 7, 10 — 20, 15 — 40, 20 — 215,
/// 30 — 560; с порядка около 30 корни у границы точности, и поиск событий ищет их
/// заново — порядок 60 стоит 47 000.
fn node_cost(n: usize) -> usize {
    match n {
        0..=15 => 2 + n * n / 5,
        16..=30 => n * n * n / 40,
        _ => n * n * n / 5,
    }
}

/// Цена сборок поиска событий на одном шаге порядка `n`, мкс: около пяти сборок, даже
/// если на шаге ничего нет. Замер 30.12.2026, разность с годографом без них: порядок 3 —
/// 19–26, 7 — 37–61, 10 — 95–126, 15 — 205, 20 — 244, 30 — 545, 40 — 900.
fn step_cost(n: usize) -> usize {
    7 * n + n * n / 3
}

/// Дольше 0,2 с в четырёх потоках быстрой очереди — в долгую. ADR-0003, раздел 3,
/// п. 8.
pub(crate) fn heavy_locus(request: &JobRequest, a: &StepGrid) -> bool {
    // 0,2 с на три с половиной потока: порции делятся неровно
    const BUDGET: usize = 700_000;
    let Ok(grid) = routh::steps(a, LOCUS_LAST) else { return false };
    let task = Task::new(request, &());
    let Ok(task) = task else { return false };
    // Порядок бывает разным на концах: τ или T = A от нуля
    let order = |k: usize| {
        let a = Scalar::try_from(grid.node(k).ok()?).ok()?;
        let model = task.build(&LetterValues { a, ..task.values }).ok()?;
        Some(model.characteristic().reduce_degree().degree())
    };
    let order = order(0).max(order(grid.last())).unwrap_or(0);
    (grid.last() + 1) * (node_cost(order) + step_cost(order)) > BUDGET
}

/// Корневой годограф по A. FR-ROO-001…008. Буквы A в звеньях нет — один набор
/// корней.
pub(super) fn by_letter(task: &Task<'_>, a: &StepGrid, sink: &mut dyn Sink) -> Outcome {
    let [has_a, _] = task.linear_letters();
    let values = if has_a {
        routh::steps(a, LOCUS_LAST).and_then(|g| g.nodes().map_err(from_core))
    } else {
        Ok(vec![task.values.a.value()])
    };
    let values = match values {
        Ok(values) => values,
        Err(problem) => return Outcome::Failed(problem, None),
    };
    let family = CharacteristicFamily::new(&task.variant, task.pade);
    let node = |x: f64| -> Result<Bounded, NodeError> {
        let own = if has_a { Scalar::try_from(x)? } else { task.values.a };
        let letters = LetterValues { a: own, ..task.values };
        let place = || {
            if has_a { vec![subject(Letter::A, &shortest_text(x))] } else { Vec::new() }
        };
        // Быстрый счёт о запаздывании молчит: его замечает полная сборка концов.
        // τ бывает числом или буквой, и на обоих концах сразу не исчезает
        if x == values[0] || Some(&x) == values.last() {
            task.build(&letters).map_err(|e| NodeError::Build(e, place()))?;
        }
        family.at(&letters).map_err(|e| NodeError::Build(e, place()))
    };
    // Буква графика — не «при каком значении», остальные — да
    let others = |s: &Subject| s.letter != crate::diagram::Letter::A;
    let along = Along {
        kind: DiagramKind::RootLocus,
        quantity: has_a.then_some(Quantity::LetterA),
        values: &values,
        subject: task.subject().into_iter().filter(|s| !has_a || others(s)).collect(),
    };
    let locus = match trace(task, &along, node, sink) {
        Ok(locus) => locus,
        // Отказ в узле: годографа нет (FR-ROO-007)
        Err(problem) => return Outcome::Failed(problem, None),
    };
    let mut found = events(task, &along, &locus, |nodes| {
        critical_gain(&task.variant, &task.values, task.pade, nodes, task.cancel)
    });
    if let (true, Ok(events)) = (has_a, &mut found) {
        events.coarse = too_coarse(task, &locus, &events.critical);
        let fails = |a: f64| {
            let a = Scalar::try_from(a).ok()?;
            task.build(&LetterValues { a, ..task.values }).err()
        };
        let looped = |a: &f64| matches!(fails(*a), Some(BuildError::DirectLoop(_)));
        events.loops = events.critical.escapes.iter().map(|e| e.value).filter(looped).collect();
        events.no_zero = fails(0.0).is_some();
    }
    let critical = if has_a { critical_items(&found, true) } else { Vec::new() };
    // Показатели и отметка — при нынешнем A, даже если это не узел сетки: первый узел
    // читался бы как показатели самой системы. FR-QLT-007
    let now = family.at(&task.values).map_err(|e| from_build(&e).severity(Severity::Info));
    let now = now.and_then(|d| task.roots(&d.reduce_degree()));
    answer(task, along, &locus, &found, |locus, meta, c| {
        let mut items = critical;
        items.extend(match &now {
            Ok(roots) => quality(roots),
            Err(e) => QUALITY.map(|id| absent(id, e.clone())).into(),
        });
        meta.indicators = vec![IndicatorGroup { subject: task.subject(), cycle: None, items }];
        if !has_a {
            return;
        }
        meta.nodes = Some(node_indicators(locus, Quantity::LetterA, c));
        if let Ok(roots) = &now {
            let a = task.values.a.value();
            let Diagram { curves, marks, .. } = &mut meta.diagrams[0];
            let place = (&curves[..], &*c);
            marks.extend(current_marks(
                locus.values(),
                place,
                (a, roots),
                Quantity::LetterA,
                &task.subject(),
            ));
        }
    })
}

/// Показатели во всех узлах: их покажут у выбранной точки. FR-ROO-009.
fn node_indicators(locus: &Locus, quantity: Quantity, c: &mut Columns) -> NodeIndicators {
    let at = c.add(locus.values().to_vec());
    let rows: Vec<Vec<Indicator>> = locus.roots().iter().map(quality).collect();
    // узлов не меньше одного, показатели у всех одни
    let count = rows.first().map_or(0, Vec::len);
    let column = |n: usize| {
        let mut notes: Vec<NodeNote> = Vec::new();
        for (k, row) in rows.iter().enumerate() {
            let Some(reason) = &row[n].reason else { continue };
            // узлов не больше 10 001
            let k = k as u32;
            match notes.last_mut() {
                Some(last) if last.to + 1 == k && last.reason == *reason => last.to = k,
                _ => notes.push(NodeNote { from: k, to: k, reason: reason.clone() }),
            }
        }
        let sample = rows.iter().find_map(|row| row[n].value);
        let sample = sample.unwrap_or_else(|| five(0.0, Unit::None));
        let values = rows.iter().map(|row| row[n].value.map_or(f64::NAN, |v| v.n)).collect();
        NodeColumn {
            id: rows[0][n].id,
            unit: sample.unit,
            format: sample.format,
            col: c.add(values),
            notes,
        }
    };
    NodeIndicators { quantity, at, items: (0..count).map(column).collect() }
}

/// Корни при нынешнем значении параметра на своих ветвях, верхний — с подписью. Ветвь
/// находится по ближайшему узлу. Вне диапазона отметок нет. FR-ROO-009.
fn current_marks(
    values: &[f64],
    (curves, columns): (&[Curve], &Columns),
    (now, roots): (f64, &Roots),
    quantity: Quantity,
    own: &[Subject],
) -> Vec<Mark> {
    let (first, last) = (values[0], values[values.len() - 1]);
    if now < first.min(last) || now > first.max(last) {
        return Vec::new();
    }
    let far = |a: f64| (a - now).abs();
    let near = values.iter().copied().fold(first, |a, b| if far(b) < far(a) { b } else { a });
    // Пары «точка ветви, корень» от самых близких: корней не больше 60
    let roots = roots.as_slice();
    let mut pairs: Vec<(f64, (usize, usize), usize)> = Vec::new();
    for (n, k) in curves.iter().enumerate() {
        let Some(param) = &k.param else { continue };
        let (x, y) = (columns.get(k.x), columns.get(k.y));
        let at = columns.get(param.col).iter().enumerate().filter(|(_, a)| **a == near);
        for (i, _) in at {
            let z = Complex::new(x[i], y[i]);
            pairs.extend(roots.iter().enumerate().map(|(m, r)| ((r.z - z).abs(), (n, i), m)));
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut owner: Vec<Option<usize>> = vec![None; roots.len()];
    let mut taken: Vec<(usize, usize)> = Vec::new();
    for (_, point, m) in pairs {
        if owner[m].is_none() && !taken.contains(&point) {
            owner[m] = Some(point.0);
            taken.push(point);
        }
    }
    let top = (0..roots.len()).max_by(|&a, &b| roots[a].z.im.total_cmp(&roots[b].z.im));
    let value = Value { format: NumberFormat::Shortest {}, ..five(now, Unit::None) };
    let one = |(m, r): (usize, &Root)| Mark {
        // порядок в узле бывает ниже: такому корню ветви нет
        curve: owner[m].map(|n| curves[n].id.clone()),
        value: (Some(m) == top).then_some(MarkValue { quantity, value }),
        subject: own.to_vec(),
        ..mark(MarkKind::Current, r.z.re, r.z.im)
    };
    roots.iter().enumerate().map(one).collect()
}

/// Сетка K: 0, четыреста значений от 10⁻³ до 10³ и ровно 1. М-K-020.
fn gains() -> Vec<f64> {
    let mut all = vec![0.0];
    all.extend((0..400).map(|j| exp10(-3.0 + 6.0 * f64::from(j) / 399.0)));
    let at = all.partition_point(|&k| k < 1.0);
    if all[at] > 1.0 {
        all.insert(at, 1.0);
    }
    all
}

/// Корневой годограф по K: знаменатель плюс K на числитель. FR-ANL-003.
pub(super) fn by_gain(task: &Task<'_>, open: OpenAt, sink: &mut dyn Sink) -> Outcome {
    let parts = || -> Result<(Bounded, Bounded), Problem> {
        let model = task.model()?;
        let channel = Channel::Open(open.into());
        // Нулевой числитель: годографа нет, все корни стоят на месте (MSG-013)
        model.reduced(channel).map_err(|e| from_build(&e))?;
        let (num, den) = model.channel(channel).map_err(|e| from_build(&e))?;
        Ok((num, den))
    };
    let (num, den) = match parts() {
        Ok(parts) => parts,
        Err(problem) => return Outcome::Failed(problem, None),
    };
    let zeros = match task.roots(&num.reduce_degree()) {
        Ok(roots) => roots,
        Err(p) if p.reason == Some(ReasonCode::Interrupted) => return Outcome::Cancelled(None),
        Err(problem) => return Outcome::Failed(problem, None),
    };
    let values = gains();
    let node = |k: f64| -> Result<Bounded, NodeError> {
        let gain = Bounded::from(Poly::new(vec![Dd::from(k)])?);
        Ok(den.add(&num.mul(&gain)?)?)
    };
    let along = Along {
        kind: DiagramKind::RootLocusK,
        quantity: Some(Quantity::Gain),
        values: &values,
        subject: task.subject(),
    };
    let locus = match trace(task, &along, node, sink) {
        Ok(locus) => locus,
        Err(problem) => return Outcome::Failed(problem, None),
    };
    let found = events(task, &along, &locus, |nodes| {
        let system = |k: f64| {
            let gain = Bounded::from(Poly::new(vec![Dd::from(k)])?);
            Ok(NodePoly::Poly(den.add(&num.mul(&gain)?)?))
        };
        critical(nodes, system, task.cancel).map_err(|e: tay4_core::Error| e.into())
    });
    answer(task, along, &locus, &found, |locus, meta, c| {
        meta.nodes = Some(node_indicators(locus, Quantity::Gain, c));
        let diagram = &mut meta.diagrams[0];
        let marks = &mut diagram.marks;
        let mut put = |kind, roots: &[Root]| {
            marks.extend(roots.iter().map(|r| {
                let Complex { re, im } = r.z;
                mark(kind, re, im)
            }));
        };
        // Начало ветвей — полюсы, концы — нули, K = 1 — нынешняя система
        put(MarkKind::Pole, locus.roots()[0].as_slice());
        put(MarkKind::Zero, zeros.as_slice());
        if let Some(now) = locus.values().iter().position(|&k| k == 1.0) {
            let roots = &locus.roots()[now];
            let place = (&diagram.curves[..], &*c);
            let own = current_marks(locus.values(), place, (1.0, roots), Quantity::Gain, &[]);
            diagram.marks.extend(own);
            let mut items = critical_items(&found, false);
            items.extend(quality(roots));
            meta.indicators =
                vec![IndicatorGroup { subject: meta.subject.clone(), cycle: None, items }];
            // «При K = 1 система…» — сразу после того, что такое K (М-K-023)
            if let Some(verdict) = verdict(roots) {
                meta.notes.insert(0, verdict);
            }
        }
        meta.notes.insert(0, Problem::note(ReasonCode::GainMeaning));
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// М-K-020: 402 значения, концы и единица — точно.
    #[test]
    fn gain_grid() {
        let k = gains();
        assert_eq!((k.len(), k[0], k[1], k[401]), (402, 0.0, 1e-3, 1e3));
        assert!(k.windows(2).all(|w| w[0] < w[1]));
        let one = k.iter().position(|&x| x == 1.0).unwrap();
        assert!(
            (k[one - 1] - 0.982_836_33).abs() < 1e-8 && (k[one + 1] - 1.017_463_4).abs() < 1e-7
        );
    }

    /// Сборки входят в цену: замер 30.12.2026, с точностью до полутора раз. R-bug010-4,
    /// R-bug010-11.
    #[test]
    fn quiet_steps_have_a_price() {
        for (order, steps, seconds) in
            [(5, 10_000, 0.45), (10, 10_000, 1.1), (20, 3000, 0.73), (40, 3000, 2.7)]
        {
            let quiet = vec![StepView { event: false, solves: 0 }; steps];
            let nodes = far_nodes(steps + 1, order);
            let cost = search_cost(nodes.iter().zip(&quiet)) as f64 / 1e6;
            assert!((cost / seconds - 1.0).abs() < 0.5, "{order}: {cost}");
        }
    }

    fn far_nodes(n: usize, order: usize) -> Vec<LocusNode> {
        let root = RootPoint { multiplicity: order, ..RootPoint::simple(-1.0, 0.0, 0.0) };
        (0..n).map(|k| LocusNode { value: k as f64, roots: vec![root] }).collect()
    }

    /// Сетка упрощается по цене поиска, а не по порядку: края и шаги, где корень мог
    /// дойти до оси, остаются.
    #[test]
    fn costly_search_keeps_the_ends_and_the_events() {
        let views = |solves: usize, events: &[usize]| -> Vec<StepView> {
            (0..10_000).map(|k| StepView { event: events.contains(&k), solves }).collect()
        };
        let values = |nodes: Vec<LocusNode>| nodes.iter().map(|n| n.value).collect::<Vec<_>>();
        // порядок 60 — 43 200 мкс на решение: и одного на шаг много
        let kept = values(chosen(far_nodes(10_001, 60), &views(1, &[])).unwrap());
        assert_eq!((kept.len(), kept[0], kept[250]), (251, 0.0, 10_000.0));
        assert!(kept.windows(2).all(|w| w[1] - w[0] == 40.0));
        // События внутри крупного шага и на его границе
        let kept = values(chosen(far_nodes(10_001, 60), &views(1, &[57, 58, 80])).unwrap());
        assert_eq!(kept.len(), 251 + 4);
        assert!([57.0, 58.0, 59.0, 80.0, 81.0].iter().all(|x| kept.contains(x)));
        // Дешёвый поиск — по всем узлам, скопления корней дороги всегда. Одни сборки по
        // карману и порядку 60 (R-bug010-11)
        assert_eq!(chosen(far_nodes(10_001, 20), &views(0, &[])).unwrap().len(), 10_001);
        assert_eq!(chosen(far_nodes(10_001, 60), &views(0, &[])).unwrap().len(), 10_001);
        assert_eq!(chosen(far_nodes(10_001, 30), &views(1, &[])).unwrap().len(), 10_001);
        assert_eq!(chosen(far_nodes(10_001, 30), &views(20, &[])).unwrap().len(), 251);
        // На короткой сетке упрощать нечего
        assert_eq!(chosen(far_nodes(251, 60), &views(100, &[])[..250]).unwrap().len(), 251);
        assert!(chosen(Vec::new(), &[]).unwrap().is_empty());
        // Событий больше, чем по карману: не «пересечений нет», а отказ с их числом
        let all: Vec<usize> = (0..10_000).step_by(2).collect();
        assert_eq!(chosen(far_nodes(10_001, 60), &views(1, &all)).err(), Some(5000));
    }
}
