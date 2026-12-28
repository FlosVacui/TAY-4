//! Поиск минимума. Числа — `docs/math/g_minimum.md` и формулы.

use tay4_api::diagram::{CurveRole, DiagramKind};
use tay4_api::reply::{IndicatorId as I, IndicatorSource, TableKind};
use tay4_core::math::exp;

use super::*;

type Reply = Envelope<StudyResult>;

fn search(a: StepGrid, b: Option<StepGrid>, settling: &str) -> Study {
    Study::Minimum { a, b, settling: settling.into(), show: None }
}

fn showing(study: Study, number: u32) -> Study {
    let Study::Minimum { a, b, settling, .. } = study else { panic!() };
    Study::Minimum { a, b, settling, show: Some(number) }
}

/// W = A/(p + 1), R = H = 1, f = 1: e(t) = (1 + A·e^(−(1 + A)t))/(1 + A).
fn lag(changed: &[(Position, u32, &[&str])]) -> SystemInput {
    let mut all: Vec<(Position, u32, &[&str])> =
        vec![(Position::W, 3, &["A", "1"]), (Position::R, 1, &["1"])];
    all.retain(|c| changed.iter().all(|own| own.0 != c.0));
    all.extend(changed);
    system(&all, "", "")
}

fn first_integral(a: f64, to: f64) -> f64 {
    let s = 1.0 + a;
    to / s + a / (s * s) * (1.0 - exp(-s * to))
}

fn cell(r: &Reply, row: usize, column: usize) -> f64 {
    match &r.meta.tables[0].rows[row].cells[column] {
        Cell::Value { value, .. } => value.n,
        other => panic!("{other:?}"),
    }
}

fn note(r: &Reply, reason: ReasonCode) -> &Problem {
    let found = r.meta.notes.iter().find(|n| n.reason == Some(reason));
    found.unwrap_or_else(|| panic!("нет {reason:?}: {:?}", reasons(&r.meta.notes)))
}

fn number(p: &Problem, name: &str) -> f64 {
    match &p.args[name] {
        ArgValue::Number(n) => *n,
        ArgValue::Text(t) => t.parse().unwrap(),
    }
}

fn node_of(p: &Problem) -> Vec<(Letter, &str)> {
    let node = p.at.as_ref().unwrap().node.as_ref().unwrap();
    node.iter().map(|s| (s.letter, s.text.as_str())).collect()
}

fn near(got: f64, want: f64, limit: f64) {
    assert!((got - want).abs() <= limit, "{got}, а нужно {want}");
}

/// Режим 1.1 с шагом меню.
fn compat(system: SystemInput, study: Study) -> Outcome {
    let mut r = request(system, study);
    r.meta.calc.mode = CalcMode::Compat11;
    run(&r, &mut Log::default(), &())
}

#[test]
fn best_variants_table_and_common_interval() {
    let r = ask(lag(&[]), search(step("0", "4", "1"), None, "")).unwrap();
    // Самый медленный — A = 0: корень −1, tрег = 3; он задал отрезок всем
    let horizon = note(&r, ReasonCode::CommonHorizon);
    let to = number(horizon, "to");
    assert!(to >= 3.0);
    assert_eq!(node_of(horizon), [(Letter::A, "0")]);
    let t = &r.meta.tables[0];
    assert_eq!(t.kind, TableKind::Minimum);
    let quantities: Vec<_> = t.columns.iter().map(|c| c.quantity).collect();
    use Quantity as Q;
    let want = [Q::Criterion, Q::Variant, Q::LetterA, Q::Integral1, Q::Integral2, Q::SettlingTime];
    assert_eq!(quantities, want);
    // Три критерия, по всем лучший — A = 4: корень −5, tрег = 0,6
    assert_eq!(t.rows.len(), 3);
    for (k, row) in t.rows.iter().enumerate() {
        let own = [0, 1, 2].map(|i| cell(&r, k, i));
        // Критерий, номер варианта — как в замечаниях и в поле «Вариант №» — и буква
        assert_eq!(own, [k as f64 + 1.0, 4.0, 4.0]);
        near(cell(&r, k, 3), first_integral(4.0, to), 1e-8);
        near(cell(&r, k, 5), 0.6, 1e-15);
        // «Принять» берёт букву отсюда; лучшая клетка — в столбце своего критерия
        assert_eq!((row.subject[0].letter, row.subject[0].text.as_str()), (Letter::A, "4"));
        let marked = row.cells.iter().map(|c| matches!(c, Cell::Value { code: Some(_), .. }));
        assert_eq!(marked.collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5].map(|i| i == k + 3));
    }
    // Кривая одна на все критерии; остальные варианты — фоном, с буквами
    let d = &r.meta.diagrams[0];
    assert_eq!((d.kind, d.home.x.from, d.home.x.to), (DiagramKind::MinimumError, 0.0, to));
    let ids: Vec<_> = d.curves.iter().map(|c| (c.id.as_str(), c.role)).collect();
    use CurveRole::{Branch, Main};
    let fond = ["variant-0", "variant-1", "variant-2", "variant-3"].map(|id| (id, Branch));
    assert_eq!(ids[0], ("best-123", Main));
    assert_eq!(ids[1..], fond);
    assert_eq!(d.curves[2].subject[0].text, "1");
    let best = &d.curves[0];
    let (x, e) = (&r.columns[best.x as usize], &r.columns[best.y as usize]);
    assert_eq!(x.len(), 2001);
    for (t, e) in x.iter().zip(e) {
        near(*e, 0.2 + 0.8 * exp(-5.0 * t), 1e-8);
    }
    // Фон прорежен, но начинается и кончается там же
    let x = &r.columns[d.curves[1].x as usize];
    assert!(x.len() < 500 && x[0] == 0.0 && x[x.len() - 1] == to);
    // Панель — те же I₁ и I₂, край диапазона назван
    let group = &r.meta.indicators[0];
    assert_eq!((r.meta.indicators.len(), group.subject[0].text.as_str()), (1, "4"));
    assert_eq!(
        (group.items[0].id, group.items[0].source),
        (I::Integral1, Some(IndicatorSource::States))
    );
    assert_eq!(group.items[0].value.unwrap().n, cell(&r, 0, 3));
    let edges = r.meta.notes.iter().filter(|n| n.reason == Some(ReasonCode::BestAtEdge));
    // Все три — одной строкой
    assert_eq!(edges.count(), 1);
    assert_eq!(number(note(&r, ReasonCode::VariantsCounted), "count"), 5.0);
}

/// Заданное tрег: критериев два, отрезок свой, слов о нём нет.
#[test]
fn given_time_leaves_two_criteria() {
    let r = ask(lag(&[]), search(step("0", "4", "1"), None, "2")).unwrap();
    assert_eq!(r.meta.tables[0].rows.len(), 2);
    near(cell(&r, 0, 5), 2.0, 0.0);
    near(cell(&r, 0, 3), first_integral(4.0, 2.0), 1e-8);
    assert!(!reasons(&r.meta.notes).contains(&ReasonCode::CommonHorizon));
}

/// Значения A и B из схемы перебору не нужны: «Принять» итога не меняет.
#[test]
fn letters_of_the_scheme_do_not_matter() {
    let study = search(step("0", "4", "1"), Some(step("1", "2", "0.5")), "");
    let own = |a: &str, b: &str| {
        let w: &[&str] = &["A", "0", "1", "B"];
        let s = system(&[(Position::W, 5, w), (Position::R, 1, &["1"])], a, b);
        ask(s, study.clone()).unwrap()
    };
    let r = own("1", "7");
    assert_eq!(r, own("4", ""));
    assert_eq!(number(note(&r, ReasonCode::VariantsCounted), "total"), 15.0);
    // Номер обхода: внутренний цикл — по A
    let curves = &r.meta.diagrams[0].curves;
    let sixth = curves.iter().find(|c| c.id == "variant-6").unwrap();
    let texts: Vec<_> = sixth.subject.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(texts, ["1", "1.5"]);
}

/// Номер из таблицы — тот, что ждёт поле «Вариант №»: кривая та же. R-4.3d-7.
#[test]
fn the_number_in_the_table_opens_the_same_variant() {
    let w: &[&str] = &["A", "0", "1", "B"];
    let own = || system(&[(Position::W, 5, w), (Position::R, 1, &["1"])], "1", "1");
    let study = || search(step("0", "4", "1"), Some(step("1", "2", "0.5")), "");
    let r = ask(own(), study()).unwrap();
    for (row, best) in r.meta.tables[0].rows.iter().enumerate() {
        let asked = ask(own(), showing(study(), cell(&r, row, 1) as u32)).unwrap();
        let place = &note(&asked, ReasonCode::VariantShown).at.as_ref().unwrap().node;
        assert_eq!(place.as_ref().unwrap(), &best.subject, "{row}");
    }
}

/// Отрезок не длиннее 50 с: самому медленному варианту его мало, и «отрезок задал самый
/// медленный» — уже неправда. R-4.3d-8. Он же не неустойчив, а медленный: R-4.3d-4.
#[test]
fn the_longest_interval_is_named() {
    let own = || lag(&[(Position::W, 21, &["1/(p+A)"]), (Position::H, 1, &["0"])]);
    let r = ask(own(), search(step("0.02", "0.1", "0.02"), None, "")).unwrap();
    let limit = note(&r, ReasonCode::LongestHorizon);
    assert_eq!((number(limit, "to"), node_of(limit)), (50.0, vec![(Letter::A, "0.04")]));
    assert!(!reasons(&r.meta.notes).contains(&ReasonCode::CommonHorizon));
    assert_eq!(number(note(&r, ReasonCode::VariantsSkipped), "unstable"), 1.0);
    let r = ask(own(), showing(search(step("0.02", "0.1", "0.02"), None, ""), 0)).unwrap();
    note(&r, ReasonCode::VariantUnstable);
    // Хватает — слова прежние
    let r = ask(own(), search(step("0.1", "0.5", "0.1"), None, "")).unwrap();
    assert!(!reasons(&r.meta.notes).contains(&ReasonCode::LongestHorizon));
    note(&r, ReasonCode::CommonHorizon);
}

/// «Лучшие по всем критериям — на краю» — только если на краю все три. R-4.3d-13.
#[test]
fn two_of_three_at_the_edge_are_named_apart() {
    let own = system(
        &[
            (Position::W, 5, &["A", "0", "0.73", "0.37"]),
            (Position::R, 10, &["1.17"]),
            (Position::F, 1, &["1"]),
        ],
        "1",
        "",
    );
    let r = ask(own, search(step("5.5", "7", "0.5"), None, "")).unwrap();
    // По I₁ лучший — 6, внутри
    assert_eq!(cell(&r, 0, 2), 6.0);
    let edges = r.meta.notes.iter().filter(|n| n.reason == Some(ReasonCode::BestAtEdge));
    let said: Vec<_> = edges.map(|n| n.args["criterion"].clone()).collect();
    assert_eq!(said, ["second", "settling"].map(|c| ArgValue::Text(c.into())));
}

/// Другой порядок Паде — другой итог, а не прежний из кэша. R-4.3d-13.
#[test]
fn the_pade_order_is_a_part_of_the_question() {
    let own = |w: &'static [&'static str]| {
        let all = [(Position::W, 5, w), (Position::R, 1, &["1"]), (Position::F, 1, &["1"])];
        system(&all, "1", "")
    };
    let by = |pade| {
        let study = search(step("0.2", "0.6", "0.1"), None, "");
        let mut r = request(own(&["A", "2", "1", "0.3"]), study);
        // tрег — по корням, а они у дроби Паде свои
        r.meta.calc.pade = pade;
        match run(&r, &mut Log::default(), &()) {
            Outcome::Done(r) => r.meta.tables[0].clone(),
            other => panic!("{other:?}"),
        }
    };
    let (rough, fine) = (by(2), by(4));
    assert_ne!(rough, fine);
    assert_eq!((by(2), by(4)), (rough, fine));
}

/// Причины пропуска, «только среди посчитанных», совет — М-G-011: квантователь в
/// быстрой петле, скользящий режим.
#[test]
fn skipped_variants_are_explained() {
    let own = || {
        let w: &[&str] = &["A", "0.5"];
        lag(&[(Position::W, 3, w), (Position::N, 10, &["0.25"])])
    };
    let study = || search(step("0.5", "5", "0.5"), None, "8");
    let r = ask(own(), study()).unwrap();
    assert_eq!(number(note(&r, ReasonCode::VariantsCounted), "count"), 5.0);
    let skipped = note(&r, ReasonCode::VariantsSkipped);
    let counts = ["count", "unstable", "degenerate", "uncounted"].map(|n| number(skipped, n));
    assert_eq!(counts, [5.0, 0.0, 0.0, 5.0]);
    assert_eq!(number(note(&r, ReasonCode::SkipSliding), "count"), 5.0);
    note(&r, ReasonCode::OnlyAmongCounted);
    note(&r, ReasonCode::SearchTryCompat);
    assert_eq!(cell(&r, 0, 2), 3.5);
    let Outcome::Done(r) = compat(own(), study()) else { panic!() };
    assert_eq!(number(note(&r, ReasonCode::VariantsCounted), "count"), 10.0);
    assert_eq!(cell(&r, 0, 2), 5.0);
    assert_eq!(r.meta.indicators[0].items[0].source, Some(IndicatorSource::Archive));
}

/// Режим 1.1 без tрег: у каждого варианта свой отрезок (Q-033), и это сказано.
#[test]
fn own_intervals_are_warned_about() {
    let study = search(step("0", "4", "1"), None, "");
    let Outcome::Done(r) = compat(lag(&[]), study) else { panic!() };
    let warning = note(&r, ReasonCode::OwnHorizons);
    assert_eq!(warning.severity, tay4_api::problem::Severity::Warning);
    assert!(!reasons(&r.meta.notes).contains(&ReasonCode::CommonHorizon));
}

/// Неустойчивые и вырожденные в пропусках названы отдельно.
#[test]
fn unstable_and_degenerate_nodes_are_counted_apart() {
    // М-G-009: D = (1 + A)(p + 1)(p + 2), при A = −1 петля вырождена
    let g: &[&str] = &["A*(p+2)/(p+1)"];
    let own = lag(&[(Position::W, 21, &["1/(p+1)"]), (Position::G, 21, g)]);
    let r = ask(own, search(step("-2", "0", "1"), None, "")).unwrap();
    let skipped = note(&r, ReasonCode::VariantsSkipped);
    assert_eq!((number(skipped, "degenerate"), number(skipped, "uncounted")), (1.0, 0.0));
    assert!(!reasons(&r.meta.notes).contains(&ReasonCode::OnlyAmongCounted));
    // A = −3 и −2: корни 2 и 1
    let r = ask(lag(&[]), search(step("-3", "0", "1"), None, "")).unwrap();
    assert_eq!(number(note(&r, ReasonCode::VariantsSkipped), "unstable"), 3.0);
}

#[test]
fn refusals_say_what_to_do() {
    let grid = || step("0", "4", "1");
    let refused = |own, study| match run(&request(own, study), &mut Log::default(), &()) {
        Outcome::Failed(p, part) => (p.msg.unwrap(), p.reason, part),
        other => panic!("{other:?}"),
    };
    let plain = lag(&[(Position::W, 3, &["1", "1"])]);
    assert_eq!(refused(plain, search(grid(), None, "")).0, MsgCode::M006);
    let relay: &[&str] = &["2.1", "1.8", "1.8", "0"];
    let (msg, reason, _) = refused(lag(&[(Position::N, 2, relay)]), search(grid(), None, ""));
    assert_eq!((msg, reason), (MsgCode::M015, Some(ReasonCode::SettlingRequired)));
    // Все неустойчивы: таблицы нет, но почему — сказано
    let (msg, _, part) = refused(lag(&[]), search(step("-5", "-3", "1"), None, ""));
    let part = part.unwrap();
    assert_eq!((msg, part.meta.tables.len()), (MsgCode::M015, 0));
    assert_eq!(number(note(&part, ReasonCode::VariantsSkipped), "unstable"), 3.0);
    // Все узлы вырождены — MSG-011 с причиной
    let same = lag(&[(Position::W, 3, &["1", "1"]), (Position::G, 1, &["A"])]);
    let (msg, reason, _) = refused(same, search(step("-1", "-1", "1"), None, "3"));
    assert_eq!((msg, reason), (MsgCode::M011, Some(ReasonCode::LoopDegenerateLinks)));
    // Шаг не из меню 1.1 — отказ, а не молчаливая замена
    let mut r = request(lag(&[]), search(grid(), None, ""));
    r.meta.calc.step = "0.02".into();
    let Outcome::Failed(p, None) = run(&r, &mut Log::default(), &()) else { panic!() };
    assert_eq!(p.reason, Some(ReasonCode::SearchStep));
    r.meta.calc.step = "0.010".into();
    assert!(matches!(run(&r, &mut Log::default(), &()), Outcome::Done(_)));
}

/// Ошибка сборки прерывает перебор: посчитанное до неё остаётся, узел назван.
#[test]
fn a_build_error_stops_the_search() {
    // Запаздывание A: отрицательного не бывает
    let own = lag(&[(Position::W, 5, &["0.5", "A", "1", "0"])]);
    let study = search(step("2", "-1", "-1"), None, "4");
    let end = run(&request(own, study), &mut Log::default(), &());
    let Outcome::Failed(p, Some(part)) = end else { panic!("{end:?}") };
    assert_eq!(p.msg, Some(MsgCode::M007));
    assert_eq!(node_of(&p), [(Letter::A, "-1")]);
    let stopped = note(&part, ReasonCode::SearchStoppedAt);
    assert_eq!((number(stopped, "a"), number(stopped, "b")), (2.0, 0.0));
    assert!(!part.meta.complete && !part.meta.tables[0].rows.is_empty());
}

/// Кривая любого варианта — те же биты, что у лучшего с тем же номером.
#[test]
fn any_variant_can_be_shown() {
    let study = search(step("0", "4", "1"), None, "");
    let r = ask(lag(&[]), showing(study.clone(), 1)).unwrap();
    let asked = r.meta.diagrams[0].curves.iter().find(|c| c.id == "asked").unwrap();
    assert_eq!((asked.role, asked.subject[0].text.as_str()), (CurveRole::Second, "1"));
    let (x, e) = (&r.columns[asked.x as usize], &r.columns[asked.y as usize]);
    assert_eq!(x.len(), 2001);
    for (t, e) in x.iter().zip(e) {
        near(*e, 0.5 + 0.5 * exp(-2.0 * t), 1e-8);
    }
    let shown = note(&r, ReasonCode::VariantShown);
    assert_eq!((number(shown, "number"), node_of(shown)), (1.0, vec![(Letter::A, "1")]));
    // Итог от просьбы не меняется
    let plain = ask(lag(&[]), study.clone()).unwrap();
    assert_eq!(plain.meta.tables, r.meta.tables);
    // Просят лучшего — второй кривой нет
    let r = ask(lag(&[]), showing(study.clone(), 4)).unwrap();
    assert!(r.meta.diagrams[0].curves.iter().all(|c| c.id != "asked"));
    let r = ask(lag(&[]), showing(study, 5)).unwrap();
    assert_eq!(number(note(&r, ReasonCode::NoSuchVariant), "last"), 4.0);
    // Неустойчивый вариант: кривой нет, и сказано почему
    let r = ask(lag(&[]), showing(search(step("-3", "0", "1"), None, ""), 0)).unwrap();
    note(&r, ReasonCode::VariantUnstable);
}

/// Скачок f: у прореженной кривой обе его стороны на месте.
#[test]
fn thin_curves_keep_the_jumps() {
    let own = lag(&[(Position::F, 6, &["1", "1.2345"])]);
    let r = ask(own, search(step("0", "4", "1"), None, "3")).unwrap();
    for c in &r.meta.diagrams[0].curves {
        let [j] = c.jumps[..] else { panic!("{}: {:?}", c.id, c.jumps) };
        let (x, e) = (&r.columns[c.x as usize], &r.columns[c.y as usize]);
        let k = j.at as usize;
        assert_eq!((x[k], x[k + 1]), (1.2345, 1.2345), "{}", c.id);
        near(e[k + 1] - e[k], 1.0, 1e-9);
    }
}

/// Больше пятисот вариантов: кривые — у каждого k-го, и это сказано.
#[test]
fn a_large_grid_shows_some_curves() {
    let mut r = request(lag(&[]), search(step("0", "7", "0.01"), None, "1"));
    r.meta.calc.step = "0.1".into();
    let Outcome::Done(r) = run(&r, &mut Log::default(), &()) else { panic!() };
    let shown = note(&r, ReasonCode::CurvesShown);
    assert_eq!((number(shown, "count"), number(shown, "total")), (351.0, 701.0));
    let fond = r.meta.diagrams[0].curves.iter().filter(|c| c.role == CurveRole::Branch);
    assert!((349..=351).contains(&fond.count()));
}
