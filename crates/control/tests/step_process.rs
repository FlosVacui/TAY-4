//! Переходная и весовая по корням против численного процесса (М-K-084,
//! FR-ANL-013, IMP-005): кратные и почти кратные полюсы, интеграторы, сокращение
//! с числителем.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use common::{Cell, grid, model_of, variant};
use tay4_control::Position::{H, R, W};
use tay4_control::process::study::step_response;
use tay4_control::{LetterValues, Settings, step_by_roots};
use tay4_core::pade::PadeOrder;

/// Допуск траектории: 100·(rtol·Y + atol), М-F-013, `tolerances.md`, табл. 5.1.
fn allowed(top: f64) -> f64 {
    100.0 * (1e-9 * top + 1e-12)
}

#[test]
fn m_k_084_multiple_poles_agree_with_the_process() {
    let open: Cell<'_> = (H, 20, &["0"]);
    // схема, конец окна, кратности составляющих
    let cases: &[(&[Cell<'_>], &str, &[usize])] = &[
        // учебный пример: 1/(p + 1)³ без обратной связи
        (&[(W, 21, &["1/(p+1)^3"]), open], "20", &[3]),
        (&[(W, 21, &["1/(0.1p+1)^3"]), open], "3", &[3]),
        (&[(W, 21, &["5/((0.3p+1)^4*(2p+1))"]), open], "15", &[1, 4]),
        // замкнутая система: 3/(p² + 4p + 1) и единичная связь дают (p + 2)²
        (&[(W, 21, &["3/(p^2+4p+1)"])], "8", &[2]),
        // кратная пара
        (&[(W, 21, &["1/(p^2+0.4p+1)^2"]), open], "40", &[2]),
        (&[(W, 21, &["1/(p^2+1)^2"]), open], "20", &[2]),
        // интеграторы
        (&[(W, 21, &["1/(p^2*(p+1)^2)"]), open], "10", &[2, 2]),
        // общий множитель с числителем: звенья R и W
        (&[(R, 21, &["(p+1)/(p+2)"]), (W, 21, &["1/(p+1)^3"]), open], "15", &[3, 1]),
        // почти кратные
        (&[(W, 21, &["1/((p+1)*(1.0000001p+1))"]), open], "15", &[2]),
        // десятичные коэффициенты: 0,49p² + 1,4p + 1 = (0,7p + 1)² с точностью f64
        (&[(W, 5, &["1", "0", "0.7", "0.7"]), open], "10", &[2]),
        (&[(W, 21, &["1/(0.49p^2+1.4p+1)"]), open], "10", &[2]),
        (&[(W, 21, &["1/((p+1)^3*(1.000001p+1)^2)"]), open], "20", &[5]),
    ];
    for (cells, end, multiplicities) in cases {
        let v = variant(cells);
        let r = step_by_roots(&v, &LetterValues::from(&v.letters), PadeOrder::P4, &()).unwrap();
        let mut got: Vec<_> = r.modes().iter().map(|m| m.multiplicity).collect();
        assert_eq!(got.iter().sum::<usize>(), multiplicities.iter().sum(), "{cells:?}: {got:?}");
        got.sort_unstable();
        let mut wanted = multiplicities.to_vec();
        wanted.sort_unstable();
        assert_eq!(got, wanted, "{cells:?}");
        let study =
            step_response(&model_of(&v), &grid("0", end, 2000), &Settings::default(), &()).unwrap();
        let t = &study.curve.t;
        // Δ и t_Δ по всем узлам
        let d = r.deviation(t, study.curve.column(0)).unwrap();
        let top = |c: usize| study.curve.column(c).iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        assert!(d.max <= allowed(top(0)) && d.error < 1e-3 * allowed(top(0)), "{cells:?}: {d:?}");
        for (&t, &w) in t.iter().zip(study.curve.column(1)) {
            let x = r.weight(t).unwrap();
            assert!((x.value - w).abs() <= allowed(top(1)), "{cells:?} {t}: {x:?} {w}");
        }
        // формула для показа даёт ту же кривую, и без огромных коэффициентов
        for &t in t.iter().step_by(100) {
            let gap = (r.formula(t) - r.step(t).unwrap().value).abs();
            assert!(gap < 1e-11 * (1.0 + top(0)), "{cells:?} {t}: {gap:e}");
        }
        let largest = r.modes().iter().flat_map(|m| &m.step).map(|c| c.abs()).fold(0.0, f64::max);
        assert!(largest < 200.0 * (1.0 + top(0)), "{cells:?}: {largest:e}");
        println!("{:?}: Δ = {:.1e} при t = {:.2}, max|h| = {:.3}", cells[0].2, d.max, d.at, top(0));
    }
}
