//! Свойства характеристик N(x) на случайных входах (М-F-008, М-F-009).
#![allow(clippy::unwrap_used, missing_docs)]

use proptest::prelude::*;
use tay4_core::nonlin::{MAX_PARAMS, Memory, Nonlinearity};
use tay4_core::poly::RBig;

fn law(kind: u8, p: &[f64]) -> Option<Nonlinearity> {
    let mut all = [0.0; MAX_PARAMS];
    all[..p.len()].copy_from_slice(p);
    Nonlinearity::new(kind, all).ok()
}

/// Число с двумя знаками: пороги и входы часто совпадают.
fn value(lo: i32, hi: i32) -> impl Strategy<Value = f64> {
    (lo * 100..=hi * 100).prop_map(|k| f64::from(k) / 100.0)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    /// Любые биты: паники нет, ответ конструктора определён.
    #[test]
    fn no_panic_on_any_bits(kind: u8, p in prop::array::uniform20(any::<u64>()), x: u64, y: u64) {
        let (p, x) = (p.map(f64::from_bits), f64::from_bits(x));
        if let Ok(n) = Nonlinearity::new(kind % 14, p) {
            let m = Memory { output: f64::from_bits(y), input: x.abs(), outside: y & 1 == 0 };
            let y = n.output(x, &m);
            let _ = (n.output_sampled(x, &m), n.remember(x, y, &m), n.thresholds(x, &m));
        }
    }

    /// Характеристики 2–6, 8–11 нечётны: у зеркального входа и памяти выход
    /// зеркален.
    #[test]
    fn odd_symmetry(
        kind in prop::sample::select(vec![2_u8, 3, 4, 5, 6, 8, 9, 10, 11]),
        p in prop::array::uniform4(value(-1, 3)),
        xs in prop::collection::vec(value(-4, 4), 1..20),
    ) {
        let Some(n) = law(kind, &p) else { return Ok(()) };
        let mut a = n.initial_memory();
        let mut b = Memory { output: -a.output, ..a };
        for x in xs {
            let (y, z) = (n.output(x, &a), n.output(-x, &b));
            prop_assert_eq!(y, -z);
            prop_assert_eq!(n.output_sampled(x, &a), -n.output_sampled(-x, &b));
            (a, b) = (n.remember(x, y, &a), n.remember(-x, z, &b));
        }
    }

    /// Реле без наклона выдаёт только −|c|, 0, |c|; память — его прежний выход.
    #[test]
    fn relay_levels(
        kind in 2_u8..=6,
        c in value(-3, 3),
        a in value(0, 2),
        b in value(0, 3),
        xs in prop::collection::vec(value(-4, 4), 1..20),
    ) {
        let Some(n) = law(kind, &[c, a, b]).filter(Nonlinearity::is_relay) else { return Ok(()) };
        let mut m = n.initial_memory();
        for x in xs {
            let y = n.output(x, &m);
            prop_assert!([-c.abs(), 0.0, c.abs()].contains(&y), "{y}");
            m = n.remember(x, y, &m);
        }
    }

    /// Квантование против точных дробей: n = ⌊|x|/q + 1/2⌋.
    #[test]
    fn quantizer_is_exact(k in 0_u32..4000, q in 1_u32..500, scale in 1_u32..1000) {
        let (x, q) = (f64::from(k) / 200.0, f64::from(q) / f64::from(scale));
        let n = law(10, &[q]).unwrap();
        let exact = |x: f64| RBig::try_from(x).unwrap();
        let half = RBig::from(1) / RBig::from(2);
        let index = (exact(x) / exact(q) + half).floor();
        let want = RBig::from(index).to_f64().value() * q;
        prop_assert_eq!(n.output(x, &n.initial_memory()), want);
        prop_assert_eq!(n.output(-x, &n.initial_memory()), -want);
    }

    /// Люфт: выход лежит в зоне k(x ± a), а внутри неё удерживается до бита.
    #[test]
    fn backlash_stays_in_the_zone(
        k in value(1, 3),
        a in value(0, 2),
        xs in prop::collection::vec(value(-4, 4), 1..20),
    ) {
        let n = law(11, &[k, a]).unwrap();
        let mut m = n.initial_memory();
        for x in xs {
            let y = n.output(x, &m);
            prop_assert!((y / k - x).abs() <= a + 1e-12);
            if (m.output / k - x).abs() <= a - 1e-9 {
                prop_assert_eq!(y, m.output);
            }
            m = n.remember(x, y, &m);
        }
    }

    /// Между x и ближайшим порогом закон не ветвится: у реле выход постоянен.
    #[test]
    fn relay_is_constant_up_to_the_threshold(
        kind in 3_u8..=6,
        a in value(0, 2),
        b in value(0, 3),
        x in value(-4, 4),
        output in prop::sample::select(vec![-1.0, 0.0, 1.0]),
        outside: bool,
        part in 0.01..0.99_f64,
    ) {
        let Some(n) = law(kind, &[1.0, a, b]) else { return Ok(()) };
        let m = Memory { output, input: x.abs(), outside };
        for t in n.thresholds(x, &m).into_iter().flatten() {
            let y = x + (t - x) * part;
            // вход, стоящий на самом пороге, принадлежит полосе
            let same = n.output(y, &m) == n.output(x, &m);
            let crosses_zero = x * y <= 0.0;
            prop_assert!(same || crosses_zero, "x = {x}, порог {t}, y = {y}");
        }
    }
}
