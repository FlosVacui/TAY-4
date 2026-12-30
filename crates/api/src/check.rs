//! Проверка ответа перед отправкой (ADR-0004, раздел 4, п. 3): NaN бывает
//! только в столбцах кривых и только внутри пустого участка, бесконечностей
//! нет нигде, у отсутствующего значения есть причина.

use crate::Envelope;
use crate::diagram::{Curve, Diagram, Guide, Range};
use crate::reply::{Cell, Chunk, NodeIndicators, Row, StudyResult, Table};

/// Нарушение: что и где. Только для журнала и тестов.
pub type Violation = String;

/// Проверить ответ расчёта.
///
/// # Errors
/// Первое найденное нарушение.
pub fn check(result: &Envelope<StudyResult>) -> Result<(), Violation> {
    let r = &result.meta;
    for d in &r.diagrams {
        diagram(d, &result.columns).map_err(|e| format!("{:?}: {e}", d.kind))?;
    }
    for t in &r.tables {
        table(t).map_err(|e| format!("{:?}: {e}", t.kind))?;
    }
    for item in r.indicators.iter().flat_map(|g| &g.items) {
        let ok = match (&item.value, &item.reason) {
            (Some(v), _) => v.n.is_finite(),
            (None, reason) => reason.is_some(),
        };
        if !ok || item.at.is_some_and(|p| !p.x.is_finite() || !p.y.is_finite()) {
            return Err(format!("показатель {:?}", item.id));
        }
    }
    r.nodes.as_ref().map_or(Ok(()), |n| nodes(n, &result.columns))
}

/// Показатели узлов: столбцы одной длины, у пустого числа есть причина.
fn nodes(n: &NodeIndicators, columns: &[Vec<f64>]) -> Result<(), Violation> {
    let col = |i: u32| columns.get(i as usize).ok_or_else(|| format!("узлы: нет столбца {i}"));
    let at = col(n.at)?;
    ensure(at.iter().all(|x| x.is_finite()), || "узлы: параметр".into())?;
    for item in &n.items {
        let values = col(item.col)?;
        let named = |k: usize| item.notes.iter().any(|r| (r.from..=r.to).contains(&(k as u32)));
        let whole =
            values.iter().enumerate().all(|(k, v)| v.is_finite() || (v.is_nan() && named(k)));
        let inside = item.notes.iter().all(|r| r.from <= r.to && (r.to as usize) < at.len());
        ensure(values.len() == at.len() && whole && inside, || format!("узлы: {:?}", item.id))?;
    }
    Ok(())
}

/// Проверить кусок долгого счёта: он уходит в окно до итога.
///
/// # Errors
/// Первое найденное нарушение.
pub fn check_chunk(part: &Envelope<Chunk>) -> Result<(), Violation> {
    let col = |i: u32| part.columns.get(i as usize).ok_or_else(|| format!("нет столбца {i}"));
    for c in &part.meta.curves {
        curve(c, &part.columns).map_err(|e| format!("{}: {e}", c.id))?;
    }
    for p in &part.meta.points {
        let (x, y) = (col(p.x)?, col(p.y)?);
        let (from, to) = (p.from as usize, p.from as usize + x.len());
        let name = &p.curve;
        ensure(y.len() == x.len(), || format!("{name}: длины x и y"))?;
        // Номера участков и скачков — от начала кривой
        let inside = |i: u32| (from..to).contains(&(i as usize));
        let runs = p.runs.iter().all(|r| inside(r.from) && inside(r.to) && r.from <= r.to);
        ensure(runs && p.jumps.iter().all(|j| inside(j.at + 1)), || format!("{name}: номера"))?;
        for (i, (a, b)) in x.iter().zip(y).enumerate() {
            let at = (from + i) as u32;
            let hole = p.runs.iter().any(|r| r.empty && (r.from..=r.to).contains(&at));
            let ok =
                if hole { b.is_nan() && !a.is_infinite() } else { a.is_finite() && b.is_finite() };
            ensure(ok, || format!("{name}: точка {at}"))?;
        }
        if let Some(p) = p.param {
            let p = col(p)?;
            ensure(p.len() == x.len() && p.iter().all(|v| v.is_finite()), || {
                format!("{name}: параметр")
            })?;
        }
    }
    for r in &part.meta.rows {
        ensure(r.rows.iter().all(finite), || format!("{:?}: не число", r.table))?;
    }
    let home = part.meta.home.as_ref();
    ensure(home.is_none_or(|v| range(v.x) && v.y.iter().copied().all(range)), || {
        "исходная область".into()
    })
}

fn ensure(ok: bool, what: impl FnOnce() -> String) -> Result<(), Violation> {
    if ok { Ok(()) } else { Err(what()) }
}

fn range(r: Range) -> bool {
    r.from.is_finite() && r.to.is_finite() && r.from < r.to
}

fn diagram(d: &Diagram, columns: &[Vec<f64>]) -> Result<(), Violation> {
    ensure(matches!(d.y.len(), 1 | 2) && d.home.y.len() == d.y.len(), || "оси y".into())?;
    ensure(range(d.home.x) && d.home.y.iter().copied().all(range), || "исходная область".into())?;
    let axis = |a: u32| (a as usize) < d.y.len();
    for (i, c) in d.curves.iter().enumerate() {
        ensure(axis(c.axis), || format!("{}: ось", c.id))?;
        ensure(d.curves[..i].iter().all(|other| other.id != c.id), || format!("{}: повтор", c.id))?;
        curve(c, columns).map_err(|e| format!("{}: {e}", c.id))?;
    }
    for m in &d.marks {
        let value = m.value.is_none_or(|v| v.value.n.is_finite());
        let known = m.curve.as_ref().is_none_or(|id| d.curves.iter().any(|c| &c.id == id));
        let ok = m.x.is_finite() && m.y.is_finite() && value && axis(m.axis) && known;
        ensure(ok, || format!("отметка {:?}", m.kind))?;
    }
    for g in &d.guides {
        let ok = match *g {
            Guide::CriticalPoint | Guide::UnitCircle => true,
            Guide::Level { axis: a, y } => axis(a) && y.is_finite(),
            Guide::Band { axis: a, from, to } => axis(a) && range(Range { from, to }),
            Guide::Vertical { x } => x.is_finite(),
            Guide::MarginArc { phase } | Guide::CriticalLevel { phase } => phase.is_finite(),
        };
        ensure(ok, || format!("опорная линия {g:?}"))?;
    }
    Ok(())
}

fn curve(c: &Curve, columns: &[Vec<f64>]) -> Result<(), Violation> {
    let col = |i: u32| columns.get(i as usize).ok_or_else(|| format!("нет столбца {i}"));
    let (x, y) = (col(c.x)?, col(c.y)?);
    let n = x.len();
    ensure(y.len() == n, || "длины x и y".into())?;
    let mut next = 0_usize;
    let mut empty = vec![false; n];
    for run in &c.runs {
        let (from, to) = (run.from as usize, run.to as usize);
        ensure(next <= from && from <= to && to < n, || format!("участок {from}…{to}"))?;
        next = to + 1;
        if run.empty {
            empty[from..=to].fill(true);
        }
    }
    for (i, &hole) in empty.iter().enumerate() {
        let (a, b) = (x[i], y[i]);
        ensure(!a.is_infinite() && !b.is_infinite(), || format!("точка {i}: бесконечность"))?;
        ensure(b.is_nan() == hole && (hole || !a.is_nan()), || format!("точка {i}: NaN"))?;
    }
    if let Some(p) = c.param {
        let p = col(p.col)?;
        ensure(p.len() == n && p.iter().all(|v| v.is_finite()), || "параметр".into())?;
    }
    let mut last = None;
    for j in &c.jumps {
        let at = j.at as usize;
        let ok = at + 1 < n && x[at] == x[at + 1] && last < Some(at);
        ensure(ok, || format!("скачок {at}"))?;
        last = Some(at);
    }
    Ok(())
}

fn finite(row: &Row) -> bool {
    row.cells.iter().all(|c| match c {
        Cell::Value { value, .. } => value.n.is_finite(),
        Cell::Code { .. } | Cell::Empty { .. } | Cell::Blank {} => true,
    })
}

fn table(t: &Table) -> Result<(), Violation> {
    for (i, row) in t.rows.iter().enumerate() {
        ensure(row.cells.len() == t.columns.len(), || format!("строка {i}: число клеток"))?;
        ensure(finite(row), || format!("строка {i}: не число"))?;
    }
    ensure(t.columns.iter().all(|c| c.value.is_none_or(|v| v.n.is_finite())), || "заголовок".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::*;
    use crate::number::{Unit, Value};
    use crate::problem::{MsgCode, Problem};
    use crate::reply::{
        ChunkPoints, ChunkRows, ColumnSpec, Indicator, IndicatorGroup, IndicatorId, TableKind,
    };

    fn sample(x: Vec<f64>, y: Vec<f64>) -> Envelope<StudyResult> {
        let axis = Axis {
            quantity: Quantity::Time,
            unit: Unit::S,
            scale: Scale::Linear,
            ticks: TickRule::Nice125,
        };
        let one = Range { from: 0.0, to: 1.0 };
        let curve = Curve {
            id: "y".into(),
            role: CurveRole::Main,
            axis: 0,
            x: 0,
            y: 1,
            param: None,
            join: Join::Line,
            runs: Vec::new(),
            jumps: Vec::new(),
            subject: Vec::new(),
        };
        let diagram = Diagram {
            kind: DiagramKind::Process,
            frame: Frame::Plain,
            x: axis,
            y: vec![axis],
            curves: vec![curve],
            marks: Vec::new(),
            guides: Vec::new(),
            home: Viewport { x: one, y: vec![one] },
            zoom: Zoom::Process,
        };
        let meta =
            StudyResult { diagrams: vec![diagram], complete: true, ..StudyResult::default() };
        Envelope { meta, columns: vec![x, y], blobs: Vec::new() }
    }

    fn run(from: u32, to: u32, empty: bool) -> PointRun {
        PointRun { from, to, code: PointCode::Pole, empty }
    }

    #[test]
    fn nan_only_inside_an_empty_run() {
        let nan = f64::NAN;
        let ok = sample(vec![0.0, 1.0, 2.0], vec![1.0, 2.0, 3.0]);
        assert_eq!(check(&ok), Ok(()));
        let mut hole = sample(vec![0.0, 1.0, 2.0], vec![1.0, nan, 3.0]);
        assert!(check(&hole).is_err(), "NaN без участка");
        hole.meta.diagrams[0].curves[0].runs = vec![run(1, 1, false)];
        assert!(check(&hole).is_err(), "NaN в непустом участке");
        hole.meta.diagrams[0].curves[0].runs = vec![run(1, 1, true)];
        assert_eq!(check(&hole), Ok(()));
        hole.columns[1][1] = 5.0;
        assert!(check(&hole).is_err(), "число в пустом участке");
        assert!(check(&sample(vec![0.0, 1.0], vec![1.0, f64::INFINITY])).is_err());
        assert!(check(&sample(vec![0.0, nan], vec![1.0, 2.0])).is_err());
        assert!(check(&sample(vec![0.0], vec![1.0, 2.0])).is_err());
    }

    #[test]
    fn runs_and_jumps_are_ordered() {
        let mut s = sample(vec![0.0, 1.0, 1.0, 2.0], vec![0.0; 4]);
        let jump = |at| Jump { at, node: JumpNode::Left };
        s.meta.diagrams[0].curves[0].jumps = vec![jump(1)];
        assert_eq!(check(&s), Ok(()));
        s.meta.diagrams[0].curves[0].jumps = vec![jump(1), jump(1)];
        assert!(check(&s).is_err(), "повтор скачка");
        s.meta.diagrams[0].curves[0].jumps = vec![jump(2)];
        assert!(check(&s).is_err(), "абсциссы скачка разные");
        s.meta.diagrams[0].curves[0].jumps = Vec::new();
        s.meta.diagrams[0].curves[0].runs = vec![run(2, 3, false), run(1, 1, false)];
        assert!(check(&s).is_err(), "участки не по порядку");
        s.meta.diagrams[0].curves[0].runs = vec![run(3, 4, false)];
        assert!(check(&s).is_err(), "участок за концом");
    }

    #[test]
    fn missing_value_needs_a_reason() {
        let mut s = sample(vec![0.0], vec![0.0]);
        let mut item = Indicator {
            id: IndicatorId::GainMargin,
            value: None,
            reason: None,
            at: None,
            source: None,
        };
        let group = |item: &Indicator| IndicatorGroup {
            subject: Vec::new(),
            cycle: None,
            items: vec![item.clone()],
        };
        s.meta.indicators = vec![group(&item)];
        assert!(check(&s).is_err());
        item.reason = Some(Problem::new(MsgCode::M017));
        s.meta.indicators = vec![group(&item)];
        assert_eq!(check(&s), Ok(()));
        item.value = Some(Value::significant(f64::NAN, Unit::None, 5));
        s.meta.indicators = vec![group(&item)];
        assert!(check(&s).is_err());
    }

    /// Числа вне кривых: NaN в JSON стал бы `null` и дошёл бы до окна.
    #[test]
    fn numbers_outside_curves_are_finite() {
        let nan = f64::NAN;
        let five = |n| Value::significant(n, Unit::None, 5);
        let fails = |what: &str, spoil: &dyn Fn(&mut Diagram, &mut Vec<Vec<f64>>)| {
            let mut s = sample(vec![0.0, 1.0], vec![0.0, 1.0]);
            spoil(&mut s.meta.diagrams[0], &mut s.columns);
            assert!(check(&s).is_err(), "{what}");
        };
        let mark = |x, y, n| Mark {
            kind: MarkKind::Peak,
            axis: 0,
            x,
            y,
            curve: None,
            value: Some(MarkValue { quantity: Quantity::Time, value: five(n) }),
            subject: Vec::new(),
        };
        fails("отметка: x", &|d, _| d.marks.push(mark(nan, 0.0, 0.0)));
        fails("отметка: y", &|d, _| d.marks.push(mark(0.0, f64::INFINITY, 0.0)));
        fails("отметка: значение", &|d, _| d.marks.push(mark(0.0, 0.0, nan)));
        fails("отметка чужой кривой", &|d, _| {
            d.marks.push(Mark { curve: Some("нет".into()), ..mark(0.0, 0.0, 0.0) });
        });
        fails("область: x", &|d, _| d.home.x.to = nan);
        fails("область: y", &|d, _| d.home.y[0].from = f64::NEG_INFINITY);
        fails("область наизнанку", &|d, _| d.home.x = Range { from: 1.0, to: 0.0 });
        fails("линия", &|d, _| d.guides.push(Guide::Level { axis: 0, y: nan }));
        fails("параметр: NaN", &|d, c| {
            c.push(vec![0.0, nan]);
            d.curves[0].param = Some(Param { quantity: Quantity::Omega, col: 2 });
        });
        fails("параметр: длина", &|d, c| {
            c.push(vec![0.0]);
            d.curves[0].param = Some(Param { quantity: Quantity::Omega, col: 2 });
        });
        fails("два имени", &|d, _| d.curves.push(d.curves[0].clone()));
    }

    fn cells(n: f64) -> Vec<Row> {
        let value = Value::significant(n, Unit::None, 5);
        vec![Row {
            cells: vec![Cell::Value { value, code: None, near: None }],
            subject: Vec::new(),
        }]
    }

    #[test]
    fn tables_hold_numbers_only() {
        let table = |n| Table {
            kind: TableKind::Roots,
            columns: vec![ColumnSpec {
                quantity: Quantity::Re,
                unit: Unit::None,
                value: None,
                subject: Vec::new(),
            }],
            rows: cells(n),
            preamble: Vec::new(),
        };
        let mut s = sample(vec![0.0], vec![0.0]);
        s.meta.tables = vec![table(1.0)];
        assert_eq!(check(&s), Ok(()));
        s.meta.tables = vec![table(f64::NAN)];
        assert!(check(&s).is_err());
        s.meta.tables = vec![table(1.0)];
        s.meta.tables[0].rows[0].cells.clear();
        assert!(check(&s).is_err(), "клеток меньше, чем столбцов");
    }

    #[test]
    fn chunks_are_checked_like_results() {
        let points = |runs| ChunkPoints {
            curve: "y".into(),
            from: 10,
            x: 0,
            y: 1,
            param: None,
            runs,
            jumps: Vec::new(),
        };
        let chunk = |y, runs| Envelope {
            meta: Chunk { points: vec![points(runs)], ..Chunk::default() },
            columns: vec![vec![0.0, 1.0], vec![0.0, y]],
            blobs: Vec::new(),
        };
        assert_eq!(check_chunk(&chunk(1.0, Vec::new())), Ok(()));
        assert!(check_chunk(&chunk(f64::NAN, Vec::new())).is_err());
        assert_eq!(check_chunk(&chunk(f64::NAN, vec![run(11, 11, true)])), Ok(()));
        assert!(check_chunk(&chunk(1.0, vec![run(1, 1, false)])).is_err(), "номер не от начала");
        let mut short = chunk(1.0, Vec::new());
        short.columns[1].pop();
        assert!(check_chunk(&short).is_err());
        let rows = |n| ChunkRows { table: TableKind::Roots, from: 0, rows: cells(n) };
        let rows = |n| Envelope::new(Chunk { rows: vec![rows(n)], ..Chunk::default() });
        assert_eq!(check_chunk(&rows(1.0)), Ok(()));
        assert!(check_chunk(&rows(f64::INFINITY)).is_err());
        let x = Range { from: 0.0, to: f64::NAN };
        let home = Some(Viewport { x, y: vec![x] });
        assert!(check_chunk(&Envelope::new(Chunk { home, ..Chunk::default() })).is_err());
    }
}
