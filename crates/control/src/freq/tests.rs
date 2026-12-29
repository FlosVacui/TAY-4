use tay4_core::freq::{
    AxisLine, Found, Phase, Range, bandwidth, crossings, frequency_table, margins, peak,
};
use tay4_core::math::exp10;
use tay4_core::pade::PadeOrder::{P2, P4};
use tay4_core::tf::Trust;

use super::*;
use crate::Position::{G, H, R, W};
use crate::testing::{Cell, linear};

const H_: Channel = Channel::Open(Opening::H);
const X_: Channel = Channel::Open(Opening::X);

#[track_caller]
fn near(got: f64, want: f64, digits: f64) {
    assert!((got - want).abs() <= digits * want.abs(), "{got} ≠ {want}");
}

/// Канал в основном режиме (`false`) или с дробью Паде.
fn build(m: &LinearModel, ch: Channel, pade: bool) -> Result<FreqChannel> {
    if pade { m.frequency_pade(ch) } else { m.frequency(ch) }
}

fn channel(cells: &[Cell<'_>], ch: Channel) -> FreqChannel {
    linear(cells, P4).unwrap().frequency(ch).unwrap()
}

/// Схема контрольной таблицы М-B-051: три запаздывания.
const THREE_DELAYS: [Cell<'static>; 4] = [
    (W, 21, &["exp(-0.5p)/((p+1)(2p+1))"]),
    (R, 21, &["2(0.5p+1)/p"]),
    (H, 21, &["exp(-0.1p)/(0.1p+1)"]),
    (G, 21, &["0.5exp(-0.05p)/(0.2p+1)"]),
];

#[test]
fn channels_agree_with_the_response() {
    let m = linear(&THREE_DELAYS, P4).unwrap();
    for (pade, response) in [(false, m.response()), (true, m.response_pade())] {
        for ch in Channel::ALL {
            let f = build(&m, ch, pade).unwrap();
            for i in 0..60 {
                let omega = exp10(-3.0 + 0.1 * f64::from(i));
                let p = response.at(omega).unwrap().channel(ch).unwrap();
                let want = p.value().unwrap().unwrap();
                let got = f.at(omega).unwrap();
                let ratio = got.value().unwrap().div(&want).unwrap().to_complex().unwrap();
                let size = (ratio - tay4_core::Complex::ONE).abs();
                // у `response` множитель задержки верен до u
                assert!(size < 1e-14, "{ch:?} {pade} {omega}: {size:e}");
                assert_eq!((got.phase_trust(), got.modulus_trust()), (p.phase, p.modulus));
            }
        }
    }
}

#[test]
fn m_e_001_zero_numerators() {
    // W типа 3 с K = 0: h и Φ — MSG-013; x — только при G = 0
    let zero: Cell<'_> = (W, 3, &["0", "1"]);
    let gain: Cell<'_> = (G, 20, &["1"]);
    for pade in [false, true] {
        let plain = linear(&[zero], P4).unwrap();
        let local = linear(&[zero, gain], P4).unwrap();
        for ch in Channel::ALL {
            let e = build(&plain, ch, pade).unwrap_err();
            assert_eq!(e, BuildError::ZeroNumerator(ch));
            assert_eq!(e.message(), "MSG-013");
        }
        assert!(build(&local, H_, pade).is_err() && build(&local, Channel::Closed, pade).is_err());
        let x = build(&local, X_, pade).unwrap().at(1.0).unwrap();
        assert_eq!(x.modulus(), Ok(1.0));
    }
}

/// UC-04: T = 1,17; 0,73; 0,37, K = 0,4·K_кр = 4,07395804656.
fn uc04(tau: &str) -> String {
    format!("4.07395804656*exp(-{tau}p)/((1.17p+1)(0.73p+1)(0.37p+1))")
}

#[test]
fn m_e_003_uc_04() {
    let gamma = |tau: &str, compat: bool, order| {
        let w = uc04(tau);
        let m = linear(&[(W, 21, &[w.as_str()])], order).unwrap();
        let ch = build(&m, H_, compat).unwrap();
        let f = Phase::track(&ch, 1e4, &()).unwrap();
        let m = margins(&f, Range::PANEL, &()).unwrap();
        let cut = m.cut.value().unwrap();
        (cut.omega, cut.phase_margin().unwrap(), m.critical.value().unwrap().gain_margin())
    };
    let (omega, g0, gain) = gamma("0", false, P4);
    near(omega, 1.671_394_817_01, 1e-11);
    near(g0, 34.688_314_603, 1e-10);
    near(gain, 7.958_800_173, 1e-9);
    let (_, exact, _) = gamma("0.351", false, P4);
    near(exact, 1.075_196_613_70, 1e-9);
    let (_, p2, _) = gamma("0.351", true, P2);
    near(p2 - exact, 0.005_416_716_894, 1e-9);
}

#[test]
fn uc_01_and_uc_03() {
    // UC-01: W = 2/(2,9p² + 0,85p + 1)
    let cells: [Cell<'_>; 1] = [(W, 21, &["2/(2.9p^2+0.85p+1)"])];
    let c = channel(&cells, H_);
    let f = Phase::track(&c, 1e4, &()).unwrap();
    let m = margins(&f, Range::PANEL, &()).unwrap();
    let cut = m.cut.value().unwrap();
    near(cut.omega, 0.985_436_586, 1e-9);
    near(cut.phase.degrees.unwrap(), -155.240_485, 1e-8);
    assert!(m.critical.value().is_none() && m.critical.is_complete());
    let top = *peak(&c, 1e4, &()).unwrap().value().unwrap();
    near(top.omega, 0.549_429_495, 1e-9);
    near(top.value, 4.137_847_851, 1e-9);
    // UC-03: K_кр = −1/U на отрицательной полуоси
    for (w, omega, gain) in [
        ("1/((1.17p+1)(0.73p+1)(0.37p+1))", 2.680_141_390, 10.184_895_116),
        ("1/(p(0.73p+1)(0.37p+1))", 1.924_144_607, 4.072_565_716),
    ] {
        let c = channel(&[(W, 21, &[w])], H_);
        let f = Phase::track(&c, 1e2, &()).unwrap();
        let r = crossings(&f, Range::TABLE, AxisLine::Real, &()).unwrap();
        assert_eq!((r.points.len(), r.gaps.len()), (1, 0));
        near(r.points[0].omega, omega, 1e-9);
        near(-1.0 / r.points[0].value, gain, 1e-9);
    }
}

#[test]
fn order_sixty_and_letters_free_indicators() {
    // Порядок 60: четыре звена-формулы по 15
    let link = "1/(p+1)^15";
    let one = "1/(p+2)^15";
    let m = linear(&[(W, 21, &[link]), (R, 21, &[one]), (H, 21, &[link]), (G, 21, &[one])], P4);
    let m = m.unwrap();
    assert_eq!(m.order(), 60);
    for ch in Channel::ALL {
        let f = m.frequency(ch).unwrap();
        let phase = Phase::track(&f, 100.0, &()).unwrap();
        assert!(phase.gap(100.0).is_none());
        let t = frequency_table(&phase, Range::TABLE, &()).unwrap();
        assert!(t.cut.is_complete() && t.minus.is_complete(), "{ch:?}");
    }
}

#[test]
fn m_k_101_closed_channel() {
    // Φ = 4/(p² + p + 5) с единичной обратной связью
    let c = channel(&[(W, 21, &["4/(p^2+p+1)"])], Channel::Closed);
    let top = *peak(&c, 1e4, &()).unwrap().value().unwrap();
    near(top.ratio.unwrap(), 2.294_157_338_706, 1e-12);
    let band = bandwidth(&c, 1e4, &()).unwrap();
    assert!(matches!(band.found, Found::At(w) if (w - 3.350_643_523_793).abs() < 1e-11));
}

#[test]
fn o_15_marks_follow_the_links() {
    // G = e^(−2¹²⁰p)/(1 + p): у x модуль недостоверен
    let tau = format!("exp(-{}p)/(p+1)", tay4_core::math::ldexp(1.0, 120));
    let c = channel(&[(W, 21, &["1/(p+1)"]), (G, 21, &[tau.as_str()])], X_);
    let p = c.at(1.0).unwrap();
    assert_eq!((p.phase_trust(), p.modulus_trust()), (Trust::Unreliable, Trust::Unreliable));
    let _ = (R, H);
}
