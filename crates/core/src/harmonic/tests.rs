use super::describing::Gain;
use super::interval::Iv;
use super::*;
use crate::freq::{Channel, Term};
use crate::nonlin::{MAX_PARAMS, Nonlinearity};
use crate::poly::{RBig, exact};
use crate::{Bounded, Complex, Error, Poly};

const D: f64 = 1e-4;

fn law(kind: u8, p: &[f64]) -> Nonlinearity {
    let mut all = [0.0; MAX_PARAMS];
    all[..p.len()].copy_from_slice(p);
    Nonlinearity::new(kind, all).unwrap()
}

fn n(kind: u8, p: &[f64]) -> Describing {
    Describing::new(&law(kind, p)).unwrap()
}

#[track_caller]
fn near(got: Complex, re: f64, im: f64) {
    let far = (got - Complex::new(re, im)).abs();
    // контрольные числа записаны с 12 знаками после точки
    assert!(far <= 6e-13, "{got:?} ≠ {re} {im}: {far:e}");
}

#[test]
fn m_k_040_reference_numbers() {
    let at = |kind, p: &[f64], a| n(kind, p).at(a).unwrap();
    near(at(3, &[2.0, 0.0], 1.5), 1.697_652_722_541, -1.131_768_484e-4);
    near(at(3, &[1.0, 0.5], 1.0), 1.102_584_270_522, -0.636_747_096_322);
    near(at(8, &[2.0, 1.0], 2.0), 0.629_924_715_051, 0.0);
    near(at(9, &[1.0, 0.5], 1.0), 0.391_002_218_956, 0.0);
    near(at(11, &[1.0, 0.5, 0.0], 2.0), 0.804_498_890_522, -0.238_732_414_638);
    assert_eq!(at(11, &[1.0, 0.5, 0.0], 2.0).im, -0.75 / core::f64::consts::PI);
}

#[test]
fn m_k_041_reference_numbers() {
    let at = |kind, p: &[f64], a| n(kind, p).at(a).unwrap();
    // UC-08
    near(at(5, &[2.1, 1.8, 1.8], 3.0), 0.713_014_144_085, -2.970_892_271e-5);
    near(at(2, &[2.1, 1.8, 1.8, 0.0], 3.0), 0.713_014_144_085, -2.970_892_271e-5);
    let far = at(2, &[2.1, 1.8, 1.8, 0.0], 4.425);
    assert!((far.re - 0.551_998).abs() < 5e-7 && (far.im + 1.366e-5).abs() < 5e-9, "{far:?}");
    near(at(5, &[1.0, 1.0, 1.5], 2.0), 0.486_197_787_738, -0.079_609_302_535);
    let half = crate::math::atan2(0.5, 1.0) * 180.0 / core::f64::consts::PI;
    near(at(2, &[1.0, 1.0, 1.0, half], 2.0), 0.746_830_003_215, -3.183_098_862e-5);
    near(at(2, &[1.0, 0.5, 1.5, 0.0], 2.0), 0.540_744_029_660, 0.0);
    near(at(2, &[1.0, 0.5, 1.5, half], 3.0), 0.593_278_872_312, 0.0);
    near(at(2, &[1.0, 0.5, 1.5, 0.0], 1.0), 0.391_002_218_956, 0.0);
    assert_eq!(at(8, &[2.0, 1.0], 0.2), Complex::new(2.0, 0.0));
    // a₁ + ¾a₃a² + ⅝a₅a⁴, чётные степени не входят
    near(at(7, &[1.0, 9.0, 2.0, 7.0, -0.5], 1.5), 1.0 + 3.375 - 1.582_031_25, 0.0);
    // максимум Re N у реле с зоной: 2b/(πc) при a = c√2 (UC-08)
    let top = at(2, &[2.1, 1.8, 1.8, 0.0], 1.8 * core::f64::consts::SQRT_2).re;
    assert!((top - 0.742_72).abs() < 5e-6, "{top}");
}

/// Законы всех типов, в том числе с порогами меньше полосы δ.
fn laws() -> Vec<Nonlinearity> {
    let table = |p: &[(f64, f64)]| p.iter().flat_map(|p| [p.0, p.1]).collect::<Vec<_>>();
    let mut all: Vec<(u8, Vec<f64>)> = vec![
        (2, vec![1.0, 1.0, 1.0, 26.0]),
        (2, vec![2.1, 1.8, 1.8, 0.0]),
        (2, vec![1.0, 5e-5, 5e-5, 30.0]),
        (2, vec![1.0, 0.0, 0.0, 0.0]),
        (2, vec![1.0, 0.5, 1.5, 0.0]),
        (2, vec![1.0, 0.0, 1.5, 40.0]),
        (3, vec![2.0, 0.0]),
        (3, vec![-1.0, 0.5]),
        (4, vec![1.0, 0.7]),
        (4, vec![1.0, 5e-5]),
        (7, vec![1.0, 0.3, -0.8, 0.1, 0.2]),
        (7, vec![0.0, 0.0, 2.0]),
        (8, vec![2.0, 1.0]),
        (8, vec![-2.0, 0.3]),
        (9, vec![1.5, 0.5]),
        (9, vec![1.5, 0.0]),
        (10, vec![0.3]),
        (11, vec![1.0, 0.5, 0.0]),
        (11, vec![-2.0, 0.25, 3.0]),
        (11, vec![2.0, 0.0, 0.0]),
        (12, table(&[(-1.0, -1.0), (0.5, 0.2), (0.8, 0.9), (2.0, 1.5)])),
        (12, table(&[(-1.0, 1.0), (0.0, 0.5), (1.0, 2.0)])),
        (12, table(&[(0.5, -1.0), (1.0, 2.0), (1.5, 0.0)])),
    ];
    for kind in [5, 6] {
        all.extend([
            (kind, vec![1.0, 1.0, 1.5]),
            (kind, vec![1.0, 1.8, 1.8]),
            (kind, vec![1.0, 5e-5, 1.0]),
            (kind, vec![1.0, 0.0, 1.0]),
        ]);
    }
    all.iter().map(|(kind, p)| law(*kind, p)).collect()
}

#[test]
fn m_k_041_formulas_agree_with_the_integral() {
    let (mut worst, mut count, mut none) = (0.0_f64, 0, 0);
    for law in laws() {
        let n = Describing::new(&law).unwrap();
        for i in 0..60 {
            let a = crate::math::exp10(-1.5 + 0.045 * f64::from(i));
            let by_law = describing_by_quadrature(&law, a, 1);
            let finer = describing_by_quadrature(&law, a, 2);
            let Some(want) = by_law else {
                assert_eq!(n.at(a), None, "{law:?} {a}");
                none += 1;
                continue;
            };
            let got = n.at(a).unwrap_or(Complex::ZERO);
            // масштаб — сумма модулей: у чётной части закона N мал
            let size = 1.0 + want.abs();
            worst = worst.max((got - want).abs() / size);
            assert!((got - want).abs() <= 1e-13 * size, "{law:?} {a}: {got:?} ≠ {want:?}");
            assert!((finer.unwrap() - want).abs() <= 1e-13 * size, "{law:?} {a}");
            count += 1;
        }
    }
    assert!(count > 1200 && none > 100, "{count} {none} {worst:e}");
}

#[test]
fn m_k_040_undefined_cases() {
    assert!(Describing::new(&law(1, &[])).is_none());
    // чётные законы и нули первой гармоники не дают
    assert!(Describing::new(&law(7, &[0.0, 1.0, 0.0, 2.0])).is_none());
    assert!(Describing::new(&law(8, &[0.0, 1.0])).is_none());
    assert!(Describing::new(&law(9, &[0.0, 1.0])).is_none());
    assert!(Describing::new(&law(12, &[-1.0, 1.0, 0.0, 0.0, 1.0, 1.0])).is_none());
    assert!(Describing::new(&law(12, &[-1.1, 3.0, -0.1, 0.7, 0.1, 0.7, 1.1, 3.0])).is_none());
    assert_eq!(describing_by_quadrature(&law(1, &[]), 1.0, 1), None);
    // ниже порога срабатывания и на нём
    let relay = n(3, &[1.0, 0.5]);
    let edge = 0.5 + D;
    assert_eq!((relay.at(edge), relay.at(0.1), relay.threshold()), (None, None, edge));
    assert!(relay.at(edge * (1.0 + 1e-12)).is_some());
    assert!((n(6, &[1.0, 1.0, 1.5]).threshold() - (1.0 - D)).abs() < 1e-15);
    assert_eq!((n(8, &[2.0, 1.0]).threshold(), n(10, &[0.3]).threshold()), (0.0, 0.15));
    for a in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!((relay.at(a), describing_by_quadrature(relay.law(), a, 1)), (None, None));
    }
    // N(a) кубического закона проходит через ноль: a² = 4/3
    let cubic = n(7, &[1.0, 0.0, -1.0]);
    let zero = (4.0_f64 / 3.0).sqrt();
    assert!(cubic.at(zero).is_none() && cubic.at(zero * 1.001).is_some());
    assert_eq!(cubic.minus_inverse(1.0), Some(Complex::new(-4.0, 0.0)));
    assert!(cubic.is_real() && !relay.is_real() && !n(11, &[1.0, 0.5, 0.0]).is_real());
}

/// Границы на отрезке содержат N и производную во всех его точках.
#[test]
fn m_k_042_gain_bounds_hold() {
    let mut finite = 0;
    for law in laws() {
        let n = Describing::new(&law).unwrap();
        for piece in n.pieces() {
            let span = piece.hi - piece.lo;
            for i in 0..12 {
                for part in [0.08, 1e-3] {
                    let lo = piece.lo + span * f64::from(i) / 12.0;
                    let hi = (lo + span * part).min(piece.hi);
                    let g = piece.enclose(Iv::new(lo, hi));
                    // отношение P/R сравнивается в виде P = N·R
                    for k in 1..=10 {
                        let t = lo + (hi - lo) * f64::from(k) / 11.0;
                        let one = piece.enclose(Iv::point(t));
                        let Gain { p, r, .. } = one;
                        assert!(p.re.lo >= g.p.re.lo && p.re.hi <= g.p.re.hi, "{law:?} {t}");
                        assert!(p.im.lo >= g.p.im.lo && p.im.hi <= g.p.im.hi, "{law:?} {t}");
                        assert!(r.lo >= g.r.lo && r.hi <= g.r.hi);
                        if let Some(value) = n.at(piece.amplitude(t)) {
                            // порог: √ чувствителен к последнему разряду t
                            let want = value * r.middle();
                            let slack = 1e-9 * (1.0 + want.abs());
                            let inside = |x: f64, i: Iv| x >= i.lo - slack && x <= i.hi + slack;
                            assert!(inside(want.re, p.re) && inside(want.im, p.im), "{law:?} {t}");
                        }
                        let step = 1e-4 * (hi - lo);
                        let at = |t: f64| piece.enclose(Iv::point(t));
                        let (a, b) = (at(t - step), at(t + step));
                        let d = (b.p.middle() - a.p.middle()) * (0.5 / step);
                        let dr = (b.r.middle() - a.r.middle()) * (0.5 / step);
                        let slack = 1e-6 * (1.0 + d.abs()) + 1e-15 * p.top() / step;
                        let inside = |x: f64, i: Iv| x >= i.lo - slack && x <= i.hi + slack;
                        assert!(
                            inside(d.re, g.dp.re) && inside(d.im, g.dp.im),
                            "{law:?} {t} {d:?} {g:?}"
                        );
                        assert!(inside(dr, g.dr));
                        finite += usize::from(g.dp.top().is_finite());
                    }
                }
            }
        }
    }
    assert!(finite > 5000, "{finite}");
}

fn poly(c: &[f64]) -> Bounded {
    Bounded::from(&Poly::new(c.to_vec()).unwrap())
}

/// Дробь из множителей числителя и знаменателя с задержкой.
fn channel(num: &[&[f64]], den: &[&[f64]], tau: f64) -> Channel {
    let term = |f: &[&[f64]], tau: f64| Term::new(f.iter().map(|c| poly(c)).collect(), tau.into());
    Channel::new(&[term(num, tau).unwrap()], &[term(den, 0.0).unwrap()]).unwrap()
}

/// K/(p(0,5p + 1)²).
fn plant(k: f64) -> Channel {
    channel(&[&[k]], &[&[1.0, 0.0], &[0.5, 1.0], &[0.5, 1.0]], 0.0)
}

fn find(ch: &Channel, kind: u8, p: &[f64]) -> Cycles {
    cycles(ch, &n(kind, p), 1e3, &()).unwrap()
}

#[test]
fn m_k_042_reference_cycles() {
    let r = find(&plant(2.0), 3, &[1.0, 0.0]);
    assert!(r.is_complete(), "{r:?}");
    assert_eq!(r.found.len(), 1, "{r:?}");
    let close = |x: f64, y: f64| assert!((x - y).abs() < 1.1e-9, "{x} ≠ {y}");
    close(r.found[0].amplitude, 0.636_819_733_117);
    close(r.found[0].omega, 1.999_685_964);
    let r = find(&plant(8.0), 5, &[1.0, 1.0, 1.0]);
    assert!(r.is_complete() && r.found.len() == 2, "{r:?}");
    close(r.found[0].amplitude, 1.111_316_382);
    close(r.found[0].omega, 1.999_587_495);
    close(r.found[1].amplitude, 2.291_407_932);
    close(r.found[1].omega, 1.999_902_994);
    let r = find(&plant(2.0), 3, &[1.0, 0.2]);
    assert!(r.is_complete() && r.found.len() == 1, "{r:?}");
    close(r.found[0].amplitude, 0.953_198_692_126);
    close(r.found[0].omega, 1.616_162_563_37);
}

/// Полуширина отрезка у решения — единицы последнего разряда: границы
/// производной не должны от этого потеряться.
#[test]
fn m_k_042_far_solutions_with_a_delay_are_confirmed() {
    let ch = channel(
        &[&[183.76000936002373]],
        &[&[0.37327971714095887, 1.0997391888701187, 1.0]],
        6.59060569650732,
    );
    let r = cycles(&ch, &n(3, &[2.01, 0.0]), 1e3, &()).unwrap();
    assert!(r.unresolved.is_empty() && r.found.len() > 800, "{r:?}");
    assert_eq!(r.checked, (0.0, 1e3));
    // решений больше тысячи: остаток частот — область, а не молчание
    let r = cycles(&ch, &n(3, &[2.01, 0.0]), 1e5, &()).unwrap();
    let last = r.found.last().unwrap().omega;
    assert!((1000..2000).contains(&r.found.len()), "{}", r.found.len());
    assert!(r.unresolved.len() == 1 && r.unresolved[0].cause == Cause::Budget);
    assert!(r.unresolved[0].omega.0 <= last * 1.1 && r.unresolved[0].amplitude.1 == f64::INFINITY);
    assert!(!r.is_complete() && r.verdict() == Verdict::Present);
}

fn check(ch: &Channel, kind: u8, p: &[f64]) -> Vec<StabilityCheck> {
    let law = n(kind, p);
    let r = cycles(ch, &law, 1e3, &()).unwrap();
    (0..r.found.len()).map(|i| stability(ch, &law, &r, i, &()).unwrap()).collect()
}

#[test]
fn m_k_043_reference_counts() {
    use CycleStability::{Stable, Unstable};
    let roots = |ch: &Channel, kind, p: &[f64], a: f64, w| {
        right_roots(ch, n(kind, p).at(a).unwrap(), w, &()).unwrap().unwrap()
    };
    // без полосы: N = 4/(πa), граница a = 2/π
    let ideal = |a: f64| {
        let gain = Complex::new(4.0 / core::f64::consts::PI / a, 0.0);
        right_roots(&plant(2.0), gain, 2.0, &()).unwrap()
    };
    assert_eq!([0.6, 0.636_5, 0.64, 0.7].map(ideal), [Some(2), Some(2), Some(0), Some(0)]);
    let r = check(&plant(2.0), 3, &[1.0, 0.0]);
    assert_eq!((r[0].verdict, r[0].right), (Stable, [Some(2), Some(0)]));
    assert_eq!((r[0].step, r[0].geometric), (1e-2, Some(true)));
    // реле с зоной: 0 | 2 | 0
    let zone = |a| roots(&plant(8.0), 5, &[1.0, 1.0, 1.0], a, 2.0);
    assert_eq!([1.05, 1.2, 2.0, 2.4, 3.0].map(zone), [0, 2, 2, 0, 0]);
    let r = check(&plant(8.0), 5, &[1.0, 1.0, 1.0]);
    assert_eq!(r.iter().map(|r| r.verdict).collect::<Vec<_>>(), [Unstable, Stable]);
    assert_eq!(r.iter().map(|r| r.geometric).collect::<Vec<_>>(), [Some(false), Some(true)]);
    // гистерезис: N комплексный, счёт — по вещественной форме
    let r = check(&plant(2.0), 3, &[1.0, 0.2]);
    assert_eq!(
        (r[0].verdict, r[0].right, r[0].geometric),
        (Stable, [Some(2), Some(0)], Some(true))
    );
    // правый полюс канала: 4(p + 1)/(p(p − 1)(0,1p + 1)), насыщение. Признак и
    // счёт согласны, но выводом они здесь не служат
    let ch = channel(&[&[4.0], &[1.0, 1.0]], &[&[1.0, 0.0], &[1.0, -1.0], &[0.1, 1.0]], 0.0);
    let r = check(&ch, 8, &[1.0, 1.0])[0];
    assert_eq!((r.right, r.geometric), ([Some(0), Some(2)], Some(false)));
    assert_eq!((r.verdict, r.doubt), (CycleStability::Undetermined, Some(Doubt::UnstablePlant)));
    // ОМ-K-13: a = 253,10, ω = 0,94273, счёт 2 → 0 и мера фильтра 0,7 %, а процесс
    // уходит от этого цикла за 8–11 периодов (RV-5.6b-1)
    let den: [&[f64]; 3] = [&[1.0, 0.0], &[0.88402, 0.3458, 1.0], &[3.57195, -1.0]];
    let ch = channel(&[&[55.741], &[3.5166, 1.0]], &den, 0.0);
    let r = find(&ch, 5, &[1.3306, 0.5249, 0.5249]);
    let i = r.found.iter().position(|c| (c.omega - 0.94273).abs() < 1e-4).unwrap();
    let law = n(5, &[1.3306, 0.5249, 0.5249]);
    let s = stability(&ch, &law, &r, i, &()).unwrap();
    assert!((r.found[i].amplitude - 253.1).abs() < 0.05);
    assert_eq!((s.right, s.geometric), ([Some(2), Some(0)], Some(true)));
    assert_eq!((s.verdict, s.doubt), (CycleStability::Undetermined, Some(Doubt::UnstablePlant)));
}

#[test]
fn m_k_043_close_solutions_and_refusals() {
    // усиление чуть выше касания: два решения ближе 1 %
    let touch = 2.0 * core::f64::consts::PI;
    let ch = plant(touch * 1.000_01);
    let zone = Describing::classical(&law(5, &[1.0, 1.0, 1.0])).unwrap();
    let found = cycles(&ch, &zone, 1e3, &()).unwrap();
    assert_eq!(found.found.len(), 2);
    let r = [0, 1].map(|i| stability(&ch, &zone, &found, i, &()).unwrap());
    assert!(r[0].step < 1e-2 && r[0].step > 1e-4, "{r:?}");
    let verdicts = [r[0].verdict, r[1].verdict];
    assert_eq!(verdicts, [CycleStability::Unstable, CycleStability::Stable]);
    // лишняя правая мода: ни устойчиво, ни неустойчиво
    let ch = channel(
        &[&[2.0], &[1.0, -1.001]],
        &[&[1.0, 0.0], &[0.5, 1.0], &[0.5, 1.0], &[1.0, -1.0]],
        0.0,
    );
    for r in check(&ch, 3, &[1.0, 0.0]) {
        assert_eq!(r.doubt, Some(Doubt::UnstablePlant), "{r:?}");
        assert_eq!(r.verdict, CycleStability::Undetermined, "{r:?}");
        assert!(r.right.iter().all(|r| r.is_some_and(|r| r > 0)));
    }
    let law = n(3, &[1.0, 0.0]);
    let r = cycles(&plant(2.0), &law, 1e3, &()).unwrap();
    assert_eq!(stability(&plant(2.0), &law, &r, 1, &()), Err(Error::OutOfDomain));
    let stop = std::sync::atomic::AtomicBool::new(true);
    assert_eq!(stability(&plant(2.0), &law, &r, 0, &()).unwrap().verdict, CycleStability::Stable);
    assert_eq!(cycles(&plant(2.0), &law, 1e3, &stop), Err(Error::Cancelled));
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(cycles(&plant(2.0), &law, bad, &()), Err(Error::OutOfDomain));
    }
}

/// Счёт правых корней с запаздыванием — по принципу аргумента.
#[test]
fn m_k_043_right_roots_with_a_delay() {
    // 1 + K·e^(−p)/(p + 1): корни на оси при ω + atan ω = π(2k + 1),
    // K = √(1 + ω²); каждая граница добавляет пару
    let ch = channel(&[&[1.0]], &[&[1.0, 1.0]], 1.0);
    let mut borders = Vec::new();
    for k in 0..6 {
        let target = core::f64::consts::PI * f64::from(2 * k + 1);
        let mut w = target - 1.0;
        for _ in 0..60 {
            w = target - crate::math::atan(w);
        }
        borders.push((1.0 + w * w).sqrt());
    }
    let count = |k: f64, tau: Option<f64>| {
        let ch = tau.map_or_else(|| ch.clone(), |t| channel(&[&[1.0]], &[&[1.0, 1.0]], t));
        right_roots(&ch, Complex::new(k, 0.0), 1.0, &()).unwrap()
    };
    assert_eq!(count(0.5, None), Some(0));
    for (i, k) in borders.iter().enumerate() {
        assert_eq!(count(k * 0.999, None), Some(2 * i), "{k}");
        assert_eq!(count(k * 1.001, None), Some(2 * i + 2), "{k}");
    }
    // K = −2: вещественный корень справа
    assert_eq!(count(-2.0, None), Some(1));
    // без задержки тот же ответ даёт Раус
    assert_eq!((count(-2.0, Some(0.0)), count(9.0, Some(0.0))), (Some(1), Some(0)));
    // комплексный N, малая задержка против точного счёта без неё
    let law = n(3, &[1.0, 0.2]);
    for a in [0.94, 0.97] {
        let gain = law.at(a).unwrap();
        let tiny = channel(&[&[2.0]], &[&[1.0, 0.0], &[0.5, 1.0], &[0.5, 1.0]], 1e-6);
        let of = |ch: &Channel| right_roots(ch, gain, 1.616, &()).unwrap();
        assert_eq!(of(&tiny), of(&plant(2.0)), "{a}");
    }
    // степени сторон равны — квазиполином не запаздывающего типа
    let flat = channel(&[&[0.5, 1.0]], &[&[1.0, 1.0]], 1.0);
    assert_eq!(right_roots(&flat, Complex::new(0.5, 0.0), 1.0, &()), Ok(None));
}

#[test]
fn filtering_of_higher_harmonics() {
    let law = n(3, &[1.0, 0.0]);
    let ch = plant(2.0);
    let r = cycles(&ch, &law, 1e3, &()).unwrap();
    let f = filtering(&ch, &law, &r.found[0]).unwrap();
    // третья гармоника меандра — треть, канал ослабляет её в |W(j6)|/|W(j2)| =
    // (2/(6·10))/(1/2) = 1/15 раза; пятая: 1/5·(2/(10·26))·2
    let want = [(3.0, 15.0), (5.0, 65.0), (7.0, 175.0), (9.0, 369.0)];
    let want = want.iter().map(|(n, k)| (1.0 / n / k) * (1.0 / n / k)).sum::<f64>().sqrt();
    assert!((f.distortion - want).abs() < 2e-5, "{f:?} {want}");
    assert!(f.bias == 0.0 && f.is_trusted());
    // несимметричный закон: постоянная составляющая через интегратор
    let law = n(12, &[-1.0, -1.0, 1.0, 2.0]);
    let r = cycles(&plant(12.0), &law, 1e3, &()).unwrap();
    let f = filtering(&plant(12.0), &law, &r.found[0]).unwrap();
    assert!(f.bias == f64::INFINITY && !f.is_trusted(), "{f:?}");
    // слабый фильтр: первый порядок с запаздыванием
    let ch = channel(&[&[1.0]], &[&[1.0, 1.0]], 5.0);
    let law = n(3, &[1.0, 0.1]);
    let r = cycles(&ch, &law, 1e3, &()).unwrap();
    let f = filtering(&ch, &law, &r.found[0]).unwrap();
    assert!(f.distortion > TRUSTED_DISTORTION && !f.is_trusted(), "{f:?}");
}

/// ДЗ-2: K/((2,2p + 1)(1,5p + 1)(τp + 1)), реле с зоной 2,1 и 1,8.
fn homework(k: f64, tau: f64) -> Channel {
    channel(&[&[k]], &[&[2.2, 1.0], &[1.5, 1.0], &[tau, 1.0]], 0.0)
}

#[test]
fn uc_07_region_of_the_time_constant() {
    let relay = law(2, &[2.1, 1.8, 1.8, 0.0]);
    let (classical, real) =
        (Describing::classical(&relay).unwrap(), Describing::new(&relay).unwrap());
    let run = |law: &Describing, k: f64| {
        existence(0.01, 50.0, |t| Ok::<_, Error>(homework(k, t)), law, 1e3, &()).unwrap()
    };
    let r = run(&classical, 15.0);
    let states: Vec<_> = r.iter().map(|s| s.state).collect();
    use State::{Absent, Present, Unknown};
    assert_eq!(states, [Absent, Unknown, Present, Unknown, Absent], "{r:?}");
    // концы — корни 3,7τ² + (3,3 + 3,7² − 3,3(1 + 15q))τ + 3,3·3,7 = 0, q = 4,2/(1,8π)
    let b = 3.3 + 3.7 * 3.7 - 3.3 * (1.0 + 15.0 * 4.2 / (1.8 * core::f64::consts::PI));
    let d = (b * b - 4.0 * 3.7 * 3.3 * 3.7).sqrt();
    let ends = [(-b - d) / 7.4, (-b + d) / 7.4];
    assert!((ends[0] - 0.583_80).abs() < 6e-6 && (ends[1] - 5.652_6).abs() < 6e-5, "{ends:?}");
    assert!((r[2].from - ends[0]).abs() < 1e-7 && (r[2].to - ends[1]).abs() < 1e-7, "{r:?}");
    assert!(r[1].to - r[1].from < 1e-7 && r[3].to - r[3].from < 1e-7);
    // с полосой δ процесса область чуть шире: N ниже оси на 4·10⁻⁵
    let r = run(&real, 15.0);
    assert!((r[2].from - 0.583_678).abs() < 1e-6 && (r[2].to - 5.653_760).abs() < 1e-6, "{r:?}");
    // K меньше наименьшего: нет ни при каком τ. K_min = min(…)/q_max, минимум
    // при τ = √(T₁T₂)
    let (s1, s2) = (3.7_f64, 3.3_f64);
    let tau = s2.sqrt();
    let least =
        (s1 / tau + (s1 * s1 + s2) / s2 + s1 * tau / s2 - 1.0) * 1.8 * core::f64::consts::PI / 4.2;
    let r = run(&classical, least * 0.999);
    assert_eq!(r.iter().map(|s| s.state).collect::<Vec<_>>(), [Absent], "{least} {r:?}");
    // по усилению при этом τ
    let r =
        existence(0.1, 40.0, |k| Ok::<_, Error>(homework(k, tau)), &classical, 1e3, &()).unwrap();
    assert_eq!(r.iter().map(|s| s.state).collect::<Vec<_>>(), [Absent, Unknown, Present]);
    assert!((r[2].from - least).abs() < 1e-8 * least, "{least} {r:?}");
}

#[test]
fn existence_without_a_linear_family() {
    // запаздывание входит нелинейно: доказательства между узлами нет
    let law = n(2, &[2.1, 1.8, 1.8, 0.0]);
    let make = |t: f64| Ok::<_, Error>(channel(&[&[15.0]], &[&[2.2, 1.0], &[1.5, 1.0]], t));
    let r = existence(0.01, 2.0, make, &law, 1e2, &()).unwrap();
    let states: Vec<_> = r.iter().map(|s| s.state).collect();
    assert_eq!(states, [State::AbsentAtNodes, State::Unknown, State::Present], "{r:?}");
    assert!(existence(1.0, 1.0, make, &law, 1e2, &()).is_err());
    assert_eq!(absent_between(&plant(1.0), &plant(2.0), &law, 0.0, &()), Err(Error::OutOfDomain));
    // касание внутри участка: отсутствие не доказывается
    let zone = n(5, &[1.0, 1.0, 1.0]);
    assert_eq!(absent_between(&plant(6.1), &plant(6.2), &zone, 1e3, &()), Ok(true));
    assert_eq!(absent_between(&plant(6.1), &plant(6.4), &zone, 1e3, &()), Ok(false));
}
/// Двойной интегратор: угол ω → 0, a → ∞ отбрасывается только там, где N уже
/// прижат к вещественной оси. У порога реле вектор N почти мнимый, и цикл с
/// a = 14530 терялся бы вместе со всей областью.
#[test]
fn m_k_042_slow_cycle_of_a_double_integrator() {
    let den = [0.0423058779029374, 1.0, 0.0, 0.0];
    let ch = channel(&[&[0.33166684578153527]], &[&den], 0.0);
    let r = cycles(&ch, &n(4, &[0.2, 1.4821446986803481]), 1e6, &()).unwrap();
    assert!(r.is_complete() && r.found.len() == 1, "{r:?}");
    let c = r.found[0];
    assert!((c.amplitude - 14_530.448_282_545_17).abs() < 1e-5, "{c:?}");
    assert!((c.omega - 0.002_410_913_227_815).abs() < 1e-14, "{c:?}");
    // отстающее реле: решений нет, и угол это не скрывает
    let r = cycles(&ch, &n(3, &[0.2, 1.4821446986803481]), 1e6, &()).unwrap();
    assert!(r.is_complete() && r.found.is_empty(), "{r:?}");
}

/// Люфт с интегратором: при большом усилении цикл стоит у самого порога,
/// a = a_N(1 + 1,2·10⁻⁷). Угол ω → 0, a → a_N рядом, и терять его нельзя.
#[test]
fn m_k_042_backlash_cycle_near_the_threshold() {
    let den: [&[f64]; 2] = [&[1.0, 0.0], &[10.0, 1.0]];
    let law = n(11, &[1.6, 0.02, 0.0]);
    for gain in [30.0, 165.0, 1e4, 1e6] {
        let ch = channel(&[&[gain]], &den, 1.7);
        let r = cycles(&ch, &law, 100.0, &()).unwrap();
        for c in &r.found {
            let w = ch.at(c.omega).unwrap().nyquist().unwrap();
            assert!((w * c.gain + Complex::ONE).abs() < 1e-6, "{c:?}");
        }
        // σ = a/a_N − 1 ≈ 3·10⁻³/K²: найдено, а при K ≥ 10⁴ от порога неотличимо и
        // названо областью или низом проверенного диапазона
        let slow = r.found.iter().filter(|c| c.omega < 1e-2).count();
        let edge = |g: &&Region| g.omega.1 < 1e-2 && g.amplitude.0 < 0.02 * (1.0 + 1e-6);
        let named = r.unresolved.iter().filter(edge).count() + usize::from(r.checked.0 > 0.0);
        let right = if gain < 1e3 { (slow, named) == (1, 0) } else { slow + named > 0 };
        assert!(right, "{gain}: {:?} {:?}", r.checked, r.unresolved);
    }
}

#[test]
fn m_k_042_grids_of_the_picture() {
    let s = |kind, p: &[f64]| threshold_scale(&n(kind, p));
    assert_eq!(
        [s(2, &[1.0, 0.5, 1.5]), s(5, &[1.0, 0.5, 0.75]), s(6, &[1.0, 0.5, 0.5])],
        [1.5, 0.75, 0.5]
    );
    assert_eq!([s(3, &[1.0, 0.0]), s(4, &[1.0, 0.3]), s(9, &[1.0, 0.4])], [1.0, 0.3, 0.4]);
    assert_eq!([s(11, &[1.0, 0.2]), s(8, &[-4.0, 1.0]), s(10, &[0.7])], [0.2, 0.25, 0.7]);
    assert_eq!(s(7, &[1.0, 0.0, 1.0]), 1.0);
    assert_eq!(s(12, &[-1.0, 0.0, 0.5, 1.0, 3.0, 2.0]), 3.0);
    assert_eq!(s(12, &[-4.0, 0.0, 0.5, 1.0, 3.0, 2.0, 2.0, 9.0]), 4.0);
    let gain = gain_curve(&n(3, &[1.0, 0.3]));
    let w = hodograph(&plant(2.0));
    assert_eq!((gain.len(), w.len()), (500, 1200));
    assert!((gain[499].parameter - 3e3).abs() < 1e-9 && (w[0].parameter - 1e-3).abs() < 1e-18);
    // ниже порога кривой нет
    assert!(gain.iter().all(|p| p.z.is_some() == (p.parameter > 0.3 + D)));
    // медиана — элемент n/2; точки за кругом не нужны рисунку
    let at = |x: f64| PlanePoint { parameter: 1.0, z: Some(Complex::new(x, 0.0)) };
    let none = PlanePoint { parameter: 1.0, z: None };
    let (a, b) = ([at(1.0), none, at(-9.0), at(2.0), at(3.0)], [at(0.5)]);
    assert_eq!(view_radius(&a, &b, &[]), 18.0);
    assert_eq!(view_radius(&a, &b, &[Complex::new(0.0, 7.0)]), 21.0);
    assert_eq!(view_radius(&[none], &b, &[]), 6.0);
}

/// Полюс канала на оси вместе с N = 0 и нуль вместе с N = ∞ — корни уравнения,
/// но не автоколебания: ни в ответ, ни в сомнения они не попадают.
#[test]
fn m_k_042_trivial_roots_are_not_cycles() {
    let pair: &[f64] = &[1.0, 0.0, 1.0];
    let lag: &[f64] = &[0.5, 1.0];
    let count = |ch: &Channel, kind, p: &[f64]| {
        let r = find(ch, kind, p);
        assert!(r.is_complete(), "{kind} {p:?}: {r:?}");
        r.found.len()
    };
    // незатухающая пара: D(j) = 0. Реле — N → 0 при a → ∞, зона и люфт — на пороге
    let ch = channel(&[&[2.0]], &[pair, lag], 0.0);
    for (kind, p, want) in [
        (3, vec![1.0, 0.1], 0),
        (5, vec![1.0, 0.5, 0.7], 0),
        (9, vec![1.0, 0.5], 0),
        (10, vec![0.3], 0),
        (2, vec![1.0, 0.5, 1.5, 0.0], 0),
    ] {
        assert_eq!(count(&ch, kind, &p), want, "{kind}");
    }
    // нуль канала на оси и полином: N → ∞ при a → ∞
    let ch = channel(&[pair], &[&[1.0, 1.0], &[1.0, 2.0], &[1.0, 3.0]], 0.0);
    assert_eq!(count(&ch, 7, &[1.0, 0.0, 1.0]), 0);
    // а 12/((p + 1)(p + 2)(p + 3)) с тем же полиномом: N = 60/12 = 5, ω² = 11
    let ch = channel(&[&[12.0]], &[&[1.0, 1.0], &[1.0, 2.0], &[1.0, 3.0]], 0.0);
    let r = find(&ch, 7, &[1.0, 0.0, 1.0]);
    let c = r.found[0];
    assert!(r.is_complete() && r.found.len() == 1, "{r:?}");
    assert!((c.omega - 11.0_f64.sqrt()).abs() < 1e-14, "{c:?}");
    assert!((c.amplitude - (16.0_f64 / 3.0).sqrt()).abs() < 1e-14, "{c:?}");
}

/// У порога и на больших амплитудах N мал, но верен до последних разрядов, и
/// границы на отрезке-точке так же узки: иначе цикл там не подтвердить.
#[test]
fn m_k_041_small_gains_keep_their_digits() {
    let same = |x: f64, y: f64, digits: f64| assert!((x - y).abs() <= digits * y, "{x:e} ≠ {y:e}");
    // mpmath, 40 знаков; амплитуды — f64 чисел 1,000001 и 1,05
    let zone = n(9, &[1.0, 1.0]);
    same(zone.at(1.000_001).unwrap().re, 1.200_419_774_034_799_2e-9, 1e-9);
    same(zone.at(1.05).unwrap().re, 0.012_384_494_113_428_33, 1e-14);
    let limit = n(8, &[1.0, 0.5]);
    same(limit.at(1e6).unwrap().re, 6.366_197_723_675_548e-7, 1e-15);
    for (law, a, digits) in [(&zone, 1.000_001, 1e-9), (&zone, 1.05, 1e-13), (&limit, 1e6, 1e-14)] {
        let piece = &law.pieces()[0];
        let g = piece.enclose(Iv::point(1.0 / a));
        let want = law.at(a).unwrap().re;
        assert!(g.p.re.hi - g.p.re.lo <= digits * want, "{a}: {:?}", g.p.re);
        assert!(g.p.re.lo - digits * want <= want && want <= g.p.re.hi + digits * want);
    }
    // квантователь: |N − 1| ≤ 2q/(πa), и дальше тысячи порогов граница та же
    let q = n(10, &[0.3]);
    for a in [40.0, 1e4] {
        let top = 0.6 / core::f64::consts::PI / a;
        let g = q.pieces()[0].enclose(Iv::point(1.0 / a)).p.re;
        assert!((q.at(a).unwrap().re - 1.0).abs() <= top);
        assert!(g.lo >= 1.0 - top * 1.001 && g.hi <= 1.0 + top * 1.001, "{a}: {g:?}");
    }
    assert_eq!([-1.0, 0.0, f64::NAN, f64::INFINITY].map(|a| limit.at(a)), [None; 4]);
}

/// dN/da против разности значений: у всех законов и по обе стороны границы
/// кусков полинома.
#[test]
fn m_k_043_slope_of_the_gain() {
    let mut count = 0;
    for law in laws() {
        let n = Describing::new(&law).unwrap();
        for i in 0..40 {
            let a = crate::math::exp10(f64::from(i) * 0.06 - 1.203);
            let step = 1e-6 * a;
            let around = [a - step, a + step].map(|a| n.at(a));
            let (Some(slope), [Some(x), Some(y)]) = (n.slope(a), around) else { continue };
            let want = (y - x) * (0.5 / step);
            let slack = 1e-5 * (want.abs() + (x.abs() + 1.0) / a);
            assert!((slope - want).abs() <= slack, "{law:?} {a}: {slope:?} ≠ {want:?}");
            count += 1;
        }
    }
    assert!(count > 700, "{count}");
}

/// Задержка, при которой участок в 8 рад короче разряда частоты: поиск
/// останавливается и называет непройденное.
#[test]
fn m_k_042_huge_delay_stops_with_a_region() {
    let ch = channel(&[&[5.0]], &[&[1.0, 1.0]], 1e60);
    let relay = n(3, &[1.0, 0.5]);
    assert_eq!(absent_between(&ch, &ch, &relay, 1e3, &()), Ok(false));
    let r = cycles(&ch, &relay, 1e3, &()).unwrap();
    let last = r.unresolved.last().unwrap();
    assert!(!r.is_complete() && last.cause == Cause::Budget && last.omega.1 > 1.0, "{last:?}");
}

/// Семейство с двойным интегратором: угол ω → 0 доказан сразу для всех смесей.
/// Если между концами знак поправки фазы меняется, у нуля частот цикл есть, и
/// отсутствие не объявляется.
#[test]
fn m_k_042_family_at_the_origin() {
    let ch = |k: f64, lead: f64| {
        channel(&[&[k], &[lead, 1.0]], &[&[1.0, 0.0], &[1.0, 0.0], &[0.5, 1.0]], 0.0)
    };
    let relay = n(3, &[1.0, 0.2]);
    let one = cycles(&ch(2.0, 0.0), &relay, 1e3, &()).unwrap();
    assert!(one.is_complete() && one.found.is_empty(), "{one:?}");
    let absent = |a: &Channel, b: &Channel| absent_between(a, b, &relay, 1e3, &()).unwrap();
    assert!(absent(&ch(2.0, 0.0), &ch(2.1, 0.0)));
    assert!(!absent(&ch(2.0, 0.4), &ch(2.0, 0.6)));
    assert_eq!(cycles(&ch(2.0, 0.6), &relay, 1e3, &()).unwrap().found.len(), 1);
}

/// Первая поправка фазы равна нулю (Σ нулей = Σ полюсов), и отклонение D/B от
/// оси — порядка ω³. Цикл a = 1,2916·10¹⁰, ω = 9,9288·10⁻⁶ не теряется молча.
#[test]
fn m_k_042_cancelled_phase_correction_hides_no_cycle() {
    let num: [&[f64]; 3] = [&[1.0, 1.0]; 3];
    for lag in [0.01, 0.1, 0.5] {
        let den: [&[f64]; 4] = [&[1.0, 0.0], &[1.0, 0.0], &[lag, 1.0], &[3.0 - lag, 1.0]];
        let r = find(&channel(&num, &den, 0.0), 3, &[1.0, 0.0]);
        let covered = |omega: f64| {
            r.found.iter().any(|c| (c.omega - omega).abs() < 1e-3 * omega)
                || r.unresolved.iter().any(|g| g.omega.0 <= omega && omega <= g.omega.1)
                || omega < r.checked.0
        };
        if lag == 0.01 {
            assert!(covered(9.9288e-6), "{r:?}");
            // 0,01 + 2,99 − 3 — ноль только в пределах округления: у самого начала
            // знак поправки неизвестен, и проверенным оно не объявляется
            assert!(r.checked.0 > 0.0 && r.checked.0 < 1e-9, "{r:?}");
        }
        assert!(r.found.iter().any(|c| c.omega < 1e-2) || !r.is_complete(), "{lag}: {r:?}");
    }
}

/// Полюс канала на оси рядом с настоящим циклом: исключается только сам полюс,
/// а не весь прямоугольник, в который он попал.
#[test]
fn m_k_042_cycle_next_to_a_pole_on_the_axis() {
    // 3/((p² + 1)(Tp + 1)³): ось Re при ωT = √3, N = 8(1 − ω²)/3
    for (t, k) in [(1.75, 3.0), (1.8, 3.0), (2.0, 3.0)] {
        let lag: &[f64] = &[t, 1.0];
        let ch = channel(&[&[k]], &[&[1.0, 0.0, 1.0], lag, lag, lag], 0.0);
        let omega = 3.0_f64.sqrt() / t;
        let r = find(&ch, 9, &[1.0, 0.5]);
        assert!(r.is_complete() && r.found.len() == 1, "{r:?}");
        assert!((r.found[0].omega - omega).abs() < 1e-14);
        assert!((r.found[0].gain.re - 8.0 * (1.0 - omega * omega) / k).abs() < 1e-13);
    }
}

/// Решение на бесконечной амплитуде: люфт пропускает её целиком, и линейный
/// контур стоит на границе устойчивости. Это область, а не молчание.
#[test]
fn m_k_042_infinite_amplitude_is_a_region() {
    let r = find(&plant(4.0), 11, &[1.0, 0.5]);
    let at = r.unresolved.iter().find(|g| g.omega.0 <= 2.0 && 2.0 <= g.omega.1);
    assert!(at.is_some_and(|g| g.amplitude.1 == f64::INFINITY), "{r:?}");
    assert!(!r.is_complete());
}

/// K/p² и насыщение: на каждой частоте своя амплитуда, N(a) = ω²/K. Поиск
/// исчерпывает бюджет, но ни одна из этих пар не остаётся вне областей.
#[test]
fn m_k_042_exhausted_budget_leaves_no_silent_part() {
    let ch = channel(&[&[2.0]], &[&[1.0, 0.0, 0.0]], 0.0);
    let law = n(8, &[1.0, 1.0]);
    let r = cycles(&ch, &law, 1e3, &()).unwrap();
    for i in 1..=60 {
        let omega = 2.0_f64.sqrt() * (f64::from(i) / 60.5);
        let (mut lo, mut hi) = (1.0, 1e9);
        for _ in 0..200 {
            let m = 0.5 * (lo + hi);
            if law.at(m).unwrap().re > omega * omega / 2.0 { lo = m } else { hi = m }
        }
        let within = |x: f64, i: (f64, f64)| x >= i.0 * (1.0 - 1e-9) && x <= i.1 * (1.0 + 1e-9);
        let named = r.unresolved.iter().any(|g| within(omega, g.omega) && within(lo, g.amplitude));
        assert!(named || omega < r.checked.0, "{omega} {lo}: {r:?}");
    }
}

/// 5/(p + 1) и реле: автоколебаний нет — и это доказано до конца, без предела по
/// частоте; без полосы N вещественный, и вымышленных циклов на δ нет.
#[test]
fn m_k_042_simple_plants_get_a_definite_answer() {
    let first = channel(&[&[5.0]], &[&[1.0, 1.0]], 0.0);
    let second = channel(&[&[5.0]], &[&[1.0, 1.0], &[0.5, 1.0]], 0.0);
    let static3 = channel(&[&[5.0]], &[&[1.0, 1.0], &[0.5, 1.0], &[0.2, 1.0]], 0.0);
    let relay = law(3, &[1.0, 0.0]);
    let (real, classical) =
        (Describing::new(&relay).unwrap(), Describing::classical(&relay).unwrap());
    let run = |ch: &Channel, law: &Describing| cycles(ch, law, search_limit(ch), &()).unwrap();
    assert_eq!(run(&first, &real).verdict(), Verdict::Absent);
    assert_eq!(run(&first, &classical).verdict(), Verdict::Absent);
    assert_eq!(run(&second, &classical).verdict(), Verdict::Absent);
    // полоса δ сама по себе даёт контуру второго порядка дребезг: a ~ 10⁻⁴
    let r = run(&second, &real);
    assert!(r.is_complete() && r.found.iter().all(|c| c.amplitude < 5e-3), "{r:?}");
    // интегратор и реле: переключение ровно на пороге, a = h. Без полосы решений нет
    let int = channel(&[&[3.0]], &[&[1.0, 0.0]], 0.0);
    let r = run(&int, &real);
    assert!(r.found.is_empty() && r.unresolved.len() == 1, "{r:?}");
    assert_eq!(r.unresolved[0].cause, Cause::Threshold);
    assert!((r.unresolved[0].amplitude.0 - 1e-4).abs() < 1e-18);
    assert_eq!(run(&int, &classical).verdict(), Verdict::Absent);
    // третий порядок: ω² = (1 + 0,5 + 0,2)/0,1, N = (0,8·17 − 1)/5, a = 4/(πN)
    let r = run(&static3, &classical);
    let (gain, omega) = ((0.8 * 17.0 - 1.0) / 5.0, 17.0_f64.sqrt());
    assert!(r.is_complete() && r.found.len() == 1, "{r:?}");
    assert!((r.found[0].amplitude - 4.0 / core::f64::consts::PI / gain).abs() < 1e-14);
    assert!((r.found[0].omega - omega).abs() < 1e-14);
    // N без полосы: мнимой части нет ни у реле, ни у зоны с равными порогами
    assert!(classical.is_real() && !real.is_real());
    let zone = |b: f64| Describing::classical(&law(5, &[2.1, 1.8, b])).unwrap();
    assert!(zone(1.8).is_real() && !zone(1.9).is_real());
    assert_eq!(classical.at(2.0), Some(Complex::new(2.0 / core::f64::consts::PI, 0.0)));
    assert!((classical.at(1e-9).unwrap().re * 1e-9 - 4.0 / core::f64::consts::PI).abs() < 1e-15);
}

/// Полином делится на куски при a² = |c₃/c₅| = 146,4, а решение — a² = 146,396.
/// Его находят оба куска, дальний — грубо; в ответе остаётся точное.
#[test]
fn m_k_042_solution_at_the_joint_of_two_pieces() {
    // K/(p + 1)³: ω = √3, N = −(D/B) = 8/K; нужное N = −0,224043682…
    let need = 0.224_043_682_5;
    let ch = channel(&[&[-8.0 / need]], &[&[1.0, 3.0, 3.0, 1.0]], 0.0);
    let r = find(&ch, 7, &[-0.22, 0.3, -1.22, 0.0, 0.01]);
    let edge = 0.915_f64 / 0.00625;
    let near = |c: &&Cycle| (c.amplitude * c.amplitude - edge).abs() < 0.01;
    let c = r.found.iter().find(near).unwrap();
    assert_eq!(r.found.iter().filter(near).count(), 1, "{r:?}");
    assert!((c.gain.re + need).abs() < 1e-12 && c.amplitude_error < 1e-13, "{c:?}");
    assert!((c.omega - 3.0_f64.sqrt()).abs() < 1e-14);
}

/// Медленное решение у порога: у реле с порогами 1000 и полосой 10⁻⁴ фаза N там
/// почти ноль, и частота цикла — в области, где угол ω → 0 уже доказан для
/// больших амплитуд. Доказательство на эту амплитуду не распространяется.
#[test]
fn m_k_042_slow_cycle_at_a_high_threshold() {
    // −ω²(T₂jω + 1) + K·N(T₁jω + 1) = 0: Im N/Re N ≈ ω(T₂ − T₁)
    let law = n(5, &[1.0, 1000.0, 1000.0]);
    for a in [1001.0, 1010.0, 1050.0] {
        let z = law.at(a).unwrap();
        let omega = -z.im / z.re;
        let ch = channel(
            &[&[omega * omega / z.re], &[2.0, 1.0]],
            &[&[1.0, 1.0], &[1.0, 0.0], &[1.0, 0.0]],
            0.0,
        );
        let r = cycles(&ch, &law, search_limit(&ch), &()).unwrap();
        let close = |c: &&Cycle| (c.omega - omega).abs() < 1e-3 * omega;
        let c = r.found.iter().find(close).unwrap_or_else(|| panic!("{a} {omega:e}: {r:?}"));
        assert!((c.amplitude - a).abs() < 1e-3 * a, "{c:?}");
    }
}

/// Реле типа 2 с порогом меньше полосы: ниже порога включения выход берёт знак
/// входа, и N = 4C/(πa). Цикл там есть и находится.
#[test]
fn m_k_041_relay_below_the_band_still_switches() {
    let whole = 4.0 / core::f64::consts::PI;
    for kind in [2, 5, 6] {
        let law = n(kind, &[1.0, 5e-5, 5e-5, 0.0]);
        for a in [1e-6, 7e-5, 1.4e-4] {
            assert!((law.at(a).unwrap().re - whole / a).abs() < 1e-10 / a, "{kind} {a}");
        }
        // (p + 1)³/K: ω = √3, N = 8/K
        let k = 8.0 * 7e-5 / whole;
        let r =
            find(&channel(&[&[k]], &[&[1.0, 3.0, 3.0, 1.0]], 0.0), kind, &[1.0, 5e-5, 5e-5, 0.0]);
        assert!(r.found.iter().any(|c| (c.amplitude - 7e-5).abs() < 1e-15), "{kind}: {r:?}");
    }
}

/// Предел частоты: без запаздываний его нет, с запаздыванием — 10³ рад/с и 10³
/// самых быстрых корней; у равных степеней — тоже.
#[test]
fn m_k_042_search_limit_of_a_delay() {
    let slow = |tau: f64| channel(&[&[1.0]], &[&[1.0, 1.0]], tau);
    assert_eq!(search_limit(&slow(0.0)), f64::MAX);
    // корень 1 рад/с, запас масштаба — два
    assert_eq!(search_limit(&slow(0.3)), 2e3);
    let limit = search_limit(&channel(&[&[1.0]], &[&[1e-3, 1.0]], 0.3));
    assert!((1e6..1e7).contains(&limit), "{limit}");
    assert!(search_limit(&channel(&[&[1.0, 2.0]], &[&[1.0, 1.0]], 0.0)) < 1e5);
}

/// Произведение множителей в точных дробях, младшие степени — первыми.
fn whole(factors: &[&[f64]]) -> Vec<RBig> {
    let mut out = vec![RBig::ONE];
    for f in factors {
        let mut next = vec![RBig::ZERO; out.len() + f.len() - 1];
        for (i, x) in out.iter().enumerate() {
            for (k, y) in f.iter().rev().enumerate() {
                next[i + k] += x * exact(*y);
            }
        }
        out = next;
    }
    out
}

/// Re и Im P(jω)·Q̄(jω): младшая степень ω и коэффициенты от неё.
fn conjugate(p: &[RBig], q: &[RBig]) -> [(usize, Vec<f64>); 2] {
    let mut parts = [0, 1].map(|_| vec![RBig::ZERO; p.len() + q.len() - 1]);
    for (i, x) in p.iter().enumerate() {
        for (k, y) in q.iter().enumerate() {
            let turns = (i as i32 - k as i32).rem_euclid(4) as usize;
            let v = x * y;
            parts[turns % 2][i + k] += if turns >= 2 { -v } else { v };
        }
    }
    parts.map(|c| {
        let first = c.iter().position(|c| !c.is_zero()).unwrap_or(0);
        (first, c[first..].iter().map(|c| c.to_f64().value()).collect())
    })
}

/// Каждое медленное решение найдено, накрыто областью или лежит ниже
/// проверенного диапазона. Решения ищутся отдельно от поиска: D·B̄ и |B|² —
/// многочлены от ω с точными дробными коэффициентами, амплитуда — из мнимой части, частота — по смене знака
/// вещественной. Каналы — с двойным и более интегратором, у которых первая
/// поправка фазы равна нулю точно, почти или с точностью до округления f64
/// (R-5.6b-12; образец — `corn5.py` ревью).
#[test]
fn m_k_042_every_slow_solution_is_covered() {
    let mut seed = 7_u64;
    let mut unit = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as f64 / (1_u64 << 31) as f64
    };
    // случай стоит до 0,2 с в релизе; длинный прогон — PROPTEST_CASES, как у свойств
    let own = if cfg!(debug_assertions) { 16 } else { 40 };
    let long = std::env::var("PROPTEST_CASES").ok().and_then(|n| n.parse().ok());
    let rounds: usize = long.unwrap_or(own);
    let (mut solutions, mut absent) = (0, 0);
    // вещественный закон дёшев: ему — ещё столько же случаев
    for round in 0..2 * rounds {
        let mut log = |a: f64, b: f64| crate::math::exp10(a + (b - a) * unit());
        // Σ постоянных числителя и знаменателя
        let step = |x: f64| (x * 16.0).ceil() / 16.0;
        let (mut p1, mut p2, mut z1) =
            (step(log(-1.0, 0.6)), step(log(-1.0, 0.6)), step(log(-1.0, 0.6)));
        if round % 3 != 0 {
            // недвоичные числа: сумма равна нулю только в пределах округления
            (p1, p2, z1) = (log(-1.0, 0.6), log(-1.0, 0.6), log(-1.0, 0.6));
        }
        if z1 >= p1 + p2 {
            z1 = 0.5 * p1;
        }
        let mut z2 = p1 + p2 - z1;
        if round % 5 == 4 {
            z2 *= 1.0 + log(-14.0, -3.0);
        }
        if round % 7 == 6 {
            z2 *= 1.0 - log(-14.0, -3.0);
        }
        let int: &[f64] = &[1.0, 0.0];
        let k = [log(-4.0, 4.0)];
        let (a, b, c, d) = ([p1, 1.0], [p2, 1.0], [z1, 1.0], [z2, 1.0]);
        let mut den: Vec<&[f64]> = vec![&a, &b, int, int];
        let num: Vec<&[f64]> = vec![&k, &c, &d];
        if round % 4 == 3 {
            den.push(int);
        }
        let ch = channel(&num, &den, 0.0);
        let on = log(-2.0, 3.0);
        let law = match if round < rounds { round % 8 } else { 6 } {
            0 => n(3, &[log(-1.0, 1.0), 0.0]),
            1 => n(3, &[1.0, on]),
            2 => n(4, &[1.0, on]),
            3 => n(5, &[1.0, on, on]),
            4 => n(5, &[1.0, on, on * 1.3]),
            5 => n(6, &[1.0, on, on * 1.3]),
            6 => Describing::classical(&law(3, &[1.0, 0.0])).unwrap(),
            _ => n(11, &[log(-1.0, 1.0), on]),
        };
        // −D/B и нужная амплитуда: Im N(a) = Im(−D/B); невязка вещественных частей
        let far = law.at(1e9 * on).unwrap();
        let square = far.im * (1e9 * on) * (1e9 * on);
        let backlash = law.law().kind() == 11;
        let (d, b) = (whole(&den), whole(&num));
        let ([x, y], [size, _]) = (conjugate(&d, &b), conjugate(&b, &b));
        let at = |omega: f64| -> Option<(f64, f64)> {
            // младшая степень вынесена: при ω = 10⁻²⁰ она вне f64
            let value = |c: &(usize, Vec<f64>)| c.1.iter().rev().fold(0.0, |v, c| v * omega + c);
            let power = |c: &(usize, Vec<f64>)| {
                let k = c.0 as i32 - size.0 as i32;
                (0..k.abs()).fold(1.0, |p, _| if k < 0 { p / omega } else { p * omega })
            };
            let re = -value(&x) / value(&size) * power(&x);
            let im = -value(&y) / value(&size) * power(&y);
            if law.is_real() {
                // N = 4C/(πa) принимает любое положительное значение
                return (re > 0.0).then(|| (im, far.re * 1e9 * on / re));
            }
            let a = if backlash {
                // (4k/π)·σ(1 − σ) = −Im N
                let v = -im * core::f64::consts::PI / (4.0 * law.law().params()[0]);
                if !(1e-9..0.25).contains(&v) {
                    return None;
                }
                on / (1.0 - 2.0 * v / (1.0 + (1.0 - 4.0 * v).sqrt()))
            } else {
                (im / square > 0.0).then(|| (square / im).sqrt())?
            };
            Some((re - law.at(a)?.re, a))
        };
        let r = cycles(&ch, &law, search_limit(&ch), &()).unwrap();
        absent += usize::from(r.verdict() == Verdict::Absent);
        let grid: Vec<f64> =
            (0..=760).map(|i| crate::math::exp10(f64::from(i) / 40.0 - 20.0)).collect();
        for w in grid.windows(2) {
            let (Some(x), Some(y)) = (at(w[0]), at(w[1])) else { continue };
            if x.0 * y.0 >= 0.0 {
                continue;
            }
            let (mut lo, mut hi) = (w[0], w[1]);
            for _ in 0..60 {
                let m = 0.5 * (lo + hi);
                if at(m).is_some_and(|v| v.0 * x.0 > 0.0) { lo = m } else { hi = m }
            }
            let Some((_, a)) = at(lo) else { continue };
            solutions += 1;
            let found = r.found.iter().any(|c| (c.omega - lo).abs() < 1e-6 * lo);
            let within = |x: f64, i: (f64, f64)| i.0 * (1.0 - 1e-6) <= x && x <= i.1 * (1.0 + 1e-6);
            let named = r.unresolved.iter().any(|g| within(lo, g.omega) && within(a, g.amplitude));
            assert!(found || named || lo < r.checked.0, "{round}: ω = {lo:e}, a = {a:e}: {r:?}");
        }
    }
    println!("решений {solutions}, «нет» {absent}");
    assert!(solutions > rounds / 8 && absent > rounds / 20, "{solutions} {absent}");
}
