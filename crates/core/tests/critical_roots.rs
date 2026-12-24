//! Поиск пересечений мнимой оси на корнях `core::roots`: стык 5.4 и 5.8.
//! Входы — М-K-022 и контрпримеры RV-5.4-1, RV-5.4-2, на которых прежний поиск
//! ошибался.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use tay4_core::quality::{Critical, Direction, LocusNode, critical};
use tay4_core::roots::locus::{Finder, locus};
use tay4_core::roots::{compat, find};
use tay4_core::routh::NodePoly;
use tay4_core::{Bounded, Error, Poly};

/// D(p, K) = P + K·Q, коэффициенты по убыванию степени, длины равны.
fn search(p: &[f64], q: &[f64], values: &[f64], finder: Finder) -> Critical {
    let system = |k: f64| -> Result<Bounded, Error> {
        let c = p.iter().zip(q).map(|(a, b)| a + k * b).collect();
        Ok(Bounded::from(&Poly::new(c)?))
    };
    let l = locus(values, system, finder, &()).unwrap();
    let nodes: Vec<_> =
        l.values().iter().zip(l.roots()).map(|(&v, r)| LocusNode::new(v, r)).collect();
    critical(&nodes, |k| system(k).map(NodePoly::Poly), &()).unwrap()
}

fn grid(to: f64, n: u32) -> Vec<f64> {
    (0..=n).map(|i| to * f64::from(i) / f64::from(n)).collect()
}

/// Единственное пересечение (K, ω, направление) при обоих методах корней.
fn single(p: &[f64], q: &[f64], values: &[f64], want: (f64, f64, Direction)) {
    for finder in [find as Finder, compat::find] {
        let c = search(p, q, values, finder);
        let [e] = c.events[..] else { panic!("{:?}", c.events) };
        assert!((e.value - want.0).abs() < 1e-6 * want.0, "{e:?}");
        assert!((e.omega - want.1).abs() < 1e-6, "{e:?}");
        assert_eq!(e.direction, want.2);
    }
}

#[test]
fn m_k_022_control_numbers() {
    // 1/(p(p + 1)(p + 2)): K = 6, ω = √2
    let q = [0.0, 0.0, 0.0, 1.0];
    single(&[1.0, 3.0, 2.0, 0.0], &q, &grid(10.0, 50)[1..], (6.0, 2_f64.sqrt(), Direction::Right));
    // −1/((p − 2)(p − 1)): K = 2, ω = 0, корень уходит влево
    single(&[1.0, -3.0, 2.0], &[0.0, 0.0, -1.0], &grid(5.1, 17), (2.0, 0.0, Direction::Left));
}

/// (p + 1)⁴⁵ + A: у метода 1.1 погрешность корней на высоком порядке видна в пятом
/// знаке. Поворотом ветви её считать нельзя: `first()` отказал бы.
#[test]
fn high_order_with_rough_roots() {
    let mut p = vec![1.0];
    for _ in 0..45 {
        let shifted = [&p[..], &[0.0]].concat();
        p = shifted.iter().zip([&[0.0], &p[..]].concat()).map(|(a, b)| a + b).collect();
    }
    let mut q = vec![0.0; 46];
    q[45] = 1.0;
    for finder in [find as Finder, compat::find] {
        let c = search(&p, &q, &grid(4.0, 8), finder);
        // A = 1/cos⁴⁵(π/45), ω = tg(π/45)
        let e = c.first().unwrap();
        assert!((e.value - 1.116_000_673_188).abs() < 1e-9, "{e:?}");
        assert!((e.omega - 0.069_926_811_944).abs() < 1e-9, "{e:?}");
        assert!(c.unresolved.is_empty() && c.events.len() == 2);
    }
}

#[test]
fn branch_swap_between_rare_nodes() {
    // RV-5.4-1, R-5.4-2: прежний поиск уходил на другую ветвь и выдавал K = 1,25
    let (p, q) = ([1.0, 2.3, 8.7, 18.5], [0.0, 0.0, -7.9, -26.2]);
    single(&p, &q, &[0.0, 5.0], (18.5 / 26.2, 0.0, Direction::Right));
}

#[test]
fn leading_coefficient_through_zero() {
    // RV-5.4-2, R-5.4-12: R = K(2,5p + 1)/p, W = 1/((0,7p + 1)(2,8p + 1)),
    // G = −0,7. При K = 0,5714 старший коэффициент — ноль: там не пересечение
    let w = [0.7 * 2.8, 3.5, 1.0];
    let p = [w[0], w[1], w[2], 0.0];
    let inner = [-0.7 * w[0], -0.7 * w[1], 1.0 - 0.7 * w[2]];
    let q = [2.5 * inner[0], 2.5 * inner[1] + inner[0], 2.5 * inner[2] + inner[1], inner[2]];
    for finder in [find as Finder, compat::find] {
        let c = search(&p, &q, &grid(1.0, 23)[1..], finder);
        let real: Vec<_> = c.events.iter().filter(|e| e.is_critical()).collect();
        assert_eq!(real.len(), 1, "{:?}", c.events);
        assert!((real[0].value - 0.435_558).abs() < 1e-6, "{:?}", real[0]);
    }
}
