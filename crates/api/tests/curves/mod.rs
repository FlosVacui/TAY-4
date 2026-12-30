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

/// Замечание с этой причиной.
fn named(r: &Envelope<StudyResult>, code: ReasonCode) -> &Problem {
    let found = r.meta.notes.iter().find(|n| n.reason == Some(code));
    found.unwrap_or_else(|| panic!("{code:?}: {:?}", r.meta.notes))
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
    assert_eq!(w, [1e-6, 0.25, 0.5, 0.75, 1.0, 1.25, 1.5]);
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
    // Kкр и пересечения оси. FR-QLT-006
    let gain = 1.90 * 1.54 * 1.10 / (1.17 * 0.73 * 0.37);
    near(value(&r, I::CriticalA), gain, 1e-12, "Kкр");
    near(value(&r, I::CriticalFrequency), 2.680141389571, 1e-11, "ωкр");
    let crossing = marks(d, MarkKind::Critical);
    assert_eq!(crossing.len(), 2, "пара ±jω");
    assert_eq!((crossing[0].x, crossing[0].y), (0.0, -crossing[1].y));
    near(crossing[0].value.unwrap().value.n, gain, 1e-12, "подпись отметки");
    let event = named(&r, ReasonCode::AxisCrossed);
    let text = |k: &str| match &event.args[k] {
        ArgValue::Text(t) => t.clone(),
        ArgValue::Number(n) => n.to_string(),
    };
    assert_eq!(
        ["name", "value", "omega", "direction", "next", "right"].map(text),
        ["A", "10.1849", "2.68014", "right", "unstable", "2"]
    );
}

/// Столбец показателя по узлам годографа.
fn along(r: &Envelope<StudyResult>, id: I) -> &[f64] {
    let nodes = r.meta.nodes.as_ref().unwrap();
    let column = nodes.items.iter().find(|c| c.id == id).unwrap();
    &r.columns[column.col as usize]
}

/// Показатели годографа — при нынешнем A, даже если это не узел сетки или оно вне её; у
/// выбранной точки — свои. Числа — те же, что у таблицы корней и у Рауса. FR-ROO-009,
/// FR-QLT-007.
#[test]
fn locus_quality_is_of_the_current_letter() {
    let quality = [I::StabilityDegree, I::OscillationIndex, I::Damping, I::RightRoots];
    let of = |r: &Envelope<StudyResult>, id| {
        let item = indicator(r, id);
        (item.value, item.reason.as_ref().and_then(|p| p.reason))
    };
    let table = |a: &str| ask(uc03(a), Study::RootTable { of: RootsOf::Closed }).unwrap();
    // 1,018 — между узлами, 2 — узел, 30 — вне сетки, 11 — неустойчива
    for a in ["1.018", "2", "30", "11", "0"] {
        let grid = Study::RootLocus { a: step("0", "12", "1") };
        let r = ask(uc03(a), grid).unwrap();
        let [group] = &r.meta.indicators[..] else { panic!("{a}: {:?}", r.meta.indicators) };
        assert_eq!(group.subject.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), [a]);
        let want = table(a);
        for id in quality {
            assert_eq!(of(&r, id), of(&want, id), "{a} {id:?}");
        }
        // Отметка — корни той же таблицы, каждый на своей ветви
        let d = &r.meta.diagrams[0];
        let now = marks(d, MarkKind::Current);
        if a == "30" {
            assert!(now.is_empty());
            continue;
        }
        let den = &want.meta.tables[0];
        let mut found: Vec<f64> = now.iter().map(|m| m.x).collect();
        let mut roots = cells(den, 2);
        found.sort_by(f64::total_cmp);
        roots.sort_by(f64::total_cmp);
        assert_eq!(found, roots, "{a}");
        let mut owners: Vec<_> = now.iter().map(|m| m.curve.clone().unwrap()).collect();
        owners.sort();
        owners.dedup();
        assert_eq!(owners.len(), 3, "{a}");
        for m in &now {
            // ветвь — та, что проходит рядом
            let c = d.curves.iter().find(|c| Some(&c.id) == m.curve.as_ref()).unwrap();
            let (x, y) = (&r.columns[c.x as usize], &r.columns[c.y as usize]);
            let k = a.parse::<f64>().unwrap().round() as usize;
            assert!(hypot(x[k] - m.x, y[k] - m.y) < 0.05, "{a} {m:?}");
        }
        let named: Vec<_> = now.iter().filter_map(|m| m.value).collect();
        assert_eq!(named.len(), 1);
        assert_eq!(named[0].value.n, a.parse::<f64>().unwrap());
    }
    // Узлы: в каждом — числа таблицы корней при этом A, пустое — с причиной
    let r = ask(uc03("1.018"), Study::RootLocus { a: step("0", "12", "1") }).unwrap();
    let nodes = r.meta.nodes.as_ref().unwrap();
    assert_eq!(r.columns[nodes.at as usize], (0..=12).map(f64::from).collect::<Vec<_>>());
    for k in 0..=12_u32 {
        let want = table(&k.to_string());
        for id in quality {
            let (value, reason) = of(&want, id);
            let got = along(&r, id)[k as usize];
            assert_eq!(value.map(|v| v.n), (!got.is_nan()).then_some(got), "{k} {id:?}");
            let column = nodes.items.iter().find(|c| c.id == id).unwrap();
            let note = column.notes.iter().find(|n| (n.from..=n.to).contains(&k));
            assert_eq!(note.and_then(|n| n.reason.reason), reason, "{k} {id:?}");
        }
    }
    assert_eq!(along(&r, I::RightRoots)[9..], [0.0, 0.0, 2.0, 2.0]);
    // Раус при тех же A: столько же корней справа
    let grid = |to: &str| step("0", to, "1");
    let routh = ask(uc03("1"), Study::RouthGrid { a: Some(grid("12")), b: None }).unwrap();
    let right = cells(&routh.meta.tables[0], 1);
    assert_eq!(right, along(&r, I::RightRoots));
    // Буквы A в звеньях нет: одни корни, узлов и отметки нет
    let r = ask(formula("1/(p+1)^2"), Study::RootLocus { a: step("0", "3", "1") }).unwrap();
    assert!(r.meta.nodes.is_none() && marks(&r.meta.diagrams[0], MarkKind::Current).is_empty());
    assert_eq!(value(&r, I::RightRoots), 0.0);
    // При нынешнем A = 0 звено 1/(Ap + 1) не собирается, а годограф есть: причина вместо
    // чисел
    let own = system(&[(Position::W, 3, &["1", "A"])], "0", "");
    let r = ask(own, Study::RootLocus { a: step("1", "3", "1") }).unwrap();
    assert!(quality.iter().all(|&id| indicator(&r, id).value.is_none()));
    assert!(indicator(&r, I::StabilityDegree).reason.is_some());
    assert!(marks(&r.meta.diagrams[0], MarkKind::Current).is_empty());
}

/// 1 + R·G = 0 при A = −4,7: корень уходит через бесконечность, и это сказано своими
/// словами, а Kкр назван. Совет уменьшить шаг здесь не помог бы. R-bug010-3.
#[test]
fn degenerate_loop_does_not_hide_the_critical_value() {
    for grid in [step("-20", "20", "2"), step("-20", "20", "0.13")] {
        let own = system(
            &[
                (Position::W, 3, &["0.92", "1.17"]),
                (Position::R, 1, &["A"]),
                (Position::G, 11, &["4.7"]),
            ],
            "1",
            "",
        );
        let r = ask(own, Study::RootLocus { a: grid }).unwrap();
        near(value(&r, I::CriticalA), -1.0 / 0.92, 1e-12, "Kкр");
        let note = named(&r, ReasonCode::LoopEscapes);
        assert_eq!(note.args["value"], ArgValue::Text("-4.7".into()));
        assert!(!r.meta.notes.iter().any(|n| {
            matches!(n.reason, Some(ReasonCode::CriticalUnresolvedAt | ReasonCode::RootEscapes))
        }));
    }
    // При A = 0 звено не собирается: мельче шаг не поможет, и совета нет
    let own = system(&[(Position::W, 3, &["1", "A"])], "1", "");
    let r = ask(own, Study::RootLocus { a: step("-1.5", "1.5", "1") }).unwrap();
    named(&r, ReasonCode::ZeroNotAssembled);
}

/// D-разбиение и годограф отвечают одинаково: узел A = 0 стоит на границе, а в следующем
/// шаге система теряет устойчивость. BUG-013.
#[test]
fn partition_agrees_with_the_locus() {
    let own = || {
        system(
            &[
                (Position::W, 4, &["A", "1.8", "0.86", "2.6", "0.94"]),
                (Position::R, 1, &["1"]),
                (Position::H, 3, &["1", "1.9"]),
                (Position::G, 3, &["0.28", "4.3"]),
            ],
            "1",
            "",
        )
    };
    let locus = ask(own(), Study::RootLocus { a: step("0", "20", "1") }).unwrap();
    let gain = value(&locus, I::CriticalA);
    near(gain, 0.804517515405867, 1e-10, "Kкр");
    for nodes in [20, 200] {
        let range = NodeGrid { from: "0".into(), to: "20".into(), nodes };
        let r = ask(own(), Study::DPartition1 { letter: Letter::A, range }).unwrap();
        let at: Vec<f64> =
            marks(&r.meta.diagrams[0], MarkKind::Critical).iter().map(|m| m.x).collect();
        assert_eq!((at.len(), at[0]), (2, 0.0), "{nodes} {at:?}");
        near(at[1], gain, 1e-10, "граница");
    }
}

/// Граница возможна, но не определена: участок назван, и «корни не пересекают ось» не
/// сказано. BUG-013.
#[test]
fn undecided_partition_is_said() {
    let mut own = formula("(A-1.5)/((A-1.5)*p^2+p)");
    own.letters.a = Some("1".into());
    let range = NodeGrid { from: "0".into(), to: "4".into(), nodes: 5 };
    let r = ask(own, Study::DPartition1 { letter: Letter::A, range }).unwrap();
    let note = named(&r, ReasonCode::BoundaryUnresolvedAt);
    let text = |k: &str| note.args[k].clone();
    assert_eq!(
        (text("from"), text("to")),
        (ArgValue::Text("1".into()), ArgValue::Text("2".into()))
    );
    assert!(!r.meta.notes.iter().any(|n| n.reason == Some(ReasonCode::NoCriticalValue)));
}

/// W = K/p² со скоростной связью: при A = 0 система на границе, и это край сетки.
/// BUG-014.
#[test]
fn boundary_at_the_first_node_is_named() {
    for (k, r, t) in [("4", "2.48", "0.99"), ("8.15", "0.28", "1.02"), ("7.7", "0.269", "0.977")] {
        for h in ["0.2", "0.005"] {
            let own = system(
                &[(Position::W, 13, &[k]), (Position::R, 1, &[r]), (Position::G, 3, &["A", t])],
                "1",
                "",
            );
            let r = ask(own, Study::RootLocus { a: step("0", "2", h) }).unwrap();
            assert_eq!(absent(&r, I::CriticalA), ReasonCode::CriticalAtEdge, "{k} {h}");
        }
    }
}

/// 1 + R·G = 0 при A = 2: D-разбиение и годограф говорят одно и то же, и совета увеличить
/// число узлов нет — он не помог бы. R-bug010-8.
#[test]
fn partition_names_a_degenerate_loop_like_the_locus() {
    let own = || {
        system(
            &[
                (Position::W, 3, &["0.92", "1.17"]),
                (Position::R, 1, &["A"]),
                (Position::G, 1, &["-0.5"]),
            ],
            "1",
            "",
        )
    };
    let locus = ask(own(), Study::RootLocus { a: step("0.1", "5.1", "1") }).unwrap();
    let said = named(&locus, ReasonCode::LoopEscapes);
    assert_eq!(said.args["next"], ArgValue::Text("unstable".into()));
    // узла в точке нет; он в ней точно — там годограф отказывает целиком
    for (from, to, nodes) in [("0.1", "5.1", 6), ("0", "5", 6), ("0.1", "5.1", 501)] {
        let range = NodeGrid { from: from.into(), to: to.into(), nodes };
        let r = ask(own(), Study::DPartition1 { letter: Letter::A, range }).unwrap();
        assert_eq!(named(&r, ReasonCode::LoopEscapes), said, "{from} {nodes}");
        let at = marks(&r.meta.diagrams[0], MarkKind::Critical);
        assert_eq!(at.len(), 1, "{from} {nodes}");
        near(at[0].x, 2.0, 1e-12, "граница");
        assert!(!r.meta.notes.iter().any(|n| {
            matches!(n.reason, Some(ReasonCode::BoundaryUnresolvedAt | ReasonCode::NoCriticalValue))
        }));
    }
    // узлы, добавленные у самого ухода, теснее ошибки его места: лишнего «не определено» нет
    let near_node = system(
        &[
            (Position::W, 3, &["-0.252", "4.68"]),
            (Position::R, 1, &["A"]),
            (Position::H, 1, &["-0.82"]),
            (Position::G, 1, &["-0.28"]),
        ],
        "1",
        "",
    );
    let range = NodeGrid { from: "0".into(), to: "5".into(), nodes: 200 };
    let r = ask(near_node, Study::DPartition1 { letter: Letter::A, range }).unwrap();
    named(&r, ReasonCode::LoopEscapes);
    assert!(!r.meta.notes.iter().any(|n| n.reason == Some(ReasonCode::BoundaryUnresolvedAt)));
    // по двум буквам клетки вдоль такой линии построены
    let two = system(
        &[(Position::W, 3, &["0.92", "B"]), (Position::R, 1, &["A"]), (Position::G, 1, &["-0.5"])],
        "1",
        "1",
    );
    let grid = |from: &str, to: &str| NodeGrid { from: from.into(), to: to.into(), nodes: 6 };
    let study = Study::DPartition2 { a: grid("0.1", "5.1"), b: grid("1", "2") };
    let r = ask(two, study).unwrap();
    assert!(!r.meta.notes.iter().any(|n| n.reason == Some(ReasonCode::CellsUnresolved)));
}

/// Узел A = 0, в котором пара стоит на оси, — на самой границе, а не рядом. R-bug010-9.
#[test]
fn partition_puts_the_boundary_into_the_node() {
    for (k, r, t) in [("0.93", "9.8", "0.464"), ("8.15", "0.28", "1.02"), ("7.7", "0.269", "0.977")]
    {
        for kind in [3, 14] {
            let own = system(
                &[(Position::W, 13, &[k]), (Position::R, 1, &[r]), (Position::G, kind, &["A", t])],
                "1",
                "",
            );
            let range = NodeGrid { from: "0".into(), to: "2".into(), nodes: 11 };
            let r = ask(own, Study::DPartition1 { letter: Letter::A, range }).unwrap();
            let at: Vec<f64> =
                marks(&r.meta.diagrams[0], MarkKind::Critical).iter().map(|m| m.x).collect();
            assert_eq!(at, [0.0], "{k} {kind}");
        }
    }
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

/// UC-04 на годографе: система теряет устойчивость при τ = 0,36223, ω = 1,6714 — то
/// же, что запас по запаздыванию при τ = 0. Сетки — как у образцов витрины.
#[test]
fn uc04_locus_finds_the_critical_delay() {
    for grid in [step("0", "0.702", "0.0117"), step("0.34", "0.38", "0.002")] {
        let r = ask(uc04("0"), Study::RootLocus { a: grid }).unwrap();
        printed(value(&r, I::CriticalA), 0.36223, "τкр");
        printed(value(&r, I::CriticalFrequency), 1.6714, "ωкр");
        let d = &r.meta.diagrams[0];
        assert_eq!(marks(d, MarkKind::Critical).len(), 2);
        named(&r, ReasonCode::AxisCrossed);
    }
}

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
    let note = |r: &Envelope<StudyResult>, code| named(r, code).args.clone();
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
    assert_eq!((marks(d, MarkKind::Pole).len(), marks(d, MarkKind::Root).len()), (3, 0));
    // K = 1 — нынешняя система: отметка на каждой ветви, подпись у одной
    let now = marks(d, MarkKind::Current);
    assert_eq!((now.len(), now.iter().filter(|m| m.value.is_some()).count()), (3, 1));
    assert!(now.iter().all(|m| m.curve.is_some()));
    let one = k.iter().position(|&k| k == 1.0).unwrap();
    assert_eq!(along(&r, I::StabilityDegree)[one], value(&r, I::StabilityDegree));
    assert_eq!(along(&r, I::RightRoots)[401], 2.0);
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

// ----------------------------------------- все корни на годографе (R-4.3c-1)

/// Точки годографа узел за узлом: узел точки — по её A.
fn drawn(r: &Envelope<StudyResult>) -> std::collections::BTreeMap<u64, Vec<(f64, f64)>> {
    let mut nodes = std::collections::BTreeMap::new();
    for c in &r.meta.diagrams[0].curves {
        let col = |i: u32| &r.columns[i as usize];
        let a = col(c.param.unwrap().col);
        assert_eq!((col(c.x).len(), col(c.y).len()), (a.len(), a.len()));
        for ((a, x), y) in a.iter().zip(col(c.x)).zip(col(c.y)) {
            nodes.entry(a.to_bits()).or_insert_with(Vec::new).push((*x, *y));
        }
    }
    nodes
}

fn sorted(mut z: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    z.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    z
}

/// Корни замкнутой системы из таблицы корней.
fn tabled(system: SystemInput) -> Vec<(f64, f64)> {
    let mut asked = request(system, Study::RootTable { of: RootsOf::Closed });
    asked.meta.calc.digits = 17;
    let Outcome::Done(r) = run(&asked, &mut Log::default(), &()) else { panic!() };
    let number = |c: &Cell| if let Cell::Value { value, .. } = c { Some(value.n) } else { None };
    let row =
        |r: &tay4_api::reply::Row| Some((number(&r.cells[2])?, number(&r.cells[3]).unwrap_or(0.0)));
    r.meta.tables[0].rows.iter().filter_map(row).collect()
}

/// Порядок растёт вдоль A: τ = A и T₁ = A от нуля.
#[test]
fn locus_keeps_the_roots_when_the_order_grows() {
    let points = |system, grid| {
        let r = ask(system, Study::RootLocus { a: grid }).unwrap();
        drawn(&r).values().map(Vec::len).sum::<usize>()
    };
    // При τ = 0 порядок 3, дальше — с дробью Паде 4 — 7
    assert_eq!(points(uc04("0"), step("0", "10", "1")), 3 + 10 * 7);
    let w: &[&str] = &["1", "0", "A", "0.37"];
    let inertia = system(&[(Position::W, 5, w), (Position::R, 1, &["1"])], "1", "");
    assert_eq!(points(inertia.clone(), step("0", "1", "0.1")), 1 + 10 * 2);
    assert_eq!(points(inertia, step("0.1", "1", "0.1")), 10 * 2);
}

/// Сколько корней нашло ядро в узле, столько на графике и в таблице — и те же
/// самые. Случайные варианты: A стоит в усилении, постоянной времени,
/// запаздывании, в разных звеньях и в нескольких сразу; сетка — от нуля и через
/// ноль, в обе стороны.
#[test]
fn every_root_is_drawn_and_tabled() {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = move |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % n
    };
    let mut seen = [0_usize; 4];
    for _ in 0..250 {
        let mut pick = |list: &[&'static str]| list[next(list.len() as u64) as usize];
        let gain: &[&str] = &["A", "1", "2.5", "-0.7", "A"];
        let time: &[&str] = &["A", "0", "0.73", "0.2", "1.17"];
        let delay: &[&str] = &["0", "0", "A", "0.3"];
        let w = [pick(gain), pick(delay), pick(time), pick(time)];
        let r = [pick(gain), pick(time)];
        let g = [pick(&["0", "0", "0.4", "A"]), pick(delay), pick(time), pick(&["0", "0.5"])];
        let own = [(Position::W, 5, &w[..]), (Position::R, 3, &r[..]), (Position::G, 5, &g[..])];
        let grid = [("0", "2", "0.25"), ("-1", "1", "0.5"), ("2", "0", "-0.5"), ("0", "3", "1")];
        let (from, to, by) = grid[next(4) as usize];
        let make = |a: &str| system(&own, a, "");
        if !w.contains(&"A") && !r.contains(&"A") && !g.contains(&"A") {
            continue;
        }
        // Отрицательные T и τ ядро отвергает: такой годограф отказывает целиком
        let Ok(r) = ask(make("1"), Study::RootLocus { a: step(from, to, by) }) else {
            seen[0] += 1;
            continue;
        };
        let nodes = drawn(&r);
        let counts: Vec<usize> = nodes.values().map(Vec::len).collect();
        seen[1] += 1;
        seen[2] += usize::from(counts.iter().any(|n| *n != counts[0]));
        for (a, points) in nodes {
            let a = f64::from_bits(a);
            let table = tabled(make(&a.to_string()));
            assert_eq!(sorted(points), sorted(table), "{w:?} {r:?} {g:?}, A = {a}", r = own[1]);
            seen[3] += 1;
        }
    }
    // Проверка не пуста: порядок меняется у многих, узлов — сотни
    assert!(seen[1] > 80 && seen[2] > 25 && seen[3] > 500, "{seen:?}");
}

/// То же по ходу счёта: облако из кусков и готовый ответ — одни и те же точки.
#[test]
fn chunks_and_the_answer_hold_the_same_roots() {
    let mut log = Log::default();
    let study = Study::RootLocus { a: step("0", "10", "1") };
    let Outcome::Done(r) = run(&request(uc04("0"), study), &mut log, &()) else { panic!() };
    let mut cloud = Vec::new();
    for part in &log.chunks {
        for p in &part.meta.points {
            let col = |i: u32| part.columns[i as usize].iter().copied();
            cloud.extend(col(p.x).zip(col(p.y)));
        }
    }
    let all: Vec<_> = drawn(&r).into_values().flatten().collect();
    assert_eq!(sorted(cloud), sorted(all));
}

// ------------------------------------------- показатели по корням, Kкр (R-2)

#[test]
fn root_quality_says_what_is_absent() {
    let closed = Study::RootTable { of: RootsOf::Closed };
    // Правый корень и ни одного левого
    let r = ask(formula("0.5/(p-1)"), closed.clone()).unwrap();
    near(value(&r, I::StabilityDegree), -0.5, 1e-15, "η");
    assert_eq!(absent(&r, I::OscillationIndex), ReasonCode::NoLeftRoots);
    assert_eq!(absent(&r, I::Damping), ReasonCode::NoLeftRoots);
    // Вещественные левые: колебаний нет, и ψ не ноль, а не определена
    let r = ask(formula("0.1/((p+1)*(p+2))"), closed.clone()).unwrap();
    assert_eq!(value(&r, I::OscillationIndex), 0.0);
    assert_eq!(absent(&r, I::Damping), ReasonCode::NoOscillation);
    // На границе η — точный ноль, а не шум
    let r = ask(formula("8/(p+1)^3"), closed).unwrap();
    assert_eq!(value(&r, I::StabilityDegree), 0.0);
    // Годограф UC-03 при A = 0: корни вещественные
    let r = ask(uc03("0"), Study::RootLocus { a: step("0", "10", "1") }).unwrap();
    let psi = r.meta.indicators[0].items.iter().find(|i| i.id == I::Damping).unwrap();
    assert_eq!(psi.reason.as_ref().unwrap().reason, Some(ReasonCode::NoOscillation));
}

/// Кратный корень определяет η: число с пометкой.
#[test]
fn doubtful_root_marks_the_number() {
    let r = ask(formula("0/(p+1)^4"), Study::RootTable { of: RootsOf::Closed }).unwrap();
    let eta = indicator(&r, I::StabilityDegree);
    near(eta.value.unwrap().n, 1.0, 1e-9, "η");
    assert_eq!(eta.reason.as_ref().unwrap().reason, Some(ReasonCode::RootDoubtful));
}

#[test]
fn crossings_are_named_and_classified() {
    let locus = |text: &str, grid: StepGrid| {
        let mut own = formula(text);
        own.letters.a = Some("1".into());
        ask(own, Study::RootLocus { a: grid }).unwrap()
    };
    let text = |p: &Problem, k: &str| match &p.args[k] {
        ArgValue::Text(t) => t.clone(),
        ArgValue::Number(n) => n.to_string(),
    };
    // М-K-023: ветвь уходит влево, а система остаётся неустойчивой
    let r = locus("-A/((p-2)*(p-1))", step("1", "3", "0.5"));
    let event = named(&r, ReasonCode::AxisCrossed);
    let said = ["value", "omega", "direction", "next", "right"].map(|k| text(event, k));
    assert_eq!(said, ["2", "0", "left", "same", "1"]);
    near(value(&r, I::CriticalA), 2.0, 1e-14, "Kкр");
    // Вещественный корень в нуле — одна отметка
    assert_eq!(marks(&r.meta.diagrams[0], MarkKind::Critical).len(), 1);
    // Сетка по убыванию — те же события, «дальше» — при росте A
    let back = locus("-A/((p-2)*(p-1))", step("3", "1", "-0.5"));
    assert_eq!(named(&back, ReasonCode::AxisCrossed), event);
    // Дальше система устойчива: 1/((p − 1)(p + 3)) при A = 3
    let r = locus("A/((p-1)*(p+3))", step("0", "8", "1"));
    let event = named(&r, ReasonCode::AxisCrossed);
    assert_eq!(["value", "next"].map(|k| text(event, k)), ["3", "stable"]);
    // Пересечений нет
    let r = locus("A/((p+1)*(p+2))", step("0", "5", "1"));
    assert_eq!(absent(&r, I::CriticalA), ReasonCode::NoCriticalValue);
    // Граница на краю: (p + 1)³ + A, A до 8
    let r = locus("A/(p+1)^3", step("0", "8", "1"));
    let reason = indicator(&r, I::CriticalA).reason.clone().unwrap();
    assert_eq!(reason.reason, Some(ReasonCode::CriticalAtEdge));
    assert_eq!(text(&reason, "value"), "8");
    named(&r, ReasonCode::AxisHeld);
    // Интегратор при A = 0 стоит в нуле: это начало, а не событие
    let r = ask(uc03_astatic("1"), Study::RootLocus { a: step("0", "6", "0.5") }).unwrap();
    near(value(&r, I::CriticalA), 1.10 / (0.73 * 0.37), 1e-12, "Kкр схемы Б");
    assert!(!reasons(&r.meta.notes).contains(&ReasonCode::AxisHeld));
    // Незатухающая пара: границы устойчивости нет
    let r = locus("(p^2+4)*A/((p+1)*(p^2+4)*(p+3))", step("0", "3", "1"));
    assert_eq!(absent(&r, I::CriticalA), ReasonCode::UndampedPair);
    named(&r, ReasonCode::UndampedAt);
    // В совместимости — линейная интерполяция между узлами
    let r = compat(uc03("1"), Study::RootLocus { a: step("0", "12", "1") }, 4);
    near(value(&r, I::CriticalA), 10.189582440688, 1e-9, "Kкр по узлам");
}

/// Корень ушёл через бесконечность: на оси отметки нет, а событие названо вместе с
/// тем, что дальше с системой. Kкр, если он есть, назван тоже. R-4.3c-17, R-4.3c-22.
#[test]
fn a_root_through_infinity_is_its_own_event() {
    let locus = |text: &str, grid: StepGrid| {
        let mut own = formula(text);
        own.letters.a = Some("1".into());
        ask(own, Study::RootLocus { a: grid }).unwrap()
    };
    let text = |p: &Problem, k: &str| match &p.args[k] {
        ArgValue::Text(t) => t.clone(),
        ArgValue::Number(n) => n.to_string(),
    };
    let r = locus("2/((A*p+1)*(0.73*p+1)*(0.37*p+1))", step("-1", "1", "0.25"));
    assert!(marks(&r.meta.diagrams[0], MarkKind::Critical).is_empty());
    let event = named(&r, ReasonCode::RootEscapes);
    let said = ["name", "value", "next", "right"].map(|k| text(event, k));
    assert_eq!(said, ["A", "0", "stable", "0"]);
    // «Корни не пересекают ось» было бы полуправдой: причина — та же, с числом
    let reason = indicator(&r, I::CriticalA).reason.as_ref().unwrap();
    assert_eq!(reason, event);
    assert!(!reasons(&r.meta.notes).contains(&ReasonCode::CriticalUnresolvedAt));
    // Пересечение после ухода корня — Kкр: пример ревью, √5 и √2
    let r = locus("1/((A^2-4)*p^3+p^2+2*p+1)", step("0", "4", "0.5"));
    near(value(&r, I::CriticalA), 5.0_f64.sqrt(), 1e-12, "Kкр");
    near(value(&r, I::CriticalFrequency), 2.0_f64.sqrt(), 1e-12, "ω");
    assert_eq!(text(named(&r, ReasonCode::RootEscapes), "value"), "2");
    // Два события сразу не развести: старший и свободный коэффициенты — нули при
    // A = 1,5 и A = 3,5. Участки разделены решённым шагом и в один не сливаются
    let w = "1/((A-1.5)*(A-3.5)*p^2+3*p+(A-1.5)*(A-3.5)-1)";
    let r = locus(w, step("0", "5", "1"));
    assert_eq!(absent(&r, I::CriticalA), ReasonCode::CriticalUnresolved);
    let places = r.meta.notes.iter().filter(|n| n.reason == Some(ReasonCode::CriticalUnresolvedAt));
    let ends: Vec<_> = places.map(|n| ["from", "to"].map(|k| text(n, k))).collect();
    assert_eq!(ends, [["1", "2"], ["3", "4"]]);
}

/// Редкий шаг по запаздыванию теряет пересечения молча: об этом сказано, и шаг
/// подсказан. На сетках учебных сценариев слов нет. R-4.3c-23.
#[test]
fn coarse_delay_step_is_said() {
    let locus = |own: SystemInput, grid: StepGrid| ask(own, Study::RootLocus { a: grid }).unwrap();
    let has =
        |r: &Envelope<StudyResult>| reasons(&r.meta.notes).contains(&ReasonCode::StepTooCoarse);
    // Резонанс ω₀ = 20: на шаг 1 с приходится 21 рад
    let own = |text: &str| {
        let mut own = formula(text);
        own.letters.a = Some("1".into());
        own
    };
    let w = "112*exp(-A*p)/(p^2+4*p+400)";
    let r = locus(own(w), step("0", "30", "1"));
    let note = named(&r, ReasonCode::StepTooCoarse).clone();
    let ArgValue::Text(advice) = &note.args["step"] else { panic!() };
    let advice: f64 = advice.parse().unwrap();
    assert!((0.1..0.16).contains(&advice), "{note:?}");
    // У самого числа — та же оговорка: первым названо не обязательно первое
    assert_eq!(indicator(&r, I::CriticalA).reason.as_ref(), Some(&note));
    // С советом — уже без слов
    let r = locus(own(w), step("0", "3", &advice.to_string()));
    assert!(!has(&r) && indicator(&r, I::CriticalA).reason.is_none());
    // τ = A²: считается наибольший шаг запаздывания, а не средний
    let bent = "112*exp(-A*A*p)/(p^2+4*p+400)";
    let r = locus(own(bent), step("0", "1", "0.1"));
    let ArgValue::Text(turn) = &named(&r, ReasonCode::StepTooCoarse).args["turn"] else { panic!() };
    // Последний шаг: 1 − 0,81 = 0,19 с
    assert!((3.4..4.4).contains(&turn.parse::<f64>().unwrap()), "{turn}");
    for (grid, what) in [
        (step("0", "10", "1"), "сетка по умолчанию"),
        (step("0", "1", "0.1"), "0…1"),
        (step("0", "0.702", "0.0117"), "образец"),
        (step("0", "20", "1"), "0…20"),
    ] {
        assert!(!has(&locus(uc04("0"), grid)), "{what}");
    }
    // A в усилении: возвратов по фазе нет, и признак ни к чему
    assert!(!has(&locus(own("A*exp(-9*p)/(p^2+4*p+400)"), step("0", "900", "100"))));
}

/// М-K-022, М-K-023.
#[test]
fn gain_locus_names_the_critical_gain() {
    let study = |open| Study::RootLocusK { open };
    let r = ask(formula("1/(p*(p+1)*(p+2))"), study(OpenAt::H)).unwrap();
    near(value(&r, I::CriticalGain), 6.0, 1e-13, "Kкр");
    near(value(&r, I::CriticalFrequency), 2.0_f64.sqrt(), 1e-13, "ω");
    named(&r, ReasonCode::SystemStable);
    assert_eq!(marks(&r.meta.diagrams[0], MarkKind::Critical)[0].subject, []);
    // Точка x с местной связью — другой разомкнутый канал и другой Kкр
    let w: &[&str] = &["1", "0", "1", "0.5"];
    let g = (Position::G, 5, &["2", "0", "1", "0"][..]);
    let own = system(&[(Position::W, 5, w), (Position::R, 5, &["1", "0", "1", "0"]), g], "", "");
    let own = |open| {
        let r = ask(own.clone(), study(open)).unwrap();
        marks(&r.meta.diagrams[0], MarkKind::Pole).iter().map(|m| (m.x, m.y)).collect::<Vec<_>>()
    };
    // Полюсы разомкнутой: в точке h в неё входит местная связь, в x — нет
    let (h, x) = (own(OpenAt::H), own(OpenAt::X));
    assert!(h.iter().any(|z| z.1 != 0.0), "{h:?}");
    assert!(x.iter().all(|z| z.1 == 0.0), "{x:?}");
}

/// Прерваны и корни, и поиск событий: неполный ответ говорит об этом.
#[test]
fn interrupted_search_is_not_an_answer() {
    let study = Study::RootLocus { a: step("0", "12", "0.01") };
    let mut searching = 0;
    for polls in (0..40_000).step_by(997) {
        let stopped =
            run(&request(uc03("1"), study.clone()), &mut Log::default(), &After(polls.into()));
        match stopped {
            Outcome::Cancelled(Some(r)) => {
                assert!(!r.meta.complete);
                assert_eq!(absent(&r, I::CriticalA), ReasonCode::Interrupted);
                let a = &r.columns[r.meta.diagrams[0].curves[0].param.unwrap().col as usize];
                searching += usize::from(a.len() == 1201);
            }
            Outcome::Cancelled(None) => {}
            Outcome::Done(r) => {
                assert_eq!(indicator(&r, I::CriticalA).reason, None);
                break;
            }
            Outcome::Failed(p, _) => panic!("{p:?}"),
        }
    }
    assert!(searching > 0, "отмена во время поиска событий не встретилась");
}

// ------------------------------------------------ исходные области (R-7, R-13)

#[test]
fn phase_field_shows_the_margin() {
    let home = |study| ask(uc04("0.7020"), study).unwrap().meta.diagrams[0].home.clone();
    let phase = home(BODE).y[1];
    assert_eq!((phase.from, phase.to), (-450.0, 0.0));
    let nichols = home(Study::Nichols { open: OpenAt::H });
    assert_eq!((nichols.x.from, nichols.x.to), (-450.0, 0.0));
    // Уровень — по видимой части: край фазы −450° лежит около −30 дБ, а не −170
    assert!(nichols.y[0].from > -60.0 && nichols.y[0].to >= 5.0, "{nichols:?}");
    let closed = home(Study::ClosedBode {}).y[1];
    assert_eq!(closed.to - closed.from, 450.0);
    let r = ask(uc04("0.7020"), BODE).unwrap();
    named(&r, ReasonCode::PhaseClipped);
    // Вся фаза помещается — поле прежнее и говорить не о чем
    let r = ask(uc04("0"), BODE).unwrap();
    assert!(!reasons(&r.meta.notes).contains(&ReasonCode::PhaseClipped));
    let phase = r.meta.diagrams[0].home.y[1];
    assert!(phase.from > -300.0, "{phase:?}");
    // Критическая частота видна, где бы она ни лежала: фаза начинается с −450°,
    // проходит −540° и поднимается до нуля
    let own = formula("0.001*(0.01*p+1)^8/(p^5*(p+1)^3*(0.00001*p+1))");
    let r = ask(own, Study::Nichols { open: OpenAt::H }).unwrap();
    named(&r, ReasonCode::PhaseClipped);
    let d = &r.meta.diagrams[0];
    let mark = marks(d, MarkKind::PhaseCrossover)[0];
    assert!((d.home.x.from..=d.home.x.to).contains(&mark.x), "{:?} {}", d.home, mark.x);
    // На ЛАЧХ уровень ω180 — по опоре ЛФЧХ, а не панели: у трёх интеграторов опоры
    // расходятся на оборот
    let own = formula("0.1*(3*p+1)^2*exp(-0.3*p)/(p^3*(0.01*p+1))");
    let r = ask(own, BODE).unwrap();
    named(&r, ReasonCode::PhaseClipped);
    let d = &r.meta.diagrams[0];
    let all = marks(d, MarkKind::PhaseCrossover);
    let mark = all.iter().find(|m| m.axis == 1).unwrap();
    let phase = d.home.y[1];
    assert!((phase.from..=phase.to).contains(&mark.y), "{phase:?} {}", mark.y);
}

#[test]
fn event_outside_the_window_is_said() {
    let r = ask(formula("5000/(p+1)"), BODE).unwrap();
    let note = named(&r, ReasonCode::EventOutside);
    assert_eq!(note.args["name"], ArgValue::Text("cut".into()));
    assert_eq!(note.args["omega"], ArgValue::Text("5000".into()));
    assert!(marks(&r.meta.diagrams[0], MarkKind::GainCrossover).is_empty());
    let r = ask(uc01("1"), BODE).unwrap();
    assert!(!reasons(&r.meta.notes).contains(&ReasonCode::EventOutside));
}

/// FR-ANL-002: вывод об устойчивости — у карты корней.
#[test]
fn map_says_whether_the_system_is_stable() {
    let map = |a: &str| ask(uc03(a), Study::PoleZero { open: OpenAt::H }).unwrap();
    named(&map("1"), ReasonCode::SystemStable);
    let note = map("11");
    assert_eq!(named(&note, ReasonCode::SystemUnstable).args["count"], ArgValue::Number(2.0));
    let r = ask(formula("8/(p+1)^3"), Study::PoleZero { open: OpenAt::H }).unwrap();
    assert_eq!(named(&r, ReasonCode::SystemOnBorder).args["count"], ArgValue::Number(2.0));
}

// ----------------------------------------------------- S и T: точка x и Паде

/// S и T в обеих точках и обоих режимах — против прямого счёта по звеньям.
#[test]
fn sensitivity_at_both_points_and_modes() {
    use tay4_core::Complex;
    let (kw, tw, tau) = (3.0, 0.8, 0.4);
    let w: &[&str] = &["3", "0.4", "0.8", "0"];
    let g: &[&str] = &["0.5", "0", "0.3", "0"];
    let own =
        system(&[(Position::W, 5, w), (Position::R, 1, &["1.5"]), (Position::G, 5, g)], "", "");
    let one = Complex::new(1.0, 0.0);
    let jw = |w: f64, k: f64| Complex::new(1.0, k * w);
    let exact = |w: f64| {
        let turn = -w * tau;
        Complex::new(tay4_core::math::cos(turn), tay4_core::math::sin(turn))
    };
    // Паде 2: (1 − x/2 + x²/12)/(1 + x/2 + x²/12), x = jωτ
    let pade = |w: f64| {
        let x = w * tau;
        Complex::new(1.0 - x * x / 12.0, -x / 2.0) / Complex::new(1.0 - x * x / 12.0, x / 2.0)
    };
    for (open, x) in [(OpenAt::H, false), (OpenAt::X, true)] {
        for main in [true, false] {
            let study = Study::Sensitivity { open };
            let r =
                if main { ask(own.clone(), study).unwrap() } else { compat(own.clone(), study, 2) };
            let (omega, s, _) = line(&r, "sensitivity");
            let (_, t, _) = line(&r, "complementary");
            for k in (0..omega.len().min(t.len())).step_by(97) {
                let o = omega[k];
                let delay = if main { exact(o) } else { pade(o) };
                let direct = Complex::new(1.5 * kw, 0.0) * delay / jw(o, tw);
                let inner = Complex::new(1.5 * 0.5, 0.0) / jw(o, 0.3);
                let loop_w = if x { direct + inner } else { direct / (one + inner) };
                let level = |z: Complex| 20.0 * log10(z.abs());
                near(
                    s[k],
                    level(one / (one + loop_w)),
                    1e-9,
                    &format!("S {open:?} {main} ω = {o}"),
                );
                let at = line(&r, "complementary").0.iter().position(|w| *w == o);
                let Some(at) = at else { continue };
                near(
                    t[at],
                    level(loop_w / (one + loop_w)),
                    1e-9,
                    &format!("T {open:?} {main} ω = {o}"),
                );
            }
            assert_eq!(reasons(&r.meta.notes).contains(&ReasonCode::PadeUsed), !main);
            near(
                value(&r, I::SensitivityLevel),
                20.0 * log10(value(&r, I::SensitivityPeak)),
                1e-12,
                "Ms, дБ",
            );
            // С точным запаздыванием глобальность не доказана — и это сказано
            let limited = reasons(&r.meta.notes).contains(&ReasonCode::PeakSearchLimited);
            assert_eq!(limited, main);
        }
    }
}

/// Поиск неполный: ни M, ни «резонанса нет» сказать нельзя.
#[test]
fn incomplete_peak_is_not_an_answer() {
    // Усиление на резонансе 10⁻³¹·10³⁰ = 0,1, а в нуле — 10⁻³¹
    let r = ask(formula("1e-31/(p^2+0.1*p+1)^30"), MAGNITUDE).unwrap();
    for id in [I::ResonancePeak, I::ResonanceFrequency] {
        assert_eq!(absent(&r, id), ReasonCode::SearchIncomplete, "{id:?}");
    }
    let top = indicator(&r, I::PeakModulus);
    assert!(top.value.is_some());
    assert_eq!(top.reason.as_ref().unwrap().reason, Some(ReasonCode::SearchIncomplete));
}

/// Модуль на ω180 недостоверен: запас — число с пометкой, а не просто число.
#[test]
fn doubtful_gain_margin_is_marked() {
    let r = ask(formula("1/(p^2+0.02*p+1)^16"), BODE).unwrap();
    let margin = indicator(&r, I::GainMargin);
    assert!(margin.value.is_some());
    assert_eq!(margin.reason.as_ref().unwrap().reason, Some(ReasonCode::ModulusDoubtful));
}

/// Оценка запасов — только если дальше предела поиска |S| заведомо меньше.
#[test]
fn margin_bound_needs_the_tail() {
    // Ms = 1,0004: хвост ограничен числом 1,006, и глобальность не доказана
    let r = ask(formula("0.005/(p+1)^3"), Study::Sensitivity { open: OpenAt::H }).unwrap();
    let ms = value(&r, I::SensitivityPeak);
    assert!(ms > 1.0 && ms < 1.002, "{ms}");
    assert_eq!(absent(&r, I::GainMarginBound), ReasonCode::PeakNotProven);
    named(&r, ReasonCode::PeakSearchLimited);
}

/// Поле АЧХ расширяется до резонанса; дробь Паде на годографе названа.
#[test]
fn magnitude_field_and_the_locus_note() {
    let r = ask(formula("0.1/(0.0025*p^2+0.01*p+1)"), MAGNITUDE).unwrap();
    let omega = value(&r, I::ResonanceFrequency);
    let home = &r.meta.diagrams[0].home;
    assert!(omega > 19.0 && home.x.to >= omega && home.x.to < 50.0, "{omega} {home:?}");
    let locus = Study::RootLocus { a: step("0", "0.5", "0.1") };
    let r = ask(uc04("0"), locus).unwrap();
    assert_eq!(named(&r, ReasonCode::PadeUsed).args["order"], ArgValue::Number(4.0));
}

/// Очередь годографа — по порядку и числу узлов: дешёвый не ждёт поиска
/// минимума, тяжёлый не держит остальных. R-4.3c-11.
#[test]
fn cheap_locus_stays_in_the_fast_lane() {
    use tay4_api::quick::lane;
    let of = |order: usize, nodes: &str| {
        let mut own = formula(&format!("A/((p+1)*(p+2)^{})", order - 1));
        own.letters.a = Some("1".into());
        lane(&request(own, Study::RootLocus { a: step("0", nodes, "1") }).meta)
    };
    let fast = [(4, "10000"), (6, "10000"), (10, "5000"), (20, "1000"), (30, "400"), (60, "10")];
    for (order, nodes) in fast {
        assert_eq!(of(order, nodes), Lane::Fast, "{order}, {nodes}");
    }
    for (order, nodes) in [(7, "10000"), (10, "7000"), (20, "3000"), (30, "900"), (60, "100")] {
        assert_eq!(of(order, nodes), Lane::Long, "{order}, {nodes}");
    }
    // Порядок растёт вдоль A: у τ = 0 он 3, дальше — 7
    let grid = |h| Study::RootLocus { a: step("0", "10", h) };
    assert_eq!(lane(&request(uc04("0"), grid("0.01")).meta), Lane::Fast);
    // Поиск пересечений собирает многочлен на каждом шаге (R-bug010-4)
    assert_eq!(lane(&request(uc04("0"), grid("0.001")).meta), Lane::Long);
    // Цена — по наибольшему порядку: в нуле он 20, дальше — 32
    let mut grows = formula("1/((p+1)^20*(A*p+1)^12)");
    grows.letters.a = Some("1".into());
    let long = lane(&request(grows, Study::RootLocus { a: step("0", "2", "0.001") }).meta);
    assert_eq!(long, Lane::Long);
    // Система не собирается: отказ придёт сразу, ждать его незачем
    assert_eq!(lane(&request(system(&[], "", ""), grid("0.001")).meta), Lane::Fast);
}
