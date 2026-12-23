//! Свойства на случайных входах (`proptest`): точность против точных дробей,
//! симметрии, порядок и отсутствие паники на любых битах.
#![allow(clippy::unwrap_used, missing_docs)]

use core::f64::consts::{FRAC_PI_2, PI};

use proptest::prelude::*;
use tay4_core::axis::compat::{AxisGrid, finish_axes, str2};
use tay4_core::axis::{nice_axis, nice_ticks, tick_label};
use tay4_core::dd::{Dd, two_prod, two_prod_scaled, two_sum};
use tay4_core::math::{self, ldexp};
use tay4_core::pade::{PadeOrder, classify_delay, pade_fraction, phase_error};
use tay4_core::poly::{JwPoly, RBig, Reduced, Scaled, ScaledSum, reduce_ratio};
use tay4_core::spline::NaturalSpline;
use tay4_core::{Bounded, Complex, ComplexDd, Error, Poly, U, U_DD};

fn q(x: f64) -> RBig {
    RBig::try_from(x).unwrap()
}

fn qd(x: Dd) -> RBig {
    q(x.hi()) + q(x.lo())
}

fn f(x: &RBig) -> f64 {
    x.to_f64().value()
}

/// |a − b|/|b| в f64; при b = 0 — |a − b|.
fn rel(a: &RBig, b: &RBig) -> f64 {
    let d = f(&(a - b)).abs();
    if *b == RBig::ZERO { d } else { d / f(b).abs() }
}

/// Число с мантиссой из [1; 2) и порядком из диапазона.
fn scaled(e: core::ops::RangeInclusive<i32>) -> impl Strategy<Value = f64> {
    (any::<bool>(), 0..(1_u64 << 52), e).prop_map(|(neg, m, e)| {
        let x = ldexp(f64::from_bits((1023 << 52) | m), e);
        if neg { -x } else { x }
    })
}

fn dd(e: i32) -> impl Strategy<Value = Dd> {
    (scaled(-e..=e), scaled(-60..=-54)).prop_map(|(hi, r)| Dd::from_sum(hi, hi * r))
}

fn any_f64() -> impl Strategy<Value = f64> {
    prop_oneof![any::<u64>().prop_map(f64::from_bits), scaled(-20..=20), Just(0.0), Just(-0.0)]
}

fn poly(max: usize) -> impl Strategy<Value = Poly<f64>> {
    prop::collection::vec(prop_oneof![9 => scaled(-20..=20), 1 => Just(0.0)], 1..=max)
        .prop_map(|c| Poly::new(c).unwrap())
}

/// Худший найденный случай умножения double-double: 4,755u² (ревью 5.1).
#[test]
fn multiplication_exceeds_four_u_squared() {
    let word = |bits: u64, e: i32| ldexp(f64::from_bits((1023 << 52) | bits), e);
    let a = Dd::from_sum(word(0x0_00f3_c687_a774, 0), word(0xf_ffff_0cbd_0ae5, -54));
    let b = Dd::from_sum(word(0x0_0026_666a_e2f7, 0), word(0xf_fffe_7474_56c2, -54));
    let error = rel(&qd(a * b), &(qd(a) * qd(b))) / (U * U);
    assert!(error > 4.7 && error < 5.0, "{error}");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4096, ..ProptestConfig::default() })]

    #[test]
    fn error_free_transformations(a in scaled(-400..=400), b in scaled(-400..=400)) {
        let (s, e) = two_sum(a, b);
        prop_assert_eq!(q(s) + q(e), q(a) + q(b));
        let (p, e) = two_prod(a, b);
        prop_assert_eq!(q(p) + q(e), q(a) * q(b));
    }

    #[test]
    fn scaled_product_is_exact_or_refused(a in scaled(-1074..=1023), b in scaled(-1074..=1023)) {
        let exact = q(a) * q(b);
        let size = f(&(if exact < RBig::ZERO { -exact.clone() } else { exact.clone() }));
        match two_prod_scaled(a, b) {
            Ok((p, e)) => {
                prop_assert_eq!(q(p) + q(e), exact);
                prop_assert!(e.abs() <= p.abs() * U);
            }
            // граница решается по округлённому произведению
            Err(Error::RangeLow) => prop_assert!(size < ldexp(1.0, -969)),
            Err(Error::RangeHigh) => prop_assert!(size.is_infinite()),
            Err(e) => prop_assert!(false, "{e}"),
        }
    }

    #[test]
    fn double_double_accuracy(a in dd(30), b in dd(30)) {
        let (x, y) = (qd(a), qd(b));
        // умножение — 5u² (R-5.1-2), остальные операции — 4u²
        prop_assert!(rel(&qd(a * b), &(&x * &y)) <= 5.0 * U * U);
        prop_assert!(rel(&qd(a / b), &(&x / &y)) <= U_DD);
        prop_assert!(rel(&qd(a + b), &(&x + &y)) <= U_DD);
        prop_assert!(rel(&qd(a - b), &(&x - &y)) <= U_DD);
        prop_assert!(rel(&qd(a * b.hi()), &(&x * q(b.hi()))) <= U_DD);
        // сложение с f64 — ошибка относительно слагаемых
        let err = f(&(qd(a + b.hi()) - (&x + q(b.hi())))).abs();
        prop_assert!(err <= U_DD * (a.hi().abs() + b.hi().abs()));
        prop_assert_eq!(a.checked_mul(b), Ok(a * b));
        prop_assert!(rel(&qd(a.checked_div(b).unwrap()), &(&x / &y)) <= U_DD);
        for r in [a * b, a / b, a + b, a - b, a * b.hi()] {
            prop_assert_eq!(r.hi(), r.hi() + r.lo(), "нормализация");
        }
        prop_assert_eq!(a < b, x < y);
    }

    #[test]
    fn scaled_never_panics(
        a in (any_f64(), any_f64(), any::<i32>()),
        b in (any_f64(), any_f64(), any::<i32>()),
    ) {
        let new = |(re, im, e): (f64, f64, i32)| Scaled::new(Complex::new(re, im).into(), e);
        let (Ok(x), Ok(y)) = (new(a), new(b)) else { return Ok(()) };
        let sum = ScaledSum::from(x).add(&y.into());
        for z in [x.add(&y), x.mul(&y), x.div(&y), sum.map(|s| *s.value())].into_iter().flatten() {
            prop_assert!(z.mantissa().is_finite() && z.exponent().abs() <= 1 << 30);
            prop_assert!(z.is_zero() || z.log10_abs().is_finite());
            let _ = (z.to_complex(), z.arg());
        }
        // Порядки складываются без переноса через край.
        if let (Ok(z), false) = (x.mul(&y), x.is_zero() || y.is_zero()) {
            let e = i64::from(x.exponent()) + i64::from(y.exponent());
            prop_assert!((i64::from(z.exponent()) - e).abs() <= 1);
        }
    }

    #[test]
    fn complex_accuracy(a in dd(8), b in dd(8), c in dd(8), d in dd(8)) {
        let (z, w) = (ComplexDd::new(a, b), ComplexDd::new(c, d));
        let back = (z / w) * w - z;
        prop_assert!(back.abs() <= 64.0 * U_DD * z.abs());
        let (z, w) = (z.to_f64(), w.to_f64());
        prop_assert!(((z / w) * w - z).abs() <= 16.0 * U * z.abs());
        prop_assert!(((z * w).abs() / (z.abs() * w.abs()) - 1.0).abs() < 1e-14);
    }

    #[test]
    fn atan2_symmetries(y in scaled(-60..=60), x in scaled(-60..=60)) {
        let a = math::atan2(y, x);
        prop_assert_eq!(math::atan2(-y, x), -a);
        prop_assert!(a.abs() <= PI);
        let acute = if x > 0.0 { a.abs() } else { PI - a.abs() };
        prop_assert!(acute <= FRAC_PI_2);
        // Точное тождество округляется не больше чем на 1 ULP каждого слагаемого.
        let turned = math::atan2(y.abs(), -x);
        prop_assert!((turned + a.abs() - PI).abs() <= 1e-15);
        let swapped = math::atan2(x.abs(), y.abs()) + math::atan2(y.abs(), x.abs());
        prop_assert!((swapped - FRAC_PI_2).abs() <= 5e-16);
        // Масштаб аргументов не меняет ни одного бита.
        prop_assert_eq!(math::atan2(ldexp(y, 300), ldexp(x, 300)), a);
        prop_assert_eq!(math::atan2(ldexp(y, -900), ldexp(x, -900)), a);
    }

    #[test]
    fn atan2_never_panics(y in any_f64(), x in any_f64()) {
        let a = math::atan2(y, x);
        prop_assert_eq!(a.is_nan(), y.is_nan() || x.is_nan());
        prop_assert!(a.is_nan() || (a.abs() <= PI && a.is_sign_negative() == y.is_sign_negative()));
    }

    #[test]
    fn product_against_exact(a in poly(12), b in poly(12)) {
        let (x, y) = (Bounded::from(&a), Bounded::from(&b));
        let got = x.mul(&y).unwrap();
        let want = x.poly().to_exact().mul(&y.poly().to_exact()).unwrap();
        let cn = 8.0 * (got.degree() as f64 + 1.0);
        for ((g, w), m) in got.poly().to_exact().coeffs().iter().zip(want.coeffs()).zip(got.majorant()) {
            prop_assert!(f(&(g - w)).abs() <= cn * U_DD * m);
            prop_assert!(f(w).abs() <= m * (1.0 + 1e-14));
        }
    }

    #[test]
    fn sum_against_exact(a in poly(10), b in poly(10)) {
        let (x, y) = (Bounded::from(&a), Bounded::from(&b));
        let got = x.add(&y).unwrap();
        prop_assert_eq!(got.poly().to_exact(), x.poly().to_exact().add(&y.poly().to_exact()).unwrap());
        prop_assert!(x.add(&x.neg()).unwrap().is_zero());
        prop_assert_eq!(x.add(&x.neg()).unwrap().reduce_degree().degree(), 0);
    }

    #[test]
    fn value_on_the_axis_against_exact(a in poly(20), w in scaled(-12..=12)) {
        let z = JwPoly::from(&a.to_dd()).at(w).unwrap();
        let (re, im) = a.coeffs().iter().fold((RBig::ZERO, RBig::ZERO), |(re, im), &c| {
            (q(c) - &im * q(w), re * q(w))
        });
        let bound = a.coeffs().iter().fold(0.0, |s, c| s * w.abs() + c.abs());
        let t = 8.0 * (a.degree() as f64 + 1.0) * U_DD * bound;
        let part = |d: Dd| qd(d) * q(ldexp(1.0, z.exponent()));
        prop_assert!(f(&(part(z.mantissa().re) - re)).abs() <= t);
        prop_assert!(f(&(part(z.mantissa().im) - im)).abs() <= t);
        let top = z.mantissa().to_f64();
        prop_assert!(z.is_zero() || (0.5..=1.0).contains(&top.re.abs().max(top.im.abs())));
    }

    #[test]
    fn common_p_is_cancelled(a in poly(8), b in poly(8), k in 0..4_usize) {
        // Домножение на pᵏ возвращается сокращением. Свободные члены — ненулевые.
        let nonzero = |p: &Poly<f64>| {
            let mut c = p.coeffs().to_vec();
            *c.last_mut().unwrap() = 1.0;
            c
        };
        let raise = |c: &[f64], k: usize| {
            let mut c = c.to_vec();
            c.extend(vec![0.0; k]);
            Bounded::from(&Poly::new(c).unwrap())
        };
        let (a, b) = (nonzero(&a), nonzero(&b));
        let r = reduce_ratio(&raise(&a, k), &raise(&b, k));
        prop_assert_eq!(r, Reduced::Ratio { num: raise(&a, 0), den: raise(&b, 0), cancelled: k });
    }

    #[test]
    fn pade_approximates_the_delay(tau in 1e-3..3.0_f64, w in 1e-3..2.0_f64, i in 0..5_usize) {
        let o = PadeOrder::ALL[i];
        let p = pade_fraction(o, tau).unwrap();
        let z = JwPoly::from(&p.num).at(w).unwrap().div(&JwPoly::from(&p.den).at(w).unwrap()).unwrap();
        let z = z.to_complex().unwrap();
        prop_assert!((z.abs() - 1.0).abs() < 1e-15);
        // e^(−jωτ)·e^(jδφ)
        let phase = phase_error(o, w * tau).unwrap() - w * tau;
        let e = Complex::new(math::cos(phase), math::sin(phase));
        prop_assert!((z - e).abs() < 1e-14);
    }

    #[test]
    fn spline_passes_through_nodes(steps in prop::collection::vec((0.1..5.0_f64, -9.0..9.0_f64), 2..12)) {
        let mut x = 0.0;
        let (xs, ys): (Vec<_>, Vec<_>) = steps.iter().map(|&(h, y)| { x += h; (x, y) }).unzip();
        let s = NaturalSpline::new(xs.clone(), ys.clone()).unwrap();
        for (&x, &y) in xs.iter().zip(&ys) {
            prop_assert!((s.eval(x).unwrap() - y).abs() < 1e-11);
        }
        // Непрерывность: слева от внутреннего узла — то же значение.
        for (&x, &y) in xs.iter().zip(&ys).skip(1) {
            prop_assert!((s.eval(x.next_down()).unwrap() - y).abs() < 1e-11);
        }
    }

    #[test]
    fn ticks_cover_the_range(a in scaled(-40..=40), width in scaled(-30..=30), n in 1..=100_u32) {
        let b = a + width.abs();
        prop_assume!(b - a >= ldexp(a.abs().max(b.abs()), -40));
        let t = nice_ticks(a, b, n).unwrap();
        // Шаг из ряда 1–2–5 и не мельче заданного, если делений хватает и так.
        let digits = format!("{:e}", t.step());
        prop_assert!(["1", "2", "5"].contains(&digits.split('e').next().unwrap()), "{}", digits);
        let slack = ldexp(a.abs().max(b.abs()), -50);
        let raw = (b - a - slack) / f64::from(n);
        prop_assert!(t.step() >= raw * (1.0 - 1e-14) || t.count() <= 5);
        prop_assert!(t.count() >= 2);
        prop_assert!(t.step() <= (b - a) / f64::from(n) * 2.5 * (1.0 + 1e-14));
        // Все деления внутри, соседние снаружи.
        // Допуск ε·step из М-H-002, п. 4, и округление i·step.
        let edge = 1.01e-9 * t.step() + 2.0 * ldexp(a.abs().max(b.abs()), -50);
        prop_assert!(t.values().all(|v| v >= a - edge && v <= b + edge));
        let i = t.first_index();
        prop_assert!((i - 1) as f64 * t.step() < a + edge);
        prop_assert!((i + t.count() as i64) as f64 * t.step() > b - edge);
        // Подписи: соседние различны, каждая читается обратно в своё деление.
        let labels: Vec<_> = t.labels().collect();
        prop_assert!(labels.windows(2).all(|w| w[0] != w[1]), "{:?}", labels);
        for (l, v) in labels.iter().zip(t.values()) {
            let back: f64 = l.parse().unwrap();
            prop_assert!((back - v).abs() <= 0.5 * t.step() + edge, "{} {}", l, v);
        }
    }

    #[test]
    fn nice_axis_covers_the_data(a in -1e4..1e4_f64, b in -1e4..1e4_f64) {
        let r = nice_axis(a, b).unwrap();
        prop_assert!(r.min <= a.min(b) && r.max >= a.max(b));
        prop_assert!(r.step >= 0.01 - 1e-12);
        // Шаг кратен 0,01.
        prop_assert!((100.0 * r.step - (100.0 * r.step).round()).abs() < 1e-9);
        if r.min >= 0.0 {
            // Верх может не дойти до максимума не больше чем на сотую (М-H-001, п. 6).
            prop_assert!(r.org <= r.min + 1e-8 && r.top() >= r.max - 0.0101);
        }
    }

    #[test]
    fn no_panic_on_any_bits(a in any_f64(), b in any_f64(), c in any_f64(), d in any_f64(), n in any::<u32>()) {
        let _ = nice_ticks(a, b, n);
        let _ = nice_axis(a, b);
        let _ = tick_label(a, b.abs());
        let _ = str2(a);
        let (x, y) = (AxisGrid { org: a, step: b }, AxisGrid { org: c, step: d });
        let _ = finish_axes(x, y, true);
        let _ = classify_delay(a);
        let _ = phase_error(PadeOrder::P10, a);
        let _ = pade_fraction(PadeOrder::P10, a);
        let _ = two_prod_scaled(a, b);
        let _ = Dd::from(a).checked_mul(b.into());
        let _ = Dd::from(a).checked_div(b.into());
        // Сплайн не отдаёт NaN и бесконечность под видом ответа.
        if let Ok(s) = NaturalSpline::new(vec![a, b, c], vec![b, c, d]) {
            for t in [a, b, c, d, a / 2.0 + b / 2.0, b / 2.0 + c / 2.0] {
                prop_assert!(s.eval(t).map_or(true, f64::is_finite));
            }
        }
        if let Ok(p) = Poly::new(vec![a, b, c]) {
            let z = JwPoly::from(&p.to_dd()).at(d);
            let _ = z.map(|z| (z.to_complex(), z.log10_abs(), z.arg()));
            let _ = p.mul(&p);
            let _ = p.pad_to(n as usize);
            let _ = p.eval(&d);
            let x = Bounded::from(&p);
            let _ = (x.flush_noise().trim(), x.pad_to(n as usize));
            let _ = x.mul(&x).and_then(|y| y.add(&x)).map(|y| reduce_ratio(&x, &y));
        }
        let _ = (math::exp10(a), math::exponent(a), ldexp(a, n.cast_signed()));
    }
}
