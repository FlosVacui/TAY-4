//! Корни: таблица, карта нулей и полюсов, годографы по A и по K (FR-ROO-001…014,
//! FR-ANL-002, FR-ANL-003). Корни ищет `core::roots`.

use tay4_control::slider::shortest_text;
use tay4_control::{Channel, CharacteristicFamily, Letter, LetterValues, Scalar};
use tay4_core::grid::LOCUS_LAST;
use tay4_core::math::{exp10, expm1};
use tay4_core::poly::{Bounded, Poly};
use tay4_core::roots::locus::{Finder, Locus, locus_in_portions};
use tay4_core::roots::{Root, Roots, Side, Status, compat, find};
use tay4_core::{Complex, Dd};

use super::plot::{Columns, complex_plane, curve, fitted, mark};
use super::{Task, done, routh, subject};
use crate::Envelope;
use crate::diagram::{
    Curve, CurveRole, DiagramKind, Guide, Join, Mark, MarkKind, Param, Quantity, Range, Scale,
    Subject, Viewport,
};
use crate::number::{Unit, Value};
use crate::problem::{MsgCode, Problem, ReasonCode, Severity, from_core};
use crate::reply::{
    Cell, CellCode, Chunk, ChunkPoints, ColumnSpec, Indicator, IndicatorGroup, IndicatorId, Row,
    StudyResult, Table, TableKind,
};
use crate::request::{CalcMode, OpenAt, RootsOf, StepGrid};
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

/// η, μ и ψ по корням D. М-K-012, М-K-110…112: μ — по левым корням, поэтому она
/// есть и у неустойчивой системы. Когда вольётся `core::quality`
/// (5.8), формулы переедут туда.
fn quality(roots: &Roots) -> Vec<Indicator> {
    use IndicatorId as I;
    let all = [I::StabilityDegree, I::OscillationIndex, I::Damping];
    if roots.status() != Status::Ready {
        return all.map(|id| missing(id, ReasonCode::RootsNotSeparated)).into();
    }
    // Первый корень — самый правый (М-C-021)
    let Some(first) = roots.as_slice().first() else {
        return all.map(|id| missing(id, ReasonCode::NoRootsAtAll)).into();
    };
    let left = roots.as_slice().iter().filter(|r| r.side() == Side::Left);
    let mu = left.map(|r| (r.z.im / r.z.re).abs()).fold(0.0, f64::max);
    let psi = if mu > 0.0 { -expm1(-core::f64::consts::TAU / mu) } else { 0.0 };
    vec![
        item(I::StabilityDegree, five(-first.z.re + 0.0, Unit::PerS)),
        item(I::OscillationIndex, five(mu, Unit::None)),
        item(I::Damping, five(psi, Unit::None)),
    ]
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
            indicators.push(IndicatorGroup { subject: task.subject(), items });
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
            let items = quality(&roots);
            indicators.push(IndicatorGroup { subject: task.subject(), items });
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

/// Ветви кривыми: у каждой свой параметр, ветвь может кончиться раньше, если
/// порядок упал. М-K-021.
fn branches(locus: &Locus, quantity: Option<Quantity>, c: &mut Columns) -> Vec<Curve> {
    let all = locus.branches();
    let longest = all.iter().map(|b| b.roots.len()).max().unwrap_or(0);
    let shared = c.add(locus.values()[..longest].to_vec());
    let one = |(j, branch): (usize, &tay4_core::roots::locus::Branch)| {
        let part = |f: fn(&Root) -> f64| branch.roots.iter().map(f).collect::<Vec<_>>();
        let (x, y) = (c.add(part(|r| r.z.re)), c.add(part(|r| r.z.im)));
        let n = branch.roots.len();
        let col = if n == longest { shared } else { c.add(locus.values()[..n].to_vec()) };
        let param = quantity.map(|quantity| Param { quantity, col });
        let id = format!("branch-{}", j + 1);
        Curve { param, ..curve(&id, CurveRole::Branch, x, y) }
    };
    all.iter().enumerate().map(one).collect()
}

/// Ответ годографа: готовый или прерванный. FR-ROO-008.
fn answer(
    task: &Task<'_>,
    along: Along<'_>,
    locus: &Locus,
    extra: impl FnOnce(&Locus, &mut StudyResult),
) -> Outcome {
    if locus.values().is_empty() {
        return Outcome::Cancelled(None);
    }
    let complete = locus.values().len() == along.values.len();
    let mut c = Columns::default();
    let mut curves = branches(locus, along.quantity, &mut c);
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
    let mut diagram = complex_plane(along.kind, curves, limits(locus));
    diagram.marks = marks;
    diagram.guides = vec![Guide::Vertical { x: 0.0 }];
    let mut notes = Vec::new();
    if !locus.converged() {
        notes.push(Problem::note(ReasonCode::RootsNotSeparated));
    }
    if along.quantity.is_some() {
        // Пересечения оси и Kкр ищет `core::quality::critical` (5.8)
        notes.push(Problem::note(ReasonCode::CriticalNotReady));
    }
    let mut meta = StudyResult {
        diagrams: vec![diagram],
        notes,
        subject: along.subject,
        ..StudyResult::default()
    };
    extra(locus, &mut meta);
    meta.notes.extend(task.pade_note());
    meta.complete = complete;
    let result = Envelope { meta, columns: c.0, blobs: Vec::new() };
    if complete { Outcome::Done(result) } else { Outcome::Cancelled(Some(result)) }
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
    answer(task, along, &locus, |locus, meta| {
        meta.indicators = letter_groups(locus, has_a, meta.subject.clone());
    })
}

/// Панель годографа: Kкр, затем показатели по корням для первого и последнего A.
/// FR-QLT-007.
fn letter_groups(locus: &Locus, has_a: bool, base: Vec<Subject>) -> Vec<IndicatorGroup> {
    use IndicatorId as I;
    let nodes = locus.values().iter().zip(locus.roots());
    let last = locus.values().len() - 1;
    nodes
        .enumerate()
        .filter(|(k, _)| *k == 0 || *k == last)
        .map(|(_, (&a, roots))| {
            let mut own = base.clone();
            let mut items = Vec::new();
            if has_a {
                own.insert(0, subject(Letter::A, &shortest_text(a)));
                items.extend(
                    [I::CriticalA, I::CriticalFrequency]
                        .map(|id| missing(id, ReasonCode::NotReady)),
                );
            }
            items.extend(quality(roots));
            IndicatorGroup { subject: own, items }
        })
        .collect()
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
    answer(task, along, &locus, |locus, meta| {
        let marks = &mut meta.diagrams[0].marks;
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
            put(MarkKind::Root, roots.as_slice());
            let items = quality(roots);
            meta.indicators = vec![IndicatorGroup { subject: meta.subject.clone(), items }];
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
}
