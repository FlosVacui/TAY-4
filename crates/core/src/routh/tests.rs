//! Контрольные числа `d_routh.md` и `k2_analysis.md` (М-K-060…063). Имя теста
//! начинается с номера блока.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::*;
use crate::grid::{Grid, GridNumber, ROUTH_LAST};
use crate::math::ldexp;
use crate::pade::{PadeOrder, pade_fraction};
use crate::{Complex, Dd};

/// Точная дробь из десятичной записи.
fn dec(text: &str) -> RBig {
    let (mantissa, places) = text
        .split_once('.')
        .map_or((text.to_owned(), 0), |(a, b)| (format!("{a}{b}"), b.len() as isize));
    RBig::from_str_radix(&mantissa, 10).unwrap() / RBig::from(10).pow(places)
}

fn poly(c: Vec<RBig>) -> Poly<RBig> {
    Poly::new(c).unwrap()
}

fn whole(c: &[i64]) -> Poly<RBig> {
    poly(c.iter().map(|&x| x.into()).collect())
}

/// Точное произведение множителей со степенями.
fn product(factors: &[(Poly<RBig>, usize)]) -> Poly<RBig> {
    let all = factors.iter().flat_map(|(p, n)| core::iter::repeat_n(p.clone(), *n));
    Poly::product(&all.collect::<Vec<_>>()).unwrap()
}

/// Коэффициенты точного многочлена, округлённые по одному разу до f64.
fn rounded(p: &Poly<RBig>) -> Vec<f64> {
    p.coeffs().iter().map(|x| x.to_f64().value()).collect()
}

fn bounded(c: &[f64]) -> Bounded {
    (&Poly::new(c.to_vec()).unwrap()).into()
}

fn with_majorant(c: &[f64], m: &[f64]) -> Bounded {
    let c = Poly::new(c.to_vec()).unwrap().to_dd();
    Bounded::new(c, Poly::new(m.to_vec()).unwrap()).unwrap()
}

fn full(c: &[f64]) -> Routh {
    routh(&bounded(c), &()).unwrap()
}

/// Пара (R₊, R₀) массива.
fn pair(c: &[f64]) -> (usize, usize) {
    let r = full(c);
    assert_eq!(r.left() + r.count.right + r.count.axis, r.degree);
    (r.count.right, r.count.axis)
}

fn row(c: &[f64]) -> Option<usize> {
    full(c).recheck.map(|r| r.row)
}

/// Звено: числитель, знаменатель, запаздывание.
type Link<'a> = (&'a [&'a [f64]], &'a [&'a [f64]], f64);

/// D = P₀ + P_G + P_H с мажорантой: М-B-035, М-B-036, дробь Паде порядка 10.
fn closed_loop(links: [Link<'_>; 4]) -> Bounded {
    let part = |factors: &[&[f64]], pade: Poly<Dd>| {
        let factors = factors.iter().map(|&f| bounded(f));
        factors.fold(pade.into(), |acc: Bounded, f| acc.mul(&f).unwrap())
    };
    let [(nw, dw), (nr, dr), (nh, dh), (ng, dg)] = links.map(|(num, den, tau)| {
        let (n, d) = if tau > 0.0 {
            let f = pade_fraction(PadeOrder::try_from(10).unwrap(), tau).unwrap();
            (f.num, f.den)
        } else {
            (Poly::one(), Poly::one())
        };
        (part(num, n), part(den, d))
    });
    let mul = |f: [&Bounded; 4]| Bounded::product(&f).unwrap();
    let p0 = mul([&dr, &dw, &dh, &dg]);
    let pg = mul([&nr, &ng, &dh, &dw]);
    let ph = mul([&nr, &nw, &nh, &dg]);
    p0.add(&pg).unwrap().add(&ph).unwrap()
}

/// Система порядка 60 из М-B-040.
fn order_60() -> Bounded {
    let lag = |t: f64| [t, 1.0];
    let (w, h, g, r, z) = (lag(0.5), lag(0.2), lag(0.1), lag(0.05), lag(0.3));
    let mut lead: Vec<&[f64]> = vec![&[5.0]];
    lead.extend([&z[..]; 9]);
    closed_loop([
        (&[], &[&w[..]; 9], 0.8),
        (&lead, &[&r[..]; 9], 0.0),
        (&[], &[&h[..]; 9], 0.3),
        (&[&[0.3]], &[&g[..]; 3], 0.1),
    ])
}

/// Фиксированная система Паде степени 25 (раздел 7).
fn pade_25() -> Bounded {
    let t = [1.89, 1.33, 1.81, 0.32, 0.99].map(|t| [t, 1.0]);
    closed_loop([
        (&[&[1.76]], &[&t[0], &t[1]], 0.45),
        (&[], &[&t[4]], 0.0),
        (&[], &[&t[2], &t[3]], 0.86),
        (&[&[0.0]], &[], 0.0),
    ])
}

/// 2·sin((2j + 1)π/40) при 400 битах.
const BUTTERWORTH: [&str; 10] = [
    "0.15691819145568989006592049198691939736391175421206",
    "0.46689072771181082353548886040574169757148380777504",
    "0.76536686473017954345691996806079773352268912497125",
    "1.0449971294318977299757957603565876468307743830465",
    "1.2988960966603673114526415417875257585550056243438",
    "1.520811931200061876349188729689803999777494132078",
    "1.705280328708184443038766916260824271634532563858",
    "1.8477590650225735122563663787935765736448332517273",
    "1.9447398407953532036672916682375952880051527388125",
    "1.9938346674662559523955468174840888403178537631897",
];

fn butterworth_20() -> Vec<f64> {
    let factors = BUTTERWORTH.map(|s| (poly(vec![1.into(), dec(s), 1.into()]), 1));
    rounded(&product(&factors))
}

/// `golden.txt`, система 2 (М-D-009).
const GOLDEN_2: [f64; 8] = [0.125, 5.1875, 97.625, 975.125, 4705.0, 5130.0, 2520.0, 3360.0];
/// UC-03, схема А, без свободного члена 1 + A.
const UC_03: [f64; 3] = [0.316_017, 1.5571, 2.27];
/// Контрпример М-D-008: пара (3, 2), у V2 — (5, 0).
const COUNTEREXAMPLE: [f64; 8] = [1.0, 0.0, 6.0, 20.0, -256.0, 0.0, -1536.0, -5120.0];

fn uc_03(a: f64) -> [f64; 4] {
    [UC_03[0], UC_03[1], UC_03[2], 1.0 + a]
}

#[test]
fn m_d_003_zeros() {
    let noise = 3.0 * 0.1 - 0.3;
    assert!(noise != 0.0 && noise < 1e-15);
    let r = |c: &[f64], m: &[f64]| routh(&with_majorant(c, m), &()).unwrap();
    let double_pair = r(&[1.0, noise, 2.0, noise, 1.0], &[1.0, 0.6, 2.0, 0.6, 1.0]);
    assert_eq!(double_pair.count, RootCount { right: 0, axis: 4 });
    let zero_root = r(&[1.0, 1.0, 1.0, noise], &[1.0, 1.0, 1.0, 0.6]);
    assert_eq!((zero_root.count, zero_root.zero_roots), (RootCount { right: 0, axis: 1 }, 1));
    let lower = full(&[0.0, 1.0, 1.0]);
    assert_eq!((lower.degree, lower.count), (1, RootCount { right: 0, axis: 0 }));
    // Без мажоранты шум — настоящий коэффициент.
    assert_eq!(pair(&[1.0, 1.0, 1.0, noise]), (0, 0));

    assert_eq!(routh(&bounded(&[0.0]), &()), Err(Error::ZeroPolynomial));
    let all_noise = with_majorant(&[noise, noise], &[0.6, 0.6]);
    assert_eq!(routh(&all_noise, &()), Err(Error::ZeroPolynomial));
}

#[test]
fn m_d_003_rounds_once_to_f64() {
    // 1 + 2⁻⁶⁰ у double-double отличает (2, 0) от границы; в f64 это граница.
    let tiny = ldexp(1.0, -60);
    let c = [Dd::ONE, Dd::ONE, Dd::ONE, Dd::from_sum(1.0, tiny)];
    let d: Bounded = Poly::new(c.to_vec()).unwrap().into();
    assert_eq!(routh(&d, &()).unwrap().count, RootCount { right: 0, axis: 2 });
    assert_eq!(routh_exact(&d.poly().to_exact(), &()).unwrap(), RootCount { right: 2, axis: 0 });
}

#[test]
fn m_d_004_range_loss_goes_to_the_exact_path() {
    let p = |k| ldexp(1.0, k);
    let r = full(&[1.0, (1.0 + f64::EPSILON) * p(-560), p(1000)]);
    assert_eq!(r.recheck, Some(Recheck { row: 0, cause: Cause::Range }));
    assert_eq!(r.count, RootCount { right: 0, axis: 0 });
}

#[test]
fn m_d_005_requests() {
    // Диапазон δ: произведение 2⁻⁹⁴⁰ в границах, оценка 2⁻⁹⁹² — нет.
    let r = full(&[1.0, 1.0, ldexp(1.0, -940), 1.0]);
    assert_eq!(r.recheck, Some(Recheck { row: 0, cause: Cause::Range }));
    assert_eq!(r.count, RootCount { right: 2, axis: 0 });

    let pairs = |zeta: &str, n| {
        rounded(&product(&[(poly(vec![1.into(), dec(zeta) * RBig::from(2), 1.into()]), n)]))
    };
    for (zeta, n, right, at) in [
        ("0.0000001", 2, 0, Some(3)),
        ("-0.0000001", 2, 4, Some(3)),
        ("0.0000007", 2, 0, Some(3)),
        ("0.000001", 2, 0, None),
        ("0.000001", 3, 0, Some(5)),
    ] {
        let c = pairs(zeta, n);
        assert_eq!((pair(&c), row(&c)), ((right, 0), at), "{zeta} {n}");
    }
    assert_eq!(full(&pairs("0.0000001", 2)).recheck.unwrap().cause, Cause::ZeroRow);
    let one_small = full(&[1.0, 1.0, 2.0, 1.0 + 1e-13, 1.0, 1.0, 0.5]);
    assert_eq!(one_small.recheck, Some(Recheck { row: 2, cause: Cause::SmallElement }));
}

#[test]
fn m_d_006_zero_row() {
    for (c, want) in [
        (&[1.0, 1.0, 1.0, 1.0][..], (0, 2)),
        (&[1.0, -1.0, 1.0, -1.0], (1, 2)),
        (&[1.0, 0.0, 2.0, 0.0, 1.0], (0, 4)),
        (&[1.0, 0.0, 3.0, 0.0, 3.0, 0.0, 1.0], (0, 6)),
        (&[1.0, -1.0, 2.0, -2.0, 1.0, -1.0], (1, 4)),
        (&[1.0, 2.0, 3.0, 6.0, -4.0, -8.0], (1, 2)),
        (&[1.0, 15.0, 75.0, 1125.0], (0, 2)),
    ] {
        assert_eq!(pair(c), want, "{c:?}");
        assert_eq!(full(c).recheck.unwrap().cause, Cause::ZeroRow, "{c:?}");
    }
    assert_eq!(row(&[1.0, 0.0, 2.0, 0.0, 1.0]), Some(1));
    assert_eq!(row(&[1.0, 1.0, 1.0, 1.0]), Some(2));
}

#[test]
fn m_d_007_zero_pivot() {
    for c in [&[1.0, 1.0, 2.0, 2.0, 3.0][..], &[1.0, 1.0, 2.0, 2.0, 3.0, 5.0]] {
        assert_eq!(pair(c), (2, 0));
        assert_eq!(full(c).recheck, Some(Recheck { row: 2, cause: Cause::ZeroPivot }));
    }
    assert_eq!(pair(&COUNTEREXAMPLE), (3, 2));
    assert_eq!(full(&COUNTEREXAMPLE).recheck, Some(Recheck { row: 1, cause: Cause::ZeroPivot }));
}

#[test]
fn m_d_009_results() {
    for (c, want) in [
        (&[1.0, 3.0][..], (0, 0)),
        (&GOLDEN_2, (2, 0)),
        (&[0.01152, 0.34488, 3.993, 19.629, 37.17, 49.2, 36.0], (0, 0)),
        (&[1.0, 6.0, 5.0], (0, 0)),
        (&[2.9, 0.85, 3.0], (0, 0)),
        // Раздел 8.
        (&[7.0], (0, 0)),
        (&[1.0, 0.0, 0.0], (0, 2)),
        (&[1.0, 1.0, 0.0, 0.0], (0, 2)),
        (&[1.0, 0.0, -1.0, 0.0], (1, 1)),
        (&[-1.0, -1.0, -1.0], (0, 0)),
        (&[1.0, -3.0, 2.0], (2, 0)),
        (&[-1.0, 1.0], (1, 0)),
    ] {
        assert_eq!(pair(c), want, "{c:?}");
    }
    // Быстрая таблица справляется сама.
    assert_eq!(full(&GOLDEN_2).recheck, None);
    assert_eq!(full(&[1.0, 3.0]).recheck, None);
    assert_eq!(full(&[1.0, 6.0, 5.0]).recheck, None);
    for a in 0..=12 {
        assert_eq!(pair(&uc_03(f64::from(a))), (if a > 10 { 2 } else { 0 }, 0), "{a}");
    }
    assert_eq!(pair(&uc_03(10.1849)), (2, 0));
    assert_eq!(pair(&uc_03(10.184_895)), (0, 0));
}

/// Таблица «Контрольные числа для 5.3»: пара по битам и строка первого запроса.
#[test]
fn m_d_009_regression_table() {
    let power = |n| rounded(&product(&[(whole(&[1, 1]), n)]));
    for n in [20, 24, 25, 28, 30, 33, 34, 40, 60] {
        assert_eq!(pair(&power(n)), (0, 0), "{n}");
    }
    // Строка первого запроса та же, что у модели с мантиссой 106 бит.
    assert_eq!([20, 24, 25, 30].map(|n| row(&power(n))), [None, Some(22), Some(21), Some(19)]);
    let c = butterworth_20();
    assert_eq!((pair(&c), row(&c)), ((0, 0), Some(19)));
    let shifts: Vec<_> = (1..=26).map(|k| (whole(&[1, k]), 1)).collect();
    let c = rounded(&product(&shifts));
    assert_eq!((pair(&c), row(&c)), ((0, 0), Some(22)));
    for (d, degree, right, at) in [(pade_25(), 25, 0, 24), (order_60(), 60, 14, 30)] {
        let r = routh(&d, &()).unwrap();
        assert_eq!((r.degree, r.count), (degree, RootCount { right, axis: 0 }));
        assert_eq!(r.recheck.map(|x| x.row), Some(at));
    }
    for (left, right) in [(14, 14), (42, 18)] {
        let c = rounded(&product(&[(whole(&[1, 1]), left), (whole(&[1, -1]), right)]));
        assert_eq!(pair(&c), (right, 0));
    }
}

/// Раздел 7, п. 1: округление коэффициентов само уводит корни с оси.
#[test]
fn m_d_009_truth_is_the_rounded_input() {
    for (n, axis) in [(20, 2), (30, 2), (40, 2), (60, 0)] {
        let p = product(&[(whole(&[1, 0, 1]), 1), (whole(&[1, 1]), n - 2)]);
        assert_eq!(routh_exact(&p, &()).unwrap(), RootCount { right: 0, axis: 2 });
        assert_eq!(pair(&rounded(&p)), (0, axis), "{n}");
    }
}

#[test]
fn m_d_011_stability() {
    let state = |c: &[f64]| full(c).stability();
    assert_eq!(state(&[2.9, 0.85, 3.0]), Stability::Stable);
    assert_eq!(state(&[1.0, 1.0, 1.0, 1.0]), Stability::Boundary);
    assert_eq!(state(&GOLDEN_2), Stability::Unstable(2));
    assert_eq!(state(&COUNTEREXAMPLE), Stability::Unstable(3));
}

/// Группа с центром re, ошибкой r и шумом s.
fn group(re: f64, radius: f64, noise: f64) -> RootGroup {
    RootGroup { center: Complex::new(re, 1.0), multiplicity: 2, radius, noise }
}

#[test]
fn m_d_009_axis_proximity() {
    let none = RootCount { right: 2, axis: 0 };
    let at = |count, levels: &[&[RootGroup]]| {
        let mut asked = 0;
        let p = axis_proximity(count, |level| {
            assert_eq!(level as usize, asked);
            asked += 1;
            levels.get(level as usize).map(|g| g.to_vec())
        });
        (p.state, p.roots, asked)
    };
    let (inside, outside) = (group(-0.25, 0.25, 0.5), group(-1.0, 0.25, 0.5));
    let overlap = group(0.75, 0.25, 0.5);
    // Граница |Re c| + r = s — внутри, |Re c| − r = s — ещё не вне.
    assert_eq!(at(none, &[&[inside]]), (AxisProximity::Noise, 2, 1));
    assert_eq!(at(none, &[&[outside]]), (AxisProximity::Away, 0, 1));
    assert_eq!(at(none, &[&[overlap]]), (AxisProximity::Unresolved, 0, 2));
    // Перекрытие снимается уточнением.
    assert_eq!(at(none, &[&[overlap], &[outside]]), (AxisProximity::Away, 0, 2));
    assert_eq!(at(none, &[&[overlap], &[overlap], &[inside]]), (AxisProximity::Noise, 2, 3));
    // Одна подтверждённая группа — уже звезда, даже если другая не решена.
    assert_eq!(at(none, &[&[overlap, inside]]), (AxisProximity::Noise, 2, 2));
    assert_eq!(at(none, &[&[inside, inside, outside]]), (AxisProximity::Noise, 4, 1));
    // (p + 1)²⁵: s = 0,46. С ошибкой центра ответ есть, с радиусом покрытия
    // группы (55, М-C-018) его не было бы (R-5.3-2).
    assert_eq!(at(none, &[&[group(-1.0, 1e-15, 0.46)]]), (AxisProximity::Away, 0, 1));
    assert_eq!(at(none, &[&[group(-1.0, 55.2, 0.46)]]), (AxisProximity::Unresolved, 0, 2));
    // Точный корень на оси корней не ждёт; NaN ничего не доказывает.
    let on_axis = RootCount { right: 0, axis: 2 };
    assert_eq!(at(on_axis, &[]), (AxisProximity::Exact, 0, 1));
    assert_eq!(at(on_axis, &[&[outside]]), (AxisProximity::Exact, 0, 1));
    assert_eq!(at(none, &[&[group(f64::NAN, 0.0, 1.0)]]), (AxisProximity::Unresolved, 0, 2));
    assert_eq!(at(none, &[]), (AxisProximity::Unresolved, 0, 1));
}

#[test]
fn m_d_010_cells() {
    let cell = |right, near_axis| Cell::Count { right, near_axis }.to_string();
    assert_eq!(cell(0, false), " 0 ");
    assert_eq!(cell(2, false), " 2 ");
    assert_eq!(cell(0, true), " 0*");
    assert_eq!(cell(9, true), " 9*");
    assert_eq!(cell(10, true), " 10");
    assert_eq!(cell(12, false), " 12");
    assert_eq!(Cell::Degenerate.to_string(), " В ");
    assert_eq!(Cell::Failed.to_string(), " - ");
    let failed = NodeResult::Failed(Error::RootCountInvariant);
    assert_eq!(failed.cell(), Cell::Failed);
}

fn number(text: &str) -> GridNumber {
    text.parse().unwrap()
}

fn steps(from: &str, to: &str, step: &str) -> Grid {
    Grid::by_step(&number(from), &number(to), &number(step), ROUTH_LAST)
}

fn text(table: &RouthTable) -> Vec<String> {
    let line = |row: &Vec<NodeResult>| row.iter().map(|x| x.cell().to_string()).collect();
    table.rows.iter().map(line).collect()
}

/// Заменитель корней: «вне полосы» — звезда остаётся только за R₀ > 0.
#[allow(clippy::unnecessary_wraps)]
fn away(_: &Bounded, _: u32) -> Option<Vec<RootGroup>> {
    Some(Vec::new())
}

#[test]
fn m_d_002_table_of_uc_03() {
    let none = Grid::single(&number("0"));
    let scheme_a = |a: f64, _: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&uc_03(a))));
    let t = routh_table(&steps("0", "12", "1"), &none, scheme_a, away, &()).unwrap();
    assert_eq!(text(&t), [" 0 ".repeat(11) + " 2  2 "]);
    assert!(!t.is_partial());
    // Схема Б: D = p(0,73p + 1)(0,37p + 1) + A, при A = 0 — нулевой корень.
    let scheme_b = |a: f64, _: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&[0.2701, 1.1, 1.0, a])));
    let t = routh_table(&steps("0", "6", "3"), &none, scheme_b, away, &()).unwrap();
    assert_eq!(text(&t), [" 0* 0  2 "]);
    // Нет букв — одна клетка.
    let t = routh_table(&none, &none, scheme_a, away, &()).unwrap();
    assert_eq!((t.a.len(), t.b.len(), text(&t)), (1, 1, vec![" 0 ".to_owned()]));
}

#[test]
fn m_d_002_degenerate_nodes_do_not_stop_the_table() {
    // W = 1/(p + 1), H = R = 1, G = A(p + 2)/(p + 1): D = (1 + A)(p + 1)(p + 2).
    let node = |a: f64, b: f64| {
        Ok::<_, Error>(if b > 0.0 && a == 0.0 {
            NodePoly::Degenerate(Degeneracy::Declared)
        } else {
            NodePoly::Poly(bounded(&[1.0 + a, 3.0 * (1.0 + a), 2.0 * (1.0 + a)]))
        })
    };
    let t = routh_table(&steps("-2", "0", "1"), &steps("0", "1", "1"), node, away, &()).unwrap();
    assert_eq!(text(&t), [" 0  В  0 ", " 0  В  В "]);
    assert_eq!(t.degenerate(Degeneracy::ZeroPolynomial), 2);
    assert_eq!(t.degenerate(Degeneracy::Declared), 1);
}

/// Отвечает «да» начиная с вопроса номер `after`; после «да» спрашивать нельзя.
struct StopAfter {
    after: usize,
    asked: AtomicUsize,
}

impl Cancel for StopAfter {
    fn is_cancelled(&self) -> bool {
        self.asked.fetch_add(1, Ordering::Relaxed) >= self.after
    }
}

fn stop_after(after: usize) -> StopAfter {
    StopAfter { after, asked: AtomicUsize::new(0) }
}

#[test]
fn m_d_002_cancel_keeps_whole_rows() {
    let node = |a: f64, b: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, a, b])));
    let (a, b) = (steps("1", "5", "1"), steps("1", "4", "1"));
    let whole = routh_table(&a, &b, node, away, &()).unwrap();
    // Два вопроса на узел, пять узлов в строке: начатая строка отбрасывается.
    for (after, rows) in [(0, 0), (1, 0), (9, 0), (10, 1), (19, 1), (39, 3), (40, 4)] {
        let stop = stop_after(after);
        let t = routh_table(&a, &b, node, away, &stop).unwrap();
        assert_eq!((t.rows.len(), t.b.len(), t.is_partial()), (rows, 4, rows < 4));
        assert_eq!(t.rows, whole.rows[..rows]);
        // Ответ «да» окончателен: после него источник не спрашивают. В пуле
        // потоков одновременные вопросы возможны.
        if cfg!(not(feature = "parallel")) {
            assert_eq!(stop.asked.load(Ordering::Relaxed), (after + 1).min(40));
        }
    }
    // Ошибка сборки, пришедшая вместе с отменой, — это отмена.
    let failing = |_: f64, _: f64| Err::<NodePoly, _>(Error::Cancelled);
    let t = routh_table(&a, &b, failing, away, &stop_after(1)).unwrap();
    assert!(t.rows.is_empty() && t.is_partial());
}

/// Число вопросов об отмене за весь счёт.
fn questions(f: impl Fn(&StopAfter) -> Result<()>) -> usize {
    let stop = stop_after(usize::MAX);
    f(&stop).unwrap();
    let total = stop.asked.load(Ordering::Relaxed);
    // На любом вопросе «да» прекращает счёт.
    for after in [0, total / 2, total.saturating_sub(1)] {
        if after < total {
            assert_eq!(f(&stop_after(after)), Err(Error::Cancelled));
        }
    }
    total
}

#[test]
fn m_d_008_long_recount_asks_for_cancel() {
    let steps = |d: &Bounded| questions(|stop| routh(d, stop).map(drop));
    // Быстрая таблица отмену не опрашивает, точная — не реже раза на строку.
    assert_eq!(steps(&bounded(&GOLDEN_2)), 0);
    assert!(steps(&order_60()) >= 59);
    // Цепочка: каждый шаг деления, у всех слоёв кратности.
    let chain = rounded(&product(&[(whole(&[1, 0, 1]), 6)]));
    assert!(steps(&bounded(&chain)) >= 6, "{}", steps(&bounded(&chain)));

    let p = whole(&[1, 1, 2, 2, 3, 5, 7]);
    assert!(questions(|stop| hurwitz_exact(&p, stop).map(drop)) > 6);
    let far = bounded(&[1.0, ldexp(1.0, -500), ldexp(1.0, 1000)]);
    assert!(questions(|stop| hurwitz(&far, stop).map(drop)) > 0);
}

#[test]
fn m_d_002_first_assembly_error_wins() {
    #[derive(Debug, PartialEq)]
    enum Failure {
        Core(Error),
        Node(i64, i64),
    }
    impl From<Error> for Failure {
        fn from(e: Error) -> Self {
            Self::Core(e)
        }
    }
    let node = |a: f64, b: f64| {
        if a + b >= 4.0 {
            Err(Failure::Node(a as i64, b as i64))
        } else {
            Ok(NodePoly::Poly(bounded(&[1.0, 1.0])))
        }
    };
    let g = steps("0", "3", "1");
    assert_eq!(routh_table(&g, &g, node, away, &()), Err(Failure::Node(3, 1)));
    let far = steps("0", "1.79e308", "1.1e308");
    assert_eq!(routh_table(&far, &g, node, away, &()), Err(Failure::Core(Error::RangeHigh)));
}

fn minors(c: &[f64]) -> Vec<f64> {
    let h = hurwitz(&bounded(c), &()).unwrap();
    h.minors().iter().map(|m| m.to_exact().to_f64().value()).collect()
}

/// |x − y| ≤ 4u·|y|.
fn close(got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len());
    for (x, y) in got.iter().zip(want) {
        assert!((x - y).abs() <= 4.0 * crate::U * y.abs(), "{got:?} {want:?}");
    }
}

#[test]
fn m_d_012_minors() {
    for (c, want) in [
        (&[1.0, 2.0, 3.0, 4.0][..], &[2.0, 2.0, 8.0][..]),
        (&[0.5, 0.125, 0.0625], &[0.125, 1.0 / 128.0]),
        (&[1.0, 2.0, 3.0, 5.0], &[2.0, 1.0, 5.0]),
        (&[1.0, 1.0, 1.0, 1.0], &[1.0, 0.0, 0.0]),
        (&[1.0, 1.0, 2.0, 2.0, 3.0], &[1.0, 0.0, -3.0, -9.0]),
        (&[-1.0, -2.0, -3.0, -5.0], &[2.0, 1.0, 5.0]),
        (&[1.0, 0.0, 2.0, 0.0, 1.0], &[0.0, 0.0, 0.0, 0.0]),
        (&[1.0, -1.0, 1.0, -1.0], &[-1.0, 0.0, 0.0]),
        // Младший ноль остаётся: p(p + 1) — граница (FR-RTH-005).
        (&[1.0, 1.0, 0.0], &[1.0, 0.0]),
        (&[0.0, 0.0, 1.0, 2.0], &[2.0]),
        (&[3.0], &[]),
        (&[2.0, 0.0, 0.0], &[0.0, 0.0]),
        (
            &GOLDEN_2,
            &[
                5.1875,
                384.539_062_5,
                251_687.852_539_062_5,
                1_011_713_222.846_679_7,
                4_678_300_104_275.64,
                -4_034_176_470_448_650.5,
                -13_554_832_940_707_465_969.0,
            ],
        ),
    ] {
        close(&minors(c), want);
        let p = Poly::<RBig>::from_f64(c).unwrap();
        let exact: Vec<f64> =
            hurwitz_exact(&p, &()).unwrap().iter().map(|x| x.to_f64().value()).collect();
        close(&exact, want);
    }
    for (a, want) in [
        (1.0, [1.5571, 2.902_583, 5.805_166]),
        (10.0, [1.5571, 0.058_43, 0.642_73]),
        (11.0, [1.5571, -0.257_587, -3.091_044]),
    ] {
        for (x, y) in minors(&uc_03(a)).iter().zip(want) {
            assert!((x - y).abs() < 1e-14, "{x} {y}");
        }
    }
    assert_eq!(hurwitz(&bounded(&[0.0, 0.0]), &()), Err(Error::ZeroPolynomial));
    assert_eq!(hurwitz_exact(&Poly::zero(), &()), Err(Error::ZeroPolynomial));
}

#[test]
fn m_d_012_order_60() {
    let d = order_60();
    let h = hurwitz(&d, &()).unwrap();
    assert_eq!(h.minors().len(), 60);
    assert_eq!(h.minors().iter().filter(|m| m.signum() < 0).count(), 13);
    let logs: Vec<f64> = h.minors().iter().map(Minor::log10_abs).collect();
    let (low, high) = logs.iter().fold((0.0_f64, 0.0_f64), |(a, b), &x| (a.min(x), b.max(x)));
    assert!((low + 282.68).abs() < 0.005 && (high - 843.74).abs() < 0.005, "{low} {high}");
    assert!((logs[11] + 263.0).abs() < 1.0 && (logs[29] + 127.0).abs() < 1.0);
    let (m, k) = h.minors()[59].decimal();
    // Гаусс в double-double ошибался здесь в десятой цифре.
    assert_eq!((m, k), (-5.467_374_156_846_077, 843));
    assert!((logs[59] - k as f64 - log10(m.abs())).abs() < 1e-9, "{m} {k}");
}

#[test]
fn m_d_012_two_zero_minors_at_the_border() {
    for n in [12, 30] {
        let p = product(&[(whole(&[1, 0, 1]), 1), (whole(&[1, 1]), n - 2)]);
        let d: Bounded = p.to_dd().unwrap().into();
        let signs: Vec<i32> =
            hurwitz(&d, &()).unwrap().minors().iter().map(Minor::signum).collect();
        let want: Vec<i32> = (1..=n).map(|k| i32::from(k < n - 1)).collect();
        assert_eq!(signs, want, "{n}");
    }
}

#[test]
fn m_d_012_wide_range() {
    // Коэффициенты через весь диапазон f64.
    let c = [1.0, ldexp(1.0, -500), ldexp(1.0, 1000)];
    let h = hurwitz(&bounded(&c), &()).unwrap();
    assert_eq!(h.minors()[0].parts(), (Dd::ONE, -500));
    assert_eq!(h.minors()[1].parts(), (Dd::ONE, 500));
    // Младшее слово коэффициента под сдвигом не теряется.
    let long = Dd::from_sum(1.0, ldexp(1.0, -80));
    let c = vec![Dd::ONE, long.ldexp(-500), Dd::from(ldexp(1.0, 1000))];
    let h = hurwitz(&Poly::new(c).unwrap().into(), &()).unwrap();
    assert_eq!(h.minors()[0].parts(), (long, -500));
    // Точный минор за краями f64: Δ₂ = 2²⁰⁰⁰ − 2⁻²⁰, Δ₃ = 2⁻²⁰·Δ₂.
    let c = [1.0, ldexp(1.0, 1000), ldexp(1.0, 1000), ldexp(1.0, -20)];
    let h = hurwitz(&bounded(&c), &()).unwrap();
    assert_eq!(h.minors()[1].parts(), (Dd::ONE, 2000));
    assert_eq!(h.minors()[2].parts(), (Dd::ONE, 1980));
}

/// Знаки точны у устойчивых систем со слабым затуханием: порог 10⁻¹² в
/// double-double давал здесь ложные нули с порядка 12 (RV-5.3-1, R-5.3-1).
#[test]
fn m_d_012_weakly_damped_systems_keep_their_signs() {
    let factor = |a: &str, b: &str| (poly(vec![1.into(), dec(a), dec(b)]), 1);
    let c = rounded(&product(&[
        factor("0.09", "1.8"),
        factor("0.01", "2.7"),
        factor("0.03", "3"),
        factor("0.03", "2.8"),
        factor("0.07", "2.9"),
        factor("0.07", "2.7"),
    ]));
    let m = minors(&c);
    assert!((m[10] / 2.473e-22 - 1.0).abs() < 1e-3, "{:e}", m[10]);
    assert!((m[11] / 7.906e-20 - 1.0).abs() < 1e-3, "{:e}", m[11]);
    assert_eq!(checked(&bounded(&c)), (true, Agreement::Same));

    // UC-03 у самой границы: A = K_кр·(1 − 10⁻¹³), K_кр = a₁a₂/a₀ − 1.
    let [a0, a1, a2] = UC_03.map(|x| RBig::try_from(x).unwrap());
    let critical = a1 * a2 / a0 - RBig::ONE;
    let below = RBig::ONE - RBig::from(10).pow(-13);
    let d = uc_03((critical * below).to_f64().value());
    assert_eq!(pair(&d), (0, 0));
    assert_eq!(checked(&bounded(&d)), (true, Agreement::Same));

    // Затухания 0,01…0,09, частоты² 1,5…3,0: до округления все устойчивы.
    let mut state = 5_u64;
    let mut below = |n: u64| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695);
        (state >> 33) % n
    };
    let mut stable = 0;
    for n in [16, 20, 24, 30] {
        for _ in 0..12 {
            let q = |a: u64, b: u8| RBig::from_parts(a.into(), b.into());
            let factors: Vec<_> = (0..n / 2)
                .map(|_| (poly(vec![1.into(), q(1 + below(9), 100), q(15 + below(16), 10)]), 1))
                .collect();
            let c = rounded(&product(&factors));
            let h = hurwitz(&bounded(&c), &()).unwrap();
            assert_eq!(h.is_stable(), pair(&c) == (0, 0), "{c:?}");
            stable += usize::from(h.is_stable());
        }
    }
    assert_eq!(stable, 37);
}

#[test]
fn m_d_012_decimal_form() {
    let m = |x: f64| hurwitz(&bounded(&[1.0, x]), &()).unwrap().minors()[0];
    assert_eq!(m(1000.0).decimal(), (1.0, 3));
    assert_eq!(m(999.999_999_999_999_9).decimal(), (9.999_999_999_999_998, 2));
    assert_eq!(m(-0.25).decimal(), (-2.5, -1));
    assert_eq!(m(1e-300).decimal(), (1.0, -300));
    assert_eq!(m(1e300).decimal(), (1.0, 300));
    assert_eq!(m(f64::MAX).decimal(), (1.797_693_134_862_315_7, 308));
    let zero = hurwitz(&bounded(&[1.0, 0.0]), &()).unwrap().minors()[0];
    assert_eq!((zero.decimal(), zero.signum()), ((0.0, 0), 0));
    assert_eq!((zero.log10_abs(), zero.to_exact()), (f64::NEG_INFINITY, RBig::ZERO));
}

fn checked(d: &Bounded) -> (bool, Agreement) {
    let (r, h) = (routh(d, &()).unwrap(), hurwitz(d, &()).unwrap());
    (h.is_stable(), cross_check(d, &r, &h, &()).unwrap())
}

#[test]
fn m_d_013_routh_and_hurwitz_agree() {
    for (c, stable) in [
        (&GOLDEN_2[..], false),
        (&uc_03(10.0), true),
        (&uc_03(11.0), false),
        (&[1.0, 1.0, 0.0], false),
        (&[-4.0], true),
        (&[1.0, 1.0, 1.0, 1.0], false),
    ] {
        assert_eq!(checked(&bounded(c)), (stable, Agreement::Same), "{c:?}");
    }
    // a₀, Δ₁, Δ₂/Δ₁…: + + + + + + − + — две смены.
    let h = hurwitz(&bounded(&GOLDEN_2), &()).unwrap();
    let mut previous = 1;
    let quotients =
        h.minors().iter().map(|m| core::mem::replace(&mut previous, m.signum()) * m.signum());
    let quotients: Vec<i32> = quotients.collect();
    assert_eq!(quotients, [1, 1, 1, 1, 1, -1, 1]);
}

#[test]
fn m_d_013_reasons_of_disagreement() {
    // p³ + p² + p + (1 − δ): Δ₂ = δ. Устойчива при любом δ > 0.
    let c = |delta: f64| {
        let last = Dd::from_sum(1.0, -delta);
        Bounded::from(Poly::new(vec![Dd::ONE, Dd::ONE, Dd::ONE, last]).unwrap())
    };
    // δ = 2⁻⁵⁰ видят оба: порога нуля у определителей нет.
    assert_eq!(checked(&c(ldexp(1.0, -50))), (true, Agreement::Same));
    // δ = 2⁻⁶⁰ в f64 пропадает: по массиву Рауса — граница.
    assert_eq!(checked(&c(ldexp(1.0, -60))), (true, Agreement::InputRounding));
    // Пара с Re = 10⁻¹⁸ и (p + 0,3)¹⁰: в double-double система неустойчива, а
    // округление до f64 уводит пару влево. Оба вывода верны для своего входа.
    let p = product(&[
        (poly(vec![1.into(), dec("-0.000000000000000002"), 1.into()]), 1),
        (poly(vec![1.into(), dec("0.3")]), 10),
    ]);
    let d: Bounded = p.to_dd().unwrap().into();
    assert_eq!(routh(&d, &()).unwrap().stability(), Stability::Stable);
    assert_eq!(checked(&d), (false, Agreement::InputRounding));
    // Точная граница: Δ₂₉ = Δ₃₀ = 0, а массив Рауса после округления устойчив.
    let p = product(&[(whole(&[1, 0, 1]), 1), (whole(&[1, 3]), 28)]);
    let d: Bounded = p.to_dd().unwrap().into();
    assert_eq!(routh(&d, &()).unwrap().stability(), Stability::Stable);
    assert_eq!(checked(&d), (false, Agreement::InputRounding));
    // На порядке 60 точные нули Δ₅₉ = Δ₆₀ = 0 не тонут в округлениях.
    let p = product(&[(whole(&[1, 0, 1]), 1), (whole(&[1, 1]), 58)]);
    let h = hurwitz(&p.to_dd().unwrap().into(), &()).unwrap();
    let signs: Vec<i32> = h.minors()[56..].iter().map(Minor::signum).collect();
    assert_eq!(signs, [1, 1, 0, 0]);
    // Чужие результаты Рауса и Гурвица — ошибка, а не согласие.
    let stable = bounded(&[1.0, 2.0, 3.0, 4.0]);
    let foreign = routh(&bounded(&[1.0, -1.0]), &()).unwrap();
    let h = hurwitz(&stable, &()).unwrap();
    assert_eq!(cross_check(&stable, &foreign, &h, &()), Err(Error::RootCountInvariant));
    let two = routh(&bounded(&[1.0, -3.0, 2.0]), &()).unwrap();
    let one = bounded(&[1.0, -1.0]);
    assert_eq!(cross_check(&one, &two, &h, &()), Err(Error::RootCountInvariant));
    let own = routh(&stable, &()).unwrap();
    let foreign = hurwitz(&one, &()).unwrap();
    assert_eq!(cross_check(&stable, &own, &foreign, &()), Err(Error::RootCountInvariant));
}

/// η точно по определению: η > s ⇔ D(p − s) устойчив. Деление пополам Раусом.
fn eta_by_routh(d: &Bounded) -> Option<f64> {
    let p = d.flush_noise().trim().poly().to_exact();
    let stable_after = |s: f64| {
        // Сдвиг Тейлора схемой Горнера.
        let mut c = p.coeffs().to_vec();
        let shift = RBig::try_from(-s).unwrap();
        for last in (1..c.len()).rev() {
            for k in 1..=last {
                c[k] = &c[k] + &c[k - 1] * &shift;
            }
        }
        routh_exact(&poly(c), &()).unwrap() == RootCount { right: 0, axis: 0 }
    };
    let (mut low, mut high) = (-64.0, 64.0);
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if stable_after(middle) { low = middle } else { high = middle }
    }
    Some(0.5 * (low + high))
}

fn by_count(from: &str, to: &str, nodes: usize) -> Grid {
    Grid::by_count(&number(from), &number(to), nodes).unwrap()
}

fn no_eta(_: &Bounded) -> Option<f64> {
    None
}

#[test]
fn m_k_061_one_letter() {
    // W = A/((p + 1)(0,5p + 1)), R = 1/p: p³ + 3p² + 2p + 2A, граница A = 3.
    let node = |a: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, 3.0, 2.0, 2.0 * a])));
    let p = partition_1d(&by_count("1", "5", 81), node, eta_by_routh, &()).unwrap();
    assert_eq!((p.x.len(), p.nodes.len()), (81, 81));
    // A = 3 — узел 40: граница в узле, точно и один раз.
    assert_eq!((p.x[40], p.nodes[40].kind), (3.0, NodeKind::Boundary));
    assert_eq!(p.boundaries, [3.0]);
    assert_eq!((p.count(NodeKind::Stable), p.count(NodeKind::Unstable)), (40, 40));
    assert_eq!(p.count(NodeKind::Boundary), 1);
    let eta: Vec<f64> = p.nodes.iter().map(|x| x.eta.unwrap()).collect();
    assert!(eta[0] > 0.0 && eta[80] < 0.0 && eta[40].abs() < 1e-7);
    assert!(eta.windows(2).all(|w| w[0] > w[1]));

    // Между узлами — деление пополам.
    let p = partition_1d(&by_count("1", "5", 80), node, no_eta, &()).unwrap();
    assert_eq!(p.boundaries.len(), 1);
    assert!((p.boundaries[0] - 3.0).abs() <= 3e-14, "{:?}", p.boundaries);
    assert_eq!((p.count(NodeKind::Stable), p.nodes[0].eta), (40, None));
}

#[test]
fn m_k_061_all_boundaries_in_order() {
    // p + g(x), g = x(x − 1)(x − 2,5)(x − 4): η = g.
    let node = |x: f64| {
        let g = x * (x - 1.0) * (x - 2.5) * (x - 4.0);
        Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, g])))
    };
    let p = partition_1d(&by_count("-1", "5", 7), node, no_eta, &()).unwrap();
    assert_eq!(p.boundaries.len(), 4);
    for (x, want) in p.boundaries.iter().zip([0.0, 1.0, 2.5, 4.0]) {
        assert!((x - want).abs() <= 1e-13, "{:?}", p.boundaries);
    }
    // Граница в последнем узле не теряется.
    let p = partition_1d(&by_count("3", "4", 2), node, no_eta, &()).unwrap();
    assert_eq!(p.boundaries, [4.0]);
}

/// Отрезок границы выводится концами (R-5.3-6), η в его узлах — ровно 0
/// (R-5.3-7).
#[test]
fn m_k_061_boundary_segment() {
    let grid = by_count("0", "7", 8);
    let ends = |kinds: [char; 8]| {
        let node = |x: f64| {
            let g = match kinds[x as usize] {
                '0' => 0.0,
                '+' => 1.0,
                _ => -1.0,
            };
            Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, g])))
        };
        partition_1d(&grid, node, no_eta, &()).unwrap().boundaries
    };
    assert_eq!(ends(['0'; 8]), [0.0, 7.0]);
    assert_eq!(ends(['+', '0', '0', '0', '-', '-', '0', '-']), [1.0, 3.0, 6.0]);
    assert_eq!(ends(['0', '0', '+', '+', '+', '0', '0', '0']), [0.0, 1.0, 5.0, 7.0]);

    // D = p(p + 2 + x): нулевой корень при всех x. Число по корням не нужно.
    let node = |x: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, 2.0 + x, 0.0])));
    let p = partition_1d(&by_count("0", "1", 200), node, |_| Some(-1e-32), &()).unwrap();
    assert_eq!(p.boundaries, [0.0, 1.0]);
    assert_eq!(p.count(NodeKind::Boundary), 200);
    assert!(p.nodes.iter().all(|x| x.eta.map(f64::to_bits) == Some(0)));
}

/// Сколько раз деление пополам считает сторону на шаге от `from` до `to`.
fn halvings(from: f64, to: f64, stable: impl Fn(f64) -> bool) -> usize {
    let calls = AtomicUsize::new(0);
    let side = |x: f64| if stable(x) { NodeKind::Stable } else { NodeKind::Unstable };
    let count = |x: f64| {
        calls.fetch_add(1, Ordering::Relaxed);
        Ok::<_, Error>(side(x))
    };
    let found = partition::crossing((from, side(from)), (to, side(to)), count).unwrap();
    assert!(found.is_some());
    calls.load(Ordering::Relaxed)
}

/// Малые параметры: допуск — доля шага сетки (R-5.3-5).
#[test]
fn m_k_061_small_parameters() {
    for (to, at) in [("1e-12", 1e-13), ("1e-14", 3e-15), ("1e-200", 7e-201)] {
        let node = |x: f64| {
            Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, if x < at { 1.0 } else { -1.0 }])))
        };
        let p = partition_1d(&by_count("0", to, 2), node, no_eta, &()).unwrap();
        assert!((p.boundaries[0] / at - 1.0).abs() <= 2e-13, "{to} {:?}", p.boundaries);
        assert_eq!(halvings(0.0, to.parse().unwrap(), |x| x < at), 47, "{to}");
    }
    // Граница в нуле: счёт не идёт до субнормальных чисел, и h — расстояние
    // между узлами, а не их размер.
    for from in ["0", "-1e-3"] {
        let node = |x: f64| {
            Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, if x > 0.0 { 1.0 } else { -1.0 }])))
        };
        let p = partition_1d(&by_count(from, "1e-3", 2), node, no_eta, &()).unwrap();
        assert!(p.boundaries[0] > 0.0 && p.boundaries[0] <= 2e-17);
        assert!(halvings(from.parse().unwrap(), 1e-3, |x| x > 0.0) <= 48);
    }
    let node =
        |x: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, if x > 0.0 { 1.0 } else { -1.0 }])));
    // Субнормальные узлы: деление конечно.
    let p = partition_1d(&by_count("0", "1e-320", 2), node, no_eta, &()).unwrap();
    assert!(p.boundaries[0] < 1e-323);
}

#[test]
fn m_k_061_nodes_without_a_side() {
    // R = A, G = 1, W = 1/(p + 1), H = 1: D = (p + 1)(1 + A) + A.
    let node = |a: f64| {
        Ok::<_, Error>(if (1.0 + a).abs() < crate::ETA {
            NodePoly::Degenerate(Degeneracy::Declared)
        } else {
            NodePoly::Poly(bounded(&[1.0 + a, 1.0 + 2.0 * a]))
        })
    };
    let p = partition_1d(&by_count("-3", "-1", 3), node, eta_by_routh, &()).unwrap();
    let eta: Vec<f64> = p.nodes.iter().filter_map(|x| x.eta).collect();
    assert!((eta[0] - 2.5).abs() < 1e-12 && (eta[1] - 3.0).abs() < 1e-12 && eta.len() == 2);
    assert_eq!(p.count(NodeKind::Stable), 2);
    assert_eq!(p.count(NodeKind::Degenerate(Degeneracy::Declared)), 1);
    assert!(p.boundaries.is_empty());
    // Узел между −1,2 и −0,8 вырожден: через него границу не ищут.
    let p = partition_1d(&by_count("-1.2", "-0.8", 3), node, no_eta, &()).unwrap();
    assert!(p.boundaries.is_empty());
    // Знаки у соседей разные, вырождение попалось при делении пополам.
    let node = |a: f64| {
        let c = if a == 0.0 { [0.0, 0.0] } else { [1.0, a.signum()] };
        Ok::<_, Error>(NodePoly::Poly(bounded(&c)))
    };
    let p = partition_1d(&by_count("-1", "1", 2), node, no_eta, &()).unwrap();
    assert_eq!((p.count(NodeKind::Stable), p.count(NodeKind::Unstable)), (1, 1));
    assert!(p.boundaries.is_empty());
    let p = partition_1d(&by_count("-1", "1", 3), node, no_eta, &()).unwrap();
    assert_eq!(p.nodes[1].kind, NodeKind::Degenerate(Degeneracy::ZeroPolynomial));
    // Константа: корней нет, η не определена.
    let constant = |_: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&[0.0, 2.0])));
    let p = partition_1d(&by_count("0", "1", 2), constant, eta_by_routh, &()).unwrap();
    assert_eq!(p.nodes[0], EtaNode { kind: NodeKind::NoRoots, eta: None });
}

#[test]
fn m_k_061_bisection_reaches_the_limits_of_f64() {
    let jump = |at: f64| {
        move |x: f64| {
            Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, if x < at { 1.0 } else { -1.0 }])))
        }
    };
    // Размах больше f64, граница мала: конечное число шагов.
    let g = by_count("-1.7e308", "1.7e308", 2);
    let p = partition_1d(&g, jump(1e-3), no_eta, &()).unwrap();
    assert!((p.boundaries[0] - 1e-3).abs() <= 1e-14);
    // Допуск относительный: 2·10²⁰ делится до 10⁻¹⁴·2·10²⁰ за 47 шагов.
    let p = partition_1d(&by_count("1e20", "3e20", 2), jump(2.1e20), no_eta, &()).unwrap();
    assert!((p.boundaries[0] / 2.1e20 - 1.0).abs() <= 1e-14);
    assert_eq!(halvings(1e20, 3e20, |x| x < 2.1e20), 47);
}

/// W = A/((p + 1)(Bp + 1)), R = 1/p: Bp³ + (B + 1)p² + p + A.
#[allow(clippy::unnecessary_wraps)]
fn servo(a: f64, b: f64) -> core::result::Result<NodePoly, Error> {
    let d = Poly::new(vec![b.into(), Dd::from_sum(b, 1.0), Dd::ONE, a.into()]).unwrap();
    Ok(NodePoly::Poly(d.into()))
}

#[test]
fn m_k_062_two_letters() {
    let (a, b) = (by_count("0.21", "3", 56), by_count("0.55", "2.05", 31));
    assert_eq!(b.node(7), Ok(0.9));
    let p = partition_2d(&a, &b, servo, no_eta, &()).unwrap();
    assert_eq!((p.a.len() * p.b.len(), p.count(NodeKind::Stable)), (1736, 1040));
    assert_eq!(p.count(NodeKind::Unstable) + p.count(NodeKind::Boundary), 696);
    assert!(p.segments.len() > 20 && p.unresolved.is_empty());
    for &(x, y) in p.segments.iter().flatten() {
        assert!((x - 1.0 - 1.0 / y).abs() <= 1e-13 * x, "{x} {y}");
    }
    // Общая точка соседних отрезков — одна и та же: граница непрерывна.
    let mut ends: Vec<_> =
        p.segments.iter().flatten().map(|p| (p.0.to_bits(), p.1.to_bits())).collect();
    ends.sort_unstable();
    let single = ends.chunk_by(|a, b| a == b).filter(|c| c.len() == 1).count();
    assert_eq!(single, 2);

    // A = 1,75: B = 4/3, линейная интерполяция дала бы 1,546.
    let line = Grid::by_count(&number("1.75"), &number("2"), 2).unwrap();
    let p = partition_2d(&line, &by_count("1", "2", 2), servo, eta_by_routh, &()).unwrap();
    let on_edge = p.segments.iter().flatten().find(|x| x.0 == 1.75).unwrap();
    assert!((on_edge.1 - 4.0 / 3.0).abs() <= 1e-13);
    assert!((p.rows[0][0].eta.unwrap() - 0.026_073_55).abs() < 5e-9);
    assert!((p.rows[1][0].eta.unwrap() + 0.021_686_33).abs() < 5e-9);
}

/// p + g(a, b): η = g.
fn plane(
    g: impl Fn(f64, f64) -> f64 + Sync,
) -> impl Fn(f64, f64) -> core::result::Result<NodePoly, Error> + Sync {
    move |a, b| Ok(NodePoly::Poly(bounded(&[1.0, g(a, b)])))
}

fn first_order_eta(d: &Bounded) -> Option<f64> {
    let c = d.poly().coeffs();
    Some((c[1] / c[0]).to_f64())
}

#[test]
fn m_k_062_sixteen_cases() {
    let g = by_count("0", "1", 2);
    for code in 0..16_u8 {
        let v = [0, 1, 2, 3].map(|k| if code >> k & 1 == 1 { 1.0 } else { -1.0 });
        // Билинейная поверхность через вершины v₀(0,0), v₁(1,0), v₂(1,1), v₃(0,1).
        let f = |a: f64, b: f64| {
            (v[0] * (1.0 - a) + v[1] * a) * (1.0 - b) + (v[3] * (1.0 - a) + v[2] * a) * b
        };
        for shift in [0.0, 0.25, -0.25] {
            let p =
                partition_2d(&g, &g, plane(|a, b| f(a, b) + shift), first_order_eta, &()).unwrap();
            let saddle = code == 5 || code == 10;
            let lines = if code % 15 == 0 {
                0
            } else if saddle {
                2
            } else {
                1
            };
            if saddle && shift == 0.0 {
                assert_eq!((p.segments.len(), p.unresolved.as_slice()), (0, &[(0, 0)][..]));
                continue;
            }
            assert_eq!((p.segments.len(), p.unresolved.len()), (lines, 0), "{code}");
            for [p, q] in &p.segments {
                assert!(f(p.0, p.1) + shift < 1e-12 && f(q.0, q.1) + shift < 1e-12);
                // Отрезок не отрезает чужую вершину: в его середине знак поверхности
                // меняется поперёк, а не остаётся далеко от нуля.
                let (x, y) = (0.5 * (p.0 + q.0), 0.5 * (p.1 + q.1));
                assert!((f(x, y) + shift).abs() < 0.6, "{code} {shift} {x} {y}");
            }
        }
        // Без η спорная клетка не решается, остальные — решаются.
        let p = partition_2d(&g, &g, plane(|a, b| f(a, b) + 0.25), no_eta, &()).unwrap();
        assert_eq!(p.unresolved.len(), usize::from(code == 5 || code == 10));
    }
}

#[test]
fn m_k_062_saddle_pairs() {
    let g = by_count("-1", "1", 2);
    let cut = |shift: f64| {
        let p = partition_2d(&g, &g, plane(move |a, b| a * b + shift), first_order_eta, &());
        let mut s = p.unwrap().segments;
        for [p, q] in &mut s {
            if p > q {
                core::mem::swap(p, q);
            }
        }
        s
    };
    // ab + c: при c > 0 отрезаны углы с η < 0 — (1, −1) и (−1, 1).
    for (shift, corners) in [(0.5, [(1.0, -1.0), (-1.0, 1.0)]), (-0.5, [(1.0, 1.0), (-1.0, -1.0)])]
    {
        let found = cut(shift);
        for (x, y) in corners {
            let near = |p: (f64, f64)| (p.0 - x).abs() + (p.1 - y).abs() < 0.6;
            assert_eq!(found.iter().filter(|[p, q]| near(*p) && near(*q)).count(), 1);
        }
    }
}

#[test]
fn m_k_062_degenerate_corner_draws_nothing() {
    // Граница a = 1,5; узел (2, 0) вырожден.
    let node = |a: f64, b: f64| {
        Ok::<_, Error>(if a == 2.0 && b == 0.0 {
            NodePoly::Degenerate(Degeneracy::Declared)
        } else {
            NodePoly::Poly(bounded(&[1.0, a - 1.5]))
        })
    };
    let p =
        partition_2d(&by_count("0", "3", 4), &by_count("0", "2", 3), node, no_eta, &()).unwrap();
    assert_eq!(p.count(NodeKind::Degenerate(Degeneracy::Declared)), 1);
    assert_eq!(p.segments.len(), 1);
    assert!(p.segments[0].iter().all(|x| x.1 >= 1.0));
    assert!(p.unresolved.is_empty());
    // Узел без стороны внутри ребра: клетка не разрешена, ложной точки нет.
    let node = |a: f64, _: f64| {
        Ok::<_, Error>(if a == 0.0 {
            NodePoly::Degenerate(Degeneracy::ZeroPolynomial)
        } else {
            NodePoly::Poly(bounded(&[1.0, a]))
        })
    };
    let p =
        partition_2d(&by_count("-1", "1", 2), &by_count("0", "1", 3), node, no_eta, &()).unwrap();
    assert_eq!((p.segments.len(), p.unresolved.as_slice()), (0, &[(0, 0), (0, 1)][..]));
    // При a = 0 уходит единственный корень: слева он справа, а справа — слева. Граница там
    // и есть, хотя корней в самой точке нет (R-bug010-8).
    let lead = |a: f64, _: f64| {
        let sign = if a < 0.0 { -1.0 } else { 1.0 };
        Ok::<_, Error>(NodePoly::Poly(bounded(&[a * sign, sign])))
    };
    let p =
        partition_2d(&by_count("-1", "1", 2), &by_count("0", "1", 3), lead, no_eta, &()).unwrap();
    assert_eq!((p.segments.len(), p.unresolved.len()), (2, 0));
    assert!(p.segments.iter().flatten().all(|x| x.0.abs() < 1e-14), "{:?}", p.segments);
    // Граница только касается вершины: отрезка нулевой длины нет, узел отмечен.
    let p = partition_2d(
        &by_count("0", "1", 2),
        &by_count("0", "1", 2),
        plane(|a, b| a + b),
        no_eta,
        &(),
    );
    let p = p.unwrap();
    assert_eq!(
        (p.segments.len(), p.unresolved.len(), p.rows[0][0].kind),
        (0, 0, NodeKind::Boundary)
    );
    // Граница идёт по диагонали через вершины: концы — сами вершины.
    let p = partition_2d(
        &by_count("0", "1", 2),
        &by_count("0", "1", 2),
        plane(|a, b| a - b),
        no_eta,
        &(),
    );
    let s = p.unwrap().segments;
    assert_eq!(s, [[(0.0, 0.0), (1.0, 1.0)]]);
}

#[test]
fn m_k_060_errors_and_cancel_stop_the_partition() {
    let failing = |a: f64| {
        if a > 2.0 { Err(Error::RangeLow) } else { Ok(NodePoly::Poly(bounded(&[1.0, 1.0]))) }
    };
    let g = by_count("0", "4", 5);
    assert_eq!(partition_1d(&g, failing, no_eta, &()), Err(Error::RangeLow));
    assert_eq!(partition_2d(&g, &g, |a, _| failing(a), no_eta, &()), Err(Error::RangeLow));
    // Отказ при уточнении границы — тоже отказ.
    let inside = |a: f64| match a {
        0.0 => Ok(NodePoly::Poly(bounded(&[1.0, 1.0]))),
        4.0 => Ok(NodePoly::Poly(bounded(&[1.0, -1.0]))),
        _ => Err(Error::RangeHigh),
    };
    assert_eq!(partition_1d(&by_count("0", "4", 2), inside, no_eta, &()), Err(Error::RangeHigh));

    let node = |a: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, a - 1.5])));
    for after in [0, 3, 5] {
        let stop = stop_after(after);
        assert_eq!(partition_1d(&g, node, no_eta, &stop), Err(Error::Cancelled));
        // «Да» услышано один раз: больше источник не спрашивали. В пуле потоков
        // вопросы, заданные одновременно с первым «да», ещё возможны.
        if cfg!(not(feature = "parallel")) {
            assert_eq!(stop.asked.load(Ordering::Relaxed), after + 1);
        }
        let stop = stop_after(after);
        assert_eq!(partition_2d(&g, &g, |a, _| node(a), no_eta, &stop), Err(Error::Cancelled));
    }
}

/// Приёмник получает части ответа по порядку и без пропусков, чисел не меняет.
#[test]
fn ready_rows_make_up_the_answer() {
    let (a, b) = (by_count("0.21", "3", 7), by_count("0.55", "2.05", 5));
    let whole = routh_table(&a, &b, servo, away, &()).unwrap();
    let mut rows = Vec::new();
    let t = routh_table_in_rows(&a, &b, servo, away, &(), |j, row| {
        assert_eq!(j, rows.len());
        rows.push(row.to_vec());
    });
    assert_eq!((t.unwrap(), &rows), (whole.clone(), &whole.rows));
    // После отмены отдано ровно то, что в ответе.
    let mut rows = Vec::new();
    let stop = stop_after(20);
    let t = routh_table_in_rows(&a, &b, servo, away, &stop, |_, row| rows.push(row.to_vec()));
    assert_eq!(t.unwrap().rows, rows);
    assert_eq!(rows, whole.rows[..1]);

    let whole = partition_2d(&a, &b, servo, no_eta, &()).unwrap();
    let mut rows = Vec::new();
    let p = partition_2d_in_rows(&a, &b, servo, servo, no_eta, &(), |j, row| {
        assert_eq!(j, rows.len());
        rows.push(row.to_vec());
    });
    assert_eq!((p.unwrap(), &rows), (whole.clone(), &whole.rows));

    let line = |x: f64| servo(x, 1.0);
    let g = by_count("0.21", "3", 23);
    let whole = partition_1d(&g, line, eta_by_routh, &()).unwrap();
    let mut nodes = Vec::new();
    let p = partition_1d_in_portions(&g, line, line, eta_by_routh, &(), |start, part| {
        assert_eq!(start, nodes.len());
        assert!(!part.is_empty());
        nodes.extend_from_slice(part);
    });
    assert_eq!((p.unwrap(), &nodes), (whole.clone(), &whole.nodes));
    // Ошибка в строке: отданы только строки до неё.
    let failing = |a: f64, b: f64| if b > 1.0 { Err(Error::RangeLow) } else { servo(a, b) };
    let mut seen = 0;
    let t = routh_table_in_rows(&a, &b, failing, away, &(), |_, _| seen += 1);
    assert_eq!((t, seen), (Err(Error::RangeLow), 2));
}

/// Отвечает «да» один раз, на вопросе номер `at`, и потом снова «нет».
struct OnlyOnce {
    at: usize,
    asked: AtomicUsize,
}

impl Cancel for OnlyOnce {
    fn is_cancelled(&self) -> bool {
        self.asked.fetch_add(1, Ordering::Relaxed) == self.at
    }
}

/// Ответ «да» окончателен, даже если источник передумал (R-5.3-8): отмена
/// внутри точного пересчёта не должна стать клеткой « - ».
#[test]
fn m_d_002_single_yes_is_final() {
    let chain = rounded(&product(&[(whole(&[1, 0, 1]), 6)]));
    let node = |_: f64, _: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&chain)));
    let one = Grid::single(&number("0"));
    for at in [0, 3, 10] {
        let stop = OnlyOnce { at, asked: AtomicUsize::new(0) };
        let t = routh_table(&one, &one, node, away, &stop).unwrap();
        assert!(t.rows.is_empty(), "{at} {:?}", t.rows);
        let stop = OnlyOnce { at, asked: AtomicUsize::new(0) };
        let p = partition_1d(&by_count("0", "1", 3), |x| node(x, x), no_eta, &stop);
        assert_eq!(p, Err(Error::Cancelled), "{at}");
    }
}

/// Отмена во время поиска корней последнего узла: ответа с пропущенным η нет
/// (R-5.3-8).
#[test]
fn m_k_061_cancel_inside_the_last_eta() {
    let node = |x: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, 1.0 + x])));
    let stop = AtomicBool::new(false);
    let eta = |d: &Bounded| {
        if d.poly().coeffs()[1] == Dd::from(2.0) {
            stop.store(true, Ordering::Relaxed);
            return None;
        }
        first_order_eta(d)
    };
    let g = by_count("0", "1", 3);
    assert_eq!(partition_1d(&g, node, eta, &stop), Err(Error::Cancelled));
    stop.store(false, Ordering::Relaxed);
    assert_eq!(partition_2d(&g, &g, |a, _| node(a), eta, &stop), Err(Error::Cancelled));
}

/// Порядок ответа и биты от числа потоков не зависят.
#[cfg(feature = "parallel")]
#[test]
fn m_d_002_threads_do_not_change_the_result() {
    let (a, b) = (by_count("0.21", "3", 20), by_count("0.55", "2.05", 20));
    let run = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            let table = routh_table(&a, &b, servo, away, &()).unwrap();
            (table, partition_2d(&a, &b, servo, no_eta, &()).unwrap())
        })
    };
    let one = run(1);
    for threads in [2, 3, 8] {
        assert_eq!(run(threads), one, "{threads}");
    }
    let failing = |a: f64, _: f64| {
        if a > 1.0 { Err(Error::RangeLow) } else { Err::<NodePoly, _>(Error::RangeHigh) }
    };
    assert_eq!(routh_table(&a, &b, failing, away, &()), Err(Error::RangeHigh));
}

/// Обычная астатическая система: при A = 0 узел стоит на границе, а в следующем шаге она
/// теряет устойчивость. Раньше показывалась только A = 0. BUG-013.
#[test]
fn m_k_061_boundary_next_to_a_boundary_node() {
    // (p + 1)(p + 2)p + A: граница Гурвица A = 6
    let node = |a: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, 3.0, 2.0, a])));
    for (to, count) in [("20", 3), ("20", 20), ("100", 2)] {
        let p = partition_1d(&by_count("0", to, count), node, no_eta, &()).unwrap();
        let [zero, limit] = p.boundaries[..] else { panic!("{to} {:?}", p.boundaries) };
        assert!(zero == 0.0 && (limit - 6.0).abs() < 1e-12, "{limit}");
        assert!(p.unresolved.is_empty());
    }
}

/// Две границы в одном шаге: между узлами с одной стороной система теряет устойчивость и
/// возвращает. BUG-013.
#[test]
fn m_k_061_two_boundaries_in_one_step() {
    // p + (A − 1,3)(A − 1,6): устойчива вне отрезка
    let node = |a: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, (a - 1.3) * (a - 1.6)])));
    let p = partition_1d(&by_count("0", "4", 5), node, no_eta, &()).unwrap();
    assert_eq!(p.count(NodeKind::Stable), 5);
    let [a, b] = p.boundaries[..] else { panic!("{:?}", p.boundaries) };
    assert!((a - 1.3).abs() < 1e-12 && (b - 1.6).abs() < 1e-12, "{a} {b}");
}

/// Старший и свободный коэффициенты обращаются в ноль при одном A: развести события
/// нельзя, и шаг назван, а не пропущен. BUG-013.
#[test]
fn m_k_061_undecided_step_is_named() {
    let node = |a: f64| {
        let c = [a - 1.5, 1.0, a - 1.5];
        Ok::<_, Error>(NodePoly::Poly(bounded(&c.map(|x| x * (a - 1.5).signum()))))
    };
    let p = partition_1d(&by_count("0", "4", 5), node, no_eta, &()).unwrap();
    assert_eq!(p.unresolved, [(1, 2)]);
}

/// По двум величинам граница, которой по углам не видно, — «не определено», а не
/// «границы нет». BUG-013.
#[test]
fn m_k_062_unseen_boundary_is_unresolved() {
    let g = by_count("0", "4", 5);
    let cells = |f: fn(f64, f64) -> f64| {
        let node = move |a: f64, b: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, f(a, b)])));
        let p = partition_2d(&g, &g, node, no_eta, &()).unwrap();
        (p.segments.len(), p.unresolved)
    };
    // петля через два ребра: круг радиуса 0,3 вокруг (2; 1,5)
    let ring = |a: f64, b: f64| (a - 2.0) * (a - 2.0) + (b - 1.5) * (b - 1.5) - 0.09;
    assert_eq!(cells(ring), (0, vec![(1, 1), (2, 1)]));
    // петля внутри клетки: видна только в её центре
    let inner = |a: f64, b: f64| (a - 2.5) * (a - 2.5) + (b - 1.5) * (b - 1.5) - 0.04;
    assert_eq!(cells(inner), (0, vec![(2, 1)]));
    // обычная граница строится, и лишних «не определено» нет
    assert_eq!(cells(|a, b| a + b - 2.5).1, vec![]);
    // (p + 1)(p + 2)p + A: столбец A = 0 на границе, а она же — в первой клетке
    let servo = |a: f64, b: f64| {
        Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, 3.0, 2.0, 12.0 * a * (1.0 + 0.0 * b)])))
    };
    let p = partition_2d(&g, &g, servo, no_eta, &()).unwrap();
    assert_eq!(p.unresolved, (0..4).map(|j| (0, j)).collect::<Vec<_>>());
}

/// η по корням — так её считают окна.
fn eta_by_roots(d: &Bounded) -> Option<f64> {
    let roots = crate::roots::find(d, &()).ok()?;
    let right = roots.groups().iter().map(|g| g.center.re).fold(f64::NEG_INFINITY, f64::max);
    Some(-right)
}

/// K/p² со скоростной связью A/(Tp + 1): при A = 0 пара стоит на оси. Сторону такого узла
/// решают корни: по Раусу она случайна, и граница выходила рядом с нулём. R-bug010-9.
#[test]
fn m_k_061_a_pair_on_the_axis_puts_the_node_on_the_boundary() {
    for (k, r, t) in [
        (4.0, 2.48, 0.99),
        (8.15, 0.28, 1.02),
        (6.5, 1.8, 0.055),
        (1.5, 1.99, 0.12),
        (0.668, 2.15, 0.096),
        (7.7, 0.269, 0.977),
    ] {
        let node = move |a: f64| {
            let d = bounded(&[t, 1.0 + r * a, r * k * t, r * k]);
            Ok::<_, Error>(NodePoly::Poly(d))
        };
        // край, внутренний узел и последний узел сетки
        for (from, to, nodes, own) in [("0", "2", 11, 0), ("-2", "2", 21, 10), ("-2", "0", 11, 10)]
        {
            let p = partition_1d(&by_count(from, to, nodes), node, eta_by_roots, &()).unwrap();
            let place = format!("{k} {r} {t} {from}");
            assert_eq!(p.boundaries, [0.0], "{place}");
            let edge = EtaNode { kind: NodeKind::Boundary, eta: Some(0.0) };
            assert_eq!((p.nodes[own], p.count(NodeKind::Boundary)), (edge, 1), "{place}");
            assert!(p.unresolved.is_empty(), "{place}");
        }
        // и по двум величинам: клетки у столбца A = 0 построены
        let g = by_count("1", "2", 5);
        let plane = |a: f64, b: f64| node(a * b);
        let p = partition_2d(&by_count("0", "2", 5), &g, plane, eta_by_roots, &()).unwrap();
        assert_eq!((p.unresolved.len(), p.count(NodeKind::Boundary)), (0, 5), "{k} {r} {t}");
    }
}

/// Системы при A = 2 нет, а многочлен есть (1 + R·G = 0): граница там найдена и названа
/// уходом корня, стоит ли в этой точке узел или нет. R-bug010-8.
#[test]
fn m_k_061_the_boundary_at_a_degenerate_loop_is_found() {
    let beyond = |a: f64| {
        // (1 − A/2)(1,17p + 1) + 0,92A
        let c = [1.17 * (1.0 - 0.5 * a), 1.0 - 0.5 * a + 0.92 * a];
        let sign = if c[0] < 0.0 { -1.0 } else { 1.0 };
        Ok::<_, Error>(NodePoly::Poly(bounded(&c.map(|x| x * sign))))
    };
    let node = |a: f64| {
        if (a - 2.0).abs() < 1e-12 {
            Ok(NodePoly::Degenerate(Degeneracy::Declared))
        } else {
            beyond(a)
        }
    };
    for (from, to, nodes) in [("0", "5", 6), ("0.1", "5.1", 6), ("0.1", "5.1", 501)] {
        let grid = by_count(from, to, nodes);
        let p =
            partition_1d_in_portions(&grid, node, beyond, eta_by_roots, &(), |_, _| {}).unwrap();
        let [b] = p.boundaries[..] else { panic!("{from} {nodes} {:?}", p.boundaries) };
        assert!((b - 2.0).abs() < 1e-12, "{b}");
        let [e] = p.escapes[..] else { panic!("{:?}", p.escapes) };
        assert!((e.value - b).abs() < 1e-12, "{e:?}");
        assert_eq!((e.before.right, e.after.right), (0, 1));
        assert!(p.unresolved.is_empty(), "{from} {nodes} {:?}", p.unresolved);
    }
}

/// Деление пополам попало в значение, где корень лишь коснулся оси: граница не там, а
/// дальше. Так бывает на любой сетке, у которой нуль — посередине шага.
#[test]
fn m_k_061_a_touch_in_the_middle_is_not_the_boundary() {
    // корень A²·(0,3 − A): у нуля касается оси справа, при A = 0,3 уходит влево
    let node = |a: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, a * a * (a - 0.3)])));
    for (from, to) in [("-1", "1"), ("-5", "5")] {
        let p = partition_1d(&by_count(from, to, 2), node, eta_by_roots, &()).unwrap();
        let [b] = p.boundaries[..] else { panic!("{:?}", p.boundaries) };
        assert!((b - 0.3).abs() < 1e-12, "{b}");
        let g = by_count("0", "1", 2);
        let p = partition_2d(&by_count(from, to, 2), &g, |a, _| node(a), eta_by_roots, &());
        let p = p.unwrap();
        assert_eq!((p.segments.len(), p.unresolved.len()), (1, 0));
        assert!(p.segments[0].iter().all(|x| (x.0 - 0.3).abs() < 1e-12), "{:?}", p.segments);
    }
}

/// Медленная пара в узле почти на оси, а граница — рядом: её место к узлу не притягивает.
#[test]
fn m_k_061_a_slow_pair_keeps_its_own_place() {
    let at = 2.0 + 3e-11;
    let node = |a: f64| {
        let s = 0.01 * (a - at);
        Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, -2.0 * s, s * s + 9.0])))
    };
    let p = partition_1d(&by_count("0", "4", 5), node, eta_by_roots, &()).unwrap();
    let [b] = p.boundaries[..] else { panic!("{:?}", p.boundaries) };
    assert!((b - at).abs() < 2e-14, "{b}");
    // а нулевой корень в узле — точный, и граница стоит в узле
    let zero = |a: f64| Ok::<_, Error>(NodePoly::Poly(bounded(&[1.0, 1.0, 5.0 - a])));
    let p = partition_1d(&by_count("-5", "5", 50), zero, eta_by_roots, &()).unwrap();
    assert_eq!(p.boundaries, [5.0]);
}
