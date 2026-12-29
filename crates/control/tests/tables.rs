//! Ряды и таблицы без окна: контрольные числа М-C-040, М-I-014, М-E-011 и
//! правила рядов. Файлы целиком проверяет `crates/cli/tests`.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use tay4_control::tables::{
    Nodes, PointNote, RootsOf, Session, Setup, StepNote, StepPlan, TableError, layout,
};
use tay4_control::{
    BlockOrder, BuildError, Letter, LetterValues, Mode, NumberText, Opening, Position,
    ProcessError, Value, Variant,
};
use tay4_core::Error;
use tay4_core::freq::Range;
use tay4_core::pade::PadeOrder;
use tay4_core::poly::RBig;
use tay4_core::quality::{Band, Missing};

fn variant(links: &[(Position, u8, &[&str])]) -> Variant {
    let mut v = Variant::default();
    v.set_param(Position::R, 1, 0, Value::parse("1").unwrap()).unwrap();
    for (p, kind, params) in links {
        v.select(*p, *kind).unwrap();
        for (i, t) in params.iter().enumerate() {
            v.set_param(*p, *kind, i, Value::parse(t).unwrap()).unwrap();
        }
    }
    v
}

fn session(links: &[(Position, u8, &[&str])], setup: Setup) -> Session {
    Session::build(&variant(links), setup).unwrap()
}

fn with_formula(formula: &str) -> Session {
    let mut v = variant(&[]);
    v.set_formula(Position::W, formula).unwrap();
    v.select(Position::W, 21).unwrap();
    Session::build(&v, Setup::default()).unwrap()
}

/// Числовые значения букв не режутся до 16 знаков, вариант при этом прежний.
#[test]
fn letters_as_numbers() {
    let v = variant(&[(Position::W, 3, &["A", "1"])]);
    let letters = LetterValues { a: (1.0 / 3.0).try_into().unwrap(), ..LetterValues::default() };
    let s = Session::with_letters(&v, &letters, Setup::default()).unwrap();
    let nodes = Nodes::list(&[1e-9]).unwrap();
    assert_eq!(s.nyquist(&nodes, &()).unwrap()[0].at.unwrap().0, 1.0 / 3.0);
    // Процесс видит то же число: h(∞) = K/(1 + K) = 1/4
    let step = s.step(&StepPlan { to: Some(RBig::from(60)), intervals: 10 }, &()).unwrap();
    assert!((step.y[10] - 0.25).abs() < 1e-9, "{}", step.y[10]);
    assert_eq!(s.variant(), &v);
}

/// Длинные A и B доходят до пометки о точности и не затираются ею. М-I-014.
#[test]
fn long_letters_and_the_accuracy_mark() {
    let mut v = variant(&[]);
    v.select(Position::R, 6).unwrap();
    for (i, t) in ["A", "B"].into_iter().enumerate() {
        v.set_param(Position::R, 6, i, Value::parse(t).unwrap()).unwrap();
    }
    v.set_formula(Position::W, "1/((p+1)^9)").unwrap();
    v.select(Position::W, 21).unwrap();
    for (l, t) in [(Letter::A, "1.00000000000001"), (Letter::B, "2.00000000000002")] {
        v.letters.set(l, NumberText::parse(t).unwrap());
    }
    let s = Session::build(&v, Setup::default()).unwrap();
    let line = layout::roots(&s, RootsOf::Open, 6, &()).unwrap().swap_remove(1);
    let want = "        A = 1.00000000000001  B = 2.00000000000002 ? - точность корня снижена ";
    assert_eq!(line, want);
}

/// В заголовке — только те из A и B, что есть в звеньях. М-I-014.
#[test]
fn letters_in_the_header() {
    let header = |params: &[&str]| {
        let mut v = variant(&[(Position::W, 3, params)]);
        v.letters.set(Letter::A, NumberText::parse("2").unwrap());
        v.letters.set(Letter::B, NumberText::parse("0.5").unwrap());
        let s = Session::build(&v, Setup::default()).unwrap();
        layout::roots(&s, RootsOf::Open, 6, &()).unwrap().swap_remove(1)
    };
    assert_eq!(header(&["1", "1"]), "");
    assert_eq!(header(&["A", "1"]), "        A = 2");
    assert_eq!(header(&["1", "B"]), "          B = 0.5");
    assert_eq!(header(&["A", "B"]), "        A = 2  B = 0.5");
}

/// Мнимая часть больше 10⁻¹⁰ видна, даже если клетка — ноль. FR-ROO-010.
#[test]
fn small_imaginary_part() {
    let row = |formula: &str| {
        let s = with_formula(formula);
        layout::roots(&s, RootsOf::Open, 6, &()).unwrap()[7].clone()
    };
    // ±10⁻⁸·j и ±10⁻¹¹·j
    assert_eq!(&row("1/(p^2+1e-16)")[33..45], "           0");
    assert_eq!(&row("1/(p^2+1e-22)")[33..45], "            ");
}

const X: Setup = Setup { mode: Mode::Main, pade: PadeOrder::P4, opening: Opening::X };

/// Система 7 М-B-036: общий корень −1 не сокращается.
#[test]
fn m_c_040_both_halves() {
    let s = session(&[(Position::W, 3, &["5", "1"]), (Position::R, 6, &["1", "1"])], X);
    let filled = |of| -> Vec<String> {
        layout::roots(&s, of, 6, &()).unwrap().into_iter().filter(|l| !l.is_empty()).collect()
    };
    let closed = [
        "  Коэффициенты и корни передаточной функции",
        "                 Знаменатель ",
        "              замкнутой системы ",
        "        Коэфф.                 Корни ",
        "  0      1.000000      Re            Im ",
        "  1      6.000000     -1.000000               ",
        "  2      5.000000     -5.000000               ",
        "                  Числитель ",
        "              замкнутой системы ",
        "        Коэфф.                 Корни ",
        "  0      5.000000      Re            Im ",
        "  1      5.000000     -1.000000               ",
    ];
    assert_eq!(filled(RootsOf::Closed), closed);
    let open = filled(RootsOf::Open);
    assert_eq!(open[2], "             разомкнутой системы ");
    assert_eq!(
        open[5..7],
        [
            "  1      1.000000             0               ",
            "  2             0     -1.000000               ",
        ]
    );
    assert_eq!(
        open[10..],
        [
            "  0      5.000000      Re            Im ",
            "  1      5.000000     -1.000000               ",
        ]
    );
    // Макет 1.1: 50 строк буфера при порядке до 20
    assert_eq!(layout::roots(&s, RootsOf::Closed, 6, &()).unwrap().len(), 50);
}

/// (p + 1)³⁰: самая длинная клетка — 16 знаков, столбцы Re и Im с позиций 24 и
/// 38, заголовок Re сдвинут на 4.
#[test]
fn m_i_014_wide_column_moves_the_rest() {
    let s = with_formula("1/((p+1)^30)");
    let lines = layout::roots(&s, RootsOf::Open, 6, &()).unwrap();
    let row = |n: &str| lines.iter().find(|l| l.starts_with(n)).unwrap().clone();
    assert_eq!(&row(" 15")[5..21], "155117520.000000");
    assert_eq!(&row(" 15")[23..35], "   -1.000000");
    assert!(row(" 15").ends_with("? "), "кратный корень помечен");
    assert_eq!(row("  0").find("     Re"), Some(18 + 4));
    assert_eq!(row("  0").find("     Im"), Some(32 + 4));
    assert!(lines[1].ends_with("? - точность корня снижена ") && lines[1].find('?') == Some(49));
    assert!(lines.len() <= 130);
}

#[test]
fn m_e_011_frequency_table() {
    // UC-05 при K = 2,037
    let s = session(
        &[(Position::W, 5, &["A", "0", "0.73", "0.37"]), (Position::R, 10, &["1.17"])],
        Setup::default(),
    );
    // A не задана: числителя нет
    let none = layout::frequencies(&s, &());
    assert!(matches!(none, Err(TableError::Build(BuildError::ZeroNumerator(_)))), "{none:?}");
    let s = session(
        &[(Position::W, 5, &["2.037", "0", "0.73", "0.37"]), (Position::R, 10, &["1.17"])],
        Setup::default(),
    );
    let rule = "-".repeat(56);
    let want = [
        " Критическая  частота, частота среза",
        "",
        &rule,
        "критич. част.   20 ln|M|    частота среза       фаза ",
        &rule,
        "         2.68       -13.979          1.00      -106.093 ",
    ];
    assert_eq!(layout::frequencies(&s, &()).unwrap().unwrap(), want);
    // Модуль всюду меньше 1, фаза не доходит до −180°
    let s = session(&[(Position::W, 3, &["0.5", "1"])], Setup::default());
    assert_eq!(layout::frequencies(&s, &()), Ok(None));
}

#[test]
fn frequency_nodes() {
    let n = Nodes::new(0.01, 100.0, 5).unwrap();
    assert_eq!(n.omega(), [0.01, 0.1, 1.0, 10.0, 100.0]);
    // Границы — ровно заданные числа, а не 10^lg
    let n = Nodes::new(0.3, 7.7, 1000).unwrap();
    assert_eq!((n.omega()[0], n.omega()[999]), (0.3, 7.7));
    assert!(n.omega().windows(2).all(|w| w[0] < w[1]));
    for (from, to, count) in [
        (0.0, 1.0, 5),
        (-1.0, 1.0, 5),
        (1.0, 1.0, 5),
        (2.0, 1.0, 5),
        (1.0, 2.0, 1),
        (1.0, f64::INFINITY, 5),
        (f64::NAN, 1.0, 5),
    ] {
        assert_eq!(Nodes::new(from, to, count), Err(Error::OutOfDomain));
    }
    assert!(Nodes::list(&[2.0, 1.0]).is_ok());
    assert_eq!(Nodes::list(&[1.0, 0.0]), Err(Error::OutOfDomain));
}

/// Пустое значение — всегда с причиной.
#[test]
fn empty_points_have_a_note() {
    let s = with_formula("(p^2+4)/((p^2+1)*(p+1))");
    let nodes = Nodes::list(&[0.5, 1.0, 2.0, 3.0]).unwrap();
    let bode = s.bode(&nodes, &()).unwrap();
    let notes: Vec<_> = bode.iter().map(|r| r.note).collect();
    assert_eq!(notes, [None, Some(PointNote::Pole), Some(PointNote::ZeroModulus), None]);
    for r in &bode {
        assert_eq!(r.level.is_none() || r.phase.is_none(), r.note.is_some());
    }
    let nyquist = s.nyquist(&nodes, &()).unwrap();
    assert_eq!(nyquist[1].note, Some(PointNote::Pole));
    // Нуль модуля — это точка (0; 0), а не пропуск
    assert_eq!(nyquist[2].at, Some((0.0, 0.0)));
    // ωτ = 5·10¹⁵: оборот фазы на такой частоте уже не известен
    let far = with_formula("exp(-1000000000000000p)/(p+1)");
    let row = far.nyquist(&Nodes::list(&[0.3, 5.0]).unwrap(), &()).unwrap();
    assert_eq!([row[0].note, row[1].note], [None, Some(PointNote::PhaseUnreliable)]);
    assert!(row[1].at.is_some());
    let codes: std::collections::HashSet<_> = PointNote::ALL.iter().map(|n| n.code()).collect();
    assert_eq!(codes.len(), PointNote::ALL.len());
}

/// Ветвь фазы — как у панели запасов: −90° на интегратор, ещё −180° при
/// отрицательном коэффициенте. FR-CLI-007.
#[test]
fn phase_starts_at_the_panel_branch() {
    let nodes = Nodes::new(1e-6, 1.0, 2).unwrap();
    for (formula, start) in [
        ("1/(p+1)", 0.0),
        ("1/(p*(p+1))", -90.0),
        ("1/(p^3*(p+1))", -270.0),
        ("-1/(p+1)", -180.0),
        ("-1/(p*(p+1))", -270.0),
        ("p/((p+1)^2)", 90.0),
    ] {
        let phase = with_formula(formula).bode(&nodes, &()).unwrap()[0].phase.unwrap();
        assert!((phase - start).abs() < 1e-3, "{formula}: {phase}");
    }
}

#[test]
fn step_plan_and_notes() {
    let first = session(&[(Position::W, 3, &["1", "0.5"])], Setup::default());
    // Корень −4: 6/4 = 1,5 с (М-F-001); 2000 интервалов — 2001 узел
    let step = first.step(&StepPlan::default(), &()).unwrap();
    assert_eq!((step.to, step.t.len(), step.t[2000]), (1.5, 2001, 1.5));
    assert_eq!((step.y[0], step.stop, step.notes), (0.0, None, vec![]));
    let plan = StepPlan { to: Some(RBig::from(3)), intervals: 10 };
    let step = first.step(&plan, &()).unwrap();
    assert_eq!((step.t.len(), step.t[10], step.y.len(), step.rate.len()), (11, 3.0, 11, 11));
    let bad = StepPlan { to: Some(RBig::ZERO), intervals: 10 };
    assert_eq!(first.step(&bad, &()).unwrap_err(), TableError::Process(ProcessError::Interval));
    // Импульс короче шага 0,3 с режима 1.1
    let links: &[(Position, u8, &[&str])] =
        &[(Position::W, 3, &["1", "0.5"]), (Position::InF, 6, &["1", "0.01"])];
    let old = session(links, Setup { mode: Mode::Compat11, ..Setup::default() });
    let notes = old.step(&plan, &()).unwrap().notes;
    assert!(notes.iter().all(|n| matches!(n, StepNote::ShortPulses(p) if *p == [Position::InF])));
}

/// Замечание о чувствительности доходит до таблицы: схема BUG-004. М-F-016.
#[test]
fn sensitive_curve_is_in_the_notes() {
    let mut v = variant(&[
        (Position::W, 16, &["0.008", "2.67", "0", "0"]),
        (Position::R, 1, &["-1.71"]),
        (Position::H, 11, &["0.098", "0.28", "1.75", "0.45"]),
        (Position::G, 15, &["0.013", "1.92", "1.64", "0.082"]),
        (Position::N, 7, &["2.54", "-1.68", "0.33", "0", "-1.01"]),
        (Position::InF, 2, &["0.011", "1.75"]),
        (Position::InG, 3, &["2.23", "0", "-0.78", "0.078", "0.052", "0"]),
        (Position::InV, 10, &["-0.56", "2.78", "0"]),
        (Position::InZ, 8, &["-2.37", "0.37"]),
    ]);
    v.set_order(Some(BlockOrder::NR));
    let s = Session::build(&v, Setup::default()).unwrap();
    let to = |text: &str| StepPlan { to: Some(text.parse().unwrap()), intervals: 50 };
    let notes = s.step(&to("3/2"), &()).unwrap().notes;
    let [StepNote::Sensitive { from, error: Some(error) }] = notes[..] else { panic!("{notes:?}") };
    assert!((0.3..0.6).contains(&from) && error > 0.1, "{from} {error}");
    assert_eq!(s.step(&to("3/10"), &()).unwrap().notes, []);
}

/// Корни не разделены: длительность запасная, и об этом сказано. М-F-001.
#[test]
fn default_duration_is_reported() {
    let product: Vec<_> = (1..=20).map(|i| format!("(p+{i})")).collect();
    let formula = format!("1/({})", product.join("*"));
    let mut v = variant(&[(Position::H, 1, &["0"])]);
    v.set_formula(Position::W, &formula).unwrap();
    v.select(Position::W, 21).unwrap();
    let s = Session::build(&v, Setup { mode: Mode::Compat11, ..Setup::default() }).unwrap();
    let step = s.step(&StepPlan { to: None, intervals: 100 }, &()).unwrap();
    assert_eq!(
        (step.to, step.notes),
        (10.0, vec![StepNote::DefaultDuration, StepNote::StepUnchecked])
    );
    // Длина задана: запасная не нужна
    let step = s.step(&StepPlan { to: Some(RBig::ONE), intervals: 100 }, &()).unwrap();
    assert_eq!(step.notes, [StepNote::StepUnchecked]);
}

/// Наибольшая сетка FR-CLI-010 считается до конца: памяти под плотный вывод хватает.
/// В отладке — минуты, поэтому только в релизе.
#[test]
#[cfg_attr(debug_assertions, ignore = "долго без оптимизации")]
fn two_million_nodes() {
    let s = session(&[(Position::W, 3, &["1", "0.5"])], Setup::default());
    let plan = |intervals| StepPlan { to: Some(RBig::from(3)), intervals };
    let step = s.step(&plan(2_000_000), &()).unwrap();
    assert_eq!((step.stop, step.t.len(), step.t[2_000_000]), (None, 2_000_001, 3.0));
    // h(t) = (1 − e^(−4t))/2, e^(−6) = 0,002478752176666
    assert!((step.y[1_000_000] - 0.5 * (1.0 - 0.002_478_752_176_666)).abs() < 1e-9);
    let e = s.step(&plan(2_000_001), &()).unwrap_err();
    assert!(matches!(e, TableError::Process(ProcessError::Halted { .. })), "{e:?}");
}

/// Отказ раздела показателей остаётся в нём; недосчитанный процесс показателей
/// не даёт.
#[test]
fn quality_sections_are_independent() {
    let s = with_formula("1/(1-0.01p^2)");
    let plan = StepPlan { to: Some(RBig::from(100)), intervals: 100 };
    let band = Band::new(0.05);
    // H = 1: y'' = 200·y, к концу окна число больше предела f64
    let step = s.step(&plan, &()).unwrap();
    assert!(matches!(step.stop, Some(ProcessError::Halted { .. })));
    assert!(step.t.len() < 101 && step.y.iter().all(|y| y.is_finite()));
    let q = s.quality(Ok(&step), Range::PANEL, band, &()).unwrap();
    assert_eq!(q.step.unwrap().quality.y_inf, Err(Missing::Interrupted));
    assert!(q.roots.is_ok() && q.frequency.margins.is_ok());
    let refused = TableError::RootsNotSeparated;
    let q = s.quality(Err(refused.clone()), Range::PANEL, band, &()).unwrap();
    assert_eq!(q.step, Err(refused));
}

#[test]
fn every_table_can_be_cancelled() {
    let s = with_formula("exp(-0.3p)/(p+1)");
    let stop = std::sync::atomic::AtomicBool::new(true);
    let nodes = Nodes::new(0.01, 100.0, 100).unwrap();
    let step = s.step(&StepPlan::default(), &()).unwrap();
    let band = Band::new(0.05);
    let all = [
        s.bode(&nodes, &stop).err(),
        s.nyquist(&nodes, &stop).err(),
        s.magnitude(&nodes, &stop).err(),
        s.step(&StepPlan::default(), &stop).err(),
        s.roots(&stop).err(),
        s.quality(Ok(&step), Range::PANEL, band, &stop).err(),
        layout::roots(&s, RootsOf::Open, 6, &stop).err(),
        layout::frequencies(&s, &stop).err(),
    ];
    for (i, e) in all.into_iter().enumerate() {
        assert!(e.is_some_and(|e| e.is_cancelled()), "{i}");
    }
}
