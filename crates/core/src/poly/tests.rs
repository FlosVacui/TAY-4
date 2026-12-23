use super::*;
use crate::math::ldexp;
use crate::{EPS_ZERO, U_DD};

fn p(c: &[f64]) -> Poly<f64> {
    Poly::new(c.to_vec()).unwrap()
}

fn dd(c: &[f64]) -> Poly<Dd> {
    p(c).to_dd()
}

fn b(c: &[f64]) -> Bounded {
    (&p(c)).into()
}

/// ∏ (Tᵢp + 1) в double-double.
fn lags(t: impl IntoIterator<Item = f64>) -> Poly<Dd> {
    let f: Vec<_> = t.into_iter().map(|t| dd(&[t, 1.0])).collect();
    Poly::product(&f).unwrap()
}

#[test]
fn m_b_001_storage() {
    // 2p² + 3p + 1
    let a = p(&[2.0, 3.0, 1.0]);
    assert_eq!((a.coeffs(), a.degree()), (&[2.0, 3.0, 1.0][..], 2));
    assert_eq!(a.eval(&2.0), Ok(15.0));
    assert_eq!(Poly::<f64>::zero().coeffs(), [0.0]);
    assert_eq!(Poly::<f64>::one().coeffs(), [1.0]);
    assert_eq!(Poly::<Dd>::one().coeffs(), [Dd::ONE]);
    assert_eq!(Poly::<RBig>::one().coeffs(), [RBig::ONE]);
    assert_eq!(a.neg().coeffs(), [-2.0, -3.0, -1.0]);
    assert_eq!(Poly::<f64>::new(vec![]), Err(Error::EmptyPolynomial));
    assert_eq!(Poly::new(vec![1.0, f64::NAN]), Err(Error::NotFinite));
    assert_eq!(Poly::new(vec![Dd::from(f64::INFINITY)]), Err(Error::NotFinite));
    assert_eq!(Poly::<RBig>::from_f64(&[f64::NAN]), Err(Error::NotFinite));
    assert_eq!(Poly::<RBig>::from_f64(&[]), Err(Error::EmptyPolynomial));
}

#[test]
fn m_b_002_product() {
    let (x, y) = ([1.0, 1.0], [2.0, 1.0]);
    let expected = [2.0, 3.0, 1.0];
    assert_eq!(p(&x).mul(&p(&y)), Ok(p(&expected)));
    assert_eq!(dd(&x).mul(&dd(&y)), Ok(dd(&expected)));
    let q = |c: &[f64]| Poly::<RBig>::from_f64(c).unwrap();
    assert_eq!(q(&x).mul(&q(&y)), Ok(q(&expected)));
    assert_eq!(Poly::<f64>::product(&[]), Ok(Poly::one()));
    assert_eq!(Poly::product(&[p(&x), p(&y), p(&[3.0])]), Ok(p(&[6.0, 9.0, 3.0])));
    assert_eq!(q(&x).neg(), q(&[-1.0, -1.0]));
}

#[test]
fn coefficient_range_is_checked() {
    assert_eq!(p(&[1e200]).mul(&p(&[1e200])), Err(Error::RangeHigh));
    assert_eq!(p(&[1e-200]).mul(&p(&[1e-200])), Err(Error::RangeLow));
    assert_eq!(p(&[1e-200]).mul(&p(&[0.0])), Ok(p(&[0.0])));
    assert_eq!(p(&[0.0]).mul(&p(&[1e-200])), Ok(p(&[0.0])));
    assert_eq!(p(&[f64::MAX]).add(&p(&[f64::MAX])), Err(Error::RangeHigh));
    assert_eq!(dd(&[f64::MAX]).add(&dd(&[f64::MAX])), Err(Error::RangeHigh));
    // М-B-040, п. 4 и 6: граница 2⁻⁹⁶⁹ одна у значений и мажорант.
    let x = [ldexp(1.0, -500), 1.0];
    assert_eq!(dd(&x).mul(&dd(&x)), Err(Error::RangeLow));
    assert_eq!(p(&x).mul(&p(&x)), Err(Error::RangeLow));
    let edge = p(&[ldexp(1.0, -969)]);
    assert_eq!(edge.mul(&p(&[1.0])), Ok(edge.clone()));
    assert_eq!(edge.mul(&p(&[-0.999])), Err(Error::RangeLow));
    // NaN и бесконечность на входе — не «переполнение».
    for bad in [f64::NAN, f64::INFINITY] {
        assert_eq!(bad.try_add(&1.0), Err(Error::NotFinite));
        assert_eq!(1.0.try_add(&bad), Err(Error::NotFinite));
        assert_eq!(bad.try_mul(&0.0), Err(Error::NotFinite));
        assert_eq!(0.0.try_mul(&bad), Err(Error::NotFinite));
        assert_eq!(Dd::from(bad).try_add(&Dd::ONE), Err(Error::NotFinite));
        assert_eq!(Dd::ONE.try_add(&Dd::from(bad)), Err(Error::NotFinite));
        assert_eq!(p(&[1.0, 2.0]).eval(&bad), Err(Error::NotFinite));
    }
}

#[test]
fn m_b_003_negligible_sum() {
    // 0,1 + 0,2 − 0,3 в f64
    let s: f64 = 0.1 + 0.2 - 0.3;
    assert!((s / 5.5511e-17 - 1.0).abs() < 1e-5);
    let m: f64 = 0.1 + 0.2 + 0.3;
    assert!((EPS_ZERO * m / 1.066e-15 - 1.0).abs() < 1e-3);
    assert!(is_negligible(s.into(), m));
    assert!(is_negligible((-s).into(), m));
    // Extended для 0,3 + 0,6 − 0,9 даёт 5,421·10⁻²⁰ — тоже ноль
    assert!(is_negligible(5.421e-20.into(), 1.8));
    // Все слагаемые нулевые: точный ноль. Граница входит в «ноль».
    assert!(is_negligible(Dd::ZERO, 0.0));
    assert!(is_negligible(EPS_ZERO.into(), 1.0));
    assert!(!is_negligible(Dd::from_sum(EPS_ZERO, 1e-40), 1.0));
    assert!(!is_negligible(Dd::from(f64::NAN), 1.0));
    assert!(!is_negligible(Dd::ONE, f64::INFINITY));
    assert!(!is_negligible(Dd::ZERO, f64::NAN));
    // Числитель в точке: T_H + T_G = 1 − 1, мажоранта 2
    assert!(is_negligible(Dd::from_sum(1.0, -1.0), 2.0));
}

#[test]
fn m_b_003_limit_of_the_rule() {
    // 0,1¹²⁸ против 10⁻¹²⁸: шум 1,98·ε₀ нулём не считается.
    let tenth = b(&[0.1]);
    let power = Bounded::product(&vec![&tenth; 128]).unwrap();
    let s = power.add(&b(&[-1e-128])).unwrap();
    let ratio = s.poly().coeffs()[0].abs().to_f64() / s.majorant()[0];
    assert!((ratio / 3.526e-15 - 1.0).abs() < 1e-3, "{ratio:e}");
    assert!((ratio / EPS_ZERO - 1.98).abs() < 0.01);
    assert!(!s.is_zero());
}

#[test]
fn m_b_003_noise_of_random_cancellations() {
    // 1 + K = 0 у двух звеньев типа 9: по шесть несовпадающих множителей.
    // Параметры — тысячные из [0,1; 3], K_G подобран точно, затем всё
    // округлено до f64. Шум — единицы u, порог 16·u.
    let mut state = 14_u64;
    let mut worst = 0.0_f64;
    for _ in 0..4000 {
        let mut milli = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            RBig::from_parts((100 + (state >> 33) % 2901).into(), 1000_u32.into())
        };
        // K, T₁, T₂ регулятора и T₁, T₂ звена G; знаменатели T₃·T₄² обоих
        let num: Vec<RBig> = (0..5).map(|_| milli()).collect();
        let (a, b, c, d) = (milli(), milli(), milli(), milli());
        let den = [a, b.clone(), b, c, d.clone(), d];
        let product = |v: &[RBig]| v.iter().fold(RBig::ONE, |x, y| x * y);
        let kg = -product(&den) / product(&num);
        let build = |v: &mut dyn Iterator<Item = &RBig>| {
            v.fold(b_one(), |p, x| p.mul(&self::b(&[nearest(x)])).unwrap())
        };
        let s = build(&mut den.iter()).add(&build(&mut num.iter().chain([&kg]))).unwrap();
        assert!(s.is_zero());
        worst = worst.max(s.poly().coeffs()[0].abs().to_f64() / s.majorant()[0] / crate::U);
    }
    assert!((2.0..5.0).contains(&worst), "{worst}");
}

fn b_one() -> Bounded {
    b(&[1.0])
}

#[test]
fn m_b_003_sum_is_aligned_by_low_degrees() {
    assert_eq!(p(&[1.0, 2.0, 3.0]).add(&p(&[10.0, 20.0])), Ok(p(&[1.0, 12.0, 23.0])));
    assert_eq!(p(&[10.0, 20.0]).add(&p(&[1.0, 2.0, 3.0])), Ok(p(&[1.0, 12.0, 23.0])));
    assert_eq!(p(&[1.0, 2.0]).add(&p(&[-1.0, 0.5])), Ok(p(&[0.0, 2.5])));
}

#[test]
fn m_b_004_leading_zeros() {
    let t = p(&[0.0, 0.0, 2.0, 1.0]).trim();
    assert_eq!((t.coeffs(), t.degree()), (&[2.0, 1.0][..], 1));
    let z = p(&[0.0, 0.0, 0.0]);
    assert!(z.is_zero());
    assert_eq!(z.trim(), Poly::zero());
    // Сравнение точное: малый коэффициент остаётся.
    assert_eq!(p(&[0.0, 1e-300, 1.0]).trim(), p(&[1e-300, 1.0]));
    assert!(!p(&[0.0, 1e-300]).is_zero());
    assert_eq!(dd(&[0.0, 5.0]).trim(), dd(&[5.0]));
}

#[test]
fn m_b_005_padding() {
    assert_eq!(p(&[2.0]).pad_to(1), Ok(p(&[0.0, 2.0])));
    assert_eq!(p(&[2.0, 1.0]).pad_to(1), Ok(p(&[2.0, 1.0])));
    assert_eq!(p(&[2.0, 1.0]).pad_to(0), Err(Error::LengthMismatch));
    // Предел степени: отказ, а не нехватка памяти.
    assert_eq!(p(&[2.0]).pad_to(MAX_DEGREE).map(|p| p.degree()), Ok(MAX_DEGREE));
    assert_eq!(p(&[2.0]).pad_to(MAX_DEGREE + 1), Err(Error::DegreeTooHigh));
    assert_eq!(p(&[2.0]).pad_to(usize::MAX), Err(Error::DegreeTooHigh));
    let longest = p(&vec![1.0; MAX_DEGREE + 1]);
    assert_eq!(longest.mul(&p(&[1.0, 1.0])), Err(Error::DegreeTooHigh));
    assert_eq!(longest.mul(&p(&[1.0])), Ok(longest));
    assert_eq!(Poly::new(vec![1.0; MAX_DEGREE + 2]), Err(Error::DegreeTooHigh));
}

#[test]
fn m_b_006_power_60() {
    let c = lags([1.0; 60]);
    let jw = JwPoly::from(&c);
    // lg|(1+jω)⁶⁰| = 30·lg(1 + ω²)
    for (w, lg) in [(1.0, 9.030_899_869_919_44), (3.0, 30.0), (1e6, 360.000_000_000_013)] {
        let v = jw.at(w).unwrap().log10_abs();
        assert!((v - lg).abs() < 6e-14 * lg.max(10.0) / 10.0, "ω = {w}: {v}");
    }
    // (1+j)⁶⁰ = 2³⁰·(−1): точно, ошибка таблицы < 10⁻³⁰
    let z = jw.at(1.0).unwrap();
    assert_eq!((z.mantissa().re, z.exponent()), (Dd::from(-0.5), 31));
    assert!(z.mantissa().im.is_zero());
    assert_eq!(z.to_complex().unwrap().re, -ldexp(1.0, 30));
    assert_eq!(z.arg(), core::f64::consts::PI);
    // (1+3j)⁶⁰ = (−8+6j)³⁰: |z| = 10³⁰, точное целое
    let z = jw.at(3.0).unwrap();
    let exact = (0..30).fold((RBig::ONE, RBig::ZERO), |(re, im), _| {
        let (a, b) = (exact(-8.0), exact(6.0));
        (&re * &a - &im * &b, &re * &b + &im * &a)
    });
    let half = |x: Dd| super::exact(x.hi()) + super::exact(x.lo());
    let scale = super::exact(ldexp(1.0, z.exponent()));
    let err = |got: Dd, want: &RBig| nearest(&((half(got) * &scale - want) / exact_abs())).abs();
    assert!(err(z.mantissa().re, &exact.0) < 1e-30);
    assert!(err(z.mantissa().im, &exact.1) < 1e-30);
    // ω = 10⁶: значение ≈ 10³⁶⁰ — за пределом f64
    assert_eq!(jw.at(1e6).unwrap().to_complex(), Err(Error::RangeHigh));
}

/// 10³⁰ — модуль (1+3j)⁶⁰.
fn exact_abs() -> RBig {
    (0..30).fold(RBig::ONE, |x, _| x * RBig::from(10))
}

#[test]
fn m_b_006_degree_40_against_factors() {
    // Tᵢ = 0,50 + i/100: Горнер в double-double против произведения множителей.
    let t: Vec<f64> = (0..40).map(|i| f64::from(50 + i) / 100.0).collect();
    let jw = JwPoly::from(&lags(t.iter().copied()));
    // Ошибки из таблицы: 4,2·10⁻²⁸ при ω = 1 и 1,3·10⁻²⁸ при ω = 3.
    for w in [1.0, 3.0] {
        let z = jw.at(w).unwrap();
        let f = t.iter().fold((RBig::ONE, RBig::ZERO), |(re, im), &t| {
            let b = exact(t) * exact(w);
            (&re - &im * &b, &re * &b + im)
        });
        let s = exact(ldexp(1.0, z.exponent()));
        let part = |d: Dd| (exact(d.hi()) + exact(d.lo())) * &s;
        let (dr, di) = (part(z.mantissa().re) - &f.0, part(z.mantissa().im) - &f.1);
        let err =
            (nearest(&(&dr * &dr + &di * &di)) / nearest(&(&f.0 * &f.0 + &f.1 * &f.1))).sqrt();
        assert!(err < 1e-26, "ω = {w}: {err:e}");
    }
}

#[test]
fn m_b_006_simple_fraction() {
    // Φ = 2/(p + 3) при ω = 1: 0,6 − 0,2j
    let n = JwPoly::from(&dd(&[2.0])).at(1.0).unwrap();
    let d = JwPoly::from(&dd(&[1.0, 3.0])).at(1.0).unwrap();
    let z = n.div(&d).unwrap();
    let v = z.to_complex().unwrap();
    assert!((v.re - 0.6).abs() < 2e-16 && (v.im + 0.2).abs() < 1e-16);
    assert_eq!(n.div(&Scaled::ZERO), Err(Error::DivisionByZero));
}

#[test]
fn scaled_arithmetic() {
    let s = |re: f64, im: f64, e| Scaled::new(crate::Complex::new(re, im).into(), e).unwrap();
    let z = s(3.0, -4.0, 0);
    assert_eq!((z.mantissa().to_f64(), z.exponent()), (crate::Complex::new(0.375, -0.5), 3));
    assert_eq!(z.add(&Scaled::ZERO), Ok(z));
    assert_eq!(Scaled::ZERO.add(&z), Ok(z));
    assert!(z.add(&s(-3.0, 4.0, 0)).unwrap().is_zero());
    let sum = Ok(crate::Complex::new(1027.0, -4.0));
    assert_eq!(z.add(&s(1.0, 0.0, 10)).unwrap().to_complex(), sum);
    assert_eq!(s(1.0, 0.0, 10).add(&z).unwrap().to_complex(), sum);
    // Далёкое слагаемое не меняет результат, близкое — видно в младшем слове.
    let one = s(1.0, 0.0, 0);
    for far in [-230, -5000, -(1 << 30) + 5] {
        assert_eq!(one.add(&s(1.0, 0.0, far)), Ok(one));
    }
    for near in [90, 200] {
        let sum = one.add(&s(1.0, 0.0, -near)).unwrap();
        assert_eq!(sum.mantissa().re, Dd::from_sum(0.5, ldexp(1.0, -near - 1)));
    }
    assert_eq!(z.mul(&s(0.0, 1.0, 2000)).unwrap().exponent(), 2003);
    let turned = z.mul(&s(0.0, 1.0, 0)).unwrap();
    assert_eq!(turned.to_complex(), Ok(crate::Complex::new(4.0, 3.0)));
    assert_eq!(Scaled::ZERO.log10_abs(), f64::NEG_INFINITY);
    assert_eq!(s(1.0, 0.0, 0).log10_abs(), 0.0);
    assert!((s(1.0, 0.0, 5000).log10_abs() - 1_505.149_978_319_906).abs() < 1e-12);
    // Ниже диапазона f64 значение округляется до нуля; модуль остаётся.
    let tiny = s(1.0, -1.0, -5000);
    assert_eq!(tiny.to_complex(), Ok(crate::Complex::new(0.0, -0.0)));
    assert!(!tiny.is_zero() && (tiny.log10_abs() + 1504.999).abs() < 1e-3);
    // У |z| ≈ 1 логарифм верен относительно: lg(1 + 2⁻⁴⁰) = 2⁻⁴⁰/ln 10
    let near_one = s(1.0 + ldexp(1.0, -40), 0.0, 0).log10_abs();
    assert!((near_one * crate::math::LN_10 * ldexp(1.0, 40) - 1.0).abs() < 1e-11);
    let bad = crate::Complex::new(f64::NAN, 0.0).into();
    assert_eq!(Scaled::new(bad, 0), Err(Error::NotFinite));
}

#[test]
fn scaled_exponent_is_limited() {
    // Отказ одинаков в отладке и релизе: переполнения i32 нет нигде.
    let one = |e| Scaled::new(crate::ComplexDd::ONE, e);
    let limit = 1 << 30;
    assert_eq!(one(limit - 1).map(|z| z.exponent()), Ok(limit));
    assert_eq!(one(-limit - 1).map(|z| z.exponent()), Ok(-limit));
    for e in [limit, i32::MAX] {
        assert_eq!(one(e), Err(Error::RangeHigh));
    }
    for e in [-limit - 2, i32::MIN] {
        assert_eq!(one(e), Err(Error::RangeLow));
    }
    let (big, small) = (one(limit - 1).unwrap(), one(-limit - 1).unwrap());
    assert_eq!(big.mul(&big), Err(Error::RangeHigh));
    assert_eq!(small.mul(&small), Err(Error::RangeLow));
    assert_eq!(big.div(&small), Err(Error::RangeHigh));
    assert_eq!(small.div(&big), Err(Error::RangeLow));
    assert_eq!(big.add(&big), Err(Error::RangeHigh));
    // Сокращение у нижнего предела: разность в 2⁵² раз меньше слагаемых.
    let near = crate::Complex::new(-1.0_f64.next_up(), 0.0).into();
    let near = Scaled::new(near, -limit - 1).unwrap();
    assert_eq!(small.add(&near), Err(Error::RangeLow));
    // Разность порядков 2³¹ не помещается в i32.
    assert_eq!(big.add(&small), Ok(big));
    assert_eq!(small.add(&big), Ok(big));
    assert_eq!(big.mul(&small).map(|z| z.exponent()), Ok(-1));
    assert!((big.log10_abs() / 323_228_496.6 - 1.0).abs() < 1e-9);
    assert_eq!(small.to_complex(), Ok(crate::Complex::ZERO));
    assert_eq!(big.to_complex(), Err(Error::RangeHigh));
}

#[test]
fn m_b_051_sums_on_the_axis() {
    let term = |re: f64, im: f64, e| {
        ScaledSum::from(Scaled::new(crate::Complex::new(re, im).into(), e).unwrap())
    };
    let sum = |a: &ScaledSum, b: &ScaledSum| a.add(b).unwrap();
    // R = H = 1, G = −0,5, W = 1/(p² + 3), ω = 1: T_H + T_G = 0
    let zero = sum(&term(1.0, 0.0, 0), &term(-1.0, 0.0, 0));
    assert!(zero.is_negligible() && zero.value().is_zero());
    // Порог 2ε₀ при слагаемых порядка единицы, граница входит в «ноль».
    let eps = 2.0 * EPS_ZERO;
    for (delta, noise) in [(eps, true), (eps * 1.001, false), (eps * 0.9, true), (4.0 * eps, false)]
    {
        for (a, b) in [((1.0, 0.0), (-1.0, delta)), ((0.0, 1.0), (delta, -1.0))] {
            for e in [0, 3000, -3000] {
                let s = sum(&term(a.0, a.1, e), &term(b.0, b.1, e));
                assert_eq!(s.is_negligible(), noise, "{delta:e} {e}");
            }
        }
    }
    // Малое слагаемое само по себе — не ноль: T₀ = 10⁻⁶(1 + j)
    assert!(!term(1e-6, 1e-6, 0).is_negligible());
    assert!(term(0.0, 0.0, 0).is_negligible());
    // Модули складываются, а не части: 3 + 4j и −3 − 4j → 10
    let s = sum(&sum(&term(3.0, 4.0, 0), &term(-3.0, -4.0, 0)), &term(9.0 * EPS_ZERO, 0.0, 0));
    assert!(s.is_negligible());
    let s = sum(&sum(&term(3.0, 4.0, 0), &term(-3.0, -4.0, 0)), &term(11.0 * EPS_ZERO, 0.0, 0));
    assert!(!s.is_negligible());
    // Далеко ниже порога: сдвиг порядков больше диапазона f64.
    let far = sum(&zero, &term(1.0, 0.0, -3000));
    assert!(far.is_negligible() && !far.value().is_zero());
    let top = term(1.0, 0.0, (1 << 30) - 1);
    assert_eq!(top.add(&top), Err(Error::RangeHigh));
}

#[test]
fn m_b_006_edges() {
    let jw = JwPoly::from(&dd(&[1.0, 2.0, 3.0]));
    // ω = 0 — свободный член; −ω — сопряжённое.
    assert_eq!(jw.at(0.0).unwrap().to_complex(), Ok(crate::Complex::new(3.0, 0.0)));
    assert_eq!(jw.at(2.0).unwrap().to_complex(), Ok(crate::Complex::new(-1.0, 4.0)));
    assert_eq!(jw.at(-2.0).unwrap().to_complex(), Ok(crate::Complex::new(-1.0, -4.0)));
    assert_eq!(jw.at(f64::NAN), Err(Error::NotFinite));
    assert_eq!(jw.at(f64::INFINITY), Err(Error::NotFinite));
    // p² + 1 в p = j — точный ноль
    assert!(JwPoly::from(&dd(&[1.0, 0.0, 1.0])).at(1.0).unwrap().is_zero());
    assert!(JwPoly::from(&Poly::zero()).at(1.0).unwrap().is_zero());
}

#[test]
fn m_b_040_order_60_system() {
    // W, H, G с запаздыванием, ν = 10, R = 5(0,3p+1)⁹/(0,05p+1)⁹:
    // D₀ = 1,238·10⁻⁴⁰, D₆₀ = 2,260·10³⁶.
    use crate::pade::{PadeOrder, pade_fraction};
    let lag = |t: f64, k: usize| Bounded::from(lags(vec![t; k]));
    let pade = |tau: f64| {
        let f = pade_fraction(PadeOrder::P10, tau).unwrap();
        (Bounded::from(f.num), Bounded::from(f.den))
    };
    let ((ew, qw), (eh, qh), (eg, qg)) = (pade(0.8), pade(0.3), pade(0.1));
    let dw = lag(0.5, 9).mul(&qw).unwrap();
    let dh = lag(0.2, 9).mul(&qh).unwrap();
    let dg = lag(0.1, 3).mul(&qg).unwrap();
    let ng = eg.mul(&b(&[0.3])).unwrap();
    let (nr, dr) = (lag(0.3, 9).mul(&b(&[5.0])).unwrap(), lag(0.05, 9));
    let product = |f: &[&Bounded]| Bounded::product(f).unwrap();
    let p0 = product(&[&dr, &dw, &dh, &dg]);
    let pg = product(&[&nr, &ng, &dh, &dw]);
    let ph = product(&[&nr, &ew, &eh, &dg]);
    let d = p0.add(&pg).unwrap().add(&ph).unwrap();
    assert_eq!(d.degree(), 60);
    let c = d.poly().coeffs();
    assert!((c[0].to_f64() / 1.238e-40 - 1.0).abs() < 5e-4, "{:e}", c[0].to_f64());
    assert!((c[60].to_f64() / 2.260e36 - 1.0).abs() < 5e-4, "{:e}", c[60].to_f64());
    // Мажоранта не меньше модуля.
    assert!(c.iter().zip(d.majorant()).all(|(a, &m)| a.abs().to_f64() <= m * (1.0 + 1e-13)));
}

#[test]
fn m_b_040_underflow_is_refused() {
    // Три запаздывания 10⁻¹⁰ при ν = 10 и малые T: точно D₀ = 10⁻³²⁶.
    use crate::pade::{PadeOrder, pade_fraction};
    let q = pade_fraction(PadeOrder::P10, 1e-10).unwrap().den;
    let r = dd(&[1e-20, 1.0]).mul(&lags([1e-3, 1e-3])).unwrap();
    assert_eq!(Poly::product(&[r, q.clone(), q.clone(), q]), Err(Error::RangeLow));
}

#[test]
fn majorant_of_a_cancelled_coefficient() {
    // (p + 1) − (p + 1): ноль, но мажоранта помнит слагаемые.
    let x = b(&[1.0, 1.0]);
    let zero = x.add(&x.neg()).unwrap();
    assert_eq!(zero.poly().coeffs(), [Dd::ZERO; 2]);
    assert_eq!(zero.majorant(), [2.0, 2.0]);
    let m = zero.mul(&b(&[-3.0])).unwrap();
    assert_eq!(m.majorant(), [6.0, 6.0]);
    assert_eq!(Bounded::product(&[]).unwrap(), b(&[1.0]));
    // Значение — ноль, а мажоранта уходит за низ диапазона: отказ, иначе Mₖ = 0
    // означала бы «слагаемых не было».
    let small = b(&[1e-170]);
    let gone = small.add(&small.neg()).unwrap();
    assert_eq!(gone.mul(&gone), Err(Error::RangeLow));
    // Своя мажоранта — для коэффициентов, которые уже были суммой.
    let own = Bounded::new(dd(&[1e-17, 1.0]), p(&[0.6, 1.0])).unwrap();
    assert_eq!(own.reduce_degree().poly(), &dd(&[1.0]));
    assert_eq!(Bounded::new(dd(&[1.0]), p(&[1.0, 1.0])), Err(Error::LengthMismatch));
    // Мажоранта меньше модуля — ошибка вызывающего; запас — только на округление.
    for (a, m) in [(1.0, -1.0), (5.0, 0.0), (-5.0, 4.999), (1.0, 1.0 - 2e-12)] {
        assert_eq!(Bounded::new(dd(&[a]), p(&[m])), Err(Error::OutOfDomain), "{a} {m}");
    }
    assert!(Bounded::new(dd(&[-1.0]), p(&[1.0_f64.next_down()])).is_ok());
    assert!(Bounded::new(dd(&[0.0]), p(&[0.0])).is_ok());
}

/// Коэффициенты с шумом 3·0,1 − 0,3 на заданных местах; мажоранта шума — 0,6.
fn noisy(c: &[Option<f64>]) -> Bounded {
    let noise = Dd::from_prod(3.0, 0.1) + -0.3;
    let value = c.iter().map(|x| x.map_or(noise, Dd::from)).collect();
    let majorant = c.iter().map(|x| x.map_or(0.6, f64::abs)).collect();
    Bounded::new(Poly::new(value).unwrap(), Poly::new(majorant).unwrap()).unwrap()
}

#[test]
fn m_b_003_flush_noise() {
    // Числа М-D-003: D = [1; шум; 2; шум; 1] → (p² + 1)²
    let d = noisy(&[Some(1.0), None, Some(2.0), None, Some(1.0)]);
    assert!((d.poly().coeffs()[1].to_f64() / 2.7756e-17 - 1.0).abs() < 1e-4);
    let clean = d.flush_noise();
    assert_eq!(clean.poly(), &dd(&[1.0, 0.0, 2.0, 0.0, 1.0]));
    assert_eq!(clean.majorant(), [1.0, 0.6, 2.0, 0.6, 1.0]);
    // Старший шум (М-B-011: n₀) обнуляется, и trim его отбрасывает.
    let n = noisy(&[None, Some(3.1), Some(1.0)]);
    assert_eq!(n.trim(), n);
    let n = n.flush_noise().trim();
    assert_eq!((n.poly(), n.majorant()), (&dd(&[3.1, 1.0]), &[3.1, 1.0][..]));
    // Средний коэффициент n₁ не трогает степень.
    let n = noisy(&[Some(1.0), None, Some(3.0)]).flush_noise().trim();
    assert_eq!(n.poly(), &dd(&[1.0, 0.0, 3.0]));
    // Все неотличимы — канонический ноль.
    assert_eq!(noisy(&[None, None]).flush_noise(), b(&[0.0]));
    // Без шума ничего не меняется.
    let x = b(&[1e-200, 1.0]);
    assert_eq!(x.flush_noise(), x);
}

#[test]
fn m_b_004_005_keep_the_majorant() {
    let zero = b(&[1.0]).add(&b(&[-1.0])).unwrap();
    let x = zero.mul(&b(&[1.0, 0.0])).unwrap().add(&b(&[2.0])).unwrap();
    assert_eq!((x.poly(), x.majorant()), (&dd(&[0.0, 2.0]), &[2.0, 2.0][..]));
    let t = x.trim();
    assert_eq!((t.poly(), t.majorant()), (&dd(&[2.0]), &[2.0][..]));
    let wide = t.pad_to(2).unwrap();
    assert_eq!((wide.poly(), wide.majorant()), (&dd(&[0.0, 0.0, 2.0]), &[0.0, 0.0, 2.0][..]));
    assert_eq!(wide.trim(), t);
    assert_eq!(x.pad_to(0), Err(Error::LengthMismatch));
    assert_eq!(x.pad_to(usize::MAX), Err(Error::DegreeTooHigh));
    assert_eq!(b(&[0.0, 0.0]).trim(), b(&[0.0]));
}

#[test]
fn m_b_060_leading_zero_but_not_zero_polynomial() {
    // R типа 18 (−1; 1; 0,5), G = 0,5, W = 1/(p+1), H = 1
    let p0 = b(&[0.5, 1.5, 1.0]);
    let pg = b(&[-0.5, -1.0, -0.5]);
    let ph = b(&[0.0, -1.0, -1.0]);
    let den = p0.add(&pg).unwrap();
    let d = den.add(&ph).unwrap();
    assert_eq!(d.poly(), &dd(&[0.0, -0.5, -0.5]));
    assert_eq!(d.degree(), 2);
    assert!(!d.is_zero());
    assert_eq!(d.reduce_degree().poly(), &dd(&[-0.5, -0.5]));
    assert_eq!(den.reduce_degree().poly(), &dd(&[0.5, 0.5]));
    assert_eq!(d.reduce_degree().majorant(), [3.5, 2.5]);
}

#[test]
fn m_b_060_zero_polynomial() {
    // W = 1/(p+1), R = H = 1, G = −(p+2)/(p+1)
    let p0 = b(&[1.0, 2.0, 1.0]);
    let ph = b(&[0.0, 1.0, 1.0]);
    let d = p0.add(&b(&[-1.0, -3.0, -2.0])).unwrap().add(&ph).unwrap();
    assert_eq!(d.poly(), &dd(&[0.0; 3]));
    assert!(d.is_zero());
    assert_eq!(d.reduce_degree(), b(&[0.0]));
    // G = −(p+2+δ)/(p+1), δ = 2⁻⁵⁰: все коэффициенты в пределах шума.
    let delta = ldexp(1.0, -50);
    let pg = b(&[-1.0, -3.0 - delta, -2.0 - delta]);
    let d = p0.add(&pg).unwrap().add(&ph).unwrap();
    assert_eq!(d.poly(), &dd(&[0.0, -delta, -delta]));
    assert_eq!(d.majorant(), [2.0, 6.0 + delta, 4.0 + delta]);
    assert_eq!(d.reduce_degree(), b(&[0.0]));
    // Ненулевой многочлен степени 0 остаётся собой.
    assert_eq!(b(&[5.0]).reduce_degree(), b(&[5.0]));
    // Малый, но без сокращений коэффициент — настоящий.
    assert_eq!(b(&[1e-200, 1.0]).reduce_degree().degree(), 1);
}

fn ratio(num: &[f64], den: &[f64]) -> Reduced {
    reduce_ratio(&b(num), &b(den))
}

fn reduced(num: &[f64], den: &[f64], cancelled: usize) -> Reduced {
    Reduced::Ratio { num: b(num), den: b(den), cancelled }
}

#[test]
fn m_b_061_common_p() {
    // R типа 6, W = p/((p+1)(p+2))
    assert_eq!(
        ratio(&[0.0, 1.0, 1.0, 0.0], &[1.0, 3.0, 2.0, 0.0]),
        reduced(&[0.0, 1.0, 1.0], &[1.0, 3.0, 2.0], 1)
    );
    // Разные длины: свой последний индекс у каждого.
    assert_eq!(
        ratio(&[1.0, 1.0, 0.0], &[1.0, 3.0, 2.0, 0.0]),
        reduced(&[1.0, 1.0], &[1.0, 3.0, 2.0], 1)
    );
    // Дважды; остановка по числителю и по степени.
    assert_eq!(ratio(&[1.0, 0.0, 0.0], &[1.0, 1.0, 0.0, 0.0]), reduced(&[1.0], &[1.0, 1.0], 2));
    assert_eq!(ratio(&[1.0, 1.0], &[1.0, 0.0]), reduced(&[1.0, 1.0], &[1.0, 0.0], 0));
    assert_eq!(ratio(&[1.0, 0.0], &[1.0, 1.0]), reduced(&[1.0, 0.0], &[1.0, 1.0], 0));
}

#[test]
fn m_b_061_zero_numerator() {
    assert_eq!(ratio(&[0.0, 0.0], &[1.0, 1.0]), Reduced::ZeroNumerator);
    // Нулевой знаменатель назван явно; у 0/0 первым решает числитель.
    assert_eq!(ratio(&[1.0, 0.0], &[0.0]), Reduced::ZeroDenominator);
    assert_eq!(ratio(&[1.0], &[0.0, 0.0]), Reduced::ZeroDenominator);
    assert_eq!(ratio(&[0.0], &[0.0]), Reduced::ZeroNumerator);
    // Числитель x: T_H + T_G при K = 0, G = 1 — [1; 1], не ноль.
    let x = b(&[0.0, 0.0]).add(&b(&[1.0, 1.0])).unwrap();
    assert_ne!(reduce_ratio(&x, &b(&[1.0, 1.0])), Reduced::ZeroNumerator);
    // Малые числа без сокращений — не ноль: порог относительный.
    let small = 1e-11;
    assert_eq!(ratio(&[0.0, small], &[1.0, small]), reduced(&[0.0, small], &[1.0, small], 0));
    assert_eq!(ratio(&[0.0, small], &[small, small]), reduced(&[0.0, small], &[small, small], 0));
    assert_eq!(ratio(&[1.2e-12], &[1.0]), reduced(&[1.2e-12], &[1.0], 0));
}

#[test]
fn exact_round_trip() {
    let x = lags([0.1, 0.7, 1.3]);
    assert_eq!(x.to_exact().to_dd(), Ok(x.clone()));
    assert_eq!(x.to_f64().coeffs()[3], 1.0);
    // 1/3: верное округление в пару
    let third = Poly::new(vec![RBig::from_parts(1.into(), 3_u8.into())]).unwrap();
    let c = third.to_dd().unwrap().coeffs()[0];
    assert_eq!((c.hi(), c.lo()), (0.333_333_333_333_333_3, 1.850_371_707_708_594e-17));
    let e300 = Poly::<RBig>::from_f64(&[1e300]).unwrap();
    assert_eq!(e300.mul(&e300).unwrap().to_dd(), Err(Error::RangeHigh));
    let tiny = Poly::<RBig>::from_f64(&[1e-300]).unwrap();
    assert_eq!(tiny.to_dd(), Err(Error::RangeLow));
    assert_eq!(tiny.mul(&tiny).unwrap().to_dd(), Err(Error::RangeLow));
    assert_eq!(Poly::<RBig>::zero().to_dd(), Ok(Poly::zero()));
    let edge = Poly::<RBig>::from_f64(&[ldexp(1.0, -969)]).unwrap();
    assert_eq!(edge.to_dd(), Ok(dd(&[ldexp(1.0, -969)])));
}

#[test]
fn product_accuracy_against_exact() {
    // Свёртка в double-double против точных дробей: ≤ c_n·u_d·Mₖ (ПД-1).
    let t: Vec<f64> = (1..=20).map(|i| f64::from(i) * 0.137 - 1.4).collect();
    let factors: Vec<Bounded> = t.iter().map(|&t| b(&[t, 1.0])).collect();
    let got = Bounded::product(&factors.iter().collect::<Vec<_>>()).unwrap();
    let exact_factors: Vec<_> = factors.iter().map(|f| f.poly().to_exact()).collect();
    let want = Poly::product(&exact_factors).unwrap();
    for ((g, w), m) in got.poly().to_exact().coeffs().iter().zip(want.coeffs()).zip(got.majorant())
    {
        assert!(nearest(&(g - w)).abs() <= 8.0 * 21.0 * U_DD * m);
    }
}

/// Точные значения пределов: сдвиг любой из констант обязан ронять тест.
#[test]
fn limits_are_pinned() {
    assert_eq!(MAX_DEGREE, 10_000);
    let step = |e: i32| 1.0 - ldexp(1.0, e);
    assert!(Bounded::new(dd(&[1.0]), p(&[step(-41)])).is_ok());
    assert_eq!(Bounded::new(dd(&[1.0]), p(&[step(-39)])), Err(Error::OutOfDomain));
}
