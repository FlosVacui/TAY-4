//! Ряды и таблицы без окна: контрольные числа М-C-040, М-I-014, М-E-011 и
//! правила рядов. Файлы целиком проверяет `crates/cli/tests`.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use tay4_control::tables::{
    Nodes, PointNote, RootsOf, Session, Setup, StepNote, StepPlan, TableError, layout,
};
use tay4_control::{BuildError, Mode, Opening, Position, ProcessError, Value, Variant};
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
        "                 Знаменатель",
        "              замкнутой системы",
        "        Коэфф.                 Корни",
        "  0      1.000000      Re            Im",
        "  1      6.000000     -1.000000              ",
        "  2      5.000000     -5.000000              ",
        "                  Числитель",
        "              замкнутой системы",
        "        Коэфф.                 Корни",
        "  0      5.000000      Re            Im",
        "  1      5.000000     -1.000000              ",
    ];
    assert_eq!(filled(RootsOf::Closed), closed);
    let open = filled(RootsOf::Open);
    assert_eq!(open[2], "             разомкнутой системы");
    assert_eq!(
        open[5..7],
        [
            "  1      1.000000             0              ",
            "  2             0     -1.000000              ",
        ]
    );
    assert_eq!(
        open[10..],
        [
            "  0      5.000000      Re            Im",
            "  1      5.000000     -1.000000              ",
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
    assert!(row(" 15").ends_with('?'), "кратный корень помечен");
    assert_eq!(row("  0").find("     Re"), Some(18 + 4));
    assert_eq!(row("  0").find("     Im"), Some(32 + 4));
    assert!(lines[1].ends_with("? - точность корня снижена") && lines[1].find('?') == Some(49));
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
        "критич. част.   20 ln|M|    частота среза       фаза",
        &rule,
        "         2.68       -13.979          1.00      -106.093",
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
