//! Раус на сетке A × B и определители Гурвица (FR-RTH-001…009).

use tay4_control::slider::shortest_text;
use tay4_control::{Letter, NumberText};
use tay4_core::grid::{Grid, GridNumber, ROUTH_LAST};
use tay4_core::poly::Bounded;
use tay4_core::routh::{
    Agreement, AxisProximity, Degeneracy, NodeResult, RouthTable, cross_check, hurwitz, routh,
    routh_table_in_rows,
};

use super::{Task, degenerate_notes, done, subject};
use crate::Envelope;
use crate::diagram::{Quantity, Subject};
use crate::number::{Unit, Value};
use crate::problem::{MsgCode, Problem, ReasonCode, from_core};
use crate::reply::{
    Cell, CellCode, Chunk, ChunkRows, ColumnSpec, NearAxis, Row, StudyResult, Table, TableKind,
};
use crate::request::StepGrid;
use crate::run::{Outcome, Sink};

/// Число поля диапазона.
pub(crate) fn grid_number(text: &str) -> Result<GridNumber, Problem> {
    // Грамматика та же, что у поля; пустое поле — ноль
    let number = NumberText::parse(text).map_err(|_| Problem::bad_request())?;
    let text = if number.text().is_empty() { "0" } else { number.text() };
    text.parse().map_err(from_core)
}

/// Узлы одной буквы. М-D-001, О-16.
pub(crate) fn steps(g: &StepGrid, last: usize) -> Result<Grid, Problem> {
    let read = |t: &String| grid_number(t);
    Ok(Grid::by_step(&read(&g.from)?, &read(&g.to)?, &read(&g.step)?, last))
}

/// Буква сетки: какая и её узлы.
type Axis = (Letter, Grid);

/// Буква идёт в сетку, если её просят и она есть в звеньях (М-D-002).
fn axis(letter: Letter, used: bool, range: Option<&StepGrid>) -> Result<Option<Axis>, Problem> {
    match range {
        Some(range) if used => Ok(Some((letter, steps(range, ROUTH_LAST)?))),
        _ => Ok(None),
    }
}

fn quantity(letter: Letter) -> Quantity {
    if letter == Letter::B { Quantity::LetterB } else { Quantity::LetterA }
}

fn whole(n: usize) -> Value {
    Value::fixed(n as f64, Unit::None, 0)
}

/// Клетка: число, метка вырождения или причина. М-D-010.
fn cell(result: &NodeResult) -> Cell {
    match result {
        NodeResult::Count { routh, proximity } => {
            let near = match proximity.state {
                AxisProximity::Exact => NearAxis::Exact,
                AxisProximity::Noise => NearAxis::Noise,
                AxisProximity::Away => NearAxis::Away,
                AxisProximity::Unresolved => NearAxis::Unresolved,
            };
            let code = match (routh.count.right, proximity.is_near()) {
                (0, false) => CellCode::Stable,
                (0, true) => CellCode::Border,
                _ => CellCode::Unstable,
            };
            Cell::Value { value: whole(routh.count.right), code: Some(code), near: Some(near) }
        }
        NodeResult::Degenerate(reason) => {
            let why = match reason {
                Degeneracy::ZeroPolynomial => ReasonCode::LoopZeroCharacteristic,
                Degeneracy::Declared => ReasonCode::LoopDegenerate,
            };
            let reason = Some(Problem::new(MsgCode::M011).because(why));
            Cell::Code { code: CellCode::Degenerate, reason }
        }
        NodeResult::Failed(e) => Cell::Empty { reason: from_core(*e) },
    }
}

fn number(task: &Task<'_>, x: f64) -> Value {
    Value::significant(x, Unit::None, task.digits)
}

/// Как таблица лежит на экране. Одна буква — столбиком: значение и число
/// корней. Две — строки B, столбцы A (FR-RTH-002).
struct Layout {
    a: Option<Axis>,
    b: Option<Axis>,
}

impl Layout {
    fn columns(&self, task: &Task<'_>) -> Result<Vec<ColumnSpec>, Problem> {
        let plain =
            |quantity| ColumnSpec { quantity, unit: Unit::None, value: None, subject: Vec::new() };
        Ok(match (&self.a, &self.b) {
            (Some((_, a)), Some(_)) => {
                let mut all = vec![plain(Quantity::LetterB)];
                for x in a.nodes().map_err(from_core)? {
                    all.push(ColumnSpec {
                        value: Some(number(task, x)),
                        subject: vec![subject(Letter::A, &shortest_text(x))],
                        ..plain(Quantity::LetterA)
                    });
                }
                all
            }
            (Some((l, _)), None) | (None, Some((l, _))) => {
                vec![plain(quantity(*l)), plain(Quantity::RightRoots)]
            }
            (None, None) => vec![plain(Quantity::RightRoots)],
        })
    }

    /// Строки экрана из строки ядра: `y` — значение B, `x` — значения A.
    fn rows(&self, task: &Task<'_>, x: &[f64], y: f64, cells: &[NodeResult]) -> Vec<Row> {
        let head = |v| Cell::Value { value: number(task, v), code: None, near: None };
        let row = |letter: Letter, v: f64, cells: Vec<Cell>| Row {
            cells: [vec![head(v)], cells].concat(),
            subject: vec![subject(letter, &shortest_text(v))],
        };
        match (&self.a, &self.b) {
            (Some(_), None) => {
                x.iter().zip(cells).map(|(&v, c)| row(Letter::A, v, vec![cell(c)])).collect()
            }
            (_, Some(_)) => vec![row(Letter::B, y, cells.iter().map(cell).collect())],
            (None, None) => {
                vec![Row { cells: cells.iter().map(cell).collect(), subject: Vec::new() }]
            }
        }
    }
}

/// Таблица Рауса по строкам: готовые уходят в окно по ходу счёта.
pub(super) fn grid(
    task: &Task<'_>,
    a: Option<&StepGrid>,
    b: Option<&StepGrid>,
    sink: &mut dyn Sink,
) -> Outcome {
    match table(task, a, b, sink) {
        Ok((result, true)) => Outcome::Done(result),
        Ok((result, false)) => Outcome::Cancelled(Some(result)),
        Err(problem) => Outcome::Failed(problem, None),
    }
}

fn table(
    task: &Task<'_>,
    a: Option<&StepGrid>,
    b: Option<&StepGrid>,
    sink: &mut dyn Sink,
) -> Result<(Envelope<StudyResult>, bool), Problem> {
    let [has_a, has_b] = task.linear_letters();
    let layout = Layout { a: axis(Letter::A, has_a, a)?, b: axis(Letter::B, has_b, b)? };
    // Буква вне сетки остаётся при своём значении
    let own = |letter| {
        let text = task.variant.letters.get(letter).text();
        grid_number(text).map(|x| Grid::single(&x))
    };
    let grid_of = |axis: &Option<Axis>, letter| match axis {
        Some((_, grid)) => Ok(grid.clone()),
        None => own(letter),
    };
    let (ga, gb) = (grid_of(&layout.a, Letter::A)?, grid_of(&layout.b, Letter::B)?);
    let x = ga.nodes().map_err(from_core)?;
    let y = gb.nodes().map_err(from_core)?;
    let preamble: Vec<Subject> = {
        let in_grid = |s: &Subject| {
            (s.letter == crate::diagram::Letter::A && layout.a.is_some())
                || (s.letter == crate::diagram::Letter::B && layout.b.is_some())
        };
        task.subject().into_iter().filter(|s| !in_grid(s)).collect()
    };
    let frame = Table {
        kind: TableKind::Routh,
        columns: layout.columns(task)?,
        rows: Vec::new(),
        preamble,
    };
    let empty = StudyResult { tables: vec![frame.clone()], ..StudyResult::default() };
    sink.begin(Envelope::new(empty));
    // Значение буквы вне сетки берётся точно, а не через f64 узла
    let pick = |axis: &Option<Axis>, v: f64| axis.is_some().then_some(v);
    let node = |a: f64, b: f64| task.node(pick(&layout.a, a), pick(&layout.b, b));
    let mut sent = 0_u32;
    let mut rows = Vec::new();
    // строк не больше 20
    let total = y.len() as u32;
    let groups = |d: &Bounded, level| task.root_groups(d, level);
    let found = routh_table_in_rows(&ga, &gb, node, groups, task.cancel, |j, cells| {
        let more = layout.rows(task, &x, y[j], cells);
        let part = ChunkRows { table: TableKind::Routh, from: sent, rows: more.clone() };
        sent += more.len() as u32;
        rows.extend(more);
        sink.chunk(Envelope::new(Chunk { rows: vec![part], ..Chunk::default() }));
        sink.progress(j as u32 + 1, total);
    });
    let found = found.map_err(|e| e.problem())?;
    let complete = !found.is_partial();
    let meta = StudyResult {
        tables: vec![Table { rows, ..frame }],
        notes: notes(&found).into_iter().chain(task.pade_note()).collect(),
        complete,
        ..StudyResult::default()
    };
    Ok((Envelope::new(meta), complete))
}

/// Итоговая строка: вырожденные узлы по причинам и клетки, у которых близость к
/// оси не определена.
fn notes(table: &RouthTable) -> Vec<Problem> {
    let mut notes = degenerate_notes(
        table.degenerate(Degeneracy::ZeroPolynomial),
        table.degenerate(Degeneracy::Declared),
    );
    let unresolved = |x: &&NodeResult| {
        matches!(x, NodeResult::Count { proximity, .. }
            if proximity.state == AxisProximity::Unresolved)
    };
    let count = table.rows.iter().flatten().filter(unresolved).count();
    if count > 0 {
        notes.push(Problem::note(ReasonCode::AxisUnresolved).count("count", count));
    }
    notes
}

/// Десятичный порядок, до которого значение помещается в обычное f64.
const PLAIN_EXPONENT: i64 = 300;

/// Определители Δ₁…Δₘ. М-D-012, М-D-013.
pub(super) fn hurwitz_table(task: &Task<'_>) -> Result<Envelope<StudyResult>, Problem> {
    let model = task.model()?;
    let d = model.characteristic();
    let minors = hurwitz(d, task.cancel).map_err(from_core)?;
    let count = routh(d, task.cancel).map_err(from_core)?;
    let agreement = cross_check(d, &count, &minors, task.cancel).map_err(from_core)?;
    let rows = minors.minors().iter().zip(1..).map(|(m, k)| {
        let (n, exp10) = m.decimal();
        let value = if exp10.abs() <= PLAIN_EXPONENT {
            let (mantissa, exponent) = m.parts();
            // |порядок| не больше 1000: приведение точно
            number(task, mantissa.ldexp(exponent as i32).to_f64())
        } else {
            // порядок определителя — сотни, у предельных входов — десятки тысяч
            Value { exp10: Some(exp10 as i32), ..number(task, n) }
        };
        let cell = |value| Cell::Value { value, code: None, near: None };
        Row { cells: vec![cell(whole(k)), cell(value)], subject: Vec::new() }
    });
    let column =
        |quantity| ColumnSpec { quantity, unit: Unit::None, value: None, subject: Vec::new() };
    let table = Table {
        kind: TableKind::Hurwitz,
        columns: vec![column(Quantity::Number), column(Quantity::Determinant)],
        rows: rows.collect(),
        preamble: task.subject(),
    };
    let rounding = match agreement {
        Agreement::Same => None,
        Agreement::InputRounding => Some(Problem::note(ReasonCode::HurwitzRounding)),
    };
    let notes = rounding.into_iter().chain(task.pade_note()).collect();
    Ok(done(StudyResult { tables: vec![table], notes, ..StudyResult::default() }))
}
