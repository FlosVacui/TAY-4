use tay4_core::math::ldexp;
use tay4_core::pade::PadeOrder::{P4, P10};

use super::*;
use crate::testing::{Cell, letters, linear, variant};
use crate::{LinearModel, Scalar};
use Position::{G, H, InF, InG, InV, InZ, R, W};

const H_: Channel = Channel::Open(Opening::H);
const X_: Channel = Channel::Open(Opening::X);

fn point(cells: &[Cell<'_>], channel: Channel, omega: f64) -> ChannelPoint {
    linear(cells, P4).unwrap().response().at(omega).unwrap().channel(channel).unwrap()
}

fn value(p: &ChannelPoint) -> Complex {
    p.value().unwrap().unwrap().to_complex().unwrap()
}

#[track_caller]
fn near(z: Complex, re: f64, im: f64) {
    let scale = re.abs().max(im.abs());
    let ok = (z.re - re).abs() <= 1e-9 * scale && (z.im - im).abs() <= 1e-9 * scale;
    assert!(ok, "{z:?} ≠ {re} + {im}j");
}

/// Схема контрольной таблицы М-B-051: три запаздывания.
const THREE_DELAYS: [Cell<'static>; 4] = [
    (W, 21, &["exp(-0.5p)/((p+1)(2p+1))"]),
    (R, 21, &["2(0.5p+1)/p"]),
    (H, 21, &["exp(-0.1p)/(0.1p+1)"]),
    (G, 21, &["0.5exp(-0.05p)/(0.2p+1)"]),
];

#[test]
fn m_b_051_table() {
    let table = [
        (
            0.1,
            [
                (1.751_636_741, -0.827_537_211_9),
                (-5.842_349_053, -28.570_946_76),
                (0.668_628_228_9, -0.086_881_662_87),
            ],
        ),
        (
            1.0,
            [
                (-0.425_145_769_2, -0.067_054_925_52),
                (-0.361_719_527_2, -0.698_375_567_8),
                (-0.665_586_381_1, -0.339_959_712_4),
            ],
        ),
        (
            10.0,
            [
                (-0.003_496_430_431, 0.001_158_384_492),
                (-0.055_873_449_71, -0.219_960_869_7),
                (-0.000_555_572_843_6, -0.005_197_673_045),
            ],
        ),
    ];
    let m = linear(&THREE_DELAYS, P4).unwrap();
    for (omega, want) in table {
        let terms = m.response().at(omega).unwrap();
        for (channel, (re, im)) in Channel::ALL.into_iter().zip(want) {
            let p = terms.channel(channel).unwrap();
            near(value(&p), re, im);
            assert_eq!((p.phase, p.modulus), (Trust::Reliable, Trust::Reliable));
        }
    }
}

#[test]
fn m_b_006_closed_loop_value() {
    // W = 2/(p+1), R = H = 1, ω = 1: Φ = 0,6 − 0,2j; W_h = 1 − j
    let cells: [Cell<'_>; 1] = [(W, 3, &["2", "1"])];
    near(value(&point(&cells, Channel::Closed, 1.0)), 0.6, -0.2);
    near(value(&point(&cells, H_, 1.0)), 1.0, -1.0);
    near(value(&point(&cells, X_, 1.0)), 1.0, -1.0);
}

#[test]
fn m_b_052_pade_response() {
    let m = linear(&THREE_DELAYS, P10).unwrap();
    let (exact, pade) = (m.response(), m.response_pade());
    for omega in [0.1, 1.0, 3.0] {
        let (a, b) = (exact.at(omega).unwrap(), pade.at(omega).unwrap());
        for c in Channel::ALL {
            // Паде 10 при ωτ ≤ 1,5 неотличима от точного запаздывания
            let (x, y) = (value(&a.channel(c).unwrap()), value(&b.channel(c).unwrap()));
            assert!((x - y).abs() < 1e-13 * x.abs(), "ω = {omega}, {c:?}");
        }
        for order in [BlockOrder::RN, BlockOrder::NR] {
            for i in [InF, InG, InV, InZ] {
                let of = |t: &JwTerms| value(&t.from_input(i, order).unwrap().unwrap());
                assert!((of(&a) - of(&b)).abs() < 1e-13 * of(&a).abs(), "{i}, {order:?}");
            }
        }
    }
    // Паде 4 при большом ωτ — другая модель: фаза расходится, модуль дроби — нет
    let m = linear(&[(W, 5, &["1", "2", "1", "1"])], P4).unwrap();
    let of = |r: Response| value(&r.at(9.0).unwrap().channel(H_).unwrap());
    let (x, y) = (of(m.response()), of(m.response_pade()));
    assert!((x - y).abs() > 0.1 * x.abs());
    assert!((x.abs() / y.abs() - 1.0).abs() < 1e-14);
}

#[test]
fn m_b_041_inputs_at_jw() {
    // y/g + H·y/f = 1, y/z = −H·y/f, y/v(NR) = y/f, y/v(RN)·R = y/f
    let terms = linear(&THREE_DELAYS, P4).unwrap().response().at(2.0).unwrap();
    for order in [BlockOrder::RN, BlockOrder::NR] {
        let of = |i| value(&terms.from_input(i, order).unwrap().unwrap());
        let e = Complex::new(tay4_core::math::cos(0.2), -tay4_core::math::sin(0.2));
        let h = e / Complex::new(1.0, 0.2);
        near(of(InG) + h * of(InF), 1.0, 0.0);
        assert!((of(InZ) + h * of(InF)).abs() < 1e-15);
        let r = Complex::new(2.0, 2.0) / Complex::new(0.0, 2.0);
        let v = if order == BlockOrder::RN { of(InV) * r } else { of(InV) };
        assert!((v - of(InF)).abs() < 1e-15);
        assert!(terms.from_input(W, order).unwrap().is_none());
    }
    assert_eq!(terms.from_input(InF, BlockOrder::RN), terms.channel(Channel::Closed).map(Some));
}

#[test]
fn m_b_051_relative_zero() {
    // 10⁻⁶/(10⁻⁶p + 10⁻⁶): знаменатель мал, но не ноль; W(j) = 0,5 − 0,5j
    let cells: [Cell<'_>; 1] = [(W, 21, &["1e-6/(1e-6p+1e-6)"])];
    let p = point(&cells, H_, 1.0);
    assert!(!p.den_is_zero && !p.num_is_zero);
    near(value(&p), 0.5, -0.5);
}

#[test]
fn m_b_051_preliminary_code() {
    // Устранимый 0/0 и нулевой предел: B видит только нули в точке
    for w in ["(p^2+1)/((p^2+1)(p+1))", "(p^2+1)^2/((p^2+1)(p+1)^3)"] {
        let p = point(&[(W, 21, &[w])], H_, 1.0);
        assert!(p.den_is_zero && p.num_is_zero, "{w}");
        assert_eq!(p.value(), Ok(None));
    }
    // Числитель W_x — ноль в точке, но не тождество
    let cells: [Cell<'_>; 2] = [(W, 21, &["1/(p^2+3)"]), (G, 1, &["-0.5"])];
    let p = point(&cells, X_, 1.0);
    assert!(p.num_is_zero && !p.den_is_zero);
    assert_eq!(p.value(), Ok(Some(Scaled::ZERO)));
    near(value(&point(&cells, X_, 2.0)), -1.5, 0.0);
}

/// Система с запаздываниями-степенями двойки: в 16 знаков они не помещаются.
fn with_delays(cells: &[Cell<'_>], a: f64, b: f64) -> LinearModel {
    let mut l = letters(["0", "0", "0", "0"]);
    (l.a, l.b) = (Scalar::try_from(a).unwrap(), Scalar::try_from(b).unwrap());
    LinearModel::build(&variant(cells), &l, P4).unwrap()
}

#[test]
fn m_b_051_trust_of_modulus() {
    use Trust::{Reliable, Unreliable};
    let at = |m: &LinearModel, c| m.response().at(1.0).unwrap().channel(c).unwrap();
    let trust = |m: &LinearModel, c| (at(m, c).phase, at(m, c).modulus);

    // W_x = (e_W + e_G)/(1 + p): задержки разные, модуль недостоверен
    let lag: Cell<'_> = (W, 21, &["exp(-Bp)/(1+p)"]);
    let g: Cell<'_> = (G, 21, &["exp(-Ap)/(1+p)"]);
    let m = with_delays(&[lag, g], ldexp(1.0, 120), 0.0);
    assert_eq!(trust(&m, X_), (Unreliable, Unreliable));
    assert_eq!(trust(&m, H_), (Unreliable, Unreliable));
    assert_eq!(trust(&m, Channel::Closed), (Unreliable, Unreliable));

    // Та же задержка в W и G: у W_x она выносится за дробь
    let m = with_delays(&[lag, g], ldexp(1.0, 120), ldexp(1.0, 120));
    assert_eq!(trust(&m, X_), (Unreliable, Reliable));
    near(Complex::new(value(&at(&m, X_)).abs(), 0.0), 2.0_f64.sqrt(), 0.0);

    // Одна задержка в W: у h и x — общий множитель, у Φ — нет
    let m = with_delays(&[lag], 0.0, ldexp(1.0, 70));
    assert_eq!(trust(&m, H_), (Unreliable, Reliable));
    assert_eq!(trust(&m, X_), (Unreliable, Reliable));
    assert_eq!(trust(&m, Channel::Closed), (Unreliable, Unreliable));
    let p = value(&at(&m, H_));
    assert!((p.abs() - 0.5_f64.sqrt()).abs() < 1e-15);
    // y/g: числитель без задержки, знаменатель — с ней
    let terms = m.response().at(1.0).unwrap();
    let g_to_y = terms.from_input(InG, BlockOrder::RN).unwrap().unwrap();
    assert_eq!((g_to_y.phase, g_to_y.modulus), (Unreliable, Unreliable));

    // Задержка звена с нулевым числителем ни на что не влияет
    let zero_w: Cell<'_> = (W, 5, &["0", "B", "1", "1"]);
    let m = with_delays(&[zero_w, (G, 1, &["1"])], 0.0, ldexp(1.0, 70));
    assert_eq!(trust(&m, X_), (Reliable, Reliable));

    // Обе задержки W и H входят в T_H: их сумма — с задержкой G
    let h: Cell<'_> = (H, 20, &["1", "B"]);
    let m = with_delays(&[lag, h, g], 0.75, 0.375);
    assert_eq!(trust(&m, X_), (Reliable, Reliable));
    // (e^{−0,75j} + e^{−0,75j}·…)/…: общий множитель вынесен
    let z = value(&at(&m, X_));
    near(Complex::new(z.abs(), 0.0), 2.0_f64.sqrt(), 0.0);
}

#[test]
fn m_b_051_common_delay_is_separate() {
    let at = |m: &LinearModel, c, w| m.response().at(w).unwrap().channel(c).unwrap();
    let lag: Cell<'_> = (W, 21, &["exp(-Bp)/(1+p)"]);
    let g: Cell<'_> = (G, 21, &["exp(-Ap)/(1+p)"]);
    let h: Cell<'_> = (H, 20, &["1", "A"]);

    // τ только в W: у h и x числитель — тот же, что без запаздывания
    let (delayed, plain) = (with_delays(&[lag], 0.0, 0.3), with_delays(&[lag], 0.0, 0.0));
    for c in [H_, X_] {
        let (p, q) = (at(&delayed, c, 2.0), at(&plain, c, 2.0));
        assert_eq!((p.num, p.den), (q.num, q.den));
        assert_eq!((p.num_delay, p.den_delay), (0.3.into(), Dd::ZERO));
        // значение множитель содержит
        let e = Complex::new(tay4_core::math::cos(0.6), -tay4_core::math::sin(0.6));
        assert!((value(&p) - e * value(&q)).abs() < 1e-15);
    }
    // У Φ задержка числителя общая, у знаменателя — 1 и e^(−jωτ): выносить нечего
    let p = at(&delayed, Channel::Closed, 2.0);
    assert_eq!((p.num_delay, p.den_delay), (0.3.into(), Dd::ZERO));

    // Точная сумма τ_W + τ_H: в f64 она бы округлилась
    let m = with_delays(&[lag, h], 1e-9, 0.3);
    let p = at(&m, H_, 2.0);
    assert_eq!(p.num_delay, Dd::from_sum(0.3, 1e-9));
    assert_ne!(p.num_delay, Dd::from(0.3 + 1e-9));
    // Разные задержки слагаемых не выносятся, одинаковые — выносятся
    let p = at(&with_delays(&[lag, g], 0.5, 0.25), X_, 2.0);
    assert_eq!(p.num_delay, Dd::ZERO);
    let p = at(&with_delays(&[lag, g], 0.5, 0.5), X_, 2.0);
    assert_eq!(p.num_delay, 0.5.into());

    // Общая задержка недостоверна: дробь без неё — достоверна
    let p = at(&with_delays(&[lag], 0.0, ldexp(1.0, 70)), H_, 1.0);
    assert_eq!((p.phase, p.modulus), (Trust::Unreliable, Trust::Reliable));
    near(p.num.div(&p.den).unwrap().to_complex().unwrap(), 0.5, -0.5);
}

#[test]
fn m_b_050_second_delay_is_not_lost() {
    // Недостоверна только задержка H: признак доходит до канала (R-5.2-7)
    let cells: [Cell<'_>; 2] = [(W, 21, &["exp(-Ap)/(1+p)"]), (H, 20, &["1", "B"])];
    let p = with_delays(&cells, 1.0, 1e21).response().at(1.0).unwrap().channel(H_).unwrap();
    assert_eq!((p.phase, p.modulus), (Trust::Unreliable, Trust::Reliable));
}

#[test]
fn m_b_050_overflow_of_the_phase() {
    let m = with_delays(&[(W, 21, &["exp(-Ap)/(1+p)"])], 1e70, 0.0);
    let p = m.response().at(1e250).unwrap().channel(H_).unwrap();
    assert_eq!((p.phase, p.modulus), (Trust::Undefined, Trust::Undefined));
    assert_eq!(p.value(), Ok(None));
}

#[test]
fn frequency_domain() {
    let r = linear(&[(W, 3, &["1", "1"])], P4).unwrap().response();
    let fail = |w: f64| r.at(w).map(|_| ()).unwrap_err();
    assert_eq!(fail(0.0), Error::OutOfDomain);
    assert_eq!(fail(-1.0), Error::OutOfDomain);
    assert_eq!(fail(f64::NAN), Error::NotFinite);
    assert_eq!(fail(f64::INFINITY), Error::NotFinite);
    // Значение за пределом f64: (p+1)⁶⁰ при ω = 10⁶
    let r = linear(&[(W, 21, &["1/(p+1)^60"])], P4).unwrap().response();
    let p = r.at(1e6).unwrap().channel(H_).unwrap();
    let z = p.value().unwrap().unwrap();
    assert!((z.log10_abs() + 360.000_000_000_013).abs() < 1e-12);
}
