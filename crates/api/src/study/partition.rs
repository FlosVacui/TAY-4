//! D-разбиение по одной и по двум буквам (FR-ANL-008, FR-ANL-009; М-K-060…063).
//!
//! Сторону узла и границу решает счёт корней по Раусу. Число η дают сами корни
//! (М-K-012); там, где они не разделены, точка кривой пуста, и это сказано.

use tay4_control::slider::shortest_text;
use tay4_control::{BuildError, CharacteristicFamily, Letter, LetterValues, Scalar};
use tay4_core::grid::Grid;
use tay4_core::poly::Bounded;
use tay4_core::routh::{
    Degeneracy, EtaNode, NodeKind, NodePoly, Partition2, Segment, partition_1d_in_portions,
    partition_2d_in_rows,
};

use super::roots::escape_notes;
use super::routh::grid_number;
use super::{Task, degenerate_notes, done, subject};
use crate::Envelope;
use crate::diagram::{
    Axis, Curve, CurveRole, Diagram, DiagramKind, Frame, Guide, Join, Mark, MarkKind, MarkValue,
    PointCode, PointRun, Quantity, Range, Scale, TickRule, Viewport, Zoom,
};
use crate::number::{Unit, Value};
use crate::problem::{MsgCode, Problem, ReasonCode};
use crate::reply::StudyResult;
use crate::request::NodeGrid;
use crate::run::Sink;
use crate::system::NodeError;

/// Пределы числа узлов: по одной букве и на сторону сетки. М-K-061, М-K-062.
const NODES_1: u32 = 1000;
const NODES_2: u32 = 60;

/// Правый край, если его не задали: 2·|значение|, у нуля и пустого — 1.
/// FR-ANL-008.
fn default_end(value: &Scalar) -> String {
    let end = 2.0 * value.value().abs();
    // Удвоенное наибольшее f64 не представимо; у самых малых чисел запись
    // «минус нуль» дала бы пустой отрезок
    if end < 1e-300 { "1".into() } else { shortest_text(end.min(1.7e308)) }
}

fn nodes(task: &Task<'_>, letter: Letter, g: &NodeGrid, most: u32) -> Result<Grid, Problem> {
    let wrong = || Problem::new(MsgCode::M037);
    if !(2..=most).contains(&g.nodes) {
        return Err(wrong());
    }
    let to = if g.to.trim().is_empty() {
        default_end(&task.variant.letters.get(letter).number())
    } else {
        g.to.clone()
    };
    Grid::by_count(&grid_number(&g.from)?, &grid_number(&to)?, g.nodes as usize)
        .map_err(|_| wrong())
}

fn axis(quantity: Quantity, unit: Unit) -> Axis {
    Axis { quantity, unit, scale: Scale::Linear, ticks: TickRule::Nice125 }
}

fn quantity(letter: Letter) -> Quantity {
    if letter == Letter::B { Quantity::LetterB } else { Quantity::LetterA }
}

fn curve(id: &str, role: CurveRole, x: u32, y: u32) -> Curve {
    Curve {
        id: id.into(),
        role,
        axis: 0,
        x,
        y,
        param: None,
        join: Join::Line,
        runs: Vec::new(),
        jumps: Vec::new(),
        subject: Vec::new(),
    }
}

fn mark(kind: MarkKind, x: f64, y: f64) -> Mark {
    Mark { kind, x, y, axis: 0, curve: None, value: None, subject: Vec::new() }
}

fn ends(x: &[f64]) -> Range {
    // узлов не меньше двух, «до» больше «от»
    Range { from: x.first().copied().unwrap_or(0.0), to: x.last().copied().unwrap_or(1.0) }
}

fn count<'a>(all: impl Iterator<Item = &'a EtaNode>, kind: NodeKind) -> usize {
    all.filter(|x| x.kind == kind).count()
}

/// Числа панели: узлы, устойчивые, вырожденные по причинам. М-K-063.
fn counters(all: &[&EtaNode]) -> Result<Vec<Problem>, Problem> {
    let of = |kind| count(all.iter().copied(), kind);
    let zero = of(NodeKind::Degenerate(Degeneracy::ZeroPolynomial));
    let declared = of(NodeKind::Degenerate(Degeneracy::Declared));
    let degenerate = degenerate_notes(zero, declared);
    if zero + declared == all.len() {
        let why = if zero > declared {
            ReasonCode::LoopZeroCharacteristic
        } else {
            ReasonCode::LoopDegenerate
        };
        return Err(Problem::new(MsgCode::M038).because(why));
    }
    let nodes = Problem::note(ReasonCode::PartitionNodes)
        .count("count", all.len())
        .count("stable", of(NodeKind::Stable));
    Ok([vec![nodes], degenerate].concat())
}

fn missing_letter() -> Problem {
    Problem::new(MsgCode::M036)
}

/// Система в узлах D-разбиения.
struct Family<'a> {
    task: &'a Task<'a>,
    ready: CharacteristicFamily<'a>,
}

impl<'a> Family<'a> {
    fn new(task: &'a Task<'a>) -> Self {
        Self { task, ready: CharacteristicFamily::new(&task.variant, task.pade) }
    }

    fn letters(&self, a: Option<f64>, b: Option<f64>) -> Result<LetterValues, NodeError> {
        let own = self.task.values;
        let scalar = |x: Option<f64>, own: Scalar| x.map_or(Ok(own), Scalar::try_from);
        Ok(LetterValues { a: scalar(a, own.a)?, b: scalar(b, own.b)?, ..own })
    }

    /// Многочлен узла, те же биты и отказы, что у [`Task::node`], но дешевле. О
    /// запаздывании здесь не узнать: его замечает [`Task::node`] в крайних узлах.
    fn at(&self, a: Option<f64>, b: Option<f64>) -> Result<NodePoly, NodeError> {
        match self.ready.at(&self.letters(a, b)?) {
            Ok(d) => Ok(NodePoly::Poly(d)),
            Err(_) => self.task.node(a, b),
        }
    }

    /// То же и там, где 1 + R·G = 0: системы нет, а граница там бывает. Годограф ищет
    /// события по такому же многочлену, поэтому окна отвечают одинаково.
    fn beyond(&self, a: Option<f64>, b: Option<f64>) -> Result<NodePoly, NodeError> {
        match self.ready.beyond(&self.letters(a, b)?) {
            Ok(d) => Ok(NodePoly::Poly(d)),
            Err(_) => self.task.node(a, b),
        }
    }
}

/// η по одной букве: граница устойчивости и сторона узлов. М-K-061.
pub(super) fn one(
    task: &Task<'_>,
    letter: crate::diagram::Letter,
    range: &NodeGrid,
    sink: &mut dyn Sink,
) -> Result<Envelope<StudyResult>, Problem> {
    use crate::diagram::Letter as L;
    let [has_a, has_b] = task.linear_letters();
    let letter = match letter {
        L::A if has_a => Letter::A,
        L::B if has_b => Letter::B,
        _ => return Err(missing_letter()),
    };
    let grid = nodes(task, letter, range, NODES_1)?;
    let place = |x: f64| if letter == Letter::B { (None, Some(x)) } else { (Some(x), None) };
    let family = Family::new(task);
    for k in [0, grid.last()] {
        let (a, b) = place(grid.node(k).map_err(crate::problem::from_core)?);
        task.node(a, b).map_err(|e| e.problem())?;
    }
    let node = |x: f64| family.at(place(x).0, place(x).1);
    let beyond = |x: f64| family.beyond(place(x).0, place(x).1);
    let total = range.nodes;
    let eta_of = |d: &Bounded| task.stability_degree(d);
    let found = partition_1d_in_portions(&grid, node, beyond, eta_of, task.cancel, |from, part| {
        // узлов не больше 1000
        sink.progress((from + part.len()) as u32, total);
    });
    let found = found.map_err(|e| e.problem())?;
    let all: Vec<_> = found.nodes.iter().collect();
    let mut notes = counters(&all)?;

    let eta: Vec<f64> = found.nodes.iter().map(|n| n.eta.unwrap_or(f64::NAN)).collect();
    let runs = holes(&found.nodes);
    let lost = found.nodes.iter().filter(|n| n.eta.is_none() && has_number(n.kind)).count();
    if lost > 0 {
        notes.push(Problem::note(ReasonCode::EtaUnavailable).count("count", lost));
    }
    if found.boundaries.is_empty() && found.unresolved.is_empty() && found.escapes.is_empty() {
        notes.push(Problem::note(ReasonCode::NoCriticalValue));
    }
    let looped = |x: f64| {
        let letters = family.letters(place(x).0, place(x).1).ok();
        letters.is_some_and(|l| matches!(task.build(&l), Err(BuildError::DirectLoop(_))))
    };
    let name = if letter == Letter::B { "B" } else { "A" };
    notes.extend(escape_notes(&found.escapes, name, looped));
    notes.extend(unresolved(&found.x, &found.unresolved, name));
    notes.extend(task.pade_note());
    let stable: Vec<f64> = (found.x.iter().zip(&found.nodes))
        .filter(|(_, n)| n.kind == NodeKind::Stable)
        .map(|(x, _)| *x)
        .collect();
    let level = vec![0.0; stable.len()];
    let marks = found.boundaries.iter().map(|&x| Mark {
        value: Some(MarkValue {
            quantity: quantity(letter),
            value: Value::significant(x, Unit::None, 5),
        }),
        subject: vec![subject(letter, &shortest_text(x))],
        ..mark(MarkKind::Critical, x, 0.0)
    });
    let home = Viewport { x: ends(&found.x), y: vec![span(&eta)] };
    let diagram = Diagram {
        kind: DiagramKind::DPartition1,
        frame: Frame::Plain,
        x: axis(quantity(letter), Unit::None),
        y: vec![axis(Quantity::StabilityDegree, Unit::PerS)],
        curves: vec![
            Curve { runs, ..curve("eta", CurveRole::Main, 0, 1) },
            Curve { join: Join::None, ..curve("stableNodes", CurveRole::Second, 2, 3) },
        ],
        marks: marks.collect(),
        guides: vec![Guide::Level { axis: 0, y: 0.0 }],
        home,
        zoom: Zoom::Free,
    };
    // Буква графика — не «при каком значении», остальные — да
    let others = task.subject().into_iter().filter(|s| s.letter != subject(letter, "").letter);
    let meta = StudyResult {
        diagrams: vec![diagram],
        notes,
        subject: others.collect(),
        ..StudyResult::default()
    };
    Ok(Envelope { columns: vec![found.x, eta, stable, level], ..done(meta) })
}

/// Участки, где граница возможна, но не определена: молчать о них нельзя. Соседние
/// шаги — один участок, участков названо не больше трёх. BUG-013.
fn unresolved(x: &[f64], steps: &[(usize, usize)], name: &str) -> Vec<Problem> {
    let mut parts: Vec<(usize, usize)> = Vec::new();
    for &(a, b) in steps {
        match parts.last_mut() {
            Some(last) if last.1 >= a => last.1 = b,
            _ => parts.push((a, b)),
        }
    }
    let text = |k: usize| super::plot::number_text(x[k], 6);
    let note = |&(a, b): &(usize, usize)| {
        let note = Problem::note(ReasonCode::BoundaryUnresolvedAt);
        note.text("name", name).text("from", text(a)).text("to", text(b))
    };
    parts.iter().take(3).map(note).collect()
}

/// Есть ли у узла число η вообще: у вырожденного и без корней его не бывает.
const fn has_number(kind: NodeKind) -> bool {
    matches!(kind, NodeKind::Stable | NodeKind::Unstable | NodeKind::Boundary)
}

/// Пустые участки кривой η.
fn holes(nodes: &[EtaNode]) -> Vec<PointRun> {
    let mut runs: Vec<PointRun> = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        if n.eta.is_some() {
            continue;
        }
        let code = match n.kind {
            NodeKind::Degenerate(_) => PointCode::NotAssembled,
            NodeKind::NoRoots => PointCode::NoRoots,
            _ => PointCode::Unavailable,
        };
        // узлов не больше 1000
        let at = i as u32;
        match runs.last_mut() {
            Some(last) if last.to + 1 == at && last.code == code => last.to = at,
            _ => runs.push(PointRun { from: at, to: at, code, empty: true }),
        }
    }
    runs
}

/// Область по y: η с запасом, ноль всегда виден.
fn span(eta: &[f64]) -> Range {
    let finite = eta.iter().copied().filter(|v| v.is_finite());
    let (low, high) = finite.fold((0.0_f64, 0.0_f64), |(a, b), v| (a.min(v), b.max(v)));
    if low == high {
        return Range { from: -1.0, to: 1.0 };
    }
    let pad = 0.05 * (high - low);
    Range { from: low - pad, to: high + pad }
}

/// Устойчивые узлы и граница на плоскости (A, B). М-K-062.
pub(super) fn two(
    task: &Task<'_>,
    a: &NodeGrid,
    b: &NodeGrid,
    sink: &mut dyn Sink,
) -> Result<Envelope<StudyResult>, Problem> {
    if task.linear_letters() != [true, true] {
        return Err(missing_letter());
    }
    let (ga, gb) = (nodes(task, Letter::A, a, NODES_2)?, nodes(task, Letter::B, b, NODES_2)?);
    let family = Family::new(task);
    for (i, j) in [(0, 0), (ga.last(), 0), (0, gb.last()), (ga.last(), gb.last())] {
        let at = |g: &Grid, k| g.node(k).map_err(crate::problem::from_core);
        task.node(Some(at(&ga, i)?), Some(at(&gb, j)?)).map_err(|e| e.problem())?;
    }
    let node = |x: f64, y: f64| family.at(Some(x), Some(y));
    let beyond = |x: f64, y: f64| family.beyond(Some(x), Some(y));
    let eta = |d: &Bounded| task.stability_degree(d);
    let found = partition_2d_in_rows(&ga, &gb, node, beyond, eta, task.cancel, |j, _| {
        sink.progress(j as u32 + 1, b.nodes);
    });
    let found = found.map_err(|e| e.problem())?;
    let all: Vec<_> = found.rows.iter().flatten().collect();
    let mut notes = counters(&all)?;
    if !found.unresolved.is_empty() {
        let note = Problem::note(ReasonCode::CellsUnresolved);
        notes.push(note.count("count", found.unresolved.len()));
    }
    if found.segments.is_empty() && found.unresolved.is_empty() {
        notes.push(Problem::note(ReasonCode::NoCriticalValue));
    }
    notes.extend(task.pade_note());
    let (stable_a, stable_b) = stable_nodes(&found);
    let (line_a, line_b, runs) = boundary(&found.segments);
    let mut marks = Vec::new();
    let now = [task.values.a.value(), task.values.b.value()];
    let home = Viewport { x: ends(&found.a), y: vec![ends(&found.b)] };
    let inside = |r: Range, v: f64| r.from <= v && v <= r.to;
    if inside(home.x, now[0]) && inside(home.y[0], now[1]) {
        marks.push(Mark { subject: task.subject(), ..mark(MarkKind::Current, now[0], now[1]) });
    }
    let diagram = Diagram {
        kind: DiagramKind::DPartition2,
        frame: Frame::Plain,
        x: axis(Quantity::LetterA, Unit::None),
        y: vec![axis(Quantity::LetterB, Unit::None)],
        curves: vec![
            Curve { runs, ..curve("boundary", CurveRole::Main, 0, 1) },
            Curve { join: Join::None, ..curve("stableNodes", CurveRole::Second, 2, 3) },
        ],
        marks,
        guides: Vec::new(),
        home,
        zoom: Zoom::Free,
    };
    let meta = StudyResult { diagrams: vec![diagram], notes, ..StudyResult::default() };
    Ok(Envelope { columns: vec![line_a, line_b, stable_a, stable_b], ..done(meta) })
}

fn stable_nodes(found: &Partition2) -> (Vec<f64>, Vec<f64>) {
    let rows = found.rows.iter().zip(&found.b);
    rows.flat_map(|(row, &y)| row.iter().zip(&found.a).map(move |(n, &x)| (n, x, y)))
        .filter(|(n, ..)| n.kind == NodeKind::Stable)
        .map(|(_, x, y)| (x, y))
        .unzip()
}

/// Отрезки границы, сцепленные в ломаные. Между ломаными — пустая точка.
///
/// Общая точка соседних клеток — одно и то же число (М-K-062), поэтому концы
/// сравниваются по битам.
fn boundary(segments: &[Segment]) -> (Vec<f64>, Vec<f64>, Vec<PointRun>) {
    use std::collections::BTreeMap;
    let key = |p: (f64, f64)| (p.0.to_bits(), p.1.to_bits());
    let mut touching: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    for (i, s) in segments.iter().enumerate() {
        for p in s {
            touching.entry(key(*p)).or_default().push(i);
        }
    }
    let mut used = vec![false; segments.len()];
    let mut extend = |line: &mut Vec<(f64, f64)>| {
        while let Some(&end) = line.last() {
            let next = touching.get(&key(end)).and_then(|l| l.iter().find(|i| !used[**i]));
            let Some(&i) = next else { break };
            used[i] = true;
            let [p, q] = segments[i];
            line.push(if key(p) == key(end) { q } else { p });
        }
    };
    let (mut x, mut y, mut runs) = (Vec::new(), Vec::new(), Vec::new());
    for s in segments {
        // Сначала в одну сторону от начала отрезка, затем в другую
        let mut line = vec![s[0]];
        extend(&mut line);
        if line.len() == 1 {
            continue;
        }
        line.reverse();
        extend(&mut line);
        if !x.is_empty() {
            // отрезков не больше 2·59²
            let at = x.len() as u32;
            runs.push(PointRun { from: at, to: at, code: PointCode::Gap, empty: true });
            x.push(line[0].0);
            y.push(f64::NAN);
        }
        x.extend(line.iter().map(|p| p.0));
        y.extend(line.iter().map(|p| p.1));
    }
    (x, y, runs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_become_lines() {
        let s = |a: (f64, f64), b: (f64, f64)| [a, b];
        // Ломаная 0–1–2–3 не по порядку и отдельный отрезок
        let all = [
            s((1.0, 1.0), (2.0, 2.0)),
            s((9.0, 9.0), (8.0, 8.0)),
            s((3.0, 3.0), (2.0, 2.0)),
            s((0.0, 0.0), (1.0, 1.0)),
        ];
        let (x, y, runs) = boundary(&all);
        assert_eq!(x.len(), 4 + 1 + 2);
        assert_eq!(runs, [PointRun { from: 4, to: 4, code: PointCode::Gap, empty: true }]);
        assert!(y[4].is_nan());
        let mut line = x[..4].to_vec();
        if line[0] > line[3] {
            line.reverse();
        }
        assert_eq!(line, [0.0, 1.0, 2.0, 3.0]);
        // Замкнутая граница проходится один раз
        let ring =
            [s((0.0, 0.0), (1.0, 0.0)), s((1.0, 0.0), (1.0, 1.0)), s((1.0, 1.0), (0.0, 0.0))];
        let (x, _, runs) = boundary(&ring);
        assert_eq!((x.len(), runs.len()), (4, 0));
        assert_eq!(boundary(&[]), (vec![], vec![], vec![]));
    }

    #[test]
    fn holes_are_grouped_by_reason() {
        let node = |kind, eta| EtaNode { kind, eta };
        let gone = NodeKind::Degenerate(Degeneracy::Declared);
        let nodes = [
            node(NodeKind::Stable, None),
            node(NodeKind::Unstable, None),
            node(gone, None),
            node(NodeKind::Boundary, Some(0.0)),
            node(NodeKind::NoRoots, None),
        ];
        let run = |from, to, code| PointRun { from, to, code, empty: true };
        let want = [
            run(0, 1, PointCode::Unavailable),
            run(2, 2, PointCode::NotAssembled),
            run(4, 4, PointCode::NoRoots),
        ];
        assert_eq!(holes(&nodes), want);
    }
}
