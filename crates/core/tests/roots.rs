//! Корни: свойства на случайных входах (`proptest`) и сверка с
//! `fixtures/core` (Бэрстоу Delphi 1.1). Полная сверка с фикстурами и оракулом —
//! `crates/core/scripts/roots_check.py`.
// Чтение фикстур — в тесте, не в ядре.
#![allow(clippy::unwrap_used, clippy::disallowed_methods, missing_docs)]

use std::fs;
use std::path::PathBuf;

use proptest::prelude::*;
use serde_json::Value;
use tay4_core::math::ldexp;
use tay4_core::poly::RBig;
use tay4_core::roots::locus::{Finder, locus};
use tay4_core::roots::{Root, Roots, Side, Status, compat, find};
use tay4_core::{Bounded, Complex, Error, Poly, Result, U};

fn once(p: &Poly<RBig>) -> Bounded {
    p.to_dd().unwrap().into()
}

fn small() -> impl Strategy<Value = i64> {
    -40_i64..=40
}

/// Множитель с известными корнями: (коэффициенты, корни в десятых долях).
fn factor() -> impl Strategy<Value = (Vec<RBig>, Vec<(i64, i64)>)> {
    let tenth = |x: i64| RBig::from(x) / RBig::from(10);
    prop_oneof![
        small().prop_map(move |a| (vec![RBig::ONE, tenth(-a)], vec![(a, 0)])),
        (small(), 1_i64..=40).prop_map(move |(a, b)| {
            let c = tenth(a) * tenth(a) + tenth(b) * tenth(b);
            (vec![RBig::ONE, tenth(-2 * a), c], vec![(a, b), (a, -b)])
        }),
    ]
}

/// Произведение множителей и все его корни.
fn known(max: usize) -> impl Strategy<Value = (Bounded, Vec<Complex>)> {
    prop::collection::vec(factor(), 1..=max).prop_map(|f| {
        let p: Vec<_> = f.iter().map(|(c, _)| Poly::new(c.clone()).unwrap()).collect();
        let at = |x: i64| x as f64 / 10.0;
        let z = f.iter().flat_map(|(_, z)| z).map(|&(a, b)| Complex::new(at(a), at(b)));
        (once(&Poly::product(&p).unwrap()), z.collect())
    })
}

/// Круги вместе покрывают корни, а корней столько же, сколько значений.
fn covered(r: &Roots, z: &[Complex]) -> std::result::Result<(), TestCaseError> {
    prop_assert_eq!(r.as_slice().len(), z.len());
    for &w in z {
        // эталон округлён до f64: запас одно округление
        let inside = |r: &Root| (r.z - w).abs() <= r.radius + 2.0 * U * w.abs();
        prop_assert!(r.as_slice().iter().any(inside), "{:?} вне кругов {:?}", w, r);
    }
    Ok(())
}

fn finite(r: &Roots) -> bool {
    r.as_slice().iter().all(|r| {
        r.z.is_finite() && r.radius.is_finite() && r.sensitivity.is_finite() && r.multiplicity > 0
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn circles_cover_known_roots((p, z) in known(8)) {
        for finder in [find as Finder, compat::find] {
            let r = finder(&p, &()).unwrap();
            prop_assert!(finite(&r));
            covered(&r, &z)?;
        }
    }

    #[test]
    fn complex_roots_come_in_bitwise_pairs((p, _) in known(8)) {
        let r = find(&p, &()).unwrap();
        prop_assume!(r.status() == Status::Ready);
        let z: Vec<Complex> = r.as_slice().iter().map(|r| r.z).collect();
        let count = |w: Complex| z.iter().filter(|x| **x == w).count();
        prop_assert!(z.iter().all(|&w| count(w) == count(w.conj())));
        // порядок М-C-021
        prop_assert!(z.windows(2).all(|w| w[0].re >= w[1].re));
    }

    #[test]
    fn power_of_two_factor_changes_nothing((p, _) in known(6), k in -300_i32..=300) {
        let scaled = p.poly().coeffs().iter().map(|x| x.ldexp(k)).collect();
        let scaled: Bounded = Poly::new(scaled).unwrap().into();
        prop_assert_eq!(find(&p, &()), find(&scaled, &()));
    }

    #[test]
    fn any_coefficients_do_not_panic(
        c in prop::collection::vec(any::<u64>().prop_map(f64::from_bits), 1..12),
        extra in 0_i32..2000,
    ) {
        if let Ok(p) = Poly::new(c) {
            let m = p.coeffs().iter().map(|x| ldexp(x.abs(), extra).min(f64::MAX)).collect();
            let p = Bounded::new(p.to_dd(), Poly::new(m).unwrap()).unwrap();
            for finder in [find as Finder, compat::find] {
                match finder(&p, &()) {
                    Ok(r) => prop_assert!(finite(&r), "{:?}", r),
                    Err(e) => prop_assert!(matches!(e, Error::RangeLow | Error::RangeHigh)),
                }
            }
        }
    }

    #[test]
    fn moderate_coefficients_always_answer(
        c in prop::collection::vec((-60_i32..=60, 1.0_f64..2.0, any::<bool>()), 1..30),
    ) {
        let c: Vec<f64> =
            c.iter().map(|&(e, m, neg)| ldexp(if neg { -m } else { m }, e)).collect();
        let p = Bounded::from(&Poly::new(c.clone()).unwrap());
        for finder in [find as Finder, compat::find] {
            let r = finder(&p, &()).unwrap();
            prop_assert_eq!(r.as_slice().len(), c.len() - 1);
            prop_assert!(finite(&r));
            let sides = [Side::Left, Side::Axis, Side::Right].map(|s| r.count(s));
            prop_assert_eq!(sides.iter().sum::<usize>(), c.len() - 1);
        }
    }
}

/// D(K) порядка 10 из ЭС-3.
fn order_10(k: f64) -> Result<Bounded> {
    let poly = |c: &[f64]| Bounded::from(&Poly::new(c.to_vec()).unwrap());
    let f: [&[f64]; 8] = [
        &[1.0, 0.0],
        &[0.5, 1.0],
        &[0.2, 1.0],
        &[1.0, 0.6, 4.0],
        &[0.1, 1.0],
        &[1.0, 2.0, 5.0],
        &[0.05, 1.0],
        &[0.3, 1.0],
    ];
    let f = f.map(poly);
    let d = Bounded::product(&f.each_ref())?;
    let n = Bounded::product(&[&poly(&[1.0, 0.5]), &poly(&[1.0, 3.0]), &poly(&[0.4, k])])?;
    d.add(&n)
}

#[test]
fn locus_equals_separate_nodes() {
    let values: Vec<f64> = (0..700).map(|k| f64::from(k) / 14.0).collect();
    let single: Vec<Roots> =
        values.iter().map(|&k| find(&order_10(k).unwrap(), &()).unwrap()).collect();
    let l = locus(&values, order_10, find, &()).unwrap();
    assert_eq!((l.values(), l.roots()), (&values[..], &single[..]));
    // и от числа потоков ответ не зависит
    #[cfg(feature = "parallel")]
    for threads in [1, 2, 7] {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        let l = pool.install(|| locus(&values, order_10, find, &())).unwrap();
        assert_eq!(l.roots(), &single[..], "{threads}");
    }
}

/// Точное значение hex80.
fn hex80(s: &str) -> RBig {
    let head = u16::from_str_radix(&s[..4], 16).unwrap();
    let mantissa = RBig::from(u64::from_str_radix(&s[4..], 16).unwrap());
    let v = mantissa * RBig::from(2).pow(isize::from((head & 0x7FFF).cast_signed()) - 16383 - 63);
    if head & 0x8000 != 0 { -v } else { v }
}

fn column(doc: &Value, window: &str, quantity: &str) -> Vec<RBig> {
    let rows = doc["values"].as_array().unwrap();
    let row = rows.iter().find(|r| r["window"] == window && r["quantity"] == quantity).unwrap();
    row["hex80"].as_array().unwrap().iter().map(|h| hex80(h.as_str().unwrap())).collect()
}

/// М-C-050: корни десяти систем `golden.txt` на тех же битах многочлена. В
/// спецификации у прототипа — 1,2·10⁻¹⁸ до округления; здесь ответ в f64.
#[test]
fn m_c_050_golden_systems() {
    let mut checked = 0;
    for id in 1..=10 {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/core");
        let text = fs::read_to_string(root.join(format!("core{id:02}.json"))).unwrap();
        let doc: Value = serde_json::from_str(&text).unwrap();
        let p = once(&Poly::new(column(&doc, "scheme", "P1584")).unwrap());
        let part = |q| column(&doc, "roots11", q).into_iter().map(|x| x.to_f64().value());
        let mut left: Vec<Complex> =
            part("re").zip(part("im")).map(|(re, im)| Complex::new(re, im)).collect();
        let (old, new) = (compat::find(&p, &()).unwrap(), find(&p, &()).unwrap());
        assert_eq!((old.status(), new.status()), (Status::Ready, Status::Ready));
        assert_eq!((old.as_slice().len(), new.as_slice().len()), (left.len(), left.len()));
        for (a, b) in old.as_slice().iter().zip(new.as_slice()) {
            let at = (0..left.len())
                .min_by(|&i, &j| (left[i] - a.z).abs().total_cmp(&(left[j] - a.z).abs()))
                .unwrap();
            let delphi = left.swap_remove(at);
            let err = (delphi - a.z).abs();
            assert!(err <= 2.0 * U * a.z.abs(), "CORE{id:02}: {:?} и {delphi:?}", a.z);
            // метод 1.1 ошибается до 2,7·10⁻¹² — основной режим точнее
            assert!((a.z - b.z).abs() <= 3e-12 * b.z.abs(), "CORE{id:02}: {:?}", b.z);
            assert!(!a.doubtful && !b.doubtful);
            checked += 1;
        }
    }
    assert!(checked >= 38, "{checked}");
}
