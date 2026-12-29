//! Сценарии UC-01…UC-09 и особые случаи.

pub(crate) mod build;
pub(crate) mod fixture;
pub(crate) mod system;

use serde_json::{Value as Json, json};
use tay4_api::diagram::*;
use tay4_api::number::Unit;
use tay4_api::problem::{MsgCode, Place, Position, Problem, ReasonCode};
use tay4_api::reply::{StabilityState, StudyResult, Summary};
use tay4_api::request::*;
use tay4_api::{Envelope, problem::ArgValue};
use tay4_core::math::{exp, log10};

use build::{Columns, diagram, envelope, line};
use fixture::Fixture;
use system::Linear;

/// Ответ на одно исследование.
pub(crate) struct Answer {
    /// `staged` — собран из эталона, `recorded` — ответ ядра.
    pub(crate) kind: &'static str,
    /// Откуда числа.
    pub(crate) from: String,
    /// Для какой системы: буквы и звенья.
    pub(crate) system: SystemInput,
    pub(crate) study: Study,
    pub(crate) result: Option<Envelope<StudyResult>>,
    pub(crate) problem: Option<Problem>,
}

/// Пометка образца, собранного из эталона.
const STAGED: &str = "staged";

/// Вариант и ответы на его исследования.
pub(crate) struct Scenario {
    pub(crate) id: &'static str,
    pub(crate) title: String,
    pub(crate) system: SystemInput,
    /// Параметры сеанса, с которыми сценарий открывается.
    pub(crate) params: Json,
    pub(crate) answers: Vec<Answer>,
}

/// Система и длительность окна процесса, с.
type Case = (&'static str, f64);

fn scenario(id: &'static str, title: &str, params: Json, cases: &[Case]) -> Scenario {
    let first = Fixture::load(cases[0].0);
    let answers =
        cases.iter().flat_map(|&(name, to)| answers_of(&Fixture::load(name), to)).collect();
    Scenario { id, title: title.into(), system: first.system, params, answers }
}

/// Отметки частот, которых ждут UC-02 и UC-04.
fn marks_of(fx: &Fixture) -> Option<StepGrid> {
    match &fx.id[..4] {
        "UC02" => Some(step("0", "1.5", "0.25")),
        "UC04" => Some(step("0.27857", "1.6714", "0.27857")),
        _ => None,
    }
}

fn answers_of(fx: &Fixture, to: f64) -> Vec<Answer> {
    let mut out = Vec::new();
    let mut add = |study, windows: &str, result: Envelope<StudyResult>| {
        let from = format!("{}: {windows}", fx.from);
        out.push(Answer {
            kind: STAGED,
            from,
            system: fx.system.clone(),
            study,
            result: Some(result),
            problem: None,
        });
    };
    let grid = |name: char| fx.grid(name).unwrap_or_else(|| step("0", "10", "1"));
    let s = match fx.one("cls", "TauW") {
        0.0 => Linear::read(fx),
        _ => Linear::delayed(fx, &Fixture::load("UC04_0")),
    };
    let nonlinear = fx.int("input", "NL")[0] == 1;
    // Узлы для сверки кривых есть только у fixtures
    let nodes = fx.has("ach", "A");
    add(Study::Summary {}, "cls, input, roots", build::summary(fx));
    add(Study::TransferFunctions { open: OpenAt::H }, "scheme", build::formulas(&s));
    add(
        Study::RootTable { of: RootsOf::Closed },
        "roottab.cden, rootq",
        build::root_table(fx, 'c'),
    );
    add(Study::RootTable { of: RootsOf::OpenH }, "roottab.oden", build::root_table(fx, 'o'));
    add(Study::PoleZero { open: OpenAt::H }, "roottab.cden, roottab.cnum", build::pole_zero(fx));
    add(Study::Hurwitz {}, "routh.hurwitz", build::hurwitz(fx));
    if fx.has("god", "na") {
        add(Study::RootLocus { a: grid('A') }, "god", build::locus(fx));
        add(Study::RouthGrid { a: Some(grid('A')), b: None }, "rthgrid", build::routh(fx));
    }
    if fx.has("min", "count") {
        let study = Study::Minimum { a: grid('A'), b: None, settling: String::new(), show: None };
        add(study, "min, cls.e", build::minimum(fx));
    }
    let how = "scheme, freqq; точки между узлами — по многочленам scheme";
    if s.has_open() {
        if nodes {
            s.check_open(fx);
        }
        for marks in [None, marks_of(fx)] {
            let answer = build::nyquist(fx, &s, marks.as_ref());
            let wanted = marks.is_some();
            let study = Study::Nyquist { open: OpenAt::H, marks, popov: false };
            // Без отметок ответ нужен всегда, второй — только если сценарий их ждёт
            if wanted || matches!(study, Study::Nyquist { marks: None, .. }) {
                add(study, how, answer);
            }
        }
        add(Study::Bode { open: OpenAt::H, decades: None }, how, build::bode(fx, &s, true));
        add(Study::FreqTable { open: OpenAt::H }, "freqq", build::frequencies(fx));
        add(Study::Nichols { open: OpenAt::H }, how, build::nichols(fx, &s));
        add(Study::Sensitivity { open: OpenAt::H }, how, build::sensitivity(&s));
    }
    if nodes {
        s.check_closed(fx);
    }
    let how = "scheme, freqqa; точки между узлами — по многочленам scheme";
    add(Study::Magnitude { log: false }, how, build::magnitude(fx, &s));
    add(Study::ClosedBode {}, how, build::bode(fx, &s, false));
    // Окно сценария; у UC-04 оно не задано, и его подбирает ядро
    let own = !fx.id.starts_with("UC04");
    let process = |second| Study::Process {
        from: own.then(|| "0".to_owned()),
        to: own.then(|| build::letter_text(to)),
        second,
        band: Band::Five,
        resume: None,
    };
    if nonlinear {
        let how = "оракул relay_process, точки через 0,1 с";
        add(process(None), how, build::process_relay(fx, false));
        add(process(Some(Signal::X)), how, build::process_relay(fx, true));
    } else if s.delay != 0.0 {
        let how = "cls, stepq; точки между узлами — РК4 по многочленам scheme";
        add(process(None), how, build::process_delayed(fx, &s));
    } else {
        let how = "точки — по корням roottab; показатели — оракул step";
        if nodes {
            s.check_step(fx);
        }
        add(process(None), how, build::process(fx, &s, to));
        add(Study::StepByRoots {}, how, build::step_by_roots(&s, to));
        add(Study::PhasePortrait {}, how, build::phase_portrait(&s, to));
    }
    if fx.has("weight", "t") {
        add(Study::Weight {}, "weight: 21 узел", build::weight(fx));
    }
    if !s.has_open() {
        for study in [
            Study::Nyquist { open: OpenAt::H, marks: None, popov: false },
            Study::Bode { open: OpenAt::H, decades: None },
            Study::FreqTable { open: OpenAt::H },
        ] {
            // В CONTROL 2 — то же сообщение: messages этого же файла.
            out.push(Answer {
                kind: STAGED,
                from: format!("{}: messages", fx.from),
                system: fx.system.clone(),
                study,
                result: None,
                problem: Some(Problem::new(MsgCode::M013)),
            });
        }
    }
    out
}

fn step(from: &str, to: &str, step: &str) -> StepGrid {
    StepGrid { from: from.into(), to: to.into(), step: step.into() }
}

pub(crate) fn all() -> Vec<Scenario> {
    let range = |g: StepGrid| json!({ "locusA": g, "routhA": g, "minimumA": g });
    let with = |base: Json, more: Json| {
        let (Json::Object(mut a), Json::Object(b)) = (base, more) else { unreachable!() };
        a.extend(b);
        Json::Object(a)
    };
    let relay = with(range(step("1", "3", "0.5")), json!({ "timeTo": "50" }));
    let mut all = vec![
        scenario(
            "uc-01",
            "UC-01 звено второго порядка",
            json!({ "timeTo": "20" }),
            &[("UC01", 20.0)],
        ),
        scenario(
            "uc-02",
            "UC-02 колебательное звено, семейства по ξ (H = 0; для АФХ и ЛАЧХ H = 1)",
            json!({ "timeTo": "50", "marks": step("0", "1.5", "0.25") }),
            &[
                ("UC02_1", 50.0),
                ("UC02_2", 50.0),
                ("UC02_3", 50.0),
                ("UC02_4", 50.0),
                ("UC02H1_1", 50.0),
                ("UC02H1_2", 50.0),
                ("UC02H1_3", 50.0),
                ("UC02H1_4", 50.0),
            ],
        ),
        scenario(
            "uc-03a",
            "UC-03 критический коэффициент, схема А",
            with(range(step("0", "12", "1")), json!({ "timeTo": "20" })),
            &[("UC03A", 20.0)],
        ),
        scenario(
            "uc-03b",
            "UC-03 критический коэффициент, схема Б",
            with(range(step("0", "6", "0.5")), json!({ "timeTo": "20" })),
            &[("UC03B", 20.0)],
        ),
        scenario(
            "uc-04",
            "UC-04 запаздывание: запасы и τкр",
            json!({
                "marks": step("0.27857", "1.6714", "0.27857"),
                "marginArc": true,
                "locusA": step("0", "0.702", "0.0117"),
            }),
            &[
                ("UC04_0", 10.0),
                ("UC04_1", 10.0),
                ("UC04_2", 10.0),
                ("UC04_3", 10.0),
                ("UC04_4", 10.0),
            ],
        ),
        scenario(
            "uc-05",
            "UC-05 показатели качества статической САР",
            with(range(step("1", "4", "0.5")), json!({ "timeTo": "40" })),
            &[
                ("UC05_1", 40.0),
                ("UC05_2", 40.0),
                ("UC05_3", 40.0),
                ("UC05_4", 40.0),
                ("UC05_5", 40.0),
                ("UC05_6", 40.0),
                ("UC05_7", 40.0),
            ],
        ),
        scenario(
            "uc-06",
            "UC-06 астатическая САР при том же M",
            with(range(step("0", "6", "0.5")), json!({ "timeTo": "40" })),
            &[("UC06K", 40.0)],
        ),
        scenario(
            "uc-07",
            "UC-07 реле: автоколебания",
            relay.clone(),
            &[
                ("UC07_1", 50.0),
                ("UC07_2", 50.0),
                ("UC07_3", 50.0),
                ("UC07_4", 50.0),
                ("UC07_5", 50.0),
            ],
        ),
        scenario(
            "uc-08",
            "UC-08 гармоническая линеаризация",
            with(relay, json!({ "cycleBy": "A", "cycleFrom": "0.01", "cycleTo": "10" })),
            &[("UC07_3", 50.0)],
        ),
        scenario(
            "uc-09",
            "UC-09 непрерывный аналог дискретного ПИ",
            json!({ "timeTo": "40" }),
            &[("UC09", 40.0)],
        ),
    ];
    let uc08 = all.iter_mut().find(|s| s.id == "uc-08").unwrap();
    let fx = Fixture::load("UC07_3");
    for (study, result) in [
        (Study::Harmonic { to: Some("50".into()) }, build::harmonic(&Linear::read(&fx))),
        (Study::DescribingFunction {}, build::describing()),
    ] {
        uc08.answers.push(Answer {
            kind: STAGED,
            from: "docs/requirements/use-cases.md, UC-08: классическая формула N(a), δ = 0".into(),
            system: fx.system.clone(),
            study,
            result: Some(result),
            problem: None,
        });
    }
    all.push(special());
    all
}

/// Случаи, которых нет в UC: пустые точки, скачки, девять кривых, отказы сборки
/// и расчёта. Кривые — простые функции: проверяют вид, а не расчёт.
fn special() -> Scenario {
    let base = Fixture::load("UC05_7");
    let from = "простая функция: проверка вида, а не расчёта";
    let answer = |study, result| Answer {
        kind: STAGED,
        from: from.into(),
        system: base.system.clone(),
        study,
        result: Some(result),
        problem: None,
    };
    let refuse = |study, problem| Answer {
        kind: STAGED,
        from: "каталог сообщений: проверка вида".into(),
        system: base.system.clone(),
        study,
        result: None,
        problem: Some(problem),
    };
    let place = |position| Place { position: Some(position), ..Place::default() };
    let blocks = |list: &str| ArgValue::Text(list.into());
    let problems = vec![
        Problem::new(MsgCode::M007)
            .at(Place { kind: Some(5), param: Some(2), ..place(Position::W) })
            .arg("blocks", blocks("W")),
        Problem::new(MsgCode::M012)
            .because(ReasonCode::FormulaMissingOperator)
            .at(Place { kind: Some(21), char: Some(7), ..place(Position::H) })
            .arg("position", blocks("H")),
    ];
    let broken = Summary {
        pade: None,
        order: 0,
        state: StabilityState::Unknown,
        right: 0,
        nonlinear: true,
        negative: true,
        delayed: vec![Position::G],
        problems,
    };
    let summary = StudyResult { summary: Some(broken), complete: true, ..StudyResult::default() };
    Scenario {
        id: "special",
        title: "Особые случаи".into(),
        system: base.system.clone(),
        params: json!({}),
        answers: vec![
            answer(Study::Summary {}, Envelope::new(summary)),
            refuse(
                Study::TransferFunctions { open: OpenAt::H },
                Problem::new(MsgCode::M007)
                    .at(Place { kind: Some(5), param: Some(2), ..place(Position::W) })
                    .arg("blocks", blocks("W")),
            ),
            answer(Study::Bode { open: OpenAt::H, decades: None }, holes()),
            answer(
                Study::Process {
                    from: None,
                    to: None,
                    second: Some(Signal::F),
                    band: Band::Five,
                    resume: None,
                },
                jumps(),
            ),
            answer(Study::StepByRoots {}, nine()),
            refuse(
                Study::RootTable { of: RootsOf::Closed },
                Problem::new(MsgCode::M008).at(place(Position::R)),
            ),
            refuse(
                Study::RouthGrid { a: Some(step("0", "1", "1")), b: None },
                Problem::new(MsgCode::M009).arg("limit", ArgValue::Number(60.0)),
            ),
            refuse(
                Study::Hurwitz {},
                Problem::new(MsgCode::M011).because(ReasonCode::LoopDegenerate),
            ),
            refuse(
                Study::Magnitude { log: false },
                Problem::new(MsgCode::M042).because(ReasonCode::Overflow),
            ),
            refuse(Study::Nichols { open: OpenAt::H }, Problem::new(MsgCode::M046)),
            refuse(Study::Weight {}, Problem::new(MsgCode::M049).at(place(Position::F))),
            refuse(
                Study::DescribingFunction {},
                Problem::new(MsgCode::M035).at(place(Position::N)),
            ),
        ],
    }
}

/// 1/(p² + 1): при ω = 1 полюс, рядом фазе верить нельзя.
fn holes() -> Envelope<StudyResult> {
    let omega: Vec<f64> =
        (0..=200).map(|k| tay4_core::math::exp10(f64::from(k - 100) / 100.0)).collect();
    let pole = 100_u32;
    let level = omega.iter().map(|w| {
        let d = (1.0 - w * w).abs();
        if d == 0.0 { f64::NAN } else { -20.0 * log10(d) }
    });
    let phase = omega.iter().enumerate().map(|(i, _)| match i {
        100 => f64::NAN,
        i if i < 100 => 0.0,
        _ => -180.0,
    });
    let (level, phase): (Vec<_>, Vec<_>) = (level.collect(), phase.collect());
    let mut c = Columns::default();
    let runs = vec![
        PointRun { from: 90, to: pole - 1, code: PointCode::PhaseUnreliable, empty: false },
        PointRun { from: pole, to: pole, code: PointCode::Pole, empty: true },
        PointRun { from: pole + 1, to: 110, code: PointCode::PhaseUnreliable, empty: false },
    ];
    let w = c.add(omega);
    let l = Curve { runs: runs[1..2].to_vec(), ..line("openL", CurveRole::Main, w, c.add(level)) };
    let f = Curve { runs, axis: 1, ..line("openPhase", CurveRole::Second, w, c.add(phase)) };
    let mut d = diagram(DiagramKind::Bode, vec![l, f], &c);
    d.home.y = vec![Range { from: -40.0, to: 40.0 }, Range { from: -270.0, to: 90.0 }];
    envelope(d, c)
}

/// Меандр и отклик апериодического звена: вторая кривая со скачками.
fn jumps() -> Envelope<StudyResult> {
    let (mut t, mut f, mut jumps) = (Vec::new(), Vec::new(), Vec::new());
    for k in 0..5_u32 {
        let level = if k % 2 == 0 { 1.0 } else { -1.0 };
        if k > 0 {
            jumps.push(Jump { at: t.len() as u32 - 1, node: JumpNode::Right });
        }
        t.extend((0..=20).map(|i| f64::from(k) * 2.0 + f64::from(i) / 10.0));
        f.extend([level; 21]);
    }
    let mut y = Vec::with_capacity(t.len());
    let mut last = (0.0, 0.0);
    for (&t, &f) in t.iter().zip(&f) {
        // точное решение y' = (f − y)/0,5 на отрезке постоянного f
        last = (t, f + (last.1 - f) * exp(-(t - last.0) / 0.5));
        y.push(last.1);
    }
    let mut c = Columns::default();
    let time = c.add(t);
    let main = line("y", CurveRole::Main, time, c.add(y));
    let second = Curve { jumps, ..line("second", CurveRole::Second, time, c.add(f)) };
    let mut d = diagram(DiagramKind::Process, vec![main, second], &c);
    d.home = Viewport { x: Range { from: 0.0, to: 10.0 }, y: vec![Range { from: -1.5, to: 1.5 }] };
    // Предела у меандра нет: опора — хвост, и это видно у показателя
    let mut out = envelope(d, c);
    out.meta.indicators = vec![build::tail(last.1)];
    out
}

/// Девять кривых: все стили токенов сразу.
fn nine() -> Envelope<StudyResult> {
    let mut c = Columns::default();
    let time = c.add((0..=200).map(|k| f64::from(k) / 10.0).collect());
    let curves = (1..=9)
        .map(|n: u32| {
            let y = (0..=200).map(|k| 1.0 - exp(-f64::from(k) / 10.0 / f64::from(n))).collect();
            let id = format!("variant-{n}-0");
            let subject = vec![Subject { letter: Letter::A, text: n.to_string() }];
            Curve { subject, ..line(&id, CurveRole::Branch, time, c.add(y)) }
        })
        .collect();
    let mut d = diagram(DiagramKind::StepByRoots, curves, &c);
    d.guides = vec![Guide::Level { axis: 0, y: 1.0 }];
    d.y[0].unit = Unit::None;
    envelope(d, c)
}
