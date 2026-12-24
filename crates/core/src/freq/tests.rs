//! Контрольные числа М-E-001…М-E-011 и частотной части `k2_analysis.md`.
//! Имя теста начинается с номера блока.

use core::f64::consts::{PI, SQRT_2};

use super::*;
use crate::math::{exp10, ldexp};
use crate::pade::PadeOrder;
use crate::poly::RBig;
use crate::roots::{self, Group};
use crate::{Bounded, Dd, Error, Poly, Tf};

/// Коэффициенты по убыванию степеней.
fn p(c: &[f64]) -> Bounded {
    Bounded::from(&Poly::new(c.to_vec()).unwrap())
}

fn power(c: &[f64], n: usize) -> Vec<Bounded> {
    vec![p(c); n]
}

fn whole(v: &[Bounded]) -> Bounded {
    Bounded::product(&v.iter().collect::<Vec<_>>()).unwrap()
}

fn term(factors: Vec<Bounded>, tau: f64) -> Term {
    Term::new(factors, tau.into()).unwrap()
}

/// num·e^(−τp)/den.
fn delayed(num: &[f64], den: &[f64], tau: f64) -> Channel {
    Channel::new(&[term(vec![p(num)], tau)], &[term(vec![p(den)], 0.0)]).unwrap()
}

fn ratio(num: &[f64], den: &[f64]) -> Channel {
    delayed(num, den, 0.0)
}

fn factored(num: Vec<Bounded>, den: Vec<Bounded>) -> Channel {
    Channel::new(&[term(num, 0.0)], &[term(den, 0.0)]).unwrap()
}

/// Σ kᵢ·e^(−τᵢp).
fn sum(parts: &[(f64, f64)]) -> Channel {
    let num: Vec<Term> = parts.iter().map(|&(k, tau)| term(vec![p(&[k])], tau)).collect();
    Channel::new(&num, &[term(vec![p(&[1.0])], 0.0)]).unwrap()
}

fn track(ch: &Channel, to: f64) -> Phase<'_> {
    Phase::track(ch, to, &()).unwrap()
}

fn degrees(ch: &Channel, omega: f64) -> f64 {
    let v = track(ch, omega).at(&ch.at(omega).unwrap());
    assert_eq!(v.trust, Trust::Reliable, "{omega}");
    v.degrees.unwrap()
}

fn table(ch: &Channel) -> FrequencyTable {
    frequency_table(&track(ch, 100.0), Range::TABLE, &()).unwrap()
}

fn panel(ch: &Channel) -> Margins {
    margins(&track(ch, 1e4), Range::PANEL, &()).unwrap()
}

#[track_caller]
fn near(got: f64, want: f64, digits: f64) {
    let ok = (got - want).abs() <= digits * want.abs().max(1e-300);
    assert!(ok, "{got} ≠ {want}");
}

/// Контрольное число с 11–12 знаками.
const PRINTED: f64 = 1e-11;

#[test]
fn m_e_001_channels_and_common_p() {
    // M = 2/(1 + p) и Φ = 2/(3 + p) при ω = 1
    let m = ratio(&[2.0], &[1.0, 1.0]).at(1.0).unwrap();
    assert_eq!(m.nyquist(), Ok(Complex::new(1.0, -1.0)));
    near(ratio(&[2.0], &[1.0, 3.0]).at(1.0).unwrap().modulus().unwrap(), 0.632_455_532_034, 1e-12);
    // p/[p(p + 1)]: предел в нуле 1
    let c = ratio(&[1.0, 0.0], &[1.0, 1.0, 0.0]);
    assert_eq!((c.order_at_zero(), c.limit_at_zero()), (0, Ok(Limit::Finite(1.0))));
    assert_eq!(c.at(0.0).unwrap().nyquist(), Ok(Complex::new(1.0, 0.0)));
    assert_eq!(degrees(&c, 0.0), 0.0);
    // Нулевые каналы
    let one = [term(vec![p(&[1.0])], 0.0)];
    let zero = [term(vec![p(&[0.0])], 0.0)];
    assert_eq!(Channel::new(&zero, &one).unwrap_err(), Error::ZeroChannel);
    assert_eq!(Channel::new(&one, &zero).unwrap_err(), Error::DivisionByZero);
    // Слагаемые с одинаковым временем складываются
    let pair = [term(vec![p(&[1.0, 0.0])], 1.0), term(vec![p(&[-1.0, 0.0])], 1.0)];
    assert_eq!(Channel::new(&pair, &one).unwrap_err(), Error::ZeroChannel);
    // с разным — остаются, хотя при ω = 2π сумма равна нулю
    assert_eq!(sum(&[(1.0, 1.0), (-1.0, 0.0)]).order_at_zero(), 1);
}

#[test]
fn m_e_001_origin_of_a_sum_with_delays() {
    // 1 − e^(−2p) = 2p − 2p² + …: ноль первого порядка
    let c = sum(&[(1.0, 0.0), (-1.0, 2.0)]);
    assert_eq!((c.order_at_zero(), c.limit_at_zero()), (1, Ok(Limit::Zero)));
    assert_eq!(track(&c, 1.0).start(), 90.0);
    // |1 − e^(−2jω)| = 2 sin ω, фаза 90° − ω
    near(c.at(0.3).unwrap().modulus().unwrap(), 2.0 * crate::math::sin(0.3), 1e-15);
    near(degrees(&c, 0.3), 90.0 - 0.3 * 180.0 / PI, 1e-15);
    // Шум свободного члена 0,1 + 0,2 − 0,3 — точный ноль и у самого начала
    let num =
        [term(vec![p(&[1.0, 0.1])], 0.0), term(vec![p(&[0.2])], 0.0), term(vec![p(&[-0.3])], 0.5)];
    let c = Channel::new(&num, &[term(vec![p(&[1.0])], 0.0)]).unwrap();
    assert_eq!(c.order_at_zero(), 1);
    // p + 0,3(1 − e^(−p/2)) ≈ 1,15p
    near(c.at(1e-12).unwrap().modulus().unwrap(), 1.15e-12, 1e-11);
    // То же у коэффициента при p: 0,3p + p² − 0,1p·e^(−2p) − 0,2p·e^(−5p)
    // ведёт себя как 2,2p²
    let num = [
        term(vec![p(&[1.0, 0.3, 0.0])], 0.0),
        term(vec![p(&[-0.1, 0.0])], 2.0),
        term(vec![p(&[-0.2, 0.0])], 5.0),
    ];
    let c = Channel::new(&num, &[term(vec![p(&[1.0])], 0.0)]).unwrap();
    assert_eq!((c.order_at_zero(), track(&c, 1.0).start()), (2, -180.0));
    near(c.lead().unwrap().to_complex().unwrap().re, 2.2, 1e-15);
    near(c.at(1e-12).unwrap().modulus().unwrap(), 2.2e-24, 1e-11);
    near(degrees(&c, 1e-12), -180.0, 1e-10);
}

#[test]
fn m_e_002_scaled_horner() {
    // [(p + 1)/(p + 2)]⁶⁰ при ω = 10⁴: квадраты модулей вне f64
    let (a, b) = (power(&[1.0, 1.0], 60), power(&[1.0, 2.0], 60));
    let z = factored(a.clone(), b.clone()).at(1e4).unwrap().nyquist().unwrap();
    near(z.re, 0.999_981_100_071_5, 1e-13);
    near(z.im, 0.005_999_958_460_102, 1e-12);
    // то же раскрытыми многочленами
    let w = factored(vec![whole(&a)], vec![whole(&b)]).at(1e4).unwrap().nyquist().unwrap();
    assert!((w - z).abs() < 1e-15, "{w:?} {z:?}");
    let c = ratio(&[1.0], &[1.0, 1.0]);
    assert_eq!(c.at(f64::NAN), Err(Error::NotFinite));
    assert_eq!(c.at(-1.0), Err(Error::OutOfDomain));
    assert_eq!(Term::new(vec![], Dd::from(f64::INFINITY)), Err(Error::NotFinite));
    assert_eq!(Term::new(power(&[1.0, 1.0], MAX_ORDER + 1), Dd::ZERO), Err(Error::DegreeTooHigh));
}

#[test]
fn m_e_002_value_below_the_noise() {
    // (p² + 0,1p + 1)ⁿ раскрыт: при ω = 1 от мажоранты остаётся (1/21)ⁿ
    let c = |n: usize| {
        let den = whole(&power(&[1.0, 0.1, 1.0], n));
        Channel::from_ratio(&p(&[1.0]), &den).unwrap()
    };
    // n = 4: B_P/|P| = 21⁴, верных цифр с запасом
    let q = c(4).at(1.0).unwrap();
    near(q.modulus().unwrap(), 1e4, 1e-15);
    near(q.error(), 8.0 * 9.0 * crate::U_DD * (1.0 + 194_481.0), 0.1);
    assert_eq!(q.modulus_trust(), Trust::Reliable);
    // n = 20: ещё число, но с пометкой
    let q = c(20).at(1.0).unwrap();
    near(q.modulus().unwrap(), 1e20, 0.1);
    assert_eq!((q.modulus_trust(), q.phase_trust()), (Trust::Unreliable, Trust::Unreliable));
    // n = 30: значение ниже шума, а нуля на оси нет — причина, а не полюс
    let ch = c(30);
    let q = ch.at(1.0).unwrap();
    assert_eq!((q.code(), q.value()), (1, Err(PointCode::Undetermined)));
    let f = track(&ch, 10.0);
    assert_eq!(f.at(&q).degrees, Err(PointCode::Undetermined));
    let gap = f.gap(10.0).unwrap();
    assert!(gap.from > 0.8 && gap.from < 1.0, "{gap:?}");
    assert_eq!(f.at(&ch.at(5.0).unwrap()).trust, Trust::Unreliable);
    // то же сомножителями — без потерь
    let ch = factored(vec![p(&[1.0])], power(&[1.0, 0.1, 1.0], 30));
    near(ch.at(1.0).unwrap().level().unwrap(), 600.0, 1e-14);
    near(degrees(&ch, 1.0), -2700.0, 1e-14);
}

#[test]
fn m_e_003_exact_delay_and_pade() {
    // Разность фаз Паде 4 и точной задержки при ωτ = 1
    let w = Tf::new(p(&[1.0]).poly(), p(&[1.0]).poly(), 1.0).unwrap();
    let exact = Channel::from_tf(&w).unwrap();
    let (n, d) = w.with_pade(PadeOrder::P4).unwrap();
    let pade = Channel::from_ratio(&n, &d).unwrap();
    near(degrees(&pade, 1.0) - degrees(&exact, 1.0), 0.000_002_190_476_767, 1e-7);
    // Местная связь: W = 1/(1 + p), G = W·e^(−πp/2), R = H = 1, ω = 1
    let half = PI / 2.0;
    let d = p(&[1.0, 1.0]);
    let square = || term(vec![d.clone(), d.clone()], 0.0);
    let (plain, late) = (term(vec![d.clone()], 0.0), term(vec![d.clone()], half));
    let h = Channel::new(core::slice::from_ref(&plain), &[square(), late.clone()]).unwrap();
    let x = Channel::new(&[plain.clone(), late], &[square()]).unwrap();
    let at = |c: &Channel| c.at(1.0).unwrap().nyquist().unwrap();
    assert!((at(&h) - Complex::new(1.0, 0.0)).abs() < 4e-16);
    assert!((at(&x) - Complex::new(0.0, -1.0)).abs() < 4e-16);
    // Без задержки |M_x| = √2
    let x = Channel::new(&[plain.clone(), plain], &[square()]).unwrap();
    near(x.at(1.0).unwrap().modulus().unwrap(), SQRT_2, 1e-15);
}

#[test]
fn m_e_003_trust_of_modulus() {
    // (1 + e^(−2¹²⁰p))/(1 + p): недостоверны фаза и модуль
    let num = [term(vec![p(&[1.0])], 0.0), term(vec![p(&[1.0])], ldexp(1.0, 120))];
    let c = Channel::new(&num, &[term(vec![p(&[1.0, 1.0])], 0.0)]).unwrap();
    let q = c.at(1.0).unwrap();
    assert_eq!((q.phase_trust(), q.modulus_trust()), (Trust::Unreliable, Trust::Unreliable));
    let m = panel(&c);
    assert_eq!(m.cut.found, Found::None(Absence::Untrusted));
    assert_eq!(m.critical.found, Found::None(Absence::Untrusted));
    // общая задержка на модуль не влияет
    let q = delayed(&[2.0], &[1.0, 1.0], ldexp(1.0, 70)).at(1.0).unwrap();
    assert_eq!((q.phase_trust(), q.modulus_trust()), (Trust::Unreliable, Trust::Reliable));
    near(q.modulus().unwrap(), SQRT_2, 1e-15);
    // переполнение ωτ
    let q = delayed(&[2.0], &[1.0, 1.0], 1e300).at(1e10).unwrap();
    assert_eq!(q.value(), Err(PointCode::DelayOverflow));
    assert_eq!(q.level(), Err(PointCode::DelayOverflow));
}

#[test]
fn m_e_004_coordinates_and_level() {
    let c = ratio(&[2.0], &[1.0, 1.0]);
    let q = c.at(2.0).unwrap();
    let (n, v) = (q.nyquist().unwrap(), q.popov().unwrap());
    near(n.re, 0.4, 1e-15);
    near(n.im, -0.8, 1e-15);
    near(v.im, -1.6, 1e-15);
    near(c.at(1.0).unwrap().level().unwrap(), 3.010_299_956_64, 1e-12);
    // Около 0 дБ: |M| − 1 = 2⁻⁴⁰ не теряется
    let k = 1.0 + ldexp(1.0, -40);
    let l = ratio(&[k], &[1.0]).at(1.0).unwrap().level().unwrap();
    near(l, 20.0 / LN_10 * (ldexp(1.0, -40) - ldexp(1.0, -81)), 1e-15);
    // и тогда, когда модуль — не точное f64: |(j + a)/(j + 1)|² − 1 = (a² − 1)/2
    let a = 1.0 + ldexp(1.0, -30);
    let l = ratio(&[1.0, a], &[1.0, 1.0]).at(1.0).unwrap().level().unwrap();
    near(l, 10.0 / LN_10 * log1p(ldexp(1.0, -30) + ldexp(1.0, -61)), 1e-15);
    // Модуль вне f64, уровень есть: 1/p²⁰ при ω = 10⁻²⁰
    let c = factored(vec![p(&[1.0])], power(&[1.0, 0.0], 20));
    let q = c.at(1e-20).unwrap();
    assert_eq!((q.code(), q.modulus()), (0, Err(PointCode::Overflow)));
    assert_eq!(q.nyquist(), Err(PointCode::Overflow));
    near(q.level().unwrap(), 8000.0, 1e-15);
    assert_eq!(degrees(&c, 1e-20), 0.0);
}

#[test]
fn m_e_005_branch_of_the_phase() {
    let c = ratio(&[1.0, 1.0], &[1.0, -1.0]);
    assert_eq!(track(&c, 1.0).start(), -180.0);
    near(degrees(&c, 2.0), -53.130_102_354_2, PRINTED);
    let c = factored(vec![p(&[1.0])], power(&[1.0, 1.0], 3));
    near(degrees(&c, 3f64.sqrt()), -180.0, 1e-15);
    // Полюс на оси: 0° слева, −180° справа, в самой точке фазы нет
    let c = ratio(&[1.0], &[1.0, 0.0, 1.0]);
    assert_eq!(degrees(&c, 1.0 - 1e-9), 0.0);
    assert_eq!(degrees(&c, 1.0 + 1e-9), -180.0);
    let f = track(&c, 2.0);
    assert_eq!(f.at(&c.at(1.0).unwrap()).degrees, Err(PointCode::Pole));
    assert_eq!(f.axis_points(), [AxisPoint { omega: 1.0, zeros: 0, poles: 1 }]);
    // Опоры ЛФЧХ и панели: DISCREPANCIES.md, §5(а)
    for (num, den, start, shift) in [
        (1.0, &[1.0, 1.0][..], 0.0, 0.0),
        (-1.0, &[1.0, 1.0], -180.0, 0.0),
        (-1.0, &[1.0, 1.0, 0.0], 90.0, -360.0),
        (-1.0, &[1.0, 1.0, 0.0, 0.0], 0.0, -360.0),
        (1.0, &[1.0, 1.0, 0.0, 0.0, 0.0], 90.0, -360.0),
    ] {
        let c = ratio(&[num], den);
        let f = track(&c, 1.0);
        assert_eq!((f.start(), f.panel_shift()), (start, shift), "{num} {den:?}");
        assert!((degrees(&c, 1e-9) - start).abs() < 1e-6);
    }
}

fn circle(re: f64, im: f64, radius: f64) -> Group {
    Group {
        center: Complex::new(re, im),
        center_error: radius,
        radius,
        multiplicity: 1,
        sensitivity: radius,
        doubtful: false,
    }
}

fn root(re: f64, im: f64) -> Group {
    circle(re, im, if re == 0.0 { 0.0 } else { 1e-15 })
}

#[test]
fn m_e_005_roots_and_track_agree() {
    // (p² − 0,2p + 4)(p + 3)/[p(p² + 9)(p² + 0,1p + 1)(p − 5)]·e^(−0,7p)
    let num = vec![p(&[1.0, -0.2, 4.0]), p(&[1.0, 3.0])];
    let den = vec![p(&[1.0, 0.0]), p(&[1.0, 0.0, 9.0]), p(&[1.0, 0.1, 1.0]), p(&[1.0, -5.0])];
    let c = Channel::new(&[term(num, 0.7)], &[term(den, 0.0)]).unwrap();
    let pair = |a: f64, b: f64| {
        let d = (b - a * a / 4.0).sqrt();
        vec![root(-a / 2.0, d), root(-a / 2.0, -d)]
    };
    let zeros = [pair(-0.2, 4.0), vec![root(-3.0, 0.0)]].concat();
    let axis = vec![root(0.0, 3.0), root(0.0, -3.0), root(0.0, 0.0)];
    let poles = [axis, pair(0.1, 1.0), vec![root(5.0, 0.0)]].concat();
    let by_roots = Phase::from_groups(&c, &zeros, &poles).unwrap();
    let by_track = track(&c, 100.0);
    assert_eq!(by_roots.start(), by_track.start());
    for i in 0..400 {
        let q = c.at(exp10(-2.0 + 0.01 * f64::from(i))).unwrap();
        let (a, b) = (by_roots.at(&q), by_track.at(&q));
        assert_eq!((a, a.trust), (b, Trust::Reliable), "{}", q.omega());
    }
    let ends: Vec<f64> = by_roots.axis_points().iter().map(|a| a.omega).collect();
    assert_eq!(ends, [3.0]);
    // Не тот счёт корней; сторона оси неизвестна; разные задержки
    assert!(Phase::from_groups(&c, &zeros[1..], &poles).is_none());
    let vague = [root(1e-16, 2.0), root(1e-16, -2.0), root(-3.0, 0.0)];
    assert!(Phase::from_groups(&c, &vague, &poles).is_none());
    assert!(Phase::from_groups(&sum(&[(1.0, 0.0), (1.0, 1.0)]), &[], &[]).is_none());
    // Неверный корень: сумма углов не сходится со значением — пометка
    let wrong = [pair(-0.2, 4.0), vec![root(-2.0, 0.0)]].concat();
    let f = Phase::from_groups(&c, &wrong, &poles).unwrap();
    assert_eq!(f.at(&c.at(3.5).unwrap()).trust, Trust::Unreliable);
}

#[test]
fn m_e_006_full_turns_of_a_delay() {
    // e^(−2πp): десять оборотов до ω = 10, главный угол на концах — ноль
    near(degrees(&delayed(&[1.0], &[1.0], 2.0 * PI), 10.0), -3600.0, 1e-15);
    // 1 + 2e^(−5p) обходит начало с каждым оборотом: к ω = 8π их двадцать
    near(degrees(&sum(&[(1.0, 0.0), (2.0, 5.0)]), 8.0 * PI), -7200.0, 1e-13);
    // 2 + e^(−5p) начало не обходит
    let c = sum(&[(2.0, 0.0), (1.0, 5.0)]);
    assert!(degrees(&c, 8.0 * PI).abs() < 1e-12);
    // Ответ не зависит от конца пути и от порядка запросов
    let (long, short) = (track(&c, 100.0), track(&c, 7.0));
    for w in [6.9, 0.01, 3.3] {
        let q = c.at(w).unwrap();
        assert_eq!(long.at(&q), short.at(&q));
    }
}

/// Задержка, которая начала координат не достаёт, бюджет не тратит: на
/// (0; 10⁴] её набег — 10⁵ рад.
#[test]
fn m_e_006_weak_delay_costs_nothing() {
    let den = [term(vec![p(&[1.0, 0.5])], 0.0), term(vec![p(&[1.0])], 10.0)];
    let c = Channel::new(&[term(vec![p(&[1.0])], 0.0)], &den).unwrap();
    let f = track(&c, 1e4);
    assert_eq!(f.gap(1e4), None);
    let m = panel(&c);
    assert!(m.cut.is_complete() && m.critical.is_complete());
    let top = peak(&c, 1e4, &()).unwrap();
    assert_eq!((top.gaps.as_slice(), top.value().unwrap().place), (&[][..], PeakPlace::Inside));
}

/// Отсев участков по фазе: если он говорит «уровня нет», его нет ни в одной
/// точке участка. И он работает: на медленных участках отсеивает.
#[test]
fn m_e_011_skipped_intervals_have_no_level() {
    let num = [term(vec![p(&[1.0])], 3.8), term(vec![p(&[0.3, 4.2])], 2.6)];
    let sums = Channel::new(&num, &[term(vec![p(&[1.0, 2.0])], 0.0)]).unwrap();
    // слагаемое, известное лишь границей, отклоняет вектор на 60°
    let num = [term(vec![p(&[0.87])], 8.0), term(vec![p(&[1.0])], 1.2)];
    let wide = Channel::new(&num, &[term(vec![p(&[1.0])], 0.0)]).unwrap();
    let mut skipped = 0;
    for c in [delayed(&[3.0], &[1.0, 1.0], 5.0), sums, wide] {
        let f = track(&c, 100.0);
        for wanted in [180.0, -180.0, -540.0, -5220.0] {
            for i in 0..300 {
                let a = 0.05 + 0.1 * f64::from(i);
                for width in [0.05, 0.2, 0.7, 1.3] {
                    let b = a + width;
                    if !f.misses(a, b, &|t| t == wanted) {
                        continue;
                    }
                    skipped += 1;
                    for k in 0..=12 {
                        let w = a + width * f64::from(k) / 12.0;
                        let at = |w: f64| f.at(&c.at(w).unwrap()).degrees.unwrap();
                        let (d, e) = (at(w), at(a));
                        let between = (d - wanted) * (e - wanted) <= 0.0;
                        assert!(!between, "[{a}; {b}] {wanted}: {e} → {d}");
                    }
                }
            }
        }
    }
    assert!(skipped > 1000, "{skipped}");
}

#[test]
fn m_e_006_budget_is_reported() {
    // 1 + 0,999e^(−τp) проходит вплотную к нулю на каждом обороте
    let c = sum(&[(1.0, 0.0), (0.999, 1e6)]);
    let f = track(&c, 100.0);
    let gap = f.gap(100.0).unwrap();
    assert_eq!((gap.to, gap.cause), (100.0, Cause::Unresolved));
    assert!(gap.from > 0.0 && gap.from < 100.0, "{gap:?}");
    let v = f.at(&c.at(100.0).unwrap());
    assert_eq!((v.trust, v.degrees.is_ok()), (Trust::Unreliable, true));
    assert_eq!(f.at(&c.at(gap.from / 2.0).unwrap()).trust, Trust::Reliable);
    // отмена
    let stop = core::sync::atomic::AtomicBool::new(true);
    assert_eq!(Phase::track(&c, 1.0, &stop).unwrap_err(), Error::Cancelled);
    assert_eq!(Phase::track(&c, f64::NAN, &()).unwrap_err(), Error::NotFinite);
}

#[test]
fn m_e_007_grids_and_curves() {
    let g = bode_grid(2).unwrap();
    assert_eq!((g.len(), g[0], g[400], g[800]), (801, 0.01, 1.0, 100.0));
    assert_eq!((bode_grid(1).unwrap()[800], bode_grid(3).unwrap()[0]), (10.0, 0.1));
    assert_eq!((bode_grid(0), bode_grid(4)), (Err(Error::OutOfDomain), Err(Error::OutOfDomain)));
    let m = magnitude_grid(5.0).unwrap();
    assert_eq!((m[0], m[200]), (0.01, 1.0));
    assert!(m[m.len() - 2] <= 5.0 && m[m.len() - 1] > 5.0);
    // край в самом узле: нужен и он, и соседний
    let m1 = magnitude_grid(1.0).unwrap();
    assert_eq!((m1.len(), m1[200]), (202, 1.0));
    assert_eq!(magnitude_grid(1e6).unwrap().len(), 802);
    assert_eq!(magnitude_grid(1.1e6), Err(Error::OutOfDomain));
    assert_eq!(magnitude_grid(0.0), Err(Error::OutOfDomain));
    assert_eq!(magnitude_grid(f64::NAN), Err(Error::NotFinite));

    let c = ratio(&[1.0], &[1.0, 0.0, 1.0]);
    let f = track(&c, 100.0);
    let b = bode(&f, &g, &()).unwrap();
    assert!(b.complete && b.points.len() == 801);
    let pole = &b.points[400];
    assert_eq!((pole.level, pole.phase.degrees), (Err(PointCode::Pole), Err(PointCode::Pole)));
    assert_eq!(b.points.iter().filter(|p| p.level.is_err()).count(), 1);
    assert_eq!(magnitude(&c, &m, &()).unwrap().points[200].value, Err(PointCode::Pole));
    assert_eq!(magnitude(&c, &[-1.0], &()).unwrap_err(), Error::OutOfDomain);
    let stop = core::sync::atomic::AtomicBool::new(true);
    let b = bode(&f, &g, &stop).unwrap();
    assert!(!b.complete && b.points.is_empty());
}

const FIELD: Field = Field { x: (-3.0, 2.0), y: (-2.0, 3.0), pixel: (0.01, 0.01) };

fn draw(c: &Channel, popov: bool, marks: &[f64]) -> Nyquist {
    let axis = track(c, 1e4).axis_points();
    nyquist(c, popov, 0.01, &FIELD, marks, &axis, &()).unwrap()
}

#[test]
fn m_e_007_nyquist_steps() {
    // Через полюс линия не идёт; ноль и полюс — узлы
    let c = ratio(&[1.0, 0.0, 4.0], &[1.0, 1.0, 1.0, 1.0]);
    let r = draw(&c, false, &[]);
    assert_eq!((r.points[0].omega, r.points.last().unwrap().omega), (1e-4, 1e4));
    let at = |w: f64| r.points.iter().position(|q| q.omega == w).unwrap();
    let i = at(1.0);
    assert_eq!(r.points[i].at, Err(PointCode::Pole));
    assert!(!r.points[i].joined && !r.points[i + 1].joined);
    assert_eq!(r.points[at(2.0)].at, Ok(Complex::ZERO));
    assert!(r.points.windows(2).all(|w| w[0].omega < w[1].omega));
    assert!(r.complete && r.truncated.is_none());
    // Разрыв — ровно там, где скачок хотя бы по одной оси не меньше половины
    // поля. Поля разные: у первого рвёт ось x, у второго — ось y
    let narrow = Field { x: (0.0, 0.2), ..FIELD };
    let low = Field { y: (0.0, 0.2), ..FIELD };
    for f in [FIELD, narrow, low] {
        let r = nyquist(&c, false, 0.1, &f, &[], &[], &()).unwrap();
        let mut broken = 0;
        for w in r.points.windows(2) {
            let jump = match (w[0].at, w[1].at) {
                (Ok(a), Ok(b)) => {
                    (a.re - b.re).abs() >= 0.5 * (f.x.1 - f.x.0)
                        || (a.im - b.im).abs() >= 0.5 * (f.y.1 - f.y.0)
                }
                _ => true,
            };
            assert_eq!(w[1].joined, !jump, "{f:?} {w:?}");
            broken += usize::from(jump);
        }
        assert!(broken > 0 && broken < r.points.len() / 2, "{f:?} {broken}");
    }
    // Шаг: удваивается, если пиксель тот же; делится, если сдвиг больше одного
    let c2 = ratio(&[2.0], &[1.0, 1.0]);
    let r = nyquist(&c2, false, 0.05, &FIELD, &[], &[], &()).unwrap();
    let pixel = |w: f64| {
        let z = c2.at(w).unwrap().nyquist().unwrap();
        (((z.re + 3.0) / 0.01).floor(), ((z.im + 2.0) / 0.01).floor())
    };
    let (mut x, mut h, mut want) = (-4.0, 0.1, vec![1e-4]);
    while x < 4.0 {
        let next = f64::min(x + h, 4.0);
        let (a, b) = (pixel(exp10(x)), pixel(exp10(next)));
        if a == b {
            h *= 2.0;
        } else if (a.0 - b.0).abs() > 1.0 || (a.1 - b.1).abs() > 1.0 {
            h /= 2.0;
        }
        h = h.clamp(0.05 / 16.0, 0.1);
        x = next;
        want.push(exp10(x));
    }
    assert_eq!(r.points.iter().map(|q| q.omega).collect::<Vec<_>>(), want);
    assert!(want.len() > 300, "{}", want.len());
    // Оборот задержки не заменяется хордой: не больше 0,2 рад на отрезок
    let r = nyquist(&delayed(&[1.0], &[1.0], 1.0), false, 0.1, &FIELD, &[], &[], &()).unwrap();
    assert!(r.points.windows(2).all(|w| w[1].omega - w[0].omega <= 0.2 + 1e-9));
    // Вектор короче половины пикселя не делится: оборота не видно. Пиксель
    // здесь не квадратный: 0,01 × 0,04
    let wide = Field { pixel: (0.01, 0.04), ..FIELD };
    let count = |k: f64| {
        let c = delayed(&[k], &[1.0], 1.0);
        nyquist(&c, false, 0.1, &wide, &[], &[], &()).unwrap().points.len()
    };
    // без деления — только узлы шага, с делением — 10⁴/0,2 отрезков
    assert!(count(0.004) < 1400, "{}", count(0.004));
    for k in [0.006, 0.021, 1.0] {
        assert!((50_000..52_000).contains(&count(k)), "{k} {}", count(k));
    }
    let c = delayed(&[1.0], &[1.0], 1e4);
    let r = nyquist(&c, false, 0.1, &FIELD, &[], &[], &()).unwrap();
    assert!(r.truncated.is_some_and(|w| w < 1e4) && r.points.len() <= 100_000);
    // R-5.5-7: отметки правее усечённой кривой — отдельные точки
    let marks = [0.01, 1.0, 100.0, 2000.0];
    let r = nyquist(&c, false, 0.1, &FIELD, &marks, &[], &()).unwrap();
    let end = r.truncated.unwrap();
    assert!(end > 1.0 && end < 100.0 && r.complete, "{end}");
    for (i, w) in marks.iter().enumerate() {
        let q: Vec<_> = r.points.iter().filter(|q| q.mark == Some(i)).collect();
        assert_eq!((q.len(), q[0].omega), (1, *w));
        assert!(q[0].omega < end || !q[0].joined);
        assert_eq!(q[0].at, c.at(*w).unwrap().nyquist());
    }
    // Проверки входа и отмена
    let bad = [
        Field { pixel: (0.0, 0.01), ..FIELD },
        Field { pixel: (0.01, f64::NAN), ..FIELD },
        Field { x: (1.0, 1.0), ..FIELD },
        Field { y: (0.0, f64::INFINITY), ..FIELD },
    ];
    for (f, marks, step) in [
        (&bad[0], &[][..], 0.01),
        (&bad[1], &[], 0.01),
        (&bad[2], &[], 0.01),
        (&bad[3], &[], 0.01),
        (&FIELD, &[], 1.5),
        (&FIELD, &[2.0, 1.0], 0.01),
        (&FIELD, &[0.0], 0.01),
        (&FIELD, &[], 0.0),
    ] {
        assert_eq!(nyquist(&c, false, step, f, marks, &[], &()).unwrap_err(), Error::OutOfDomain);
    }
    let stop = core::sync::atomic::AtomicBool::new(true);
    let r = nyquist(&c, false, 0.01, &FIELD, &[], &[], &stop).unwrap();
    assert!(!r.complete && r.points.len() == 1);
}

fn rational(n: i64, d: i64) -> RBig {
    RBig::from(n) / RBig::from(d)
}

#[test]
fn m_e_008_mark_series() {
    let marks = |a, b, h| mark_series(&a, &b, &h).unwrap();
    assert_eq!(marks(rational(1, 4), rational(1, 1), rational(1, 4)), [0.25, 0.5, 0.75, 1.0]);
    // Ноль заменяется на 10⁻⁶ (ОМ-E-7), остальные частоты не сдвигаются. UC-02
    let zero = marks(rational(0, 1), rational(3, 2), rational(1, 4));
    assert_eq!(zero, [1e-6, 0.25, 0.5, 0.75, 1.0, 1.25, 1.5]);
    // Число интервалов — от введённых границ: q = 3,5 → 4, как у сетки по A
    let zero = marks(rational(0, 1), rational(35, 100), rational(1, 10));
    assert_eq!(zero, [1e-6, 0.1, 0.2, 0.3, 0.4]);
    // Отрицательное начало — ноль; одна отметка в нуле
    assert_eq!(marks(rational(-1, 1), rational(1, 1), rational(1, 2)), [1e-6, 0.5, 1.0]);
    assert_eq!(marks(rational(0, 1), rational(0, 1), rational(1, 1)), [1e-6]);
    // Мельче 10⁻⁶ отметок нет, и ряд возрастает
    let tiny = marks(rational(0, 1), rational(3, 1_000_000), rational(1, 2_000_000));
    assert_eq!(tiny, [1e-6, 1.5e-6, 2e-6, 2.5e-6, 3e-6]);
    // q = 3,5 — к чётному; третья отметка — f64(0,3)
    let five = marks(rational(1, 10), rational(45, 100), rational(1, 10));
    assert_eq!(five, [0.1, 0.2, 0.3, 0.4, 0.5]);
    let to = rational(10_000, 1) + rational(349_999_999_999, 1_000_000_000_000);
    assert_eq!(marks(rational(10_000, 1), to, rational(1, 10)).len(), 4);
    let big = 1_000_000_000_000_000;
    assert_eq!(marks(rational(big, 1), rational(big + 7, 1), rational(11, 4)).len(), 4);
    // Половина к чётному вниз: q = 2,5 → 2
    assert_eq!(marks(rational(1, 1), rational(7, 2), rational(1, 1)), [1.0, 2.0, 3.0]);
    // Убывающий ряд, нулевой шаг, предел
    let down = marks(rational(1, 1), rational(1, 4), rational(-1, 4));
    assert_eq!(down, [0.25, 0.5, 0.75, 1.0]);
    assert_eq!(marks(rational(2, 1), rational(9, 1), rational(0, 1)), [2.0]);
    let most = marks(rational(1, 1), rational(100_000, 1), rational(1, 1));
    assert_eq!(most.len(), MARK_LIMIT + 1);
    let huge = RBig::from(10_u8).pow(400);
    assert_eq!(mark_series(&huge, &huge, &RBig::ONE), Err(Error::RangeHigh));
}

#[test]
fn m_e_008_marks_on_the_curve_and_cursor() {
    let c = ratio(&[2.0], &[1.0, 1.0]);
    let marks = [1e-6, 0.25, 1.0, 1e5];
    for popov in [false, true] {
        let r = draw(&c, popov, &marks);
        for (i, w) in marks.iter().enumerate() {
            let q = r.points.iter().find(|q| q.mark == Some(i)).unwrap();
            let want = c.at(*w).unwrap();
            assert_eq!(q.omega, *w);
            assert_eq!(q.at, if popov { want.popov() } else { want.nyquist() });
        }
        assert_eq!(r.points.iter().filter(|q| q.mark.is_some()).count(), 4);
        assert_eq!(r.points.iter().filter(|q| q.omega == 1.0).count(), 1);
    }
    let (omega, level, phase) = bode_cursor(0.75, 0.6, 2, 1, 5);
    near(omega, 10.0, 1e-15);
    near(level, 10.0, 1e-15);
    near(phase, -270.0, 1e-15);
    near(exp10(level / 20.0), 3.162_277_660_168, 1e-12);
    let (outer, inner) = semicircle_tick(60.0);
    near(outer.re, -0.5, 1e-15);
    near(outer.im, 0.866_025_403_784, 1e-12);
    near(inner.abs(), 0.9, 1e-15);
}

fn axis(ch: &Channel, line: AxisLine) -> Crossings {
    let r = crossings(&track(ch, 1e4), Range::PANEL, line, &()).unwrap();
    assert_eq!(r.gaps, [], "{line:?}");
    r
}

#[test]
fn m_e_009_axis_crossings() {
    let c = factored(vec![p(&[1.0])], power(&[1.0, 1.0], 3));
    let r = axis(&c, AxisLine::Real);
    assert_eq!(r.points.len(), 1);
    near(r.points[0].omega, 3f64.sqrt(), 1e-15);
    near(r.points[0].value, -0.125, 1e-15);
    assert!(!r.points[0].touch);
    let c = factored(vec![p(&[1.0])], power(&[1.0, 1.0], 2));
    let r = axis(&c, AxisLine::Imaginary);
    assert_eq!(r.points, [Crossing { omega: 1.0, value: -0.5, touch: false }]);
    assert_eq!(axis(&c, AxisLine::Real).points, []);
    // M = 0 лежит на обеих осях
    let c = factored(vec![p(&[1.0, 0.0, 1.0])], power(&[1.0, 1.0], 3));
    for line in [AxisLine::Real, AxisLine::Imaginary] {
        let r = axis(&c, line);
        assert_eq!(r.points.iter().find(|q| q.omega == 1.0).unwrap().value, 0.0);
    }
    // АФХ целиком на оси: 1/(p² + 1) — на Re, 1/p — на Im
    let r = axis(&ratio(&[1.0], &[1.0, 0.0, 1.0]), AxisLine::Real);
    assert_eq!((r.coincidence, r.points.len()), (Some((1e-4, 1e4)), 0));
    let r = axis(&ratio(&[1.0], &[1.0, 0.0]), AxisLine::Imaginary);
    assert_eq!(r.coincidence, Some((1e-4, 1e4)));
}

/// (a + b)p/(p + √ab)², a = 1,002, b = 1,008.
fn two_cuts() -> Channel {
    let (a, b) = (Dd::from(1.002), Dd::from(1.008));
    let product = a * b;
    let x = Dd::from(product.to_f64().sqrt());
    let s = x + (product - x * x) / (x + x);
    let den: Bounded = Poly::new(vec![Dd::ONE, s + s, product]).unwrap().into();
    let num: Bounded = Poly::new(vec![a + b, Dd::ZERO]).unwrap().into();
    Channel::from_ratio(&num, &den).unwrap()
}

#[test]
fn m_e_010_touch_and_close_pair() {
    // 2p/(1 + p)²: касание при ω = 1
    let touch = ratio(&[2.0, 0.0], &[1.0, 2.0, 1.0]);
    let t = table(&touch);
    let cut = t.cut.value().unwrap();
    assert_eq!((cut.omega, cut.touch, t.cut.is_complete()), (1.0, true, true));
    let m = panel(&touch);
    assert_eq!((m.cut.found, m.cut.is_complete()), (Found::None(Absence::NotFound), true));
    // Два среза внутри одного шага сетки
    let pair = two_cuts();
    let first = *table(&pair).cut.value().unwrap();
    near(first.omega, 1.002, 1e-14);
    assert!(!first.touch);
    near(panel(&pair).cut.value().unwrap().omega, 1.008, 1e-14);
    let top = *peak(&pair, 1e4, &()).unwrap().value().unwrap();
    near(top.value, 1.000_004_455_365, 1e-12);
    near(top.omega, 1.004_995_522, 1e-9);
}

#[test]
fn m_e_010_coincidence_is_an_interval() {
    // Фазовращатель и чистая задержка: |M| = 1 всюду
    for c in [ratio(&[-1.0, 1.0], &[1.0, 1.0]), delayed(&[1.0], &[1.0], 0.5)] {
        assert_eq!(table(&c).cut.found, Found::Interval { from: 0.01, to: 100.0 });
        assert_eq!(panel(&c).cut.found, Found::None(Absence::NotFound));
    }
    // 1/(p² + 1): фаза −180° на всём участке правее полюса
    let t = table(&ratio(&[1.0], &[1.0, 0.0, 1.0]));
    assert_eq!(t.minus.found, Found::Interval { from: 1.0, to: 100.0 });
    assert_eq!(t.plus.found, Found::None(Absence::NotFound));
    near(t.cut.value().unwrap().omega, SQRT_2, 1e-15);
    // (p² + 9)/(p² + 1): −180° держится только между полюсом и нулём
    let t = table(&ratio(&[1.0, 0.0, 9.0], &[1.0, 0.0, 1.0]));
    assert_eq!(t.minus.found, Found::Interval { from: 1.0, to: 3.0 });
    assert!(t.minus.is_complete());
    // и только при фазе −180°, а не при любой вещественной
    let t = table(&ratio(&[1.0, 0.0, 9.0], &[1.0]));
    assert_eq!(t.minus.found, Found::None(Absence::NotFound));
    assert_eq!(t.plus.found, Found::Interval { from: 3.0, to: 100.0 });
}

#[test]
fn m_e_011_table_and_margins() {
    let c = ratio(&[2.0], &[1.0, 1.0]);
    let t = table(&c);
    let cut = t.cut.value().unwrap();
    near(cut.omega, 3f64.sqrt(), 1e-15);
    near(cut.phase.degrees.unwrap(), -60.0, 1e-14);
    assert_eq!(t.minus.found, Found::None(Absence::NotFound));
    near(panel(&c).cut.value().unwrap().phase_margin().unwrap(), 120.0, 1e-14);
    // (1 + p)⁻³
    let c = factored(vec![p(&[1.0])], power(&[1.0, 1.0], 3));
    let t = table(&c);
    let k = t.minus.value().unwrap();
    near(k.omega, 3f64.sqrt(), 1e-15);
    near(k.level, -18.061_799_739_8, PRINTED);
    assert_eq!((k.turn, t.plus.found), (-180.0, Found::None(Absence::NotFound)));
    assert!(!t.is_empty());
    // Пустая таблица — MSG-017
    let t = table(&ratio(&[0.5], &[1.0, 1.0]));
    assert!(t.is_empty());
    assert_eq!(t.cut.found, Found::None(Absence::BelowUnity));
}

#[test]
fn m_e_011_shared_references() {
    let system = |k: f64, extra: usize, n: usize| {
        let mut den = power(&[1.0, 1.0], n);
        den.extend(power(&[0.01, 1.0], extra));
        factored(vec![p(&[k])], den)
    };
    for (c, omega_c, gamma, omega_180, gain) in [
        (system(4.0, 0, 3), 1.232_818_761_939, 27.141_630_595_376, 3f64.sqrt(), 6.020_599_913_280),
        (system(10.0, 0, 4), 1.470_468_517_231, -43.128_515_498_521, 1.0, -7.958_800_173_441),
        (
            system(4.0, 18, 3),
            1.231_888_358_47,
            14.501_007_537_5,
            1.432_225_291_76,
            2.509_250_043_03,
        ),
    ] {
        let m = panel(&c);
        let (cut, critical) = (m.cut.value().unwrap(), m.critical.value().unwrap());
        near(cut.omega, omega_c, PRINTED);
        near(cut.phase_margin().unwrap(), gamma, PRINTED);
        near(critical.omega, omega_180, PRINTED);
        near(critical.gain_margin(), gain, PRINTED);
        assert!(m.cut.is_complete() && m.critical.is_complete());
    }
}

#[test]
fn m_e_011_cut_at_a_node_and_different_branches() {
    // 1/p: срез в узле x = 0
    let c = ratio(&[1.0], &[1.0, 0.0]);
    let cut = *table(&c).cut.value().unwrap();
    assert_eq!((cut.omega, cut.phase.degrees), (1.0, Ok(-90.0)));
    let cut = *panel(&c).cut.value().unwrap();
    assert_eq!((cut.omega, cut.phase_margin()), (1.0, Ok(90.0)));
    // (p + 1)²/p³: опоры таблицы и панели расходятся на 360°
    let c = factored(power(&[1.0, 1.0], 2), power(&[1.0, 0.0], 3));
    let t = table(&c);
    let cut = t.cut.value().unwrap();
    near(cut.omega, 1.465_571_231_88, PRINTED);
    near(cut.phase.degrees.unwrap(), 201.386_389_752, PRINTED);
    let plus = t.plus.value().unwrap();
    near(plus.omega, 1.0, 1e-15);
    assert_eq!((plus.turn, t.minus.found), (180.0, Found::None(Absence::NotFound)));
    let m = panel(&c);
    let cut = m.cut.value().unwrap();
    near(cut.phase.degrees.unwrap(), -158.613_610_248, PRINTED);
    near(cut.phase_margin().unwrap(), 21.386_389_751_9, PRINTED);
    assert_eq!(m.critical.value().unwrap().turn, -180.0);
}

#[test]
fn m_e_011_pole_on_the_axis() {
    let den = vec![p(&[1.0, 0.0, 1.0]), p(&[1.0, 1.0])];
    let c = factored(vec![p(&[1.0])], den.clone());
    near(degrees(&c, 1.0 - 1e-12), -45.0, 1e-10);
    near(degrees(&c, 1.0 + 1e-12), -225.0, 1e-10);
    let m = panel(&c);
    let cut = m.cut.value().unwrap();
    near(cut.omega, 1.272_019_649_51, PRINTED);
    near(cut.phase_margin().unwrap(), -51.827_292_373, PRINTED);
    assert_eq!(m.critical.found, Found::None(Absence::OnlyInJump));
    // Скачок на нуле от −90° к +90° уровня ±180° не касается
    let c2 = factored(vec![p(&[1.0, 0.0, 1.0])], power(&[1.0, 1.0], 2));
    assert_eq!(panel(&c2).critical.found, Found::None(Absence::NotFound));
    let c = factored(vec![p(&[2.0, 0.0])], den);
    near(table(&c).cut.value().unwrap().omega, 0.440_382_295_823, PRINTED);
    let m = panel(&c);
    let cut = m.cut.value().unwrap();
    near(cut.omega, 1.645_987_654_7, 1e-10);
    near(cut.phase_margin().unwrap(), 31.280_269_774_3, PRINTED);
    assert!(m.critical.value().is_none());
}

#[test]
fn m_e_011_untrusted_phase() {
    // 2e^(−τp)/(1 + p), τ = 2⁷⁰: срез есть, фаза с пометкой, ω₁₈₀ нет
    let c = delayed(&[2.0], &[1.0, 1.0], ldexp(1.0, 70));
    let m = panel(&c);
    let cut = m.cut.value().unwrap();
    near(cut.omega, 3f64.sqrt(), 1e-15);
    assert_eq!(cut.phase.trust, Trust::Unreliable);
    assert_eq!(m.critical.found, Found::None(Absence::Untrusted));
    assert!(!m.critical.is_complete());
}

#[test]
fn m_k_104_and_105_references() {
    let cut = *panel(&ratio(&[2.0], &[1.0, 1.0, 0.0])).cut.value().unwrap();
    near(cut.omega, 1.249_621_067_688, PRINTED);
    near(cut.phase_margin().unwrap(), 38.668_282_492_534, PRINTED);
    let cut = *panel(&delayed(&[3.0], &[1.0, 1.0], 1.0)).cut.value().unwrap();
    near(cut.omega, 2.828_427_124_746, PRINTED);
    near(cut.phase_margin().unwrap(), -52.585_716_273_788, PRINTED);
    // Полный оборот задержки: γ = −240°, а не +120°
    let m = panel(&delayed(&[2.0], &[1.0, 1.0], 2.0 * PI / 3f64.sqrt()));
    near(m.cut.value().unwrap().phase_margin().unwrap(), -240.0, 1e-14);
    let k = m.critical.value().unwrap();
    near(k.omega, 0.698_034_028_025, PRINTED);
    near(k.gain_margin(), -4.296_755_745, 1e-9);
    // Ноль на уровне: ни пересечения, ни запаса
    let c = factored(vec![p(&[1.0, 0.0, 1.0])], power(&[1.0, 1.0], 3));
    assert!(panel(&c).critical.value().is_none());
}

/// Усиление с запаздыванием: ряды сторон — из одного члена.
#[test]
fn gain_with_a_delay() {
    // 0,5e^(−2p): −180° при ω = π/2, запас 6,02 дБ
    let c = delayed(&[0.5], &[1.0], 2.0);
    let k = *panel(&c).critical.value().unwrap();
    near(k.omega, PI / 2.0, 1e-15);
    near(k.gain_margin(), 6.020_599_913_280, PRINTED);
    let r = crossings(&track(&c, 20.0), Range::new(0.1, 20.0).unwrap(), AxisLine::Real, &());
    assert_eq!(r.unwrap().points.len(), 12);
    // e^(−3,805p) + 4,16e^(−2,629p) над e^(−3,387p): фаза растёт
    let num = [term(vec![p(&[1.0])], 3.805), term(vec![p(&[4.16])], 2.629)];
    let c = Channel::new(&num, &[term(vec![p(&[1.0])], 3.387)]).unwrap();
    let k = *panel(&c).critical.value().unwrap();
    assert!((k.omega - 3.824).abs() < 0.01 && k.turn == 180.0, "{k:?}");
}

/// R-5.5-2: |e^(−jωτ)| = 1 при любом конечном ωτ. М-B-050.
#[test]
fn huge_delay_keeps_the_modulus() {
    for tau in [ldexp(1.0, 49), ldexp(1.0, 70), 1e34, ldexp(1.0, 120), 1e60, 1e300, 1.7e307] {
        for omega in [1.0, 0.1, 1e-3] {
            let c = delayed(&[2.0], &[1.0, 1.0], tau);
            let (q, plain) = (c.at(omega).unwrap(), ratio(&[2.0], &[1.0, 1.0]).at(omega).unwrap());
            near(q.modulus().unwrap(), plain.modulus().unwrap(), 5e-16);
            near(q.level().unwrap(), plain.level().unwrap(), 1e-14);
            assert_eq!(q.modulus_trust(), Trust::Reliable);
            let sure = tau * omega <= ldexp(1.0, 50);
            assert_eq!(q.phase_trust() == Trust::Reliable, sure, "{tau:e} {omega}");
            // в градусах предел f64 наступает раньше
            let degrees = track(&c, 1.0).at(&q).degrees;
            assert!(degrees.is_ok() || tau * omega > 1e300, "{tau:e} {omega}");
        }
        // срез от задержки не зависит
        let c = delayed(&[2.0], &[1.0, 1.0], tau);
        let m = margins(&track(&c, 100.0), Range::TABLE, &()).unwrap();
        near(m.cut.value().unwrap().omega, 3f64.sqrt(), 1e-15);
        assert!(m.cut.is_complete());
    }
    // Разные задержки: число с пометкой, а если от поворота зависит всё, — причина
    for (tau, known) in [(1.1e15, true), (ldexp(1.0, 60), true), (1e60, false), (1e300, false)] {
        let q = sum(&[(1.0, 0.0), (0.5, tau)]).at(1.0).unwrap();
        assert_eq!(q.modulus().is_ok(), known, "{tau:e} {:?}", q.modulus());
        assert!(
            q.modulus().map_or_else(|e| e == PointCode::Undetermined, |a| a > 0.5 && a < 1.5),
            "{tau:e} {:?}",
            q.modulus()
        );
        assert_eq!(q.modulus_trust() == Trust::Unreliable, tau > ldexp(1.0, 50));
    }
}

/// R-5.5-4: слагаемое без сомножителей — единица, ошибка у неё как у [1].
#[test]
fn term_without_factors_is_one() {
    let c = |one: Vec<Bounded>| {
        let den = [term(one.clone(), 0.0), term(one, 1.0)];
        Channel::new(&[term(vec![p(&[1.0])], 0.0)], &den).unwrap()
    };
    let (empty, one) = (c(vec![]), c(vec![p(&[1.0])]));
    for ch in [&empty, &one] {
        assert_eq!(ch.at(PI).unwrap().value(), Err(PointCode::Pole));
    }
    let (a, b) = (empty.at(2.0).unwrap(), one.at(2.0).unwrap());
    assert_eq!(a.value(), b.value());
    assert!(a.error() > 0.0 && a.error() == b.error(), "{:e} {:e}", a.error(), b.error());
}

/// Раскрытый K/(p² + 0,1p + 1)ⁿ: у пика значение теряет цифры в 21ⁿ раз.
fn blurred(k: f64, n: usize) -> Channel {
    Channel::from_ratio(&p(&[k]), &whole(&power(&[1.0, 0.1, 1.0], n))).unwrap()
}

/// R-5.5-3: пара срезов ниже ошибки счёта — участок с границами, а не касание
/// и не «среза нет».
#[test]
fn unresolved_pair_is_a_gap() {
    // вершина |0,1jω/…|: ω² = 1 − 0,005, |D|² = (0,01 − 0,000025)
    let top = |n: usize| crate::math::pow(0.01 - 0.000_025, n as f64 / 2.0);
    let peak_at = 0.995f64.sqrt();
    // срезы 0,99788341173 и 0,99788341370; у max|M| = 1 − 5·10⁻¹⁴ срезов нет
    for (n, excess) in [(12, 1e-15), (12, -5e-14), (15, 1e-14)] {
        let c = blurred(top(n) * (1.0 + excess), n);
        let (m, t) = (panel(&c), table(&c));
        for gaps in [&m.cut.gaps, &t.cut.gaps] {
            assert!(
                gaps.iter().any(|g| g.from <= peak_at && peak_at <= g.to && g.to - g.from < 1e-5),
                "{n} {excess:e}: {gaps:?}"
            );
        }
        assert_eq!(
            (m.cut.found, t.cut.found),
            (Found::None(Absence::NotFound), Found::None(Absence::NotFound))
        );
        assert!(!t.is_empty());
    }
    // Пара, которая видна, находится: |M| у пика 1 + 10⁻⁶
    let c = blurred(top(12) * (1.0 + 1e-6), 12);
    let m = panel(&c);
    assert!(m.cut.is_complete() && m.cut.value().unwrap().omega > peak_at);
    // Срез один, но значение у него известно лишь до 10⁻⁵: участок. Тот же
    // срез при n = 12 — частота
    for (n, sharp) in [(12, true), (20, false)] {
        let m = panel(&blurred(top(n) * 2.0, n));
        assert_eq!(m.cut.value().is_some(), sharp, "{n}: {:?}", m.cut);
        assert_eq!(m.cut.is_complete(), sharp, "{n}");
        // |D|² = (1 − ω²)² + 0,01ω² = 0,009975·4^(1/n)
        let d2 = 0.009_975 * crate::math::pow(4.0, 1.0 / n as f64);
        let w = (0.995 + (d2 - 0.009_975).sqrt()).sqrt();
        assert!(sharp || m.cut.gaps.iter().any(|g| g.from < w && w < g.to), "{w} {:?}", m.cut);
    }
    // Значение целиком ниже ошибки: |M| = 1 при ω = 1 не проверить
    let c = blurred(1e-30, 30);
    let m = panel(&c);
    assert!(m.cut.gaps.iter().any(|g| g.from < 1.0 && g.to > 0.99), "{:?}", m.cut);
}

/// R-5.5-1, R-5.5-3: каналы ревью. Эталон — mpmath, 90 знаков.
#[test]
fn clusters_of_the_review() {
    // |M| = 10⁻¹²/Π|p² + 2·10⁻⁵ω_k p + ω_k²|: пик 1,237 между близкими парами
    let quad = |w: f64| p(&[1.0, 2e-5 * w, w * w]);
    let den = term([1.0, 1.0001, 1.0002].map(quad).to_vec(), 0.0);
    let c = Channel::new(&[term(vec![p(&[1e-12])], 0.0)], &[den]).unwrap();
    near(peak(&c, 1e4, &()).unwrap().value().unwrap().value, 1.237_126_390_1, 1e-9);
    let (m, t) = (panel(&c), table(&c));
    assert!(m.cut.is_complete() && t.cut.is_complete());
    near(m.cut.value().unwrap().omega, 1.000_107_395_432_589_9, 1e-15);
    near(t.cut.value().unwrap().omega, 1.000_092_603_976_2, 1e-13);
    // K/(p² + 0,1p + 1)¹² раскрыт: срезы 0,99788341172573 и 0,99788341370357
    let half = [
        1.0,
        1.2,
        12.66,
        13.42,
        72.6495,
        67.98792,
        250.096924,
        205.9755192,
        575.59154895,
        414.64671622,
        933.3858798066,
        582.39799266012,
    ];
    let mut den = half.to_vec();
    den.push(1093.803509713201);
    den.extend(half.iter().rev());
    let c = ratio(&[9.752605481768801e-13], &den);
    for gaps in [panel(&c).cut.gaps, table(&c).cut.gaps] {
        let known = |w: f64| gaps.iter().any(|g| g.from <= w && w <= g.to);
        assert!(known(0.997_883_411_725_73) && known(0.997_883_413_703_57), "{gaps:?}");
    }
}

/// Замкнутая система из четырёх пар с разносом 10⁻⁷ (K0274 из `freq_check.py`):
/// пик 1,18·10⁻⁹ стоит там, где знаменатель ниже ошибки счёта. Найденный
/// меньший пик без участка был бы неверным ответом. М-K-071.
#[test]
fn peak_below_the_noise_is_a_gap() {
    let n = [
        [1.0, 1.722_363_504_778_672_6e-9, 0.016_036_787_177_466_334],
        [1.0, 3.431_714_439_111_028_5e-8, 0.016_036_776_888_664_287],
    ];
    let d = [
        [1.0, 1.235_160_053_087_862_8e-8, 0.016_036_773_028_617_547],
        [1.0, 2.263_544_967_256_933e-9, 0.016_036_788_547_763_88],
        [1.0, 9.787_560_770_410_56e-9, 0.016_036_774_135_371_842],
        [1.0, 5.703_892_974_888_249e-9, 0.016_036_773_164_074_706],
    ];
    let k = p(&[4.21621e-19]);
    let den =
        [term(d.map(|c| p(&c)).to_vec(), 0.0), term(vec![k.clone(), p(&n[0]), p(&n[1])], 0.0)];
    let c = Channel::new(&[term(vec![k, p(&n[0]), p(&d[2]), p(&d[3])], 0.0)], &den).unwrap();
    let t = peak(&c, 1e4, &()).unwrap();
    let known =
        t.gaps.iter().any(|g| g.from <= 0.126_636_381_397_492 && 0.126_636_381_397_493 <= g.to);
    let value = t.value().map(|t| t.value);
    assert!(known || value.is_some_and(|v| (v - 1.177_875e-9).abs() < 1e-14), "{t:?}");
}

/// То же в раскрытом виде (K0282, зерно 1): место стационарной точки известно
/// до 2⁻³⁰ω, а значение в ней — нет. Такая точка тоже участок.
#[test]
fn stationary_point_without_a_value_is_a_gap() {
    let nw = p(&[1.0, 1.273_605_479_088_011_5e-8, 0.312_016_457_568_642_1]);
    let nh = p(&[1.0, 8.309_453_751_755_441e-9, 0.312_016_507_071_680_3]);
    let dw = whole(&[
        p(&[1.0, 1.171_356_165_450_000_9e-7, 0.312_016_558_973_899_74]),
        p(&[1.0, 6.399_863_099_657_243e-8, 0.312_016_551_770_887_83]),
    ]);
    let dh = whole(&[
        p(&[1.0, 9.909_193_614_696_716e-8, 0.312_016_314_382_360_7]),
        p(&[1.0, 7.208_379_282_140_602e-9, 0.312_016_320_322_788_9]),
    ]);
    let k = p(&[5.13329e-16]);
    let den = whole(&[dw, dh.clone()]).add(&whole(&[k.clone(), nw.clone(), nh])).unwrap();
    let c = Channel::from_ratio(&whole(&[k, nw, dh]), &den).unwrap();
    let t = peak(&c, 1e4, &()).unwrap();
    let known = |g: &Gap| g.from <= 0.558_584_208_9 && g.to >= 0.558_584_209_2;
    assert!(t.gaps.iter().any(known), "{t:?}");
}

/// Четыре пары в 10⁻⁸…10⁻⁶ω от оси (K0256 из `freq_check.py`): в раскрытой
/// сумме ошибка счёта прячет, где стоят корни. Это не полюс на оси, и максимум
/// не «неограничен». §8.
#[test]
fn cluster_beside_the_axis_is_not_a_pole() {
    let n = p(&[1.0, 4.738_135_568_072_706e-8, 76.251_403_966_254_61]);
    let w = [
        p(&[1.0, 7.498_436_922_380_92e-8, 76.251_442_151_244_83]),
        p(&[1.0, 5.123_964_616_928_604_7e-8, 76.251_455_196_880_13]),
    ];
    let h = [
        p(&[1.0, 3.962_280_059_239_827e-7, 76.251_441_391_520_22]),
        p(&[1.0, 2.056_864_087_138_745_7e-6, 76.251_502_347_092_01]),
    ];
    let k = p(&[2.27061e-17]);
    let den =
        [term(w.iter().chain(&h).cloned().collect(), 0.0), term(vec![k.clone(), n.clone()], 0.0)];
    let num = [k, n].into_iter().chain(h).collect();
    let c = Channel::new(&[term(num, 0.0)], &den).unwrap();
    assert_eq!(track(&c, 1e2).axis_points(), []);
    let t = peak(&c, 1e4, &()).unwrap();
    assert!(t.value().is_some() && !t.is_complete(), "{t:?}");
}

/// Порог касания 2⁻⁴⁶ω. Канал (ap)ⁿ/(p² + ap + 1)ⁿ, a = 1/8, раскрыт без
/// округления и касается единицы ровно при ω = 1. Зона, где |M| − 1 тонет в
/// ошибке счёта, при n = 4 — 5·10⁻¹⁴, при n = 5 — 2·10⁻¹³ (2⁻⁴²): в ней могла бы
/// стоять и пара срезов.
#[test]
fn touch_threshold() {
    for n in 1..8 {
        let num = whole(&power(&[0.125, 0.0], n));
        let den = whole(&power(&[1.0, 0.125, 1.0], n));
        let cut = table(&Channel::from_ratio(&num, &den).unwrap()).cut;
        if n <= 3 {
            assert_eq!(cut.value().map(|c| (c.omega, c.touch)), Some((1.0, true)), "{n}");
            assert!(cut.is_complete());
        } else {
            assert_eq!(cut.found, Found::None(Absence::NotFound), "{n}");
            let known = |g: &Gap| g.from < 1.0 && g.to > 1.0 && g.to - g.from < 1e-11;
            assert!(cut.gaps.len() == 1 && known(&cut.gaps[0]), "{n} {:?}", cut.gaps);
        }
    }
}

/// Корень в широкой зоне уточняется прямым счётом, а не берётся из середины:
/// ошибка счёта много меньше своей границы.
#[test]
fn root_in_a_wide_zone_is_refined() {
    for n in 12..17 {
        let top = crate::math::pow(0.009_975, n as f64 / 2.0);
        let m = panel(&blurred(2.0 * top, n));
        // |D|² = (1 − ω²)² + 0,01ω² = 0,009975·4^(1/n)
        let d2 = 0.009_975 * crate::math::pow(4.0, 1.0 / n as f64);
        let w = (0.995 + (d2 - 0.009_975).sqrt()).sqrt();
        near(m.cut.value().unwrap().omega, w, 2e-15);
    }
}

/// R-5.5-5: срез ближе 2⁻⁴⁹ω к полюсу не определяется, поиск возвращает участок.
#[test]
fn cut_beside_a_pole_is_a_gap() {
    for b in [1.0f64, 0.3, 0.7, 2.1] {
        let pole = b.sqrt();
        for k in [1e-18, 1e-17, 1e-16, 5e-16, 1e-15, 2e-15, 3.5e-15, 1e-14, 1e-13] {
            let m = panel(&ratio(&[k], &[1.0, 0.0, b]));
            let found = m.cut.value().is_some_and(|c| (c.omega - pole).abs() < 1e-12);
            let known = |g: &Gap| g.from <= pole && pole <= g.to && g.to - g.from < 1e-11;
            assert!(found || m.cut.gaps.iter().any(known), "{b} {k:e}: {:?}", m.cut);
        }
        // дальше от полюса срез — обычная частота
        let m = panel(&ratio(&[1e-11], &[1.0, 0.0, b]));
        assert!(m.cut.is_complete() && m.cut.value().is_some());
    }
    // пик ω = 1 с |M| = 1,9: срезы в ±6·10⁻¹⁵ от него — два среза, не касание
    let c = ratio(&[1.5e-14], &[1.0, 8e-15, 1.0]);
    let (m, t) = (panel(&c), table(&c));
    let (falling, first) = (m.cut.value().unwrap(), t.cut.value().unwrap());
    near(first.omega, 1.0 - 6.344e-15, 3e-16);
    near(falling.omega, 1.0 + 6.344e-15, 3e-16);
    assert!(!first.touch && !falling.touch);
}

/// R-5.5-10: при огромной задержке отступ за край диапазона не тратит бюджет.
#[test]
fn huge_delay_at_the_edge_of_the_range() {
    for k in [30, 40, 50] {
        let c = delayed(&[0.5], &[1.0], ldexp(1.0, k));
        let m = panel(&c);
        let w = m.critical.value().unwrap().omega;
        assert!(m.critical.is_complete(), "{k}");
        // соседние пересечения стоят через 2π/τ
        assert!(w >= 1e-4 && w <= 1e-4 + 2.1 * PI * ldexp(1.0, -k), "{k} {w}");
    }
}

/// Бюджет поиска исчерпан: остаток диапазона — участок, а не «|M| < 1».
#[test]
fn m_e_010_exhausted_search_is_a_gap() {
    // |D| ≥ 0,03, |M| ≤ 0,33, но минимумов |D| на диапазоне 1,6·10⁹
    let den = [term(vec![p(&[1.0])], 0.0), term(vec![p(&[0.97])], 1e6)];
    let c = Channel::new(&[term(vec![p(&[0.01])], 0.0)], &den).unwrap();
    let m = panel(&c);
    assert_eq!(m.cut.found, Found::None(Absence::NotFound));
    let last = m.cut.gaps.last().unwrap();
    assert_eq!((last.to, last.cause), (1e4, Cause::Unresolved));
    assert!(last.from < 1.0, "{last:?}");
}

/// Путь фазы кончился раньше диапазона: дальше критических частот нет, а есть
/// участок.
#[test]
fn m_e_011_critical_stops_with_the_phase() {
    let c = blurred(1.0, 30);
    let f = track(&c, 10.0);
    let reach = f.gap(10.0).unwrap().from;
    // −5220° проходится при ω ≈ 1,6, но номер оборота там неизвестен
    let range = Range::new(1.3, 10.0).unwrap();
    let m = margins(&f, range, &()).unwrap();
    assert_eq!(m.critical.found, Found::None(Absence::NotFound));
    assert_eq!(m.critical.gaps, [Gap { from: 1.3, to: 10.0, cause: Cause::Unresolved }]);
    let r = crossings(&f, Range::new(0.1, 10.0).unwrap(), AxisLine::Real, &()).unwrap();
    assert!(!r.points.is_empty() && r.points.iter().all(|q| q.omega <= reach));
    assert_eq!(r.gaps.last().unwrap().to, 10.0);
}

/// Радиус корня: круги вместе не должны сдвигать сумму углов на пол-оборота.
#[test]
fn m_e_005_radius_of_a_root() {
    let far = ratio(&[1.0], &[1.0, 1000.0]);
    let f = Phase::from_groups(&far, &[], &[circle(-1000.0, 0.0, 1.0)]).unwrap();
    assert_eq!(f.at(&far.at(50.0).unwrap()).trust, Trust::Reliable);
    let near_axis = ratio(&[1.0], &[1.0, 0.002, 1.0]);
    let im = (1.0 - 1e-6f64).sqrt();
    let pair = |r, multiplicity| {
        let one = Group { multiplicity, ..circle(-1e-3, im, r) };
        [one, Group { center: one.center.conj(), ..one }]
    };
    for radius in [9.9e-4, 1e-9] {
        let f = Phase::from_groups(&near_axis, &[], &pair(radius, 1)).unwrap();
        for omega in [0.999, 1.0, 1.5] {
            let q = near_axis.at(omega).unwrap();
            assert_eq!(
                (f.at(&q), f.at(&q).trust),
                (track(&near_axis, 2.0).at(&q), Trust::Reliable)
            );
        }
    }
    // четыре корня в каждом круге: до 4·2·asin(0,5) = 4,2 рад
    let c = factored(vec![p(&[1.0])], power(&[1.0, 0.002, 1.0], 4));
    assert!(Phase::from_groups(&c, &[], &pair(5e-4, 4)).is_none());
    assert!(Phase::from_groups(&c, &[], &pair(3e-4, 4)).is_some());
}

/// Фаза по корням `core::roots`: тот же оборот, что у продолжения. Круг,
/// задевающий ось, не берётся.
#[test]
fn m_e_005_roots_of_the_core() {
    let by_roots = |c: &Channel| {
        let (n, d) = c.ratio().unwrap().unwrap();
        let find = |q: &Bounded| roots::find(q, &()).unwrap();
        Phase::from_roots(c, &find(&n), &find(&d)).map(|f| {
            let t = track(c, 100.0);
            assert_eq!((f.start(), f.panel_shift()), (t.start(), t.panel_shift()));
            for i in 0..400 {
                let q = c.at(exp10(-2.0 + 0.01 * f64::from(i))).unwrap();
                assert_eq!(
                    (f.at(&q), f.at(&q).trust),
                    (t.at(&q), Trust::Reliable),
                    "{}",
                    q.omega()
                );
            }
        })
    };
    // нуль в начале, правые корни, кратные полюсы, вынесенная задержка
    let num = vec![p(&[1.0, -0.2, 4.0]), p(&[1.0, 3.0])];
    let mut den = vec![p(&[1.0, 0.0]), p(&[1.0, 0.1, 1.0]), p(&[1.0, -5.0])];
    den.extend(power(&[1.0, 0.7], 4));
    let c = Channel::new(&[term(num, 0.7)], &[term(den, 0.2)]).unwrap();
    assert!(by_roots(&c).is_some());
    // группа из 20 корней
    assert!(by_roots(&factored(vec![p(&[1000.0])], power(&[1.0, 1.0], 20))).is_some());
    // пара на оси и пара в 10⁻¹⁷ от неё: сторона по корням неизвестна
    for a in [0.0, 1e-17, -1e-17] {
        assert!(by_roots(&ratio(&[1.0], &[1.0, a, 9.0])).is_none(), "{a:e}");
    }
    assert!(by_roots(&ratio(&[1.0], &[1.0, 1e-6, 9.0])).is_some());
    assert!(sum(&[(1.0, 0.0), (1.0, 1.0)]).ratio().unwrap().is_none());
    // корень на оси с радиусом — не «точно на оси»
    let c = ratio(&[1.0], &[1.0, 0.0, 9.0]);
    let pair = |r| [circle(0.0, 3.0, r), circle(0.0, -3.0, r)];
    assert!(Phase::from_groups(&c, &[], &pair(0.0)).is_some());
    assert!(Phase::from_groups(&c, &[], &pair(1e-15)).is_none());
    // один корень с кругом поверх оси: сумма углов мала, но сторона неизвестна
    for (a, z, r) in [(1.0, -1.0, 1.5), (0.0, 0.0, 1e-15)] {
        assert!(Phase::from_groups(&ratio(&[1.0], &[1.0, a]), &[], &[circle(z, 0.0, r)]).is_none());
    }
    // корни не разделены: круги есть, но они не доказаны
    let den = whole(&(1..=20).map(|k| p(&[1.0, f64::from(k)])).collect::<Vec<_>>());
    let c = Channel::from_ratio(&p(&[1.0]), &den).unwrap();
    let one = roots::find(&p(&[1.0]), &()).unwrap();
    let vague = roots::compat::find(&den, &()).unwrap();
    assert_ne!(vague.status(), roots::Status::Ready);
    assert!(Phase::from_roots(&c, &one, &vague).is_none());
}

/// Участки сливаются, только если соприкасаются и причина одна.
#[test]
fn merged_gaps_keep_their_cause() {
    let gap = |from: f64, to: f64, cause: Cause| Gap { from, to, cause };
    let (a, b) = (Cause::Unresolved, Cause::Untrusted);
    let r = merged(vec![gap(5.0, 6.0, a), gap(1.0, 4.0, a), gap(2.0, 3.0, a), gap(4.0, 4.5, a)]);
    assert_eq!(r, [gap(1.0, 4.5, a), gap(5.0, 6.0, a)]);
    let r = merged(vec![gap(2.0, 9.0, b), gap(1.0, 3.0, a)]);
    assert_eq!(r, [gap(1.0, 3.0, a), gap(2.0, 9.0, b)]);
}

/// R-5.5-12: при ωτ от 2²⁹ точка с обычным модулем — не полюс.
#[test]
fn huge_delay_makes_no_false_pole() {
    // 1/(1 + e^(−τp)) рядом с полюсом: точно |M| = 9,08 (mpmath)
    let c = |tau: f64| {
        let den = [term(vec![p(&[1.0])], 0.0), term(vec![p(&[1.0])], tau)];
        Channel::new(&[term(vec![p(&[1.0])], 0.0)], &den).unwrap()
    };
    let q = c(69_717_537_127_823.34).at(0.974_641_622_230_142_3).unwrap();
    let m = q.modulus().unwrap();
    assert!((m - 9.08).abs() < 0.005, "{m}");
    // ближайшее к полюсу f64 при ωτ ≈ 2ᵏ; полюс — только при |M| > 10⁶
    for k in 25..50 {
        let odd = 2.0 * (ldexp(1.0, k) / (2.0 * PI)).floor() + 1.0;
        let q = c(ldexp(1.0, k)).at(odd * PI / ldexp(1.0, k)).unwrap();
        match q.modulus() {
            Ok(m) => assert!(m >= 0.5 && q.error() < 1e-9, "{k} {m}"),
            Err(code) => assert!(code == PointCode::Pole && k <= 29, "{k} {code:?}"),
        }
    }
}

/// Импульсная система: p заменяет z = e^(jωT), и zᵏ — слагаемое с τ = −kT.
#[test]
fn pulse_system_is_a_sum_of_delays() {
    // W(z) = 0,1z/((z − 1)(z − 0,8)), T = 1: знаменатель z² − 1,8z + 0,8
    let z = |k: f64, power: f64| term(vec![p(&[k])], -power);
    let c = Channel::new(&[z(0.1, 1.0)], &[z(1.0, 2.0), z(-1.8, 1.0), z(0.8, 0.0)]).unwrap();
    assert_eq!((c.order_at_zero(), track(&c, 3.0).start()), (-1, -90.0));
    let e = Complex::new(crate::math::cos(0.5), crate::math::sin(0.5));
    let shifted = |a: f64| Complex::new(e.re - a, e.im);
    let want = e * 0.1 / (shifted(1.0) * shifted(0.8));
    assert!((c.at(0.5).unwrap().nyquist().unwrap() - want).abs() < 1e-15);
    // при ω = π: z = −1, W = −0,1/3,6 — фаза ровно −180°
    let f = Phase::track(&c, PI, &()).unwrap();
    let m = margins(&f, Range::new(1e-3, PI).unwrap(), &()).unwrap();
    near(m.critical.value().unwrap().omega, PI, 1e-15);
    near(m.critical.value().unwrap().gain_margin(), 20.0 * crate::math::log10(36.0), 1e-14);
}

#[test]
fn m_k_106_reasons() {
    let above = ratio(&[3.0, 30.0], &[1.0, 1.0]);
    assert_eq!(panel(&above).cut.found, Found::None(Absence::AboveUnity));
    let below = ratio(&[0.5], &[1.0, 1.0]);
    assert_eq!(panel(&below).cut.found, Found::None(Absence::BelowUnity));
    // Только восходящий переход: «|W| < 1 во всём диапазоне» было бы ложью
    let up = factored(vec![p(&[2.0, 0.0])], vec![p(&[1.0, 1.0]), p(&[1e-6, 1.0])]);
    assert_eq!(panel(&up).cut.found, Found::None(Absence::NotFound));
    near(table(&up).cut.value().unwrap().omega, 0.577_350, 1e-6);
}

#[test]
fn m_k_100_to_103_magnitude_indicators() {
    let top = |c: &Channel| *peak(c, 1e4, &()).unwrap().value().unwrap();
    let band = |c: &Channel| *bandwidth(c, 1e4, &()).unwrap().value().unwrap();
    let c = ratio(&[2.0], &[1.0, 3.0]);
    let t = top(&c);
    assert_eq!((t.place, t.omega, t.ratio), (PeakPlace::Origin, 0.0, Some(1.0)));
    near(t.value, 2.0 / 3.0, 1e-15);
    near(band(&c), 3.0, 1e-15);
    let c = ratio(&[4.0], &[1.0, 1.0, 5.0]);
    let t = top(&c);
    near(t.omega, 2.121_320_343_560, PRINTED);
    near(t.ratio.unwrap(), 2.294_157_338_706, 1e-12);
    near(band(&c), 3.350_643_523_793, PRINTED);
    near(20.0 * crate::math::log10(t.value), 5.274_263_730_311, PRINTED);
    for (zeta, m) in [(0.2, 2.551_551_815_399), (0.3, 1.747_141_394_537)] {
        near(top(&ratio(&[1.0], &[1.0, 2.0 * zeta, 1.0])).ratio.unwrap(), m, 1e-12);
    }
    let c = ratio(&[1.0], &[1.0, 0.6, 1.0]);
    near(top(&c).omega, 0.905_538_513_814, PRINTED);
    near(band(&c), 1.453_689_462_308, PRINTED);
    // Два горба: узкий пик при ω = 10,05 сетка 2001 не видит
    let (a, b) = (p(&[1.0, 0.6, 1.0]), p(&[1.0, 0.000_020_1, 101.002_5]));
    let num = [term(vec![b.clone()], 0.0), term(vec![p(&[0.010_05, 0.0]), a.clone()], 0.0)];
    let c = Channel::new(&num, &[term(vec![a, b], 0.0)]).unwrap();
    let t = top(&c);
    near(t.value, 499.990_036, 1e-9);
    near(t.omega, 10.05, 1e-9);
    near(band(&c), 1.453_620_929_565, PRINTED);
    // A₀ = 0 и A₀ = ∞
    let c = ratio(&[1.0, 0.0], &[1.0, 1.0]);
    assert_eq!((top(&c).ratio, top(&c).place), (None, PeakPlace::Edge));
    assert_eq!(bandwidth(&c, 1e4, &()).unwrap().found, Found::None(Absence::ZeroAtOrigin));
    let c = ratio(&[1.0], &[1.0, 0.0]);
    assert_eq!(peak(&c, 1e4, &()).unwrap().found, Found::None(Absence::PoleAtOrigin));
    assert_eq!(bandwidth(&c, 1e4, &()).unwrap().found, Found::None(Absence::PoleAtOrigin));
    // Полюс на оси: максимума нет; постоянный модуль — максимум в нуле
    let c = ratio(&[1.0], &[1.0, 0.0, 1.0]);
    assert_eq!(peak(&c, 1e4, &()).unwrap().found, Found::None(Absence::Unbounded));
    assert_eq!(peak(&c, 0.0, &()).unwrap_err(), Error::OutOfDomain);
    assert_eq!(top(&ratio(&[-1.0, 1.0], &[1.0, 1.0])).place, PeakPlace::Origin);
    let flat = peak(&ratio(&[-1.0, 1.0], &[1.0, 1.0]), 1e4, &()).unwrap();
    assert!(flat.is_complete());
    let c = ratio(&[1.0], &[1.0]);
    assert_eq!(bandwidth(&c, 1e4, &()).unwrap().found, Found::None(Absence::NotFound));
}

#[test]
fn section_8_common_factors() {
    let q = p(&[1.0, 0.0, 1.0]);
    // (p² + 1)/[(p² + 1)(p + 1)] при ω = 1: предел 0,5 − 0,5j
    let c = factored(vec![q.clone()], vec![q.clone(), p(&[1.0, 1.0])]);
    let point = c.at(1.0).unwrap();
    assert_eq!((point.code(), point.nyquist()), (0, Ok(Complex::new(0.5, -0.5))));
    assert_eq!(track(&c, 2.0).axis_points(), []);
    near(degrees(&c, 1.0), -45.0, 1e-15);
    // (p² + 1)²/[(p² + 1)(p + 1)³]: остаётся ноль, код 2
    let mut den = power(&[1.0, 1.0], 3);
    den.push(q.clone());
    let c = factored(vec![q.clone(), q.clone()], den);
    let point = c.at(1.0).unwrap();
    assert_eq!((point.code(), point.nyquist()), (2, Ok(Complex::ZERO)));
    assert_eq!(point.level(), Err(PointCode::ZeroModulus));
    assert_eq!(track(&c, 2.0).at(&point).degrees, Err(PointCode::ZeroModulus));
    // Множитель раскрыт внутри многочленов степени 5 и 6
    let k = p(&[1.0, 0.0, 0.3]);
    let num = whole(&[k.clone(), p(&[1.0, 2.0]), p(&[1.0, 0.4, 7.0])]);
    let den = whole(&[k.clone(), k, p(&[1.0, 0.7, 3.0])]);
    let c = Channel::from_ratio(&num, &den).unwrap();
    assert_eq!(c.at(0.3f64.sqrt()).unwrap().value(), Err(PointCode::Pole));
    let left = track(&c, 5.0).axis_points();
    assert_eq!((left.len(), left[0].zeros, left[0].poles), (1, 0, 1));
    // Общий нуль сокращён до поиска: он не мешает ни максимуму, ни полосе
    let c = factored(vec![q.clone()], vec![q.clone(), p(&[1.0, 1.0])]);
    let (top, band) = (peak(&c, 1e4, &()).unwrap(), bandwidth(&c, 1e4, &()).unwrap());
    assert_eq!((top.value().unwrap().place, top.is_complete()), (PeakPlace::Origin, true));
    near(*band.value().unwrap(), 1.0, 1e-15);
    assert!(band.is_complete());
    // и оценка ошибки частного не растёт от масштаба коэффициентов
    let big = whole(&[q.clone(), p(&[1e6, 7e5, 3e6])]);
    let c = Channel::from_ratio(&big, &whole(&[q, p(&[1e6, 2e6]), p(&[1.0, 5.0])])).unwrap();
    assert!(c.at(1.0).unwrap().error() < 1e-27, "{:e}", c.at(1.0).unwrap().error());
    // Близкие, но разные ноль и полюс не сокращаются
    let c = ratio(&[1.0, 0.0, 1.0 + 1e-9], &[1.0, 1.0, 1.0, 1.0]);
    assert_eq!(c.at(1.0).unwrap().value(), Err(PointCode::Pole));
    assert_eq!(track(&c, 5.0).axis_points().len(), 2);
}

#[test]
fn section_8_zero_of_a_sum() {
    // T_H + T_G = −0,5(p² + 1), T₀ = p² + 3: ноль при ω = 1, W_x(2j) = −1,5
    let w = p(&[1.0, 0.0, 3.0]);
    let num = [term(vec![p(&[1.0])], 0.0), term(vec![p(&[-0.5]), w.clone()], 0.0)];
    let c = Channel::new(&num, &[term(vec![w], 0.0)]).unwrap();
    assert_eq!(c.at(1.0).unwrap().code(), 2);
    assert_eq!(c.at(2.0).unwrap().nyquist(), Ok(Complex::new(-1.5, 0.0)));
    // Масштаб 10⁻⁶ полюсом не считается
    let c = ratio(&[1e-6], &[1e-6, 1e-6]);
    assert_eq!(c.at(1.0).unwrap().nyquist(), Ok(Complex::new(0.5, -0.5)));
    // Полюс между соседними f64: частота ближе 2⁻⁴⁹ω считается полюсом
    let c = ratio(&[1.0], &[1.0, 0.0, 0.3]);
    let omega = 0.3f64.sqrt();
    assert_eq!(c.at(omega).unwrap().value(), Err(PointCode::Pole));
    assert_eq!(c.at(omega * (1.0 + 1e-13)).unwrap().code(), 0);
    // 1/(1 + p²) рядом с полюсом
    let c = ratio(&[1.0], &[1.0, 0.0, 1.0]);
    near(c.at(0.999).unwrap().nyquist().unwrap().re, 500.250_125_063, PRINTED);
    near(c.at(1.001).unwrap().nyquist().unwrap().re, -499.750_124_938, PRINTED);
    // Кратный полюс вычитает 2π
    let q = p(&[1.0, 0.0, 1.0]);
    let c = factored(vec![p(&[1.0])], vec![q.clone(), q]);
    assert_eq!(degrees(&c, 1.5), -360.0);
    // Нуль суммы с задержками: 1 + e^(−πp) при ω = 1 (π округлено)
    let c = sum(&[(1.0, 0.0), (1.0, PI)]);
    assert_eq!(c.at(1.0).unwrap().code(), 2);
    // Точный корень 1 + e^(−jωπ̂) — не f64, но он на оси: фаза −90°ω, затем + 180°
    near(degrees(&c, 0.5), -45.0, 1e-14);
    near(degrees(&c, 1.5), 45.0, 1e-14);
}

#[test]
fn order_sixty() {
    let c = factored(vec![p(&[1e3])], power(&[1.0, 1.0], 60));
    // |M| = 1: (1 + ω²)³⁰ = 1000; фаза −180° при ω = tg 3°
    let m = panel(&c);
    let (cut, critical) = (m.cut.value().unwrap(), m.critical.value().unwrap());
    let omega = (exp10(0.1) - 1.0).sqrt();
    near(cut.omega, omega, 1e-14);
    near(cut.phase_margin().unwrap(), 180.0 - 60.0 * crate::math::atan(omega) * 180.0 / PI, 1e-13);
    near(critical.omega, crate::math::tan(PI / 60.0), 1e-14);
    assert!(m.cut.is_complete() && m.critical.is_complete());
}

#[test]
fn range_checks() {
    assert_eq!(Range::new(0.0, 1.0), Err(Error::OutOfDomain));
    assert_eq!(Range::new(2.0, 1.0), Err(Error::OutOfDomain));
    assert_eq!(Range::new(1.0, f64::INFINITY), Err(Error::NotFinite));
    let r = Range::new(1.0, 2.0).unwrap();
    assert_eq!((r.from(), r.to()), (1.0, 2.0));
    // События на краях диапазона входят
    let c = ratio(&[1.0], &[1.0, 0.0]);
    let f = track(&c, 2.0);
    for (a, b) in [(1.0, 2.0), (0.5, 1.0), (1.0, 1.0)] {
        let t = frequency_table(&f, Range::new(a, b).unwrap(), &()).unwrap();
        assert_eq!(t.cut.value().map(|c| c.omega), Some(1.0), "{a} {b}");
    }
    let t = frequency_table(&f, Range::new(1.1, 2.0).unwrap(), &()).unwrap();
    assert_eq!(t.cut.found, Found::None(Absence::BelowUnity));
}
