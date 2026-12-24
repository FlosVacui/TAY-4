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
        assert!((w.value - want).abs() <= w.error && w.error >= 5.0 * U, "{t}: {w:?}");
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
            assert!(w.error <= 2e-11 && (d > 1e-5 || w.error <= 1e-15), "{d:e} {t}: {w:?}");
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
    // тройки в 10⁻⁵ друг от друга не разделены, а разница уже видна
    let den = power(&[1.0, 1.0], 3).mul(&power(&[1.0, 1.0 + 1e-5], 3)).unwrap();
    let r = RootResponse::new(&poly(&[1.0]), &den, &()).unwrap();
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
