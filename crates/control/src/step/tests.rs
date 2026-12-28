use tay4_core::pade::PadeOrder::P4;
use tay4_core::response::Refusal;

use super::*;
use crate::Position::{G, H, N, R, W};
use crate::error::LoopReason;
use crate::testing::{Cell, variant};

fn run(cells: &[Cell<'_>]) -> Result<RootResponse, StepRefusal> {
    step_by_roots(&variant(cells), &LetterValues::default(), P4, &())
}

#[test]
fn m_k_082_closed_loop() {
    // W = 2/(p + 1): h(2) = 0,665014165216, Φ(0) = 2/3
    let r = run(&[(W, 21, &["2/(p+1)"])]).unwrap();
    assert!((r.step(2.0).unwrap().value - 0.665_014_165_216).abs() < 5e-13);
    assert!((r.final_value().unwrap() - 2.0 / 3.0).abs() < 1e-15);
    assert!((r.weight(0.0).unwrap().value - 2.0).abs() < 1e-15);
    // интегратор: общий множитель p сокращён, полюса в нуле нет
    let r = run(&[(W, 21, &["1/(p(p+1))"]), (G, 21, &["p/(p+2)"])]).unwrap();
    assert!((r.final_value().unwrap() - 1.0).abs() < 1e-15);
    // неединичная обратная связь: Φ, а не T
    let r = run(&[(W, 21, &["2/(p+1)"]), (H, 20, &["3"])]).unwrap();
    assert!((r.final_value().unwrap() - 2.0 / 7.0).abs() < 1e-15);
}

#[test]
fn m_k_083_each_refusal_names_its_reason() {
    let err = |cells: &[Cell<'_>]| run(cells).unwrap_err();
    let plain: Cell<'_> = (W, 21, &["2/(p+1)"]);
    let e = err(&[plain, (N, 3, &["1", "0"])]);
    assert_eq!(
        (e.clone(), e.message(), e.to_string()),
        (StepRefusal::Nonlinear, "MSG-034", "MSG-034".into())
    );
    // граница запаздывания 10⁻¹⁰ включена
    let late = |tau: &str| run(&[(W, 5, &["2", tau, "1", "1"])]).err();
    assert_eq!(late("1e-10"), Some(StepRefusal::Delay(W)));
    assert_eq!(late("5e-11"), None);
    assert_eq!(err(&[plain, (H, 21, &["exp(-0.1p)"])]), StepRefusal::Delay(H));
    assert_eq!(err(&[plain, (G, 21, &["exp(-0.1p)/(p+1)"])]), StepRefusal::Delay(G));
    // N раньше запаздывания
    assert_eq!(err(&[(W, 5, &["2", "1", "1", "1"]), (N, 3, &["1", "0"])]), StepRefusal::Nonlinear);
    let e = err(&[(W, 3, &["0", "1"])]);
    assert_eq!(
        (e.clone(), e.message()),
        (StepRefusal::Build(BuildError::ZeroNumerator(Channel::Closed)), "MSG-013")
    );
    let e = err(&[plain, (R, 20, &["1"]), (G, 20, &["-1"])]);
    assert!(
        matches!(e, StepRefusal::Build(BuildError::DirectLoop(LoopReason::DegenerateLoop))),
        "{e:?}"
    );
    // дробь замкнутой системы не строго правильной не бывает: у W K∞ = 0. Отказ
    // ядра остаётся у скоплений высокого порядка
    let e = err(&[(W, 21, &["1/((p+1)^20*(p+2)^20*(p+5)^20)"]), (H, 20, &["0"])]);
    assert!(matches!(e, StepRefusal::Roots(Refusal::ClosePoles)), "{e:?}");
}

/// IMP-005: 1/(p + 1)³ без обратной связи и полюс в нуле — не отказ, а формула со
/// слагаемыми t^k·e^(pt).
#[test]
fn m_k_083_multiple_poles_of_the_scheme() {
    let r = run(&[(W, 21, &["1/(p+1)^3"]), (H, 20, &["0"])]).unwrap();
    let m = &r.modes()[0];
    // h = 1 − e^(−t)(1 + t + t²/2)
    let shown: Vec<f64> = (0..3).map(|k| m.amplitudes(k).0).collect();
    assert_eq!((m.multiplicity, shown, r.final_value()), (3, vec![-1.0, -1.0, -0.5], Some(1.0)));
    // 3/((p + 2)² − 3): Φ = 3/(p + 2)²
    let r = run(&[(W, 21, &["3/(p^2+4p+1)"])]).unwrap();
    assert_eq!((r.modes()[0].multiplicity, r.final_value()), (2, Some(0.75)));
    // полюс в нуле: обратной связи по положению нет. Φ = (p + 3)/(p(p² + 4p + 4))
    let r = run(&[(W, 21, &["1/(p(p+1))"]), (H, 21, &["p/(p+3)"])]).unwrap();
    assert!(r.final_value().is_none() && r.modes()[0].pole == tay4_core::Complex::ZERO);
}

#[test]
fn m_k_084_overlay_nodes() {
    assert_eq!(overlay_nodes(0), [0_usize; 0]);
    assert_eq!(overlay_nodes(1), [0]);
    assert_eq!(overlay_nodes(5), [0, 1, 2, 3, 4]);
    let n = overlay_nodes(2001);
    assert_eq!((n.len(), n[1], n[100]), (101, 20, 2000));
    let n = overlay_nodes(251);
    assert_eq!((n[1], n.last()), (2, Some(&250)));
    assert_eq!(overlay_nodes(252).last(), Some(&251));
}
