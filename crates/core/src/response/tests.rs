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
    let m = &r.modes()[0];
    assert_eq!((m.pole, m.multiplicity), (Complex::new(-3.0, 0.0), 1));
    assert_eq!(m.residue, [Complex::new(2.0, 0.0)]);
    assert_eq!((m.is_pair(), m.amplitudes(0), m.doubtful), (false, (-2.0 / 3.0, 0.0), false));
    assert_eq!((m.weight_amplitudes(0), m.amplitudes(1)), ((2.0, 0.0), (0.0, 0.0)));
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
    let (a, b) = r.modes()[0].amplitudes(0);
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
    // три группы по двадцать: верных цифр в double-double не остаётся
    let side = |a: f64| Bounded::product(&[&poly(&[1.0, a]); 20]).unwrap();
    let den = side(1.0).mul(&side(2.0)).unwrap().mul(&side(5.0)).unwrap();
    let lost = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap_err();
    assert!(matches!(lost, Refusal::ClosePoles | Refusal::RootsNotSeparated), "{lost:?}");
    let stop = std::sync::atomic::AtomicBool::new(true);
    let den = poly(&[1.0, 6.0, 11.0, 6.0]);
    assert_eq!(RootResponse::new(&poly(&[1.0]), &den, &stop), Err(Refusal::Calc(Error::Cancelled)));
    let codes = [Refusal::ImproperFraction, Refusal::ClosePoles, Refusal::RootsNotSeparated];
    assert_eq!(codes.map(Refusal::code), ["CORE-080", "CORE-082", "CORE-083"]);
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
    assert!(r.modes().iter().any(|m| m.residue[0].abs() > 1e5));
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
        assert!((w.value - want).abs() <= w.error, "{t}: {w:?}");
        // в начале точнее ряд, дальше — ошибка от слагаемых порядка единицы
        assert!(t < 100.0 || w.error >= 5.0 * U, "{t}: {w:?}");
    }
}

fn power(c: &[f64], n: usize) -> Bounded {
    Bounded::product(&vec![&poly(c); n]).unwrap()
}

/// Каждое слагаемое границы ошибки простого полюса на месте: сдвиг полюса,
/// кривизна D у близких полюсов.
#[test]
fn m_k_082_every_part_of_the_bound_is_present() {
    let den =
        poly(&[1.0, 1.0]).mul(&poly(&[1.0, 1.002])).unwrap().mul(&poly(&[1.0, 1.004])).unwrap();
    let group = |z: Complex| {
        let found = roots::find(&den, &()).unwrap();
        let near = |g: &&Group| (g.center - z).abs() < 1e-4;
        *found.groups().iter().find(near).unwrap()
    };
    let one = simple(&poly(&[1.0]), &den, &group(Complex::new(-1.0, 0.0)), 0.002).unwrap();
    let e = one.unwrap();
    // соседи в 0,002: относительный сдвиг вычета — не меньше δ/0,002
    assert!(e.pole_error > 0.0 && e.step_error >= e.step.abs() * e.pole_error / 0.002);
    // сосед ближе, чем отличима ошибка корня, — простым полюс не считается
    let g = group(Complex::new(-1.0, 0.0));
    assert_eq!(simple(&poly(&[1.0]), &den, &g, 1e3 * e.pole_error), Ok(None));
    // незатухающая пара: ошибка растёт как δ·t
    let den = poly(&[1.0, 0.0, 1.0]);
    let g = roots::find(&den, &()).unwrap().groups()[0];
    let m = simple(&poly(&[1.0]), &den, &g, 2.0).unwrap().unwrap();
    let least = 2.0 * m.step.abs() * m.pole_error * 1e18;
    assert!(least > 1e-14 && m.at(1e18, false).1 >= least, "{least:e}");
}

/// IMP-005: 1/(p + 1)ᵐ. h = 1 − e^(−t)·Σ_{k<m} t^k/k!, w = t^(m−1)·e^(−t)/(m − 1)!,
/// и формула содержит слагаемые t^k·e^(−t).
#[test]
fn m_k_083_multiple_real_pole() {
    for m in [2, 3, 5, 8, 12, 20] {
        let r = RootResponse::new(&poly(&[1.0]), &power(&[1.0, 1.0], m), &()).unwrap();
        assert_eq!((r.modes().len(), r.constant(), r.final_value()), (1, 1.0, Some(1.0)));
        let mode = &r.modes()[0];
        assert_eq!((mode.pole, mode.multiplicity), (Complex::new(-1.0, 0.0), m));
        assert!(!mode.approximate && !mode.is_pair());
        let mut factorial = 1.0;
        for k in 0..m {
            factorial *= k.max(1) as f64;
            let want = if k + 1 == m { 1.0 / factorial } else { 0.0 };
            // остальные коэффициенты весовой — ноль, а не шум
            assert!((mode.weight_amplitudes(k).0 - want).abs() <= 1e-15 * want, "{m} {k}");
            assert!((mode.amplitudes(k).0 + 1.0 / factorial).abs() <= 1e-15 / factorial);
        }
        for t in [0.0, 1e-3, 0.7, 3.0, 11.0, 60.0] {
            // Σ_{k ≥ m} t^k/k!: без вычитания
            let mut term = 1.0;
            let mut tail = 0.0;
            for k in 0..400 {
                if k >= m {
                    tail += term;
                }
                term *= t / (k + 1) as f64;
            }
            let last = (1..m).fold(1.0, |p, k| p * t / k as f64);
            let (h, w) = (r.step(t).unwrap(), r.weight(t).unwrap());
            let (h0, w0) = (tail * exp(-t), last * exp(-t));
            assert!((h.value - h0).abs() <= 3e-15 * h0 + h.error, "{m} {t}: {h:?} {h0}");
            assert!((w.value - w0).abs() <= 3e-15 * w0 + w.error, "{m} {t}: {w:?} {w0}");
            assert!(h.error <= 1e-14 && w.error <= 1e-14, "{m} {t}: {h:?} {w:?}");
        }
    }
    // h(0) по формуле — проверка самих коэффициентов
    let r = RootResponse::new(&poly(&[1.0]), &power(&[1.0, 0.4, 2.0], 3), &()).unwrap();
    assert!(r.formula(0.0).abs() < 1e-15);
    for t in [0.5, 4.0] {
        assert!((r.formula(t) - r.step(t).unwrap().value).abs() < 1e-14, "{t}");
    }
    // коэффициенты с округлением: (0,1p + 1)³ кубом в double-double не является
    let r = RootResponse::new(&poly(&[1.0]), &power(&[0.1, 1.0], 3), &()).unwrap();
    assert_eq!(r.modes()[0].multiplicity, 3);
    assert!((r.modes()[0].weight_amplitudes(2).0 - 500.0).abs() < 1e-12);
    near(r.step(0.2).unwrap(), 1.0 - 5.0 * exp(-2.0), 1e-15);
}

/// Кратная пара: 1/(p² + 1)² — sin t/2 − t·cos t/2, в том числе при больших t;
/// и затухающая.
#[test]
fn m_k_083_multiple_pair() {
    let r = RootResponse::new(&poly(&[1.0]), &power(&[1.0, 0.0, 1.0], 2), &()).unwrap();
    let m = &r.modes()[0];
    assert_eq!((r.modes().len(), m.multiplicity, r.final_value()), (1, 2, None));
    assert_eq!((m.pole, m.is_pair()), (Complex::new(0.0, 1.0), true));
    let close = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() + (a.1 - b.1).abs() < 1e-15;
    assert!(
        close(m.weight_amplitudes(0), (0.0, 0.5)) && close(m.weight_amplitudes(1), (-0.5, 0.0))
    );
    // h = 1 − cos t − t·sin t/2
    assert!(close(m.amplitudes(0), (-1.0, 0.0)) && close(m.amplitudes(1), (0.0, -0.5)));
    for t in [0.01, 1.0, 30.0, 4096.0, 1e6] {
        let want = 0.5 * (sin(t) - t * cos(t));
        near(r.weight(t).unwrap(), want, 2e-15 * (1.0 + t));
        near(r.step(t).unwrap(), 1.0 - cos(t) - 0.5 * t * sin(t), 2e-15 * (1.0 + t));
    }
    // затухание есть, но доказать его нельзя: предел не обещается
    let den = power(&[1.0, 2e-20, 1.0], 2);
    assert_eq!(RootResponse::new(&poly(&[1.0]), &den, &()).unwrap().final_value(), None);
    // ((p + 1)² + 4)³ в точке из mpmath: свёртка трёх e^(−t)·sin 2t/2
    let r = RootResponse::new(&poly(&[1.0]), &power(&[1.0, 2.0, 5.0], 3), &()).unwrap();
    let t = 1.5_f64;
    let x = 2.0 * t;
    // w = e^(−t)·((3 − x²)·sin x − 3x·cos x)/(8·2⁵)
    let want = exp(-t) * ((3.0 - x * x) * sin(x) - 3.0 * x * cos(x)) / 256.0;
    near(r.weight(t).unwrap(), want, 1e-17);
    assert_eq!(r.final_value(), Some(1.0 / 125.0));
}

/// Интеграторы: полюс в нуле даёт степени t. 1/(p²(p + 1)):
/// h = t²/2 − t + 1 − e^(−t).
#[test]
fn m_k_083_poles_at_zero() {
    let r = make(&[1.0], &[1.0, 1.0, 0.0, 0.0]).unwrap();
    let at = r.modes().iter().find(|m| m.pole == Complex::ZERO).unwrap();
    assert_eq!((at.multiplicity, r.final_value()), (2, None));
    assert_eq!(at.residue, [Complex::new(-1.0, 0.0), Complex::ONE]);
    // свободный член — отдельно
    assert_eq!(at.step, [Complex::ZERO, Complex::new(-1.0, 0.0), Complex::new(0.5, 0.0)]);
    assert!((r.constant() - 1.0).abs() < 1e-15);
    for t in [1e-4, 0.3, 2.0, 50.0] {
        let want = if t < 1e-3 {
            t * t * t / 6.0 * (1.0 - t / 4.0 * (1.0 - t / 5.0 * (1.0 - t / 6.0)))
        } else {
            t * t / 2.0 - t - expm1(-t)
        };
        near(r.step(t).unwrap(), want, 2e-15 * want + 3e-16);
        // формула для показа — та же функция
        assert!((r.formula(t) - want).abs() < 1e-14 * (1.0 + want));
    }
    assert_eq!(r.formula(0.0), 0.0);
    // свободный член при паре: 1/(p(p² + p + 1)), h = t − 1 + …
    let r = make(&[1.0], &[1.0, 1.0, 1.0, 0.0]).unwrap();
    assert!((r.constant() + 1.0).abs() < 1e-15 && r.formula(0.0).abs() < 1e-15);
    assert!((r.formula(3.0) - r.step(3.0).unwrap().value).abs() < 1e-14);
    // одни интеграторы: 3/p⁴
    let r = make(&[3.0], &[1.0, 0.0, 0.0, 0.0, 0.0]).unwrap();
    near(r.weight(2.0).unwrap(), 4.0, 1e-15);
    near(r.step(2.0).unwrap(), 2.0, 1e-15);
    assert_eq!((r.constant(), r.modes()[0].multiplicity), (0.0, 4));
}

/// Две группы, которые поиск корней не разделяет: приближения разбросаны на 10⁻²,
/// а центры и коэффициенты в формуле — точные. 1/((p + 1)¹⁰(p + 2)¹⁰): вычеты —
/// целые, 24310 = C(17, 8).
#[test]
fn m_k_083_groups_the_root_finder_cannot_separate() {
    let den = power(&[1.0, 1.0], 10).mul(&power(&[1.0, 2.0], 10)).unwrap();
    let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
    let shape: Vec<_> = r.modes().iter().map(|m| (m.multiplicity, m.approximate)).collect();
    assert_eq!(shape, [(10, false), (10, false)]);
    for (m, (at, sign)) in r.modes().iter().zip([(-1.0, -1.0), (-2.0, 1.0)]) {
        assert!((m.pole.re - at).abs() < 1e-14, "{m:?}");
        for (k, want) in [48620.0, 24310.0, 5720.0].into_iter().enumerate() {
            let sign = if at == -1.0 && k % 2 == 1 { 1.0 } else { sign };
            let got = m.weight_amplitudes(k).0;
            assert!((got - sign * want).abs() < 1e-9 * want, "{at} {k}: {got}");
        }
    }
    assert_eq!(r.final_value(), Some(1.0 / 1024.0));
    // отказа нет и ошибка мала там, где само значение — 10⁻⁴
    let h = r.step(5.0).unwrap();
    assert!(h.error < 1e-14 * h.value, "{h:?}");
}

/// Числитель сокращает часть кратного полюса: старшие степени t исчезают.
#[test]
fn m_k_083_numerator_shares_the_pole() {
    // (p + 1)²/((p + 1)⁴(p + 3)) = 1/((p + 1)²(p + 3))
    let den = power(&[1.0, 1.0], 4).mul(&poly(&[1.0, 3.0])).unwrap();
    let r = RootResponse::new(&power(&[1.0, 1.0], 2), &den, &()).unwrap();
    let plain = power(&[1.0, 1.0], 2).mul(&poly(&[1.0, 3.0])).unwrap();
    let s = RootResponse::new(&poly(&[1.0]), &plain, &()).unwrap();
    let m = &r.modes()[0];
    assert_eq!((m.multiplicity, m.residue[2], m.residue[3]), (4, Complex::ZERO, Complex::ZERO));
    assert!((m.residue[1].re - 0.5).abs() < 1e-15 && (m.residue[0].re + 0.25).abs() < 1e-15);
    for t in [0.1, 1.0, 7.0] {
        near(r.step(t).unwrap(), s.step(t).unwrap().value, 1e-15);
        near(r.weight(t).unwrap(), s.weight(t).unwrap().value, 1e-15);
    }
}

/// Полюсы сближаются до слияния: ответ меняется плавно, граница не растёт.
/// 1/((p + 1)(p + 1 + d)): w = e^(−t)·(1 − e^(−dt))/d.
#[test]
fn m_k_083_poles_merge_smoothly() {
    for k in 0..=170 {
        let d = crate::math::exp10(-f64::from(k) / 10.0);
        let den = poly(&[1.0, 1.0]).mul(&poly(&[1.0, 1.0 + d])).unwrap();
        let d = (1.0 + d) - 1.0;
        let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
        for t in [0.01, 1.0, 9.0] {
            let want = exp(-t) * if d == 0.0 { t } else { -expm1(-d * t) / d };
            let w = r.weight(t).unwrap();
            assert!((w.value - want).abs() <= 1e-15 * want + w.error, "{d:e} {t}: {w:?} {want}");
            assert!(w.error <= 2e-11 && (d > 1e-7 || w.error <= 1e-15), "{d:e} {t}: {w:?}");
        }
    }
    // пара у мнимой оси сходится к нулю: (1 − cos dt)/d² → t²/2
    for k in 0..=40 {
        let d = crate::math::exp10(-f64::from(k) / 2.0);
        let r = make(&[1.0], &[1.0, 0.0, d * d]).unwrap();
        let x = 0.5 * d * 3.0;
        let want = 4.5 * if x < 1e-8 { 1.0 } else { (sin(x) / x) * (sin(x) / x) };
        near(r.step(3.0).unwrap(), want, 2e-15);
        assert!(r.step(3.0).unwrap().error < 1e-14, "{d:e}");
    }
    // шесть полюсов: две тройки сходятся; корни при этом не разделяются
    let mut last: Option<f64> = None;
    for d in [1e-3, 1e-5, 1e-7, 1e-10, 1e-13, 0.0] {
        let den = power(&[1.0, 1.0], 3).mul(&power(&[1.0, 1.0 + d], 3)).unwrap();
        let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
        let w = r.weight(5.0).unwrap();
        // dw/dd ≈ −t/2·w
        let jump = last.map_or(0.0, |x| (w.value - x).abs());
        assert!(w.error < 1e-15 && jump <= 3.0 * 1e-3 * w.value, "{d:e} {w:?}");
        last = Some(w.value);
        assert_eq!(r.modes().iter().map(|m| m.multiplicity).sum::<usize>(), 6);
    }
    near(Estimate { value: last.unwrap(), error: 0.0 }, 3125.0 / 120.0 * exp(-5.0), 1e-15);
}

/// Формула для показа: полюсы, разница которых не видна, — один кратный; видна —
/// каждый свой, а неразделённые с видимой разницей названы приближёнными.
#[test]
fn m_k_083_formula_joins_invisible_differences() {
    let two = |d: f64| {
        let den = poly(&[1.0, 1.0]).mul(&poly(&[1.0, 1.0 + d])).unwrap();
        RootResponse::new(&poly(&[1.0]), &den, &()).unwrap()
    };
    let shape = |r: &RootResponse| {
        r.modes().iter().map(|m| (m.multiplicity, m.approximate)).collect::<Vec<_>>()
    };
    for d in [1e-7, 1e-9, 1e-12, 0.0] {
        let r = two(d);
        assert_eq!(shape(&r), [(2, false)], "{d:e}");
        assert!((r.modes()[0].weight_amplitudes(1).0 - 1.0).abs() < 1e-12);
    }
    assert_eq!(shape(&two(1e-4)), [(1, false), (1, false)]);
    // 0,49p² + 1,4p + 1 в f64 — почти вещественная пара
    let r = make(&[1.0], &[0.49, 1.4, 1.0]).unwrap();
    assert_eq!(shape(&r), [(2, false)]);
    assert!((r.modes()[0].weight_amplitudes(1).0 - 1.0 / 0.49).abs() < 1e-12);
    for t in [0.5, 3.0] {
        assert!((r.formula(t) - r.step(t).unwrap().value).abs() < 1e-14);
    }
    // почти двойной интегратор кратным не показывается: при больших t это колебания
    let r = make(&[1.0], &[1.0, 0.0, 1e-20]).unwrap();
    assert_eq!((shape(&r), r.modes()[0].is_pair()), (vec![(1, false)], true));
    // тройки в 10⁻⁴ друг от друга не разделены, а разница уже видна
    let den = power(&[1.0, 1.0], 3).mul(&power(&[1.0, 1.0 + 1e-4], 3)).unwrap();
    let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
    assert!(r.is_formula_approximate() && r.formula_error() < 1e-6, "{:e}", r.formula_error());
    assert_eq!(shape(&r), [(6, true)]);
}

/// Скопления, которые раньше были отказом: расстояния от 1,5·10⁻³ модуля.
#[test]
fn m_k_083_crowds_keep_their_digits() {
    let crowd = |count: u32, at: f64, gap: f64| {
        let one = |k: u32| poly(&[1.0, at * (1.0 + gap * f64::from(k))]);
        (1..count).fold(one(0), |d, k| d.mul(&one(k)).unwrap())
    };
    // h(2) — mpmath: 0,016462…; раньше выдавалось 0,016450 с границей 0,34
    let r = RootResponse::new(&poly(&[1.0]), &crowd(6, 1.0, 0.0015), &()).unwrap();
    let h = r.step(2.0).unwrap();
    assert!((h.value - 0.016_462).abs() < 5e-7 && h.error < 1e-15, "{h:?}");
    // быстрое скопление рядом с медленным полюсом: w и h
    let den = crowd(5, 6745.0, 0.0015).mul(&poly(&[1.0, 1.0])).unwrap();
    let top = den.poly().coeffs().last().unwrap().to_f64();
    let r = RootResponse::new(&poly(&[top]), &den, &()).unwrap();
    let w = r.weight(1.48e-5).unwrap();
    // mpmath, экспонента матрицы
    assert!((w.value - 7.715_119_223_347_78e-8).abs() < 1e-21 && w.error < 1e-20, "{w:?}");
    // медленное скопление под большой быстрой составляющей
    let (slow, fast) = (crowd(5, 1.0, 0.0015), poly(&[1.0, 1e4]));
    let num = fast.add(&slow.mul(&poly(&[1e6])).unwrap()).unwrap();
    let r = RootResponse::new(&num, &slow.mul(&fast).unwrap(), &()).unwrap();
    let whole = r.step(3.0).unwrap();
    assert!(whole.error < 1e-13 * whole.value, "{whole:?}");
    // растущая составляющая и сильно разные полюсы — не повод для отказа
    assert!(make(&[1.0], &[1.0, -1.0]).is_ok() && make(&[1.0], &[1.0, 1e6, 1.0]).is_ok());
}

/// Порядок 55 и 58: при общем масштабе старшие степени уходили ниже 2⁻¹⁰²², и
/// настоящая ошибка была больше границы в 215 и 170 раз (R-5.6b-17). Числа — mpmath,
/// неполные дроби, 400 знаков; коэффициенты — точные двоичные.
#[test]
fn m_k_082_bound_holds_at_high_order() {
    let first = [
        power(&[1.0, 1.5], 9),
        power(&[1.0, 0.1875, 0.5625], 5),
        power(&[1.0, -0.125, 0.25], 10),
        power(&[1.0, -0.0625, 0.0625], 8),
    ];
    let second = [
        power(&[1.0, 0.125, 0.25], 11),
        power(&[1.0, 1.25], 8),
        power(&[1.0, 0.015_625, 0.015_625], 6),
        power(&[1.0, 0.031_25, 0.062_5], 8),
    ];
    let cases = [
        (first, 40.0, 77_207_573_310.192_95, 84_239_246_646.004_43),
        (second, 60.0, 2.180_129_043_393_827e19, 1.578_200_673_909_174_3e19),
    ];
    for (parts, t, h, w) in cases {
        let den = Bounded::product(&parts.each_ref()).unwrap();
        let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
        for (x, want) in [(r.step(t).unwrap(), h), (r.weight(t).unwrap(), w)] {
            // само ожидание округлено до f64
            assert!((x.value - want).abs() <= x.error + U * want, "{t}: {x:?} {want}");
            assert!(x.error < 1e-11 * want, "{t}: {x:?}");
        }
    }
}

/// Коэффициент, ушедший при масштабировании ниже 2⁻¹⁰²², теряет цифры, и мажоранта
/// об этом знает.
#[test]
fn m_k_082_scaling_keeps_a_floor_under_the_errors() {
    let p = Scaled::new(&power(&[1.0, 1.0], 40), 40);
    assert!(p.m.iter().all(|m| *m >= FLOOR), "{:?}", p.m);
    assert!(p.a.iter().any(|a| a.abs().to_f64() < f64::MIN_POSITIVE));
}

/// Быстрый полюс вдали не мешает: радиусы берутся и от масштаба самого скопления
/// (R-5.6b-16). h(T) = 1 − 2/e с точностью до s/T.
#[test]
fn m_k_083_far_fast_pole_is_not_a_refusal() {
    for (slow, fast) in [(1.0, 1e-6), (1.0, 2e-7), (1.0, 1e-9), (100.0, 1e-5), (1e3, 1e-4)] {
        let den = power(&[slow, 1.0], 2).mul(&poly(&[fast, 1.0])).unwrap();
        let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
        let h = r.step(slow).unwrap();
        near(h, 1.0 - 2.0 * exp(-1.0), fast / slow);
        assert!(h.error < 1e-15, "{slow} {fast}: {h:?}");
        let shape: Vec<_> = r.modes().iter().map(|m| (m.multiplicity, m.doubtful)).collect();
        assert_eq!(shape, [(2, false), (1, false)]);
    }
}

/// Формула для показа начинается с нуля: у близких полюсов выбирается запись,
/// которая теряет меньше цифр, и видимая разница помечена (R-5.6b-18).
#[test]
fn m_k_083_formula_starts_at_zero() {
    let crowd = |count: u32, gap: f64| {
        let one = |k: u32| poly(&[1.0, 1.0 + gap * f64::from(k)]);
        let den = (1..count).fold(one(0), |d, k| d.mul(&one(k)).unwrap());
        RootResponse::new(&poly(&[1.0]), &den, &()).unwrap()
    };
    // раньше h(0) по формуле — 616, 0,97 и −189
    for (count, gap, most) in [(4, 1e-5, 1e-9), (6, 1e-3, 1e-4), (8, 3e-3, 1e-3)] {
        let r = crowd(count, gap);
        assert!(r.formula(0.0).abs() < most, "{count} {gap}: {}", r.formula(0.0));
        assert_eq!(r.modes().len(), 1);
        for t in [0.0, 0.5, 2.0, 7.0] {
            let h = r.step(t).unwrap().value;
            assert!((r.formula(t) - h).abs() <= 1.01 * r.formula_error(), "{count} {gap} {t}");
        }
        assert_eq!(r.is_formula_approximate(), gap > 1e-4, "{:e}", r.formula_error());
    }
    // разделённые полюсы остаются отдельными и точными
    let r = crowd(3, 1e-2);
    assert_eq!(r.modes().len(), 3);
    assert!(!r.is_formula_approximate() && r.formula(0.0).abs() < 1e-11);
    // весовая по формуле — та же кривая
    assert!((r.weight_formula(1.0) - r.weight(1.0).unwrap().value).abs() < 1e-11);
}

/// Окно проверки идёт до затухания, а не до десяти периодов (R-5.6b-19).
#[test]
fn m_k_083_slow_decay_is_checked_to_its_end() {
    let pair = |w: f64, z: f64| power(&[1.0, 2.0 * z * w, w * w], 6);
    let den = Bounded::product(&[&pair(1.0, 1e-3), &pair(1.3, 1e-3), &pair(1.6, 1e-3)]).unwrap();
    let lost = RootResponse::new(&poly(&[1.0]), &den, &());
    assert_eq!(lost.unwrap_err(), Refusal::ClosePoles);
    // слабое затухание само по себе не помеха; h(1000) — mpmath
    let r = RootResponse::new(&poly(&[1.0]), &power(&[1.0, 0.02, 1.0], 3), &()).unwrap();
    near(r.step(1e3).unwrap(), 4.445_237_150_510_796, 1e-14);
    // пара на самой оси среди скоплений: поиск корней отдаёт её с Re p ≈ −10⁻⁶|p|, и
    // это шум, а не затухание длиной 10⁹
    let axis = [
        1.795_509_924_824_455_7e-4,
        1.795_51e-4,
        1.795_509_924_824_453_5e-4,
        1.795_51e-4,
        1.795_509_924_824_453_2e-4,
    ];
    let mut parts: Vec<Bounded> = axis.iter().map(|a| poly(&[1.0, 0.0, *a])).collect();
    let near = [0.0138, 0.013_756_7, 0.123_241_748_619_683_93, 0.1232, 0.123_241_708_226_161_22];
    parts.extend(near.iter().map(|a| poly(&[1.0, *a])));
    parts.push(poly(&[1.0, 0.015_964_5, 7.992_06e-5]));
    parts.push(poly(&[1.0, 0.0161, 7.61e-5]));
    parts.extend((0..8).map(|_| poly(&[1.0, 0.0858, 0.184])));
    parts.push(poly(&[1.0, 0.085_822_7, 0.184_138]));
    parts.push(poly(&[1.0, 0.085_822_651_072_557_38, 0.184_138_185_928_048_3]));
    parts.push(poly(&[1.0, 0.085_82, 0.1841]));
    let den = Bounded::product(&parts.iter().collect::<Vec<_>>()).unwrap();
    let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
    assert!(r.weight.window().1 < 1e5, "{:?}", r.weight.window());
    // за окном числа без верных цифр нет: раньше было «1 ± 1,5·10¹⁶»
    let r = RootResponse::new(&poly(&[1.0]), &power(&[1.0, 0.0, 1.0], 3), &()).unwrap();
    assert!(r.step(1e6).unwrap().error < 1.0);
    assert_eq!(r.step(1e8), Err(Error::StepAccuracy));
    assert_eq!(r.weight(1e9), Err(Error::StepAccuracy));
}

/// Потеря видна по любой из двух кривых, в том числе только по w: медленный полюс в
/// h закрывает быстрое скопление.
#[test]
fn m_k_083_loss_is_looked_for_in_both_curves() {
    let one = |v: f64, e: f64| (Dd::from(v), e);
    let good = [one(1.0, 1e-9), one(1.0, 1e-9)];
    assert!(!is_lost(&[good, good]));
    assert!(is_lost(&[good, [one(1.0, 1e-5), one(1.0, 0.0)]]));
    assert!(is_lost(&[good, [one(1.0, 0.0), one(1.0, 1e-5)]]));
    assert!(is_lost(&[good, [one(1.0, 0.0), one(1.0, f64::INFINITY)]]));
    // против наибольшего по кривой, а не в этот момент
    assert!(!is_lost(&[[one(1e-3, 1e-9), one(1e-3, 1e-9)], good]));
    // рост за пределы f64 — не потеря
    let grown = one(f64::INFINITY, f64::INFINITY);
    assert!(!is_lost(&[good, [grown, grown]]));
}

/// Кратный правый полюс уходит за f64 раньше, чем кончается окно медленного: это не
/// потеря цифр, и ответ до того момента есть.
#[test]
fn m_k_083_growth_beyond_f64_is_not_a_loss() {
    let den = power(&[1.0, -1.0], 2).mul(&power(&[1.0, 0.01], 2)).unwrap();
    let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
    assert_eq!(r.step(1e3), Err(Error::RangeHigh));
    assert_eq!(r.weight(1e3), Err(Error::RangeHigh));
    // при больших t — t·e^t/1,01²
    let w = r.weight(300.0).unwrap();
    assert!((w.value / (300.0 * exp(300.0) / 1.0201) - 1.0).abs() < 0.01, "{w:?}");
    let shape: Vec<_> = r.modes().iter().map(|m| (m.multiplicity, m.approximate)).collect();
    assert_eq!(shape, [(2, false), (2, false)]);
}

/// Множитель e^(ct) ниже 2⁻¹⁰²², а многочлен велик: граница не теряется
/// (R-5.6b-22). 1/(p + 1)¹², w(746) = 1,0358·10⁻³⁰⁰.
#[test]
fn m_k_082_bound_survives_underflow() {
    let r = RootResponse::new(&poly(&[1.0]), &power(&[1.0, 1.0], 12), &()).unwrap();
    for t in [700.0, 730.0, 746.0, 760.0] {
        let factorial = 39_916_800.0;
        let want = exp(11.0 * ln(t) - t / 2.0) / factorial * exp(-t / 2.0);
        let w = r.weight(t).unwrap();
        assert!((w.value - want).abs() <= w.error + 1e-12 * want, "{t}: {w:?} {want:e}");
    }
    // простой полюс с большим вычетом: 10²⁰·e^(−746) = 10⁻³⁰⁴
    let w = make(&[1e20], &[1.0, 1.0]).unwrap().weight(746.0).unwrap();
    let want = 1e20 * exp(-373.0) * exp(-373.0);
    assert!((w.value - want).abs() <= w.error + 1e-12 * want, "{w:?} {want:e}");
    // e^(−800) — ноль в f64, но не точный
    let r = make(&[1e-10], &[1.0, 1.0]).unwrap();
    let w = r.weight(800.0).unwrap();
    assert!(w.value == 0.0 && w.error > 0.0, "{w:?}");
}

/// Доказанный ноль свободного члена — точно ноль (R-5.6b-23).
#[test]
fn m_k_083_constant_term_is_exactly_zero() {
    let den = power(&[1.0, 0.0, 1.0], 2).mul(&poly(&[1.0, 0.0])).unwrap();
    let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
    assert_eq!((r.constant(), r.final_value()), (0.0, None));
    let den = power(&[1.0, 1.0], 2).mul(&poly(&[1.0, 0.0])).unwrap();
    let r = RootResponse::new(&poly(&[1.0, 0.0, 0.0]), &den, &()).unwrap();
    assert_eq!(r.constant(), 0.0);
    // а ненулевой остаётся: 1/(p²(p + 1)), h = t²/2 − t + 1 − e^(−t)
    let r = make(&[1.0], &[1.0, 1.0, 0.0, 0.0]).unwrap();
    assert_eq!(r.constant(), 1.0);
}

/// Метки «?» у доказанно кратного нет; потеря цифр называется раньше диапазона
/// (R-5.6b-26). Пара на оси остаётся на оси.
#[test]
fn m_k_083_proven_multiplicity_is_not_doubtful() {
    for den in [power(&[1.0, 1.0], 2), power(&[1.0, 0.2, 1.0], 3), power(&[1.0, 0.0, 2.0], 4)] {
        let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
        let m = &r.modes()[0];
        assert!(!m.doubtful && !m.approximate && m.multiplicity > 1, "{m:?}");
    }
    let r = RootResponse::new(&poly(&[1.0]), &power(&[1.0, 0.0, 2.0], 4), &()).unwrap();
    assert_eq!(r.modes()[0].pole.re, 0.0);
    let lost = RootResponse::new(&poly(&[1.0]), &power(&[1.0, 0.0, 1.0], 28), &());
    assert_eq!(lost.unwrap_err(), Refusal::ClosePoles);
}

/// h и w систем с медленными полюсами: mpmath, неполные дроби, 400 знаков.
const H27: [f64; 4] =
    [29_670.999_916_032_9, 4_004_900.869_043_957, 19_329_868.156_605_51, 19_631.610_996_876_72];
const W27: [f64; 4] =
    [4_078.999_982_717_1, 161_765.658_733_823_62, 2_362_222.364_925_425, 1_200.941_104_685_455];

/// Кривая вырастает на много порядков, а начало остаётся верным: точность меряется
/// наибольшим к этому моменту, а не за всё окно. Раньше h(30) ошибалась на 20 %, а
/// второе число — в миллионы раз, и отказа не было. R-5.6b-27. Числа — mpmath.
#[test]
fn m_k_082_the_beginning_of_a_growing_curve() {
    let (w, one) = (1e-5, poly(&[1.0, 1.0]));
    let zero = |n| power(&[1.0, 0.0], n);
    let slow = power(&[1.0, w], 2).mul(&power(&[1.0, 2.0 * w], 2)).unwrap();
    let three = poly(&[1.0, 1e-6]).mul(&poly(&[1.0, 2e-6])).unwrap();
    for (parts, t, h, v) in [
        ([zero(2), poly(&[1.0, 0.0, w * w]), one.clone()], 30.0, H27[0], W27[0]),
        ([zero(2), poly(&[1.0, 0.0, w * w]), one.clone()], 100.0, H27[1], W27[1]),
        ([zero(2), slow, one.clone()], 50.0, H27[2], W27[2]),
        ([zero(1), three, one], 50.0, H27[3], W27[3]),
    ] {
        let den = Bounded::product(&parts.each_ref()).unwrap();
        let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
        for (x, want) in [(r.step(t).unwrap(), h), (r.weight(t).unwrap(), v)] {
            assert!((x.value - want).abs() <= x.error + U * want, "{t}: {x:?} {want}");
            assert!(x.error < 1e-10 * want, "{t}: {x:?} {want}");
        }
    }
}

/// Верность числа меряется наибольшим к этому моменту, а не за всё окно: иначе начало
/// растущей кривой отдавалось бы без верных цифр. R-5.6b-27.
#[test]
fn m_k_082_accuracy_is_measured_up_to_the_moment() {
    let mut r = RootResponse::new(&poly(&[1.0]), &power(&[1.0, 0.0, 1.0], 3), &()).unwrap();
    // к 10⁸ верных цифр у h уже нет
    assert_eq!(r.step(1e8), Err(Error::StepAccuracy));
    // выросла бы кривая позже — это ничего не меняет, а раньше — ошибка уже мала
    r.tops = vec![(1.0, [1.0; 2]), (2e8, [1.0; 2]), (1e9, [1e60; 2])];
    assert_eq!(r.step(1e8), Err(Error::StepAccuracy));
    r.tops[1].1 = [1e60; 2];
    assert!(r.step(1e8).is_ok());
}

/// Ответ не зависит от единиц времени: та же система в секундах и в сутках. У полюса в
/// нуле своего масштаба нет, его даёт ближайший сосед. R-5.6b-28.
#[test]
fn m_k_083_units_of_time_do_not_matter() {
    for damping in [1e-2, 1e-3, 1e-4, 1e-5] {
        // степени двойки: замена p → p/s точная
        for power in [0, -10, -14, -20, 12] {
            let s = ldexp(1.0, power);
            let den = poly(&[1.0, 2.0 * damping * s, s * s]).mul(&poly(&[1.0, 0.0])).unwrap();
            let num = poly(&[s * s]);
            let r = RootResponse::new(&num, &den, &());
            let r = r.unwrap_or_else(|e| panic!("{damping} {power}: {e:?}"));
            // h(t/s)·s — одна и та же кривая; h ≈ τ − sin τ
            let h = r.step(20.0 / s).unwrap();
            let value = h.value * s;
            assert!((value - (20.0 - sin(20.0))).abs() < 0.5 * damping * 200.0, "{value}");
            assert!(h.error * s < 1e-13, "{damping} {power}: {h:?}");
        }
    }
}

/// Записей две — одним кратным и по отдельности, — и берётся та, что на деле ближе к
/// кривым, а не по оценке сверху. R-5.6b-29.
#[test]
fn m_k_083_the_closer_formula_is_shown() {
    for (count, gap, most) in [(4_u32, 1e-3, 1e-6), (12, 0.03, 0.02)] {
        let one = |k: u32| poly(&[1.0, 1.0 + gap * f64::from(k)]);
        let den = (1..count).fold(one(0), |d, k| d.mul(&one(k)).unwrap());
        let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
        assert!(r.formula_error() < most, "{count} {gap}: {:e}", r.formula_error());
        assert!(r.is_formula_approximate());
    }
}

/// Поиск корней не сошёлся, и уточнение простого полюса дошло до точного нуля: 0/0 — это
/// потеря цифр, а не выход за диапазон. R-5.6b-30.
#[test]
fn m_k_083_a_nan_residue_is_not_a_range_refusal() {
    let pair = [1.0, 4.2e-4, 4.41];
    for n in 8..=10 {
        let parts = [power(&pair, n), poly(&[1.0, 0.0, 7.4]), poly(&[1.0, 0.0])];
        let den = Bounded::product(&parts.each_ref()).unwrap();
        match RootResponse::new(&poly(&[1.0]), &den, &()) {
            Ok(r) => assert!(r.final_value().is_none()),
            Err(e) => assert_eq!(e, Refusal::ClosePoles, "{n}"),
        }
    }
    // только нули и одна степень рядом
    let r = make(&[1.0], &[1.0, 0.0, 0.0]).unwrap();
    assert_eq!((r.modes().len(), r.modes()[0].multiplicity), (1, 2));
}

/// Узел без верных цифр не отменяет сверку остальных. R-5.6b-31.
#[test]
fn m_k_084_a_node_without_digits_is_skipped() {
    let r = RootResponse::new(&poly(&[1.0]), &power(&[1.0, 0.0, 1.0], 3), &()).unwrap();
    let h = |t| r.step(t).unwrap().value;
    let d = r.deviation(&[1.0, 1e8, 2.0], &[h(1.0), 7.0, h(2.0) + 0.5]).unwrap();
    assert_eq!((d.at, d.max), (2.0, 0.5));
    assert_eq!(r.deviation(&[1e8, 1e9], &[0.0, 0.0]), Err(Error::StepAccuracy));
}

/// Обычные системы порядка до 18 на частой сетке: число есть в любой момент, и ошибка
/// мала против наибольшего к этому моменту. Худшее место — где ряд у нуля сменяется
/// суммой по корням: между узлами проверки его пропускали. R-5.6b-27.
#[test]
fn m_k_082_no_gap_between_the_series_and_the_roots() {
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut uniform = |a: f64, b: f64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        a + (b - a) * ((seed >> 11) as f64 / 9_007_199_254_740_992.0)
    };
    for i in 0..60 {
        let mut one = |_| {
            let (a, b) = (uniform(0.05, 5.0), uniform(0.1, 3.0));
            if i % 2 == 0 { poly(&[a, 1.0]) } else { poly(&[a, b, 1.0]) }
        };
        let parts: Vec<Bounded> = (0..=i % 9).map(&mut one).collect();
        let den = Bounded::product(&parts.iter().collect::<Vec<_>>()).unwrap();
        let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
        let mut top = [0.0_f64; 2];
        for k in 1..=160 {
            let t = 0.02 * exp(0.05 * f64::from(k));
            for (j, x) in [r.step(t), r.weight(t)].into_iter().enumerate() {
                let x = x.unwrap_or_else(|e| panic!("{i} {t} {j}: {e:?}"));
                top[j] = top[j].max(x.value.abs());
                assert!(x.error <= tree::VISIBLE * top[j], "{i} {t} {j}: {x:?} {:e}", top[j]);
            }
        }
    }
}

/// Девять звеньев второго порядка, одно с быстрым полюсом −14,7: пока t от 1,8 до 4,
/// h ≈ 10⁻¹²…10⁻⁸, а сумма по корням уничтожается почти целиком. Ряд у нуля
/// быстрый полюс обрывает раньше, и в середине кривой была дыра. R-5.6b-27. Числа — mpmath.
#[test]
fn m_k_082_long_expansion_fills_the_middle() {
    let parts: Vec<Bounded> = [
        [1.186_473_742_603_381_1, 2.080_387_375_783_856],
        [2.348_160_835_132_557, 1.392_412_421_541_389_8],
        [0.173_037_504_390_714_44, 1.301_697_895_641_131_6],
        [0.190_134_258_856_284_93, 2.858_455_068_413_845_4],
        [4.515_742_391_422_757, 2.016_490_938_224_867_7],
        [1.497_994_632_448_825_4, 1.286_649_420_967_772_4],
        [0.704_048_561_652_299_9, 2.359_253_550_324_305],
        [3.554_086_422_916_344_5, 2.415_494_656_366_440_6],
        [1.532_673_845_810_462_3, 0.131_937_369_550_724_16],
    ]
    .iter()
    .map(|&[a, b]| poly(&[a, b, 1.0]))
    .collect();
    let den = Bounded::product(&parts.iter().collect::<Vec<_>>()).unwrap();
    let num = poly(&[0.730_590_704_150_353_4, -2.507_281_819_142_955]);
    let r = RootResponse::new(&num, &den, &()).unwrap();
    for (t, h, w) in [
        (1.82, 1.238_026_320_674_454_3e-12, 9.721_839_214_553_004e-12),
        (2.6, 1.621_988_683_657_847_6e-10, 8.023_129_595_693_624e-10),
        (4.0, 8.830_942_568_539_484e-09, -1.288_326_005_230_139_6e-08),
    ] {
        for (x, want) in [(r.step(t).unwrap(), h), (r.weight(t).unwrap(), w)] {
            let want: f64 = want;
            assert!((x.value - want).abs() <= x.error + U * want.abs(), "{t}: {x:?} {want}");
            assert!(x.error < tree::ROUGH * want.abs(), "{t}: {x:?}");
        }
    }
}

/// Точный полюс в нуле снят до поиска корней. С лишней степенью поиск разбивал здесь одно
/// из двух сопряжённых скоплений на восемь отдельных корней, и вместо кривой был отказ,
/// хотя без интегратора та же система считается. R-5.6b-30.
#[test]
fn m_k_083_an_integrator_does_not_spoil_the_rest() {
    let parts = [
        power(&[1.0, 0.083_322_368_385_755_35, 0.173_565_426_835_288_08], 3),
        power(&[1.0, 0.066_221_772_690_860_6, 0.109_633_079_458_000_28], 8),
        poly(&[1.0, 0.0]),
    ];
    let den = Bounded::product(&parts.each_ref()).unwrap();
    let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
    assert!(r.final_value().is_none());
    // без интегратора — та же кривая, но для скорости: h′ = w
    let den = Bounded::product(&parts.each_ref()[..parts.len() - 1]).unwrap();
    let rest = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
    for t in [1.0, 10.0, 60.0] {
        let (w, h) = (r.weight(t).unwrap(), rest.step(t).unwrap());
        assert!((w.value - h.value).abs() <= w.error + h.error, "{t}: {w:?} {h:?}");
    }
}

/// Ноль, получившийся вычитанием, — тоже интегратор: у коэффициента есть мажоранта, а
/// ответ тот же и граница верна. R-5.6b-34.
#[test]
fn m_k_083_a_zero_left_by_subtraction_is_an_integrator() {
    let first = [1.0, 0.083_322_368_385_755_35, 0.173_565_426_835_288_08];
    let second = [1.0, 0.066_221_772_690_860_6, 0.109_633_079_458_000_28];
    let den = power(&first, 3).mul(&power(&second, 8)).unwrap();
    let den = den.mul(&poly(&[1.0, 0.0])).unwrap();
    let exact = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
    for size in [1e-3, 1.0, 30.0] {
        let mut m = den.majorant().to_vec();
        *m.last_mut().unwrap() = size;
        let den = Bounded::new(den.poly().clone(), Poly::new(m).unwrap()).unwrap();
        let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
        assert!(r.final_value().is_none(), "{size}");
        for t in [1.0, 10.0, 60.0] {
            for (x, y) in [(r.step(t), exact.step(t)), (r.weight(t), exact.weight(t))] {
                let (x, y) = (x.unwrap(), y.unwrap());
                assert!((x.value - y.value).abs() <= x.error + y.error, "{size} {t}: {x:?} {y:?}");
            }
        }
    }
}
