//! Корни и частотные характеристики. Числа — UC-01…UC-04 и контрольные числа
//! `docs/math/e_freq.md`, `docs/math/k2_analysis.md`.

use tay4_api::diagram::{Diagram, Guide, Mark, PointRun, Scale};
use tay4_api::reply::{Indicator, IndicatorId as I, TableKind};

use tay4_core::math::{atan2, hypot, log10};

use super::*;

const PI: f64 = core::f64::consts::PI;

fn near(got: f64, want: f64, limit: f64, what: &str) {
    assert!((got - want).abs() <= limit, "{what}: {got}, а нужно {want}");
}

/// Согласие с числом сценария: в нём пять значащих цифр.
fn printed(got: f64, want: f64, what: &str) {
    near(got, want, 5.1e-5 * want.abs().max(1e-3), what);
}

fn indicator(r: &Envelope<StudyResult>, id: I) -> &Indicator {
    let items = r.meta.indicators.iter().flat_map(|g| &g.items);
    items.into_iter().find(|i| i.id == id).unwrap_or_else(|| panic!("нет показателя {id:?}"))
}

fn value(r: &Envelope<StudyResult>, id: I) -> f64 {
    let i = indicator(r, id);
    i.value.unwrap_or_else(|| panic!("{id:?}: {:?}", i.reason)).n
}

fn absent(r: &Envelope<StudyResult>, id: I) -> ReasonCode {
    indicator(r, id).reason.as_ref().unwrap().reason.unwrap()
}

fn line<'a>(r: &'a Envelope<StudyResult>, id: &str) -> (&'a [f64], &'a [f64], &'a [PointRun]) {
    let c = r.meta.diagrams[0].curves.iter().find(|c| c.id == id).unwrap();
    (&r.columns[c.x as usize], &r.columns[c.y as usize], &c.runs)
}

fn marks(d: &Diagram, kind: MarkKind) -> Vec<&Mark> {
    d.marks.iter().filter(|m| m.kind == kind).collect()
}

fn cells(table: &Table, column: usize) -> Vec<f64> {
    let number = |c: &Cell| match c {
        Cell::Value { value, .. } => Some(value.n),
        _ => None,
    };
    table.rows.iter().filter_map(|r| number(&r.cells[column])).collect()
}

fn compat(system: SystemInput, study: Study, pade: u32) -> Envelope<StudyResult> {
    let mut asked = request(system, study);
    asked.meta.calc.mode = CalcMode::Compat11;
    asked.meta.calc.pade = pade;
    match run(&asked, &mut Log::default(), &()) {
        Outcome::Done(r) => r,
        other => panic!("{other:?}"),
    }
}

const NYQUIST: Study = Study::Nyquist { open: OpenAt::H, marks: None, popov: false };
const BODE: Study = Study::Bode { open: OpenAt::H, decades: None };
const TABLE: Study = Study::FreqTable { open: OpenAt::H };
const MAGNITUDE: Study = Study::Magnitude { log: false };

fn at_one(omega: &str) -> Study {
    let marks = Some(step(omega, omega, "1"));
    Study::Nyquist { open: OpenAt::H, marks, popov: false }
}

/// UC-01: W = 2/(2,9p² + 0,85p + 1).
fn uc01(h: &str) -> SystemInput {
    let w: &[&str] = &["2/(2.9*p^2+0.85*p+1)"];
    system(&[(Position::W, 21, w), (Position::R, 1, &["1"]), (Position::H, 1, &[h])], "", "")
}

/// UC-02: K/(T²p² + 2ξTp + 1), ξ — буква A.
fn uc02(xi: &str, h: &str) -> SystemInput {
    let w: &[&str] = &["4.2", "0", "0", "0", "0", "1.2", "A"];
    system(&[(Position::W, 9, w), (Position::R, 1, &["1"]), (Position::H, 1, &[h])], xi, "")
}

/// UC-04: запаздывание τ — буква A.
fn uc04(tau: &str) -> SystemInput {
    let w: &[&str] = &["1", "A", "0.73", "0.37"];
    system(&[(Position::W, 5, w), (Position::R, 3, &["4.07396", "1.17"])], tau, "")
}

fn formula(text: &str) -> SystemInput {
    system(&[(Position::W, 21, &[text]), (Position::R, 1, &["1"])], "", "")
}

// ---------------------------------------------------------------- UC-01, 02

#[test]
fn uc01_frequency_numbers() {
    let r = ask(uc01("1"), BODE).unwrap();
    printed(value(&r, I::GainCrossover), 0.98544, "ωс");
    near(value(&r, I::PhaseMargin), 24.76, 0.005, "γ");
    assert_eq!(absent(&r, I::PhaseCrossover), ReasonCode::NoPhaseCrossover);
    let (w, l, _) = line(&r, "openL");
    let (_, p, _) = line(&r, "openPhase");
    // Срез — узел кривой: курсор встаёт точно на него
    let k = w.iter().position(|&w| w == value(&r, I::GainCrossover)).unwrap();
    assert!(l[k].abs() < 1e-12 && (p[k] + 155.24).abs() < 0.005);
    near(l[0], 6.0206, 0.01, "L(0,01)");
    // Таблица сценария: отметка на каждой частоте
    for (omega, u, v) in [
        ("0.0410", 2.0073, -0.0703),
        ("0.4499", 2.6073, -2.4138),
        ("0.5554", 0.9009, -4.0353),
        ("1.0451", -0.7900, -0.3238),
        ("4.5684", -0.0335, -0.0022),
    ] {
        let r = ask(uc01("1"), at_one(omega)).unwrap();
        let mark = marks(&r.meta.diagrams[0], MarkKind::Frequency)[0];
        near(mark.x, u, 1e-3, omega);
        near(mark.y, v, 1e-3, omega);
        assert_eq!(mark.value.unwrap().value.n, omega.parse::<f64>().unwrap());
    }
    // АЧХ самого звена: H = 0
    let r = ask(uc01("0"), MAGNITUDE).unwrap();
    printed(value(&r, I::ResonanceFrequency), 0.54943, "ωр");
    printed(value(&r, I::PeakModulus), 4.1378, "Amax");
    printed(value(&r, I::ResonancePeak), 2.0689, "M");
    let (w, a, _) = line(&r, "magnitude");
    assert_eq!((w[0], a[0]), (0.0, 2.0));
    let top = a.iter().copied().fold(0.0, f64::max);
    printed(top, 4.1378, "вершина кривой");
    let home = &r.meta.diagrams[0].home;
    assert!(home.y[0].to > top && home.x.to == 5.0, "{home:?}");

    let r = ask(uc01("1"), TABLE).unwrap();
    let t = &r.meta.tables[0];
    assert_eq!((t.kind, t.rows.len()), (TableKind::Frequencies, 1));
    printed(cells(t, 0)[0], 0.98544, "ωс в таблице");
    printed(cells(t, 2)[0], -155.24, "φ(ωс)");
}

#[test]
fn uc02_families() {
    let table = [
        ("0.2", Some(0.79931), 2.5516, 10.717, 1.8822, 12.42),
        ("0.35", Some(0.72409), 1.5250, 6.4051, 1.8453, 21.66),
        ("0.55", Some(0.52374), 1.0885, 4.5718, 1.7664, 33.72),
        ("0.8", None, 1.0, 4.2, 1.6263, 48.03),
    ];
    for (xi, resonance, m, top, cut, margin) in table {
        let r = ask(uc02(xi, "0"), MAGNITUDE).unwrap();
        printed(value(&r, I::ResonancePeak), m, "M");
        printed(value(&r, I::PeakModulus), top, "Amax");
        match resonance {
            Some(w) => printed(value(&r, I::ResonanceFrequency), w, "ωр"),
            None => assert_eq!(absent(&r, I::ResonanceFrequency), ReasonCode::NoResonance),
        }
        let r = ask(uc02(xi, "1"), BODE).unwrap();
        printed(value(&r, I::GainCrossover), cut, "ωс");
        near(value(&r, I::PhaseMargin), margin, 0.006, "γ");
        assert_eq!(r.meta.subject[0].text, xi);
    }
    // Отметки 0…1,5 через 0,25: ряд начинается с наименьшей частоты (FR-INP-018)
    let marks_of = Some(step("0", "1.5", "0.25"));
    let study = Study::Nyquist { open: OpenAt::H, marks: marks_of, popov: true };
    let r = ask(uc02("0.35", "1"), study).unwrap();
    let all = marks(&r.meta.diagrams[0], MarkKind::Frequency);
    assert_eq!(all.len(), 14);
    let w: Vec<f64> = all[..7].iter().map(|m| m.value.unwrap().value.n).collect();
    assert_eq!(w, [1e-6, 0.250001, 0.500001, 0.750001, 1.000001, 1.250001, 1.500001]);
    for (m, (a, phase)) in all[1..7].iter().zip([
        (4.4972, -12.995),
        (5.4866, -33.275),
        (6.3827, -73.217),
        (4.4292, -117.65),
        (2.5728, -139.97),
        (1.6342, -150.64_f64),
    ]) {
        printed(hypot(m.x, m.y), a, "A в отметке");
        near(atan2(m.y, m.x) * 180.0 / PI, phase, 6e-3, "φ в отметке");
    }
    // Попов: (U; ωV)
    let twin = all[7..].iter().zip(&all[..7]);
    for (popov, own) in twin {
        let w = own.value.unwrap().value.n;
        assert_eq!((popov.curve.as_deref(), popov.x), (Some("popov"), own.x));
        near(popov.y, w * own.y, 1e-12, "ωV");
    }
}

// --------------------------------------------------------------------- UC-03

/// UC-03, схема Б: W = A/(p(0,73p + 1)(0,37p + 1)).
fn uc03_astatic(a: &str) -> SystemInput {
    let w: &[&str] = &["A", "0", "0.73", "0.37", "0"];
    system(&[(Position::W, 4, w), (Position::R, 1, &["1"])], a, "")
}

#[test]
fn uc03_critical_gain_from_the_hodograph() {
    for (system, omega, re, gain) in
        [(uc03("1"), 2.6801, -0.098185, 10.1849), (uc03_astatic("1"), 1.9241, -0.24555, 4.0726)]
    {
        let r = ask(system, at_one(&omega.to_string())).unwrap();
        let d = &r.meta.diagrams[0];
        let mark = marks(d, MarkKind::Frequency)[0];
        near(mark.x, re, 1e-5, "Re W(jω₁)");
        near(mark.y, 0.0, 1e-5, "Im W(jω₁)");
        near(-1.0 / mark.x, gain, 1e-3, "Kкр");
        printed(value(&r, I::PhaseCrossover), omega, "ω180");
        let crossing = marks(d, MarkKind::PhaseCrossover)[0];
        near(-1.0 / crossing.x, gain, 1e-4, "Kкр по отметке");
        assert_eq!(d.guides[0], Guide::CriticalPoint);
    }
}

#[test]
fn uc03_root_table_and_locus() {
    let r = ask(uc03("1"), Study::RootTable { of: RootsOf::Closed }).unwrap();
    let [den, num] = &r.meta.tables[..] else { panic!() };
    assert_eq!((den.kind, num.kind), (TableKind::Roots, TableKind::Zeros));
    assert_eq!(cells(den, 0), [3.0, 2.0, 1.0, 0.0]);
    for (got, want) in cells(den, 1).iter().zip([0.316017, 1.5571, 2.27, 2.0]) {
        near(*got, want, 1e-12, "коэффициент");
    }
    let (re, im) = (cells(den, 2), cells(den, 3));
    near(re[0], -0.79080398626, 1e-10, "Re p₁");
    near(re[2], -3.34565859858, 1e-10, "Re p₃");
    // У вещественного корня Im пуста, у свободного члена корня нет
    assert_eq!((re.len(), im.len()), (3, 2));
    near(im[0], 1.12528512411, 1e-10, "Im p₁");
    assert!(cells(den, 4).iter().all(|r| *r > 0.0 && *r < 1e-12));
    assert_eq!(cells(den, 5), [1.0; 3]);
    assert_eq!((num.rows.len(), &num.rows[0].cells[2]), (1, &Cell::Blank {}));
    near(value(&r, I::StabilityDegree), 0.79080398626, 1e-10, "η");

    let r = ask(uc03("1"), Study::RootLocus { a: step("0", "12", "1") }).unwrap();
    let d = &r.meta.diagrams[0];
    assert_eq!(d.curves.len(), 3);
    for c in &d.curves {
        let a = &r.columns[c.param.unwrap().col as usize];
        assert_eq!((a.len(), a[0], a[12]), (13, 0.0, 12.0));
    }
    // Правых корней при 10 нет, при 11 — пара
    let right = |k: usize| d.curves.iter().filter(|c| r.columns[c.x as usize][k] > 0.0).count();
    assert_eq!((right(10), right(11)), (0, 2));
    assert!(reasons(&r.meta.notes).contains(&ReasonCode::CriticalNotReady));
    assert_eq!(absent(&r, I::CriticalA), ReasonCode::NotReady);
    // Показатели — для первого и последнего A
    let subjects: Vec<_> = r.meta.indicators.iter().map(|g| g.subject[0].text.as_str()).collect();
    assert_eq!(subjects, ["0", "12"]);
}

#[test]
fn locus_arrives_in_portions_and_stops() {
    let study = Study::RootLocus { a: step("0", "12", "0.005") };
    let mut log = Log::default();
    let Outcome::Done(r) = run(&request(uc03("1"), study.clone()), &mut log, &()) else { panic!() };
    // Куски вместе — те же точки, что и в ответе
    let (mut next, mut total) = (0, 0.0);
    for chunk in &log.chunks {
        let p = &chunk.meta.points[0];
        assert_eq!(p.from, next);
        next += chunk.columns[p.x as usize].len() as u32;
        total += chunk.columns[p.x as usize].iter().sum::<f64>();
    }
    let xs = || r.meta.diagrams[0].curves.iter().map(|c| &r.columns[c.x as usize]);
    assert_eq!(next as usize, xs().map(Vec::len).sum::<usize>());
    near(total, xs().flatten().sum(), 1e-6, "сумма Re");
    assert_eq!((log.frames.len(), log.progress.last()), (1, Some(&(2401, 2401))));

    let stopped = run(&request(uc03("1"), study), &mut Log::default(), &After(5000.into()));
    let Outcome::Cancelled(Some(part)) = stopped else { panic!("{stopped:?}") };
    let shown = part.columns[part.meta.diagrams[0].curves[0].x as usize].len();
    assert!(!part.meta.complete && shown > 1 && shown < 2401, "{shown}");
}

/// Отказ в узле называет узел; годографа тогда нет. FR-ROO-007.
#[test]
fn locus_names_the_refused_node() {
    // T = 1 − A: при A = 2 параметр негоден? Петля 1 + R·G = 0 при A = −1
    let system = system(
        &[
            (Position::W, 5, &["A", "0", "1", "1"]),
            (Position::R, 1, &["1"]),
            (Position::G, 1, &["A"]),
        ],
        "1",
        "",
    );
    let problem = ask(system, Study::RootLocus { a: step("-2", "0", "0.5") }).unwrap_err();
    assert_eq!(problem.msg, Some(MsgCode::M011));
    let node = problem.at.unwrap().node.unwrap();
    assert_eq!((node[0].letter, node[0].text.as_str()), (Letter::A, "-1"));
}

// --------------------------------------------------------------------- UC-04

#[test]
fn uc04_margins_follow_the_delay() {
    let table = [
        ("0", 34.6882925),
        ("0.1755", 17.8817286),
        ("0.3510", 1.0751648),
        ("0.5265", -15.7313990),
        ("0.7020", -32.5379628),
    ];
    for (tau, margin) in table {
        for study in [NYQUIST, BODE, TABLE, Study::Nichols { open: OpenAt::H }] {
            let r = ask(uc04(tau), study).unwrap();
            near(value(&r, I::PhaseMargin), margin, 6e-8, tau);
            printed(value(&r, I::GainCrossover), 1.6714, "ωс");
            // Запаздывание точное: дроби Паде в счёте нет
            assert!(!reasons(&r.meta.notes).contains(&ReasonCode::PadeUsed));
        }
    }
    let r = ask(uc04("0"), TABLE).unwrap();
    near(value(&r, I::GainMargin), 7.9588, 5e-5, "Gm");
    let t = &r.meta.tables[0];
    printed(cells(t, 0)[1], 2.6801, "ω180");
    printed(cells(t, 1)[1], -7.9588, "L(ω180)");
    assert_eq!(cells(t, 2)[1], -180.0);
    let phase = 34.6882925 - 180.0;
    let arc = |g: &Guide| matches!(g, Guide::MarginArc { phase: p } if (p - phase).abs() < 1e-6);
    assert!(ask(uc04("0"), NYQUIST).unwrap().meta.diagrams[0].guides.iter().any(arc));
    // Совместимость: дробь Паде, и это сказано
    for (pade, margin) in [(2, 1.0805815), (4, 1.0751648)] {
        let r = compat(uc04("0.3510"), NYQUIST, pade);
        near(value(&r, I::PhaseMargin), margin, 1e-7, "γ по Паде");
        assert!(reasons(&r.meta.notes).contains(&ReasonCode::PadeUsed));
    }
}

// ------------------------------------------------------------ чего нет — видно

/// Полюс на оси, нуль на оси, неопределённый участок и переполнение: линия
/// рвётся, а причина названа и в точке, и словами.
#[test]
fn holes_are_named() {
    // 1/(p² + 1) — полюс при ω = 1
    let r = ask(formula("1/(p^2+1)"), BODE).unwrap();
    for id in ["openL", "openPhase"] {
        let (w, y, runs) = line(&r, id);
        let hole = runs.iter().find(|r| r.code == PointCode::Pole).unwrap();
        assert!(hole.empty && w[hole.from as usize] == 1.0, "{id}: {hole:?}");
        assert!(y[hole.from as usize].is_nan());
    }
    let note = |r: &Envelope<StudyResult>, code| {
        let found = r.meta.notes.iter().find(|n| n.reason == Some(code));
        found.unwrap_or_else(|| panic!("{code:?}: {:?}", r.meta.notes)).args.clone()
    };
    assert_eq!(note(&r, ReasonCode::CurvePole)["from"], ArgValue::Text("1".into()));
    let r = ask(formula("1/(p^2+1)"), NYQUIST).unwrap();
    note(&r, ReasonCode::CurvePole);
    let r = ask(formula("1/(p^2+1)"), MAGNITUDE).unwrap();
    assert_eq!(line(&r, "magnitude").2.len(), 1);
    assert_eq!(absent(&r, I::PeakModulus), ReasonCode::Unbounded);
    // Нуль на оси: уровня и фазы нет, модуль — ноль
    let r = ask(formula("(p^2+4)/(p+1)^3"), BODE).unwrap();
    assert_eq!(note(&r, ReasonCode::CurveZero)["from"], ArgValue::Text("2".into()));

    // (p² + 0,1p + 1)³⁰: около ω = 1 знаменатель меньше ошибки счёта
    let r = ask(formula("1/(p^2+0.1*p+1)^30"), BODE).unwrap();
    let (w, _, runs) = line(&r, "openL");
    let hole = runs.iter().find(|r| r.code == PointCode::Undetermined).unwrap();
    assert!(hole.empty && w[hole.from as usize] < 1.0 && w[hole.to as usize] > 1.0);
    let args = note(&r, ReasonCode::CurveUndetermined);
    assert_eq!(args["single"], ArgValue::Text("no".into()));
    // Усиление на резонансе 0,2: среза нет, но доказать это поиск не может
    let r = ask(formula("2e-31/(p^2+0.1*p+1)^30"), BODE).unwrap();
    assert_eq!(absent(&r, I::GainCrossover), ReasonCode::SearchIncomplete);
    note(&r, ReasonCode::SearchIncomplete);
    // В таблице частот на месте числа — причина с границами
    let r = ask(formula("2e-31/(p^2+0.1*p+1)^30"), TABLE).unwrap();
    let Cell::Empty { reason } = &r.meta.tables[0].rows[0].cells[0] else { panic!() };
    assert_eq!(reason.reason, Some(ReasonCode::SearchIncomplete));

    let delayed = |tau: &'static str| {
        let w: &[&str] = &["2", tau, "1", "0"];
        system(&[(Position::W, 5, w), (Position::R, 1, &["1"])], "", "")
    };
    // |ωτ| > 2⁵⁰: фаза есть, но верить ей нельзя
    let r = ask(delayed("1e17"), BODE).unwrap();
    note(&r, ReasonCode::PhaseDoubtful);
    let (_, _, runs) = line(&r, "openPhase");
    assert!(runs.iter().any(|r| r.code == PointCode::PhaseUnreliable && !r.empty));
    near(value(&r, I::GainCrossover), 3.0_f64.sqrt(), 1e-12, "ωс от τ не зависит");
    // Запас по фазе — число с пометкой
    let margin = indicator(&r, I::PhaseMargin);
    assert!(margin.value.is_some());
    assert_eq!(margin.reason.as_ref().unwrap().reason, Some(ReasonCode::PhaseDoubtful));
    // Фаза быстрее сетки: линия не проводится, и это сказано
    let r = ask(delayed("100"), BODE).unwrap();
    note(&r, ReasonCode::PhaseTooFast);
}

#[test]
fn zero_channel_and_bad_windows_are_refused() {
    let mut zero = uc01("1");
    zero.elements[1].params = vec!["0".into()];
    for study in [NYQUIST, BODE, TABLE, MAGNITUDE, Study::RootLocusK { open: OpenAt::H }] {
        let problem = ask(zero.clone(), study.clone()).unwrap_err();
        assert_eq!(problem.msg, Some(MsgCode::M013), "{study:?}");
    }
    let decades = Some(Decades { from: 0, to: 4 });
    let problem = ask(uc01("1"), Study::Bode { open: OpenAt::H, decades }).unwrap_err();
    assert_eq!(problem.reason, Some(ReasonCode::BadRequest));
}

/// Частот нет — сказано после законченного поиска. FR-FRQ-022.
#[test]
fn empty_frequency_table() {
    let r = ask(formula("0.5/(p+1)"), TABLE).unwrap();
    assert!(r.meta.tables[0].rows.is_empty());
    assert!(r.meta.notes.iter().any(|n| n.msg == Some(MsgCode::M017)));
    assert_eq!(absent(&r, I::GainCrossover), ReasonCode::BelowUnity);
    // Модуль равен единице всюду: не одна частота, а участок
    let w: &[&str] = &["0", "0", "1", "0"];
    let loop_g = (Position::G, 21, &["exp(-p)"][..]);
    let own = system(&[(Position::W, 5, w), (Position::R, 1, &["1"]), loop_g], "", "");
    let r = ask(own, Study::FreqTable { open: OpenAt::X }).unwrap();
    // Нисходящего среза при этом нет: запаса по фазе не назначить
    assert_eq!(absent(&r, I::GainCrossover), ReasonCode::NoGainCrossover);
    let Cell::Empty { reason } = &r.meta.tables[0].rows[0].cells[0] else { panic!() };
    assert_eq!(reason.reason, Some(ReasonCode::SearchInterval));
}

// ------------------------------------------------------------------- анализ

#[test]
fn bode_window_is_four_decades() {
    for (to, from) in [(1, -3), (2, -2), (3, -1)] {
        let decades = Some(Decades { from, to });
        let r = ask(uc01("1"), Study::Bode { open: OpenAt::H, decades }).unwrap();
        let (w, _, _) = line(&r, "openL");
        let ends = (log10(w[0]), log10(w[w.len() - 1]));
        assert_eq!(ends, (f64::from(from), f64::from(to)));
    }
    // «Авто» показывает срез: здесь он при 0,005 рад/с
    let r = ask(formula("0.005/p"), BODE).unwrap();
    assert_eq!(r.meta.diagrams[0].home.x.from, 1e-3);
}

/// М-K-030…032.
#[test]
fn nichols_numbers() {
    let study = Study::Nichols { open: OpenAt::H };
    let r = ask(formula("4/(p+1)^3"), study.clone()).unwrap();
    near(value(&r, I::GainCrossover), 1.232818761939, 1e-11, "ωс");
    near(value(&r, I::PhaseMargin), 27.141630595376, 1e-10, "γ");
    near(value(&r, I::GainMargin), 6.020599913280, 1e-10, "Gm");
    let d = &r.meta.diagrams[0];
    let points =
        |d: &Diagram| d.guides.iter().filter(|g| matches!(g, Guide::CriticalLevel { .. })).count();
    assert_eq!(points(d), 1);
    let (phase, _, _) = line(&r, "nichols");
    near(phase[phase.len() - 1], -269.828112718756, 1e-9, "φ(1000)");
    // Запаздывание уводит фазу дальше: точек столько, сколько оборотов
    let w: &[&str] = &["2", "0.01", "1", "0"];
    let delayed = system(&[(Position::W, 5, w), (Position::R, 1, &["1"])], "", "");
    let r = ask(delayed, study).unwrap();
    assert_eq!(points(&r.meta.diagrams[0]), 2, "−180° и −540°");
}

/// М-K-070, М-K-071.
#[test]
fn closed_bode_numbers() {
    let r = ask(formula("2/(p+1)"), Study::ClosedBode {}).unwrap();
    near(value(&r, I::ZeroGain), 2.0 / 3.0, 1e-15, "Φ(0)");
    near(value(&r, I::Bandwidth), 3.0, 1e-12, "ωп");
    let (w, l, _) = line(&r, "closedL");
    let (_, p, _) = line(&r, "closedPhase");
    let one = w.iter().position(|&w| w == 1.0).unwrap();
    near(l[one], -3.979400086720, 1e-11, "L(1)");
    near(p[one], -18.434948822922, 1e-11, "φ(1)");
    let r = ask(formula("4/(p^2+p+1)"), Study::ClosedBode {}).unwrap();
    near(value(&r, I::PeakLevel), 5.274263730311, 1e-11, "Lmax");
    near(value(&r, I::ResonanceFrequency), 2.121320343560, 1e-11, "ωр");
    let (_, p, _) = line(&r, "closedPhase");
    near(p[p.len() - 1], -179.942703953105, 1e-10, "φ(1000)");
    // Сетка гуще, когда фазу крутит запаздывание
    let r = ask(uc04("0.7020"), Study::ClosedBode {}).unwrap();
    assert!(line(&r, "closedL").0.len() > 30_000);
    assert!(!reasons(&r.meta.notes).contains(&ReasonCode::PhaseTooFast));
}

/// М-K-072, М-K-073.
#[test]
fn sensitivity_numbers() {
    let study = Study::Sensitivity { open: OpenAt::H };
    let r = ask(formula("2/(p^2+p+1)"), study.clone()).unwrap();
    near(value(&r, I::SensitivityPeak), 1.619663445976, 1e-11, "Ms");
    near(value(&r, I::SensitivityFrequency), 1.931851652578, 1e-10, "ω(Ms)");
    near(value(&r, I::ComplementaryPeak), 1.206045378311, 1e-11, "Mt");
    near(value(&r, I::ComplementaryFrequency), 1.581138830084, 1e-10, "ω(Mt)");
    near(value(&r, I::GainMarginBound), 8.345378058652, 1e-10, "оценка Gm");
    near(value(&r, I::PhaseMarginBound), 35.962543792988, 1e-10, "оценка γ");
    // Максимум дальше окна: глобальный — 3, а не край
    let r = ask(formula("4/(1+p/900)^3"), study.clone()).unwrap();
    near(value(&r, I::SensitivityPeak), 3.0, 1e-9, "Ms");
    near(value(&r, I::GainMarginBound), 20.0 * log10(1.5), 1e-8, "оценка Gm");
    // С запаздыванием оценки нет: глобальность не доказана
    let r = ask(uc04("0.1755"), study.clone()).unwrap();
    assert_eq!(absent(&r, I::GainMarginBound), ReasonCode::PeakNotProven);
    // H ≠ 1: T — не Φ
    let mut half = formula("2/(p+1)");
    half.elements[2].params = vec!["0.5".into()];
    let r = ask(half, study).unwrap();
    let (_, t, _) = line(&r, "complementary");
    near(t[0], 20.0 * log10(0.5), 1e-5, "T(0) = 1/2");
}

#[test]
fn maps_and_the_gain_locus() {
    // М-K-010: полюса 0 и −2, нуль −1, замкнутая — −7 ± √37
    let own =
        system(&[(Position::W, 21, &["3/(0.5*p+1)"]), (Position::R, 21, &["(2*p+2)/p"])], "", "");
    let r = ask(own, Study::PoleZero { open: OpenAt::H }).unwrap();
    let d = &r.meta.diagrams[0];
    let xs = |kind| marks(d, kind).iter().map(|m| m.x).collect::<Vec<_>>();
    assert_eq!((xs(MarkKind::Pole), xs(MarkKind::Zero)), (vec![0.0, -2.0], vec![-1.0]));
    near(xs(MarkKind::Root)[0], -0.917237469702, 1e-12, "корень");
    let poles = r.meta.notes.iter().find(|n| n.reason == Some(ReasonCode::MapPoles)).unwrap();
    let count = |k: &str| poles.args[k].clone();
    assert_eq!((count("left"), count("axis")), (ArgValue::Number(1.0), ArgValue::Number(1.0)));

    let study = Study::RootLocusK { open: OpenAt::H };
    let r = ask(formula("1/(p*(p+1)*(p+2))"), study).unwrap();
    let d = &r.meta.diagrams[0];
    assert_eq!(d.curves.len(), 3);
    let k = &r.columns[d.curves[0].param.unwrap().col as usize];
    assert_eq!((k.len(), k[401]), (402, 1e3));
    // Kкр = 6: до него правых корней нет, после — два
    let right = |k: usize| d.curves.iter().filter(|c| r.columns[c.x as usize][k] > 0.0).count();
    let after = k.partition_point(|&k| k <= 6.0);
    assert_eq!((right(after - 1), right(after)), (0, 2));
    assert_eq!((marks(d, MarkKind::Pole).len(), marks(d, MarkKind::Root).len()), (3, 3));
}

/// М-K-111, М-K-112: μ — по левым корням и у неустойчивой системы.
#[test]
fn oscillation_uses_left_roots_only() {
    // Корни +0,3 ± j и −2 ± 0,5j
    let r = ask(
        formula("1/((p^2-0.6*p+1.09)*(p^2+4*p+4.25)-1)"),
        Study::RootTable { of: RootsOf::Closed },
    )
    .unwrap();
    near(value(&r, I::StabilityDegree), -0.3, 1e-12, "η");
    near(value(&r, I::OscillationIndex), 0.25, 1e-12, "μ");
    near(value(&r, I::Damping), 1.0, 1e-9, "ψ");
}

/// Кратный корень: метка «?» и пояснение. FR-ROO-014.
#[test]
fn doubtful_roots_are_marked() {
    let r = ask(formula("1/(p+1)^4"), Study::RootTable { of: RootsOf::OpenH }).unwrap();
    let den = &r.meta.tables[0];
    let marked = |r: &tay4_api::reply::Row| {
        matches!(r.cells[2], Cell::Value { code: Some(CellCode::Doubtful), .. })
    };
    assert_eq!(den.rows.iter().filter(|r| marked(r)).count(), 4);
    assert_eq!(cells(den, 5), [4.0; 4]);
    assert!(reasons(&r.meta.notes).contains(&ReasonCode::RootsDoubtful));
}

/// Логарифмическая ось АЧХ начинается не с нуля.
#[test]
fn magnitude_on_a_log_axis() {
    let r = ask(uc01("1"), Study::Magnitude { log: true }).unwrap();
    let d = &r.meta.diagrams[0];
    assert_eq!((d.x.scale, d.home.x.from), (Scale::Log10, 0.01));
    assert!(line(&r, "magnitude").0[0] > 0.0);
}

/// Прерванная кривая отдаёт готовое начало или ничего, но не отказ. FR-FRQ-023.
#[test]
fn cancelled_curves() {
    let studies = [
        NYQUIST,
        BODE,
        MAGNITUDE,
        TABLE,
        Study::Nichols { open: OpenAt::H },
        Study::ClosedBode {},
        Study::Sensitivity { open: OpenAt::H },
        Study::PoleZero { open: OpenAt::H },
        Study::RootTable { of: RootsOf::Closed },
        Study::RootLocusK { open: OpenAt::H },
    ];
    let mut parts = 0;
    for study in studies {
        for polls in (0..2000).step_by(37) {
            let flag = After(polls.into());
            match run(&request(uc04("0.3510"), study.clone()), &mut Log::default(), &flag) {
                Outcome::Cancelled(Some(part)) => {
                    assert!(!part.meta.complete);
                    assert!(part.columns.iter().any(|c| !c.is_empty()), "{study:?}, {polls}");
                    parts += 1;
                }
                Outcome::Cancelled(None) => {}
                // Счёт успел кончиться раньше отмены
                Outcome::Done(_) => break,
                Outcome::Failed(p, _) => panic!("{study:?}, {polls}: {p:?}"),
            }
        }
    }
    assert!(parts > 50, "{parts}");
}
