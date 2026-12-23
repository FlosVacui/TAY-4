//! М-C-030…033, М-K-021, М-K-022.

use core::sync::atomic::{AtomicUsize, Ordering};

use super::super::locus::{
    Branch, Direction, Finder, Locus, assign, hungarian, locus, locus_in_portions, portion_size,
    value_decimals,
};
use super::*;
use crate::cancel::Cancel;

fn grid(from: f64, step: f64, n: usize) -> Vec<f64> {
    (0..=n).map(|k| from + step * k as f64).collect()
}

/// D(K) = d + K·n для целых коэффициентов.
fn family(d: &'static [i64], n: &'static [i64]) -> impl Fn(f64) -> Result<Bounded> + Sync {
    move |k| {
        let gain = Poly::new(vec![RBig::try_from(k).unwrap()]).unwrap();
        Ok(once(&ints(d).add(&ints(n).mul(&gain)?)?))
    }
}

fn build(values: &[f64], system: impl Fn(f64) -> Result<Bounded> + Sync) -> Locus {
    locus(values, system, find, &()).unwrap()
}

#[test]
fn m_c_031_032_uc03() {
    let l = build(&grid(1.0, 1.0, 11), |a| Ok(uc03(a)));
    assert_eq!((l.values().len(), l.points().count(), l.converged()), (12, 36, true));
    let first = l.roots()[0].as_slice();
    near_z(first[0].z, -0.790803986262, 1.125285124111, 1e-11);
    near_z(first[2].z, -3.345658598578, 0.0, 1e-11);
    let last = l.roots()[11].as_slice();
    near_z(last[0].z, 0.086511542713, 2.838686575515, 1e-11);
    near_z(last[2].z, -5.100289656528, 0.0, 1e-11);
    let (k, a, root) = l.points().last().unwrap();
    assert_eq!((k, a, root.z), (11, 12.0, last[2].z));
    let lim = l.axis_limits();
    near(lim.x_min, -5.355304139355, 1e-12);
    near(lim.y_max, 2.980620904290, 1e-12);
    assert_eq!((lim.x_max, lim.y_min), (2.0, -0.5));
}

#[test]
fn m_c_032_far_roots_do_not_count() {
    // корни 9 и 10; ±9,5j и ±10j: границы строгие
    let one = |c: &'static [i64]| build(&[0.0], move |_| Ok(once(&ints(c)))).axis_limits();
    assert_eq!(one(&[1, -19, 90]).x_max, 1.05 * 9.0);
    assert_eq!(one(&[1, 10]).x_min, -3.0);
    assert_eq!(one(&[1, 0, 100]).y_max, 2.0);
    assert_eq!(one(&[4, 0, 361]).y_max, 1.05 * 9.5);
}

#[test]
fn m_c_033_decimals() {
    let want = [(-0.5, 4), (1.0, 3), (9.999, 3), (10.0, 2), (12.5, 2), (-10.0, 2)];
    for (a, digits) in want {
        assert_eq!(value_decimals(a), digits, "{a}");
    }
}

/// Отмена после заданного числа ответов «нет»; потом снова «нет».
struct Once {
    asked: AtomicUsize,
    at: usize,
}

impl Cancel for Once {
    fn is_cancelled(&self) -> bool {
        self.asked.fetch_add(1, Ordering::Relaxed) == self.at
    }
}

#[test]
fn m_c_031_cancel_keeps_a_prefix() {
    let values = grid(1.0, 0.01, 999);
    let full = build(&values, |a| Ok(uc03(a)));
    for at in [0, 1, 300] {
        let cancel = Once { asked: AtomicUsize::new(0), at };
        let ready = |_, part: &[Roots]| assert!(!part.is_empty());
        let l = locus_in_portions(&values, |a| Result::Ok(uc03(a)), find, &cancel, ready).unwrap();
        let n = l.values().len();
        // нулевой узел считается всегда; ответ «отменено» окончателен
        assert!((1..=at + 1).contains(&n), "{at}: {n}");
        assert_eq!((l.values(), l.roots()), (&full.values()[..n], &full.roots()[..n]));
        if cfg!(not(feature = "parallel")) {
            assert_eq!((n, cancel.asked.into_inner()), (at + 1, at + 1));
        }
    }
    let flag = core::sync::atomic::AtomicBool::new(true);
    let l = locus(&values, |a| Result::Ok(uc03(a)), find, &flag).unwrap();
    assert_eq!(l.values(), [1.0]);
}

#[test]
fn m_c_031_portions_make_up_the_locus() {
    let values = grid(1.0, 0.01, 599);
    let mut seen: Vec<Roots> = Vec::new();
    let mut starts = Vec::new();
    let system = |a| Result::Ok(uc03(a));
    let l = locus_in_portions(&values, system, find, &(), |start, part| {
        assert_eq!(start, seen.len());
        starts.push(start);
        seen.extend_from_slice(part);
    });
    assert_eq!(l.unwrap().roots(), seen);
    assert_eq!(starts[..2], [0, 1]);
    assert!(starts.len() > 2);
    let none = locus_in_portions(&[], system, find, &(), |_, _| panic!("порций нет"));
    assert!(none.unwrap().values().is_empty());
}

#[test]
fn portions_shrink_with_the_order() {
    let size = |n, t| portion_size(n, t);
    assert_eq!([size(0, 1), size(3, 1), size(10, 1), size(60, 1)], [256, 256, 40, 1]);
    assert_eq!([size(10, 32), size(20, 4), size(60, 4), size(60, 32)], [256, 40, 4, 32]);
}

#[test]
fn m_c_031_first_failure_wins() {
    let values = grid(0.0, 1.0, 600);
    let system = |a: f64| match a {
        300.0 => Err(Error::RangeLow),
        a if a > 300.0 => Err(Error::RangeHigh),
        a => Ok(uc03(a)),
    };
    assert_eq!(locus(&values, system, find, &()), Err(Error::RangeLow));
    let finder: Finder = |_| Err(Error::RootDegree);
    let r = locus(&values, |a| Result::Ok(uc03(a)), finder, &());
    assert_eq!(r, Err(Error::RootDegree));
}

#[test]
fn m_c_031_not_converged_is_reported() {
    let l = build(&[0.0, 1.0], |k| Ok(if k == 0.0 { uc03(1.0) } else { degree48(false) }));
    assert!(!l.converged());
    assert_eq!(l.points().count(), 51);
}

fn square(d: Complex) -> f64 {
    d.re * d.re + d.im * d.im
}

/// Наименьшая сумма квадратов перебором.
fn brute(from: &[Complex], to: &[Complex], used: &mut Vec<bool>) -> f64 {
    let Some((first, rest)) = from.split_first() else { return 0.0 };
    let mut best = f64::INFINITY;
    for j in 0..to.len() {
        if !used[j] {
            used[j] = true;
            best = best.min(square(*first - to[j]) + brute(rest, to, used));
            used[j] = false;
        }
    }
    best
}

#[test]
fn m_k_021_assignment_is_optimal() {
    let mut seed = 1_u64;
    let mut coordinate = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 40) % 1000) as f64 / 100.0
    };
    for case in 0..300 {
        let (n, m) = (1 + case % 5, 1 + (case / 5) % 6);
        let mut set = |k| (0..k).map(|_| Complex::new(coordinate(), coordinate())).collect();
        let (from, to): (Vec<Complex>, Vec<Complex>) = (set(n), set(m));
        let got = assign(&from, &to);
        let pairs: Vec<_> = got.iter().enumerate().filter_map(|(i, j)| j.map(|j| (i, j))).collect();
        assert_eq!(pairs.len(), n.min(m));
        let sum: f64 = pairs.iter().map(|&(i, j)| square(from[i] - to[j])).sum();
        let want = if n <= m {
            brute(&from, &to, &mut vec![false; m])
        } else {
            brute(&to, &from, &mut vec![false; n])
        };
        assert!((sum - want).abs() <= 1e-9 * want.max(1.0), "{n}×{m}: {sum} вместо {want}");
        // и без ускорения
        if n <= m {
            let cost = |i: usize, j: usize| square(from[i] - to[j]);
            let sum: f64 = hungarian(n, m, cost).iter().enumerate().map(|(i, &j)| cost(i, j)).sum();
            assert!((sum - want).abs() <= 1e-9 * want.max(1.0), "{n}×{m}: {sum} вместо {want}");
        }
    }
    assert_eq!(assign(&[], &[Complex::ZERO]), []);
    assert_eq!(assign(&[Complex::ZERO], &[]), [None]);
    // равные стоимости — меньший номер; огромные корни не переполняются
    let far = [Complex::new(1e200, 0.0), Complex::new(-1e200, 0.0)];
    assert_eq!(assign(&[Complex::ZERO], &far), [Some(0)]);
    assert_eq!(assign(&[far[1], far[0]], &far), [Some(1), Some(0)]);
}

/// Сетка М-K-020: 0, 400 логарифмических значений и 1.
fn gains() -> Vec<f64> {
    let mut k: Vec<f64> =
        (0..400).map(|j| crate::math::exp10(-3.0 + 6.0 * f64::from(j) / 399.0)).collect();
    k.extend([0.0, 1.0]);
    k.sort_by(f64::total_cmp);
    k
}

/// 1/(p(p+1)(p+2)).
fn third_order() -> impl Fn(f64) -> Result<Bounded> + Sync {
    family(&[1, 3, 2, 0], &[1])
}

#[test]
fn m_k_021_branches() {
    let l = build(&gains(), third_order());
    let b = l.branches();
    assert_eq!(b.len(), 3);
    assert_eq!(b.iter().map(|b| b.roots.len()).sum::<usize>(), 1206);
    let start: Vec<f64> = b.iter().map(|b| b.roots[0].z.re).collect();
    assert_eq!(start, [0.0, -1.0, -2.0]);
    let jump = |b: &Branch| b.roots.windows(2).map(|w| (w[1].z - w[0].z).abs()).fold(0.0, f64::max);
    assert!(b.iter().all(|b| jump(b) < 0.7));
    assert!(build(&[], third_order()).branches().is_empty());
}

#[test]
fn m_k_021_branch_ends_when_the_order_drops() {
    // (1 − K)p² + 3p + 2: при K = 1 порядок 1, при K = 2 снова 2
    let l = build(&[0.0, 0.5, 1.0, 2.0], family(&[1, 3, 2], &[-1, 0, 0]));
    let b = l.branches();
    let mut length: Vec<usize> = b.iter().map(|b| b.roots.len()).collect();
    length.sort_unstable();
    assert_eq!(length, [2, 4]);
}

#[test]
fn m_k_022_crossings() {
    let l = build(&gains(), third_order());
    let c = l.crossings(&l.branches(), third_order(), find, &()).unwrap();
    assert_eq!(c.len(), 2);
    for c in &c {
        near(c.value, 6.0, 1e-14);
        near(c.root.z.im.abs(), 2.0_f64.sqrt(), 1e-14);
        assert_eq!(c.direction, Direction::Right);
        assert!(l.values()[c.nodes.0] < 6.0 && 6.0 < l.values()[c.nodes.1]);
    }
    assert_eq!(c[0].root.z.im.signum(), -c[1].root.z.im.signum());
    assert_ne!(c[0].branch, c[1].branch);
    // М-K-023: 1/((p+1)(p+2)) оси не пересекает
    let system = || family(&[1, 3, 2], &[1]);
    let l = build(&gains(), system());
    assert!(l.crossings(&l.branches(), system(), find, &()).unwrap().is_empty());
    // −1/((p−2)(p−1)): K = 2, ω = 0, ветвь влево, справа остаётся корень
    let system = || family(&[1, -3, 2], &[-1]);
    let l = build(&gains(), system());
    let c = l.crossings(&l.branches(), system(), find, &()).unwrap();
    assert_eq!(c.len(), 1);
    near(c[0].value, 2.0, 1e-14);
    assert_eq!((c[0].root.z.im, c[0].direction), (0.0, Direction::Left));
    assert_eq!(l.roots()[c[0].nodes.1].count(Side::Right), 1);
}

#[test]
fn m_k_022_touch_later_in_the_grid() {
    let touch = |k: f64| Ok(from_f64(&[1.0, (k - 1.0) * (k - 1.0)]));
    let l = build(&[-2.0, -1.0, 0.0, 1.0, 2.0], touch);
    let c = l.crossings(&l.branches(), touch, find, &()).unwrap();
    assert_eq!((c.len(), c[0].value, c[0].root.z.re, c[0].nodes), (1, 1.0, 0.0, (2, 4)));
}

#[test]
fn m_k_022_touch_and_axis_nodes() {
    // p + (K − 1)²: в узле K = 1 корень на оси, с обеих сторон — слева
    let touch = |k: f64| Ok(from_f64(&[1.0, (k - 1.0) * (k - 1.0)]));
    let l = build(&[0.0, 1.0, 2.0], touch);
    let c = l.crossings(&l.branches(), touch, find, &()).unwrap();
    assert_eq!(
        (c.len(), c[0].value, c[0].direction, c[0].nodes),
        (1, 1.0, Direction::Touch, (0, 2))
    );
    // p + 1 − K: узел на оси, но ветвь перешла
    let cross = |k: f64| Ok(from_f64(&[1.0, 1.0 - k]));
    let l = build(&[0.0, 1.0, 2.0], cross);
    let c = l.crossings(&l.branches(), cross, find, &()).unwrap();
    assert_eq!(
        (c.len(), c[0].value, c[0].direction, c[0].nodes),
        (1, 1.0, Direction::Right, (0, 2))
    );
    // начало на оси — не событие
    let l = build(&[1.0, 2.0], cross);
    assert!(l.crossings(&l.branches(), cross, find, &()).unwrap().is_empty());
    // отмена и отказ внутри скобки
    let l = build(&[0.0, 5.0], cross);
    let stop = core::sync::atomic::AtomicBool::new(true);
    assert_eq!(l.crossings(&l.branches(), cross, find, &stop), Err(Error::Cancelled));
    let broken = |_: f64| Err(Error::RangeHigh);
    assert_eq!(l.crossings(&l.branches(), broken, find, &()), Err(Error::RangeHigh));
}

#[test]
fn m_k_022_bracket_width() {
    // Корень перескакивает ось при K = c: останавливает только ширина скобки
    // 10⁻¹⁴·max(1, |K|)
    for (c, end) in [(0.3, 1.0), (3e6, 4e6)] {
        let count = AtomicUsize::new(0);
        let system = |k: f64| {
            count.fetch_add(1, Ordering::Relaxed);
            Ok(from_f64(&[1.0, if k < c { 1.0 } else { -1.0 }]))
        };
        let l = build(&[0.0, end], system);
        count.store(0, Ordering::Relaxed);
        let found = l.crossings(&l.branches(), system, find, &()).unwrap();
        assert!((found[0].value - c).abs() <= 1e-14 * c.max(1.0), "{:?}", found[0]);
        // 2⁻⁴⁷ < 10⁻¹⁴ < 2⁻⁴⁶ на [0; 1]; у 4·10⁶ скобка того же относительного размера
        let n = count.into_inner();
        assert!((46..=48).contains(&n), "{c}: {n}");
    }
}

#[test]
fn m_k_022_order_drop_inside_a_bracket() {
    // при K = 2 старший коэффициент — ноль: остаётся последняя найденная точка
    let system = |k: f64| {
        Ok(if k == 0.0 || k == 4.0 { from_f64(&[1.0, 2.0 - k]) } else { from_f64(&[1.0]) })
    };
    let l = build(&[0.0, 4.0], system);
    let c = l.crossings(&l.branches(), system, find, &()).unwrap();
    assert_eq!((c[0].value, c[0].root.z.re), (0.0, -2.0));
}
