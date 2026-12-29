use tay4_core::pade::PadeOrder::{P2, P4, P10};
use tay4_core::{Complex, ComplexDd, EPS_ZERO};

use super::*;
use crate::Value;
use crate::error::RangeReason;
use crate::testing::{Cell, close, f, letters, linear, variant};
use Position::{G, H, InF, InG, InV, InZ, N, R, W};

const LAG: Cell<'static> = (W, 3, &["1", "1"]);

fn poly(b: &Bounded) -> Vec<f64> {
    f(b.poly().coeffs())
}

/// D, числитель и знаменатель Wраз.
fn system(cells: &[Cell<'_>], pade: PadeOrder, opening: Opening) -> [Vec<f64>; 3] {
    let m = linear(cells, pade).unwrap();
    let (n, d) = m.channel(Channel::Open(opening)).unwrap();
    [poly(m.characteristic()), poly(&n), poly(&d)]
}

#[test]
fn m_b_036_golden_systems() {
    let [d, n, q] = system(&[(W, 3, &["2", "1"])], P4, Opening::H);
    assert_eq!((d, n, q), (vec![1.0, 3.0], vec![0.0, 2.0], vec![1.0, 1.0]));

    let cells: [Cell<'_>; 2] = [(W, 5, &["1", "0.5", "1", "2"]), (R, 6, &["2", "0.5"])];
    let [d, n, q] = system(&cells, P4, Opening::H);
    close(&n, &[0.0, 0.0, 0.0625, -2.375, 40.0, -330.0, 840.0, 3360.0]);
    close(&q, &[0.125, 5.1875, 97.5625, 977.5, 4665.0, 5460.0, 1680.0, 0.0]);
    close(&d, &[0.125, 5.1875, 97.625, 975.125, 4705.0, 5130.0, 2520.0, 3360.0]);

    let w9: Cell<'_> = (W, 9, &["1.5", "0.3", "0.4", "0.2", "1", "0.8", "0.5"]);
    let [d, n, q] = system(&[w9, (G, 3, &["0.5", "0.2"])], P2, Opening::H);
    close(&n, &[0.0, 0.00216, -0.0162, -0.144, 1.575, 11.7, 18.0]);
    close(&q, &[0.01152, 0.34272, 4.0092, 19.773, 35.595, 37.5, 18.0]);
    close(&d, &[0.01152, 0.34488, 3.993, 19.629, 37.17, 49.2, 36.0]);

    let cells: [Cell<'_>; 2] = [(W, 3, &["5", "1"]), (R, 6, &["1", "1"])];
    let [d, n, q] = system(&cells, P4, Opening::X);
    assert_eq!((d, n, q), (vec![1.0, 6.0, 5.0], vec![0.0, 5.0, 5.0], vec![1.0, 1.0, 0.0]));
}

#[test]
fn m_b_036_scenarios() {
    // UC-01: W типа 12
    let mut p = ["0"; 20];
    [p[0], p[9], p[17], p[18], p[19]] = ["1", "2", "2.9", "0.85", "1"];
    let [d, n, q] = system(&[(W, 12, &p)], P4, Opening::H);
    close(&d, &[2.9, 0.85, 3.0]);
    close(&n, &[0.0, 0.0, 2.0]);
    close(&q, &[2.9, 0.85, 1.0]);
    // UC-03, схема А, K = 1: T = 1,17; 0,73; 0,37
    let cells: [Cell<'_>; 2] = [(W, 5, &["1", "0", "0.73", "0.37"]), (R, 3, &["1", "1.17"])];
    let [d, ..] = system(&cells, P4, Opening::H);
    close(&d, &[0.316_017, 1.5571, 2.27, 2.0]);
}

#[test]
fn m_b_032_orders_with_pade() {
    let order = |cells: &[Cell<'_>], pade| linear(cells, pade).unwrap().order();
    let w5: Cell<'_> = (W, 5, &["1", "0.5", "1", "2"]);
    assert_eq!(order(&[w5, (R, 6, &["1", "1"])], P4), 7);
    let w9: Cell<'_> = (W, 9, &["1", "0.5", "1", "2", "1", "1", "1"]);
    assert_eq!(order(&[w9, (G, 3, &["1", "2"])], P2), 6);
    let w4: Cell<'_> = (W, 4, &["1", "1", "1", "2", "0.5"]);
    assert_eq!(order(&[w4, (R, 2, &["1", "1", "1", "1"])], P4), 9);
    // Каждое запаздывание даёт свою дробь: τ не складываются
    assert_eq!(order(&[w5, (H, 20, &["1", "0.5"]), (G, 20, &["0.5", "1"])], P10), 32);
}

#[test]
fn m_b_035_block_order_does_not_matter() {
    let mut v = variant(&[LAG, (R, 6, &["2", "0.5"]), (N, 3, &["1", "0.1"])]);
    let build = |v: &Variant| LinearModel::build(v, &LetterValues::default(), P4).unwrap();
    let a = build(&v);
    v.set_order(Some(BlockOrder::NR));
    assert_eq!(a, build(&v));
}

#[test]
fn m_b_035_parts_add_up() {
    let m = linear(&[LAG, (R, 6, &["2", "0.5"]), (G, 3, &["0.5", "0.2"])], P4).unwrap();
    let [p0, pg, ph, pf] = m.parts();
    assert_eq!(&p0.add(pg).unwrap().add(ph).unwrap(), m.characteristic());
    assert_eq!(m.channel(Channel::Closed).unwrap(), (pf.clone(), m.characteristic().clone()));
    assert_eq!(m.pade(), P4);
    assert_eq!(m.links()[1].order(), 1);
    // K∞: R = 2(0,5p + 1)/p → 1; G строго правильное → 0
    assert_eq!(f(m.direct()), [0.0, 1.0, 1.0, 0.0]);
}

fn loop_error(cells: &[Cell<'_>]) -> BuildError {
    linear(cells, P4).unwrap_err()
}

#[test]
fn m_b_034_direct_loop() {
    let degenerate = BuildError::DirectLoop(LoopReason::DegenerateLoop);
    let zero = BuildError::DirectLoop(LoopReason::ZeroCharacteristic);
    // R = G = −1: K = +1
    let m = linear(&[LAG, (R, 1, &["-1"]), (G, 1, &["-1"])], P4).unwrap();
    assert_eq!(m.loop_gain(), 1.0.into());
    // D = −1 и D = 1: понижение степени, не ноль
    assert_eq!(loop_error(&[LAG, (R, 1, &["-1"]), (G, 1, &["1"])]), degenerate);
    assert_eq!(loop_error(&[LAG, (G, 1, &["-1"])]), degenerate);
    // G = −(p+2)/(p+1): D ≡ 0
    assert_eq!(loop_error(&[LAG, (G, 21, &["-(p+2)/(p+1)"])]), zero);
    // Прямые коэффициенты, а не статические
    let r: Cell<'_> = (R, 18, &["-1", "1", "0.5"]);
    assert_eq!(loop_error(&[LAG, r, (G, 1, &["0.5"])]), degenerate);
    let m = linear(&[LAG, (R, 18, &["-2", "1", "2"]), (G, 1, &["0.5"])], P4).unwrap();
    assert_eq!(m.loop_gain(), (-0.5).into());
    // G = −1 + 2⁻³⁵: 1 + K ≠ 0, но меньше η
    let near = Value::parse("-0.9999999999709").unwrap();
    let mut v = variant(&[LAG]);
    v.set_param(G, 1, 0, near).unwrap();
    assert_eq!(LinearModel::build(&v, &LetterValues::default(), P4), Err(degenerate.clone()));
    // Запаздывание в G отказа не снимает
    assert_eq!(loop_error(&[LAG, (R, 1, &["-1"]), (G, 20, &["1", "0.1"])]), degenerate);
    let m = linear(&[LAG, (G, 20, &["1", "0.1"])], P4).unwrap();
    // K = +1: D₀ = 2d₀
    let [p0, ..] = m.parts();
    let lead = |b: &Bounded| b.poly().coeffs()[0].to_f64();
    assert_eq!(lead(m.characteristic()), 2.0 * lead(p0));
}

#[test]
fn m_b_060_noise_in_all_coefficients() {
    // δ = 2⁻⁵⁰: все коэффициенты D — в пределах порога
    let delta = tay4_core::math::ldexp(1.0, -50);
    let x = |a: f64| crate::Scalar::try_from(a).unwrap();
    let v = variant(&[LAG, (G, 21, &["-(p+A)/(p+1)"])]);
    let mut l = letters(["0", "0", "0", "0"]);
    l.a = x(2.0 + delta);
    let zero = BuildError::DirectLoop(LoopReason::ZeroCharacteristic);
    assert_eq!(LinearModel::build(&v, &l, P4), Err(zero));
    // Заметно больше порога — только понижение степени
    l.a = x(2.0 + 16.0 * EPS_ZERO);
    let drop = BuildError::DirectLoop(LoopReason::DegenerateLoop);
    assert_eq!(LinearModel::build(&v, &l, P4), Err(drop));
}

#[test]
fn m_b_040_out_of_range() {
    // Три дроби с τ = 10⁻¹⁰ и T = 10⁻²⁰: D₀ = 10⁻³²⁶
    let cells: [Cell<'_>; 4] = [
        (W, 5, &["1", "1e-10", "1e-3", "1e-3"]),
        (R, 3, &["1", "1e-20"]),
        (H, 20, &["1", "1e-10"]),
        (G, 20, &["1", "1e-10"]),
    ];
    let low = BuildError::Range { link: None, reason: RangeReason::TooSmall };
    assert_eq!(linear(&cells, P10), Err(low));
    assert!(linear(&cells, P4).is_ok());
}

#[test]
fn m_b_040_unit_factor_keeps_refusals_and_bits() {
    // K = 10⁻³⁰⁰ ниже 2⁻⁹⁶⁹: единичные R, H и d_G отказа не снимают
    let low = BuildError::Range { link: None, reason: RangeReason::TooSmall };
    assert_eq!(linear(&[(W, 13, &["1e-300"])], P4), Err(low));
    // То же произведение, что подряд, до бита — и у минус-нуля
    let b = |c: &[f64]| Bounded::from(&Poly::new(c.to_vec()).unwrap());
    let bits = |p: &Bounded| -> Vec<_> {
        let c = p.poly().coeffs().iter();
        c.map(|x| (x.hi().to_bits(), x.lo().to_bits())).collect()
    };
    let one = b(&[1.0]);
    let odd = b(&[2.0, -0.0, 0.1]).mul(&b(&[1.0 / 3.0])).unwrap().neg();
    for f in [
        [&one, &odd, &one, &one],
        [&odd, &one, &one, &one],
        [&one, &one, &one, &one],
        [&one, &odd, &one, &odd],
    ] {
        let (got, want) = (assemble(&f).unwrap(), Bounded::product(&f).unwrap());
        assert_eq!((bits(&got), got.majorant()), (bits(&want), want.majorant()));
    }
    let tiny = b(&[1.0, 1e-300]);
    assert!(assemble(&[&tiny, &one]).is_err() && assemble(&[&one, &tiny]).is_err());
}

#[test]
fn m_b_040_range_of_the_order_60_system() {
    let v = variant(&[
        (W, 21, &["exp(-0.8p)/(0.5p+1)^9"]),
        (R, 21, &["5(0.3p+1)^9/(0.05p+1)^9"]),
        (H, 21, &["exp(-0.3p)/(0.2p+1)^9"]),
        (G, 21, &["0.3exp(-0.1p)/(0.1p+1)^3"]),
    ]);
    let m = LinearModel::build(&v, &LetterValues::default(), P10).unwrap();
    assert_eq!(m.order(), 60);
    let d = poly(m.characteristic());
    assert!((d[0] / 1.238e-40 - 1.0).abs() < 1e-3, "{:e}", d[0]);
    assert!((d[60] / 2.260e36 - 1.0).abs() < 1e-3, "{:e}", d[60]);
}

#[test]
fn m_b_061_common_p() {
    let w = "p/((p+1)(p+2))";
    let m = linear(&[(W, 21, &[w]), (R, 6, &["1", "1"])], P4).unwrap();
    let h = Channel::Open(Opening::H);
    let (n, d) = m.channel(h).unwrap();
    assert_eq!((poly(&n), poly(&d)), (vec![0.0, 1.0, 1.0, 0.0], vec![1.0, 3.0, 2.0, 0.0]));
    let r = m.reduced(h).unwrap();
    assert_eq!((poly(&r.num), poly(&r.den), r.cancelled), (vec![1.0, 1.0], vec![1.0, 3.0, 2.0], 1));
    // Исходные многочлены и порядок прежние
    assert_eq!(m.order(), 3);
    assert_eq!(poly(&m.channel(h).unwrap().1).len(), 4);
}

#[test]
fn m_b_061_zero_numerator_by_channel() {
    let [h, x, closed] = Channel::ALL;
    let of = |g: &'static [&str]| linear(&[(W, 3, &["0", "1"]), (G, 1, g)], P4).unwrap();
    let m = of(&["0"]);
    for c in [h, x, closed] {
        assert_eq!(m.reduced(c), Err(BuildError::ZeroNumerator(c)));
    }
    // G = 1: у x числитель не нулевой, W_x = 1
    let m = of(&["1"]);
    assert_eq!(m.reduced(h), Err(BuildError::ZeroNumerator(h)));
    assert_eq!(m.reduced(closed), Err(BuildError::ZeroNumerator(closed)));
    let r = m.reduced(x).unwrap();
    assert_eq!((poly(&r.num), poly(&r.den)), (vec![1.0, 1.0], vec![1.0, 1.0]));
    // Формула с нулевым числителем — то же звено: знаменатель на месте
    for (formula, kind, same) in [
        ("0/(p+1)", 3, &["0", "1"][..]),
        ("0*exp(-0.5p)/((0.73p+1)(0.37p+1))", 5, &["0", "0.5", "0.73", "0.37"]),
    ] {
        let f = linear(&[(W, 21, &[formula])], P4).unwrap();
        let t = linear(&[(W, kind, same)], P4).unwrap();
        assert_eq!((f.order(), poly(f.characteristic()).len()), (t.order(), t.order() + 1));
        for (x, y) in poly(f.characteristic()).iter().zip(poly(t.characteristic())) {
            assert!((x - y).abs() <= 1e-15 * y.abs(), "{formula}: {x} и {y}");
        }
    }
    let e = linear(&[(W, 21, &["0"])], P4).unwrap_err();
    assert_eq!(crate::testing::bad_positions(&e), [W]);
}

#[test]
fn m_b_061_small_coefficients_are_not_zero() {
    let h = Channel::Open(Opening::H);
    let mut p = ["0"; 20];
    [p[0], p[9], p[18], p[19]] = ["1", "1e-11", "1", "1e-11"];
    let r = linear(&[(W, 12, &p)], P4).unwrap().reduced(h).unwrap();
    assert_eq!((poly(&r.num), poly(&r.den)), (vec![1e-11], vec![1.0, 1e-11]));
    // K = 10⁻¹³: считается при обоих порядках Паде (Q-032)
    for pade in [P2, P4] {
        let w: Cell<'_> = (W, 5, &["1e-13", "0.5", "1", "1"]);
        assert!(linear(&[w], pade).unwrap().reduced(h).is_ok());
    }
}

/// Значение многочлена в точке комплексной плоскости.
fn at(p: &[f64], s: Complex) -> ComplexDd {
    let s = ComplexDd::from(s);
    p.iter().fold(ComplexDd::ZERO, |z, &a| z * s + Complex::new(a, 0.0).into())
}

#[test]
fn m_b_041_other_inputs() {
    // W = 2/(s+1), R = (s+2)/(s+3), H = 1/(0,5s+1), G = 0,4/(s+0,5)
    let m = linear(
        &[
            (W, 21, &["2/(p+1)"]),
            (R, 21, &["(p+2)/(p+3)"]),
            (H, 21, &["1/(0.5p+1)"]),
            (G, 21, &["0.4/(p+0.5)"]),
        ],
        P4,
    )
    .unwrap();
    let s = Complex::new(0.3, 0.7);
    let value = |input, order| {
        let n = m.from_input(input, order).unwrap().unwrap();
        (at(&poly(&n), s) / at(&poly(m.characteristic()), s)).to_f64()
    };
    let near = |z: Complex, re: f64, im: f64| {
        assert!((z.re - re).abs() < 1e-10 && (z.im - im).abs() < 1e-10, "{z:?}");
    };
    near(value(InV, BlockOrder::RN), 0.687_759_195_3, -0.096_288_440_1);
    near(value(InV, BlockOrder::NR), 0.494_243_954_8, -0.026_061_437_5);
    for order in [BlockOrder::RN, BlockOrder::NR] {
        // y = f·Φ; y/g + H·y/f = 1 и y/z = −H·y/f
        let [yf, yg, yz] = [InF, InG, InZ].map(|i| value(i, order));
        let h = Complex::new(1.0, 0.0) / Complex::new(0.5 * s.re + 1.0, 0.5 * s.im);
        let sum = yg + h * yf;
        near(sum, 1.0, 0.0);
        let back = yz + h * yf;
        near(back, 0.0, 0.0);
        assert_eq!(m.from_input(W, order), Ok(None));
    }
    assert_eq!(value(InF, BlockOrder::RN), value(InV, BlockOrder::NR));
}
