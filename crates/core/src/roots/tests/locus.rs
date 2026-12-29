//! М-C-030…033, М-K-021.

use core::sync::atomic::{AtomicUsize, Ordering};

use super::super::locus::{
    Branch, Finder, Locus, assign, hungarian, locus, locus_in_portions, portion_size,
    value_decimals,
};
use super::*;
use crate::cancel::Cancel;

fn grid(from: f64, step: f64, n: usize) -> Vec<f64> {
    (0..=n).map(|k| from + step * k as f64).collect()
}

/// D(K) = d + K·n для целых коэффициентов.
fn family(d: &[i64], n: &[i64]) -> impl Fn(f64) -> Result<Bounded> + Sync {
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

/// Просьба об отмене после `at` ответов «нет»; дальше всегда «да».
struct After {
    asked: AtomicUsize,
    at: usize,
}

impl After {
    fn new(at: usize) -> Self {
        Self { asked: AtomicUsize::new(0), at }
    }
}

impl Cancel for After {
    fn is_cancelled(&self) -> bool {
        self.asked.fetch_add(1, Ordering::Relaxed) >= self.at
    }
}

#[test]
fn m_c_031_cancel_keeps_a_prefix() {
    let values = grid(1.0, 0.01, 999);
    let full = build(&values, |a| Ok(uc03(a)));
    let mut longest = 0;
    for at in [0, 1, 2, 30, 3000] {
        let cancel = After::new(at);
        let ready = |_, part: &[Roots]| assert!(!part.is_empty());
        let l = locus_in_portions(&values, |a| Result::Ok(uc03(a)), find, &cancel, ready).unwrap();
        let n = l.values().len();
        // узел спрашивает хотя бы раз до счёта
        assert!(n <= at, "{at}: {n}");
        assert_eq!((l.values(), l.roots()), (&full.values()[..n], &full.roots()[..n]));
        longest = longest.max(n);
        // после «да» источник больше не спрашивают
        if cfg!(not(feature = "parallel")) {
            assert_eq!(cancel.asked.into_inner(), at + 1);
        }
    }
    assert!(longest > 256, "{longest}");
}

#[test]
fn cancel_stops_inside_a_node() {
    // Застревающий Бэрстоу: 7802 итерации, опрос — на каждой
    let stalled = from_f64(&compat::STALLED);
    let cancel = After::new(5000);
    assert_eq!(super::super::compat::find(&stalled, &cancel), Err(Error::Cancelled));
    assert_eq!(cancel.asked.into_inner(), 5001);
    let enough = After::new(usize::MAX);
    super::super::compat::find(&stalled, &enough).unwrap();
    assert_eq!(enough.asked.into_inner(), 7802);
    // Стадия 3: 14 + 7 проходов и два опроса до и после уточнения
    let (d, m) = system60();
    let p = Bounded::new(d.to_dd().unwrap(), m.to_dd().unwrap().to_f64()).unwrap();
    let enough = After::new(usize::MAX);
    find(&p, &enough).unwrap();
    let asked = enough.asked.into_inner();
    assert_eq!(asked, 14 + 7 + 2);
    for at in 0..asked {
        assert_eq!(find(&p, &After::new(at)), Err(Error::Cancelled), "{at}");
    }
    // прерванный внутри узла годограф — пустой, а не отказ
    let l = locus(&[1.0, 2.0], |_| Result::Ok(p.clone()), find, &After::new(3)).unwrap();
    assert!(l.values().is_empty());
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
    let finder: Finder = |_, _| Err(Error::RootDegree);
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
    // Вернувшийся корень начинает новую ветвь: в узле 3 корней снова два
    assert_eq!(length, [1, 2, 4]);
    assert_eq!(b[2].start, 3);
}

/// Каждый корень каждого узла — ровно на одной ветви, как бы ни менялся порядок.
/// FR-ROO-003, R-4.3c-1.
#[test]
fn m_k_021_branches_keep_every_root() {
    // Коэффициенты P и Q — от −3 до 3, старшие часто нулевые: порядок растёт,
    // падает и меняется посреди сетки
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % 7) as i64 - 3
    };
    let grid: Vec<f64> = (0..9).map(|k| f64::from(k) - 2.0).collect();
    let (mut grew, mut fell) = (0, 0);
    for _ in 0..400 {
        let p: Vec<i64> = (0..6).map(|_| next()).collect();
        let mut q: Vec<i64> = (0..6).map(|_| next()).collect();
        // при A = 0 порядок ниже, чем рядом
        let p = [[0, 0].as_slice(), &p[2..]].concat();
        q[0] = q[0].min(1);
        let l = build(&grid, family(&p, &q));
        let counts: Vec<usize> = l.roots().iter().map(|r| r.as_slice().len()).collect();
        grew += usize::from(counts.windows(2).any(|w| w[1] > w[0]));
        fell += usize::from(counts.windows(2).any(|w| w[1] < w[0]));
        let branches = l.branches();
        for (k, roots) in l.roots().iter().enumerate() {
            let at = |b: &Branch| k.checked_sub(b.start).and_then(|i| b.roots.get(i).copied());
            let mut drawn: Vec<Complex> = branches.iter().filter_map(at).map(|r| r.z).collect();
            let mut found: Vec<Complex> = roots.as_slice().iter().map(|r| r.z).collect();
            let order =
                |a: &Complex, b: &Complex| a.re.total_cmp(&b.re).then(a.im.total_cmp(&b.im));
            drawn.sort_by(order);
            found.sort_by(order);
            assert_eq!(drawn, found, "{p:?} {q:?}, узел {k}");
        }
    }
    assert!(grew > 100 && fell > 100, "{grew} {fell}");
}

/// М-C-030: узлы — из общей сетки.
#[test]
fn m_c_030_nodes_come_from_the_grid() {
    use crate::grid::{Grid, GridNumber, LOCUS_LAST};
    let number = |t: &str| t.parse::<GridNumber>().unwrap();
    let nodes = |from: &str, to: &str, step: &str| {
        Grid::by_step(&number(from), &number(to), &number(step), LOCUS_LAST).nodes().unwrap()
    };
    for (from, to, step, last) in [
        ("1", "12", "1", 11),
        ("0", "0.35", "0.1", 4),
        ("0", "0.15", "0.1", 2),
        ("0", "0.25", "0.1", 2),
        ("0", "0.45", "0.1", 4),
        ("0", "0.34999999999999999", "0.1", 3),
        ("10000", "10000.349999999999", "0.1", 3),
        ("1000000000000000", "1000000000000007", "2.75", 3),
        ("0", "1", "5e-11", 0),
        ("1", "0", "0.1", 0),
        ("0", "2", "0.0001", 10_000),
    ] {
        assert_eq!(nodes(from, to, step).len(), last + 1, "{from} {to} {step}");
    }
    let l = build(&nodes("0", "1", "0.1"), |a| Ok(uc03(a)));
    assert_eq!((l.values()[3], l.values()[10]), (0.3, 1.0));
    let l = build(&nodes("0.3", "0.7", "0.1"), |a| Ok(uc03(a)));
    assert_eq!(l.values()[3], 0.6);
}
