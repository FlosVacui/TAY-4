//! Контрольные числа `c_roots.md`; имя теста начинается с номера блока.

mod compat;
mod inner;
mod locus;
mod snapshot;

use super::aberth::{Limits, Nodes, Work};
use super::cluster::{Circle, circles, mirror};
use super::compat::coincident as compat_coincident;
use super::eval::{horner, inverse_dd, sqrt, value};
use super::*;
use crate::complex::{ComplexDd, Cx};
use crate::dd::Dd;
use crate::math::ldexp;
use crate::poly::{Poly, RBig};

/// Точная дробь из десятичной записи `m·10^e`.
pub(super) fn dec(m: i64, e: i32) -> RBig {
    let ten = RBig::from(10);
    RBig::from(m) * if e < 0 { RBig::ONE / ten.pow(-e as isize) } else { ten.pow(e as isize) }
}

pub(super) fn ints(c: &[i64]) -> Poly<RBig> {
    Poly::new(c.iter().map(|&x| RBig::from(x)).collect()).unwrap()
}

/// Множитель p + a.
pub(super) fn plus(a: RBig) -> Poly<RBig> {
    Poly::new(vec![RBig::ONE, a]).unwrap()
}

pub(super) fn power(p: &Poly<RBig>, k: usize) -> Poly<RBig> {
    Poly::product(&vec![p.clone(); k]).unwrap()
}

/// Точный многочлен, один раз округлённый до double-double; M = |a|.
pub(super) fn once(p: &Poly<RBig>) -> Bounded {
    p.to_dd().unwrap().into()
}

pub(super) fn from_f64(c: &[f64]) -> Bounded {
    (&Poly::new(c.to_vec()).unwrap()).into()
}

pub(super) fn with_majorant(c: &[f64], m: &[f64]) -> Bounded {
    Bounded::new(Poly::new(c.to_vec()).unwrap().to_dd(), Poly::new(m.to_vec()).unwrap()).unwrap()
}

/// ∏(p + sign·k), k = 1…n.
pub(super) fn wilkinson(n: i64, sign: i64) -> Bounded {
    let f: Vec<_> = (1..=n).map(|k| plus(RBig::from(sign * k))).collect();
    once(&Poly::product(&f).unwrap())
}

#[track_caller]
pub(super) fn near(x: f64, want: f64, rel: f64) {
    assert!((x - want).abs() <= rel * want.abs(), "{x:e} вместо {want:e}");
}

#[track_caller]
pub(super) fn near_z(z: Complex, re: f64, im: f64, tol: f64) {
    assert!((z - Cx::new(re, im)).abs() <= tol, "{z:?} вместо {re} {im:+}j");
}

fn values(r: &Roots) -> Vec<(f64, f64)> {
    r.as_slice().iter().map(|r| (r.z.re, r.z.im)).collect()
}

fn marks(r: &Roots) -> usize {
    r.as_slice().iter().filter(|r| r.doubtful).count()
}

fn sizes(r: &Roots) -> Vec<usize> {
    r.as_slice().iter().map(|r| r.multiplicity).collect()
}

fn worst(r: &Roots, f: impl Fn(&Root) -> f64) -> f64 {
    r.as_slice().iter().map(|x| f(x) / x.z.abs()).fold(0.0, f64::max)
}

fn work(p: &Bounded, gamma: f64) -> Work {
    Work::new(p.poly().coeffs(), p.majorant(), gamma).unwrap()
}

fn cube_minus_one() -> Bounded {
    from_f64(&[1.0, 0.0, 0.0, -1.0])
}

#[test]
fn m_c_001_states_and_degree() {
    let zero = find(&from_f64(&[0.0, 0.0]), &()).unwrap();
    assert_eq!((zero.status(), zero.as_slice().len()), (Status::ZeroPolynomial, 0));
    let constant = find(&from_f64(&[0.0, 0.0, 4.0]), &()).unwrap();
    assert_eq!((constant.status(), constant.as_slice().len()), (Status::Ready, 0));
    // действительная степень, а не длина массива
    let r = find(&from_f64(&[0.0, 2.0, 6.0]), &()).unwrap();
    assert_eq!(values(&r), [(-3.0, 0.0)]);
    // предел степени
    let long = |n: usize| from_f64(&vec![1.0; n + 1]);
    assert_eq!(find(&long(MAX_ROOT_DEGREE + 1), &()), Err(Error::RootDegree));
    let mut edge = vec![0.0; MAX_ROOT_DEGREE + 1];
    edge[0] = 1.0;
    assert_eq!(find(&from_f64(&edge), &()).unwrap().as_slice().len(), MAX_ROOT_DEGREE);
    // отношение коэффициентов больше 2⁹⁶⁹
    assert_eq!(find(&from_f64(&[1e300, 1.0, 1.0, 1e-10]), &()), Err(Error::RangeLow));
}

/// UC-03, схема А: D = [0,316017; 1,5571; 2,27; 1 + K].
fn uc03(k: f64) -> Bounded {
    from_f64(&[0.316017, 1.5571, 2.27, 1.0 + k])
}

#[test]
fn m_c_001_scenarios() {
    let r = find(&uc03(1.0), &()).unwrap();
    near_z(r.as_slice()[0].z, -0.79080398626, 1.12528512411, 1e-11);
    near_z(r.as_slice()[2].z, -3.34565859858, 0.0, 1e-11);
    assert_eq!(marks(&r), 0);
    let r = find(&uc03(10.184895116402), &()).unwrap();
    near_z(r.as_slice()[0].z, 0.0, 2.68014138957, 1e-11);
    near_z(r.as_slice()[2].z, -4.92726657110, 0.0, 1e-11);
    // W типа 12 из golden.txt: пара −1,5 ± 0,866j и ещё две
    let r = find(&once(&ints(&[1, 3, 3])), &()).unwrap();
    near_z(r.as_slice()[0].z, -1.5, 0.86602540378443, 1e-14);
}

#[test]
fn m_c_002_zero_roots() {
    let r = find(&once(&ints(&[1, 1, 0, 0, 0])), &()).unwrap();
    assert_eq!(values(&r), [(0.0, 0.0), (0.0, 0.0), (0.0, 0.0), (-1.0, 0.0)]);
    assert_eq!((sizes(&r), marks(&r)), (vec![3, 3, 3, 1], 0));
    assert!(r.as_slice()[..3].iter().all(|r| r.radius == 0.0 && r.sensitivity == 0.0));
    let r = find(&with_majorant(&[1.0, 1.0, 0.0], &[1.0, 1.0, 1.0]), &()).unwrap();
    assert_eq!(values(&r), [(0.0, 0.0), (-1.0, 0.0)]);
    let zero = r.as_slice()[0];
    near(zero.radius, 1.776e-15, 1e-3);
    near(zero.sensitivity, 1.110e-16, 1e-3);
    assert!(zero.doubtful && !r.as_slice()[1].doubtful);
    // двойной ноль с мажорантой 4: корень степени 2 от 4ρ
    let r = find(&with_majorant(&[1.0, 2.0, 0.0, 0.0], &[1.0, 2.0, 4.0, 1.0]), &()).unwrap();
    near(r.as_slice()[0].sensitivity, (2.0 * crate::U).sqrt(), 1e-12);
    assert_eq!(sizes(&r), [2, 2, 1]);
    // наибольшая мажоранта — у свободного члена, а не у последнего снятого
    let r = find(&with_majorant(&[1.0, 2.0, 0.0, 0.0], &[1.0, 2.0, 1.0, 4.0]), &()).unwrap();
    near(r.as_slice()[0].sensitivity, (2.0 * crate::U).sqrt(), 1e-12);
    // p³: только нулевые
    let r = find(&once(&ints(&[5, 0, 0, 0])), &()).unwrap();
    assert_eq!((values(&r), marks(&r)), (vec![(0.0, 0.0); 3], 0));
    // очень большой множитель у нуля: оценка ограничена, а не бесконечна
    let r = find(&with_majorant(&[1e-200, 0.0], &[1e-200, 1e200]), &()).unwrap();
    assert_eq!((r.as_slice()[0].radius, r.status()), (1e300, Status::NotConverged));
}

#[test]
fn m_c_003_degree_one() {
    let r = find(&from_f64(&[2.0, 6.0]), &()).unwrap().as_slice()[0];
    assert_eq!((r.z.re, r.z.im, r.multiplicity, r.doubtful), (-3.0, 0.0, 1, false));
    near(r.radius, 3.33e-16, 1e-3);
    near(r.sensitivity, 6.66e-16, 1e-3);
    assert_eq!(find(&from_f64(&[1.0, 3.0]), &()).unwrap().as_slice()[0].z.re, -3.0);
    // края диапазона
    assert_eq!(find(&from_f64(&[1.0, 1e-300]), &()).unwrap().as_slice()[0].z.re, -1e-300);
    assert_eq!(find(&from_f64(&[1e-200, 1e200]), &()), Err(Error::RangeHigh));
    assert_eq!(find(&from_f64(&[1e200, 1e-200]), &()), Err(Error::RangeLow));
}

#[test]
fn m_c_003_004_assembly_error_is_in_the_radius() {
    // a₁ — остаток от сокращения чисел порядка 1: ошибка сборки 16·u_d больше
    // округления корня. Без этой добавки круг не покрыл бы точный корень.
    let shift = 16.0 * crate::U_DD;
    let r = find(&with_majorant(&[1.0, 1e-14], &[1.0, 1.0]), &()).unwrap().as_slice()[0];
    assert!(r.radius > crate::U * 1e-14 + 0.9 * shift, "{:e}", r.radius);
    let p = [1.0, 3.0, 1e-14];
    let r = find(&with_majorant(&p, &[1.0, 3.0, 1.0]), &()).unwrap().as_slice()[0];
    assert!(r.radius > crate::U * 3.3e-15 + 0.9 * 24.0 * crate::U_DD / 3.0, "{:e}", r.radius);
}

#[test]
fn m_c_004_degree_two() {
    let r = find(&from_f64(&[1.0, 1e8, 1.0]), &()).unwrap();
    assert_eq!(values(&r), [(-1e-8, 0.0), (-99999999.99999999, 0.0)]);
    let r = find(&from_f64(&[1.0, 2.0, 5.0]), &()).unwrap();
    assert_eq!((values(&r), marks(&r)), (vec![(-1.0, 2.0), (-1.0, -2.0)], 0));
    // s = ρ·B_M/(2|a₀|·im), B_M = 5 + 2√5 + 5
    near(r.as_slice()[0].sensitivity, crate::U * (10.0 + 2.0 * 5.0_f64.sqrt()) / 4.0, 1e-12);
    let r = find(&from_f64(&[1.0, 2.0, 1.0]), &()).unwrap();
    assert_eq!((values(&r), sizes(&r)), (vec![(-1.0, 0.0); 2], vec![2, 2]));
    near(r.as_slice()[0].radius, 1.37e-15, 5e-3);
    near(r.as_slice()[0].sensitivity, 2.11e-8, 5e-3);
    assert_eq!(marks(&r), 2);
    assert_eq!(
        values(&find(&from_f64(&[1.0, 6.0, 5.0]), &()).unwrap()),
        [(-1.0, 0.0), (-5.0, 0.0)]
    );
    // a₁ > 0, a₁ < 0, a₁ = 0; отрицательный старший коэффициент
    let v = |c: &[f64]| values(&find(&from_f64(c), &()).unwrap());
    assert_eq!(v(&[2.0, -6.0, 4.0]), [(2.0, 0.0), (1.0, 0.0)]);
    assert_eq!(v(&[-1.0, 0.0, 9.0]), [(3.0, 0.0), (-3.0, 0.0)]);
    assert_eq!(v(&[-1.0, 0.0, -9.0]), [(0.0, 3.0), (0.0, -3.0)]);
    // масштаб: квадрат коэффициента вне диапазона f64
    assert_eq!(v(&[1e300, 0.0, -1e-300]), [(1e-300, 0.0), (-1e-300, 0.0)]);
    let (tiny, huge) = (ldexp(1.0, -700), ldexp(1.0, 500));
    assert_eq!(
        v(&[tiny, -3.0 * tiny * huge, 2.0 * tiny * huge * huge]),
        [(2.0 * huge, 0.0), (huge, 0.0)]
    );
    // r и s умножаются на тот же масштаб
    let (a, b) = (from_f64(&[1.0, 2.0, 5.0]), from_f64(&[1.0, 2048.0, 5.0 * 1048576.0]));
    let (a, b) = (find(&a, &()).unwrap().as_slice()[0], find(&b, &()).unwrap().as_slice()[0]);
    assert_eq!(b.z, a.z * 1024.0);
    assert_eq!((b.radius, b.sensitivity), (a.radius * 1024.0, a.sensitivity * 1024.0));
    // отношение корней 10³¹⁰: меньший нельзя представить вместе с масштабом
    assert_eq!(find(&from_f64(&[1.0, 1e300, 1.0]), &()), Err(Error::RangeLow));
}

#[test]
fn m_c_010_scaling() {
    let p = from_f64(&[ldexp(1.0, -10), 3.0 * ldexp(1.0, -10)]);
    let w = work(&p, 0.0);
    assert_eq!(w.a, [Dd::from(0.25), Dd::from(0.75)]);
    assert_eq!(w.m, [0.25, 0.75]);
    // мажоранта обрезается только на 2⁹⁰⁰
    let cap = |m: f64| Work::new(&[Dd::from(0.5); 2], &[0.5, m], 0.0).unwrap().m[1];
    assert_eq!((cap(1e200), cap(1e300)), (1e200, ldexp(1.0, 900)));
    // граница 2⁻⁹⁶⁹ после нормировки
    let edge = |e: i32| Work::new(&[Dd::from(0.5), Dd::from(ldexp(1.0, e))], &[0.5; 2], 0.0);
    assert!(edge(-969).is_ok() && edge(-970).is_err());
}

#[test]
fn m_c_011_newton_both_ways() {
    let c = [1.0, 0.0, 0.0, -1.0];
    let two = Complex::new(2.0, 0.0);
    let v = horner(&c, two, 2.0);
    assert_eq!((v.p.re, v.b), (0.875, 1.125));
    assert_eq!(v.newton(two, 3.0), Complex::new(7.0 / 12.0, 0.0));
    let half = Complex::new(0.5, 0.0);
    let v = horner(&c, half, 0.5);
    // P = −7/8, D = 3/4
    assert_eq!(v.newton(half, 3.0), Complex::new(-7.0 / 6.0, 0.0));
    assert_eq!(value(&c, half, 0.5), (Complex::new(-0.875, 0.0), 1.125));
    assert_eq!(value(&c, two, 2.0), (Complex::new(0.875, 0.0), 1.125));
}

#[test]
fn square_root_in_double_double() {
    for x in [2.0, 3.0e-7, 1e200] {
        let r = sqrt(Dd::from(x));
        assert!((r * r - Dd::from(x)).abs().to_f64() <= 4.0 * crate::U_DD * x);
    }
    assert_eq!(sqrt(Dd::ZERO), Dd::ZERO);
}

#[test]
fn inverse_in_double_double() {
    for z in [(3.0, -4.0), (1e-9, 2e-3), (1e140, 1e140), (0.0, 1e-170), (-5e160, 1.0)] {
        let d = ComplexDd::new(Dd::from_sum(z.0, z.0 * 1e-17), Dd::from_sum(z.1, z.1 * 3e-17));
        assert!((d * inverse_dd(d) - ComplexDd::ONE).abs() < 1e-30, "{z:?}");
    }
}

#[test]
fn m_c_012_start() {
    let z = work(&cube_minus_one(), 0.0).initial();
    near_z(z[0], -0.112152526935, -0.993691003633, 1e-12);
    near_z(z[1], 0.916637916126, 0.399718564392, 1e-12);
    near_z(z[2], -0.804485389191, 0.593972439241, 1e-12);
    let f = [dec(1, -8), dec(1, 0), dec(1, 8)].map(plus);
    let z = work(&once(&Poly::product(&f).unwrap()), 0.0).initial();
    for (z, want) in z.iter().zip([9.9999999e-9, 1.0, 1.00000001e8]) {
        near(z.abs(), want, 1e-8);
    }
}

#[test]
fn m_c_013_one_pass() {
    let w = work(&cube_minus_one(), 0.0);
    let mut z = w.initial();
    assert_eq!(w.stage1(&mut z, 1, &()).unwrap(), 1);
    near_z(z[0], -0.545184712812, -0.838315948146, 1e-11);
    near_z(z[1], 0.999677950310, -0.025377069630, 1e-11);
    near_z(z[2], -0.504473653037, 0.863427086320, 1e-11);
}

#[test]
fn m_c_013_guards() {
    // узлы совпадают или производная — ноль: сдвиг δ(|z| + 1)(1 + 0,7j)
    let w = work(&cube_minus_one(), 0.0);
    let twin = Complex::new(2.0, 0.0);
    let mut z = [twin, twin, Complex::new(-3.0, 0.0)];
    w.stage1(&mut z, 1, &()).unwrap();
    near_z(z[0], 2.003, 0.0021, 1e-15);
    let mut z = [Complex::ZERO, twin, Complex::new(-3.0, 0.0)];
    w.stage1(&mut z, 1, &()).unwrap();
    near_z(z[0], 1e-3, 7e-4, 1e-18);
    // и дальше счёт сходится
    w.stage1(&mut z, 60, &()).unwrap();
    assert!(z.iter().all(|z| (z.abs() - 1.0).abs() < 1e-14), "{z:?}");
}

#[test]
fn m_c_014_passes() {
    let nodes = work(&cube_minus_one(), 32.0).solve(Limits::SPEC, &()).unwrap();
    assert_eq!((nodes.passes, nodes.isolated), ([4, 0], true));
}

/// D системы степени 48 (раздел 7): X⁶ + 5Y⁶.
fn degree48(tail: bool) -> Bounded {
    let lag = |m: i64, e: i32| Poly::new(vec![dec(m, e), RBig::ONE]).unwrap();
    let x =
        Poly::product(&[power(&lag(5, -2), 12), power(&lag(5, -1), 18), power(&lag(2, -1), 18)])
            .unwrap();
    let y = power(&lag(3, -1), 12).mul(&ints(&[5])).unwrap();
    if tail {
        once(&x.add(&y).unwrap())
    } else {
        // сложение с начала массива вместо конца
        let mut c = y.coeffs().to_vec();
        c.resize(49, RBig::ZERO);
        once(&x.add(&Poly::new(c).unwrap()).unwrap())
    }
}

#[test]
fn m_c_015_016_048_control_input() {
    let p = degree48(true);
    near(p.poly().coeffs()[0].to_f64(), 2.44140625e-34, 1e-15);
    assert_eq!(p.poly().coeffs()[48].to_f64(), 6.0);
    let r = find(&p, &()).unwrap();
    assert_eq!((r.status(), sizes(&r), marks(&r)), (Status::Ready, vec![1; 48], 42));
    let z = |i: usize| r.as_slice()[i].z;
    near_z(z(0), 0.149390080432207, 0.350902230534016, 1e-10);
    near_z(z(46), -20.7251864038817, 0.178071351720547, 1e-7);
    assert_eq!(r.count(Side::Right), 2);
    near(worst(&r, |r| r.radius), 6.07e-4, 0.2);
}

/// D системы порядка 60 из М-B-040 (Паде 10) в точных дробях от f64-параметров
/// и мажоранта: та же сумма произведений по модулям.
fn system60() -> (Poly<RBig>, Poly<RBig>) {
    let q = |x: f64| RBig::try_from(x).unwrap();
    let lag = |t: f64, k: usize| power(&Poly::new(vec![q(t), RBig::ONE]).unwrap(), k);
    let pade = |tau: f64, sign: i64| {
        let a = crate::pade::PadeOrder::P10.coeffs();
        let x = q(tau) * RBig::from(sign);
        let c = a.iter().enumerate().map(|(k, &a)| q(a) * x.pow(k as isize));
        Poly::new(c.rev().collect()).unwrap()
    };
    let number = |x: f64| Poly::new(vec![q(x)]).unwrap();
    let mul = |f: &[&Poly<RBig>]| {
        Poly::product(&f.iter().map(|&p| p.clone()).collect::<Vec<_>>()).unwrap()
    };
    let sum = |sign: i64| {
        let (nw, dw) = (pade(0.8, sign), mul(&[&lag(0.5, 9), &pade(0.8, 1)]));
        let (nh, dh) = (pade(0.3, sign), mul(&[&lag(0.2, 9), &pade(0.3, 1)]));
        let ng = mul(&[&number(0.3), &pade(0.1, sign)]);
        let dg = mul(&[&lag(0.1, 3), &pade(0.1, 1)]);
        let (nr, dr) = (mul(&[&number(5.0), &lag(0.3, 9)]), lag(0.05, 9));
        let first = mul(&[&dr, &dw, &dh, &dg]).add(&mul(&[&nr, &ng, &dw, &dh])).unwrap();
        first.add(&mul(&[&nr, &nw, &nh, &dg])).unwrap()
    };
    // у числителей дробей знаки чередуются: по модулям это Q(+τ)
    (sum(-1), sum(1))
}

#[test]
fn m_c_016_019_order_60() {
    let (d, m) = system60();
    let assembled = Bounded::new(d.to_dd().unwrap(), m.to_dd().unwrap().to_f64()).unwrap();
    let nodes = work(&assembled, 488.0).solve(Limits::SPEC, &()).unwrap();
    assert_eq!(nodes.passes, [14, 7]);
    let r = find(&assembled, &()).unwrap();
    assert_eq!((r.status(), sizes(&r), marks(&r)), (Status::Ready, vec![1; 60], 35));
    near(worst(&r, |r| r.radius), 4.35e-11, 0.02);
    near(worst(&r, |r| r.sensitivity), 2.49, 5e-3);
    let r = find(&once(&d), &()).unwrap();
    assert_eq!((r.status(), marks(&r)), (Status::Ready, 29));
    near(worst(&r, |r| r.sensitivity), 1.74, 5e-3);
}

#[test]
fn m_c_018_group_of_sixty() {
    let r = find(&once(&power(&plus(RBig::ONE), 60)), &()).unwrap();
    assert_eq!((r.as_slice().len(), marks(&r)), (60, 60));
    let group = r.as_slice()[0];
    assert_eq!((r.status(), group.multiplicity), (Status::Ready, 60));
    near_z(group.z, -1.0, 0.0, 1.2e-16);
}

#[test]
fn m_c_018_false_cluster_is_rejected() {
    let r = find(&degree48(false), &()).unwrap();
    assert_eq!((r.status(), r.as_slice().len(), marks(&r)), (Status::NotConverged, 48, 48));
    assert_eq!(sizes(&r), vec![1; 48]);
    assert!(r.as_slice().iter().all(|r| r.z.is_finite() && r.radius <= 1e300));
    // каждый круг накрывает всю компоненту: свой радиус и чужой — с расстоянием
    for a in r.as_slice() {
        assert!(r.as_slice().iter().all(|b| (a.z - b.z).abs() + b.radius / 3.0 <= a.radius));
    }
}

#[test]
fn m_c_015_large_correction_goes_to_stage_three() {
    // (p+1)(p−1)(p−10), узлы −1; 0,6; 10: t ≈ 3,146
    let p = Poly::product(&[1, -1, -10].map(|k| plus(RBig::from(k)))).unwrap();
    let w = work(&once(&p), 32.0);
    let z = [-1.0, 0.6, 10.0].map(|x| Complex::new(x, 0.0));
    assert!(w.stage2(&z).is_none());
    // близкие к корням узлы приняты
    let z = [-1.0 + 1e-13, 1.0 - 1e-13, 10.0].map(|x| Complex::new(x, 0.0));
    let nodes = w.stage2(&z).unwrap();
    assert_eq!(nodes.z[0].to_f64().re, -1.0);
}

#[test]
fn m_c_016_wilkinson() {
    let r = find(&wilkinson(20, -1), &()).unwrap();
    let want: Vec<_> = (1..=20).rev().map(|k| (f64::from(k), 0.0)).collect();
    assert_eq!((values(&r), sizes(&r), marks(&r)), (want, vec![1; 20], 17));
    near(worst(&r, |r| r.sensitivity), 6.0e-3, 0.02);
    // метки нет у корней 3, 2, 1 — в конце списка
    assert!(r.as_slice()[17..].iter().all(|r| !r.doubtful));
    let r = find(&wilkinson(10, -1), &()).unwrap();
    let want: Vec<_> = (1..=10).rev().map(|k| (f64::from(k), 0.0)).collect();
    assert_eq!((values(&r), marks(&r)), (want, 0));
    near(worst(&r, |r| r.sensitivity), 2.6e-10, 0.02);
}

#[test]
fn m_c_016_refines_until_the_iteration_limit() {
    // Предел 1: лучшие приближения, метки у всех
    let r = find_limited(&wilkinson(20, -1), Limits { single: 60, total: 1 }, &()).unwrap();
    assert_eq!((r.status(), r.as_slice().len(), marks(&r)), (Status::NotConverged, 20, 20));
    assert!(r.as_slice().iter().all(|r| r.z.is_finite() && r.radius.is_finite()));
}

#[test]
fn m_c_017_radius() {
    let w = work(&once(&ints(&[1, 6, 11, 6])), 32.0);
    let z = [-1.0 + 1e-6, -2.0, -3.0].map(|x| ComplexDd::from(Complex::new(x, 0.0)));
    let (r, limited, coincident) = w.radii(&z);
    near(r[0], 3e-6, 1e-5);
    assert!(!limited && !coincident);
    // совпавшие узлы: кругов нет
    let (r, limited, coincident) = w.radii(&[z[0], z[0], z[2]]);
    assert_eq!((r[0], r[1]), (1e300, 1e300));
    assert!(coincident && !limited);
}

#[test]
fn m_c_017_no_estimate() {
    // (p+1)(p+2)(p+3): узлы на расстоянии 10⁻³⁰⁰ дают радиус больше 10³⁰⁰
    let w = work(&once(&ints(&[1, 6, 11, 6])), 32.0);
    let z = [0.0, 1e-300, 5.0].map(|x| ComplexDd::from(Complex::new(x, 0.0)));
    let (r, limited, coincident) = w.radii(&z);
    assert_eq!((r[0], limited, coincident), (1e300, true, false));
    // граница Коши: |c| + 1 + 11, у многочлена с другим старшим — отношение
    assert_eq!(w.cauchy(0.5), 12.5);
    assert_eq!(work(&from_f64(&[4.0, 2.0, -6.0]), 0.0).cauchy(3.0), 5.5);
}

#[test]
fn m_c_017_coincident_nodes() {
    let w = work(&once(&ints(&[1, 6, 11, 6])), 32.0);
    let z = [-1.0, -1.0, -3.0].map(|x| ComplexDd::from(Complex::new(x, 0.0)));
    let c = compat_coincident(&w, &z);
    assert_eq!([c[0].r, c[1].r, c[2].r], [13.0, 13.0, 15.0]);
    assert!(c.iter().all(|c| c.multiplicity == 1 && c.rejected));
    // B_M(1) = 24, до корня −3 — расстояние 2, пара совпавших — корень степени 2
    near(c[0].s, (crate::U * 24.0 / 2.0).sqrt(), 1e-12);
    near(c[2].s, crate::U * (27.0 + 54.0 + 33.0 + 6.0) / 4.0, 1e-12);
}

#[test]
fn m_c_015_radius_formula() {
    // Большая мажоранта: в радиусе видны E_d и член изоляции
    let w = work(&with_majorant(&[1.0, 7.0, 14.0, 8.0], &[1e13; 4]), 32.0);
    for shift in [0.0, 1e-9, 4e-9] {
        let roots = [-1.0, -2.0, -4.0];
        let z = roots.map(|x| x + shift);
        let nodes = w.stage2(&z.map(|x| Complex::new(x, 0.0))).unwrap();
        // то же по М-C-015 на множителях, при |z| > 1 — через |z|ⁿ
        let gap = |i: usize, j: usize| (z[i] - z[j]).abs();
        let others = |i: usize| (0..3).filter(move |&j| j != i);
        let ed = |i: usize| {
            let x = z[i].abs();
            32.0 * crate::U_DD * 1e13 * (((x + 1.0) * x + 1.0) * x + 1.0)
        };
        let r0 = |i: usize| {
            let p: f64 = roots.iter().map(|r| (z[i] - r).abs()).product();
            3.0 * (p + ed(i)) / others(i).map(|j| gap(i, j)).product::<f64>()
        };
        for i in 0..3 {
            let h: f64 = others(i).map(|j| 1.0 / (gap(i, j) - r0(i) - r0(j))).sum();
            let t = r0(i) * h;
            let slope: f64 = others(i).map(|j| gap(i, j)).product();
            // ошибка производной: |N|·e, |N| ≈ сдвиг, e = 16(n + 1)u·B по |a'|
            let x = z[i].abs();
            let e = 64.0 * crate::U * ((3.0 * x + 14.0) * x + 14.0);
            let want =
                r0(i) * t / (1.0 - t) + (ed(i) + shift * e) / slope + crate::U * roots[i].abs();
            near(nodes.r[i], want, 2e-8);
            assert_eq!(nodes.z[i].to_f64().re, roots[i]);
        }
    }
    // сдвиг 10⁻⁷: член изоляции больше 4u|z| — набор не принят
    let z = [-1.0, -2.0, -4.0].map(|x| Complex::new(x + 1e-7, 0.0));
    assert!(w.stage2(&z).is_none());
}

#[test]
fn m_c_018_groups() {
    let check = |p: Poly<RBig>, want: &[(f64, f64, usize)]| {
        let r = find(&once(&p), &()).unwrap();
        assert_eq!(r.status(), Status::Ready, "{r:?}");
        for (r, &(re, im, mu)) in r.as_slice().iter().zip(want) {
            near_z(r.z, re, im, 1.2e-16);
            assert_eq!(r.multiplicity, mu);
            assert_eq!(r.doubtful, mu > 1);
            assert!(r.radius < 1e-4, "{:e}", r.radius);
        }
        assert_eq!(r.as_slice().len(), want.len());
    };
    let one = plus(RBig::ONE);
    check(power(&one, 4), &[(-1.0, 0.0, 4); 4]);
    check(power(&one, 3), &[(-1.0, 0.0, 3); 3]);
    check(
        power(&ints(&[1, 0, 1]), 2),
        &[(0.0, 1.0, 2), (0.0, 1.0, 2), (0.0, -1.0, 2), (0.0, -1.0, 2)],
    );
    let h = 0.866025403784438_6;
    let (a, b) = ((-0.5, h, 3), (-0.5, -h, 3));
    check(power(&ints(&[1, 1, 1]), 3), &[a, a, a, b, b, b]);
    let p = power(&one, 2).mul(&plus(RBig::from(2))).unwrap();
    check(p, &[(-1.0, 0.0, 2), (-1.0, 0.0, 2), (-2.0, 0.0, 1)]);
}

#[test]
fn m_c_018_close_roots_stay_apart() {
    let p = [RBig::ONE, RBig::ONE + dec(1, -9), RBig::from(3)].map(plus);
    let r = find(&once(&Poly::product(&p).unwrap()), &()).unwrap();
    assert_eq!(values(&r), [(-1.0, 0.0), (-1.000000001, 0.0), (-3.0, 0.0)]);
    assert_eq!((sizes(&r), marks(&r)), (vec![1; 3], 2));
    near(worst(&r, |r| r.sensitivity), 8.9e-7, 0.01);
    // 10⁻¹⁴ — уже группа с верным покрытием
    let p = [RBig::ONE, RBig::ONE + dec(1, -14), RBig::from(3)].map(plus);
    let r = find(&once(&Poly::product(&p).unwrap()), &()).unwrap();
    let group = r.as_slice()[0];
    assert_eq!((r.status(), group.multiplicity), (Status::Ready, 2));
    assert!((group.z.re + 1.0).abs() < 1.1e-14 && group.radius > 5e-15, "{group:?}");
}

#[test]
fn m_c_019_sensitivity() {
    let one = plus(RBig::ONE);
    for (k, want) in [(2, 2.11e-8), (3, 9.61e-6), (4, 2.05e-4)] {
        let r = find(&once(&power(&one, k)), &()).unwrap();
        near(worst(&r, |r| r.sensitivity), want, 5e-3);
        assert_eq!(marks(&r), k);
    }
    // большая мажоранта увеличивает s, но не меняет корень
    let plain = find(&from_f64(&[1.0, 6.0, 11.0, 6.0]), &()).unwrap();
    let noisy = find(&with_majorant(&[1.0, 6.0, 11.0, 6.0], &[1.0, 6.0, 11.0, 6e6]), &()).unwrap();
    assert_eq!(values(&plain), values(&noisy));
    assert_eq!((marks(&plain), marks(&noisy)), (0, 0));
    near(noisy.as_slice()[0].sensitivity, crate::U * 6e6 / 2.0, 1e-5);
}

fn circle(re: f64, im: f64, r: f64) -> Circle {
    Circle::simple(Complex::new(re, im), r, r)
}

/// Узлы с радиусами М-C-017 для заданных приближений.
fn given(p: &Poly<RBig>, z: &[(f64, f64)]) -> (Vec<Circle>, bool) {
    let w = work(&once(p), 8.0 * (z.len() as f64 + 1.0));
    let z: Vec<ComplexDd> = z.iter().map(|&(re, im)| Complex::new(re, im).into()).collect();
    let (r, ..) = w.radii(&z);
    let nodes = Nodes { z, r, isolated: false, failed: false, coincident: false, passes: [0; 2] };
    let (mut c, failed) = circles(&w, &nodes);
    assert!(!failed);
    let failed = mirror(&mut c);
    (c, failed)
}

#[test]
fn m_c_020_pair_next_to_the_axis() {
    // (p² + y²)(p + 1), y = 10⁻³
    let y = 1e-3;
    let p = Poly::new(vec![RBig::ONE, RBig::ZERO, dec(1, -6)]).unwrap();
    let p = p.mul(&plus(RBig::ONE)).unwrap();
    let (c, failed) = given(&p, &[(0.0, 0.7 * y), (0.0, -1.3 * y), (-1.0, 0.0)]);
    assert!(!failed);
    near_z(c[0].z, 0.0, y, 1e-18);
    assert_eq!(c[1].z, c[0].z.conj());
    near(c[0].r, 1.035e-3, 1e-3);
    assert_eq!(c[0].r, c[1].r);
}

#[test]
fn m_c_020_two_real_roots_next_to_the_axis() {
    // p(p − d)(p + 1): свободный член нулевой, поэтому узлы заданы прямо
    let case = |d: i64| {
        let p = Poly::product(&[RBig::ZERO, dec(-d, -4), RBig::ONE].map(plus)).unwrap();
        given(&p, &[(0.0, 1e-3), (d as f64 * 1e-4, -1e-3), (-1.0, 0.0)])
    };
    for d in [55, 57] {
        let (c, failed) = case(d);
        assert!(failed);
        assert_eq!(c[0].z, Complex::new(0.0, 1e-3));
    }
    let (c, _) = case(55);
    near(c[0].r, 2.8656e-3, 1e-3);
    let (c, failed) = case(58);
    assert!(!failed);
    assert_eq!((c[0].z.im, c[1].z.im), (0.0, 0.0));
}

#[test]
fn m_c_020_rules() {
    let run = |mut c: Vec<Circle>| {
        let failed = mirror(&mut c);
        (c, failed)
    };
    // у корня нет зеркального соседа
    assert!(run(vec![circle(0.0, 1.0, 0.1)]).1);
    // разная кратность — не пара
    let mut c = vec![circle(0.0, 1.0, 0.1), circle(0.0, -1.0, 0.1)];
    c[1].multiplicity = 2;
    assert!(run(c).1);
    // пара усредняется, r и s — наибольшие
    let (c, failed) = run(vec![circle(0.02, 1.0, 0.1), circle(0.0, -1.02, 0.2)]);
    assert!(!failed);
    near_z(c[0].z, 0.01, 1.01, 1e-15);
    assert_eq!((c[1].z, c[0].r, c[1].s), (c[0].z.conj(), 0.2, 0.2));
    let (c, _) = run(vec![circle(0.0, 1.0, 0.2), circle(0.0, -1.0, 0.1)]);
    assert_eq!([c[0].r, c[0].s, c[1].r, c[1].s], [0.2; 4]);
    let (c, _) = run(vec![circle(0.0, 1.0, 0.1), circle(0.0, -1.0, 0.2)]);
    assert_eq!([c[0].r, c[0].s, c[1].r, c[1].s], [0.2; 4]);
    // отклонённое приближение остаётся как есть, но круг его учитывается
    let mut c = vec![circle(0.0, 1.0, 0.1), circle(0.0, -1.0, 0.1), circle(5.0, 0.01, 0.1)];
    c[0].rejected = true;
    c[1].rejected = true;
    let (c, failed) = run(c);
    assert!(!failed);
    assert_eq!((c[0].z.im, c[2].z.im), (1.0, 0.0));
    let mut c = vec![circle(0.0, 1.0, 0.1), circle(0.0, -1.0, 0.1)];
    c[0].rejected = true;
    let (c, failed) = run(c);
    assert!(failed && c[1].z.im == -1.0);
    // один круг — зеркало сразу для двух: корень попал бы в две пары
    let (_, failed) =
        run(vec![circle(0.0, 1.0, 0.1), circle(0.5, 1.0, 0.1), circle(0.25, -1.0, 0.3)]);
    assert!(failed);
}

#[test]
fn m_c_020_conjugates_match_bitwise() {
    let r = find(&cube_minus_one(), &()).unwrap();
    let z: Vec<_> = r.as_slice().iter().map(|r| r.z).collect();
    assert_eq!(z[0], Complex::new(1.0, 0.0));
    near_z(z[1], -0.5, 0.866025403784, 1e-12);
    assert_eq!(z[2], z[1].conj());
}

#[test]
fn m_c_021_order() {
    let sort = |z: &[(f64, f64)]| {
        Roots::assemble(z.iter().map(|&(re, im)| circle(re, im, 0.0)).collect(), false)
    };
    let r = sort(&[(-1.0, -1.0), (2.0, 0.0), (-1.0, -0.0), (-1.0, 1.0)]);
    assert_eq!(values(&r), [(2.0, 0.0), (-1.0, 0.0), (-1.0, 1.0), (-1.0, -1.0)]);
    assert!(r.as_slice()[1].z.im.is_sign_positive());
    assert!(sort(&[(-0.0, 0.0)]).as_slice()[0].z.re.is_sign_positive());
    // группа развёрнута по кратности, порядок групп тот же
    let mut pair = [circle(-1.0, 1.0, 0.0), circle(-1.0, -1.0, 0.0), circle(3.0, 0.0, 0.0)];
    pair[0].multiplicity = 2;
    pair[1].multiplicity = 2;
    let r = Roots::assemble(pair.to_vec(), false);
    assert_eq!(r.groups().iter().map(|g| g.multiplicity).collect::<Vec<_>>(), [1, 2, 2]);
    assert_eq!(sizes(&r), [1, 2, 2, 2, 2]);
    assert_eq!(values(&r)[1..3], [(-1.0, 1.0); 2]);
}

#[test]
fn m_c_023_side_of_the_axis() {
    let coeff = [0.316017, 1.5571, 2.27].map(|x| RBig::try_from(x).unwrap());
    let [a0, a1, a2] = coeff.clone();
    let last = &a1 * &a2 / &a0;
    let near_axis = |free: RBig| {
        let c = coeff.iter().cloned().chain([free]).collect();
        find(&once(&Poly::new(c).unwrap()), &()).unwrap()
    };
    // точная граница: оба корня на оси
    let r = near_axis(last);
    let top = r.as_slice()[0];
    assert!(top.z.re.abs() < 1e-30, "{:e}", top.z.re);
    near(top.radius, 2.98e-16, 0.01);
    assert_eq!((r.count(Side::Axis), r.count(Side::Left)), (2, 1));
    // K, округлённое при вводе, — уже справа
    for (k, re, tol) in [(10.184895116402, 1.73543e-15, 1e-5), (10.1849, 2.45598e-7, 1e-5)] {
        let r = near_axis(RBig::ONE + RBig::try_from(k).unwrap());
        near(r.as_slice()[0].z.re, re, tol);
        assert_eq!(r.count(Side::Right), 2);
    }
}

#[test]
fn chapter_7_control_inputs() {
    let with = |a: i64| {
        let p = power(&plus(RBig::ONE), 4).add(&ints(&[a])).unwrap();
        find(&once(&p), &()).unwrap()
    };
    assert_eq!(marks(&with(0)), 4);
    let r = with(1);
    assert_eq!((marks(&r), sizes(&r)), (0, vec![1; 4]));
    let h = core::f64::consts::FRAC_1_SQRT_2;
    near_z(r.as_slice()[0].z, h - 1.0, h, 1e-15);
    near_z(r.as_slice()[2].z, -h - 1.0, h, 1e-15);
    // очень разные корни
    let f = [dec(1, 30), dec(2, 30), dec(1, 0), dec(1, -30)].map(plus);
    let r = find(&once(&Poly::product(&f).unwrap()), &()).unwrap();
    for ((re, im), want) in values(&r).into_iter().zip([-1e-30, -1.0, -1e30, -2e30]) {
        near(re, want, 1.2e-16);
        assert_eq!(im, 0.0);
    }
    assert_eq!(marks(&r), 0);
}
