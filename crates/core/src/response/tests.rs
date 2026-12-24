use super::*;
use crate::Poly;

fn poly(c: &[f64]) -> Bounded {
    Bounded::from(&Poly::new(c.to_vec()).unwrap())
}

fn make(num: &[f64], den: &[f64]) -> core::result::Result<RootResponse, Refusal> {
    RootResponse::new(&poly(num), &poly(den), &())
}

#[track_caller]
fn near(x: Estimate, want: f64, digits: f64) {
    assert!((x.value - want).abs() <= digits.max(x.error), "{x:?} ≠ {want}");
}

#[test]
fn m_k_082_first_order() {
    // W = 2/(p + 1): Φ = 2/(p + 3)
    let r = make(&[2.0], &[1.0, 3.0]).unwrap();
    assert_eq!((r.constant(), r.modes().len(), r.final_value()), (2.0 / 3.0, 1, Some(2.0 / 3.0)));
    let m = r.modes()[0];
    assert_eq!((m.pole, m.residue), (Complex::new(-3.0, 0.0), Complex::new(2.0, 0.0)));
    assert_eq!((m.is_pair(), m.amplitudes(), m.doubtful), (false, (-2.0 / 3.0, 0.0), false));
    near(r.step(2.0).unwrap(), 0.665_014_165_216, 5e-13);
    near(r.weight(2.0).unwrap(), 0.004_957_504_353, 5e-13);
    near(r.weight(1.0).unwrap(), 0.099_574_136_736, 5e-13);
    assert_eq!(r.weight(0.0).unwrap().value, 2.0);
    let h0 = r.step(0.0).unwrap();
    assert!(h0.value.abs() <= h0.error && h0.error < 1e-29, "{h0:?}");
}

#[test]
fn m_k_082_oscillatory_and_unstable() {
    // Φ = 4/(p² + p + 5): h = 0,8(1 − e^(−t/2)(cos ωt + sin ωt/(2ω))), ω = √19/2
    let r = make(&[4.0], &[1.0, 1.0, 5.0]).unwrap();
    let w = 19.0_f64.sqrt() / 2.0;
    let (a, b) = r.modes()[0].amplitudes();
    assert!(r.modes().len() == 1 && r.modes()[0].is_pair() && r.modes()[0].pole.im > 0.0);
    assert!((a + 0.8).abs() < 1e-15 && (b + 0.4 / w).abs() < 1e-15, "{a} {b}");
    for t in [0.1, 1.0, 6.0, 40.0] {
        let want = 0.8 * (1.0 - exp(-t / 2.0) * (cos(w * t) + sin(w * t) / (2.0 * w)));
        near(r.step(t).unwrap(), want, 1e-15);
        near(r.weight(t).unwrap(), 4.0 / w * exp(-t / 2.0) * sin(w * t), 1e-15);
    }
    // 1/(p − 1): e^t − 1, предела нет, хотя Φ(0) = −1
    let r = make(&[1.0], &[1.0, -1.0]).unwrap();
    assert_eq!((r.constant(), r.final_value()), (-1.0, None));
    near(r.step(3.0).unwrap(), expm1(3.0), 1e-14);
    assert_eq!(r.step(1e3), Err(Error::RangeHigh));
    // пара на оси: 1 − cos 2t, предела тоже нет
    let r = make(&[4.0], &[1.0, 0.0, 4.0]).unwrap();
    assert_eq!(r.final_value(), None);
    near(r.step(1.3).unwrap(), 1.0 - cos(2.6), 1e-15);
}

#[test]
fn m_k_083_refusals_in_order() {
    let err = |n: &[f64], d: &[f64]| make(n, d).unwrap_err();
    assert_eq!(err(&[1.0], &[0.0, 0.0]), Refusal::Calc(Error::ZeroPolynomial));
    assert_eq!(err(&[0.0], &[1.0, 1.0]), Refusal::Calc(Error::ZeroChannel));
    assert_eq!(err(&[1.0, 2.0], &[1.0, 3.0]), Refusal::ImproperFraction);
    assert_eq!(err(&[1.0], &[2.0]), Refusal::ImproperFraction);
    assert_eq!(err(&[1.0], &[1.0, 1.0, 0.0]), Refusal::PoleAtZero);
    // 3/(p + 2)²: кратный полюс
    assert_eq!(err(&[3.0], &[1.0, 4.0, 4.0]), Refusal::ClosePoles);
    // порог 10⁻³ большего модуля: (p + 1)(p + 1 + d)
    let two = |d: f64| make(&[1.0], &[1.0, 2.0 + d, 1.0 + d]).err();
    assert_eq!((two(0.000_99), two(0.001_01)), (Some(Refusal::ClosePoles), None));
    // почти вещественная пара −1 ± j·4·10⁻⁴ — тоже
    assert_eq!(make(&[1.0], &[1.0, 2.0, 1.0 + 1.6e-7]).err(), Some(Refusal::ClosePoles));
    // а 3/((p + 2)² + 3) — нет
    assert!(make(&[3.0], &[1.0, 4.0, 7.0]).is_ok());
    let stop = std::sync::atomic::AtomicBool::new(true);
    let den = poly(&[1.0, 6.0, 11.0, 6.0]);
    assert_eq!(RootResponse::new(&poly(&[1.0]), &den, &stop), Err(Refusal::Calc(Error::Cancelled)));
    let codes = [
        Refusal::ImproperFraction,
        Refusal::PoleAtZero,
        Refusal::ClosePoles,
        Refusal::RootsNotSeparated,
    ];
    assert_eq!(codes.map(Refusal::code), ["CORE-080", "CORE-081", "CORE-082", "CORE-083"]);
    assert_eq!(Refusal::Calc(Error::Cancelled).to_string(), "CORE-014");
    let r = make(&[1.0], &[1.0, 1.0]).unwrap();
    for t in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!((r.step(t), r.weight(t)), (Err(Error::OutOfDomain), Err(Error::OutOfDomain)));
    }
}

/// Полюсы на самом пороге близости: вычеты порядка 10⁶, но граница честна и
/// лучше допуска таблицы.
#[test]
fn m_k_082_close_poles_keep_their_bound() {
    // 1/((p + 1)(p + 1,002)(p + 1,004)): вычеты 1,25·10⁵; t²/2·e^(−t) в пределе
    let den =
        poly(&[1.0, 1.0]).mul(&poly(&[1.0, 1.002])).unwrap().mul(&poly(&[1.0, 1.004])).unwrap();
    let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
    assert!(r.modes().iter().any(|m| m.residue.abs() > 1e5));
    // mpmath, 40 знаков: полюсы — корни многочлена с десятичными 1,002 и 1,004
    let w = r.weight(2.0).unwrap();
    assert!((w.value - 0.269_590_406_141).abs() < 1e-10 && w.error < 1e-10, "{w:?}");
    let h0 = r.step(0.0).unwrap();
    assert!(h0.value.abs() <= h0.error && h0.error < 1e-13, "{h0:?}");
    // время в другом масштабе: порядок 60 и полюсы 10⁹
    let far = make(&[1e27], &[1.0, 6e9, 11e18, 6e27]).unwrap();
    let unit = make(&[1.0], &[1.0, 6.0, 11.0, 6.0]).unwrap();
    let (a, b) = (far.step(2e-9).unwrap(), unit.step(2.0).unwrap());
    assert!((a.value - b.value).abs() < 1e-15, "{a:?} {b:?}");
}

#[test]
fn m_k_084_deviation() {
    let r = make(&[2.0], &[1.0, 3.0]).unwrap();
    let t: Vec<f64> = (0..=200).map(|k| f64::from(k) * 0.01).collect();
    let mut h: Vec<f64> = t.iter().map(|&t| r.step(t).unwrap().value).collect();
    let d = r.deviation(&t, &h).unwrap();
    assert!(d.max == 0.0 && d.error < 1e-14 && d.at == 0.0, "{d:?}");
    h[70] += 1e-5;
    let d = r.deviation(&t, &h).unwrap();
    assert!((d.max - 1e-5).abs() < 1e-15 && d.at == t[70], "{d:?}");
    assert_eq!(r.deviation(&t, &h[1..]), Err(Error::LengthMismatch));
    assert_eq!(r.deviation(&[], &[]), Err(Error::LengthMismatch));
    h[3] = f64::NAN;
    assert_eq!(r.deviation(&t, &h), Err(Error::NotFinite));
}

/// Незатухающая составляющая при больших t: младшее слово угла учтено полностью,
/// и ошибка не больше заявленной (R-5.6b-6). Числа — mpmath, 40 знаков.
#[test]
fn m_k_082_long_undamped_motion() {
    let r = make(&[1.0], &[1.0, 0.0, 1.0]).unwrap();
    for (t, want) in [
        (1e7, 0.420_547_793_190_782_5),
        (1e8, 0.931_639_027_109_726),
        (3e8, -0.439_552_051_183_749_9),
        (1.2e9, -0.969_010_493_614_446_9),
        (1e12, -0.611_238_702_376_889_5),
    ] {
        let w = r.weight(t).unwrap();
        assert!((w.value - want).abs() <= w.error + 1e-16, "{t}: {w:?}");
        assert!(w.error < 1e-14, "{t}: {w:?}");
    }
    // 1/(p² + 2): β = √2, и младшее слово βt — до 10⁻⁵ рад
    let r = make(&[1.0], &[1.0, 0.0, 2.0]).unwrap();
    for (t, want) in [
        (1e7, -0.684_455_670_020_274_5),
        (1.2e9, -0.579_458_244_642_491_9),
        (3e10, 0.636_548_374_822_266_4),
        (7e10, -0.707_100_996_326_343_4),
    ] {
        let w = r.weight(t).unwrap();
        assert!((w.value - want).abs() <= w.error + 1e-16 && w.error < 1e-14, "{t}: {w:?}");
    }
    // (p + 1)/(p² + 1): cos t + sin t около нулей — ошибка от больших слагаемых
    let r = make(&[1.0, 1.0], &[1.0, 0.0, 1.0]).unwrap();
    for (t, want) in [
        (11.780972450961725, 6.066_069_247_704_001e-16),
        (128.01990063378406, 1.836_220_756_084_245e-14),
        (1048.5065481355934, -6.408_293_658_845_428e-14),
        (3165.939996655114, -5.018_212_040_650_869e-14),
    ] {
        let w = r.weight(t).unwrap();
        assert!((w.value - want).abs() <= w.error && w.error >= 5.0 * U, "{t}: {w:?}");
    }
}

/// Каждое слагаемое границы ошибки на месте: сдвиг полюса, кривизна D у близких
/// полюсов, Φ(0).
#[test]
fn m_k_082_every_part_of_the_bound_is_present() {
    let den =
        poly(&[1.0, 1.0]).mul(&poly(&[1.0, 1.002])).unwrap().mul(&poly(&[1.0, 1.004])).unwrap();
    let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
    let e = r.modes()[0].exact;
    // соседи в 0,002: относительный сдвиг вычета — не меньше δ/0,002
    assert!(e.pole_error > 0.0 && e.step_error >= e.step.abs() * e.pole_error / 0.002);
    assert!(r.dc_error >= 8.0 * U_DD * r.constant().abs());
    // незатухающая пара: ошибка растёт как δ·t
    let r = make(&[1.0], &[1.0, 0.0, 1.0]).unwrap();
    let m = r.modes()[0];
    let t = 1e18;
    let least = 2.0 * m.step.abs() * m.exact.pole_error * t;
    assert!(least > 1e-14 && r.step(t).unwrap().error >= least, "{least:e}");
}

/// Скопление полюсов, у которого верных цифр не остаётся, — отказ, хотя соседние
/// дальше 10⁻³ друг от друга (R-5.6b-7).
#[test]
fn m_k_083_a_crowd_of_poles_is_refused() {
    let crowd = |count: u32, gap: f64| {
        let one = |k: u32| poly(&[1.0, 1.0 + gap * f64::from(k)]);
        let den = (1..count).fold(one(0), |d, k| d.mul(&one(k)).unwrap());
        RootResponse::new(&poly(&[1.0]), &den, &())
    };
    assert_eq!(crowd(6, 0.0015).err(), Some(Refusal::ClosePoles));
    for (count, gap) in [(3, 0.0015), (4, 0.05), (6, 0.2)] {
        let r = crowd(count, gap).unwrap();
        let h = r.step(2.0).unwrap();
        assert!(h.error < 1e-6 * h.value, "{count} {gap}: {h:?}");
    }
    // растущая составляющая и сильно разные полюсы — не повод для отказа
    assert!(make(&[1.0], &[1.0, -1.0]).is_ok() && make(&[1.0], &[1.0, 1e6, 1.0]).is_ok());
}

/// Быстрое скопление рядом с медленным полюсом: в h его закрывает медленный, а
/// у w верных цифр не остаётся (R-5.6b-11).
#[test]
fn m_k_083_a_fast_crowd_spoils_the_weight() {
    let with_slow = |count: u32, gap: f64| {
        let one = |k: u32| poly(&[1.0, 6745.0 * (1.0 + gap * f64::from(k))]);
        let den = (0..count).fold(poly(&[1.0, 1.0]), |d, k| d.mul(&one(k)).unwrap());
        let top = den.poly().coeffs().last().unwrap().to_f64();
        RootResponse::new(&poly(&[top]), &den, &())
    };
    assert_eq!(with_slow(5, 0.0015).err(), Some(Refusal::ClosePoles));
    // те же полюсы порознь и медленный рядом с быстрым — не скопление
    for r in [with_slow(5, 0.3), with_slow(1, 0.0)] {
        let r = r.unwrap();
        let w = r.weight(1.0).unwrap();
        assert!(w.error < 1e-9 * w.value, "{w:?}");
    }
}

/// Обратный случай: у w всё закрывает быстрая составляющая, а h испорчена
/// медленным скоплением.
#[test]
fn m_k_083_a_slow_crowd_spoils_the_step() {
    // 1/Π(p + aₖ) + 10⁶/(p + 10⁴)
    let one = |k: u32| poly(&[1.0, 1.0 + 0.0015 * f64::from(k)]);
    let crowd = (1..5).fold(one(0), |d, k| d.mul(&one(k)).unwrap());
    let fast = poly(&[1.0, 1e4]);
    let num = fast.add(&crowd.mul(&poly(&[1e6])).unwrap()).unwrap();
    let den = crowd.mul(&fast).unwrap();
    assert_eq!(RootResponse::new(&num, &den, &()).err(), Some(Refusal::ClosePoles));
}
