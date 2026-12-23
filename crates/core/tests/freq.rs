//! Свойства частотных расчётов (М-E-001…М-E-011) на случайных каналах.
#![allow(clippy::unwrap_used, missing_docs)]

use proptest::prelude::*;
use tay4_core::freq::{
    AxisLine, Channel, Field, Found, Phase, Range, RootZ, Term, bandwidth, bode, crossings,
    frequency_table, margins, nyquist, peak,
};
use tay4_core::math::{exp10, ldexp};
use tay4_core::tf::Trust;
use tay4_core::{Bounded, Complex, Dd, Poly};

fn p(c: &[f64]) -> Bounded {
    Bounded::from(&Poly::new(c.to_vec()).unwrap())
}

fn term(factors: Vec<Bounded>, tau: f64) -> Term {
    Term::new(factors, Dd::from(tau)).unwrap()
}

/// Корень или пара: многочлен и его корни.
fn factor() -> impl Strategy<Value = (Bounded, Vec<RootZ>)> {
    let root = |re: f64, im: f64| RootZ {
        z: Complex::new(re, im),
        order: 1,
        radius: if re == 0.0 { 0.0 } else { 1e-13 * Complex::new(re, im).abs() },
    };
    let size = (-2.0..2.0f64).prop_map(exp10);
    prop_oneof![
        // (p + a), справа и слева
        (size.clone(), any::<bool>()).prop_map(move |(a, left)| {
            let a = if left { a } else { -a };
            (p(&[1.0, a]), vec![root(-a, 0.0)])
        }),
        // p² + 2ζωp + ω²
        (size.clone(), -0.9..0.9f64).prop_map(move |(w, zeta)| {
            let (a, b) = (2.0 * zeta * w, w * w);
            let d = (b - a * a / 4.0).sqrt();
            (p(&[1.0, a, b]), vec![root(-a / 2.0, d), root(-a / 2.0, -d)])
        }),
        // пара на оси
        size.prop_map(move |w| (p(&[1.0, 0.0, w * w]), vec![root(0.0, w), root(0.0, -w)])),
        Just((p(&[1.0, 0.0]), vec![root(0.0, 0.0)])),
    ]
}

type Rational = (Channel, Vec<RootZ>, Vec<RootZ>);

fn rational(top: usize) -> impl Strategy<Value = Rational> {
    let side = |n| prop::collection::vec(factor(), 0..n);
    (side(top / 2), side(top), -3.0..3.0f64, any::<bool>(), 0.0..3.0f64).prop_map(
        |(num, den, k, minus, tau)| {
            let k = if minus { -exp10(k) } else { exp10(k) };
            let split = |v: Vec<(Bounded, Vec<RootZ>)>| {
                let (f, r): (Vec<_>, Vec<_>) = v.into_iter().unzip();
                (f, r.concat())
            };
            let ((mut n, zeros), (d, poles)) = (split(num), split(den));
            n.push(p(&[k]));
            let tau = if tau < 1.0 { 0.0 } else { tau };
            (Channel::new(&[term(n, tau)], &[term(d, 0.0)]).unwrap(), zeros, poles)
        },
    )
}

/// Дробь с разными запаздываниями внутри числителя и знаменателя.
fn delayed() -> impl Strategy<Value = Channel> {
    let k =
        || (-1.5..1.5f64, any::<bool>()).prop_map(|(x, m)| if m { -exp10(x) } else { exp10(x) });
    let lag = || (-1.5..1.0f64).prop_map(|t| p(&[exp10(t), 1.0]));
    let part = move || (k(), prop::collection::vec(lag(), 0..3), 0.0..4.0f64);
    (prop::collection::vec(part(), 1..3), prop::collection::vec(part(), 1..4)).prop_filter_map(
        "нулевой канал",
        |(num, den)| {
            let side = |v: Vec<(f64, Vec<Bounded>, f64)>| -> Vec<Term> {
                v.into_iter()
                    .map(|(k, mut f, tau)| {
                        f.push(p(&[k]));
                        term(f, if tau < 1.0 { 0.0 } else { tau })
                    })
                    .collect()
            };
            Channel::new(&side(num), &side(den)).ok()
        },
    )
}

fn grid(n: i32) -> impl Iterator<Item = f64> {
    (0..=n).map(move |i| exp10(-2.0 + 4.0 * f64::from(i) / f64::from(n)))
}

/// Все частоты единичного модуля: таблица повторяется правее найденной.
fn all_cuts(phase: &Phase<'_>) -> Vec<(f64, bool)> {
    let (mut from, mut list) = (1e-2, Vec::new());
    while let Ok(range) = Range::new(from, 1e2) {
        let t = frequency_table(phase, range, &()).unwrap();
        // полюс, у которого |M| > 1 лишь ближе одного разряда f64 к частоте,
        // честно остаётся неразрешённым участком
        let pole = |w: f64| {
            phase.axis_points().iter().any(|x| x.poles > 0 && (x.omega - w).abs() < 1e-11 * w)
        };
        assert!(t.cut.gaps.iter().all(|g| pole(g.from) && pole(g.to)), "{:?}", t.cut.gaps);
        let Some(c) = t.cut.value() else { break };
        list.push((c.omega, c.touch));
        from = c.omega * (1.0 + 1e-14);
        assert!(list.len() < 500);
    }
    list
}

/// Каждая смена знака |M| − 1 на густой сетке объяснена найденной частотой, а
/// число частот между узлами той же чётности.
fn cuts_match(ch: &Channel) -> Result<(), TestCaseError> {
    let phase = Phase::track(ch, 1e2, &()).unwrap();
    let cuts = all_cuts(&phase);
    let mut last: Option<(f64, f64)> = None;
    for w in grid(3000) {
        let Ok(level) = ch.at(w).unwrap().level() else {
            last = None;
            continue;
        };
        if level.abs() < 1e-9 {
            last = None;
            continue;
        }
        if let Some((a, before)) = last {
            // срезы по обе стороны узкого полюса могут попасть в один разряд f64
            if phase.axis_points().iter().any(|x| x.omega > a && x.omega < w) {
                last = Some((w, level));
                continue;
            }
            let inside = cuts.iter().filter(|c| c.0 > a && c.0 < w && !c.1).count();
            prop_assert_eq!(inside % 2 == 1, before * level < 0.0, "[{}; {}] {:?}", a, w, cuts);
        }
        last = Some((w, level));
    }
    for (w, _) in cuts {
        // рядом с узким полюсом уровень меняется на дБ за один разряд частоты
        let level = |k: f64| ch.at(w * (1.0 + k)).unwrap().level();
        // а в самом полюсе уровня нет: он выше любого
        let above = |k: f64| level(k).is_err() || level(k).unwrap() > 0.0;
        let changes = above(-1e-15) != above(1e-15);
        prop_assert!(changes || level(0.0).unwrap().abs() < 1e-6, "{}", w);
    }
    Ok(())
}

/// Между точками нет скачка: делением пополам приращение дробится до 20°.
fn smooth(at: &dyn Fn(f64) -> Option<f64>, a: (f64, f64), b: (f64, f64), depth: u32) -> bool {
    if (a.1 - b.1).abs() < 20.0 {
        return true;
    }
    let w = 0.5 * (a.0 + b.0);
    let Some(d) = at(w).filter(|_| depth < 45) else { return false };
    smooth(at, a, (w, d), depth + 1) && smooth(at, (w, d), b, depth + 1)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

    /// М-E-005 и М-E-006: корни и продолжение дают один номер оборота.
    #[test]
    fn roots_and_track_agree((ch, zeros, poles) in rational(9)) {
        let track = Phase::track(&ch, 1e2, &()).unwrap();
        prop_assert!(track.gap(1e2).is_none());
        // после сокращения общего множителя счёт корней тот же: они в паре
        if let Some(roots) = Phase::from_roots(&ch, &zeros, &poles) {
            for w in grid(60) {
                let q = ch.at(w).unwrap();
                let (a, b) = (track.at(&q), roots.at(&q));
                if a.trust == Trust::Reliable && b.trust == Trust::Reliable {
                    prop_assert_eq!(a, b, "{}", w);
                }
            }
        }
    }

    /// М-E-010: поиск среза не теряет корней.
    #[test]
    fn rational_cuts_are_complete((ch, ..) in rational(7)) {
        cuts_match(&ch)?;
    }

    /// М-E-010 с разными запаздываниями внутри канала.
    #[test]
    fn delayed_cuts_are_complete(ch in delayed()) {
        cuts_match(&ch)?;
    }

    /// М-E-006: фаза непрерывна на мелкой сетке и не зависит от конца пути.
    #[test]
    fn delayed_phase_is_continuous(ch in delayed()) {
        let long = Phase::track(&ch, 50.0, &()).unwrap();
        let short = Phase::track(&ch, 5.0, &()).unwrap();
        prop_assert!(long.gap(50.0).is_none());
        let axis = long.axis_points();
        let at = |w: f64| long.at(&ch.at(w).unwrap()).degrees.ok();
        let mut last: Option<(f64, f64)> = None;
        for i in 0..4000 {
            let w = 1e-3 + 5e-3 * f64::from(i);
            let q = ch.at(w).unwrap();
            let v = long.at(&q);
            if w <= 5.0 {
                prop_assert_eq!(v, short.at(&q));
            }
            let Ok(d) = v.degrees else { last = None; continue };
            if let Some((a, before)) = last {
                // скачок законен только на нуле или полюсе оси
                let jump = axis.iter().any(|x| x.omega > a && x.omega < w);
                prop_assert!(jump || smooth(&at, (a, before), (w, d), 0), "{} {} {}", w, before, d);
            }
            last = Some((w, d));
        }
    }

    /// М-E-009, М-E-011: у каждого пересечения вторая координата — ноль, а
    /// первая критическая частота есть в общем списке.
    #[test]
    fn crossings_contain_the_critical_frequency(ch in delayed()) {
        let phase = Phase::track(&ch, 1e2, &()).unwrap();
        let range = Range::new(1e-2, 30.0).unwrap();
        let real = crossings(&phase, range, AxisLine::Real, &()).unwrap();
        for c in &real.points {
            let z = ch.at(c.omega).unwrap().nyquist().unwrap();
            let slope = 1.0 + c.omega * 30.0;
            prop_assert!(z.im.abs() <= 1e-9 * slope * z.abs().max(1e-300), "{:?} {:?}", c, z);
        }
        let m = margins(&phase, range, &()).unwrap();
        if let Found::At(c) = m.critical.found {
            let first = real.points.iter().find(|x| x.value < 0.0 && !x.touch).unwrap();
            prop_assert!((first.omega - c.omega).abs() <= 1e-14 * c.omega, "{:?} {:?}", first, c);
        }
    }

    /// М-K-101…103: ни один узел сетки не выше максимума, а до полосы |Φ| не
    /// падает ниже A₀/√2.
    #[test]
    fn nothing_is_above_the_peak(ch in delayed()) {
        let (top, band) = (peak(&ch, 1e2, &()).unwrap(), bandwidth(&ch, 1e2, &()).unwrap());
        if let Found::At(t) = top.found {
            prop_assert!(top.is_complete());
            let a0 = ch.at(0.0).unwrap().modulus().unwrap();
            let edge = band.value().copied().unwrap_or(1e2);
            for w in grid(2000) {
                let a = ch.at(w).unwrap().modulus().unwrap();
                prop_assert!(a <= t.value * (1.0 + 1e-12), "{} {} {:?}", w, a, t);
                if a0 > 1e-9 && w < edge {
                    prop_assert!(a >= a0 / 2f64.sqrt() * (1.0 - 1e-12), "{} {} {}", w, a, edge);
                }
            }
        }
    }

    /// М-E-002: общий множитель числителя и знаменателя точку не меняет.
    #[test]
    fn common_scale_is_invisible(
        c in prop::collection::vec(-5.0..5.0f64, 2..8),
        d in prop::collection::vec(0.1..5.0f64, 2..8),
        k in -300i32..300,
        x in -3.0..3.0f64,
    ) {
        prop_assume!(c[0] != 0.0);
        let scaled = |v: &[f64]| -> Vec<f64> { v.iter().map(|x| ldexp(*x, k)).collect() };
        let a = Channel::from_ratio(&p(&c), &p(&d)).unwrap();
        let b = Channel::from_ratio(&p(&scaled(&c)), &p(&scaled(&d))).unwrap();
        let w = exp10(x);
        prop_assert_eq!(a.at(w).unwrap().value(), b.at(w).unwrap().value());
    }

    /// Правило 3 ADR-0002: на любых конечных числах нет паники и нет NaN.
    #[test]
    fn no_panic_and_no_nan(
        c in prop::collection::vec(any::<f64>().prop_filter("конечные", |x| x.is_finite()), 1..6),
        d in prop::collection::vec(any::<f64>().prop_filter("конечные", |x| x.is_finite()), 1..6),
        t in prop_oneof![Just(0.0), 1e-10..1e10f64, 1e200..1e300f64],
        w in prop_oneof![1e-6..1e6f64, 1e-300..1e300f64],
    ) {
        let (n, m) = (term(vec![p(&c)], t), term(vec![p(&d)], 0.0));
        for (num, den) in [
            (vec![n.clone()], vec![m.clone()]),
            (vec![n.clone(), m.clone()], vec![m, n]),
        ] {
            let Ok(ch) = Channel::new(&num, &den) else { continue };
            let q = ch.at(w).unwrap();
            for v in [q.modulus(), q.level(), q.nyquist().map(|z| z.re), q.popov().map(|z| z.im)] {
                prop_assert!(v.is_err() || v.unwrap().is_finite());
            }
            let f = Phase::track(&ch, 10.0, &()).unwrap();
            for w in [w, 1e-3, 1.0] {
                let v = f.at(&ch.at(w).unwrap()).degrees;
                prop_assert!(v.is_err() || v.unwrap().is_finite());
            }
        }
    }
}

/// Регрессия: участок с запаздыванием, известным лишь границей, отсеивался по
/// углу центра круга, и первая критическая частота 8,095 терялась.
#[test]
fn first_critical_frequency_is_not_skipped() {
    let num = [
        term(
            vec![
                p(&[0.782_007_202_790_079_5, 1.0]),
                p(&[0.242_677_991_326_528_48, 1.0]),
                p(&[-0.130_969]),
            ],
            0.0,
        ),
        term(vec![p(&[1.521_728])], 2.661_373_743_223_017_6),
    ];
    let ch = Channel::new(&num, &[term(vec![p(&[22.995_68])], 2.901_796_881_632_114_5)]).unwrap();
    let phase = Phase::track(&ch, 1e2, &()).unwrap();
    let m = margins(&phase, Range::new(1e-2, 30.0).unwrap(), &()).unwrap();
    let c = m.critical.value().unwrap();
    assert!((c.omega - 8.095).abs() < 1e-3 && c.turn == 180.0, "{c:?}");
}

/// Регрессия: у обхода полюса 8,72 остаток вдали от центра тонул в ошибке f64,
/// и таблица называла касанием частоту 0,0124, где |M| ≈ 0,04.
#[test]
fn tail_of_a_detour_is_not_a_touch() {
    let den = vec![
        p(&[1.0, 0.001_661_752_784_472_334, 0.000_154_824_349_842_266_07]),
        p(&[1.0, 0.0, 76.101_157_213_930_42]),
    ];
    let num = vec![p(&[0.005_448_193_241_706_865, 0.0])];
    let ch = Channel::new(&[term(num, 0.0)], &[term(den, 0.0)]).unwrap();
    let phase = Phase::track(&ch, 1e2, &()).unwrap();
    let t = frequency_table(&phase, Range::TABLE, &()).unwrap();
    let cut = t.cut.value().unwrap();
    assert!((cut.omega - 8.723_6).abs() < 1e-3 && !cut.touch, "{cut:?}");
}

/// Найквист целиком конечен, а отметки и полюсы на месте.
#[test]
fn curves_of_a_closed_loop() {
    // Φ: знаменатель p(p + 1) + 2e^(−0,3p) + 0,5p·e^(−0,1p)
    let den = [
        term(vec![p(&[1.0, 0.0]), p(&[1.0, 1.0])], 0.0),
        term(vec![p(&[2.0])], 0.3),
        term(vec![p(&[0.5, 0.0])], 0.1),
    ];
    let ch = Channel::new(&[term(vec![p(&[2.0])], 0.3)], &den).unwrap();
    let phase = Phase::track(&ch, 1e4, &()).unwrap();
    assert!(phase.gap(1e4).is_none());
    let field = Field { x: (-3.0, 2.0), y: (-2.0, 3.0), pixel: (0.01, 0.01) };
    let r = nyquist(&ch, false, 0.01, &field, &[1.0, 2.0], &[], &()).unwrap();
    assert!(r.points.iter().all(|q| q.at.unwrap().is_finite()));
    assert!(r.truncated.is_none());
    let b = bode(&phase, &grid(500).collect::<Vec<_>>(), &()).unwrap();
    assert!(b.points.iter().all(|q| q.level.is_ok() && q.phase.trust == Trust::Reliable));
}

/// Правило 4 ADR-0002: числа не зависят от числа потоков.
#[cfg(feature = "parallel")]
#[test]
fn threads_do_not_change_the_curve() {
    let ch = Channel::new(
        &[term(vec![p(&[2.0])], 0.4)],
        &[term(vec![p(&[1.0, 0.3, 1.0]), p(&[0.1, 1.0])], 0.0), term(vec![p(&[1.0])], 1.7)],
    )
    .unwrap();
    let phase = Phase::track(&ch, 1e2, &()).unwrap();
    let omegas: Vec<f64> = grid(5000).collect();
    let run = |threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| bode(&phase, &omegas, &()).unwrap())
    };
    let one = run(1);
    assert_eq!(one.points.len(), omegas.len());
    for threads in [2, 5, 16] {
        assert_eq!(run(threads), one, "{threads}");
    }
}
