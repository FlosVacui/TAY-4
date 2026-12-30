//! Процесс CONTROL: контрольные числа `docs/math/f_process.md`, М-F-001…М-F-019,
//! и `docs/math/k2_analysis.md`, М-K-050…052, 080, 081 — на готовом процессе.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use common::*;
use tay4_control::Position::{G, H, InF, InG, InV, InZ, N, R, W};
use tay4_control::process::curve::{Jump, JumpNode};
use tay4_control::process::study::{portrait, step_response};
use tay4_control::process::window::{DurationSource, cells, clamp_range};
use tay4_control::process::{Curve, Grid, Pole, duration, settle};
use tay4_control::{
    BlockOrder, Halt, LetterValues, Process, ProcessError, ProcessModel, Quantity, Settings, Side,
    Value,
};
use tay4_core::Complex;
use tay4_core::cancel::Cancel;
use tay4_core::ode::{Event, Kind, Options, Sink, Trajectory};
use tay4_core::poly::RBig;

const LAG: Cell<'static> = (W, 21, &["1/(p+1)"]);
const INTEGRATOR: Cell<'static> = (W, 21, &["1/p"]);
const OPEN: Cell<'static> = (H, 1, &["0"]);

fn halted(e: &Result<(), ProcessError>) -> Option<Halt> {
    e.as_ref().err().and_then(ProcessError::halt)
}

fn refusal(m: &ProcessModel, g: &Grid, s: &Settings) -> ProcessError {
    Process::new(m, g, s).err().unwrap()
}

// ---------------------------------------------------------------- окно и сетка

#[test]
fn m_f_001_duration() {
    let m = model(&[LAG]);
    let t = |re: f64| duration(&m, Some(&real(&[re, re - 1.0]))).0;
    for (re, want) in [
        (-0.6, "10"),
        (-2.0, "3"),
        (-1000.0, "0.1"),
        (-0.61, "9.8"),
        (-0.5, "10"),
        (0.7, "10"),
        // 60/|m| = 24,5: половина — к чётному
        (-60.0 / 24.5, "2.4"),
    ] {
        assert_eq!(t(re), q(want), "{re}");
    }
    assert_eq!(duration(&m, None), (q("10"), DurationSource::NoPoles));
    assert_eq!(duration(&m, Some(&[])).1, DurationSource::NoPoles);
    assert_eq!(duration(&m, Some(&real(&[f64::NAN]))).1, DurationSource::NoPoles);
    assert_eq!(duration(&m, Some(&real(&[-1.0]))).1, DurationSource::Poles);
    let relay = model(&[LAG, (N, 3, &["1", "0.1"])]);
    assert_eq!(duration(&relay, Some(&real(&[-2.0]))), (q("10"), DurationSource::Nonlinear));
}

#[test]
fn m_f_001_ranges_and_cells() {
    let clamp = |a: &str, b: &str| clamp_range(&q(a), &q(b));
    let pair = |a: &str, b: &str| Some((q(a), q(b)));
    assert_eq!(clamp("-3", "2"), pair("0", "2"));
    assert_eq!((clamp("-3", "-1"), clamp("0", "-1"), clamp("0", "0")), (None, None, None));
    assert_eq!((clamp("5", "-3"), clamp("0", "60")), (pair("0", "5"), pair("0", "50")));
    assert_eq!((clamp("60", "70"), clamp("-3", "1e-10")), (None, None));
    assert_eq!(clamp("0", "1e-9"), pair("0", "1e-9"));
    let cells = |a: &str, b: &str| cells(&q(a), &q(b)).unwrap();
    // М-H-001: [0; 7] — цена 1,4; [1; 1,04] — 0,01
    assert_eq!(cells("0", "7"), (q("0"), q("7")));
    assert_eq!(cells("0", "3.33"), (q("0"), q("3.35")));
    assert_eq!(cells("1", "1.04"), (q("1"), q("1.05")));
}

#[test]
fn m_f_002_grid() {
    let n = |a: &str, b: &str, h: &str| Grid::with_step(&q(a), &q(b), &q(h)).unwrap().intervals();
    assert_eq!((n("0", "0.35", "0.1"), n("10", "10.35", "0.1"), n("0", "0.25", "0.1")), (4, 4, 2));
    assert_eq!(n("0", "0.01", "1"), 1);
    let g = Grid::window(&q("0"), &q("10"), &q("0.01")).unwrap();
    assert_eq!((g.nodes().len(), g.step()), (2001, q("0.005")));
    assert_eq!((g.nodes()[0], g.nodes()[1], g.nodes()[2000]), (0.0, 0.005, 10.0));
    for (s, n) in [("0.1", 200), ("0.05", 400), ("0.025", 800), ("0.005", 4000)] {
        assert_eq!(Grid::window(&q("0"), &q("9.8"), &q(s)).unwrap().intervals(), n);
    }
    // Каждый узел — ближайшее f64 к точной дроби, быстрым и общим путём
    for (a, b, n) in [("0", "4.55", 2000), ("0.1", "0.7", 7), ("1e-20", "3", 30)] {
        let g = Grid::new(&q(a), &q(b), n).unwrap();
        for (k, &t) in g.nodes().iter().enumerate() {
            let exact = q(a) + (q(b) - q(a)) * RBig::from(k) / RBig::from(n);
            assert_eq!(t, exact.to_f64().value(), "{a} {b} {k}");
        }
    }
    let bad = |a: &str, b: &str, n| Grid::new(&q(a), &q(b), n).unwrap_err();
    for (a, b, n) in [("0", "1", 0), ("1", "1", 5), ("2", "1", 5), ("-1", "1", 5)] {
        assert_eq!(bad(a, b, n), ProcessError::Interval);
    }
    assert_eq!(Grid::with_step(&q("0"), &q("1"), &q("0")).unwrap_err(), ProcessError::Interval);
    let close = q("49") + RBig::ONE / RBig::from(10).pow(14);
    assert_eq!(Grid::new(&q("49"), &close, 10).unwrap_err().halt(), Some(Halt::StepAccuracy));
    // Предел один и тот же, как бы сетку ни задали
    assert_eq!(bad("0", "50", 2_000_001).halt(), Some(Halt::StepBudget));
    assert_eq!(grid("0", "50", 2_000_000).intervals(), 2_000_000);
    let fine = Grid::with_step(&q("0"), &q("50"), &q("1e-9")).unwrap_err();
    assert_eq!((fine.halt(), fine.message()), (Some(Halt::StepBudget), Some("MSG-065")));
    // «Продолжить» и «Повторить»
    let next = g.next().unwrap();
    assert_eq!((next.from(), next.to()), (&q("10"), &q("20")));
    assert_eq!((next.rewound().unwrap(), g.rewound().unwrap()), (g.clone(), g));
}

/// Плотный вывод хранит каждый шаг, а шагов не меньше, чем интервалов: сетка,
/// которой обычной памяти заведомо мало, — отказ сразу, без готовой части.
/// М-F-019.
#[test]
fn m_f_019_dense_output_that_cannot_fit_is_refused_at_once() {
    let m = model(&[LAG, OPEN]);
    let new = |n, dense, options| {
        let settings = Settings { dense, options, ..main_mode() };
        Process::new(&m, &grid("0", "10", n), &settings)
    };
    let usual = Options::default();
    let double = Options { max_bytes: 2 * usual.max_bytes, ..usual };
    assert!(new(1_000_000, true, usual).is_ok());
    let e = new(1_300_000, true, usual).unwrap_err();
    assert_eq!(e, ProcessError::Halted { halt: Halt::Memory, at: 0.0 });
    // Памяти вдвое больше или плотный вывод не нужен
    assert!(new(2_000_000, true, double).is_ok());
    assert!(new(2_000_000, false, usual).is_ok());
    // Следующее окно считает и шаги прежних; отказ оставляет расчёт как был
    let small = Options { max_bytes: 4 * 56 * 150, ..usual };
    assert!(new(151, true, small).is_err());
    let mut p = new(100, true, small).unwrap();
    p.run(&(), &mut ()).unwrap();
    for _ in 0..2 {
        let e = p.resume(&m, &(), &mut ()).unwrap_err();
        assert_eq!(e, ProcessError::Halted { halt: Halt::Memory, at: 10.0 });
        assert!(p.is_complete() && p.dense().is_some());
    }
}

// ---------------------------------------------------------------- начало и схема

#[test]
fn m_f_003_start() {
    // Тип 3, c = −2, a = 1, вход 0: выход −2
    let m = model(&[LAG, OPEN, (N, 3, &["-2", "1"]), (InF, 1, &["0"])]);
    for s in [main_mode(), compat()] {
        let r = ok(&m, &grid("0", "1", 100), &s);
        assert_eq!((r.at(0, U), r.last(U)), (-2.0, -2.0));
        near(r.last(Y), -2.0 * 0.632_120_558_828_557_7, 1e-9);
    }
    // Автономно: Y′ = −Y, Y(0) = 2; порядок запусков не важен
    let m = model(&[LAG, (R, 1, &["0"]), (InF, 1, &["0"])]);
    for s in [main_mode(), compat()] {
        let y = |y0: f64| {
            let s = Settings { start: Some(vec![y0]), ..s.clone() };
            ok(&m, &grid("0", "1", 100), &s).last(Y)
        };
        let (a, b) = (y(2.0), y(-1.0));
        near(a, 0.735_758_882_343, 1e-9);
        assert_eq!((y(-1.0), y(2.0)), (b, a));
    }
    let long = Settings { start: Some(vec![0.0; 2]), ..main_mode() };
    assert_eq!(refusal(&m, &grid("0", "1", 100), &long), ProcessError::Misuse);
}

#[test]
fn m_f_005_junctions() {
    // L = 4, K_R = 2, B_R = 1, K_G = 1, v = 3
    let cells: [Cell<'_>; 5] =
        [LAG, OPEN, (R, 21, &["(2p+3)/(p+1)"]), (G, 1, &["1"]), (InV, 1, &["3"])];
    let cells = [&cells[..], &[(InF, 1, &["4"][..])]].concat();
    let s = |s: Settings| Settings { start: Some(vec![1.0, 0.0]), ..s };
    for s in [s(main_mode()), s(compat())] {
        let r = ok(&model(&cells), &grid("0", "1", 10), &s);
        assert_eq!((r.at(0, U), r.at(0, X)), (4.0, 1.0));
        let r = ok(&model_nr(&cells), &grid("0", "1", 10), &s);
        assert_eq!((r.at(0, U), r.at(0, X)), (5.0, -1.0));
    }
    // K_R·K_G = −1: MSG-011 для любого режима
    let v = variant(&[LAG, (R, 1, &["-1"]), (G, 1, &["1"])]);
    let e = ProcessModel::build(&v, &LetterValues::default(), Default::default());
    let e = ProcessError::from(e.unwrap_err());
    assert_eq!(e.message(), Some("MSG-011"));
}

// ---------------------------------------------------------------- воздействия

#[test]
fn m_f_006_pulse_area() {
    let m = model(&[INTEGRATOR, OPEN, (InF, 9, &["3", "0.02", "0.31"])]);
    // Узлов на импульсе нет вовсе
    for n in [2, 10, 100] {
        let r = ok(&m, &grid("0", "1", n), &main_mode());
        near(r.last(Y), 3.0, 4e-15);
        assert_eq!(r.last(1), 0.0);
        let jumps: Vec<_> = r.out.jumps(1).map(|j| (j.0, j.1 == 0.0)).collect();
        assert_eq!(jumps, [(0.31, true), (0.33, false)]);
    }
    // В режиме 1.1 фронты в узлах: вес до и после точен
    near(ok(&m, &grid("0", "1", 100), &compat()).last(Y), 3.0, 1e-14);
}

#[test]
fn m_f_007_random_steps() {
    // Зерно 0, a = 2, τ = 1: уровень 2 до 0,03, затем −1,44 до 0,23
    let m = model(&[INTEGRATOR, OPEN, (InF, 5, &["1", "2"])]);
    for s in [main_mode(), compat()] {
        let r = ok(&m, &grid("0", "0.2", 20), &s);
        assert_eq!((r.at(2, 1), r.at(3, 1)), (2.0, -1.44));
        near(r.last(Y), 2.0 * 0.03 - 1.44 * 0.17, 1e-15);
        // Повтор — с того же зерна
        assert_eq!(ok(&m, &grid("0", "0.2", 20), &s).out, r.out);
    }
}

// ---------------------------------------------------------------- нелинейности

/// Вход N растёт до 3 к t = 1 и возвращается в ноль к t = 2.
fn triangle(kind: u8, params: &[&str], s: &Settings) -> Run {
    let cells = [LAG, OPEN, (N, kind, params), (InF, 7, &["3", "0"]), (InV, 7, &["-6", "1"])];
    ok(&model(&cells), &grid("0", "2", 200), s)
}

#[test]
fn m_f_008_relay_cycles() {
    for s in [main_mode(), compat()] {
        // ξ = 0; 1,5; 3; 1,5; 0
        let u = |kind, params: &[&str]| {
            let r = triangle(kind, params, &s);
            [0, 50, 100, 150, 200].map(|k| r.at(k, U))
        };
        assert_eq!(u(5, &["2", "1", "2"]), [0.0, 0.0, 2.0, 2.0, 0.0]);
        assert_eq!(u(6, &["2", "1", "2"]), [0.0, 2.0, 2.0, 0.0, 0.0]);
        // Тип 4: после внешней области — смена знака, один раз
        assert_eq!(u(4, &["2", "1"])[1..], [2.0, 2.0, 2.0, -2.0]);
        // Полином: a₁ = 1, a₂ = 2 при ξ = 3
        assert_eq!(triangle(7, &["1", "2"], &s).at(100, U), 21.0);
    }
    // ξ = −2 → 6
    let m = model(&[LAG, OPEN, (N, 7, &["1", "2"]), (InF, 1, &["-2"])]);
    assert_eq!(ok(&m, &grid("0", "1", 10), &main_mode()).last(U), 6.0);
}

#[test]
fn m_f_011_switches_are_marked_at_nodes() {
    // Треугольник до ±3: сколько раз сменилась зона, а не выход. У типа 2 с
    // наклоном выход за порогом меняется в каждом узле
    for (kind, p, want) in [
        (2, &["1", "0.5", "0.5", "45"][..], 2),
        (2, &["-1", "0.5", "0.5", "45"], 2),
        (5, &["2", "1", "2"], 2),
        (6, &["2", "1", "2"], 2),
        (3, &["-1", "1"], 1),
        (11, &["1", "0.5", "0"], 0),
        (8, &["1", "0.5"], 0),
        (10, &["2"], 4),
    ] {
        for (f, v) in [("3", "-6"), ("-3", "6")] {
            let cells = [LAG, OPEN, (N, kind, p), (InF, 7, &[f, "0"]), (InV, 7, &[v, "1"])];
            // Знак памяти типа 3: вход вниз выхода −1 не меняет
            let want = if kind == 3 && f == "-3" { 0 } else { want };
            let r = ok(&model(&cells), &grid("0", "2", 200), &compat());
            let marked = r.out.events.iter().filter(|e| e.kind == Kind::Sampled && e.counted);
            assert_eq!(marked.count(), want, "тип {kind}, вход {f}");
        }
    }
}

#[test]
fn m_f_008_band_of_type_2() {
    // b = a + η: реле; вход от старта в полосе даёт |c|·sign ξ
    for (c, x, want) in [("2.1", "1.8", 2.1), ("-2.1", "1.8", 2.1), ("-2.1", "-1.8", -2.1)] {
        let n: Cell<'_> = (N, 2, &[c, "1.8", "1.8000000001", "0"]);
        let m = model(&[LAG, OPEN, n, (InF, 1, &[x])]);
        for s in [main_mode(), compat()] {
            assert_eq!(ok(&m, &grid("0", "1", 10), &s).at(0, U), want, "{c} {x}");
        }
    }
}

#[test]
fn m_f_009_lash_and_quantizer() {
    // k = −2, a = 1, y₀ = 0: ξ = 0; 3; 2; 0 даёт 0; −4; −4; −2
    let r = triangle(11, &["-2", "1", "0"], &main_mode());
    let at = |t: f64| (t * 100.0).round() as usize;
    for (t, want) in [(0.0, 0.0), (1.0, -4.0), (4.0 / 3.0, -4.0), (2.0, -2.0)] {
        near(r.at(at(t), U), want, 1e-9);
    }
    let r = triangle(11, &["-2", "1", "0"], &compat());
    near(r.at(100, U), -4.0, 1e-12);
    near(r.last(U), -2.0, 1e-12);
    // Квантователь q = 2: ξ = −1 → −2
    let m = model(&[LAG, OPEN, (N, 10, &["2"]), (InF, 1, &["-1"])]);
    for s in [main_mode(), compat()] {
        assert_eq!(ok(&m, &grid("0", "1", 10), &s).last(U), -2.0);
    }
    // Непрерывные законы: насыщение, зона, таблица — вершина треугольника
    for (kind, p, want) in [
        (8, &["2", "5"][..], 5.0),
        (9, &["2", "1"], 4.0),
        (12, &["0", "0", "2", "1", "4", "5"], 3.0),
    ] {
        near(triangle(kind, p, &main_mode()).at(100, U), want, 1e-12);
    }
}

// ---------------------------------------------------------------- запаздывание

#[test]
fn m_f_010_open_loop_delay() {
    let m = model(&[(W, 21, &["exp(-0.035p)/(p+1)"]), OPEN, STEP]);
    let r = ok(&m, &grid("0", "0.1", 1), &main_mode());
    near(r.last(Y), 0.062_932_536_62, 1e-11);
    // Приход скачка — событие: справа ẏ = 1
    let jump = r.out.jumps(DY).next().unwrap();
    assert_eq!(jump, (0.035, 0.0, 1.0));
    // Чистая задержка в H: h = 0, пока сигнал не дошёл
    let m = model(&[LAG, (H, 20, &["1", "0.25"]), (InZ, 1, &["1"]), (InF, 1, &["0"])]);
    let r = ok(&m, &grid("0", "0.5", 2), &main_mode());
    let h = r.out.jumps(3).next().unwrap();
    assert_eq!(h, (0.25, 0.0, 1.0));
}

#[test]
fn m_f_010_capacity() {
    // D = 1 999 998 проходит, 1 999 999 — MSG-014; h_в = 0,001
    let m = |tau: &str| model(&[(W, 5, &["1", tau, "1", "1"]), STEP]);
    let g = grid("0", "0.01", 10);
    let r = ok(&m("1999.998"), &g, &main_mode());
    assert_eq!(r.last(Y), 0.0);
    let e = refusal(&m("1999.999"), &g, &main_mode());
    assert_eq!((e.message(), e), (Some("MSG-014"), ProcessError::DelayTooLong));
}

#[test]
fn m_f_013_step_budget_before_start() {
    // ⌈50/10⁻⁶⌉ = 5·10⁷ > 10⁷: отказ сразу
    let m = model(&[(W, 5, &["1", "0.000001", "1", "0"]), STEP]);
    let r = run(&m, &grid("0", "50", 2000), &main_mode());
    assert_eq!(r.end, Err(ProcessError::Halted { halt: Halt::StepBudget, at: 0.0 }));
    assert!(r.out.times().is_empty());
}

#[test]
fn m_f_013_large_gain_keeps_the_accuracy() {
    // Состояние W порядка 1/K. С общим atol = 10⁻¹² ошибка y(10) — 7·10⁻⁸ при
    // K = 10⁶ и 10⁻⁴ при K = 10¹²
    let y = |k: &str| {
        let (w, r) = (format!("{k}/(p^2+p+1)"), format!("1/({k}(0.1p+1))"));
        let m = model(&[(W, 21, &[&w]), (R, 21, &[&r]), STEP]);
        ok(&m, &grid("0", "10", 20), &main_mode()).last(Y)
    };
    let want = y("1");
    for k in ["1000000", "1000000000000", "0.000000001"] {
        near(y(k), want, 1e-12);
    }
    // То же с историей: u порядка 1/K идёт через запаздывание W
    let y = |k: &str| {
        let (w, r) = (format!("{k}exp(-0.2p)/(p^2+p+1)"), format!("1/({k}(0.1p+1))"));
        let h = (H, 20, &["1", "0.3"][..]);
        let m = model(&[(W, 21, &[&w]), (R, 21, &[&r]), h, STEP]);
        ok(&m, &grid("0", "10", 20), &main_mode()).last(Y)
    };
    let want = y("1");
    for k in ["1000000", "1000000000000"] {
        near(y(k), want, 1e-9);
    }
}

#[test]
fn m_f_013_gain_of_the_nonlinearity() {
    // R с усилением 10⁻⁶ и N с наклоном 10⁶: состояние R порядка 10⁻⁶, и u с общим
    // atol была бы неверна на 6 E_тр. Те же уравнения без масштаба — эталон
    let run = |r: &str, n: Option<Cell<'_>>, s: Settings| {
        let r = [r];
        let mut cells = vec![(W, 21, &["1/(100p+1)"][..]), (R, 21, &r), (H, 1, &["0.1"]), STEP];
        cells.extend(n);
        ok(&model(&cells), &grid("0", "20", 20), &s)
    };
    let want = run("1/(0.01p^2+0.02p+1)", None, tight());
    let scaled = "1/(10000p^2+20000p+1000000)";
    for n in [
        (N, 8, &["1000000", "1000000"][..]),
        (N, 12, &["-0.001", "-1000", "0.001", "1000"]),
        (N, 7, &["1000000"]),
    ] {
        let r = run(scaled, Some(n), main_mode());
        let mut top = 0.0_f64;
        for k in 0..=20 {
            top = top.max(want.at(k, U).abs());
            near(r.at(k, U), want.at(k, U), 100.0 * (1e-9 * top + 1e-12));
        }
    }
    // Тот же наклон стоит и на пути от H: её состояние порядка 10⁻⁶
    let small = [
        (H, 21, &["1/(10000p^2+20000p+1000000)"][..]),
        (N, 8, &["1000000", "1000000"]),
        (InF, 1, &["0.000001"]),
    ];
    let plain = [(H, 21, &["1/(0.01p^2+0.02p+1)"][..]), STEP];
    let r = ok(&model(&[&[LAG][..], &small].concat()), &grid("0", "10", 20), &main_mode());
    let want = ok(&model(&[&[LAG][..], &plain].concat()), &grid("0", "10", 20), &tight());
    let apart = (0..=20).map(|k| (r.at(k, Y) - want.at(k, Y)).abs()).fold(0.0, f64::max);
    assert!(apart < 5e-10, "{apart:e}");
}

#[test]
fn m_f_010_relay_before_a_changing_u() {
    // Порядок N → R: выход реле постоянен, а u — нет: R динамическое или v
    // меняется. В историю идёт u, а не выход реле. s = t − 0,5
    let lag = (W, 21, &["exp(-0.5p)/(p+1)"][..]);
    let relay = (N, 3, &["1", "0.1"][..]);
    let e = tay4_core::math::exp;
    let (sin, cos) = (tay4_core::math::sin(1.5), tay4_core::math::cos(1.5));
    for (cell, want) in [
        ((R, 21, &["1/(p+1)"][..]), 1.0 - e(-1.5) * 2.5),
        ((InV, 3, &["1", "1", "0"]), 1.0 - e(-1.5) + 0.5 * (sin - cos + e(-1.5))),
    ] {
        let m = model_nr(&[lag, relay, OPEN, STEP, cell]);
        near(ok(&m, &grid("0", "2", 10), &main_mode()).last(Y), want, 1e-9);
    }
}

#[test]
fn m_f_010_relay_echo_dies_out() {
    // Реле с малым запаздыванием в G дребезжит: 3640 переключений за 10 с. Выход реле
    // постоянен, и его прошлые переключения новых разрывов не дают. Прежде каждое
    // возвращалось через τ_G всегда, и счёт кончался отказом «ресурс шагов»
    let m = model(&[LAG, (N, 3, &["1", "0.1"]), (G, 20, &["0.5", "0.001"]), STEP]);
    let r = ok(&m, &grid("0", "10", 10), &unchecked());
    let steps = r.process.stats().unwrap().accepted;
    let switches = r.out.events.iter().filter(|e| e.counted).count() as u64;
    assert!(switches > 3000 && steps < 20 * switches, "{steps} {switches}");
}

#[test]
fn m_f_010_relay_echo_dies_out_with_a_second_history() {
    // Запаздывание в H добавляет в историю y + z. Выход реле постоянен и тогда
    let feedback = |tau| (H, 20, [["1", tau]]);
    for tau in ["0.0005", "0.5"] {
        let (h, kind, texts) = feedback(tau);
        let relay = (N, 3, &["1", "0.1"][..]);
        let cells = [LAG, relay, (G, 20, &["0.5", "0.001"]), (h, kind, &texts[0]), STEP];
        let r = ok(&model(&cells), &grid("0", "10", 10), &unchecked());
        let steps = r.process.stats().unwrap().accepted;
        assert!(steps < 100_000, "{tau}: {steps}");
    }
}

#[test]
fn m_f_010_relay_echo_dies_out_behind_a_smooth_link() {
    // Порядок N → R: u между переключениями не постоянно. R без прямого коэффициента
    // сглаживает пришедший разрыв, и после пятого возврата он шага уже не делит
    let echo = |r: &str| {
        let relay = (N, 3, &["1", "0.1"][..]);
        let m = model_nr(&[LAG, (R, 21, &[r]), relay, (G, 20, &["0.5", "0.001"]), STEP]);
        let options = Options { max_steps: 200_000, ..Options::default() };
        run(&m, &grid("0", "10", 10), &Settings { options, ..unchecked() })
    };
    let r = echo("1/(0.01p+1)");
    assert_eq!(r.end, Ok(()));
    let steps = r.process.stats().unwrap().accepted;
    assert!((10_000..50_000).contains(&steps), "{steps}");
    // С прямым коэффициентом разрыв приходит в u как есть: известное ограничение
    assert_eq!(halted(&echo("(0.02p+1)/(0.01p+1)").end), Some(Halt::StepBudget));
}

#[test]
fn m_f_010_silent_relay_frees_the_history() {
    // Выход N — нуль с самого начала. История и тогда держит только τ секунд
    let options = Options { max_bytes: 1 << 20, ..Options::default() };
    let settings = Settings { options, ..unchecked() };
    let silent = [
        [LAG, (N, 9, &["1", "5"][..]), (G, 20, &["0.5", "0.001"]), STEP],
        [(W, 21, &["exp(-0.001p)/(p+1)"]), (N, 2, &["1", "5", "5", "0"]), (G, 1, &["0"]), STEP],
    ];
    for cells in silent {
        let r = ok(&model(&cells), &grid("0", "50", 10), &settings);
        assert!(r.process.stats().unwrap().history < 100, "{:?}", r.process.stats());
    }
}

#[test]
fn m_f_010_large_disturbances_that_cancel() {
    // f = A + 1, z = A, v = sin 9t: разность точна, история обязана быть точной и
    // при редких узлах. Допуск от суммы слагаемых давал ошибку y до 1156 E_тр
    let lag = (W, 21, &["exp(-0.5p)/(0.05p+1)"][..]);
    let wave = (InV, 3, &["1", "9", "0"][..]);
    for n in [10, 20, 200] {
        let want = ok(&model(&[lag, wave, STEP]), &grid("0", "5", n), &tight());
        near(want.last(Y), 1.719_061_84, 1e-8);
        for (a, f) in [
            ("1000", "1001"),
            ("100000", "100001"),
            ("1000000", "1000001"),
            ("100000000", "100000001"),
        ] {
            let m = model(&[lag, wave, (InF, 1, &[f]), (InZ, 1, &[a])]);
            let r = ok(&m, &grid("0", "5", n), &main_mode());
            let mut top = 0.0_f64;
            for k in 0..=n {
                top = top.max(want.at(k, Y).abs());
                near(r.at(k, Y), want.at(k, Y), 100.0 * (1e-9 * top + 1e-12));
            }
        }
    }
}

#[test]
fn m_f_010_delay_beyond_any_count() {
    // τ/h не помещается и в 64 бита: это запаздывание велико, а не ошибка программы
    let m = model(&[LAG, (H, 21, &["exp(-800000000000000000p)"]), STEP]);
    for s in [main_mode(), compat()] {
        assert_eq!(refusal(&m, &grid("0", "10", 250), &s), ProcessError::DelayTooLong);
    }
}

#[test]
fn m_f_006_fronts_closer_than_the_resolution() {
    // Счёт не зависает: отказ сразу, с названием входа и причиной
    for (kind, p) in [
        (10, ["1", "1e-22"]),
        (10, ["1", "1e-30"]),
        (8, ["1", "1e-30"]),
        (8, ["1", "1e-15"]),
        (8, ["1", "0.00002"]),
    ] {
        let m = model(&[LAG, (InG, kind, &p), STEP]);
        let r = run(&m, &grid("0", "50", 50), &main_mode());
        let Err(ProcessError::TooManyEdges(steps)) = &r.end else { panic!("{:?}", r.end) };
        assert_eq!((steps.element.position, steps.element.param), (InG, Some(1)));
        assert_eq!(
            (halted(&r.end), r.process.stats().unwrap().accepted),
            (Some(Halt::StepBudget), 0)
        );
    }
    // Предел — миллион на окно, как в режиме 1.1: период 10⁻⁴ на 50 с проходит,
    // чуть меньше — нет
    for (period, from, to, passes) in [
        ("0.0001", "0", "0.5", true),
        ("0.0000999", "0", "50", false),
        ("0.000001", "0", "0.4", true),
        ("0.000001", "0", "0.6", false),
    ] {
        let m = model(&[LAG, (InG, 8, &["1", period]), STEP]);
        let stop = AtomicBool::new(true);
        let mut p = Process::new(&m, &grid(from, to, 5), &main_mode()).unwrap();
        // Отмена приходит после проверки: полный счёт не нужен
        let end = p.run(&stop, &mut ()).unwrap_err();
        assert_eq!(end == ProcessError::Cancelled, passes, "{period} {to} {end:?}");
    }
    // Короткое окно: фронтов немного, но они слились бы
    let m = model(&[LAG, (InG, 10, &["1", "1e-15"]), STEP]);
    let r = run(&m, &grid("0", "1e-9", 10), &main_mode());
    assert_eq!(halted(&r.end), Some(Halt::StepBudget));
    ok(&model(&[LAG, (InG, 8, &["1", "0.01"]), STEP]), &grid("0", "5", 50), &main_mode());
}

// ---------------------------------------------------------------- режим 1.1

#[test]
fn m_f_011_front_between_grid_points() {
    // y′ = f, фронт a = 3 внутри шага h = 0,01: стадии за ним видят a. До середины
    // это k₂, k₃ и k₄ — 5/6 шага, после неё — одна k₄
    for (t1, part) in [("0.103", 5.0 / 6.0), ("0.107", 1.0 / 6.0)] {
        let m = model(&[INTEGRATOR, OPEN, (InF, 6, &["3", t1])]);
        let y = ok(&m, &grid("0", "0.2", 20), &compat()).last(Y);
        near(y, 3.0 * (0.09 + 0.01 * part), 1e-15);
    }
}

#[test]
fn m_f_011_pulse_shorter_than_the_step() {
    // S = 1, h = 0,01: при d = 10⁻⁶ площадь — 1/6·S·h/d. Метод таков, но ответ
    // обязан об этом сказать
    let m =
        |d: &str| model(&[INTEGRATOR, OPEN, (InF, 9, &["1", d, "0.5"]), (InV, 9, &["0", d, "0"])]);
    let g = grid("0", "1", 100);
    let r = ok(&m("0.000001"), &g, &compat());
    assert_eq!(r.process.short_pulses(), [InF]);
    near(r.last(Y), 1e4 / 6.0, 1e-9);
    let r = ok(&m("0.01"), &g, &compat());
    assert!(r.process.short_pulses().is_empty());
    near(r.last(Y), 1.0, 1e-13);
    let r = ok(&m("0.000001"), &g, &main_mode());
    assert!(r.process.short_pulses().is_empty());
    near(r.last(Y), 1.0, 1e-13);
}

#[test]
fn m_f_011_sides_and_memory() {
    // y′ = f, тип 6 (3; 0,105), h = 0,01: фронт в середине шага
    let m = model(&[INTEGRATOR, OPEN, (InF, 6, &["3", "0.105"])]);
    near(ok(&m, &grid("0", "0.2", 20), &compat()).last(Y), 0.285, 1e-15);
    // Люфт, ξ = t и скачок −0,1 в t = 1: u(1) = 0,8, y(1,5) = 0,8
    let cells = [INTEGRATOR, OPEN, (N, 11, &["1", "0.2", "0"]), (InF, 7, &["1", "0"])];
    let m = model(&[&cells[..], &[(InV, 6, &["-0.1", "1"][..])]].concat());
    for n in [15, 150] {
        let r = ok(&m, &grid("0", "1.5", n), &compat());
        near(r.at(n * 2 / 3, U), 0.8, 1e-14);
        near(r.last(Y), 0.8, 1e-14);
    }
}

#[test]
fn m_f_011_unstable_step() {
    // λ = −1000, h = 0,015: R₄ = 1645,375
    let m = model(&[(W, 21, &["1000/p"]), STEP]);
    let g = grid("0", "3", 200);
    let with = |poles| Settings { poles, ..compat() };
    let e = refusal(&m, &g, &with(Some(real(&[-1000.0]))));
    assert_eq!((e.halt(), e.message()), (Some(Halt::Rk4Unstable), Some("MSG-065")));
    let check = |m, s: &Settings| Process::new(m, &g, s).unwrap().step_check();
    use tay4_control::process::StepCheck::*;
    assert_eq!(check(&m, &with(None)), NoPoles);
    assert_eq!(check(&m, &main_mode()), NotNeeded);
    assert_eq!(check(&m, &with(Some(real(&[-100.0])))), Passed);
    // Растущая мода — свойство системы, а не метода
    assert_eq!(check(&m, &with(Some(real(&[1000.0])))), Passed);
    let relay = model(&[LAG, (N, 3, &["1", "0.1"])]);
    assert_eq!(check(&relay, &with(Some(real(&[-1000.0])))), NotProvable);
    // Круг корня накрывает границу 2√2/h: отказ не подтверждён
    let pole = |radius| vec![Pole { value: Complex::new(0.0, 188.6), radius }];
    assert_eq!(refusal(&m, &g, &with(Some(pole(0.0)))).halt(), Some(Halt::Rk4Unstable));
    assert_eq!(check(&m, &with(Some(pole(0.5)))), Passed);
    // Круг с запасом до границы: отказ подтверждён
    let pole = |re, im, radius| vec![Pole { value: Complex::new(re, im), radius }];
    for sure in [pole(-1000.0, 0.0, 1.0), pole(-250.0, 0.0, 5.0), pole(0.3, 400.0, 0.5)] {
        assert_eq!(refusal(&m, &g, &with(Some(sure))).halt(), Some(Halt::Rk4Unstable));
    }
    // Правее круга — мода растёт сама
    assert_eq!(check(&m, &with(Some(pole(0.6, 400.0, 0.5)))), Passed);
    // Без корней счёт кончается переполнением, а не тихой кривой
    let r = run(&m, &g, &compat());
    assert_eq!(halted(&r.end), Some(Halt::Overflow));
    assert!(r.out.times().len() > 50);
}

#[test]
fn m_f_012_delays_in_steps() {
    // Тип 2 с наклоном 45°, W = e^(−0,1p)/p, f = 1 + t: y(1) = 1,755
    let cells: [Cell<'_>; 4] = [
        (W, 21, &["exp(-0.1p)/p"]),
        OPEN,
        (N, 2, &["1", "0.5", "0.5", "45"]),
        (InF, 1, &["1", "1"]),
    ];
    for s in [compat(), main_mode()] {
        for n in [10, 200] {
            near(ok(&model(&cells), &grid("0", "1", n), &s).last(Y), 1.755, 1e-12);
        }
    }
    // d = 1024 и 1023 — MSG-014, 1022 проходит; h = 0,005
    let m = |tau: &str| model(&[(W, 5, &["0.1", tau, "10", "0"]), STEP]);
    let g = grid("0", "10", 2000);
    for tau in ["5.12", "5.115"] {
        assert_eq!(refusal(&m(tau), &g, &compat()), ProcessError::DelayTooLong);
    }
    ok(&m("5.11"), &g, &compat());
    // τ/h = 47/2 → 24: скачок приходит в узле 24
    let r = ok(&m("0.1175"), &g, &compat());
    assert_eq!((r.at(24, Y), r.at(25, Y) > 0.0), (0.0, true));
    assert_eq!((r.at(23, DY), r.at(24, DY) > 0.0), (0.0, true));
}

#[test]
fn m_f_012_delay_of_g_below_the_step() {
    let cells: [Cell<'_>; 4] = [LAG, (G, 21, &["0.5exp(-0.1p)"]), (N, 3, &["1", "0.1"]), STEP];
    let m = model(&cells);
    let e = refusal(&m, &grid("0", "2", 10), &compat());
    assert_eq!((e.message(), e), (Some("MSG-072"), ProcessError::DelayBelowStep));
    ok(&m, &grid("0", "1.9", 10), &compat());
    ok(&m, &grid("0", "2", 10), &main_mode());
}

#[test]
fn m_f_012_golden_section_2() {
    // Точное y(1,25) = 0,151326580122; у РК4 ошибка −1,745·10⁻⁸, при h/2 — вчетверо меньше
    let w = "exp(-0.5p)/((p+1)(2p+1))";
    let m = model(&[(W, 21, &[w]), (R, 21, &["1+2/p"]), STEP]);
    let exact = 0.151_326_580_122;
    let y = |n| ok(&m, &grid("0", "1.25", n), &compat()).last(Y);
    let (a, b) = (y(250), y(500));
    near(a, 0.151_326_562_670, 1e-12);
    near(a - exact, -1.745e-8, 2e-11);
    assert!((3.9..4.1).contains(&((a - exact) / (b - exact))));
    // Основной режим — точное запаздывание
    near(ok(&m, &grid("0", "1.25", 1), &main_mode()).last(Y), exact, 1e-10);
}

// ---------------------------------------------------------------- события

#[test]
fn m_f_016_relay_moment() {
    // ξ = 2t, тип 3, c = −2, a = 1: −2 → +2 в t = 0,50005
    let m = model(&[LAG, OPEN, (N, 3, &["-2", "1"]), (InF, 7, &["2", "0"])]);
    for n in [1, 10, 1000] {
        let r = ok(&m, &grid("0", "1", n), &main_mode());
        let jumps: Vec<_> = r.out.jumps(U).collect();
        assert_eq!(jumps.len(), 1);
        near(jumps[0].0, 0.500_05, 1e-12);
        assert_eq!((jumps[0].1, jumps[0].2), (-2.0, 2.0));
        assert!(r.out.events.iter().filter(|e| e.counted).count() == 1);
    }
    // 1.1: событие отмечено узлом
    let r = ok(&m, &grid("0", "1", 1000), &compat());
    let e: Vec<_> = r.out.events.iter().filter(|e| e.kind == Kind::Sampled).collect();
    assert_eq!((e.len(), e[0].t), (1, 0.501));
}

#[test]
fn m_f_015_steady_state_on_a_threshold() {
    // y′ = N(0,7 − y) − y, насыщение k = 3, c = 0,525: установившееся 3(0,7 − y) =
    // 0,525 — ровно граница закона. Порог шума не даёт переключаться от округлений
    let m = model(&[LAG, (N, 8, &["3", "0.525"]), (InF, 1, &["0.7"])]);
    for n in [10, 2000] {
        let r = ok(&m, &grid("0", "50", n), &main_mode());
        near(r.last(Y), 0.525, 1e-9);
        assert!(r.out.events.len() <= 3, "{}", r.out.events.len());
        assert!(r.process.stats().unwrap().rejected < 20);
    }
    // Большие слагаемые: ξ = f − z, f = 10⁶ + t, z = 10⁶ — реле срабатывает в 0,1001
    let cells = [LAG, (N, 3, &["-1", "0.1"][..]), (InF, 1, &["1000000", "1"])];
    let m = model(&[&cells[..], &[(InZ, 1, &["1000000"]), (W, 21, &["0.000001/(p+1)"])]].concat());
    let r = ok(&m, &grid("0", "1", 100), &main_mode());
    // y ≈ −10⁻⁶(1 − e^(−t)) сдвигает момент на 9,5·10⁻⁸
    let t = r.out.jumps(U).next().unwrap().0;
    near(t, 0.1001 - 9.525e-8, 1e-9);
}

#[test]
fn m_f_015_harmonic_input_costs_no_extra_work() {
    // ξ = 3sin(10t): моменты — arcsin; граница пятой производной известна, и
    // пробы не дробятся вслепую
    let m = model(&[LAG, OPEN, (N, 3, &["-1", "1.5"]), (InF, 3, &["3", "10", "0"])]);
    let r = ok(&m, &grid("0", "10", 1), &main_mode());
    let level = |k: usize| {
        let first = tay4_core::math::atan2(1.5001, (9.0_f64 - 1.5001 * 1.5001).sqrt());
        (core::f64::consts::PI * k as f64 + first) / 10.0
    };
    let jumps: Vec<f64> = r.out.jumps(U).map(|j| j.0).collect();
    assert_eq!(jumps.len(), 32);
    for (k, t) in jumps.iter().enumerate() {
        near(*t, level(k), 1e-9);
    }
    let stats = r.process.stats().unwrap();
    // Шаг не длиннее четверти периода; отказов — единицы на событие
    assert!(stats.accepted >= 64 && stats.accepted < 1500, "{stats:?}");
    assert!(stats.rejected < 200, "{stats:?}");
}

#[test]
fn m_f_016_lash_before_a_delayed_jump() {
    let cells: [Cell<'_>; 6] = [
        LAG,
        OPEN,
        (G, 20, &["0.5", "0.5"]),
        (N, 11, &["1", "0.2", "0"]),
        (InF, 7, &["1", "0"]),
        (InV, 6, &["1", "1"]),
    ];
    // Точное y(2) — из теста ядра `r_13_…`: 1,2542…
    let want = 1.254_240_862_749;
    for n in [1, 20, 200] {
        near(ok(&model(&cells), &grid("0", "2", n), &main_mode()).last(Y), want, 1e-9);
    }
    near(ok(&model(&cells), &grid("0", "2", 2000), &compat()).last(Y), want, 1e-10);
    // То же с u в тысячных долях: у истории и допусков другие множители
    let small = [
        (W, 21, &["1000/(p+1)"][..]),
        OPEN,
        (R, 1, &["0.001"]),
        (G, 20, &["500", "0.5"]),
        (N, 11, &["1", "0.0002", "0"]),
        (InF, 7, &["1", "0"]),
        (InV, 6, &["0.001", "1"]),
    ];
    near(ok(&model(&small), &grid("0", "2", 20), &main_mode()).last(Y), want, 1e-9);
}

#[test]
fn m_f_009_lash_turns_by_the_speed_of_its_input() {
    // Запаздывание только в G или только в H: разворот решает скорость ξ, а в неё
    // входит скорость запаздывающего сигнала, а не он сам
    let lash = (N, 11, &["1", "0.2", "0"][..]);
    let ramp = (InF, 7, &["1", "0"][..]);
    for link in [(G, 20, &["0.9", "0.5"][..]), (H, 20, &["1.2", "0.5"])] {
        let other = if link.0 == G { OPEN } else { (G, 1, &["0"][..]) };
        let m = model(&[LAG, other, lash, ramp, link, (InZ, 3, &["0.3", "3", "0"])]);
        let main = ok(&m, &grid("0", "6", 60), &main_mode());
        let fine = [6000, 12_000].map(|n| ok(&m, &grid("0", "6", n), &compat()));
        for k in 0..=60 {
            let [far, close] = [0, 1].map(|j| fine[j].at((100 << j) * k, U));
            near(main.at(k, U), close + (close - far) / 3.0, 2e-5);
        }
    }
}

#[test]
fn m_f_016_counted_switches() {
    // В счётчик дребезга входит скачок выхода: у квантователя — да, у насыщения и
    // люфта — нет
    let counted = |kind, p: &[&str]| {
        let r = triangle(kind, p, &main_mode());
        let crossed = r.out.events.iter().filter(|e| matches!(e.kind, Kind::Cross(_)));
        crossed.fold((0, 0), |(all, yes), e| (all + 1, yes + usize::from(e.counted)))
    };
    assert_eq!(counted(10, &["1.3"]), (4, 4));
    assert_eq!(counted(8, &["1", "1.5"]), (2, 0));
    assert_eq!(counted(5, &["1", "0.5", "1"]), (4, 2));
    assert_eq!(counted(11, &["1", "0.5", "0"]), (2, 0));
}

#[test]
fn m_f_016_jump_goes_straight_to_the_final_region() {
    // Вход прыгает из 1 в −0,3: пройденные пороги промежуточных выходов не дают.
    // Тип 5 (1; 0,2; 0,5): в полосе при установленной памяти −|c|; тип 6: из
    // внешней области — 0; тип 2: −0,3 — уже за −a
    for (kind, p, want) in [
        (5, &["1", "0.2", "0.5"][..], -1.0),
        (6, &["1", "0.2", "0.5"], 0.0),
        (2, &["1", "0.2", "0.2"], -1.0),
    ] {
        let cells = [LAG, OPEN, (N, kind, p), (InF, 1, &["1"]), (InV, 6, &["-1.3", "0.5"])];
        for s in [main_mode(), compat()] {
            let r = ok(&model(&cells), &grid("0", "1", 10), &s);
            assert_eq!((r.at(4, U), r.at(5, U), r.last(U)), (1.0, want, want), "тип {kind}");
            assert_eq!(r.out.jumps(U).filter(|j| j.0 == 0.5).count(), 1);
            assert!(r.out.events.iter().any(|e| e.t == 0.5 && e.counted), "тип {kind}");
        }
    }
}

#[test]
fn m_f_008_band_over_zero_keeps_the_relay_alive() {
    // a < δ: полоса накрывает ноль. Непрерывный вход проходит |ξ| < η, и память не
    // должна там погаснуть: выход меняет знак в нуле, как у РК4 при любом шаге.
    // В начале опыта вход ровно ноль: до b + δ реле выключено
    let y = |kind, p: &[&str], s: &Settings, n| {
        let m = model(&[LAG, OPEN, (N, kind, p), (InF, 3, &["0.0002", "1", "0"])]);
        ok(&m, &grid("0", "4", n), s)
    };
    // y(4) = Σ ±∫e^(s−4)ds: u включается при sin t = (b + δ)/A, знак меняет в π
    let e = tay4_core::math::exp;
    let turn = e(core::f64::consts::PI - 4.0);
    for (kind, p, on) in [
        (5, &["1", "0.00005", "0.00006"][..], 0.927_295_218_001_612_2),
        (2, &["1", "0.00005", "0.00005"], 0.848_062_078_981_481),
    ] {
        let r = y(kind, p, &main_mode(), 40);
        near(r.last(Y), (turn - e(on - 4.0)) - (1.0 - turn), 1e-9);
        assert_eq!((r.at(0, U), r.at(10, U), r.last(U)), (0.0, 1.0, -1.0));
        let flips = r.out.jumps(U).filter(|j| (j.0 - core::f64::consts::PI).abs() < 1e-9);
        assert_eq!(flips.count(), 1);
        near(y(kind, p, &compat(), 4000).last(Y), r.last(Y), 1e-3);
        // Скачок входа ровно в ноль реле выключает — в обоих режимах
        for s in [main_mode(), compat()] {
            let m = model(&[LAG, OPEN, (N, kind, p), STEP, (InV, 6, &["-1", "0.5"])]);
            let r = ok(&m, &grid("0", "1", 10), &s);
            assert_eq!((r.at(4, U), r.last(U)), (1.0, 0.0));
        }
    }
}

/// R136, R148, R160 из `fixtures`: тип 6 включается и выключается на одном пороге
/// a − δ, и переключения сгущаются.
fn chattering() -> [ProcessModel; 3] {
    let one =
        |w: [&str; 4], n: [&str; 3], f: &str| model_nr(&[(W, 5, &w), (N, 6, &n), (InF, 1, &[f])]);
    [
        one(["5.2536", "0", "0.45376", "0.26778"], ["0.61011", "0.6229", "1.3829"], "0.74206"),
        one(["7.4693", "0", "1.262", "0.1758"], ["1.2121", "0.19218", "0.39209"], "1.3795"),
        one(["8.6846", "0", "0.5171", "0.1525"], ["0.56305", "0.1213", "0.16821"], "0.89987"),
    ]
}

/// Допуски в тысячу раз строже.
fn tight() -> Settings {
    let options = Options { rtol: 1e-12, atol: 1e-15, ..Options::default() };
    Settings { options, ..main_mode() }
}

/// Без проверки чувствительности: второй счёт здесь лишний.
fn unchecked() -> Settings {
    Settings { verify: false, ..main_mode() }
}

fn at_most(max_switches: u32) -> Settings {
    let options = Options { max_switches, ..Options::default() };
    Settings { options, ..main_mode() }
}

#[test]
fn m_f_016_answer_does_not_depend_on_the_grid() {
    // Прежний предел — 100 на интервал выдачи — отказывал на 2000 узлах и пропускал
    // на 4000
    let steps = model(&[LAG, (R, 21, &["1/p"]), OPEN, (N, 10, &["0.01"]), STEP]);
    let [a, b, c] = chattering();
    for (k, (m, end)) in [(&a, "4"), (&b, "4"), (&c, "1.6"), (&steps, "10")].into_iter().enumerate()
    {
        let runs = [5, 50, 500, 2000, 4000].map(|n| ok(m, &grid("0", end, n), &main_mode()));
        let top = (0..=4000).fold(0.0, |a: f64, i| a.max(runs[4].at(i, Y).abs()));
        for (r, n) in runs.iter().zip([5, 50, 500, 2000, 4000]) {
            for i in 0..=n.min(500) {
                let fine = i * 4000 / n.min(500);
                let one = r.at(i * n / n.min(500), Y);
                // Сгущение переключений портит кривую: замерено до трёх допусков
                let share = if k < 3 { 500.0 } else { 100.0 };
                near(one, runs[4].at(fine, Y), share * (1e-9 * top + 1e-12));
            }
            // Проверка строже вдесятеро видит то же
            assert!(r.process.sensitivity().is_none_or(|s| s.error.unwrap() < 7e-7), "{k} {n}");
        }
    }
    // Ступени по кванту: вход растёт, 1000 переключений; y(10) = 10 − 1 + e⁻¹⁰
    let y = ok(&steps, &grid("0", "10", 5), &main_mode());
    assert_eq!(y.out.events.iter().filter(|e| e.counted).count(), 1000);
    near(y.last(Y), 9.0, 1e-2);
}

#[test]
fn m_f_016_chattering_curve_is_right() {
    // Вход стоит на пороге: y = f − (a − δ) с точностью до полосы шума
    let want = [0.74206 - 0.6229 + 1e-4, 1.3795 - 0.19218 + 1e-4];
    let [a, b, _] = chattering();
    for (m, want) in [a, b].iter().zip(want) {
        let r = ok(m, &grid("0", "7", 50), &unchecked());
        near(r.last(Y), want, 5e-8);
        // Режим 1.1 на той же схеме ошибается в десять тысяч раз сильнее
        let c = ok(m, &grid("0", "7", 1000), &compat());
        let apart = (900..=1000).map(|k| (c.at(k, Y) - want).abs()).fold(0.0, f64::max);
        assert!(apart > 1e-4, "{apart:e}");
    }
}

#[test]
fn m_f_009_lash_thinner_than_the_noise() {
    // Расходящаяся схема: вход люфта доходит до 10¹⁰, а зона — доли единицы. Прежде
    // счёт на 5 узлах кончался «скользящим режимом», на остальных — ответом
    let m = model(&[
        (W, 21, &["1.4699*exp(-0.8p)/(0.10158p^2+0.38524p+1)"]),
        (R, 21, &["0.71129*(2.173p+1)/(0.01546p+1)"]),
        (G, 20, &["0.15581", "0.25"]),
        (N, 11, &["0.55287", "0.16646", "0.21706"]),
        (InF, 2, &["-0.2763", "24.26"]),
    ]);
    let want = ok(&m, &grid("0", "5", 50), &unchecked()).last(Y);
    for n in [5, 4000] {
        let y = ok(&m, &grid("0", "5", n), &unchecked()).last(Y);
        near(y / want, 1.0, 1e-6);
    }
}

#[test]
fn m_f_016_limit_names_the_reason() {
    // Кончился предел: сгущаются на одном пороге — «скользящий режим»
    for m in chattering() {
        let r = run(&m, &grid("0", "10", 50), &at_most(1000));
        assert_eq!(halted(&r.end), Some(Halt::Sliding));
        assert_eq!(r.out.events.iter().filter(|e| e.counted).count(), 1001);
    }
    // Циклы, которые держатся на запаздывании, — «слишком много переключений», и
    // замечания у них нет:
    // установившийся; с медленным дрейфом; дрейф у схемы без запаздывания
    let late = (W, 21, &["exp(-0.1p)/(p+1)"][..]);
    for cells in [
        vec![late, (N, 10, &["2"][..]), (InF, 1, &["2"])],
        vec![late, (N, 6, &["1", "0.5", "0.6"]), (InF, 1, &["1", "0.002"])],
        vec![late, (N, 6, &["1", "0.5", "0.6"]), (InF, 1, &["1", "-0.002"])],
    ] {
        let m = model(&cells);
        let r = run(&m, &grid("0", "50", 1), &at_most(100));
        assert_eq!(halted(&r.end), Some(Halt::Switches));
        let r = ok(&m, &grid("0", "50", 1), &main_mode());
        assert!(r.out.events.iter().filter(|e| e.counted).count() > 200);
        assert_eq!(r.process.sensitivity(), None);
    }
}

#[test]
fn m_f_016_sensitive_curve_is_marked() {
    // Реле типа 6 с выключением на пороге включения: сдвиг входа на 10⁻¹² меняет y
    // в сотых, и ужесточение допусков не помогает. Кривая обязана быть помечена
    let run = |z: &str, end: &str| {
        let m = model(&[
            (W, 21, &["0.83264/((0.08517p+1)(0.02304p+1))"]),
            (R, 1, &["0.60015"]),
            (G, 20, &["0.28342", "0.1"]),
            (N, 6, &["0.78266", "0.16742", "0.16742"]),
            (InF, 2, &["0.802", "0.2348"]),
            (InG, 2, &["1.3765", "0.5763"]),
            (InZ, 1, &[z]),
        ]);
        ok(&m, &grid("0", end, 500), &main_mode())
    };
    let (a, b) = (run("0", "5"), run("1e-12", "5"));
    let apart = |k: usize| (a.at(k, Y) - b.at(k, Y)).abs();
    let worst = (0..=500).map(apart).fold(0.0, f64::max);
    assert!(worst > 1e-3, "{worst:e}");
    let found = a.process.sensitivity().unwrap();
    let error = found.error.unwrap();
    assert!((1e-4..1.0).contains(&error), "{found:?}");
    // До отмеченного момента сдвиг входа ещё ничего не меняет
    let calm = |k: &usize| a.out.times()[*k] < 0.5 * found.from;
    assert!((0..=500).take_while(calm).all(|k| apart(k) < 1e-7), "{found:?}");
    // Замечание остаётся и в следующем окне; отмена его не меняет
    let mut p = a.process;
    let m = p.model().clone();
    let mut parts = p.clone();
    p.resume(&m, &(), &mut ()).unwrap();
    assert_eq!(p.sensitivity().unwrap().from, found.from);
    let stop = Every(300, AtomicUsize::new(0));
    let mut stops = 0;
    while parts.resume(&m, &stop, &mut ()).is_err() {
        stops += 1;
    }
    assert!(stops > 3 && parts.is_complete());
    assert_eq!((parts.sensitivity(), parts.state()), (p.sensitivity(), p.state()));
    // Разность копится через границу окон: двойник продолжает сам себя
    let mut p = Process::new(&m, &grid("0", "0.7", 7), &main_mode()).unwrap();
    p.run(&(), &mut ()).unwrap();
    assert_eq!(p.sensitivity(), None);
    p.resume(&m, &(), &mut ()).unwrap();
    let late = p.sensitivity().unwrap();
    assert!((late.from - found.from).abs() < 0.05, "{late:?} {found:?}");
    // И на редкой сетке, где до первого узла окна проходят сотни шагов
    let runs = [0, 300].map(|every| {
        let mut p = Process::new(&m, &grid("0", "2.5", 1), &main_mode()).unwrap();
        let stop = Every(every.max(1), AtomicUsize::new(0));
        while p.grid().to() != &q("5") || !p.is_complete() {
            let end =
                if every == 0 { p.resume(&m, &(), &mut ()) } else { p.resume(&m, &stop, &mut ()) };
            assert!(end.is_ok() || end == Err(ProcessError::Cancelled));
        }
        (p.sensitivity(), p.state().to_vec())
    });
    assert!(runs[0].0.is_some());
    assert_eq!(runs[0], runs[1]);
    // Переключений больше, чем считает двойник: кривая не проверена, и ответ об этом
    // говорит
    let fast = model(&[LAG, OPEN, (R, 21, &["1/p"]), (N, 10, &["0.00001"]), STEP]);
    let r = ok(&fast, &grid("0", "3", 5), &main_mode());
    let found = r.process.sensitivity().unwrap();
    near(found.from, 0.00001 * 99.5, 1e-9);
    assert_eq!(found.error, None);
    // Проверку можно не заказывать, с интегралами она та же
    for (verify, integrals) in [(false, false), (true, true)] {
        let s = Settings { verify, integrals, outputs: vec![], ..main_mode() };
        let other = ok(&m, &grid("0", "5", 500), &s).process.sensitivity();
        assert_eq!(other.is_some(), verify);
    }
}

/// Схема BUG-004: N — полином пятой степени, u доходит до 6·10⁸. Ошибка шага вырастает
/// за 1,5 с в 10¹⁰ раз.
fn runaway() -> ProcessModel {
    model_nr(&[
        (W, 16, &["0.008", "2.67", "0", "0"]),
        (R, 1, &["-1.71"]),
        (H, 11, &["0.098", "0.28", "1.75", "0.45"]),
        (G, 15, &["0.013", "1.92", "1.64", "0.082"]),
        (N, 7, &["2.54", "-1.68", "0.33", "0", "-1.01"]),
        (InF, 2, &["0.011", "1.75"]),
        (InG, 3, &["2.23", "0", "-0.78", "0.078", "0.052", "0"]),
        (InV, 10, &["-0.56", "2.78", "0"]),
        (InZ, 8, &["-2.37", "0.37"]),
    ])
}

#[test]
fn m_f_016_runaway_polynomial_is_marked() {
    let m = runaway();
    // y в 0,3; 0,6; …; 1,5 с — экстраполяция Грэгга — Булирша — Штёра, 50 знаков
    let want = [
        -2.679_148_716_829_11,
        -1.708_647_935_188_55,
        -0.653_207_405_759_375,
        1.203_939_012_920_12,
        3.841_320_505_695_62,
    ];
    for n in [5, 500, 4000] {
        let r = ok(&m, &grid("0", "1.5", n), &main_mode());
        let error = |i: usize| (r.at((i + 1) * n / 5, Y) - want[i]).abs();
        // Начало верно, в конце неверна уже первая цифра
        assert!(error(0) < 3e-7 && error(4) > 0.1, "{n}: {:e} {:e}", error(0), error(4));
        // Замечание — на всех сетках, и момент в нём верный
        let found = r.process.sensitivity().unwrap();
        assert!((0.3..0.6).contains(&found.from) && found.error.unwrap() > 0.1, "{found:?}");
        // f64 на это не хватает: и при rtol = 10⁻¹⁴ ошибка в сотни раз больше допуска
        assert_eq!(r.process.finer(), None);
    }
    let last = settle(&m, &grid("0", "1.5", 5), &main_mode(), &()).unwrap();
    assert!(last.end.is_ok() && last.process.sensitivity().is_some());
    let options = Options { rtol: 1e-14, atol: 1e-17, ..Options::default() };
    let s = Settings { options, ..main_mode() };
    let y = ok(&m, &grid("0", "1.5", 5), &s).last(Y);
    assert!((1e-5..1e-3).contains(&(y - want[4]).abs()), "{y}");
}

#[test]
fn m_f_016_polynomial_is_counted_again_where_f64_is_enough() {
    // Ошибка вырастает в сотни раз: первый расчёт — 22 E_тр, пересчёт с меньшим
    // допуском укладывается. Ответ — экстраполяция Грэгга — Булирша — Штёра, 45 знаков
    let mut v = variant(&[
        (W, 15, &["0.072", "2.65", "0.086", "0"]),
        (R, 13, &["-1.47", "2.52", "0.06", "0", "1.41"]),
        (H, 16, &["0.062", "1.79", "0", "0"]),
        (G, 1, &["-0.58"]),
        (N, 7, &["2.15", "0.02", "-2.32", "-1.82", "0.009"]),
        (InF, 5, &["20.7", "2.35", "2.53"]),
        (InG, 6, &["0.7", "0.045"]),
        (InV, 1, &["-19.1", "0.073", "2.08", "-2"]),
        (InZ, 6, &["2.15", "0.043"]),
    ]);
    v.set_order(Some(BlockOrder::NR));
    v.random_seed = Some(4_232_984_606);
    let (m, g) = (model_of(&v), grid("0", "1.5", 50));
    let want = 0.739_656_173_653_265;
    let allowed = 100.0 * (1e-9 * 0.74 + 1e-12);
    let first = ok(&m, &g, &main_mode());
    let error = (first.last(Y) - want).abs();
    let found = first.process.sensitivity().unwrap().error.unwrap();
    assert!(error > 20.0 * allowed && (found / error - 1.0).abs() < 0.2, "{error:e} {found:e}");
    let finer = first.process.finer().unwrap();
    assert!((1e-12..1e-10).contains(&finer.rtol), "{finer:?}");
    // atol уменьшен во столько же раз
    near(finer.atol / finer.rtol, 1e-3, 1e-15);
    let r = settle(&m, &g, &main_mode(), &()).unwrap();
    assert_eq!((&r.end, r.process.sensitivity()), (&Ok(()), None));
    let last = r.out.column(Y).last().unwrap();
    near(last, want, 0.5 * allowed);
    // Второму расчёту не хватило шагов: остаётся первый, с замечанием
    let options = Options { max_steps: 700, ..Options::default() };
    let r = settle(&m, &g, &Settings { options, ..main_mode() }, &()).unwrap();
    assert_eq!((&r.end, &r.out), (&Ok(()), &first.out));
    assert!(r.process.sensitivity().is_some());
    // Отмена приходит и во втором расчёте; без проверки второго нет
    let steps = first.process.stats().unwrap().accepted as usize;
    let late = Every(4 * steps, AtomicUsize::new(0));
    assert_eq!(settle(&m, &g, &main_mode(), &late).unwrap_err(), ProcessError::Cancelled);
    let r = settle(&m, &g, &unchecked(), &()).unwrap();
    assert_eq!(r.out, first.out);
}

#[test]
fn m_f_016_fast_pulse_into_a_polynomial_is_checked() {
    // Импульс высотой 19 700 входит в полином пятой степени: скорости порядка 10²⁰
    // быстрее наименьшего шага. Проверке помогает запасной шаг, и кривая верна
    let m = model_nr(&[
        (W, 15, &["2.5", "2.66", "2.73", "0.054"]),
        (R, 19, &["0.088", "0.081"]),
        (H, 1, &["0.28"]),
        (G, 3, &["0.065", "2.12"]),
        (N, 7, &["1.81", "0.067", "0.009", "2.13", "1.5"]),
        (InF, 7, &["0.23", "-0.84", "0.059", "0.3", "0.53"]),
        (InG, 9, &["-197", "0.01", "0.008"]),
        (InV, 4, &["-0.5", "0"]),
        (InZ, 6, &["0", "0.016"]),
    ]);
    let r = ok(&m, &grid("0", "1.5", 50), &main_mode());
    assert_eq!(r.process.sensitivity(), None);
    // y в 0,3; 0,6; …; 1,5 с — экстраполяция Грэгга — Булирша — Штёра, 30 знаков
    let want = [
        145.937_679_356_417,
        44.332_058_900_978_3,
        30.182_884_214_154_6,
        21.194_680_151_161_4,
        15.446_205_579_569_3,
    ];
    let y: Vec<f64> = r.out.column(Y).skip(10).step_by(10).collect();
    for (y, want) in y.iter().zip(want) {
        near(*y, want, 100.0 * 1e-9 * 146.0);
    }
}

/// Контур в общем виде: порядок N → R, если `nr`.
fn plain(cells: &[Cell<'_>], nr: bool) -> ProcessModel {
    if nr { model_nr(cells) } else { model(cells) }
}

/// W = 1/(p + 1), вокруг N — G через чистое запаздывание, H = 0: u кусочно-постоянно.
fn delayed_map(law: Cell<'_>, tau: &str, gain: &str) -> ProcessModel {
    model_nr(&[LAG, OPEN, (G, 20, &[gain, tau]), law, STEP])
}

#[test]
fn m_f_016_every_law_with_thresholds_is_checked() {
    // Осциллятор с ломаной, 74 пересечения порогов: ошибка доходит до 10⁶ E_тр, а
    // проверка прежде ждала сотого пересечения. R-bug007-1
    let law = [
        "-1952", "-2013", "-781", "486.4", "-0.7536", "0", "0.7536", "0", "781", "-520.1", "1952",
        "2541",
    ];
    let m = model_nr(&[
        LAG,
        OPEN,
        (G, 21, &["12.81/(p^2+0.861p)"]),
        (N, 12, &law),
        (InV, 3, &["447.1", "3.563", "0"]),
        (InF, 1, &["0"]),
    ]);
    let r = ok(&m, &grid("0", "30", 40), &main_mode());
    let found = r.process.sensitivity().unwrap();
    near(found.from, 8.2, 0.5);
    assert!(found.error.unwrap() > 1.0, "{found:?}");
    let crossed = |e: &&Event| matches!(e.kind, Kind::Cross(_));
    assert!(r.out.events.iter().filter(crossed).count() < 100);
}

#[test]
fn m_f_016_piecewise_constant_curve_is_checked() {
    // u(t) = N(1 − u(t − τ)): оба расчёта округляют одинаково и без сдвига совпали бы до
    // бита, а верной цифры к концу нет ни одной. y — точная итерация, 400 знаков
    for (law, tau, end, wrong) in [
        ((N, 7, &["0", "1.9"][..]), "0.1", "10", 0.834_15),
        ((N, 7, &["0", "1.7"]), "0.1", "10", 0.704_27),
        ((N, 7, &["0", "1.9"]), "0.125", "10", 0.864_06),
        ((N, 7, &["0", "1.9"]), "0.37", "30", 0.801_11),
    ] {
        let r = ok(&delayed_map(law, tau, "1"), &grid("0", end, 100), &main_mode());
        let found = r.process.sensitivity().unwrap();
        assert!(found.error.unwrap() > 0.01, "{found:?}");
        assert!((r.last(Y) - wrong).abs() > 0.01, "{}", r.last(Y));
    }
    // Та же петля без растяжения: верно, и замечания нет
    let calm = [
        delayed_map((N, 7, &["0", "0.5"]), "0.1", "1"),
        delayed_map((N, 9, &["3", "0.2"]), "0.1", "0.3"),
        delayed_map((N, 10, &["0.25"]), "0.1", "0.4"),
        delayed_map((N, 3, &["1", "0.1"]), "0.1", "0.5"),
    ];
    for m in calm {
        let r = ok(&m, &grid("0", "10", 100), &main_mode());
        assert_eq!(r.process.sensitivity(), None, "{:?}", m.nonlinearity());
    }
}

#[test]
fn m_f_016_nudge_and_a_relay_at_its_threshold() {
    // Вход реле стоит ровно на пороге. Сдвигаются только запаздывающие сигналы, поэтому
    // без них покой остаётся покоем: порог 0,5 — половина кванта, 0,1001 = a + δ
    let rest = |law: Cell<'_>, f: &str, g: Cell<'_>| {
        let m = model_nr(&[LAG, OPEN, g, law, (InF, 1, &[f])]);
        let r = ok(&m, &grid("0", "10", 100), &main_mode());
        assert!(r.process.sensitivity().is_none(), "{f}");
        r.last(U)
    };
    let none = (G, 1, &["0"][..]);
    assert_eq!(rest((N, 10, &["1"]), "0.5", none), 1.0);
    assert_eq!(rest((N, 3, &["-1", "0.1"]), "0.1001", none), -1.0);
    // Запаздывающий ноль сдвигать нечем
    assert_eq!(rest((N, 3, &["-1", "0.6"]), "0.6001", (G, 20, &["0", "0.1"])), -1.0);
    // Здесь на пороге держит сам запаздывающий сигнал: 1 − 0,5·u = 0,5. Сдвиг меньше
    // погрешности записи, поэтому оба расчёта видят один и тот же порог (BUG-012)
    assert_eq!(rest((N, 10, &["1"]), "1", (G, 20, &["0.5", "0.1"])), 1.0);
}

/// BUG-012: вход квантователя встал на половину ступени 0,1. Ответ даёт закон — половина
/// от нуля, — а не двоичная запись 0,15 или 0,1 + 0,25.
#[test]
fn m_f_009_input_stands_at_half_a_quantum() {
    let u = |r: &str, inputs: &[Cell<'_>], s: &Settings| {
        let mut cells = vec![LAG, OPEN, (R, 1, std::slice::from_ref(&r)), (N, 10, &["0.1"])];
        cells.extend(inputs);
        ok(&model(&cells), &grid("0", "5", 50), s).last(U)
    };
    for s in [main_mode(), compat()] {
        for (f, want) in [("0.15", 0.2), ("0.25", 0.3), ("0.35", 0.4), ("-0.15", -0.2)] {
            near(u("1", &[(InF, 1, &[f])], &s), want, 1e-15);
        }
        near(u("0.7", &[(InF, 1, &["0.5"])], &s), 0.4, 1e-15);
        // Слагаемые гасят друг друга: погрешность — от них, а не от разности
        near(u("1", &[(InF, 1, &["100.35"]), (InV, 1, &["-100"])], &s), 0.4, 1e-15);
        // Ступень приходит на порог посреди окна
        near(u("1", &[(InF, 1, &["0.45"]), (InV, 6, &["-0.3", "1"])], &s), 0.2, 1e-15);
    }
    // Вход дошёл до порога сам и встал на нём: два линейных воздействия
    let ramps = [(InF, 7, &["0.1", "0"][..]), (InV, 7, &["-0.1", "1.5"])];
    near(u("1", &ramps, &main_mode()), 0.2, 1e-15);
    // С порога вход уходит обратно: ступень снимается сразу
    let m = model(&[LAG, OPEN, (N, 10, &["0.1"]), (InF, 1, &["0.15"]), (InV, 1, &["0", "-0.01"])]);
    let r = ok(&m, &grid("0", "5", 50), &main_mode());
    assert_eq!((r.at(0, U), r.at(1, U)), (0.2, 0.1));
    // К порогу 0,25 вход только стремится: лишней ступени нет
    let m = model(&[LAG, OPEN, (R, 3, &["1", "1"]), (N, 10, &["0.1"]), (InF, 1, &["0.25"])]);
    near(ok(&m, &grid("0", "60", 60), &main_mode()).last(U), 0.2, 1e-15);
}

/// R-imp009-1: вход реле с памятью стоял на пороге, и в память он уходит порогом, а не
/// числом рядом с ним. Иначе следующий скачок переключил бы реле не туда.
#[test]
fn m_f_009_input_remembered_at_the_threshold() {
    let lag = (W, 21, &["1/(0.5p+1)"][..]);
    let fed = (G, 20, &["1", "0.7"][..]);
    // Тип 4, a − δ = 0,1998, a + δ = 0,2: вход 0,2 — ещё полоса. В 0,7 с он уходит
    // внутрь, и снаружи до этого не был: u остаётся 0,3
    let m = model(&[lag, OPEN, fed, (N, 4, &["0.3", "0.1999"]), (InF, 1, &["0.2"])]);
    for s in [main_mode(), compat()] {
        let r = ok(&m, &grid("0", "6", 600), &s);
        assert!(r.out.column(U).all(|u| (u - 0.3).abs() < 1e-15));
        near(r.last(Y), 0.3, 2e-6);
    }
    // Тип 6, b + δ = 0,4: прежний вход −0,4 стоит в полосе, а не за ней
    let m = model_nr(&[
        lag,
        OPEN,
        fed,
        (N, 6, &["0.2", "0.2999", "0.3999"]),
        (InF, 1, &["-0.4"]),
        (InV, 6, &["-0.03", "3.7"]),
    ]);
    let [own, old] = [main_mode(), compat()].map(|s| ok(&m, &grid("0", "6", 600), &s));
    for (a, b) in own.out.column(U).zip(old.out.column(U)).skip(1) {
        near(a, b, 1e-12);
    }
    // Тип 4 стоял на внутреннем пороге 0,2999 и сразу пошёл внутрь: снаружи он был, и
    // выход меняет знак — какой бы стороной ни легла запись суммы
    for k in 1..=8 {
        let (start, until) = (format!("{:.4}", 0.2999 + 0.1 * f64::from(k)), k.to_string());
        let m = model(&[
            lag,
            OPEN,
            (N, 4, &["1", "0.3"]),
            (InF, 4, &[&until, "0.5"]),
            (InV, 1, &[&start, "-0.1"]),
        ]);
        let r = ok(&m, &grid("0", "10", 1000), &main_mode());
        let at = |t: i32| r.at((100 * t) as usize, U);
        assert_eq!((r.at(100 * k as usize - 1, U), r.at(100 * k as usize + 1, U)), (1.0, -1.0));
        assert!((k + 1..=10).all(|t| at(t) == -1.0), "{k}");
    }
}

#[test]
fn m_f_016_check_gets_three_times_the_steps() {
    // Проверке дают втрое больше шагов, чем сделал расчёт, и ещё десять тысяч. На
    // обычных схемах этого хватает с запасом
    let m = model(&[
        (W, 21, &["2.5/((0.7p+1)*(0.2p+1))"]),
        (H, 20, &["1", "0.4"]),
        (N, 3, &["1", "0.1"]),
        (InF, 1, &["0.2"]),
    ]);
    for n in [1, 100, 5000] {
        let r = ok(&m, &grid("0", "50", n), &main_mode());
        assert_eq!(r.process.sensitivity(), None);
        assert!(r.out.events.len() > 50);
    }
}

#[test]
fn m_f_016_curve_after_a_coarse_step_is_checked() {
    // Местная связь через запаздывание вокруг звеньев без инерции: фронт u на каждом
    // обороте круче, но пересечений порогов — десятки. Запасной шаг фронт проходит, и
    // второй расчёт — тоже: кривая верна
    let m = plain(
        &[
            (W, 21, &["1.1935/((2.2849p+1)*(0.0465p+1))"]),
            (R, 1, &["4.675"]),
            (G, 20, &["0.615", "0.1121"]),
            (N, 2, &["1.008", "0.437", "0.937", "0.1"]),
            (InF, 1, &["0.539"]),
            (InV, 3, &["0.3", "2"]),
        ],
        true,
    );
    let r = ok(&m, &grid("0", "2", 50), &main_mode());
    assert_eq!((r.process.sensitivity(), r.process.finer()), (None, None));
    assert!(r.process.stats().unwrap().coarse > 0);
    // Проверка не заказана — замечания нет, кривая та же
    let free = ok(&m, &grid("0", "2", 50), &unchecked());
    assert_eq!((free.process.sensitivity(), &free.out), (None, &r.out));
}

/// Схема BUG-007: W = 0, вся работа — в местной связи через запаздывание 0,68 с. За
/// каждый его период сигнал возводится примерно в пятую степень.
fn fifth_power_echo() -> ProcessModel {
    model_nr(&[
        (W, 9, &["0", "0.12", "0", "0", "0.005"]),
        (R, 3, &["-1", "0.34"]),
        (H, 7, &["1.17", "0.016", "2.97", "2.27"]),
        (G, 20, &["-1.85", "0.68"]),
        (N, 7, &["0", "0.71", "-1.22", "-1.28", "0.018"]),
        (InF, 9, &["-2.31", "0.41", "2.47"]),
        (InG, 6, &["-1.54", "0"]),
        (InV, 2, &["0.015", "-0.89"]),
        (InZ, 1, &["0", "-2.53", "-0.39", "0"]),
    ])
}

#[test]
fn bug_007_result_does_not_depend_on_the_grid() {
    // В 0,68 и 1,36 с выход R проходит через ноль со скоростью до 10⁶¹. Счёт вставал
    // там в зависимости от сетки, а при пяти интервалах говорил «переполнение».
    // Решение конечно. u — ряды Тейлора по периодам запаздывания, 45 знаков
    let want: [(usize, f64); 5] = [
        (1, -16_562_032_892.669_586),
        (2, -6_852_558_355.141_656),
        (3, 4.406_690_794_240_228e51),
        (4, 1.981_811_019_685_877e51),
        (5, -1.548_092_744_620_583e257),
    ];
    let m = fifth_power_echo();
    for n in [5, 50, 500, 2000, 4000] {
        let r = ok(&m, &grid("0", "1.5", n), &main_mode());
        assert_eq!(r.process.sensitivity(), None, "{n}");
        assert!(r.process.stats().unwrap().coarse > 0, "{n}");
        assert!(r.out.column(Y).all(|y| y == -1.54));
        let u: Vec<f64> = r.out.column(U).step_by(n / 5).collect();
        let mut top = 3.7e10_f64;
        for (i, want) in want {
            top = top.max(want.abs());
            assert!((u[i] - want).abs() <= 100.0 * 1e-9 * top, "{n} {i}: {} {want}", u[i]);
        }
    }
}

#[test]
fn bug_007_growing_loop_with_a_dead_zone_is_finished() {
    // Обычный неустойчивый контур: две инерции, запаздывание в H, зона
    // нечувствительности. Когда размах доходит до 10⁶, зона проходится за 10⁻⁸ с, и
    // поиск события упирался в округление времени: отказ в 8,84 с. y — РК4 с шагом
    // τ/256000, своя программа
    let m = model_nr(&[
        (W, 21, &["6.5505/((0.4530p+1)*(0.2812p+1))"]),
        (R, 1, &["1.068"]),
        (H, 20, &["1", "1.1290"]),
        (N, 9, &["3.444", "0.061"]),
        (InF, 1, &["1.261"]),
    ]);
    let want: [(usize, f64); 6] = [
        (2, -125.340_243_985_317),
        (4, 4_984.246_776_596_457),
        (6, -62_359.593_697_294),
        (8, -3_506_982.276_589_16),
        (9, -18_283_194.282_643_3),
        (10, 219_234_781.755_892),
    ];
    for n in [10, 50, 2000] {
        let r = ok(&m, &grid("0", "10", n), &main_mode());
        assert_eq!(r.process.sensitivity(), None, "{n}");
        assert!(r.process.stats().unwrap().coarse > 0, "{n}");
        let y: Vec<f64> = r.out.column(Y).step_by(n / 10).collect();
        let mut top = 0.0_f64;
        for (i, want) in want {
            top = top.max(want.abs());
            assert!((y[i] - want).abs() <= 100.0 * 1e-9 * top, "{n} {i}: {} {want}", y[i]);
        }
    }
}

#[test]
fn bug_007_growing_loop_is_finished_with_the_integrals() {
    // Интегралы добавляют к событиям нули ошибки, и укороченный шаг длится десяток
    // единиц времени. Отказ был в 2,335 с. R-bug007-2
    let m = model_nr(&[
        (W, 21, &["7.027/((0.126p+1)*(1.45p+1))"]),
        (R, 1, &["3.695"]),
        (H, 20, &["1", "0.239"]),
        (N, 9, &["5.497", "0.794"]),
        (InF, 1, &["1.868"]),
    ]);
    let run = |integrals, n| ok(&m, &grid("0", "5", n), &Settings { integrals, ..main_mode() });
    let want = run(false, 50);
    for n in [5, 50, 2000] {
        let r = run(true, n);
        assert_eq!(r.process.sensitivity(), None);
        assert!((r.last(Y) / want.last(Y) - 1.0).abs() < 1e-7, "{n}");
        let (first, second) = r.process.integrals().unwrap().unwrap();
        assert!(first > 0.0 && second > first);
    }
}

#[test]
fn m_f_016_fast_bounded_answer_is_not_an_overflow() {
    // Постоянная времени короче разрешения времени: y не больше 10. Шаг по ней возможен,
    // только пока она не короче его самого, и до конца окна шагов не хватит.
    // R-bug007-4
    let options = Options { max_steps: 20_000, ..Options::default() };
    for (t, want) in [
        ("0.00000000000001", Halt::StepBudget),
        ("0.000000000000001", Halt::StepAccuracy),
        ("0.0000000000000001", Halt::StepAccuracy),
    ] {
        let w = format!("10/({t}p+1)");
        for law in [(N, 1, &[][..]), (N, 8, &["1", "5"])] {
            let m = model(&[(W, 21, &[&w]), OPEN, law, STEP]);
            let r = run(&m, &grid("0", "1", 10), &Settings { options, ..unchecked() });
            assert_eq!(halted(&r.end), Some(want), "{t}");
        }
    }
}

#[test]
fn m_f_016_switch_limit_has_its_own_reason() {
    // Обычное реле, а не квантователь: переключений больше полумиллиона. R-bug007-7
    let m = model(&[(W, 21, &["100/(p+1)"]), (N, 3, &["1", "0.001"]), (InF, 1, &["0"])]);
    // Узел один, в нуле, а кривая посчитана до отказа: «не проверена» сказано и о ней
    let r = run(&m, &grid("0", "50", 1), &main_mode());
    let Err(ProcessError::Halted { halt: Halt::Switches, at }) = r.end else {
        panic!("{:?}", r.end)
    };
    near(at, 11.0, 0.5);
    let found = r.process.sensitivity().unwrap();
    assert!(found.error.is_none() && found.from < 0.1, "{found:?}");
}

#[test]
fn bug_007_bounded_local_loop_is_finished() {
    // y не больше единицы, а счёт вставал в 1,57 с: фронты u в местной связи короче
    // 10⁻⁹ с. y — РК4 с шагом τ/200000, своя программа
    let m = model(&[
        (W, 21, &["1.3848/((0.6216p+1)*(0.0472p+1))"]),
        (R, 1, &["2.614"]),
        (G, 20, &["0.440", "0.1063"]),
        (N, 2, &["1.410", "0.131", "0.631", "0.1"]),
        (InF, 1, &["1.419"]),
        (InV, 3, &["0.3", "2"]),
    ]);
    let want = [(3, 0.837_875_39), (4, 0.834_783_57), (5, 0.756_479_87), (6, 0.764_912_72)];
    for n in [6, 30, 600] {
        let r = ok(&m, &grid("0", "3", n), &main_mode());
        assert_eq!(r.process.sensitivity(), None, "{n}");
        assert!(r.process.stats().unwrap().coarse > 0, "{n}");
        let y: Vec<f64> = r.out.column(Y).step_by(n / 6).collect();
        for (i, want) in want {
            near(y[i], want, 1e-7);
        }
    }
}

#[test]
fn m_f_013_without_coarse_steps_the_bits_are_old() {
    // Запасной шаг начинается там, где раньше был отказ. Схемы, которым он не
    // понадобился, обязаны считаться до бита как прежде: след снят кодом f64154f
    let mut seed = 5_u64;
    let mut draw = |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let (mut trace, mut coarse) = (0xCBF2_9CE4_8422_2325_u64, 0);
    for _ in 0..200 {
        let mut milli = |low, high| format!("{:.3}", (low + draw(high - low)) as f64 / 1000.0);
        let w = format!("{}/(({}p+1)*({}p+1))", milli(300, 9000), milli(20, 2000), milli(20, 2000));
        let (gain, tau, input) = (milli(300, 4000), milli(20, 1500), milli(500, 2000));
        let (k, a) = (milli(500, 5000), milli(50, 800));
        let kind = [8, 9, 9, 3][draw(4) as usize];
        let m = plain(
            &[
                (W, 21, &[&w]),
                (R, 1, &[&gain]),
                (H, 20, &["1", &tau]),
                (N, kind, &[&k, &a]),
                (InF, 1, &[&input]),
            ],
            draw(2) == 0,
        );
        let r = run(&m, &grid("0", "10", 40), &unchecked());
        if r.process.stats().unwrap().coarse > 0 {
            coarse += 1;
            continue;
        }
        assert_eq!(r.end, Ok(()));
        for x in r.out.column(Y).chain(r.out.column(U)).chain(r.out.events.iter().map(|e| e.t)) {
            trace = (trace ^ x.to_bits()).wrapping_mul(0x0100_0000_01B3).rotate_left(5);
        }
    }
    assert_eq!((coarse, trace), (25, 2_859_321_423_969_382_559));
}

#[test]
fn m_f_016_studies_say_that_the_curve_is_sensitive() {
    // Портрет: нулевая траектория — та же кривая
    let p = portrait(&runaway(), &grid("0", "1.5", 50), &main_mode(), &()).unwrap();
    assert!(p.tracks[0].sensitivity.unwrap().error.unwrap() > 0.1);
    // Переходная: своя схема, вход полинома — порядка единицы
    let study = |max_steps| {
        let m = model(&[
            (W, 5, &["1.23", "0", "1.36", "1.82", "0.068"]),
            (R, 1, &["-0.64"]),
            (H, 10, &["0", "0.022", "0.032", "0.021", "0.064"]),
            (G, 4, &["2.87", "0", "0.16", "2.06", "1.2"]),
            (N, 7, &["0.069", "0", "-954", "2295", "-1798200"]),
        ]);
        let options = Options { max_steps, ..Options::default() };
        let s = Settings { options, ..main_mode() };
        step_response(&m, &grid("0", "1.5", 50), &s, &()).unwrap().sensitivity
    };
    // Пересчёт укладывается в допуск, а без шагов на него остаётся замечание
    assert_eq!(study(Options::default().max_steps), None);
    assert!(study(20_000).unwrap().error.unwrap() > 1e-4);
}

/// Осциллятор с кубической силой: слабое затухание, гармоническое v. Ошибка в нём
/// растёт сама, y остаётся порядка единицы. `late` — что случится в конце.
fn oscillator(delay: bool, law: &[&str], late: Cell<'_>) -> ProcessModel {
    let w = if delay { "exp(-0.0005p)/(p+1)" } else { "1/(p+1)" };
    let force = (InV, 3, &["0.5", "3.6", "0"][..]);
    model_nr(&[(W, 21, &[w]), OPEN, (G, 21, &["9/(p^2+0.9p)"]), (N, 7, law), force, late])
}

#[test]
fn m_f_016_late_growth_does_not_hide_an_early_error() {
    // В 40 с y вырастает в тысячи раз или уходит в бесконечность. Допуск по |y| всего
    // окна вырос бы вместе с ним, и ошибка до 40 с осталась бы без замечания
    let cubic = &["-1", "0", "1"][..];
    let weak = &["-1", "0", "1", "0", "-0.00000001"][..];
    let calm = oscillator(false, cubic, (InF, 1, &["0"]));
    let want = ok(&calm, &grid("0", "39.5", 79), &main_mode());
    let found = want.process.sensitivity().unwrap();
    assert!((8.0..10.0).contains(&found.from), "{found:?}");
    for (law, late, end, halt) in [
        (weak, (InF, 6, &["20000", "40"][..]), "45", Some(Halt::Overflow)),
        (cubic, (InF, 6, &["300", "40"]), "41", None),
        (cubic, (InF, 9, &["300", "0.05", "40"]), "41", None),
    ] {
        let r = run(&oscillator(false, law, late), &grid("0", end, 450), &main_mode());
        assert_eq!(halted(&r.end), halt);
        let late = r.process.sensitivity().unwrap();
        // Моменты сравнения у окон свои
        assert!((late.from - found.from).abs() < 0.5 && late.error.unwrap() > 1e-3, "{late:?}");
        // К концу неверна первая цифра: пересчёту f64 не хватит
        assert_eq!(r.process.finer(), None, "{late:?}");
    }
}

#[test]
fn m_f_016_last_node_before_infinity_is_compared() {
    // Полином пятой степени, уход в бесконечность в 0,930014 с. Последний равномерный
    // момент сравнения — 0,926 с, а в узле 0,93 с y неверен уже в пятой цифре: 92 E_тр.
    // Прежде об этом молчали (R-bug007-12, poly_2#188)
    let m = model_nr(&[
        (W, 21, &["0.149/(0.875p+1)"]),
        (R, 21, &["-0.104/(0.505521p^2+1)"]),
        (H, 21, &["-2.79/(5.8564p^2+1.21p+1)"]),
        (G, 21, &["0.282/(2.6244p^2+1)"]),
        (N, 7, &["0", "0", "-0.324", "0", "-0.394"]),
        (InF, 8, &["14.6", "0.7521"]),
        (InZ, 7, &["2.55", "0.8492"]),
    ]);
    let r = run(&m, &grid("0", "1.5", 50), &main_mode());
    assert_eq!(halted(&r.end), Some(Halt::Overflow));
    assert_eq!(r.out.times().last(), Some(&0.93));
    let found = r.process.sensitivity().unwrap();
    let y = r.last(Y).abs();
    assert_eq!(found.from, 0.93);
    assert!((5e-6..1e-4).contains(&(found.error.unwrap() / y)), "{found:?} {y:e}");
    // Проверку прервали на полпути: сравнение то же
    let mut parts = Process::new(&m, &grid("0", "1.5", 50), &main_mode()).unwrap();
    let mut stops = 0;
    let end = loop {
        stops += 1;
        let end = parts.run(&Every(stops, AtomicUsize::new(0)), &mut ());
        if end != Err(ProcessError::Cancelled) {
            break end;
        }
    };
    assert_eq!((end, parts.sensitivity()), (r.end, Some(found)));
    assert!(stops > 10, "{stops}");
    // Готовая часть кончается раньше — и говорить не о чем
    let r = run(&m, &grid("0", "1.5", 15), &main_mode());
    assert_eq!((r.out.times().last(), r.process.sensitivity()), (Some(&0.9), None));
}

#[test]
fn m_f_016_check_is_finer_where_a_delay_holds_the_step() {
    // Шаг держит запаздывание 0,014 с, а не допуск. С тем же наибольшим шагом второй
    // расчёт повторял ту же ошибку и разности не видел: 1,4·10⁻⁵ размаха молча. Ответ —
    // тот же расчёт с допусками в 10⁴ раз строже
    let law = [
        "-337100000",
        "-376100000",
        "-134800000",
        "73970000",
        "-0.9512",
        "0",
        "0.9512",
        "0",
        "134800000",
        "-70090000",
        "337100000",
        "363500000",
    ];
    let m = model_nr(&[
        (W, 21, &["8.846/(p^2+0.5908p)"]),
        (H, 20, &["1", "0.014"]),
        (N, 12, &law),
        (InV, 3, &["101100000", "3.431", "0"]),
        (InF, 1, &["0"]),
    ]);
    let g = grid("0", "30", 40);
    let r = ok(&m, &g, &main_mode());
    let options = Options { rtol: 1e-13, atol: 1e-16, ..Options::default() };
    let want = ok(&m, &g, &Settings { options, ..unchecked() });
    let apart = r.out.column(Y).zip(want.out.column(Y)).map(|(a, b)| (a - b).abs());
    let error = apart.fold(0.0, f64::max);
    let found = r.process.sensitivity().unwrap().error.unwrap();
    assert!(error > 3000.0 && (found / error - 1.0).abs() < 0.3, "{found:e} {error:e}");
    assert!(r.process.stats().unwrap().capped > 1000);
}

#[test]
fn m_f_016_invisible_difference_is_not_mentioned() {
    // Автоколебания около порога, 988 переключений: расчёты расходятся на 1,9·10⁻⁷ при
    // |y| порядка единицы. В пяти цифрах этого не видно (R-bug007-8, C_1#31)
    let m = model(&[
        (W, 21, &["11.187/(p^2-0.222p)"]),
        (R, 21, &["(0.587p+1)/(0.096p+1)"]),
        (N, 6, &["1.234", "0.07", "0.856"]),
        (InF, 3, &["-0.819", "2.187", "0"]),
    ]);
    let r = ok(&m, &grid("0", "20", 40), &main_mode());
    assert_eq!(r.process.sensitivity(), None);
    // Из допуска кривая вышла: таблицы посчитают её заново
    assert!(r.process.finer().is_some());
    assert!(r.out.events.iter().filter(|e| e.counted).count() > 900);
}

#[test]
fn m_f_016_finer_tolerance_is_useless_when_a_delay_holds_the_step() {
    // Запаздывание 0,5 мс держит шаг: ошибка — от округления, и меньший допуск даёт тот
    // же расчёт. Замечание остаётся, второго счёта нет
    let m = oscillator(true, &["-1", "0", "1"], (InF, 1, &["0"]));
    let r = ok(&m, &grid("0", "70", 70), &main_mode());
    assert!(r.process.sensitivity().unwrap().error.is_some());
    assert_eq!(r.process.finer(), None);
}

#[test]
fn m_f_016_growth_in_a_later_window_raises_the_tolerance() {
    // y = 0 до 6 с, потом 1000·(1 − cos): в третьем окне y проходит через ноль, а ошибка
    // остаётся порядка 10⁻⁹ от размаха. Допуск — по размаху, замечания нет
    let m = model(&[
        (W, 21, &["1/(p^2+1)"]),
        OPEN,
        (N, 7, &["1", "0.000000001"]),
        (InF, 6, &["1000", "6"]),
    ]);
    let mut p = Process::new(&m, &grid("0", "5", 5), &main_mode()).unwrap();
    let mut out = Trajectory::new();
    p.run(&(), &mut out).unwrap();
    for _ in 0..2 {
        p.resume(&m, &(), &mut out).unwrap();
    }
    assert!(out.column(Y).any(|y| y > 1900.0) && p.grid().to() == &q("15"));
    assert_eq!(p.sensitivity(), None);
}

#[test]
fn m_f_016_check_of_a_polynomial_survives_a_stop_and_a_new_window() {
    let m = runaway();
    // До 0,3 с кривая верна, расхождение приходит во втором окне
    let start = || Process::new(&m, &grid("0", "0.3", 5), &main_mode()).unwrap();
    let mut whole = start();
    whole.run(&(), &mut ()).unwrap();
    assert_eq!(whole.sensitivity(), None);
    whole.resume(&m, &(), &mut ()).unwrap();
    whole.resume(&m, &(), &mut ()).unwrap();
    let found = whole.sensitivity().unwrap();
    assert!((0.3..0.6).contains(&found.from), "{found:?}");
    let (mut parts, stop) = (start(), Every(300, AtomicUsize::new(0)));
    let mut stops = 0;
    while parts.grid() != whole.grid() || !parts.is_complete() {
        stops += u32::from(parts.resume(&m, &stop, &mut ()).is_err());
    }
    assert!(stops > 3, "{stops}");
    assert_eq!((parts.sensitivity(), parts.state()), (whole.sensitivity(), whole.state()));
    // Не заказана — не проверяется; линейному члену проверка не нужна
    let r = ok(&m, &grid("0", "1.5", 5), &unchecked());
    assert_eq!((r.process.sensitivity(), r.process.finer()), (None, None));
}

#[test]
fn m_f_010_rounding_of_large_inputs_is_reported() {
    // Σ ≈ 2A: при A = 10⁸ округление ещё в допуске, при 10¹⁰ — нет, и y верен
    // только до 4u·Σ
    let lag = (W, 21, &["exp(-0.5p)/(0.05p+1)"][..]);
    let wave = (InV, 3, &["1", "9", "0"][..]);
    let want = ok(&model(&[lag, wave, STEP]), &grid("0", "5", 20), &main_mode());
    assert_eq!(want.process.rounding_error(), None);
    for (a, f, marked) in [("100000000", "100000001", false), ("10000000000", "10000000001", true)]
    {
        for integrals in [false, true] {
            let m = model(&[lag, wave, (InF, 1, &[f]), (InZ, 1, &[a])]);
            let r = ok(&m, &grid("0", "5", 20), &Settings { integrals, ..main_mode() });
            let error = r.process.rounding_error();
            assert_eq!(error.is_some(), marked);
            let limit = error.unwrap_or(2e-7);
            if marked {
                near(limit, 2.0 * f64::EPSILON * 2e10, 1e-8);
            }
            for k in 0..=20 {
                near(r.at(k, Y), want.at(k, Y), limit);
            }
        }
    }
    // Не вычитание: y велик сам, импульс короток, v гасит звено W, z — звено H
    for cells in [
        vec![LAG, OPEN, (InF, 1, &["10000000000"][..])],
        vec![LAG, OPEN, (InF, 9, &["1", "1e-10", "0.5"])],
        vec![(W, 21, &["0.0000000001/(p+1)"]), (InV, 1, &["10000000000"]), STEP],
        vec![LAG, OPEN, STEP, (InZ, 1, &["10000000000"])],
    ] {
        let r = ok(&model(&cells), &grid("0", "1", 10), &main_mode());
        assert_eq!(r.process.rounding_error(), None);
    }
    let m = model(&[lag, (InF, 1, &["10000000001"]), (InZ, 1, &["10000000000"])]);
    assert_eq!(ok(&m, &grid("0", "1", 100), &compat()).process.rounding_error(), None);
}

#[test]
fn m_f_013_finite_time_blow_up_has_one_reason() {
    // y′ = y³ + … уходит в бесконечность за конечное время: «переполнение», на какой
    // бы сетке ни считали
    let m = model(&[(W, 21, &["1/p"]), (H, 1, &["-1"]), (N, 7, &["1", "0", "1"]), STEP]);
    for n in [5, 7, 50, 77, 500, 777, 2000, 3999] {
        let r = run(&m, &grid("0", "5", n), &main_mode());
        assert_eq!(halted(&r.end), Some(Halt::Overflow), "{n}");
        // Проверочный расчёт уходит в бесконечность там же: замечания нет
        assert_eq!(r.process.sensitivity(), None, "{n}");
    }
}

#[test]
fn m_f_016_sliding_is_refused() {
    // Квантователь в быстрой петле: скольжение по границе кванта
    let m = model(&[LAG, (N, 10, &["1"]), (InF, 1, &["0.7"])]);
    let r = run(&m, &grid("0", "10", 2000), &main_mode());
    assert_eq!(halted(&r.end), Some(Halt::Sliding));
    let e = r.end.clone().unwrap_err();
    // Готовая часть остаётся и верна до скольжения: y = 1 − e⁻ᵗ, порог 0,2
    let n = r.out.times().len();
    assert!(n > 40, "{n}");
    near(r.at(40, Y), 1.0 - tay4_core::math::exp(-0.2), 1e-9);
    // Повторный вызов — та же причина
    let mut p = r.process;
    assert_eq!(p.run(&(), &mut ()), Err(e));
    assert!(!p.is_complete());
}

/// Схемы с запаздыванием и прямым проходом в G и H, фронты кратны 0,01 с.
fn crossed(n: (u8, &'static [&'static str]), i: usize) -> Vec<Cell<'static>> {
    let inputs: [[Cell<'static>; 4]; 3] = [
        [
            (InF, 8, &["1.3", "0.8"]),
            (InG, 6, &["0.4", "0.9"]),
            (InV, 3, &["0.5", "4", "0.3"]),
            (InZ, 7, &["0.6", "0.35"]),
        ],
        [
            (InF, 1, &["1.5", "-1", "0.6", "1.2"]),
            (InG, 2, &["0.7", "3"]),
            (InV, 9, &["0.2", "0.15", "0.62"]),
            (InZ, 10, &["0.3", "0.23", "7"]),
        ],
        [
            (InF, 5, &["1", "2"]),
            (InG, 3, &["0.3", "5", "1"]),
            (InV, 4, &["0.44", "-0.9"]),
            (InZ, 2, &["-0.8", "2"]),
        ],
    ];
    let mut cells = vec![
        (W, 21, &["(0.3p+0.9)exp(-0.07p)/(0.4p^2+0.9p+1)"][..]),
        (R, 21, &["(0.15p+1.4)/(0.3p+1)"]),
        (H, 21, &["(0.5p+0.7)exp(-0.11p)/(0.4p+1)"]),
        (G, 21, &["(0.2p-0.3)exp(-0.05p)/(0.25p+1)"]),
        (N, n.0, n.1),
    ];
    cells.extend(inputs[i % 3]);
    cells
}

#[test]
fn both_modes_agree_on_every_nonlinearity() {
    // РК4 узнаёт о переключении в узле: ошибка — порядка шага. У непрерывных
    // законов она меньше на порядки
    let laws: [(u8, &[&str], f64); 13] = [
        (1, &[], 1e-5),
        (2, &["1.2", "0.3", "0.7", "30"], 1e-5),
        (2, &["1.2", "0.3", "0.3", "30"], 1e-3),
        (3, &["-1", "0.25"], 1e-3),
        (5, &["1.1", "0.2", "0.5"], 1e-3),
        // При b = 0,5 вход касается порога: ответ РК4 зависит от шага
        (6, &["1.1", "0.2", "0.4"], 1e-3),
        (7, &["0.9", "0.1", "-0.05"], 1e-5),
        (8, &["-1.7", "0.8"], 1e-5),
        (9, &["1.6", "0.25"], 1e-5),
        (10, &["0.3"], 1e-3),
        (11, &["1.6", "0.2", "0.1"], 1e-5),
        (11, &["-0.7", "0.15", "0"], 1e-5),
        (12, &["-1", "0.4", "0", "-0.2", "0.5", "0.9", "2", "1"], 1e-5),
    ];
    for (i, (kind, params, tolerance)) in laws.into_iter().enumerate() {
        for inputs in 0..3 {
            let cells = crossed((kind, params), inputs);
            let m = if (i + inputs) % 2 == 0 { model(&cells) } else { model_nr(&cells) };
            let coarse = ok(&m, &grid("0", "2", 20), &main_mode());
            let fine = [4000, 8000].map(|n| ok(&m, &grid("0", "2", n), &compat()));
            for k in 0..=20 {
                // Полусумма истории даёт второй порядок: экстраполяция Ричардсона
                let [far, close] = [0, 1].map(|j| fine[j].at((200 << j) * k, Y));
                let (a, b) = (coarse.at(k, Y), close + (close - far) / 3.0);
                assert!((a - b).abs() < tolerance, "тип {kind}, входы {inputs}, {k}: {a} {b}");
            }
            // От сетки выдачи ответ не зависит
            let dense = ok(&m, &grid("0", "2", 1000), &main_mode());
            near(dense.last(Y), coarse.last(Y), 1e-8);
        }
    }
}

#[test]
fn m_f_013_settled_exponent_does_not_limit_the_step() {
    // 1 − e^(−bt), b = 10⁵: четверть «периода» — 16 мкс, но после 0,4 мс вход
    // постоянен
    let m = model(&[LAG, OPEN, (InF, 2, &["1", "100000"])]);
    let r = ok(&m, &grid("0", "1", 10), &main_mode());
    let steps = r.process.stats().unwrap().accepted;
    assert!((25..200).contains(&steps), "{steps}");
    // y = 1 − (b·e⁻ᵗ − e^(−bt))/(b − 1)
    let e = tay4_core::math::exp(-1.0);
    near(r.last(Y), 1.0 - 1e5 * e / 99_999.0, 1e-10);
}

// ---------------------------------------------------------------- интегралы

#[test]
fn m_f_017_integrals() {
    let two = |cells: &[Cell<'_>], t: &str, s: Settings| {
        let s = Settings { integrals: true, ..s };
        ok(&model(cells), &grid("0", t, 2000), &s).process.integrals().unwrap().unwrap()
    };
    // e = e⁻ᵗ, T = 3
    let (i1, i2) = two(&[INTEGRATOR, STEP], "3", main_mode());
    near(i1, 0.950_212_931_632_136, 1e-9);
    near(i2, 0.498_760_623_911_667, 1e-9);
    let (i1, i2) = two(&[INTEGRATOR, STEP], "3", compat());
    near(i1, 0.949_500_450_098_36, 2e-13);
    near(i2, 0.498_012_857_046_23, 2e-13);
    // С добавкой g = 0,3 к выходу: e = 0,7e⁻ᵗ
    let (i1, i2) = two(&[INTEGRATOR, STEP, (InG, 1, &["0.3"])], "3", main_mode());
    near(i1, 0.7 * 0.950_212_931_632_136, 1e-9);
    near(i2, 0.49 * 0.498_760_623_911_667, 1e-9);
    // М-G-007: S1, S3, S5
    for (w, t, a, b) in [
        ("1/(p(p+1))", "6", 1.645_474_942_573_240_6, 0.998_816_261_849_035_9),
        ("1/(p(p+1)(0.5p+1))", "12.5", 3.020_251_414_642_328_4, 1.622_675_591_343_570_9),
        ("4/(p(p+0.4))", "15", 3.064_848_931_489_869_7, 1.296_960_212_635_911_5),
    ] {
        let (i1, i2) = two(&[(W, 21, &[w]), STEP], t, main_mode());
        near(i1 / a, 1.0, 1e-10);
        near(i2 / b, 1.0, 1e-10);
    }
    // W = 1000/p: после 0,02 с e — шум порядка ε_e, и ложных делений шага —
    // единицы (М-F-017)
    let s = Settings { integrals: true, ..main_mode() };
    let r = ok(&model(&[(W, 21, &["1000/p"]), STEP]), &grid("0", "3", 200), &s);
    let (i1, i2) = r.process.integrals().unwrap().unwrap();
    near(i1, 0.001, 1e-9);
    near(i2, 0.0005, 1e-9);
    assert!(r.process.stats().unwrap().shortened < 40);
    // Не заказаны — нет и ответа
    let r = ok(&model(&[LAG, STEP]), &grid("0", "1", 10), &main_mode());
    assert_eq!(r.process.integrals(), Ok(None));
}

#[test]
fn m_f_017_overflow_is_a_refusal() {
    // e = e²⁰ᵗ, T = 20: I₂ больше предела f64
    let m = model(&[(W, 21, &["-20/p"]), STEP]);
    for s in [main_mode(), compat()] {
        let s = Settings { integrals: true, ..s };
        let r = run(&m, &grid("0", "20", 2000), &s);
        assert_eq!(halted(&r.end), Some(Halt::Overflow));
    }
}

// ---------------------------------------------------------------- исследования

#[test]
fn m_f_018_step_and_weight() {
    let v = variant(&[(W, 21, &["2/(p+1)"]), (InF, 2, &["5", "1"]), (InZ, 1, &["3"])]);
    let m = model_of(&v);
    let g = grid("0", "2", 2000);
    for (s, exact) in [(main_mode(), 1e-9), (compat(), 1e-12)] {
        let r = step_response(&m, &g, &s, &()).unwrap();
        near(r.h_end, 0.665_014_165_216, exact);
        let w = r.curve.column(1);
        near(w[2000], 0.004_957_504_353, exact);
        near(w[1000], 0.099_574_136_736, exact);
        assert_eq!((r.w_max, r.w_max_at, r.nonlinear), (2.0, 0.0, false));
        near(r.area, 0.665_014_663_976, exact);
    }
    assert_eq!(m, model_of(&v));
    // Начальное состояние и интегралы из настроек к исследованию не относятся
    let other = Settings { start: Some(vec![9.0]), integrals: true, ..main_mode() };
    let [a, b] = [main_mode(), other].map(|s| step_response(&m, &g, &s, &()).unwrap());
    assert_eq!(a, b);
}

#[test]
fn m_f_018_rate_with_g() {
    // g = t, канал W нулевой: ẏ(0+) = 1. Скачок g — две стороны y и ẏ одна
    let m = model(&[LAG, (R, 1, &["0"]), (InG, 7, &["1", "0"]), (InF, 1, &["0"])]);
    for s in [main_mode(), compat()] {
        let r = ok(&m, &grid("0", "1", 10), &s);
        assert_eq!((r.at(0, DY), r.last(DY)), (1.0, 1.0));
        near(r.last(Y), 1.0, 1e-15);
    }
    // Гармоника: ẏ = Aω·cos(ωt + φ)
    let m = model(&[LAG, (R, 1, &["0"]), (InG, 3, &["2", "3", "0.5"]), (InF, 1, &["0"])]);
    let r = ok(&m, &grid("0", "1", 10), &main_mode());
    near(r.last(DY), 6.0 * tay4_core::math::cos(3.5), 1e-14);
}

#[test]
fn m_k_051_052_portrait() {
    let m = model(&[LAG, STEP]);
    let p = portrait(&m, &grid("0", "2", 2000), &main_mode(), &()).unwrap();
    let u = 0.490_842_180_556;
    near(p.scale, u, 1e-9);
    assert_eq!((p.tracks.len(), p.failed.len()), (5, 0));
    let zero = &p.tracks[0].curve;
    assert_eq!((zero.t.len(), zero.column(0)[0], zero.column(1)[0]), (2001, 0.0, 1.0));
    near(zero.column(0)[2000], u, 1e-9);
    near(zero.column(1)[2000], 0.018_315_638_889, 1e-9);
    for t in &p.tracks[1..] {
        near(t.curve.column(0)[0], t.s * u, 1e-9);
        near(t.curve.column(1)[0], 1.0 - 2.0 * t.s * u, 1e-9);
    }
    assert_eq!([1, 2, 3, 4].map(|i| p.tracks[i].s), [-1.0, -0.5, 0.5, 1.0]);
}

#[test]
fn m_k_052_failed_tracks_are_listed() {
    // y′ = y³ из нуля стоит на месте: u = 1. Из ±1 решение уходит в t = 0,5
    let cubic = (N, 7, &["0", "0", "1"][..]);
    let m = model(&[INTEGRATOR, (H, 1, &["-1"]), cubic, (InF, 1, &["0"])]);
    for s in [main_mode(), compat()] {
        let p = portrait(&m, &grid("0", "1", 2000), &s, &()).unwrap();
        assert_eq!((p.scale, p.tracks.len()), (1.0, 3));
        assert_eq!([0, 1, 2].map(|i| p.tracks[i].s), [0.0, -0.5, 0.5]);
        let failed: Vec<_> = p.failed.iter().map(|(s, e)| (*s, e.message())).collect();
        assert_eq!(failed, [(-1.0, Some("MSG-065")), (1.0, Some("MSG-065"))]);
        // Отмена — не отказ одной траектории
        let stop = Every(3000, AtomicUsize::new(0));
        let e = portrait(&m, &grid("0", "1", 2000), &s, &stop).unwrap_err();
        assert_eq!(e, ProcessError::Cancelled);
    }
}

/// Вершины y: нули ẏ между соседними моментами шагов.
fn tops(process: &Process) -> Vec<(f64, f64)> {
    let dense = process.dense().unwrap();
    let moments: Vec<f64> = dense.moments().collect();
    let mut out = vec![];
    for w in moments.windows(2) {
        let rate = |t: f64, side| dense.at(t, side).unwrap().1;
        if rate(w[0], Side::Right) > 0.0 && rate(w[1], Side::Left) < 0.0 {
            let (mut a, mut b) = (w[0], w[1]);
            for _ in 0..60 {
                let m = 0.5 * (a + b);
                if rate(m, Side::At) > 0.0 { a = m } else { b = m }
            }
            out.push((a, dense.at(a, Side::At).unwrap().0));
        }
    }
    out
}

#[test]
fn m_f_014_spike_inside_one_output_step() {
    // y = 1 − e^(−t) + 2,5(e^(−300t) − e^(−2000t)): выброс 1,52 в 0,0011 с, а узлы —
    // через 0,04 с. По узлам кривая монотонна (R-5.8-5)
    let spike = (W, 21, &["1/(p+1)+4250p/((p+300)(p+2000))"][..]);
    let m = model(&[spike, OPEN, STEP]);
    let dense = Settings { dense: true, ..main_mode() };
    let g = grid("0", "40", 1000);
    let r = ok(&m, &g, &dense);
    assert!(r.out.column(Y).collect::<Vec<_>>().windows(2).all(|w| w[1] >= w[0] - 1e-9));
    let exp = tay4_core::math::exp;
    let y = |t: f64| 1.0 - exp(-t) + 2.5 * (exp(-300.0 * t) - exp(-2000.0 * t));
    let dy = |t: f64| exp(-t) + 5000.0 * exp(-2000.0 * t) - 750.0 * exp(-300.0 * t);
    let (mut a, mut b) = (1e-4, 3e-3);
    for _ in 0..60 {
        let m = 0.5 * (a + b);
        if dy(m) > 0.0 { a = m } else { b = m }
    }
    let found = tops(&r.process);
    near(found[0].1, y(a), 1e-7);
    near(found[0].0, a, 1e-6);
    assert!(y(a) > 1.5 && found[0].1 > 1.5);
    // Плотный вывод — та же траектория: заказ её не меняет
    assert_eq!(r.out, ok(&m, &g, &main_mode()).out);
    let d = r.process.dense().unwrap();
    for (k, &t) in g.nodes().iter().enumerate() {
        let (y, rate) = d.at(t, Side::Right).unwrap();
        near(y, r.at(k, Y), 1e-14);
        near(rate, r.at(k, DY), 1e-9);
    }
    for i in 0..4000 {
        let t = f64::from(i) * 1e-4;
        let (got, rate) = d.at(t, Side::At).unwrap();
        near(got, y(t), 1e-8);
        near(rate, dy(t), 1e-4);
    }
    // Данные для точного предела: система и конец окна
    assert_eq!((r.process.model(), r.process.grid().to()), (&m, &q("40")));
}

#[test]
fn m_f_014_dense_output_keeps_both_sides() {
    // g прыгает в 0,5 и гармоника; скачок u реле — излом ẏ
    let cells = [
        (W, 21, &["1/(0.5p+1)"][..]),
        (N, 3, &["-1", "0.2"]),
        STEP,
        (InG, 6, &["0.3", "0.55"]),
        (InZ, 3, &["0.5", "7", "0"]),
    ];
    let wave = [cells[0], cells[1], STEP, (InG, 3, &["0.4", "9", "1"]), cells[4]];
    for cells in [&cells[..], &wave] {
        let m = model(cells);
        for s in [main_mode(), Settings { integrals: true, ..main_mode() }] {
            let s = Settings { dense: true, ..s };
            let r = ok(&m, &grid("0", "3", 30), &s);
            let d = r.process.dense().unwrap();
            let moments: Vec<f64> = d.moments().collect();
            assert!(moments.windows(2).all(|w| w[0] < w[1]));
            assert_eq!((moments[0], moments[moments.len() - 1]), (0.0, 3.0));
            assert_eq!(moments.len() as u64, r.process.stats().unwrap().accepted + 1);
            for e in r.out.events.iter().filter(|e| e.kind != Kind::Start) {
                assert!(moments.contains(&e.t));
                for (side, row) in [(Side::Left, &e.left), (Side::Right, &e.right)] {
                    // Последний шаг кончается в событии: правой стороны ещё нет
                    if e.t < 3.0 {
                        let (y, rate) = d.at(e.t, side).unwrap();
                        near(y, row[Y], 1e-12);
                        near(rate, row[DY], 1e-9);
                    }
                }
            }
            // На мелкой сетке те же числа
            let fine = ok(&m, &grid("0", "3", 3000), &main_mode());
            for (k, &t) in fine.out.times().iter().enumerate() {
                near(d.at(t, Side::Right).unwrap().0, fine.at(k, Y), 1e-8);
            }
            assert_eq!((d.at(-0.1, Side::At), d.at(3.1, Side::At)), (None, None));
            assert_eq!(d.at(f64::NAN, Side::At), None);
        }
    }
}

#[test]
fn m_f_014_dense_steps_survive_stops_and_windows() {
    let m = model(&rich());
    let s = Settings { dense: true, ..main_mode() };
    let one = ok(&m, &grid("0", "4", 80), &s);
    let mut p = Process::new(&m, &grid("0", "2", 40), &s).unwrap();
    assert_eq!(p.dense().unwrap().moments().count(), 0);
    assert_eq!(p.dense().unwrap().at(0.0, Side::At), None);
    let stop = Every(90, AtomicUsize::new(0));
    let mut stops = 0;
    while !(p.is_complete() && p.grid().to() == &q("4")) {
        stops += usize::from(p.resume(&m, &stop, &mut ()).is_err());
        assert!(stops < 500);
    }
    assert!(stops > 1);
    // Событие рядом с концом окна сдвигает последний шаг на разрешение по времени
    assert!(p.dense().unwrap().at(4.0, Side::Left).is_some());
    let points = |p: &Process| {
        let d = p.dense().unwrap();
        d.moments().map(|t| (t, d.at(t, Side::Left).unwrap())).collect::<Vec<_>>()
    };
    let (a, b) = (points(&p), points(&one.process));
    for (k, (a, b)) in a.iter().zip(&b).enumerate() {
        assert_eq!(a, b, "{k}");
    }
    assert_eq!(a.len(), b.len());
    // Предыстории нет: окно начинается со своей левой границы
    let late = ok(&m, &grid("1", "2", 20), &s);
    let d = late.process.dense().unwrap();
    assert_eq!((d.moments().next(), d.at(0.9, Side::At)), (Some(1.0), None));
    // Фронт на единицу последнего разряда раньше границы окна: шаг начат до неё, а
    // моменты всё равно от границы и строго растут
    let m = model(&[LAG, (InF, 6, &["1", ".999999999999999"])]);
    let late = ok(&m, &grid("1", "2", 20), &s);
    let moments: Vec<f64> = late.process.dense().unwrap().moments().collect();
    assert_eq!(moments[0], 1.0);
    assert!(moments.windows(2).all(|w| w[0] < w[1]));
    let m = model(&rich());
    // Режим 1.1 и расчёт без заказа плотного вывода не дают
    assert!(ok(&m, &grid("0", "1", 20), &compat()).process.dense().is_none());
    let none = Settings { dense: true, ..compat() };
    assert!(ok(&m, &grid("0", "1", 20), &none).process.dense().is_none());
    assert!(ok(&m, &grid("0", "1", 20), &main_mode()).process.dense().is_none());
    // Память шагов — в общем пределе. Сетка в неё помещается, а событиям нужны ещё
    // шаги: остановка посреди счёта, готовая часть остаётся
    let options = Options { max_bytes: 40_000, ..Options::default() };
    let small = Settings { dense: true, options, ..main_mode() };
    let m = model(&[LAG, OPEN, (InF, 6, &["1", "0.51"]), (InG, 6, &["1", "1.01"])]);
    let r = run(&m, &grid("0", "5", 177), &small);
    assert_eq!(halted(&r.end), Some(Halt::Memory));
    let steps = r.process.dense().unwrap().moments().count();
    assert!((100..200).contains(&steps), "{steps}");
    // Истории при этом остаётся ровно три четверти: отказ там же, где с её пределом
    // Частая гармоника держит шаг коротким и в предыстории
    let m = model(&[(W, 21, &["exp(-9p)/(p+1)"]), (InF, 3, &["1", "150", "0"])]);
    let end = |dense, max_bytes| {
        let options = Options { max_bytes, ..Options::default() };
        run(&m, &grid("5", "10", 100), &Settings { dense, options, ..main_mode() }).end
    };
    assert_eq!(halted(&end(true, 40_000)), Some(Halt::Memory));
    assert_eq!(end(true, 40_000), end(false, 30_000));
    assert_ne!(end(true, 40_000), end(false, 40_000));
    assert!(
        r.process.snapshot_bytes()
            > ok(&model(&[LAG, STEP]), &grid("0", "1", 10), &main_mode()).process.snapshot_bytes()
    );
}

#[test]
fn m_f_010_memory_is_a_parameter() {
    let m = model(&[(W, 21, &["exp(-3p)/(p+1)"]), STEP]);
    let g = grid("0", "10", 1000);
    let with = |max_bytes| {
        let options = Options { max_bytes, ..Options::default() };
        run(&m, &g, &Settings { options, ..main_mode() })
    };
    let r = with(10_000);
    assert_eq!(halted(&r.end), Some(Halt::Memory));
    assert!((50..300).contains(&r.out.times().len()), "{}", r.out.times().len());
    // Память отдаётся: на окне в 10 с история — только за 3 с
    let r = with(60_000);
    assert_eq!(r.end, Ok(()));
    let (bytes, stats) = (r.process.snapshot_bytes(), r.process.stats().unwrap());
    assert!((20_000..80_000).contains(&bytes), "{bytes}");
    assert!((300..400).contains(&stats.history) && stats.accepted >= 1000, "{stats:?}");
    let r = ok(&m, &g, &compat());
    assert_eq!(r.process.stats(), None);
    assert!(r.process.snapshot_bytes() > 4 * 1024 * 8);
    // Предел шагов
    let options = Options { max_steps: 500, ..Options::default() };
    for s in [main_mode(), compat()] {
        let mut out = Trajectory::new();
        let run = Process::new(&m, &g, &Settings { options, ..s });
        let e = run.and_then(|mut p| p.run(&(), &mut out)).unwrap_err();
        assert_eq!(e.halt(), Some(Halt::StepBudget));
    }
}

// ---------------------------------------------------------------- продолжение

/// Останавливает счёт на каждом k-м опросе.
struct Every(usize, AtomicUsize);

impl Cancel for Every {
    fn is_cancelled(&self) -> bool {
        self.1.fetch_add(1, Ordering::Relaxed) % self.0 == self.0 - 1
    }
}

fn rich() -> Vec<Cell<'static>> {
    vec![
        (W, 21, &["2exp(-0.3p)/((p+1)(0.4p+1))"]),
        (G, 20, &["0.3", "0.2"]),
        (N, 5, &["1", "0.1", "0.3"]),
        (InF, 5, &["2", "1"]),
        (InZ, 3, &["0.1", "5", "0"]),
    ]
}

#[test]
fn m_f_019_two_windows_are_one() {
    for s in [main_mode(), compat()] {
        let s = Settings { integrals: true, ..s };
        let m = model(&rich());
        let one = ok(&m, &grid("0", "20", 4000), &s);
        assert_eq!((one.out.times().len(), one.out.times()[2000]), (4001, 10.0));
        let two = ok(&m, &grid("0", "10", 2000), &s);
        let (mut p, mut out) = (two.process, two.out);
        assert!(p.is_complete());
        p.resume(&m, &(), &mut out).unwrap();
        assert_eq!(out, one.out);
        assert_eq!((p.state(), p.integrals()), (one.process.state(), one.process.integrals()));
        assert_eq!(p.grid(), &grid("10", "20", 2000));
    }
}

#[test]
fn m_f_019_cancelled_run_goes_on() {
    for s in [main_mode(), compat()] {
        let s = Settings { integrals: true, ..s };
        let m = model(&rich());
        let g = grid("0", "5", 500);
        let whole = ok(&m, &g, &s);
        for every in [150, 211] {
            let stop = Every(every, AtomicUsize::new(0));
            let mut p = Process::new(&m, &g, &s).unwrap();
            let mut out = Trajectory::new();
            let mut stops = 0;
            while p.resume(&m, &stop, &mut out) == Err(ProcessError::Cancelled) {
                stops += 1;
                assert!(stops < 1000 && !p.is_complete());
            }
            assert!(stops > 1, "{stops}");
            assert_eq!(out, whole.out);
            assert_eq!(p.integrals(), whole.process.integrals());
        }
    }
}

#[test]
fn m_f_013_step_budget_belongs_to_the_window() {
    // Жёсткая схема и предел 500 шагов: остановки ответа не меняют. Прежде счётчик
    // обнулял каждый вызов, и с остановками окно досчитывалось
    let m = model(&[(W, 21, &["1/((p+1)(0.001p+1))"]), STEP]);
    let g = grid("0", "10", 40);
    let limited = |max_steps| Settings {
        options: Options { max_steps, ..Options::default() },
        ..main_mode()
    };
    let whole = run(&m, &g, &limited(500));
    assert_eq!(halted(&whole.end), Some(Halt::StepBudget));
    let mut p = Process::new(&m, &g, &limited(500)).unwrap();
    let (stop, mut out, mut stops) = (Every(60, AtomicUsize::new(0)), Trajectory::new(), 0);
    let end = loop {
        match p.resume(&m, &stop, &mut out) {
            Err(ProcessError::Cancelled) => stops += 1,
            end => break end,
        }
    };
    assert!(stops > 3, "{stops}");
    assert_eq!((end, out), (whole.end, whole.out));
    // Следующее окно начинает новый счёт
    let mild = model(&[LAG, STEP]);
    let mut p = Process::new(&mild, &grid("0", "10", 200), &limited(300)).unwrap();
    for _ in 0..4 {
        p.resume(&mild, &(), &mut ()).unwrap();
    }
    assert!(p.stats().unwrap().accepted > 600);
}

#[test]
fn m_f_019_other_variant() {
    let mut v = variant(&rich());
    let m = model_of(&v);
    let mut p = Process::new(&m, &grid("0", "1", 10), &main_mode()).unwrap();
    v.set_param(InZ, 3, 0, Value::parse("0.2").unwrap()).unwrap();
    let e = p.resume(&model_of(&v), &(), &mut ()).unwrap_err();
    assert_eq!((e.message(), e), (None, ProcessError::OtherVariant));
    p.resume(&m, &(), &mut ()).unwrap();
}

#[test]
fn zoomed_window_starts_from_zero() {
    let m = model(&rich());
    for s in [main_mode(), compat()] {
        let r = ok(&m, &grid("2", "3", 100), &s);
        assert_eq!((r.out.times().len(), r.out.times()[0], r.last(1)), (101, 2.0, r.at(100, 1)));
        assert!(r.out.events.iter().all(|e| e.t >= 2.0));
        let whole = ok(&m, &grid("0", "3", 300), &s);
        for k in 0..=100 {
            near(r.at(k, Y), whole.at(200 + k, Y), 1e-8);
        }
    }
    // 1.1: левая граница не кратна шагу — узлы k·h внутри окна
    let r = ok(&m, &grid("0.55", "1.55", 10), &compat());
    assert_eq!((r.out.times()[0], r.out.times().len()), (0.6, 10));
    let (mut p, mut out) = (r.process, r.out);
    p.resume(&m, &(), &mut out).unwrap();
    let t = out.times();
    assert_eq!((t[9], t[10], t[19]), (1.5, 1.6, 2.5));
}

/// Считает обещанные и выданные узлы.
#[derive(Default)]
struct Promise(usize, usize);

impl Sink for Promise {
    fn begin(&mut self, nodes: usize, width: usize) -> tay4_core::Result<()> {
        assert_eq!(width, 10);
        self.0 += nodes;
        Ok(())
    }
    fn node(&mut self, _: f64, _: &[f64]) -> tay4_core::Result<()> {
        self.1 += 1;
        Ok(())
    }
    fn event(&mut self, _: Event) -> tay4_core::Result<()> {
        Ok(())
    }
}

#[test]
fn prehistory_is_not_announced() {
    let m = model(&rich());
    // Граница окна не кратна шагу: в основном режиме узлы всё равно от неё
    let g = grid("0.55", "1.55", 10);
    let s = Settings { integrals: true, ..main_mode() };
    let mut p = Process::new(&m, &g, &s).unwrap();
    let (mut all, mut out) = (Promise::default(), Trajectory::new());
    p.run(&(), &mut all).unwrap();
    assert_eq!((all.0, all.1), (11, 11));
    p.resume(&m, &(), &mut out).unwrap();
    let t = out.times();
    assert_eq!((t.len(), t[0], t[9]), (10, 1.65, 2.55));
    let s = Settings { integrals: true, ..compat() };
    let mut all = Promise::default();
    Process::new(&m, &g, &s).unwrap().run(&(), &mut all).unwrap();
    assert_eq!((all.0, all.1), (10, 10));
    // Предыстория узлов не заводит, хотя h_в в ней — 4990: счёт от них не зависит
    let late = ok(&model(&[LAG, STEP]), &grid("49.9", "50", 10), &main_mode());
    let steps = late.process.stats().unwrap().accepted;
    assert!(steps < 200, "{steps}");
    near(late.last(Y), 0.5, 1e-9);
}

#[test]
fn events_have_the_ordered_columns_only() {
    // С интегралами режим 1.1 считает ещё и ошибку: наружу она не выходит
    let m = model(&[LAG, (N, 3, &["-1", "0.1"]), (InF, 6, &["1", "0.5"])]);
    for s in [main_mode(), compat()] {
        let s = Settings { outputs: vec![Quantity::Y], integrals: true, ..s };
        let r = ok(&m, &grid("0", "1", 100), &s);
        assert!(!r.out.events.is_empty());
        assert!(r.out.events.iter().all(|e| (e.left.len(), e.right.len()) == (1, 1)));
    }
}

#[test]
fn curve_keeps_both_sides_of_a_jump() {
    // Реле: скачок u в 0,50005 между узлами; ступень v — в узле 0,8
    let cells = [LAG, OPEN, (N, 3, &["-2", "1"]), (InF, 7, &["2", "0"]), (InG, 6, &["1", "0.8"])];
    let r = ok(&model(&cells), &grid("0", "1", 10), &main_mode());
    let c = Curve::new(&r.out, &[U, Y]);
    assert_eq!((c.t.len(), c.columns.len()), (11 + 2 + 1, 2));
    let want = [Jump { at: 6, node: JumpNode::None }, Jump { at: 10, node: JumpNode::Right }];
    assert_eq!(c.jumps, want);
    for j in &c.jumps {
        assert_eq!(c.t[j.at], c.t[j.at + 1]);
    }
    assert_eq!((c.column(0)[6], c.column(0)[7]), (-2.0, 2.0));
    near(c.column(1)[11] - c.column(1)[10], 1.0, 1e-14);
    assert!(c.t.windows(2).all(|w| w[0] <= w[1]));
    // Два события в один момент — один скачок: от левого предела до правого
    let mut out = Trajectory::new();
    let event = |a: f64, b: f64| Event {
        t: 0.5,
        kind: Kind::Jump,
        counted: false,
        left: vec![a],
        right: vec![b],
    };
    out.begin(3, 1).unwrap();
    out.node(0.0, &[0.0]).unwrap();
    out.event(event(0.0, 1.0)).unwrap();
    out.event(event(1.0, 3.0)).unwrap();
    out.node(1.0, &[3.0]).unwrap();
    let c = Curve::new(&out, &[0]);
    assert_eq!((&c.t[..], c.column(0)), (&[0.0, 0.5, 0.5, 1.0][..], &[0.0, 0.0, 3.0, 3.0][..]));
    assert_eq!(c.jumps, [Jump { at: 1, node: JumpNode::None }]);
    // Величины, которые не прыгали, лишних точек не получают
    assert_eq!(Curve::new(&r.out, &[1]).t.len(), 11);
    assert!(Curve::new(&r.out, &[99]).column(0).is_empty());
    assert!(Curve::new(&Trajectory::new(), &[0]).t.is_empty());
}

#[test]
fn failed_run_keeps_its_prefix() {
    // Полином с положительной обратной связью уходит в бесконечность за конечное
    // время: y′ = y³
    let m =
        model(&[(W, 21, &["1/p"]), (H, 1, &["-1"]), (N, 7, &["0", "0", "1"]), (InF, 1, &["0"])]);
    for s in [main_mode(), compat()] {
        let s = Settings { start: Some(vec![1.0]), ..s };
        let r = run(&m, &grid("0", "1", 1000), &s);
        // y = 1/√(1 − 2t): уходит в t = 0,5
        let e = r.end.clone().unwrap_err();
        let ProcessError::Halted { at, .. } = e else { panic!("{e:?}") };
        assert!((0.499..0.52).contains(&at), "{at}");
        near(r.at(400, Y), 1.0 / 0.2_f64.sqrt(), 1e-7);
        assert!(r.out.times().len() >= 500);
    }
}

/// Вход N: при R → N это выход R, при N → R — рассогласование. По нему видно, вокруг
/// чего колеблется N. М-K-125.
#[test]
fn m_k_125_input_of_the_nonlinearity() {
    let cells: [Cell<'_>; 4] =
        [LAG, (N, 3, &["1", "0.1"]), (R, 21, &["2/(0.5*p+1)"]), (InF, 1, &["0.4"])];
    for settings in [main_mode(), compat()] {
        let outputs = vec![Quantity::Drive, Quantity::X, Quantity::Error];
        let settings = Settings { outputs, ..settings };
        for (m, same) in [(model(&cells), 1), (model_nr(&cells), 2)] {
            let r = run(&m, &grid("0", "5", 200), &settings);
            assert_eq!(r.end, Ok(()));
            let mut largest = 0.0_f64;
            for k in 0..r.out.times().len() {
                assert_eq!(r.at(k, 0).to_bits(), r.at(k, same).to_bits(), "{k}");
                largest = largest.max(r.at(k, 0).abs());
            }
            assert!(largest > 0.1, "{largest}");
        }
    }
}
