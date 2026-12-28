//! Сборка ответов контракта из чисел эталона.

use tay4_api::Envelope;
use tay4_api::diagram::*;
use tay4_api::formula::{MathNode, Term};
use tay4_api::number::{Unit, Value};
use tay4_api::problem::{MsgCode, Position, Problem, ReasonCode};
use tay4_api::reply::*;
use tay4_api::request::StepGrid;
use tay4_core::math::{exp10, log10};

use super::fixture::Fixture;
use super::system::Linear;

const DEGREE: f64 = 180.0 / core::f64::consts::PI;

/// Столбцы ответа.
#[derive(Default)]
pub(crate) struct Columns(Vec<Vec<f64>>);

impl Columns {
    pub(crate) fn add(&mut self, column: Vec<f64>) -> Col {
        self.0.push(column);
        self.0.len() as Col - 1
    }
    fn get(&self, i: Col) -> &[f64] {
        &self.0[i as usize]
    }
}

pub(crate) fn line(id: &str, role: CurveRole, x: Col, y: Col) -> Curve {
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

fn axis(quantity: Quantity, unit: Unit) -> Axis {
    let ticks = if quantity == Quantity::Phase { TickRule::Phase } else { TickRule::Nice125 };
    Axis { quantity, unit, scale: Scale::Linear, ticks }
}

/// Диаграмма вида `kind` с кривыми, вписанными с запасом.
pub(crate) fn diagram(kind: DiagramKind, curves: Vec<Curve>, c: &Columns) -> Diagram {
    use DiagramKind as K;
    let omega = Axis {
        scale: Scale::Log10,
        ticks: TickRule::Decades,
        ..axis(Quantity::Omega, Unit::RadPerS)
    };
    let (re, im) = (axis(Quantity::Re, Unit::None), axis(Quantity::Im, Unit::None));
    let time = axis(Quantity::Time, Unit::S);
    let level = axis(Quantity::Decibel, Unit::DB);
    let phase = axis(Quantity::Phase, Unit::Deg);
    let (frame, x, y, zoom) = match kind {
        K::Nyquist | K::Harmonic => (Frame::Equal, re, vec![im], Zoom::Free),
        K::RootLocus | K::RootLocusK | K::PoleZero => (Frame::Equal, re, vec![im], Zoom::Free),
        K::Bode | K::ClosedBode => (Frame::Plain, omega, vec![level, phase], Zoom::None),
        K::Sensitivity => (Frame::Plain, omega, vec![level], Zoom::None),
        K::Nichols => (Frame::Plain, phase, vec![level], Zoom::Free),
        K::Magnitude => {
            let omega = axis(Quantity::Omega, Unit::RadPerS);
            (Frame::Plain, omega, vec![axis(Quantity::Modulus, Unit::None)], Zoom::NonNegative)
        }
        K::PhasePortrait => {
            let y = axis(Quantity::Signal, Unit::None);
            (Frame::Plain, y, vec![axis(Quantity::Derivative, Unit::PerS)], Zoom::Free)
        }
        K::DescribingFunction => {
            let a = axis(Quantity::Amplitude, Unit::None);
            (Frame::Plain, a, vec![axis(Quantity::Re, Unit::None)], Zoom::Free)
        }
        K::MinimumError => {
            (Frame::Plain, time, vec![axis(Quantity::Error, Unit::None)], Zoom::Process)
        }
        _ => (Frame::Plain, time, vec![axis(Quantity::Signal, Unit::None)], Zoom::Process),
    };
    let points: Vec<_> = curves.iter().map(|k| (c.get(k.x), c.get(k.y), k.axis as usize)).collect();
    let mut home = tay4_api::area::fit(&points, y.len(), x.scale, kind == K::Nyquist, None);
    if matches!(zoom, Zoom::Process | Zoom::NonNegative) {
        home.x.from = 0.0;
        home.x.to = points.iter().flat_map(|p| p.0).fold(0.0, |m, &v| v.max(m));
    }
    Diagram { kind, frame, x, y, curves, marks: Vec::new(), guides: Vec::new(), home, zoom }
}

pub(crate) fn envelope(diagram: Diagram, columns: Columns) -> Envelope<StudyResult> {
    let meta = StudyResult { diagrams: vec![diagram], complete: true, ..StudyResult::default() };
    Envelope { meta, columns: columns.0, blobs: Vec::new() }
}

fn subject(fx: &Fixture) -> Vec<Subject> {
    let l = &fx.system.letters;
    [(Letter::A, &l.a), (Letter::B, &l.b)]
        .into_iter()
        .filter_map(|(letter, text)| Some(Subject { letter, text: text.clone()? }))
        .collect()
}

/// Панель «Показатели»: пять значащих цифр (М-K-121).
fn five(n: f64, unit: Unit) -> Value {
    Value::significant(n, unit, 5)
}

fn item(id: IndicatorId, value: Value) -> Indicator {
    Indicator { id, value: Some(value), reason: None, at: None, source: None }
}

/// Установившееся значение по хвосту кривой.
pub(crate) fn tail(y: f64) -> IndicatorGroup {
    let source = Some(IndicatorSource::Tail);
    let steady = Indicator { source, ..item(IndicatorId::SteadyState, five(y, Unit::None)) };
    IndicatorGroup { subject: Vec::new(), cycle: None, items: vec![steady] }
}

fn missing(id: IndicatorId, reason: ReasonCode) -> Indicator {
    let reason = Some(Problem::field(reason).severity(tay4_api::problem::Severity::Info));
    Indicator { id, value: None, reason, at: None, source: None }
}

fn group(fx: &Fixture, items: Vec<Indicator>) -> Vec<IndicatorGroup> {
    vec![IndicatorGroup { subject: subject(fx), cycle: None, items }]
}

pub(crate) fn summary(fx: &Fixture) -> Envelope<StudyResult> {
    let re = fx.num("roots", "re");
    let right = re.iter().filter(|r| **r > 0.0).count() as u32;
    let taus = [("TauW", Position::W), ("TauH", Position::H), ("TauG", Position::G)];
    // Порядок характеристического многочлена, вместе с дробью Паде (М-B-032).
    // У систем оракула запаздывания нет, и он равен порядку процесса
    let window = if fx.has("scheme", "order") { "scheme" } else { "cls" };
    let delayed: Vec<_> =
        taus.iter().filter(|(q, _)| fx.one("cls", q) != 0.0).map(|(_, p)| *p).collect();
    let summary = Summary {
        order: fx.int(window, "order")[0] as u32,
        // Образцы сняты с Паде 4
        pade: (!delayed.is_empty()).then_some(4),
        state: if right > 0 { StabilityState::Unstable } else { StabilityState::Stable },
        right,
        nonlinear: fx.int("input", "NL")[0] == 1,
        negative: fx.system.elements[..4]
            .iter()
            .flat_map(|e| &e.params)
            .any(|p| p.starts_with('-')),
        delayed,
        problems: Vec::new(),
    };
    let meta = StudyResult { summary: Some(summary), complete: true, ..StudyResult::default() };
    Envelope::new(meta)
}

// ------------------------------------------------------------------ формулы

fn sym(text: &str) -> MathNode {
    MathNode::Sym { text: text.into() }
}

/// Число с шестью значащими цифрами (FR-SCH-027), с точкой и дефисом.
fn number(n: f64) -> MathNode {
    let value = Value::significant(n, Unit::None, 6);
    let text = tay4_api::number::format_value(&value, tay4_api::number::Lang::En).unwrap();
    MathNode::Num { text: text.replace('\u{2212}', "-") }
}

fn polynomial(p: &[f64]) -> MathNode {
    let top = p.len() - 1;
    let items: Vec<_> = p
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != 0.0)
        .map(|(i, &c)| {
            let power = top - i;
            let base = match power {
                0 => None,
                1 => Some(sym("p")),
                n => Some(MathNode::Pow {
                    base: Box::new(sym("p")),
                    exp: Box::new(MathNode::Num { text: n.to_string() }),
                }),
            };
            let node = match base {
                None => number(c.abs()),
                Some(base) if c.abs() == 1.0 => base,
                Some(base) => MathNode::Mul { items: vec![number(c.abs()), base] },
            };
            Term { minus: c < 0.0, node }
        })
        .collect();
    MathNode::Sum { items }
}

fn fraction([num, den]: &[Vec<f64>; 2]) -> MathNode {
    MathNode::Frac { num: Box::new(polynomial(num)), den: Box::new(polynomial(den)) }
}

pub(crate) fn formulas(s: &Linear) -> Envelope<StudyResult> {
    let mut formulas = Vec::new();
    let mut add = |id, node| formulas.push(NamedFormula { id, node });
    if s.delay == 0.0 {
        if s.has_open() {
            add(FormulaId::Open, fraction(&s.open));
        }
        add(FormulaId::Closed, fraction(&s.closed));
        add(FormulaId::Characteristic, polynomial(&s.closed[1]));
    } else {
        // e^(−τp)
        let power = MathNode::Mul { items: vec![number(s.delay), sym("p")] };
        let power = MathNode::Sum { items: vec![Term { minus: true, node: power }] };
        let shift = MathNode::Pow { base: Box::new(sym("e")), exp: Box::new(power) };
        let above = MathNode::Mul { items: vec![polynomial(&s.open[0]), shift.clone()] };
        let MathNode::Sum { mut items } = polynomial(&s.open[1]) else { unreachable!() };
        items.push(Term { minus: false, node: above.clone() });
        let below = MathNode::Sum { items };
        add(FormulaId::Open, MathNode::Mul { items: vec![fraction(&s.open), shift] });
        let closed = MathNode::Frac { num: Box::new(above), den: Box::new(below.clone()) };
        add(FormulaId::Closed, closed);
        add(FormulaId::Characteristic, below);
    }
    Envelope::new(StudyResult { formulas, complete: true, ..StudyResult::default() })
}

// ------------------------------------------------------------------ таблицы

fn column(quantity: Quantity, unit: Unit) -> ColumnSpec {
    ColumnSpec { quantity, unit, value: None, subject: Vec::new() }
}

fn cell(value: Value) -> Cell {
    Cell::Value { value, code: None, near: None }
}

fn row(cells: Vec<Cell>) -> Row {
    Row { cells, subject: Vec::new() }
}

fn whole(n: usize) -> Cell {
    cell(Value::fixed(n as f64, Unit::None, 0))
}

fn only_table(table: Table, indicators: Vec<IndicatorGroup>) -> Envelope<StudyResult> {
    let meta =
        StudyResult { tables: vec![table], indicators, complete: true, ..StudyResult::default() };
    Envelope::new(meta)
}

fn root_quality(fx: &Fixture) -> Vec<Indicator> {
    use IndicatorId as I;
    if fx.int("rootq", "stable")[0] == 0 {
        return [I::StabilityDegree, I::OscillationIndex, I::Damping]
            .map(|id| missing(id, ReasonCode::Unstable))
            .into();
    }
    let one = |q| fx.one("rootq", q);
    vec![
        item(I::StabilityDegree, five(one("eta"), Unit::PerS)),
        item(I::OscillationIndex, five(one("mu"), Unit::None)),
        item(I::Damping, five(one("psi"), Unit::None)),
    ]
}

/// `who`: `c` — замкнутая система, `o` — разомкнутая.
pub(crate) fn root_table(fx: &Fixture, who: char) -> Envelope<StudyResult> {
    let columns = vec![
        column(Quantity::Number, Unit::None),
        column(Quantity::Re, Unit::None),
        column(Quantity::Im, Unit::None),
    ];
    let mut rows = Vec::new();
    if fx.has("roottab", &format!("{who}den.re")) {
        let part = |q: &str| fx.num("roottab", &format!("{who}den.{q}"));
        for (k, (re, im)) in part("re").into_iter().zip(part("im")).enumerate() {
            let number = |n| cell(five(n, Unit::None));
            rows.push(row(vec![whole(k + 1), number(re), number(im)]));
        }
    }
    let table = Table { kind: TableKind::Roots, columns, rows, preamble: subject(fx) };
    let indicators = if who == 'c' { group(fx, root_quality(fx)) } else { Vec::new() };
    only_table(table, indicators)
}

pub(crate) fn hurwitz(fx: &Fixture) -> Envelope<StudyResult> {
    let columns =
        vec![column(Quantity::Number, Unit::None), column(Quantity::Determinant, Unit::None)];
    let list = fx.num("routh", "hurwitz");
    let rows = list.iter().enumerate();
    let rows = rows.map(|(k, &d)| row(vec![whole(k + 1), cell(five(d, Unit::None))])).collect();
    only_table(Table { kind: TableKind::Hurwitz, columns, rows, preamble: subject(fx) }, Vec::new())
}

pub(crate) fn letter_text(n: f64) -> String {
    // Узлы сетки CONTROL 2 накоплены в Extended; здесь — запись узла
    let value = Value::significant(n, Unit::None, 10);
    tay4_api::number::format_value(&value, tay4_api::number::Lang::En)
        .unwrap()
        .replace('\u{2212}', "-")
}

pub(crate) fn routh(fx: &Fixture) -> Envelope<StudyResult> {
    let (count, zero) = (fx.int("rthgrid", "count"), fx.int("rthgrid", "zero"));
    let a = fx.num("rthgrid", "A");
    let columns =
        vec![column(Quantity::LetterA, Unit::None), column(Quantity::RightRoots, Unit::None)];
    let rows = (0..a.len())
        .map(|i| {
            let right = Value::fixed(count[i] as f64, Unit::None, 0);
            let code = match (count[i], zero[i]) {
                (0, 0) => CellCode::Stable,
                (0, _) => CellCode::Border,
                _ => CellCode::Unstable,
            };
            let state = Cell::Value { value: right, code: Some(code), near: None };
            Row {
                cells: vec![cell(five(a[i], Unit::None)), state],
                subject: vec![Subject { letter: Letter::A, text: letter_text(a[i]) }],
            }
        })
        .collect();
    only_table(Table { kind: TableKind::Routh, columns, rows, preamble: Vec::new() }, Vec::new())
}

pub(crate) fn frequencies(fx: &Fixture) -> Envelope<StudyResult> {
    let f = Frequencies::read(fx);
    let columns = vec![
        column(Quantity::Omega, Unit::RadPerS),
        column(Quantity::Decibel, Unit::DB),
        column(Quantity::Phase, Unit::Deg),
    ];
    let mut rows = Vec::new();
    let mut add = |w, l, p| {
        let cells = [(w, Unit::RadPerS), (l, Unit::DB), (p, Unit::Deg)];
        rows.push(row(cells.map(|(n, unit)| cell(five(n, unit))).to_vec()));
    };
    if let Some((w, margin)) = f.gain {
        add(w, 0.0, margin - 180.0);
    }
    if let Some((w, margin)) = f.phase {
        add(w, -margin, -180.0);
    }
    let notes = if rows.is_empty() { vec![Problem::new(MsgCode::M017)] } else { Vec::new() };
    let table = Table { kind: TableKind::Frequencies, columns, rows, preamble: subject(fx) };
    let mut out = only_table(table, group(fx, f.indicators(DiagramKind::Bode)));
    out.meta.notes = notes;
    out
}

pub(crate) fn minimum(fx: &Fixture) -> Envelope<StudyResult> {
    let get = |q| fx.num("min", q);
    let (a, b, i1, i2, tr) = (get("A"), get("B"), get("I1"), get("I2"), get("tr"));
    let best = fx.num("min", "best.A");
    let columns = vec![
        column(Quantity::LetterA, Unit::None),
        column(Quantity::Integral1, Unit::None),
        column(Quantity::Integral2, Unit::None),
        column(Quantity::SettlingTime, Unit::S),
    ];
    let rows = (0..a.len())
        .map(|k| {
            // Критерии идут в том же порядке: I₁, I₂, tр
            let of = |v: f64, unit, criterion: usize| {
                let code = (best.get(criterion) == Some(&a[k])).then_some(CellCode::Best);
                Cell::Value { value: five(v, unit), code, near: None }
            };
            Row {
                cells: vec![
                    cell(five(a[k], Unit::None)),
                    of(i1[k], Unit::None, 0),
                    of(i2[k], Unit::None, 1),
                    of(tr[k], Unit::S, 2),
                ],
                subject: vec![
                    Subject { letter: Letter::A, text: letter_text(a[k]) },
                    Subject { letter: Letter::B, text: letter_text(b[k]) },
                ],
            }
        })
        .collect();
    let mut c = Columns::default();
    let e = fx.num("cls", "e");
    let t = c.add(fx.num("cls", "t")[..e.len()].to_vec());
    let curve =
        Curve { subject: subject(fx), ..line("variant-0-0", CurveRole::Branch, t, c.add(e)) };
    let mut out = envelope(diagram(DiagramKind::MinimumError, vec![curve], &c), c);
    out.meta.tables = vec![Table { kind: TableKind::Minimum, columns, rows, preamble: Vec::new() }];
    out
}

// ------------------------------------------------------------------ корни

fn mark(kind: MarkKind, x: f64, y: f64) -> Mark {
    Mark { kind, x, y, axis: 0, curve: None, value: None, subject: Vec::new() }
}

pub(crate) fn pole_zero(fx: &Fixture) -> Envelope<StudyResult> {
    let mut c = Columns::default();
    let mut curves = Vec::new();
    let mut marks = Vec::new();
    for (id, part, kind) in [("poles", "cden", MarkKind::Pole), ("zeros", "cnum", MarkKind::Zero)] {
        if !fx.has("roottab", &format!("{part}.re")) {
            continue;
        }
        let get = |q| fx.num("roottab", &format!("{part}.{q}"));
        let (re, im) = (get("re"), get("im"));
        marks.extend(re.iter().zip(&im).map(|(&x, &y)| mark(kind, x, y)));
        let (x, y) = (c.add(re), c.add(im));
        curves.push(Curve { join: Join::None, ..line(id, CurveRole::Main, x, y) });
    }
    let mut d = diagram(DiagramKind::PoleZero, curves, &c);
    d.marks = marks;
    d.guides = vec![Guide::Vertical { x: 0.0 }];
    let mut out = envelope(d, c);
    out.meta.indicators = group(fx, root_quality(fx));
    out
}

pub(crate) fn locus(fx: &Fixture) -> Envelope<StudyResult> {
    let a = fx.num("god", "A");
    let (re, im) = (fx.num("god", "re"), fx.num("god", "im"));
    let n = re.len() / a.len();
    // Ветвь — корни соседних шагов, ближайшие друг к другу
    let mut branches: Vec<Vec<(f64, f64)>> = (0..n).map(|j| vec![(re[j], im[j])]).collect();
    for k in 1..a.len() {
        let mut free: Vec<_> = (0..n).map(|j| (re[k * n + j], im[k * n + j])).collect();
        for branch in &mut branches {
            let (x, y) = branch[k - 1];
            let far = |p: &(f64, f64)| (p.0 - x) * (p.0 - x) + (p.1 - y) * (p.1 - y);
            let best = (0..free.len()).min_by(|&i, &j| far(&free[i]).total_cmp(&far(&free[j])));
            branch.push(free.swap_remove(best.unwrap()));
        }
    }
    let mut c = Columns::default();
    let step = c.add(a.clone());
    let mut curves = Vec::new();
    let mut marks = Vec::new();
    for (j, branch) in branches.iter().enumerate() {
        let id = format!("branch-{}", j + 1);
        for (k, &(x, y)) in branch.iter().enumerate() {
            let subject = vec![Subject { letter: Letter::A, text: letter_text(a[k]) }];
            marks.push(Mark { curve: Some(id.clone()), subject, ..mark(MarkKind::Root, x, y) });
        }
        let x = c.add(branch.iter().map(|p| p.0).collect());
        let y = c.add(branch.iter().map(|p| p.1).collect());
        let param = Some(Param { quantity: Quantity::LetterA, col: step });
        curves.push(Curve { param, ..line(&id, CurveRole::Branch, x, y) });
    }
    let mut d = diagram(DiagramKind::RootLocus, curves, &c);
    d.guides = vec![Guide::Vertical { x: 0.0 }];
    use IndicatorId as I;
    let mut items = Vec::new();
    if fx.has("god", "Acr") && fx.one("god", "Acr") > 0.0 {
        let (critical, omega) = (fx.one("god", "Acr"), fx.one("god", "wcr"));
        for y in [omega, -omega] {
            let subject = vec![Subject { letter: Letter::A, text: letter_text(critical) }];
            marks.push(Mark { subject, ..mark(MarkKind::Critical, 0.0, y) });
        }
        items.push(item(I::CriticalA, five(critical, Unit::None)));
        items.push(item(I::CriticalFrequency, five(omega, Unit::RadPerS)));
    } else {
        items.push(missing(I::CriticalA, ReasonCode::NoCriticalValue));
        items.push(missing(I::CriticalFrequency, ReasonCode::NoCriticalValue));
    }
    items.extend(root_quality(fx));
    d.marks = marks;
    let mut out = envelope(d, c);
    out.meta.indicators = group(fx, items);
    out
}

// ------------------------------------------------------------------ частоты

/// Запасы: частота и запас; `None` — перехода нет.
struct Frequencies {
    gain: Option<(f64, f64)>,
    phase: Option<(f64, f64)>,
}

impl Frequencies {
    fn read(fx: &Fixture) -> Self {
        let has = |q| fx.int("freqq", q)[0] == 1;
        let pair = |w, m| (fx.one("freqq", w), fx.one("freqq", m));
        Self {
            gain: has("hascut").then(|| pair("wcut", "pm")),
            phase: has("has180").then(|| pair("w180", "gm")),
        }
    }

    fn indicators(&self, on: DiagramKind) -> Vec<Indicator> {
        use IndicatorId as I;
        let mut items = Vec::new();
        let place = |x, y| (on == DiagramKind::Bode).then_some(PlotPlace { diagram: on, x, y });
        if let Some((w, margin)) = self.gain {
            let at = place(w, 0.0);
            items.push(Indicator { at, ..item(I::GainCrossover, five(w, Unit::RadPerS)) });
            items.push(item(I::PhaseMargin, Value::fixed(margin, Unit::Deg, 1)));
        } else {
            items.push(missing(I::GainCrossover, ReasonCode::NoGainCrossover));
            items.push(missing(I::PhaseMargin, ReasonCode::NoGainCrossover));
        }
        if let Some((w, margin)) = self.phase {
            let at = place(w, -margin);
            items.push(Indicator { at, ..item(I::PhaseCrossover, five(w, Unit::RadPerS)) });
            items.push(item(I::GainMargin, Value::fixed(margin, Unit::DB, 1)));
        } else {
            items.push(missing(I::PhaseCrossover, ReasonCode::NoPhaseCrossover));
            items.push(missing(I::GainMargin, ReasonCode::NoPhaseCrossover));
        }
        items
    }
}

/// Сетка lg ω с шагом 0,02: узлы эталона в неё попадают.
/// По возрастанию и без повторов.
fn in_order(mut x: Vec<f64>) -> Vec<f64> {
    x.sort_by(f64::total_cmp);
    x.dedup();
    x
}

fn grid(from: i32, to: i32) -> Vec<f64> {
    (from * 50..=to * 50).map(|k| exp10(f64::from(k) / 50.0)).collect()
}

fn frequency_mark(kind: MarkKind, w: f64, x: f64, y: f64, curve: &str) -> Mark {
    let value = Some(MarkValue {
        quantity: Quantity::Omega,
        value: Value::significant(w, Unit::RadPerS, 4),
    });
    Mark { value, curve: Some(curve.into()), ..mark(kind, x, y) }
}

/// Частоты сетки: от + k·шаг.
fn grid_values(g: &StepGrid) -> Vec<f64> {
    let read = |t: &str| t.parse::<f64>().unwrap();
    let (from, to, step) = (read(&g.from), read(&g.to), read(&g.step));
    let n = ((to - from) / step).round_ties_even() as u32;
    (0..=n).map(|k| from + f64::from(k) * step).collect()
}

/// `marks` — отметки частот, если их просит запрос.
pub(crate) fn nyquist(fx: &Fixture, s: &Linear, marks: Option<&StepGrid>) -> Envelope<StudyResult> {
    let f = Frequencies::read(fx);
    // Декад мало у резонанса: там петля проходится за доли рад/с
    let even = (0..=300).map(|k| f64::from(k) / 100.0).filter(|o| *o > 0.01);
    let omega = in_order(grid(-2, 2).into_iter().chain(even).collect());
    let w: Vec<_> = omega.iter().map(|&o| s.open_at(o)).collect();
    let mut c = Columns::default();
    let param = Some(Param { quantity: Quantity::Omega, col: c.add(omega) });
    let (re, im) = (w.iter().map(|w| w.re).collect(), w.iter().map(|w| w.im).collect());
    let (x, y) = (c.add(re), c.add(im));
    let curve = Curve { param, subject: subject(fx), ..line("nyquist", CurveRole::Main, x, y) };
    let mut d = diagram(DiagramKind::Nyquist, vec![curve], &c);
    // У астатической системы кривая уходит в бесконечность: окно — у точки −1
    let edge = if w[0].abs() > 50.0 { 6.0 } else { f64::INFINITY };
    let clip = |r: Range| Range { from: r.from.max(-edge), to: r.to.min(edge) };
    d.home = Viewport { x: clip(d.home.x), y: d.home.y.iter().copied().map(clip).collect() };
    d.guides = vec![Guide::CriticalPoint, Guide::UnitCircle];
    for (kind, found) in [(MarkKind::GainCrossover, f.gain), (MarkKind::PhaseCrossover, f.phase)] {
        if let Some((o, _)) = found {
            let w = s.open_at(o);
            d.marks.push(frequency_mark(kind, o, w.re, w.im, "nyquist"));
        }
    }
    if let Some((_, margin)) = f.gain {
        d.guides.push(Guide::MarginArc { phase: margin - 180.0 });
    }
    for o in marks.map(grid_values).unwrap_or_default() {
        let w = s.open_at(o);
        d.marks.push(frequency_mark(MarkKind::Frequency, o, w.re, w.im, "nyquist"));
    }
    let mut out = envelope(d, c);
    out.meta.indicators = group(fx, f.indicators(DiagramKind::Nyquist));
    out
}

/// L и непрерывная фаза.
fn levels(omega: &[f64], at: impl Fn(f64) -> tay4_core::Complex) -> (Vec<f64>, Vec<f64>) {
    let mut turn = 0.0;
    let mut last: Option<f64> = None;
    omega
        .iter()
        .map(|&o| {
            let w = at(o);
            let raw = w.arg() * DEGREE;
            if let Some(last) = last {
                turn += 360.0 * ((last - raw - turn) / 360.0).round();
            }
            last = Some(raw + turn);
            (20.0 * log10(w.abs()), raw + turn)
        })
        .unzip()
}

/// `open` — разомкнутая система, иначе — замкнутая.
pub(crate) fn bode(fx: &Fixture, s: &Linear, open: bool) -> Envelope<StudyResult> {
    let omega = grid(-2, 2);
    let (l, p) = levels(&omega, |o| if open { s.open_at(o) } else { s.closed_at(o) });
    if open && fx.has("lah", "L") {
        // Каждая десятая точка — узел `lah`
        for (k, (el, ep)) in fx.num("lah", "L").iter().zip(fx.num("lah", "phi")).enumerate() {
            assert!((l[k * 10] - el).abs() < 1e-8, "{}: L в узле {k}", fx.id);
            assert!((p[k * 10] - ep).abs() < 1e-7, "{}: φ в узле {k}", fx.id);
        }
    }
    let f = open.then(|| Frequencies::read(fx));
    let mut c = Columns::default();
    let w = c.add(omega);
    let names = if open { ["openL", "openPhase"] } else { ["closedL", "closedPhase"] };
    let level = Curve { subject: subject(fx), ..line(names[0], CurveRole::Main, w, c.add(l)) };
    let phase =
        Curve { axis: 1, subject: subject(fx), ..line(names[1], CurveRole::Second, w, c.add(p)) };
    let kind = if open { DiagramKind::Bode } else { DiagramKind::ClosedBode };
    let mut d = diagram(kind, vec![level, phase], &c);
    d.home.x = Range { from: 0.01, to: 100.0 };
    d.guides = vec![Guide::Level { axis: 0, y: 0.0 }, Guide::Level { axis: 1, y: -180.0 }];
    if let Some(f) = &f {
        if let Some((o, margin)) = f.gain {
            let phase = Mark {
                axis: 1,
                ..frequency_mark(MarkKind::GainCrossover, o, o, margin - 180.0, names[1])
            };
            d.marks.extend([frequency_mark(MarkKind::GainCrossover, o, o, 0.0, names[0]), phase]);
        }
        if let Some((o, margin)) = f.phase {
            let phase = Mark {
                axis: 1,
                ..frequency_mark(MarkKind::PhaseCrossover, o, o, -180.0, names[1])
            };
            d.marks
                .extend([frequency_mark(MarkKind::PhaseCrossover, o, o, -margin, names[0]), phase]);
        }
    }
    let mut out = envelope(d, c);
    let items = f.map_or_else(|| closed_indicators(fx), |f| f.indicators(kind));
    out.meta.indicators = group(fx, items);
    out
}

fn closed_indicators(fx: &Fixture) -> Vec<Indicator> {
    use IndicatorId as I;
    let has = |q| fx.int("freqqa", q)[0] == 1;
    let one = |q| fx.one("freqqa", q);
    let mut items = vec![
        item(I::ZeroGain, five(one("A0"), Unit::None)),
        item(I::ResonancePeak, five(one("M"), Unit::None)),
    ];
    items.push(if has("hasres") {
        item(I::ResonanceFrequency, five(one("wres"), Unit::RadPerS))
    } else {
        missing(I::ResonanceFrequency, ReasonCode::NoResonance)
    });
    items.push(if has("hasband") {
        item(I::Bandwidth, five(one("wband"), Unit::RadPerS))
    } else {
        missing(I::Bandwidth, ReasonCode::NotDefined)
    });
    items
}

pub(crate) fn magnitude(fx: &Fixture, s: &Linear) -> Envelope<StudyResult> {
    let has = |q| fx.int("freqqa", q)[0] == 1;
    let top = if has("hasband") { 3.0 * fx.one("freqqa", "wband") } else { 10.0 };
    let top = top.clamp(1.0, 50.0);
    let mut omega: Vec<_> = (0..=300).map(|k| top * f64::from(k) / 300.0).collect();
    if has("hasres") {
        // Пик у границы устойчивости уже шага сетки
        let peak = fx.one("freqqa", "wres");
        let near = [0.0, 0.001, 0.002, 0.005, 0.01, 0.02, 0.05];
        omega.extend(near.iter().flat_map(|k| [peak * (1.0 - k), peak * (1.0 + k)]));
    }
    if has("hasband") {
        omega.push(fx.one("freqqa", "wband"));
    }
    let omega = in_order(omega);
    let a = omega.iter().map(|&o| s.closed_at(o).abs()).collect();
    let mut c = Columns::default();
    let (x, y) = (c.add(omega), c.add(a));
    let curve = Curve { subject: subject(fx), ..line("magnitude", CurveRole::Main, x, y) };
    let mut d = diagram(DiagramKind::Magnitude, vec![curve], &c);
    d.home.y[0].from = 0.0;
    if has("hasres") {
        let o = fx.one("freqqa", "wres");
        d.marks.push(frequency_mark(MarkKind::Resonance, o, o, s.closed_at(o).abs(), "magnitude"));
    }
    if has("hasband") {
        let o = fx.one("freqqa", "wband");
        d.marks.push(frequency_mark(MarkKind::Bandwidth, o, o, s.closed_at(o).abs(), "magnitude"));
    }
    let mut out = envelope(d, c);
    let mut items = closed_indicators(fx);
    if let Some(peak) = d_mark(&out, MarkKind::Resonance) {
        items[1].at = Some(PlotPlace { diagram: DiagramKind::Magnitude, x: peak.0, y: peak.1 });
    }
    out.meta.indicators = group(fx, items);
    out
}

fn d_mark(out: &Envelope<StudyResult>, kind: MarkKind) -> Option<(f64, f64)> {
    out.meta.diagrams[0].marks.iter().find(|m| m.kind == kind).map(|m| (m.x, m.y))
}

pub(crate) fn nichols(fx: &Fixture, s: &Linear) -> Envelope<StudyResult> {
    let omega = grid(-2, 2);
    let (l, p) = levels(&omega, |o| s.open_at(o));
    let mut c = Columns::default();
    let param = Some(Param { quantity: Quantity::Omega, col: c.add(omega) });
    let (x, y) = (c.add(p), c.add(l));
    let curve = Curve { param, subject: subject(fx), ..line("nichols", CurveRole::Main, x, y) };
    let mut d = diagram(DiagramKind::Nichols, vec![curve], &c);
    d.guides = vec![Guide::Level { axis: 0, y: 0.0 }, Guide::Vertical { x: -180.0 }];
    envelope(d, c)
}

/// S = 1/(1 + W) и T = W/(1 + W).
pub(crate) fn sensitivity(s: &Linear) -> Envelope<StudyResult> {
    let omega = grid(-2, 2);
    let one = tay4_core::Complex { re: 1.0, im: 0.0 };
    let (sens, _) = levels(&omega, |o| one / (one + s.open_at(o)));
    let (comp, _) = levels(&omega, |o| {
        let w = s.open_at(o);
        w / (one + w)
    });
    let mut c = Columns::default();
    let w = c.add(omega);
    let curves = vec![
        line("sensitivity", CurveRole::Main, w, c.add(sens)),
        line("complementary", CurveRole::Second, w, c.add(comp)),
    ];
    let mut d = diagram(DiagramKind::Sensitivity, curves, &c);
    d.home.x = Range { from: 0.01, to: 100.0 };
    d.guides = vec![Guide::Level { axis: 0, y: 0.0 }];
    envelope(d, c)
}

// ------------------------------------------------------------------ процесс

const POINTS: i32 = 400;

fn times(to: f64) -> Vec<f64> {
    (0..=POINTS).map(|k| to * f64::from(k) / f64::from(POINTS)).collect()
}

fn seconds(id: IndicatorId, t: f64) -> Indicator {
    item(id, five(t, Unit::S))
}

fn exact(i: Indicator) -> Indicator {
    Indicator { source: Some(IndicatorSource::ExactLimit), ..i }
}

fn on_process(i: Indicator, x: f64, y: f64) -> Indicator {
    Indicator { at: Some(PlotPlace { diagram: DiagramKind::Process, x, y }), ..i }
}

/// Полоса ±5 % и сам предел.
fn steady_guides(steady: f64) -> Vec<Guide> {
    vec![
        Guide::Band { axis: 0, from: 0.95 * steady, to: 1.05 * steady },
        Guide::Level { axis: 0, y: steady },
    ]
}

fn process_mark(kind: MarkKind, t: f64, y: f64) -> Mark {
    let time = MarkValue { quantity: Quantity::Time, value: Value::significant(t, Unit::S, 4) };
    let value = (kind == MarkKind::Peak).then_some(time);
    Mark { value, curve: Some("y".into()), ..mark(kind, t, y) }
}

/// H = 1, G = 0: тогда y∞ сравнивают с заданием и ε имеет смысл.
fn unit_feedback(fx: &Fixture) -> bool {
    let params = |k: usize| fx.system.elements[k].params.first().map_or("0", String::as_str);
    params(2) == "1" && params(3) == "0"
}

/// Гладкий процесс: точки — по корням, показатели — с опорой на точный предел.
pub(crate) fn process(fx: &Fixture, s: &Linear, to: f64) -> Envelope<StudyResult> {
    use IndicatorId as I;
    assert_eq!(fx.int("stepq", "exact"), [1], "{}: показатели не от точного предела", fx.id);
    let one = |q| fx.one("stepq", q);
    let steady = one("yinf");
    let mut t = times(to);
    t.push(one("tsettle"));
    if fx.int("stepq", "haspeak")[0] == 1 {
        t.push(one("tpeak"));
    }
    let t = in_order(t);
    let y = t.iter().map(|&t| s.step(t).0).collect();
    let mut c = Columns::default();
    let (x, y) = (c.add(t), c.add(y));
    let curve = Curve { subject: subject(fx), ..line("y", CurveRole::Main, x, y) };
    let mut d = diagram(DiagramKind::Process, vec![curve], &c);
    d.guides = steady_guides(steady);
    let mut items = vec![exact(item(I::SteadyState, five(steady, Unit::None)))];
    if fx.int("stepq", "haspeak")[0] == 1 {
        let (t, top) = (one("tpeak"), one("ymax"));
        items.push(on_process(item(I::Maximum, five(top, Unit::None)), t, top));
        items.push(exact(item(I::Overshoot, Value::fixed(one("sigma"), Unit::Percent, 1))));
        items.push(on_process(seconds(I::PeakTime, t), t, top));
        d.marks.push(process_mark(MarkKind::Peak, t, top));
    } else {
        items.push(missing(I::Overshoot, ReasonCode::NoOvershoot));
    }
    let end = one("tsettle");
    items.push(exact(on_process(seconds(I::SettlingTime, end), end, s.step(end).0)));
    d.marks.push(process_mark(MarkKind::Settling, end, s.step(end).0));
    if unit_feedback(fx) {
        items.push(exact(item(
            I::SteadyError,
            Value::fixed((1.0 - steady) * 100.0, Unit::Percent, 1),
        )));
    }
    finish_process(fx, d, c, items, letter_text(to))
}

fn finish_process(
    fx: &Fixture,
    d: Diagram,
    c: Columns,
    items: Vec<Indicator>,
    to: String,
) -> Envelope<StudyResult> {
    let mut out = envelope(d, c);
    out.meta.indicators = group(fx, items);
    out.meta.path = Some(ProcessPath { from: "0".into(), to, shifts: 0, nodes: 2000 });
    out
}

/// UC-04 с запаздыванием: окно CONTROL 2, 10 с. Опора — точный предел Φ(0); в
/// окне процесс в полосу не входит. Узлы `cls` лежат на кривой.
pub(crate) fn process_delayed(fx: &Fixture, s: &Linear) -> Envelope<StudyResult> {
    use IndicatorId as I;
    let stable = Frequencies::read(fx).gain.is_some_and(|(_, margin)| margin > 0.0);
    let mut c = Columns::default();
    let end = fx.one("cls", "T");
    let (t, y) = s.delayed_step(end);
    let mut worst = 0.0_f64;
    for (at, want) in fx.num("cls", "t").into_iter().zip(fx.num("cls", "y")) {
        let k = t.partition_point(|&v| v < at).clamp(1, t.len() - 1);
        let share = (at - t[k - 1]) / (t[k] - t[k - 1]);
        worst = worst.max((y[k - 1] + share * (y[k] - y[k - 1]) - want).abs());
    }
    // Узлы Delphi здесь не эталон. У них две ошибки разного знака: τ округлено до
    // целого шага 0,01 с, и стадии РК4 берут запаздывающий вход со сдвигом (О-1).
    // У неустойчивой системы расхождение растёт со временем (RV-4.3-2, R-4.3-29)
    assert!(worst < 0.06, "{}: расхождение с узлами cls {worst}", fx.id);
    let shown = t.partition_point(|&t| t <= end);
    let high = (0..shown).max_by(|&a, &b| y[a].total_cmp(&y[b])).unwrap();
    let (at, top) = (t[high], y[high]);
    // Для показа хватает каждой четвёртой точки и самого максимума
    let (t, y): (Vec<_>, Vec<_>) =
        (0..shown).filter(|k| k % 4 == 0 || *k == high).map(|k| (t[k], y[k])).unzip();
    let (t, y) = (c.add(t), c.add(y));
    let curve = Curve { subject: subject(fx), ..line("y", CurveRole::Main, t, y) };
    let mut d = diagram(DiagramKind::Process, vec![curve], &c);
    let maximum = on_process(item(I::Maximum, five(top, Unit::None)), at, top);
    let items = if stable {
        let steady = s.closed_at(0.0).re;
        d.guides = steady_guides(steady);
        let over = Value::fixed((top / steady - 1.0) * 100.0, Unit::Percent, 1);
        vec![
            exact(item(I::SteadyState, five(steady, Unit::None))),
            maximum,
            exact(item(I::Overshoot, over)),
            on_process(seconds(I::PeakTime, at), at, top),
            missing(I::SettlingTime, ReasonCode::NotSettled),
        ]
    } else {
        vec![
            missing(I::SteadyState, ReasonCode::Unstable),
            maximum,
            missing(I::Overshoot, ReasonCode::Unstable),
            missing(I::SettlingTime, ReasonCode::Unstable),
        ]
    };
    finish_process(fx, d, c, items, letter_text(end))
}

/// UC-07: реле, автоколебания. `second` — добавить выход реле: реле стоит первым,
/// и это точка x.
pub(crate) fn process_relay(fx: &Fixture, second: bool) -> Envelope<StudyResult> {
    use IndicatorId as I;
    let end = fx.one("cls", "T");
    let mut c = Columns::default();
    let (t, y) = (c.add(fx.num("cls", "t")), c.add(fx.num("cls", "y")));
    let mut curves = vec![Curve { subject: subject(fx), ..line("y", CurveRole::Main, t, y) }];
    if second {
        // Между переключениями выход постоянен: ступеньки из двух точек
        let (at, state) = (fx.num("relay", "t"), fx.int("relay", "state"));
        let (mut t, mut u, mut jumps) = (Vec::new(), Vec::new(), Vec::new());
        for (k, (&from, &state)) in at.iter().zip(&state).enumerate() {
            let to = at.get(k + 1).copied().unwrap_or(end);
            if k > 0 {
                jumps.push(Jump { at: t.len() as u32 - 1, node: JumpNode::None });
            }
            t.extend([from, to]);
            u.extend([LEVEL * state as f64; 2]);
        }
        let (t, u) = (c.add(t), c.add(u));
        curves.push(Curve { jumps, ..line("x", CurveRole::Second, t, u) });
    }
    let mut d = diagram(DiagramKind::Process, curves, &c);
    let (at, top) = (fx.one("stepq", "tpeak"), fx.one("stepq", "ymax"));
    d.marks.push(process_mark(MarkKind::Peak, at, top));
    let items = vec![
        missing(I::SteadyState, ReasonCode::CycleLasts),
        on_process(item(I::Maximum, five(top, Unit::None)), at, top),
        on_process(seconds(I::PeakTime, at), at, top),
        missing(I::SettlingTime, ReasonCode::CycleLasts),
        item(I::CycleAmplitude, five(fx.one("cycle", "amplitude"), Unit::None)),
        item(I::CycleFrequency, five(fx.one("cycle", "omega"), Unit::RadPerS)),
    ];
    finish_process(fx, d, c, items, letter_text(end))
}

pub(crate) fn step_by_roots(s: &Linear, to: f64) -> Envelope<StudyResult> {
    let t = times(to);
    let h = t.iter().map(|&t| s.step(t).0).collect();
    let mut c = Columns::default();
    let (x, y) = (c.add(t), c.add(h));
    envelope(
        diagram(DiagramKind::StepByRoots, vec![line("stepRoots", CurveRole::Main, x, y)], &c),
        c,
    )
}

pub(crate) fn phase_portrait(s: &Linear, to: f64) -> Envelope<StudyResult> {
    let t = times(to);
    let (y, v): (Vec<_>, Vec<_>) = t.iter().map(|&t| s.step(t)).unzip();
    let mut c = Columns::default();
    let param = Some(Param { quantity: Quantity::Time, col: c.add(t) });
    let (x, y) = (c.add(y), c.add(v));
    let curve = Curve { param, ..line("trajectory", CurveRole::Main, x, y) };
    envelope(diagram(DiagramKind::PhasePortrait, vec![curve], &c), c)
}

pub(crate) fn weight(fx: &Fixture) -> Envelope<StudyResult> {
    let get = |q| fx.num("weight", q);
    let mut c = Columns::default();
    let t = c.add(get("t"));
    let curves = vec![
        line("weight", CurveRole::Main, t, c.add(get("w"))),
        line("step", CurveRole::Second, t, c.add(get("h"))),
    ];
    envelope(diagram(DiagramKind::Weight, curves, &c), c)
}

// ------------------------------------------------------------------ реле UC-08

const LEVEL: f64 = 2.1;
const THRESHOLD: f64 = 1.8;

/// Классическая формула UC-07: q(a) = 4b/(πa)·√(1 − c²/a²).
fn relay(a: f64) -> f64 {
    let r = THRESHOLD / a;
    4.0 * LEVEL / (core::f64::consts::PI * a) * (1.0 - r * r).sqrt()
}

fn amplitudes() -> Vec<f64> {
    (1..=300).map(|k| THRESHOLD + f64::from(k) / 50.0).collect()
}

pub(crate) fn describing() -> Envelope<StudyResult> {
    let a = amplitudes();
    let n = a.iter().map(|&a| relay(a)).collect();
    let mut c = Columns::default();
    let (x, y) = (c.add(a), c.add(n));
    envelope(
        diagram(
            DiagramKind::DescribingFunction,
            vec![line("describing", CurveRole::Main, x, y)],
            &c,
        ),
        c,
    )
}

pub(crate) fn harmonic(s: &Linear) -> Envelope<StudyResult> {
    let omega: Vec<_> = (0..=200).map(|k| 0.3 + f64::from(k) / 50.0).collect();
    let w: Vec<_> = omega.iter().map(|&o| s.open_at(o)).collect();
    let a = amplitudes();
    let mut c = Columns::default();
    let along_omega = Some(Param { quantity: Quantity::Omega, col: c.add(omega) });
    let (x, y) = (c.add(w.iter().map(|w| w.re).collect()), c.add(w.iter().map(|w| w.im).collect()));
    let linear = Curve { param: along_omega, ..line("nyquist", CurveRole::Main, x, y) };
    let inverse = a.iter().map(|&a| -1.0 / relay(a)).collect();
    let zero = vec![0.0; a.len()];
    let along_a = Some(Param { quantity: Quantity::Amplitude, col: c.add(a) });
    let (x, y) = (c.add(inverse), c.add(zero));
    let nonlinear = Curve { param: along_a, ..line("harmonic", CurveRole::Second, x, y) };
    let mut d = diagram(DiagramKind::Harmonic, vec![linear, nonlinear], &c);
    d.home = Viewport { x: Range { from: -4.0, to: 0.5 }, y: vec![Range { from: -1.5, to: 1.5 }] };
    // Решения UC-07 и UC-08: ω = 0,90803 рад/с
    let cycles = [(MarkKind::StableCycle, 4.4250), (MarkKind::UnstableCycle, 1.9704)];
    use IndicatorId as I;
    let mut indicators = Vec::new();
    for (kind, a) in cycles {
        let x = -1.0 / relay(a);
        assert!((s.open_at(0.90803).re - x).abs() < 1e-3, "пересечение a = {a}");
        let value = MarkValue { quantity: Quantity::Amplitude, value: five(a, Unit::None) };
        d.marks.push(Mark {
            value: Some(value),
            curve: Some("harmonic".into()),
            ..mark(kind, x, 0.0)
        });
        indicators.push(IndicatorGroup {
            subject: Vec::new(),
            cycle: Some(if kind == MarkKind::StableCycle {
                CycleKind::Stable
            } else {
                CycleKind::Unstable
            }),
            items: vec![
                item(I::CycleInput, five(a, Unit::None)),
                // H = 1, порядок N → R → W: y колеблется с той же амплитудой
                item(I::CycleAmplitude, five(a, Unit::None)),
                item(I::CycleFrequency, five(0.90803, Unit::RadPerS)),
            ],
        });
    }
    let mut out = envelope(d, c);
    out.meta.indicators = indicators;
    out
}
