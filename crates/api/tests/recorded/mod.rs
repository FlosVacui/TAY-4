//! Ответы ядра вместо собранных из эталона: каждый сверяется с ним и только
//! потом попадает в образцы.

use serde_json::json;
use tay4_api::diagram::Letter;
use tay4_api::formula::{MathNode, Term};
use tay4_api::reply::{Cell, CellCode, Chunk, FormulaId, NearAxis, StudyResult};
use tay4_api::request::*;
use tay4_api::{Envelope, Outcome, Sink};

mod curves;

use crate::staged::fixture::Fixture;
use crate::staged::system::Linear;
use crate::staged::{Answer, Scenario};

struct Silent;
impl Sink for Silent {
    fn begin(&mut self, _: Envelope<StudyResult>) {}
    fn progress(&mut self, _: u32, _: u32) {}
    fn chunk(&mut self, _: Envelope<Chunk>) {}
}

/// Параметры счёта сеанса по умолчанию.
fn request(system: &SystemInput, study: &Study) -> Envelope<JobRequest> {
    let calc = CalcParams {
        mode: CalcMode::Main,
        pade: 4,
        step: "0.01".into(),
        digits: 5,
        history_mb: 192,
    };
    Envelope::new(JobRequest { system: system.clone(), calc, study: study.clone(), draft: false })
}

fn answer(system: &SystemInput, study: Study) -> Answer {
    let outcome = tay4_api::run(&request(system, &study), &mut Silent, &());
    let Outcome::Done(result) = outcome else { panic!("{study:?}: {outcome:?}") };
    Answer {
        kind: "recorded",
        from: "ядро; числа — тест studies".into(),
        system: system.clone(),
        study,
        result: Some(result),
        problem: None,
    }
}

/// Две буквы сразу: Раус A × B и D-разбиение. В UC такой системы нет, взята
/// контрольная из М-K-062: W = A/((p + 1)(Bp + 1)), R = 1/p.
pub(crate) fn plane() -> Scenario {
    let mut system = Fixture::load("UC03B").system;
    let set = |e: &mut ElementInput, kind, params: &[&str], formula: Option<&str>| {
        e.kind = kind;
        e.params = params.iter().map(|p| (*p).to_owned()).collect();
        e.formula = formula.map(str::to_owned);
    };
    set(&mut system.elements[0], 5, &["A", "0", "1", "B"], None);
    set(&mut system.elements[1], 6, &["1", "0"], None);
    system.letters = Letters { a: Some("1.75".into()), b: Some("1".into()), ..Letters::default() };
    let step = |from: &str, to: &str, step: &str| StepGrid {
        from: from.into(),
        to: to.into(),
        step: step.into(),
    };
    let nodes = |from: &str, to: &str, nodes| NodeGrid { from: from.into(), to: to.into(), nodes };
    let (a, b) = (step("1", "3", "0.5"), step("0.5", "1.5", "0.5"));
    let studies = [
        Study::Summary {},
        Study::TransferFunctions { open: OpenAt::H },
        Study::Hurwitz {},
        Study::RouthGrid { a: Some(a.clone()), b: Some(b.clone()) },
        Study::DPartition1 { letter: Letter::A, range: nodes("0", "3", 200) },
        Study::DPartition2 { a: nodes("0", "3", 40), b: nodes("0.5", "2", 40) },
    ];
    Scenario {
        id: "plane",
        title: "Две буквы: Раус A × B и D-разбиение".into(),
        params: json!({
            "routhA": a, "routhB": b,
            "partitionAFrom": "0", "partitionATo": "3",
            "partitionBFrom": "0.5", "partitionBTo": "2",
        }),
        answers: studies.map(|study| answer(&system, study)).into(),
        system,
    }
}

/// Корни не разделяются: близость к оси и η не определены, и это видно.
/// W = A/((p + 1)³⁰(p + 2)¹⁸), R = 1.
pub(crate) fn cluster() -> Scenario {
    let mut system = plane().system;
    let set = |e: &mut ElementInput, kind, params: &[&str], formula: Option<&str>| {
        e.kind = kind;
        e.params = params.iter().map(|p| (*p).to_owned()).collect();
        e.formula = formula.map(str::to_owned);
    };
    set(&mut system.elements[0], 21, &[], Some("A/((p+1)^30*(p+2)^18)"));
    set(&mut system.elements[1], 1, &["1"], None);
    system.letters = Letters { a: Some("1".into()), ..Letters::default() };
    let a = StepGrid { from: "0".into(), to: "1".into(), step: "0.25".into() };
    let range = NodeGrid { from: "0".into(), to: String::new(), nodes: 200 };
    let studies = [
        Study::Summary {},
        Study::RouthGrid { a: Some(a.clone()), b: None },
        Study::DPartition1 { letter: Letter::A, range },
    ];
    Scenario {
        id: "cluster",
        title: "Корни не разделены: порядок 48".into(),
        params: json!({ "routhA": a }),
        answers: studies.map(|study| answer(&system, study)).into(),
        system,
    }
}

/// Скользящий режим: квантователь в быстрой петле. Счёт останавливается, готовая
/// часть видна (М-F-016, IMP-004).
pub(crate) fn sliding() -> Scenario {
    let mut system = plane().system;
    let kinds: [(usize, u32, &[&str]); 4] =
        [(0, 3, &["1", "1"]), (1, 1, &["1"]), (4, 10, &["1"]), (5, 1, &["0.7"])];
    put(&mut system, &kinds);
    let study = window("10", None);
    let outcome = tay4_api::run(&request(&system, &study), &mut Silent, &());
    let Outcome::Failed(problem, Some(part)) = outcome else { panic!("{outcome:?}") };
    let stopped = Answer {
        kind: "recorded",
        from: "ядро; числа — тест studies".into(),
        system: system.clone(),
        study,
        result: Some(part),
        problem: Some(problem),
    };
    Scenario {
        id: "sliding",
        title: "Скользящий режим: остановка, часть готова".into(),
        params: json!({ "timeTo": "10" }),
        answers: vec![answer(&system, Study::Summary {}), stopped],
        system,
    }
}

/// Частые переключения: кривая есть, но с предупреждением о точности (М-F-016).
pub(crate) fn sensitive() -> Scenario {
    let mut system = plane().system;
    system.elements[0].kind = 21;
    system.elements[0].params = Vec::new();
    system.elements[0].formula = Some("0.83264/((0.08517*p+1)*(0.02304*p+1))".into());
    let kinds: [(usize, u32, &[&str]); 5] = [
        (1, 1, &["0.60015"]),
        (3, 20, &["0.28342", "0.1"]),
        (4, 6, &["0.78266", "0.16742", "0.16742"]),
        (5, 2, &["0.802", "0.2348"]),
        (6, 2, &["1.3765", "0.5763"]),
    ];
    put(&mut system, &kinds);
    let studies = [Study::Summary {}, window("5", None), window("5", Some(Signal::X))];
    Scenario {
        id: "sensitive",
        title: "Кривая чувствительна к данным: частые переключения".into(),
        params: json!({ "timeTo": "5" }),
        answers: studies.map(|study| answer(&system, study)).into(),
        system,
    }
}

/// Поиск минимума по двум буквам с пропусками: неустойчивые узлы и скользящий режим.
/// W = A/(0,5p + 1), квантователь q = 0,25; G = B.
pub(crate) fn search() -> Scenario {
    let mut system = plane().system;
    put(&mut system, &[(0, 3, &["A", "0.5"]), (1, 1, &["1"]), (4, 10, &["0.25"])]);
    system.letters = Letters { a: Some("1".into()), ..Letters::default() };
    let a = StepGrid { from: "0.5".into(), to: "5".into(), step: "0.5".into() };
    let find = |show| Study::Minimum { a: a.clone(), b: None, settling: "8".into(), show };
    let studies = [Study::Summary {}, find(None), find(Some(0)), find(Some(4))];
    Scenario {
        id: "search",
        title: "Поиск минимума: часть вариантов не посчитана".into(),
        params: json!({ "minimumA": a, "settling": "8" }),
        answers: studies.map(|study| answer(&system, study)).into(),
        system,
    }
}

/// Звенья с этими номерами, без букв.
fn put(system: &mut SystemInput, kinds: &[(usize, u32, &[&str])]) {
    for (k, kind, params) in kinds {
        system.elements[*k].kind = *kind;
        system.elements[*k].params = params.iter().map(|p| (*p).to_owned()).collect();
        system.elements[*k].formula = None;
    }
    system.letters = Letters::default();
}

fn window(to: &str, second: Option<Signal>) -> Study {
    let (from, to) = (Some("0".to_owned()), Some(to.to_owned()));
    Study::Process { from, to, second, band: Band::Five, resume: None }
}

/// Чего на кривой нет: 1/(p² + 0,1p + 1)³⁰. Около ω = 1 знаменатель меньше ошибки
/// счёта, рядом значениям верить нельзя, а корни кратности 30 не разделены.
pub(crate) fn holes() -> Scenario {
    let mut system = plane().system;
    system.elements[0].kind = 21;
    system.elements[0].params = Vec::new();
    system.elements[0].formula = Some("1/(p^2+0.1*p+1)^30".into());
    system.elements[1].kind = 1;
    system.elements[1].params = vec!["1".into()];
    system.letters = Letters::default();
    let studies = [
        Study::Summary {},
        Study::Bode { open: OpenAt::H, decades: None },
        Study::Nyquist { open: OpenAt::H, marks: None, popov: false },
        Study::RootTable { of: RootsOf::OpenH },
        Study::FreqTable { open: OpenAt::H },
    ];
    Scenario {
        id: "holes",
        title: "Значение не определено: порядок 60".into(),
        params: json!({ "rootsOf": "openH" }),
        answers: studies.map(|study| answer(&system, study)).into(),
        system,
    }
}

/// Виды, которых нет в эталонах: годограф по K и кривая Попова, у UC-04 — корни при
/// росте запаздывания, весь путь и крупно у потери устойчивости. Числа — тест
/// `curves`.
pub(crate) fn add_missing(scenario: &mut Scenario) {
    let locus = |from: &str, to: &str, step: &str| Study::RootLocus {
        a: StepGrid { from: from.into(), to: to.into(), step: step.into() },
    };
    let studies = match scenario.id {
        "uc-03b" => [
            Study::RootLocusK { open: OpenAt::H },
            Study::Nyquist { open: OpenAt::H, marks: None, popov: true },
        ],
        "uc-04" => [locus("0", "0.702", "0.0117"), locus("0.34", "0.38", "0.002")],
        _ => return,
    };
    let system = scenario.system.clone();
    scenario.answers.extend(studies.map(|study| answer(&system, study)));
}

/// Процесс, каким его не показывают сценарии: полоса ±2 % (UC-05, наибольший K),
/// и следующее окно после «Продолжить» (UC-07). Числа — тест `studies`, модуль
/// `process`.
pub(crate) fn add_process(scenario: &mut Scenario) {
    let find = |s: &Scenario, last: bool| {
        let mut all = s.answers.iter().filter(|a| matches!(a.study, Study::Process { .. }));
        let a = if last { all.next_back() } else { all.next() };
        a.map(|a| (a.system.clone(), a.study.clone(), a.result.clone()))
    };
    match scenario.id {
        "uc-05" => {
            let (system, mut study, _) = find(scenario, true).unwrap();
            if let Study::Process { band, .. } = &mut study {
                *band = Band::Two;
            }
            scenario.answers.push(answer(&system, study));
        }
        "uc-07" => {
            let (system, mut study, first) = find(scenario, false).unwrap();
            if let Study::Process { resume, .. } = &mut study {
                *resume = first.unwrap().meta.path;
            }
            scenario.answers.push(answer(&system, study));
        }
        _ => {}
    }
}

/// UC-08: область автоколебаний по τ — отрезок ДЗ-2 — и по усилению. Числа — тест
/// `studies`, модуль `analysis`.
pub(crate) fn add_region(scenario: &mut Scenario) {
    if scenario.id != "uc-08" {
        return;
    }
    let region =
        |by, from: &str, to: &str| Study::CycleRegion { by, from: from.into(), to: to.into() };
    let system = scenario.system.clone();
    let studies = [region(RegionBy::A, "0.01", "10"), region(RegionBy::K, "0.1", "2")];
    scenario.answers.extend(studies.map(|study| answer(&system, study)));
}

/// Линейная часть с правым полюсом и реле: решение есть, устойчивость метод не
/// определяет, а процесс колеблется.
pub(crate) fn doubt() -> Scenario {
    let mut system = plane().system;
    let set = |e: &mut ElementInput, kind, params: &[&str], formula: Option<&str>| {
        e.kind = kind;
        e.params = params.iter().map(|p| (*p).to_owned()).collect();
        e.formula = formula.map(str::to_owned);
    };
    set(&mut system.elements[0], 21, &[], Some("20/((p-0.5)*(p+1)*(0.2*p+1))"));
    set(&mut system.elements[1], 1, &["1"], None);
    set(&mut system.elements[4], 3, &["1", "0.1"], None);
    system.letters = Letters::default();
    let studies = [
        Study::Summary {},
        Study::Harmonic { to: Some("50".into()) },
        Study::CycleRegion { by: RegionBy::K, from: "0.1".into(), to: "10".into() },
    ];
    Scenario {
        id: "doubt",
        title: "Автоколебание с неясной устойчивостью: правый полюс и реле".into(),
        params: json!({ "timeTo": "50" }),
        answers: studies.map(|study| answer(&system, study)).into(),
        system,
    }
}

/// Большие кривые анализа сверены у всех систем, а хранится у сценария по одной:
/// иначе образцы заняли бы 30 МБ. Подставное ядро отвечает ближайшей.
pub(crate) fn drop_repeats(scenario: &mut Scenario) {
    let mut seen = Vec::new();
    scenario.answers.retain(|a| {
        let big = matches!(
            a.study,
            Study::ClosedBode {}
                | Study::Sensitivity { .. }
                | Study::Nichols { .. }
                | Study::Weight {}
                | Study::PhasePortrait {}
                | Study::Minimum { .. }
                | Study::StepByRoots {}
        );
        let repeat = big && seen.contains(&a.study);
        if big {
            seen.push(a.study.clone());
        }
        !repeat
    });
}

/// Заменить ответы подключённых исследований. Особые случаи остаются: это
/// проверка вида, системы за ними нет.
pub(crate) fn replace(scenario: &mut Scenario) {
    if scenario.id == "special" {
        return;
    }
    for answer in &mut scenario.answers {
        let connected = matches!(
            answer.study,
            Study::Summary {}
                | Study::TransferFunctions { .. }
                | Study::Hurwitz {}
                | Study::RouthGrid { .. }
                | Study::RootTable { .. }
                | Study::RootLocus { .. }
                | Study::PoleZero { .. }
                | Study::Nyquist { .. }
                | Study::Bode { .. }
                | Study::Magnitude { .. }
                | Study::FreqTable { .. }
                | Study::Nichols { .. }
                | Study::ClosedBode {}
                | Study::Sensitivity { .. }
                | Study::Process { .. }
                | Study::Weight {}
                | Study::PhasePortrait {}
                | Study::Minimum { .. }
                | Study::DescribingFunction {}
                | Study::Harmonic { .. }
                | Study::StepByRoots {}
        );
        if !connected {
            continue;
        }
        let name = format!("{} {:?} {:?}", scenario.id, answer.system.letters.a, answer.study);
        let outcome = tay4_api::run(&request(&answer.system, &answer.study), &mut Silent, &());
        let Some(wanted) = answer.result.take() else {
            // Отказ — тоже ответ: он обязан совпасть с сообщением CONTROL 2
            let Outcome::Failed(got, None) = outcome else { panic!("{name}: {outcome:?}") };
            assert_eq!(Some(&got), answer.problem.as_ref(), "{name}");
            answer.kind = "recorded";
            answer.from = format!("ядро; сверено с {}", answer.from);
            continue;
        };
        let Outcome::Done(got) = outcome else { panic!("{name}: {outcome:?}") };
        match &answer.study {
            // Своё окно программы короче, чем у эталона: сверяется окно эталона, а
            // хранится то, что увидит человек
            Study::Process { second, band, .. } => {
                let to = wanted.meta.path.as_ref().map(|p| p.to.clone());
                let study =
                    Study::Process { from: None, to, second: *second, band: *band, resume: None };
                let whole = self::answer(&answer.system, study).result.unwrap();
                compare(answer, &whole, &wanted, &name);
            }
            // Эталон — режим 1.1 (CONTROL 2): у каждого варианта свой отрезок. Сверяется
            // он, а хранится основной режим
            Study::Minimum { .. } => {
                let mut own = request(&answer.system, &answer.study);
                own.meta.calc.mode = CalcMode::Compat11;
                let old = tay4_api::run(&own, &mut Silent, &());
                let Outcome::Done(old) = old else { panic!("{name}: {old:?}") };
                curves::minimum(&old, &wanted, &name);
            }
            _ => compare(answer, &got, &wanted, &name),
        }
        answer.result = Some(got);
        answer.kind = "recorded";
        answer.from = format!("ядро; сверено с {}", answer.from);
    }
}

fn compare(
    answer: &Answer,
    got: &Envelope<StudyResult>,
    wanted: &Envelope<StudyResult>,
    name: &str,
) {
    match &answer.study {
        Study::Summary {} => assert_eq!(got.meta.summary, wanted.meta.summary, "{name}"),
        Study::TransferFunctions { .. } => formulas(answer, &got.meta, name),
        Study::Hurwitz {} => {
            let (got, wanted) = (values(got, 1), values(wanted, 1));
            assert_eq!(got.len(), wanted.len(), "{name}: число определителей");
            for (k, (g, w)) in got.iter().zip(&wanted).enumerate() {
                assert!((g - w).abs() <= 1e-12 * w.abs(), "{name}: Δ{}: {g} и {w}", k + 1);
            }
        }
        Study::RouthGrid { .. } => {
            let (a, b) = (&got.meta.tables[0], &wanted.meta.tables[0]);
            assert_eq!(a.rows.len(), b.rows.len(), "{name}: строк");
            for (x, y) in a.rows.iter().zip(&b.rows) {
                assert_eq!(x.subject, y.subject, "{name}");
                assert_eq!((&x.cells[0], count(&x.cells[1])), (&y.cells[0], count(&y.cells[1])));
                near(&x.cells[1], name);
            }
        }
        _ => curves::compare(&answer.study, got, wanted, name),
    }
}

fn count(cell: &Cell) -> (f64, Option<CellCode>) {
    match cell {
        Cell::Value { value, code, .. } => (value.n, *code),
        other => panic!("{other:?}"),
    }
}

/// Звёздочка — только с основанием, а близость определена: корни этих систем
/// разделяются.
fn near(cell: &Cell, name: &str) {
    let Cell::Value { code, near, .. } = cell else { panic!("{name}: {cell:?}") };
    let star = matches!(near, Some(NearAxis::Exact | NearAxis::Noise));
    assert!(star || *near == Some(NearAxis::Away), "{name}: {near:?}");
    assert!(star || *code != Some(CellCode::Border), "{name}: звезда без основания");
}

fn values(r: &Envelope<StudyResult>, column: usize) -> Vec<f64> {
    let rows = &r.meta.tables[0].rows;
    rows.iter().map(|row| count(&row.cells[column]).0).collect()
}

/// Коэффициенты формулы по убыванию степеней: у `1.5·10⁻⁷·p²` — 1,5·10⁻⁷.
fn coefficients(node: &MathNode) -> Vec<(u32, f64)> {
    fn factor(node: &MathNode) -> (u32, f64) {
        match node {
            MathNode::Num { text } => (0, text.parse().unwrap()),
            MathNode::Sym { text } if text == "p" => (1, 1.0),
            MathNode::Pow { base, exp } => {
                let (power, n) = factor(base);
                let (_, exp) = factor(exp);
                (power * exp as u32, if power == 0 { n.powi(exp as i32) } else { 1.0 })
            }
            MathNode::Mul { items } => {
                items.iter().map(factor).fold((0, 1.0), |a, b| (a.0 + b.0, a.1 * b.1))
            }
            other => panic!("{other:?}"),
        }
    }
    let term = |t: &Term| {
        let (power, n) = factor(&t.node);
        (power, if t.minus { -n } else { n })
    };
    match node {
        MathNode::Sum { items } => items.iter().map(term).collect(),
        one => vec![factor(one)],
    }
}

/// Многочлены Wраз, Φ и D — те же, что у эталона вместе с дробью Паде.
fn formulas(answer: &Answer, got: &StudyResult, name: &str) {
    let id = answer.from.split(['/', '.', ':', ' ']).rev().find(|s| s.starts_with("UC")).unwrap();
    let s = Linear::read(&Fixture::load(id));
    let node = |id| &got.formulas.iter().find(|f| f.id == id).unwrap().node;
    let same = |node: &MathNode, wanted: &[f64], what: &str| {
        let top = wanted.len() as u32 - 1;
        let list = (0..=top).rev().zip(wanted).filter(|(_, c)| **c != 0.0);
        let list: Vec<(u32, f64)> = list.map(|(k, c)| (k, *c)).collect();
        let got = coefficients(node);
        assert_eq!(got.len(), list.len(), "{name}: {what}");
        for (g, w) in got.iter().zip(&list) {
            // Шесть значащих цифр
            assert!(
                g.0 == w.0 && (g.1 - w.1).abs() <= 5.1e-6 * w.1.abs(),
                "{name}: {what} {g:?} {w:?}"
            );
        }
    };
    let fraction = |id, [top, below]: &[Vec<f64>; 2], what: &str| match node(id) {
        MathNode::Frac { num, den } => {
            same(num, top, what);
            same(den, below, what);
        }
        one => {
            // Числитель — тождественный нуль: сказано замечанием
            assert_eq!(
                (one, top.len()),
                (&MathNode::Num { text: "0".into() }, 0),
                "{name}: {what}"
            );
            assert!(got.notes.iter().any(|p| p.msg == Some(tay4_api::problem::MsgCode::M013)));
        }
    };
    fraction(FormulaId::Open, &s.open, "Wраз");
    fraction(FormulaId::Closed, &s.closed, "Φ");
    same(node(FormulaId::Characteristic), &s.closed[1], "D");
    let pade = got.notes.iter().any(|p| p.reason == Some(tay4_api::problem::ReasonCode::PadeUsed));
    let delayed = Fixture::load(id).one("cls", "TauW") != 0.0;
    assert_eq!(pade, delayed, "{name}: замечание о Паде");
}
