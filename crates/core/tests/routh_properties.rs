//! Свойства Рауса, Гурвица и сеток на случайных входах (`proptest`).
#![allow(clippy::unwrap_used, missing_docs)]

use proptest::prelude::*;
use tay4_core::grid::{Grid, GridNumber};
use tay4_core::math::ldexp;
use tay4_core::poly::RBig;
use tay4_core::routh::{RootCount, cross_check, hurwitz, hurwitz_exact, routh, routh_exact};
use tay4_core::{Bounded, Error, Poly};

fn q(x: f64) -> RBig {
    RBig::try_from(x).unwrap()
}

fn bounded(c: &[f64]) -> Bounded {
    (&Poly::new(c.to_vec()).unwrap()).into()
}

fn exact(c: &[f64]) -> RootCount {
    routh_exact(&Poly::<RBig>::from_f64(c).unwrap(), &()).unwrap()
}

/// Множитель с известными корнями: коэффициенты, правые, осевые.
fn factor() -> impl Strategy<Value = (Vec<f64>, usize, usize)> {
    let k = || (1..=9_i32).prop_map(f64::from);
    prop_oneof![
        k().prop_map(|k| (vec![1.0, k], 0, 0)),
        k().prop_map(|k| (vec![1.0, -k], 1, 0)),
        k().prop_map(|k| (vec![1.0, 0.0, k], 0, 2)),
        k().prop_map(|k| (vec![1.0, 0.0, -k], 1, 0)),
        (k(), k()).prop_map(|(a, b)| (vec![1.0, 2.0 * a, a * a + b], 0, 0)),
        (k(), k()).prop_map(|(a, b)| (vec![1.0, -2.0 * a, a * a + b], 2, 0)),
        Just((vec![1.0, 0.0], 0, 1)),
    ]
}

/// Целые коэффициенты, края не нули.
fn small_poly() -> impl Strategy<Value = Vec<f64>> {
    let edge = || (1..=9_i32, any::<bool>()).prop_map(|(x, s)| f64::from(if s { -x } else { x }));
    (edge(), prop::collection::vec(-9..=9_i32, 0..9), edge()).prop_map(|(a, mid, b)| {
        let mid = mid.into_iter().map(f64::from);
        core::iter::once(a).chain(mid).chain([b]).collect()
    })
}

fn any_bits() -> impl Strategy<Value = Vec<f64>> {
    let x = prop_oneof![
        3 => any::<u64>().prop_map(f64::from_bits).prop_filter("конечное", |x| x.is_finite()),
        1 => Just(0.0),
        2 => -3.0..3.0_f64,
    ];
    prop::collection::vec(x, 1..9)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2048, ..ProptestConfig::default() })]

    /// М-D-008: пара известна по множителям. Коэффициенты целые и меньше 2⁵³.
    #[test]
    fn known_factors(parts in prop::collection::vec(factor(), 1..7)) {
        let p: Vec<_> = parts.iter().map(|(c, _, _)| Poly::new(c.clone()).unwrap()).collect();
        let d = Poly::product(&p).unwrap();
        prop_assume!(d.coeffs().iter().all(|x| x.abs() < 9e15));
        let r = routh(&(&d).into(), &()).unwrap();
        let want = RootCount {
            right: parts.iter().map(|x| x.1).sum(),
            axis: parts.iter().map(|x| x.2).sum(),
        };
        prop_assert_eq!(r.count, want);
        prop_assert_eq!(r.left() + want.right + want.axis, d.degree());
    }

    /// Симметрии: знак, замена p → −p и p → 1/p, масштабы 2ʲ (FR-RTH-004).
    #[test]
    fn symmetries(c in small_poly(), j in -300..=300_i32, e in -20..=20_i32) {
        let r = routh(&bounded(&c), &()).unwrap();
        prop_assert_eq!(r.count, exact(&c));
        let n = c.len() - 1;
        let same = |v: Vec<f64>| routh(&bounded(&v), &()).unwrap();
        // Общий множитель и масштаб p не меняют ни пары, ни строки запроса.
        prop_assert_eq!(same(c.iter().map(|x| -ldexp(*x, j)).collect()), r);
        let shifted = c.iter().enumerate().map(|(k, x)| ldexp(*x, e * k as i32)).collect();
        prop_assert_eq!(same(shifted), r);
        let turned = c.iter().enumerate().map(|(k, x)| if (n - k) % 2 == 1 { -x } else { *x });
        let turned = same(turned.collect());
        prop_assert_eq!((turned.count.right, turned.count.axis), (r.left(), r.count.axis));
        prop_assert_eq!(same(c.iter().rev().copied().collect()).count, r.count);
    }

    /// М-D-013: все миноры положительны ⇔ правых и осевых корней нет.
    #[test]
    fn hurwitz_agrees_with_routh(c in small_poly()) {
        let d = bounded(&c);
        let (r, h) = (routh(&d, &()).unwrap(), hurwitz(&d, &()).unwrap());
        let minors = hurwitz_exact(&d.poly().to_exact(), &()).unwrap();
        let stable = r.count == RootCount { right: 0, axis: 0 };
        prop_assert_eq!(minors.iter().all(|x| *x > RBig::ZERO), stable);
        prop_assert!(cross_check(&d, &r, &h, &()).is_ok());
        // Целые миноры малой степени double-double считает почти точно.
        for (m, x) in h.minors().iter().zip(&minors) {
            let error = (m.to_exact() - x).to_f64().value().abs();
            prop_assert!(error <= 1e-18 * (1.0 + x.to_f64().value().abs()), "{:?} {}", m, x);
        }
    }

    /// Правило 3 ADR-0002: любые биты — ответ или отказ, но не паника.
    #[test]
    fn no_panic_on_any_bits(c in any_bits()) {
        let d = bounded(&c);
        match routh(&d, &()) {
            Ok(r) => {
                prop_assert_eq!(r.count, exact(&c));
                let h = hurwitz(&d, &()).unwrap();
                prop_assert_eq!(h.minors().len(), r.degree);
                prop_assert!(cross_check(&d, &r, &h, &()).is_ok());
                for m in h.minors() {
                    let (x, _) = m.decimal();
                    prop_assert!(x == 0.0 || (1.0..10.0).contains(&x.abs()));
                }
            }
            Err(e) => prop_assert_eq!(e, Error::ZeroPolynomial),
        }
    }

    /// М-D-001, М-D-002: узел — та же десятичная дробь, что прочёл бы разбор.
    #[test]
    fn grid_nodes_are_decimal(from in -9999..=9999_i64, step in 1..=999_i64, n in 0..=60_i64) {
        let text = |x: i64| format!("{x}e-3");
        let g = |x: i64| text(x).parse::<GridNumber>().unwrap();
        for (step, last) in [(step, 60), (-step, 60), (step, 19)] {
            let grid = Grid::by_step(&g(from), &g(from + n * step), &g(step), last);
            prop_assert_eq!(grid.last(), last.min(n as usize));
            for i in 0..=grid.last() {
                let want: f64 = text(from + i as i64 * step).parse().unwrap();
                prop_assert_eq!(grid.node(i).unwrap(), want);
            }
        }
    }

    /// Десятичная запись: то же f64, что у разбора Rust, или отказ.
    #[test]
    fn decimal_text(text in "-?[0-9]{0,20}(\\.[0-9]{0,20})?([eE][+-]?[0-9]{1,3})?|[-0-9.eE+ ,x]{0,8}") {
        match text.parse::<GridNumber>() {
            Ok(x) => prop_assert_eq!(x.to_f64(), text.parse::<f64>().unwrap()),
            Err(Error::RangeHigh) => prop_assert!(text.parse::<f64>().unwrap().is_infinite()),
            // порядок ниже −5000: у f64 это ноль
            Err(Error::RangeLow) => prop_assert_eq!(text.parse::<f64>().unwrap(), 0.0),
            Err(e) => {
                prop_assert_eq!(e, Error::DecimalSyntax);
                // Разбор Rust шире грамматики М-V-001 только на знак «+».
                prop_assert!(text.starts_with('+') || text.parse::<f64>().is_err(), "{}", text);
            }
        }
    }

    #[test]
    fn binary_values_are_exact(x in any::<u64>().prop_map(f64::from_bits)) {
        match GridNumber::try_from(x) {
            Ok(n) => {
                prop_assert_eq!(n.to_f64(), x);
                prop_assert_eq!(Grid::single(&n).node(0), Ok(x));
                prop_assert_eq!(q(x).to_f64().value(), x);
            }
            Err(e) => prop_assert!(e == Error::NotFinite && !x.is_finite()),
        }
    }
}
