//! Подключённые исследования и быстрые функции через вход программы: запрос —
//! ответ. Контрольные числа — из `docs/math` и `docs/requirements/use-cases.md`.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::expect_used,
    reason = "отказ здесь — провал теста"
)]

use std::sync::atomic::{AtomicUsize, Ordering};

use tay4_api::diagram::{Letter, MarkKind, PointCode, Quantity};
use tay4_api::formula::{FormulaStyle, MathNode, write};
use tay4_api::number::Lang;
use tay4_api::problem::{ArgValue, MsgCode, Position, Problem, ReasonCode};
use tay4_api::quick::{SliderAt, SyncReply, SyncRequest};
use tay4_api::reply::{
    Cell, CellCode, Chunk, FormulaId, NearAxis, StabilityState, StudyResult, Summary, Table,
};
use tay4_api::request::*;
use tay4_api::{Envelope, Outcome, Sink, run, sync};
use tay4_core::cancel::Cancel;

const POSITIONS: [Position; 9] = [
    Position::W,
    Position::R,
    Position::H,
    Position::G,
    Position::N,
    Position::F,
    Position::Disturbance,
    Position::V,
    Position::Z,
];

/// Вариант по умолчанию с другими звеньями: позиция, тип, параметры или формула.
fn system(changed: &[(Position, u32, &[&str])], a: &str, b: &str) -> SystemInput {
    let elements = POSITIONS.map(|position| {
        let own = changed.iter().find(|c| c.0 == position);
        let one = matches!(position, Position::H | Position::F);
        let (kind, params) = own.map_or((1, if one { &["1"][..] } else { &[] }), |c| (c.1, c.2));
        let is_formula = kind == 21 && position != Position::N;
        ElementInput {
            position,
            kind,
            params: if is_formula { vec![] } else { params.iter().map(|p| (*p).into()).collect() },
            formula: is_formula.then(|| params[0].into()),
        }
    });
    let some = |t: &str| (!t.is_empty()).then(|| t.to_owned());
    SystemInput {
        order: BlockOrder::R,
        elements: elements.to_vec(),
        letters: Letters { a: some(a), b: some(b), ..Letters::default() },
        random_seed: 0,
    }
}

/// UC-03, схема А: R = 1/(1,17p + 1), W = A/((0,73p + 1)(0,37p + 1)).
fn uc03(a: &str) -> SystemInput {
    let w: &[&str] = &["A", "0", "0.73", "0.37"];
    system(&[(Position::W, 5, w), (Position::R, 10, &["1.17"])], a, "")
}

/// М-K-062: W = A/((p + 1)(Bp + 1)), R = 1/p.
fn plane() -> SystemInput {
    let r: &[&str] = &["1", "0"];
    system(&[(Position::W, 21, &["A/((p+1)*(B*p+1))"]), (Position::R, 6, r)], "1.75", "1")
}

fn request(system: SystemInput, study: Study) -> Envelope<JobRequest> {
    let calc = CalcParams {
        mode: CalcMode::Main,
        pade: 4,
        step: "0.01".into(),
        digits: 5,
        history_mb: 192,
    };
    Envelope::new(JobRequest { system, calc, study })
}

#[derive(Default)]
struct Log {
    frames: Vec<Envelope<StudyResult>>,
    chunks: Vec<Envelope<Chunk>>,
    progress: Vec<(u32, u32)>,
}
impl Sink for Log {
    fn begin(&mut self, frame: Envelope<StudyResult>) {
        self.frames.push(frame);
    }
    fn progress(&mut self, done: u32, total: u32) {
        self.progress.push((done, total));
    }
    fn chunk(&mut self, part: Envelope<Chunk>) {
        self.chunks.push(part);
    }
}

fn ask(system: SystemInput, study: Study) -> Result<Envelope<StudyResult>, Problem> {
    match run(&request(system, study), &mut Log::default(), &()) {
        Outcome::Done(r) => Ok(r),
        Outcome::Failed(p, None) => Err(p),
        other => panic!("{other:?}"),
    }
}

fn step(from: &str, to: &str, step: &str) -> StepGrid {
    StepGrid { from: from.into(), to: to.into(), step: step.into() }
}
fn nodes(from: &str, to: &str, nodes: u32) -> NodeGrid {
    NodeGrid { from: from.into(), to: to.into(), nodes }
}

/// Клетка коротко: `0`, `2*`, `0?` — близость не определена, `В`.
fn short(cell: &Cell) -> String {
    match cell {
        Cell::Value { value, near, .. } => {
            let mark = match near {
                Some(NearAxis::Exact | NearAxis::Noise) => "*",
                Some(NearAxis::Unresolved) => "?",
                _ => "",
            };
            format!("{}{mark}", value.n)
        }
        Cell::Code { code: CellCode::Degenerate, reason } => {
            assert_eq!(reason.as_ref().unwrap().msg, Some(MsgCode::M011));
            "В".into()
        }
        other => panic!("{other:?}"),
    }
}
fn texts(table: &Table) -> Vec<Vec<String>> {
    table.rows.iter().map(|r| r.cells.iter().map(short).collect()).collect()
}

fn reasons(notes: &[Problem]) -> Vec<ReasonCode> {
    notes.iter().filter_map(|n| n.reason).collect()
}

// -------------------------------------------------------------------- сводка

fn summary(system: SystemInput) -> Summary {
    ask(system, Study::Summary {}).unwrap().meta.summary.unwrap()
}

#[test]
fn uc03_summary_changes_at_the_critical_gain() {
    // Kкр = 10,18489…: устойчива ниже, два правых корня выше
    let state = |a| {
        let s = summary(uc03(a));
        (s.order, s.state, s.right)
    };
    assert_eq!(state("10.1848"), (3, StabilityState::Stable, 0));
    assert_eq!(state("10.1849"), (3, StabilityState::Unstable, 2));
    // p³ + p² + p + 1 = (p + 1)(p² + 1): корни точно на оси
    let border = system(&[(Position::W, 21, &["1/(p^3+p^2+p)"])], "", "");
    assert_eq!(summary(border).state, StabilityState::Border);
}

#[test]
fn summary_names_every_wrong_block() {
    // Вариант по умолчанию: усиление в W — числитель не ниже знаменателя
    let s = summary(system(&[], "", ""));
    assert_eq!((s.order, s.state), (0, StabilityState::Unknown));
    let places = |s: &Summary| -> Vec<_> {
        s.problems
            .iter()
            .map(|p| (p.msg.unwrap(), p.at.as_ref().and_then(|a| a.position)))
            .collect()
    };
    assert_eq!(places(&s), [(MsgCode::M007, Some(Position::W))]);
    // Реле с нулевым гистерезисом неверно, меандр с нулевым периодом — тоже; на
    // корни они не влияют, поэтому устойчивость есть
    let mut bad = uc03("1");
    bad.elements[4] =
        ElementInput { kind: 10, params: vec!["-1".into()], ..bad.elements[4].clone() };
    bad.elements[5] = ElementInput { kind: 8, params: vec!["1".into()], ..bad.elements[5].clone() };
    let s = summary(bad);
    assert_eq!((s.state, s.nonlinear), (StabilityState::Stable, true));
    let want = [(MsgCode::M007, Some(Position::N)), (MsgCode::M007, Some(Position::F))];
    assert_eq!(places(&s), want);
    // Формула: место знака доходит до схемы
    let broken = system(&[(Position::W, 21, &["1/(p+)"])], "", "");
    let s = summary(broken);
    let p = &s.problems[0];
    assert_eq!(p.reason, Some(ReasonCode::FormulaMissingExpression));
    assert_eq!(p.at.as_ref().unwrap().char, Some(6));
    // Запаздывание в R: один отказ, а не два
    let late = system(&[(Position::W, 10, &["1"]), (Position::R, 20, &["1", "0.5"])], "", "");
    assert_eq!(places(&summary(late)), [(MsgCode::M008, Some(Position::R))]);
}

#[test]
fn summary_marks_delays_and_negatives() {
    let w: &[&str] = &["-1", "0.5", "1", "2"];
    let s = summary(system(&[(Position::W, 5, w)], "", ""));
    assert_eq!((s.delayed, s.negative, s.order), (vec![Position::W], true, 6));
}

// ---------------------------------------------------------------- функции

fn text(node: &MathNode) -> String {
    write(node, FormulaStyle::Text, Lang::En).unwrap()
}

#[test]
fn transfer_functions_as_text() {
    let w: &[&str] = &["A", "0.5", "0.73", "0.37"];
    let s = system(&[(Position::W, 5, w), (Position::R, 6, &["2", "0"])], "3", "");
    let r = ask(s, Study::TransferFunctions { open: OpenAt::H }).unwrap().meta;
    let of = |id| text(&r.formulas.iter().find(|f| f.id == id).unwrap().node);
    assert_eq!(of(FormulaId::LinkW), "3/(0.2701·p^2 + 1.1·p + 1)·e^(\u{2212}0.5·p)");
    assert_eq!((of(FormulaId::LinkR), of(FormulaId::LinkH)), ("2/p".into(), "1".into()));
    assert_eq!(of(FormulaId::LinkG), "0");
    assert_eq!(r.subject.len(), 1);
    assert_eq!((r.subject[0].letter, r.subject[0].text.as_str()), (Letter::A, "3"));
    assert_eq!(reasons(&r.notes), [ReasonCode::PadeUsed]);
    assert_eq!(r.notes[0].args["order"], ArgValue::Number(4.0));
    // D: 3-й порядок звеньев и 4-й дроби Паде
    assert!(of(FormulaId::Characteristic).contains("p^7"), "{}", of(FormulaId::Characteristic));
    // Малые коэффициенты — с порядком, а не нулём
    let tiny = system(&[(Position::W, 3, &["1.5e-7", "1"])], "", "");
    let r = ask(tiny, Study::TransferFunctions { open: OpenAt::X }).unwrap().meta;
    assert_eq!(text(&r.formulas[0].node), "1.5·10^\u{2212}7/(p + 1)");
}

#[test]
fn zero_numerator_is_said_not_hidden() {
    let s = system(&[(Position::W, 10, &["1"])], "", "");
    let r = ask(s, Study::TransferFunctions { open: OpenAt::H }).unwrap().meta;
    // R = 0: Wраз и Φ — тождественные нули
    assert_eq!(r.notes.iter().map(|n| n.msg).collect::<Vec<_>>(), [Some(MsgCode::M013)]);
    assert_eq!(text(&r.formulas[4].node), "0");
}

// -------------------------------------------------------------------- Раус

#[test]
fn uc03_routh_and_hurwitz_meet_at_the_same_gain() {
    let study = Study::RouthGrid { a: Some(step("0", "12", "1")), b: None };
    let r = ask(uc03("1"), study).unwrap().meta;
    let table = &r.tables[0];
    assert_eq!(table.columns.len(), 2);
    let counts: Vec<_> = texts(table).into_iter().map(|r| r[1].clone()).collect();
    // Корни далеко от оси: ни звёздочек, ни «не определено»
    assert_eq!(counts, [vec!["0"; 11], vec!["2"; 2]].concat());
    assert_eq!(table.rows[11].subject[0].text, "11");
    assert!(r.notes.is_empty());
    // Гурвиц: последние определители меняют знак там же
    let signs = |a| {
        let r = ask(uc03(a), Study::Hurwitz {}).unwrap().meta;
        let sign = |c: &Cell| match c {
            Cell::Value { value, .. } => value.n.signum(),
            other => panic!("{other:?}"),
        };
        r.tables[0].rows.iter().map(|r| sign(&r.cells[1])).collect::<Vec<_>>()
    };
    assert_eq!(signs("10"), [1.0, 1.0, 1.0]);
    assert_eq!(signs("11"), [1.0, -1.0, -1.0]);
}

#[test]
fn two_letters_make_rows_of_b_and_columns_of_a() {
    // D = p(p + 1)(Bp + 1) + A: устойчива при A < 1 + 1/B
    let study =
        Study::RouthGrid { a: Some(step("1", "3", "0.5")), b: Some(step("0.5", "1.5", "0.5")) };
    let r = ask(plane(), study.clone()).unwrap().meta;
    let t = &r.tables[0];
    let head: Vec<_> = t.columns.iter().map(|c| (c.quantity, c.value.map(|v| v.n))).collect();
    assert_eq!(head[0], (Quantity::LetterB, None));
    assert_eq!(head[3], (Quantity::LetterA, Some(2.0)));
    assert_eq!(t.columns[3].subject[0].text, "2");
    let want = [
        ["0.5", "0", "0", "0", "0", "0*"],
        ["1", "0", "0", "0*", "2", "2"],
        ["1.5", "0", "0", "2", "2", "2"],
    ];
    assert_eq!(texts(t), want);
    assert_eq!((t.rows[1].subject[0].letter, &*t.rows[1].subject[0].text), (Letter::B, "1"));
    // Строки приходят по ходу счёта и складываются в тот же ответ
    let mut log = Log::default();
    let Outcome::Done(whole) = run(&request(plane(), study), &mut log, &()) else { panic!() };
    assert_eq!(log.progress, [(1, 3), (2, 3), (3, 3)]);
    let rows: Vec<_> = log.chunks.iter().flat_map(|c| c.meta.rows[0].rows.clone()).collect();
    assert_eq!(rows, whole.meta.tables[0].rows);
    assert_eq!(log.frames[0].meta.tables[0].columns, whole.meta.tables[0].columns);
}

#[test]
fn stars_and_degenerate_cells() {
    // М-D-010: W = 1/(p + 1), G = A(p + 2)/(p + 1), D = (1 + A)(p + 1)(p + 2)
    let g: &[&str] = &["A*(p+2)/(p+1)"];
    let s = system(
        &[(Position::W, 10, &["1"]), (Position::R, 1, &["1"]), (Position::G, 21, g)],
        "0",
        "",
    );
    let r = ask(s, Study::RouthGrid { a: Some(step("-2", "0", "1")), b: None }).unwrap().meta;
    let column: Vec<_> = texts(&r.tables[0]).into_iter().map(|r| r[1].clone()).collect();
    assert_eq!(column, ["0", "В", "0"]);
    assert_eq!(reasons(&r.notes), [ReasonCode::NodesZeroCharacteristic]);
    // D = (p² + 1)(p − 1)(p − 2): « 2*», корни на оси точные
    let w: &[&str] = &["1/((p^2+1)*(p-1)*(p-2)-1)"];
    let s = system(&[(Position::W, 21, w), (Position::R, 1, &["1"])], "", "");
    let r = ask(s, Study::RouthGrid { a: Some(step("0", "9", "1")), b: None }).unwrap().meta;
    // Букв в звеньях нет — одна клетка (FR-RTH-001)
    assert_eq!(texts(&r.tables[0]), [["2*"]]);
    assert!(r.notes.is_empty());
    // D = (p + 1)(p² + 1) + 10⁻¹⁷: добавка меньше шума ввода, корни — на оси
    let one = |w: &str| {
        let s = system(&[(Position::W, 21, &[w]), (Position::R, 1, &["1"])], "", "");
        ask(s, Study::RouthGrid { a: None, b: None }).unwrap().meta
    };
    let r = one("1/(p^3+p^2+p+1e-17)");
    assert_eq!((texts(&r.tables[0]), r.notes.len()), (vec![vec!["0*".to_owned()]], 0));
    // Корни степени 48 у −1 и −2 не разделяются: близость не выдумывается
    let r = one("1/((p+1)^30*(p+2)^18)");
    assert_eq!(texts(&r.tables[0]), [["0?"]]);
    assert_eq!(reasons(&r.notes), [ReasonCode::AxisUnresolved]);
    // Там же пуста и кривая η, и это сказано числом узлов
    let w: &[&str] = &["A/((p+1)^30*(p+2)^18)"];
    let s = system(&[(Position::W, 21, w), (Position::R, 1, &["1"])], "1", "");
    let study = Study::DPartition1 { letter: Letter::A, range: nodes("0.5", "1", 3) };
    let r = ask(s, study).unwrap();
    let runs = &r.meta.diagrams[0].curves[0].runs;
    assert!(runs.iter().all(|run| run.code == PointCode::Unavailable) && !runs.is_empty());
    let lost = r.meta.notes.iter().find(|n| n.reason == Some(ReasonCode::EtaUnavailable));
    assert_eq!(lost.unwrap().args["count"], ArgValue::Number(3.0));
}

/// М-B-015, М-B-030: формула с нулевым числителем считается, как тип 5 с K = 0.
#[test]
fn zero_gain_of_a_formula_keeps_the_poles() {
    let row = |w: (u32, &[&str])| {
        let s = system(&[(Position::W, w.0, w.1), (Position::R, 10, &["1.17"])], "1", "");
        let r = ask(s, Study::RouthGrid { a: Some(step("0", "12", "1")), b: None });
        texts(&r.unwrap().meta.tables[0])
    };
    let typed = row((5, &["A", "0", "0.73", "0.37"]));
    assert_eq!(row((21, &["A/((0.73p+1)(0.37p+1))"])), typed);
    assert_eq!(typed[0], ["0", "0"]);
}

/// Отказ сборки называет узел: иначе не понять, что чинить (FR-RTH-009).
#[test]
fn refused_node_is_named() {
    let node = |s, study| {
        let p = ask(s, study).unwrap_err();
        let node = p.at.as_ref().and_then(|a| a.node.clone()).unwrap();
        let node: Vec<_> = node.into_iter().map(|s| (s.letter, s.text)).collect();
        (p.msg.unwrap(), p.at.unwrap().position, node)
    };
    // Деление на A: в нуле формулы нет
    let w: &[&str] = &["1/(A*p+B)"];
    let s = || system(&[(Position::W, 21, w), (Position::R, 1, &["1"])], "1", "1");
    let grid = Study::RouthGrid { a: Some(step("0", "2", "1")), b: Some(step("0", "1", "0.5")) };
    let zero = |t: &str| t.to_owned();
    assert_eq!(
        node(s(), grid),
        (MsgCode::M012, Some(Position::W), vec![(Letter::A, zero("0")), (Letter::B, zero("0"))])
    );
    let study = Study::DPartition1 { letter: Letter::A, range: nodes("0", "2", 5) };
    assert_eq!(node(s(), study), (MsgCode::M007, Some(Position::W), vec![(Letter::A, zero("0"))]));
    // Отказ не от сетки узла не называет
    let w: &[&str] = &["1", "-1", "1", "1"];
    let s = system(&[(Position::W, 5, w)], "1", "");
    let p = ask(s, Study::Hurwitz {}).unwrap_err();
    assert_eq!(p.at.unwrap().node, None);
}

/// Числа по дроби Паде не выдаются за точные.
#[test]
fn pade_is_named_wherever_it_is_used() {
    let of = |tau: &str| {
        let w: &[&str] = &["A", tau, "0.73", "0.37"];
        system(&[(Position::W, 5, w), (Position::R, 10, &["1.17"])], "1", "0.3")
    };
    let studies = |both: bool| {
        let a = || nodes("0", "2", 5);
        let mut all = vec![
            Study::TransferFunctions { open: OpenAt::H },
            Study::Hurwitz {},
            Study::RouthGrid { a: Some(step("0", "2", "1")), b: None },
            Study::DPartition1 { letter: Letter::A, range: a() },
        ];
        if both {
            all.push(Study::DPartition2 { a: a(), b: nodes("0", "1", 5) });
        }
        all
    };
    let said = |s: SystemInput, study: Study| {
        let r = ask(s, study).unwrap().meta;
        let note = r.notes.iter().find(|n| n.reason == Some(ReasonCode::PadeUsed)).cloned();
        note.map(|n| n.args["order"].clone())
    };
    for study in studies(false) {
        assert_eq!(said(of("0"), study.clone()), None, "{study:?}");
        assert_eq!(said(of("0.3"), study.clone()), Some(ArgValue::Number(4.0)), "{study:?}");
    }
    // Запаздывание — буква сетки: при B = 0 его нет, а в сетке есть
    for study in studies(true) {
        assert_eq!(said(of("B"), study.clone()), Some(ArgValue::Number(4.0)), "{study:?}");
    }
    let s = summary(of("0.3"));
    assert_eq!((s.order, s.pade), (7, Some(4)));
    assert_eq!(summary(of("0")).pade, None);
}

#[test]
fn grid_stops_on_an_assembly_error_but_not_on_a_degenerate_loop() {
    // τ = A: отрицательное запаздывание — отказ сборки, а не «В»
    let w: &[&str] = &["1", "A", "1", "1"];
    let s = system(&[(Position::W, 5, w)], "1", "");
    let p = ask(s, Study::RouthGrid { a: Some(step("1", "-1", "-1")), b: None }).unwrap_err();
    assert_eq!((p.msg, p.at.unwrap().param), (Some(MsgCode::M007), Some(1)));
}

/// Отмена после стольких опросов.
struct After(AtomicUsize);
impl Cancel for After {
    fn is_cancelled(&self) -> bool {
        self.0.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1)).is_err()
    }
}

#[test]
fn cancelled_grid_keeps_whole_rows() {
    let grid = || Some(step("0.5", "10", "0.5"));
    let study = Study::RouthGrid { a: grid(), b: grid() };
    let ask = |polls| {
        run(&request(plane(), study.clone()), &mut Log::default(), &After(AtomicUsize::new(polls)))
    };
    let Outcome::Cancelled(Some(part)) = ask(200) else { panic!() };
    let rows = &part.meta.tables[0].rows;
    assert!(!part.meta.complete && !rows.is_empty() && rows.len() < 20, "{}", rows.len());
    assert!(rows.iter().all(|r| r.cells.len() == 21));
    assert_eq!(ask(0), Outcome::Cancelled(None));
    let study = Study::DPartition1 { letter: Letter::A, range: nodes("1", "10", 200) };
    let stopped = run(&request(plane(), study), &mut Log::default(), &After(AtomicUsize::new(50)));
    assert_eq!(stopped, Outcome::Cancelled(None));
}

// ------------------------------------------------------------- D-разбиение

#[test]
fn partition_by_one_letter_finds_the_critical_gain() {
    let study = |range| Study::DPartition1 { letter: Letter::A, range };
    let r = ask(uc03("1"), study(nodes("0", "12", 200))).unwrap();
    let d = &r.meta.diagrams[0];
    assert_eq!(d.marks.len(), 1);
    let mark = &d.marks[0];
    // UC-03: Kкр = (T₁ + T₂)(T₁ + T₃)(T₂ + T₃)/(T₁T₂T₃)
    let critical = 1.90 * 1.54 * 1.10 / (1.17 * 0.73 * 0.37);
    assert!((mark.x - critical).abs() < 1e-12 * critical, "{}", mark.x);
    assert_eq!((mark.kind, mark.y), (MarkKind::Critical, 0.0));
    assert_eq!(mark.subject[0].text.parse::<f64>().unwrap().to_string().len(), 15);
    // η — у каждого узла, знак — по ту же сторону границы. М-K-012
    let eta = &d.curves[0];
    assert!(eta.runs.is_empty());
    let (x, y) = (&r.columns[eta.x as usize], &r.columns[eta.y as usize]);
    assert!(x.iter().zip(y).all(|(x, y)| (*y > 0.0) == (*x < critical)));
    // При A = 0 корни — полюсы звеньев: ближе всех 1/1,17
    assert!((y[0] - 1.0 / 1.17).abs() < 1e-14, "{}", y[0]);
    assert!(d.home.y[0].from < y[199] && y[199] < 0.0 && d.home.y[0].to > y[0]);
    assert_eq!(reasons(&r.meta.notes), [ReasonCode::PartitionNodes]);
    // Узлы 0…168 из 200 ниже Kкр, у A = 0 корни звеньев
    assert_eq!(r.meta.notes[0].args["stable"], ArgValue::Number(169.0));
    let none = ask(uc03("1"), study(nodes("0", "5", 10))).unwrap();
    assert!(reasons(&none.meta.notes).contains(&ReasonCode::NoCriticalValue));
}

#[test]
fn partition_by_two_letters_follows_the_analytic_boundary() {
    let study = Study::DPartition2 { a: nodes("0.21", "3", 56), b: nodes("0.55", "2.05", 31) };
    let r = ask(plane(), study).unwrap();
    // М-K-062: 1736 узлов, 1040 устойчивых, граница A = 1 + 1/B
    let args = &r.meta.notes[0].args;
    assert_eq!(args["count"], ArgValue::Number(1736.0));
    assert_eq!(args["stable"], ArgValue::Number(1040.0));
    let d = &r.meta.diagrams[0];
    let (a, b) = (&r.columns[d.curves[0].x as usize], &r.columns[d.curves[0].y as usize]);
    assert!(a.len() > 20 && d.curves[0].runs.is_empty(), "граница — одна ломаная");
    for (a, b) in a.iter().zip(b) {
        assert!((a - 1.0 - 1.0 / b).abs() < 1e-12, "({a}; {b})");
    }
    assert_eq!(r.columns[d.curves[1].x as usize].len(), 1040);
    assert_eq!((d.marks[0].kind, d.marks[0].x, d.marks[0].y), (MarkKind::Current, 1.75, 1.0));
}

/// М-K-062: A = 1,75, η на концах B = 1 и 2.
#[test]
fn stability_degree_matches_the_control_numbers() {
    let study = Study::DPartition1 { letter: Letter::B, range: nodes("1", "2", 2) };
    let r = ask(plane(), study).unwrap();
    let eta = &r.columns[r.meta.diagrams[0].curves[0].y as usize];
    for (got, want) in eta.iter().zip([0.026_073_55, -0.021_686_33]) {
        assert!((got - want).abs() < 5e-9, "{got}");
    }
}

/// FR-ANL-008: правый край по умолчанию — 2·|значение|, у нуля и пустого — 1.
#[test]
fn partition_range_follows_the_value() {
    let end = |a: &str| {
        let study = Study::DPartition1 { letter: Letter::A, range: nodes("0", "", 5) };
        let r = ask(uc03(a), study).unwrap();
        r.columns[0][4]
    };
    let cases =
        [("8", 16.0), ("-8", 16.0), ("0.05", 0.1), ("0", 1.0), ("", 1.0), ("1.7e308", 1.7e308)];
    for (a, want) in cases {
        assert_eq!(end(a), want, "{a}");
    }
    // Граница UC-03А попадает в отрезок уже при A = 8
    let study = Study::DPartition1 { letter: Letter::A, range: nodes("0", "", 200) };
    assert_eq!(ask(uc03("8"), study).unwrap().meta.diagrams[0].marks.len(), 1);
    let study = Study::DPartition2 { a: nodes("0", "", 3), b: nodes("0", "", 3) };
    let home = ask(plane(), study).unwrap().meta.diagrams[0].home.clone();
    assert_eq!((home.x.to, home.y[0].to), (3.5, 2.0));
}

#[test]
fn partition_refusals() {
    let two = |a, b| Study::DPartition2 { a, b };
    let msg = |s, study| ask(s, study).unwrap_err().msg.unwrap();
    let good = || nodes("0", "1", 10);
    assert_eq!(msg(uc03("1"), two(good(), good())), MsgCode::M036);
    let one = |letter, range| Study::DPartition1 { letter, range };
    assert_eq!(msg(uc03("1"), one(Letter::B, good())), MsgCode::M036);
    assert_eq!(msg(uc03("1"), one(Letter::A, nodes("1", "1", 10))), MsgCode::M037);
    assert_eq!(msg(uc03("1"), one(Letter::A, nodes("0", "1", 1001))), MsgCode::M037);
    assert_eq!(msg(plane(), two(good(), nodes("0", "1", 61))), MsgCode::M037);
    // 1 + R·G = 0 при любой A: ни один узел не собирается
    let s = system(
        &[(Position::W, 3, &["A", "1"]), (Position::R, 1, &["1"]), (Position::G, 1, &["-1"])],
        "1",
        "",
    );
    let p = ask(s, one(Letter::A, good())).unwrap_err();
    assert_eq!((p.msg, p.reason), (Some(MsgCode::M038), Some(ReasonCode::LoopDegenerate)));
}

// ------------------------------------------------------------------ прочее

#[test]
fn what_is_not_connected_says_so() {
    let band = Band::Five;
    let steady = SteadyRef::Tail;
    let studies = [
        Study::RootLocus { a: step("0", "1", "1") },
        Study::RootTable { of: RootsOf::Closed },
        Study::Nyquist { open: OpenAt::H, marks: None, popov: false },
        Study::Bode { open: OpenAt::H, decades: None },
        Study::Magnitude { log: false },
        Study::FreqTable { open: OpenAt::H },
        Study::Process { from: None, to: None, second: None, band, resume: None },
        Study::Minimum { a: step("0", "1", "1"), b: None, settling: String::new() },
        Study::PoleZero {},
        Study::RootLocusK {},
        Study::Nichols { open: OpenAt::H },
        Study::DescribingFunction {},
        Study::Harmonic {},
        Study::PhasePortrait {},
        Study::ClosedBode {},
        Study::Sensitivity { open: OpenAt::H },
        Study::Weight {},
        Study::StepByRoots {},
        Study::CurveIndicators { diagram: tay4_api::diagram::DiagramKind::Process, band, steady },
    ];
    for study in studies {
        // И у системы, которая не собирается: причина одна
        let p = ask(system(&[], "", ""), study.clone()).unwrap_err();
        assert_eq!(p, Problem::not_ready(), "{study:?}");
    }
}

#[test]
fn broken_requests_are_refused() {
    let mut short = uc03("1");
    short.elements.pop();
    let mut twice = uc03("1");
    twice.elements[8] = twice.elements[0].clone();
    let mut text = uc03("1");
    text.elements[0].params[2] = "1,5".into();
    let mut kind = uc03("1");
    kind.elements[4].kind = 300;
    for s in [short, twice, text, kind, uc03("x")] {
        let p = ask(s, Study::Summary {}).unwrap_err();
        assert_eq!((p.msg, p.reason), (Some(MsgCode::M067), Some(ReasonCode::BadRequest)));
    }
    let mut odd = request(uc03("1"), Study::Hurwitz {});
    odd.meta.calc.pade = 5;
    let mut compat = request(uc03("1"), Study::Hurwitz {});
    compat.meta.calc = CalcParams { mode: CalcMode::Compat11, pade: 6, ..compat.meta.calc };
    for r in [odd, compat] {
        let Outcome::Failed(p, None) = run(&r, &mut Log::default(), &()) else { panic!() };
        assert_eq!(p.reason, Some(ReasonCode::PadeOrder));
    }
}

fn quick(meta: SyncRequest) -> Result<SyncReply, Problem> {
    match sync(&Envelope::new(meta)) {
        SyncReply::Refused { problem } => Err(problem),
        reply => Ok(reply),
    }
}

#[test]
fn slider_both_ways() {
    let ask = |from: &str, to: &str, at| {
        quick(SyncRequest::Slider { from: from.into(), to: to.into(), at })
    };
    let slider =
        |position, text: &str, outside| SyncReply::Slider { position, text: text.into(), outside };
    let at = |position| SliderAt::Position { position };
    let value = |t: &str| SliderAt::Value { text: t.into() };
    assert_eq!(ask("5", "15", at(100)), Ok(slider(100, "10", false)));
    assert_eq!(ask("5", "15", at(999)), Ok(slider(200, "15", false)));
    assert_eq!(ask("0", "20", value("0.35")), Ok(slider(4, "0.35", false)));
    assert_eq!(ask("5", "15", value("20")), Ok(slider(200, "20", true)));
    assert_eq!(ask("5", "5.0", at(1)).unwrap_err().msg, Some(MsgCode::M040));
    assert_eq!(ask("5", "A", at(1)).unwrap_err().reason, Some(ReasonCode::BadRequest));
    let range = quick(SyncRequest::SliderRange { value: "-4".into() });
    assert_eq!(range, Ok(SyncReply::SliderRange { from: "-6".into(), to: "-2".into() }));
}

#[test]
fn family_values_are_exact() {
    let ask = |a, b, c| quick(SyncRequest::FamilyValues { a: step(a, b, c) });
    let Ok(SyncReply::FamilyValues { texts }) = ask("0", "0.35", "0.1") else { panic!() };
    assert_eq!(texts, ["0", "0.1", "0.2", "0.3", "0.4"]);
    let Ok(SyncReply::FamilyValues { texts }) = ask("1", "1.000000002", "1e-9") else { panic!() };
    assert_eq!(texts, ["1", "1.000000001", "1.000000002"]);
    assert_eq!(ask("0", "11", "1").map(|_| ()), Ok(()));
    assert_eq!(ask("0", "11.5", "1").unwrap_err().msg, Some(MsgCode::M032));
    assert_eq!(ask("0", "x", "1").unwrap_err().msg, Some(MsgCode::M031));
}

fn formula(text: &str) -> ElementInput {
    ElementInput { position: Position::W, kind: 21, params: vec![], formula: Some(text.into()) }
}

#[test]
fn formula_dialog() {
    let letters = Letters { a: Some("2".into()), ..Letters::default() };
    let reduced = |element| quick(SyncRequest::ReducedForm { element, letters: letters.clone() });
    // FR-INP-026: пример диалога
    let reply = reduced(formula("A*(p+1)/(p^2+3*p+2)*exp(-0.5*p)")).unwrap();
    let SyncReply::ReducedForm { node, num, den, delay, refusal } = reply else { panic!() };
    assert_eq!(text(&node), "(2·p + 2)/(p^2 + 3·p + 2)·e^(\u{2212}0.5·p)");
    assert_eq!((num, den, delay.unwrap().n, refusal), (1, 2, 0.5, None));
    // Звено показано, но в W не годится
    let SyncReply::ReducedForm { refusal, .. } = reduced(formula("p+1")).unwrap() else { panic!() };
    assert_eq!(refusal.unwrap().msg, Some(MsgCode::M007));
    let p = reduced(formula("2p^2^3")).unwrap_err();
    assert_eq!((p.msg, p.reason), (Some(MsgCode::M012), Some(ReasonCode::FormulaPowerOfPower)));
    // Принимается и та, что неверна только при текущих A и B
    let check = |text: &str, a: &str| {
        let letters = Letters { a: Some(a.into()), ..Letters::default() };
        quick(SyncRequest::CheckFormula { text: text.into(), letters })
    };
    assert_eq!(check("1/A", "0"), Ok(SyncReply::CheckFormula {}));
    let p = check("1/(p", "0").unwrap_err();
    assert_eq!((p.msg, p.reason), (None, Some(ReasonCode::FormulaUnclosedParenthesis)));
    assert_eq!(p.at.unwrap().char, Some(3));
}

#[test]
fn trial_build_agrees_with_the_calculation() {
    let trial = |system, open| {
        let reply = quick(SyncRequest::TrialBuild { system, pade: 4, open, blocks: vec![] });
        let Ok(SyncReply::TrialBuild { problem }) = reply else { panic!("{reply:?}") };
        problem.and_then(|p| p.msg)
    };
    // М-K-137: K_R·K_G = −1 — MSG-011
    let g: [&[&str]; 2] = [&["-1"], &["-0.99"]];
    let [bad, good] = g.map(|g| {
        let (w, r): (&[&str], &[&str]) = (&["1", "1"], &["1"]);
        system(&[(Position::W, 3, w), (Position::R, 1, r), (Position::G, 1, g)], "", "")
    });
    assert_eq!(trial(bad, None), Some(MsgCode::M011));
    assert_eq!(trial(good, Some(OpenAt::H)), None);
    // Числитель разомкнутой системы важен, только если его просят
    let zero = system(&[(Position::W, 10, &["1"])], "", "");
    assert_eq!(trial(zero.clone(), None), None);
    assert_eq!(trial(zero, Some(OpenAt::H)), Some(MsgCode::M013));
}

/// М-K-137: негодное значение N или воздействия видит сборка для процесса.
#[test]
fn trial_build_checks_the_moved_blocks() {
    let trial = |n: &[&str], signal: &[&str], blocks: &[Position]| {
        let s = system(
            &[
                (Position::W, 3, &["1", "1"]),
                (Position::R, 1, &["1"]),
                (Position::N, 3, n),
                (Position::F, 5, signal),
            ],
            "",
            "",
        );
        let asked =
            SyncRequest::TrialBuild { system: s, pade: 4, open: None, blocks: blocks.into() };
        let Ok(SyncReply::TrialBuild { problem }) = quick(asked) else { panic!() };
        problem.map(|p| (p.msg.unwrap(), p.at.unwrap().position.unwrap()))
    };
    let (n, f) = (Position::N, Position::F);
    let (good, bad) = (&["1", "0.5"][..], &["0", "1"][..]);
    assert_eq!(trial(good, good, &[n, f]), None);
    // Меандр с нулевым периодом
    assert_eq!(trial(good, bad, &[f]), Some((MsgCode::M007, f)));
    // Ошибка чужого блока ползунку не мешает, и без просьбы процесс не собирается
    assert_eq!(trial(good, bad, &[n]), None);
    assert_eq!(trial(good, bad, &[]), None);
}
