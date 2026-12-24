//! Поиск автоколебаний против решений, найденных иначе (М-K-042, М-K-043), и
//! сумма по корням против интегратора (М-K-082).
#![allow(clippy::unwrap_used, missing_docs)]

use core::f64::consts::PI;

use proptest::prelude::*;
use tay4_core::freq::{AxisLine, Channel, Phase, Range, Term, crossings};
use tay4_core::harmonic::{
    Cause, CycleStability, Cycles, Describing, State, Verdict, cycles, describing_by_quadrature,
    existence, right_roots, search_limit, stability,
};
use tay4_core::math::exp10;
use tay4_core::nonlin::{MAX_PARAMS, Nonlinearity};
use tay4_core::response::{Refusal, RootResponse};
use tay4_core::roots::{self, Side};
use tay4_core::{Bounded, Dd, Poly};

fn p(c: &[f64]) -> Bounded {
    Bounded::from(&Poly::new(c.to_vec()).unwrap())
}

fn law(kind: u8, q: &[f64]) -> Nonlinearity {
    let mut all = [0.0; MAX_PARAMS];
    all[..q.len()].copy_from_slice(q);
    Nonlinearity::new(kind, all).unwrap()
}

/// Множитель знаменателя: интегратор, звено первого порядка, пара.
fn factor() -> impl Strategy<Value = Vec<f64>> {
    let t = || (-1.5..1.0f64).prop_map(exp10);
    prop_oneof![
        1 => Just(vec![1.0, 0.0]),
        6 => t().prop_map(|t| vec![t, 1.0]),
        1 => t().prop_map(|t| vec![t, -1.0]),
        3 => (t(), 0.02..1.0f64).prop_map(|(t, z)| vec![t * t, 2.0 * z * t, 1.0]),
    ]
}

/// Числитель и знаменатель строго правильной дроби.
fn plant() -> impl Strategy<Value = (Bounded, Bounded)> {
    let gain = (-1.0..2.5f64).prop_map(exp10);
    let zero = prop::option::of((-1.5..1.0f64).prop_map(exp10));
    (gain, zero, prop::collection::vec(factor(), 2..5)).prop_map(|(k, zero, den)| {
        let den: Vec<Bounded> = den.iter().map(|c| p(c)).collect();
        let den = Bounded::product(&den.iter().collect::<Vec<_>>()).unwrap();
        (zero.map_or_else(|| p(&[k]), |t| p(&[k * t, k])), den)
    })
}

fn channel(num: &Bounded, den: &Bounded, tau: f64) -> Channel {
    let term = |x: &Bounded, tau: f64| Term::new(vec![x.clone()], Dd::from(tau)).unwrap();
    Channel::new(&[term(num, tau)], &[term(den, 0.0)]).unwrap()
}

/// Законы без памяти: N вещественен.
fn real_law() -> impl Strategy<Value = Nonlinearity> {
    let v = |a: i32, b: i32| (a..b).prop_map(|k| f64::from(k) / 100.0);
    prop_oneof![
        (v(20, 300), v(0, 150), v(1, 200)).prop_map(|(c, a, d)| law(2, &[c, a, a + d, 0.0])),
        (v(-200, 200), v(-200, 200), v(-50, 50)).prop_map(|(a, b, c)| law(7, &[a, 0.3, b, 0.0, c])),
        (v(20, 300), v(10, 200)).prop_map(|(k, c)| law(8, &[k, c])),
        (v(20, 300), v(10, 200)).prop_map(|(k, a)| law(9, &[k, a])),
        prop::collection::vec((v(5, 150), v(-200, 200)), 2..6).prop_map(|t| {
            let mut x = -2.0;
            let points = t.iter().flat_map(|&(dx, y)| {
                x += dx;
                [x, y]
            });
            law(12, &points.collect::<Vec<_>>())
        }),
    ]
}

/// Решение (a, ω) есть в ответе или лежит в неразобранной области.
fn covered(r: &Cycles, a: f64, omega: f64, digits: f64) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() <= digits * y;
    let within = |x: f64, i: (f64, f64)| x >= i.0 * (1.0 - digits) && x <= i.1 * (1.0 + digits);
    r.found.iter().any(|c| near(c.amplitude, a) && near(c.omega, omega))
        || r.unresolved.iter().any(|g| within(omega, g.omega) && within(a, g.amplitude))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 40, ..ProptestConfig::default() })]

    /// Вещественный N: частоты — пересечения годографа с осью Re, их находит
    /// `core::freq`; амплитуды — смены знака N(a) + 1/U на густой сетке.
    #[test]
    fn m_k_042_real_laws_lose_nothing((num, den) in plant(), law in real_law()) {
        let Some(n) = Describing::new(&law) else { return Ok(()) };
        let ch = channel(&num, &den, 0.0);
        let r = cycles(&ch, &n, 1e4, &()).unwrap();
        let grid: Vec<f64> = (0..=6000).map(|k| exp10(f64::from(k) * 0.001 - 3.0)).collect();
        let phase = Phase::track(&ch, 1e4, &()).unwrap();
        let axis = crossings(&phase, Range::new(1e-5, 1e4).unwrap(), AxisLine::Real, &()).unwrap();
        let mut wanted = 0;
        for x in &axis.points {
            let need = -1.0 / x.value;
            for a in grid.windows(2) {
                let (Some(l), Some(h)) = (n.at(a[0]), n.at(a[1])) else { continue };
                if (l.re - need) * (h.re - need) < 0.0 {
                    prop_assert!(covered(&r, a[0], x.omega, 3e-3), "{law:?} {} {}: {r:?}", a[0], x.omega);
                    wanted += 1;
                }
            }
        }
        prop_assert!(wanted == 0 || r.verdict() != Verdict::Absent);
        // выдуманных нет: частота — пересечение оси, N(a) — нужный
        for c in &r.found {
            let at = axis.points.iter().find(|x| (x.omega - c.omega).abs() <= 1e-9 * c.omega);
            let Some(x) = at else {
                prop_assert!(axis.gaps.iter().any(|g| g.from <= c.omega && c.omega <= g.to), "{c:?}");
                continue;
            };
            prop_assert!((c.gain.re * x.value + 1.0).abs() < 1e-9, "{c:?} {x:?}");
        }
    }

    /// Двухпозиционное реле: Im(−1/N) = −πh/(4C) постоянна, поэтому частоты —
    /// корни многочлена 4C·Im(B·D̄) + πh·|D|² = 0, a² = h² + (4C·Re W/π)².
    #[test]
    fn m_k_042_hysteresis_in_closed_form(
        (num, den) in plant(),
        c in 0.2..3.0f64,
        a in prop_oneof![Just(0.0), 0.05..1.5f64],
        lead in any::<bool>(),
    ) {
        let kind = if lead && a > 0.0 { 4 } else { 3 };
        let relay = law(kind, &[c, a]);
        let n = Describing::new(&relay).unwrap();
        let ch = channel(&num, &den, 0.0);
        let r = cycles(&ch, &n, 1e6, &()).unwrap();
        let on = a + 1e-4;
        // у опережающего реле Im(−1/N) = +π(a − δ)/(4C)
        let level = if kind == 4 { a - 1e-4 } else { -on };
        let k = PI * level / (4.0 * c);
        // Im W = k: многочлен от ω
        let parts = |x: &Bounded| {
            let m = x.degree();
            let (mut re, mut im) = (vec![0.0; m + 1], vec![0.0; m + 1]);
            for (i, v) in x.poly().coeffs().iter().enumerate() {
                let v = v.to_f64();
                match (m - i) % 4 {
                    0 => re[i] = v,
                    1 => im[i] = v,
                    2 => re[i] = -v,
                    _ => im[i] = -v,
                }
            }
            (p(&re), p(&im))
        };
        let ((br, bi), (dr, di)) = (parts(&num), parts(&den));
        let mul = |a: &Bounded, b: &Bounded| a.mul(b).unwrap();
        let cross = mul(&bi, &dr).add(&mul(&br, &di).neg()).unwrap();
        let square = mul(&dr, &dr).add(&mul(&di, &di)).unwrap();
        let f = cross.add(&mul(&square, &p(&[-k]))).unwrap();
        let found = roots::find(&f, &()).unwrap();
        let mut simple = 0;
        for x in found.groups() {
            let omega = x.center.re;
            if x.center.im != 0.0 || omega <= 0.0 || x.multiplicity > 1 {
                continue;
            }
            let w = ch.at(omega).unwrap().nyquist().unwrap();
            let amplitude = (level * level + (4.0 * c * w.re / PI) * (4.0 * c * w.re / PI)).sqrt();
            if w.re < 0.0 {
                // у самого порога, a = h, амплитуду решает последний разряд
                let clear = amplitude > on * (1.0 + 1e-9);
                prop_assert!(!clear || covered(&r, amplitude, omega, 1e-6), "{amplitude} {omega}: {r:?}");
                simple += 1;
            }
        }
        prop_assert!(r.found.len() <= simple + found.groups().iter().filter(|g| g.multiplicity > 1).count(),
            "{simple}: {r:?}");
    }

    /// Законы с памятью и запаздывание. На каждой частоте амплитуда берётся из
    /// равенства аргументов N(a) = −1/W (аргумент монотонен по a), решения —
    /// смены знака разности модулей.
    #[test]
    fn m_k_042_laws_with_memory_and_delay(
        (num, den) in plant(),
        c in 0.2..3.0f64,
        a in 0.02..1.5f64,
        gap in 0.0..2.0f64,
        kind in prop::sample::select(vec![3_u8, 4, 5, 6, 11]),
        tau in prop_oneof![Just(0.0), 0.02..2.0f64],
        integrators in 0..3_usize,
    ) {
        let law = match kind {
            3 | 4 => law(kind, &[c, a]),
            11 => law(kind, &[c, a, 0.0]),
            _ => law(kind, &[c, a, a + gap]),
        };
        let den = (0..integrators).fold(den, |d, _| d.mul(&p(&[1.0, 0.0])).unwrap());
        let n = Describing::new(&law).unwrap();
        let ch = channel(&num, &den, tau);
        let r = cycles(&ch, &n, 100.0, &()).unwrap();
        // ниже b + δ у типа 6 второй кусок с вещественным N: здесь не проверяется
        let on = if kind == 6 { a + gap + 1e-4 } else { n.threshold() };
        // тангенс угла N и модуль на амплитуде a
        let at = |a: f64| n.at(a).map_or((0.0, 0.0), |z| (z.im / z.re, z.abs()));
        let lead = matches!(kind, 4 | 6);
        // log₁₀(a/h − 1) от −11 до 12
        let amplitude = |x: f64| on * (1.0 + exp10(x));
        let solve = |omega: f64| {
            let w = ch.at(omega).ok()?.nyquist().ok()?;
            let need = tay4_core::Complex::new(-1.0, 0.0) / w;
            let tangent = need.im / need.re;
            if !(need.re > 0.0 && (tangent > 0.0) == lead) {
                return None;
            }
            // |тангенс| убывает с амплитудой
            let (mut lo, mut hi) = (-11.0, 12.0);
            if at(amplitude(lo)).0.abs() < tangent.abs() || at(amplitude(hi)).0.abs() > tangent.abs() {
                return None;
            }
            for _ in 0..60 {
                let m = 0.5 * (lo + hi);
                if at(amplitude(m)).0.abs() > tangent.abs() { lo = m } else { hi = m }
            }
            let a = amplitude(0.5 * (lo + hi));
            Some((a, at(a).1 / need.abs() - 1.0))
        };
        let mut grid: Vec<f64> = (0..2400).map(|k| exp10(f64::from(k) * 0.0033 - 6.0)).collect();
        if tau > 0.0 {
            grid.extend((1..).map(|k| f64::from(k) * 0.05 / tau).take_while(|&w| w < 90.0));
            grid.sort_by(f64::total_cmp);
        }
        let mut last: Option<(f64, f64, f64)> = None;
        for omega in grid.into_iter().filter(|&w| w < 90.0) {
            let now = solve(omega).map(|(a, d)| (omega, a, d));
            if let (Some((w, a, d)), Some((w1, a1, d1))) = (last, now)
                && d * d1 < 0.0
                // разрыв, а не ноль
                && d.abs().max(d1.abs()) < 0.5
            {
                let (wide, high) = ((w1 / w - 1.0) * 1.01, a1.max(a) / a1.min(a) - 1.0);
                let t = d / (d - d1);
                let (w, a) = (w + t * (w1 - w), a + t * (a1 - a));
                prop_assert!(covered(&r, a, w, wide.max(high * 1.01) + 1e-9), "{kind} {a} {w} τ = {tau}: {r:?}");
            }
            last = now;
        }
    }

    /// Рядом с касанием: у реле с зоной две амплитуды известны в замкнутом
    /// виде, x²(1 − x²) = κ², x = a_N/a.
    #[test]
    fn m_k_042_near_tangency(power in -10.5..-1.0f64, above in any::<bool>()) {
        let n = Describing::classical(&law(5, &[1.0, 1.0, 1.0])).unwrap();
        let eps = if above { exp10(power) } else { -exp10(power) };
        // K/(p(0,5p + 1)²): W(j2) = −K/4, касание при K = 2π
        let gain = 2.0 * PI * (1.0 + eps);
        let den = p(&[1.0, 0.0]).mul(&p(&[0.5, 1.0])).unwrap().mul(&p(&[0.5, 1.0])).unwrap();
        let r = cycles(&channel(&p(&[gain]), &den, 0.0), &n, 1e3, &()).unwrap();
        if above {
            let kappa = PI / gain;
            let d = (1.0 - 4.0 * kappa * kappa).max(0.0).sqrt();
            for x in [(1.0 - d) / 2.0, (1.0 + d) / 2.0] {
                // у самого касания амплитуда чувствительна: √ε
                prop_assert!(covered(&r, 1.0 / x.sqrt(), 2.0, 1e-9 + 4e-12 / d), "{eps:e} {r:?}");
            }
            prop_assert!(r.found.len() == 2 || !r.unresolved.is_empty(), "{eps:e} {r:?}");
        } else {
            // выдуманных решений нет, а сомнение названо
            prop_assert!(r.found.is_empty(), "{eps:e} {r:?}");
            prop_assert!(-eps < 1e-10 || r.verdict() == Verdict::Absent, "{eps:e} {r:?}");
        }
        for g in &r.unresolved {
            prop_assert!(eps.abs() < 1e-10 && g.cause == Cause::Unresolved, "{eps:e} {g:?}");
        }
    }

    /// Счёт правых корней фазой (задержка мала) — как у Рауса без задержки.
    #[test]
    fn m_k_043_phase_count_agrees_with_routh((num, den) in plant(), k in -1.0..2.0f64) {
        let gain = tay4_core::Complex::new(exp10(k), 0.0);
        let exact = right_roots(&channel(&num, &den, 0.0), gain, 1.0, &()).unwrap().unwrap();
        // запас: корни контура далеко от оси
        let closed = den.add(&num.mul(&p(&[gain.re])).unwrap()).unwrap();
        let far = roots::find(&closed, &()).unwrap();
        prop_assume!(far.groups().iter().all(|g| g.center.re.abs() > 1e-3 && g.side() != Side::Axis));
        // высокочастотные корни задержки лежат слева, пока |KW| < 1 у ω ~ 1/τ
        let late = right_roots(&channel(&num, &den, 1e-9), gain, 1.0, &()).unwrap();
        prop_assert_eq!(late, Some(exact));
    }

    /// Сумма по корням удовлетворяет самому уравнению: h(0) = 0, а интеграл w
    /// по Симпсону даёт h.
    #[test]
    fn m_k_082_weight_is_the_derivative((num, den) in plant(), end in 0.1..5.0f64) {
        let r = match RootResponse::new(&num, &den, &()) {
            Ok(r) => r,
            Err(e) => {
                prop_assert!(matches!(e, Refusal::PoleAtZero | Refusal::ClosePoles), "{e:?}");
                return Ok(());
            }
        };
        let h0 = r.step(0.0).unwrap();
        prop_assert!(h0.value.abs() <= h0.error, "{h0:?}");
        let fastest = r.modes().iter().map(|m| m.pole.abs()).fold(1.0, f64::max);
        // на коротком окне w ~ tᵏ, и восьми отрезков Симпсону мало
        let n = ((40.0 * end * fastest).ceil() as u32 * 2).max(64);
        let step = end / f64::from(n);
        let mut sum = 0.0;
        let mut top = 0.0_f64;
        for k in 0..=n {
            let w = r.weight(f64::from(k) * step).unwrap();
            let c = if k == 0 || k == n { 1.0 } else if k % 2 == 1 { 4.0 } else { 2.0 };
            sum += c * w.value;
            top = top.max(w.value.abs());
        }
        let h = r.step(end).unwrap();
        prop_assert!((sum * step / 3.0 - h.value).abs() <= 1e-6 * top * end + h.error, "{h:?}");
    }
}

proptest! {
    // худший случай исчерпывает бюджет поиска: в отладке это секунды
    #![proptest_config(ProptestConfig {
        cases: if cfg!(debug_assertions) { 6 } else { ProptestConfig::default().cases },
        ..ProptestConfig::default()
    })]

    /// Любые числа: паники нет, и ответ либо с доказательством, либо с причиной.
    #[test]
    fn extreme_numbers_do_not_panic(
        kind in 2_u8..=12,
        q in prop::array::uniform5(-300.0..300.0f64),
        signs in any::<[bool; 5]>(),
        den in prop::collection::vec(-60.0..60.0f64, 1..5),
        tau in prop_oneof![Just(0.0), (-20.0..20.0f64).prop_map(exp10)],
        a in -300.0..300.0f64,
    ) {
        let mut all = [0.0; MAX_PARAMS];
        for (x, (e, s)) in all.iter_mut().zip(q.iter().zip(signs)) {
            *x = if s { exp10(*e / 10.0) } else { -exp10(*e) };
        }
        let Ok(n) = Nonlinearity::new(kind, all) else { return Ok(()) };
        let _ = describing_by_quadrature(&n, exp10(a), 1);
        let Some(d) = Describing::new(&n) else { return Ok(()) };
        let _ = d.at(exp10(a));
        let den: Vec<f64> = den.iter().map(|&e| exp10(e)).chain([1.0]).collect();
        let den = Term::new(vec![p(&den)], Dd::ZERO).unwrap();
        let Ok(ch) = Channel::new(&[Term::new(vec![p(&[1.0])], tau.into()).unwrap()], &[den]) else {
            return Ok(());
        };
        let r = cycles(&ch, &d, search_limit(&ch).min(1e4), &()).unwrap();
        for c in &r.found {
            prop_assert!(c.amplitude.is_finite() && c.omega > 0.0 && c.gain.is_finite(), "{c:?}");
        }
    }
}

/// Правый полюс канала (ОМ-K-13): геометрический признак говорит «устойчиво»,
/// а контур при этой амплитуде имеет ещё правые корни. Ответ — «не определена».
#[test]
fn m_k_043_geometry_alone_is_not_enough() {
    // лишняя неустойчивая мода почти сокращена числителем
    let num = p(&[2.0]).mul(&p(&[1.0, -1.02])).unwrap();
    let den = [[1.0, 0.0], [0.5, 1.0], [0.5, 1.0], [1.0, -1.0]].map(|c| p(&c));
    let den = Bounded::product(&den.iter().collect::<Vec<_>>()).unwrap();
    let ch = channel(&num, &den, 0.0);
    let n = Describing::new(&law(3, &[1.0, 0.0])).unwrap();
    let r = cycles(&ch, &n, 1e3, &()).unwrap();
    let checks: Vec<_> =
        (0..r.found.len()).map(|i| stability(&ch, &n, &r, i, &()).unwrap()).collect();
    assert!(
        checks.iter().any(|c| c.geometric == Some(true)
            && c.verdict == CycleStability::Undetermined
            && c.right == [Some(3), Some(1)]),
        "{checks:?}"
    );
}

/// Консервативный контур: K/p² и закон без памяти — решения сплошной линией.
#[test]
fn m_k_042_conservative_loop_is_a_continuum() {
    let ch = channel(&p(&[2.0]), &p(&[1.0, 0.0, 0.0]), 0.0);
    let r = cycles(&ch, &Describing::new(&law(8, &[1.0, 1.0])).unwrap(), 1e3, &()).unwrap();
    assert!(r.verdict() == Verdict::Undetermined, "{r:?}");
    assert!(r.unresolved.iter().all(|g| g.cause == Cause::Continuum), "{r:?}");
    // у типа 6 ниже b + δ N вещественен: линия есть и здесь
    let r = cycles(&ch, &Describing::new(&law(6, &[1.0, 0.3, 0.6])).unwrap(), 1e3, &()).unwrap();
    assert!(r.found.is_empty() && !r.unresolved.is_empty(), "{r:?}");
    assert!(r.unresolved.iter().all(|g| g.cause == Cause::Continuum), "{r:?}");
    // реле с памятью линию разрывает: решений нет ни на какой частоте
    let r = cycles(&ch, &Describing::new(&law(3, &[1.0, 0.1])).unwrap(), 1e3, &()).unwrap();
    assert!(r.verdict() == Verdict::Absent && r.is_complete(), "{r:?}");
    // насыщение на границе устойчивости линейного контура: K = 4/W… ровно
    let den = p(&[1.0, 0.0]).mul(&p(&[0.5, 1.0])).unwrap().mul(&p(&[0.5, 1.0])).unwrap();
    let ch = channel(&p(&[4.0]), &den, 0.0);
    let r = cycles(&ch, &Describing::new(&law(8, &[1.0, 1.0])).unwrap(), 1e3, &()).unwrap();
    let g = r.unresolved.first().unwrap();
    assert!(r.found.is_empty() && g.omega.0 <= 2.0 && 2.0 <= g.omega.1, "{r:?}");
}

/// K_min у астатических объектов (R-5.6b-1): 36 сочетаний объекта и закона,
/// усиление от 0,01 до 5. Раньше тринадцать из них не кончались.
#[test]
fn dz_2_least_gain_of_astatic_plants() {
    let k = |d: &[&[f64]]| {
        Bounded::product(&d.iter().map(|c| p(c)).collect::<Vec<_>>().iter().collect::<Vec<_>>())
            .unwrap()
    };
    let int: &[f64] = &[1.0, 0.0];
    let plants = [
        (p(&[1.0]), k(&[int, &[2.2, 1.0], &[1.5, 1.0]])),
        (p(&[1.0]), k(&[int, &[2.2, 1.0]])),
        (p(&[3.0, 1.0]), k(&[int, int, &[1.5, 1.0]])),
    ];
    let laws: [(u8, &[f64]); 8] = [
        (5, &[2.1, 1.8, 1.8]),
        (3, &[2.1, 0.0]),
        (3, &[2.1, 0.5]),
        (2, &[2.1, 0.5, 1.5, 0.0]),
        (8, &[2.0, 1.0]),
        (9, &[1.0, 0.5]),
        (11, &[1.0, 0.5]),
        (5, &[2.1, 1.5, 1.8]),
    ];
    // K_min при объекте 1/(p(2,2p + 1)(1,5p + 1)): 37/33 от предела N(a)
    let third = 3.7 / 3.3;
    let zone = 4.2 / (1.8 * PI);
    let expected: [[Option<(f64, f64)>; 8]; 3] = [
        [
            Some((third / zone, 2e-4)),
            None,
            None,
            Some((0.904_420_4, 1e-6)),
            Some((third / 2.0, 1e-9)),
            Some((third, 1e-9)),
            None,
            Some((1.140_121_5, 2e-4)),
        ],
        [None; 8],
        [None; 8],
    ];
    let mut count = 0;
    for ((num, den), wanted) in plants.iter().zip(expected) {
        for ((kind, q), wanted) in laws.iter().zip(wanted) {
            for classical in [false, true] {
                if classical && !matches!(kind, 3 | 5) {
                    continue;
                }
                let law = law(*kind, q);
                // в отладке двойной интегратор с памятью — секунды на случай
                let slow = num.degree() > 0 && law.has_memory() && !classical;
                if slow && cfg!(debug_assertions) {
                    continue;
                }
                let n = if classical { Describing::classical(&law) } else { Describing::new(&law) };
                let ch = channel(num, den, 0.0);
                let r = existence(0.01, 5.0, |k| ch.scaled(k), &n.unwrap(), search_limit(&ch), &())
                    .unwrap();
                count += 1;
                assert_eq!((r[0].from, r[r.len() - 1].to), (0.01, 5.0));
                assert!(r.windows(2).all(|w| w[0].to == w[1].from));
                let Some((least, digits)) = wanted else { continue };
                let digits = if classical { digits.min(1e-9) } else { digits };
                if *kind == 5 && q[1] < q[2] {
                    continue;
                }
                let states: Vec<_> = r.iter().map(|s| s.state).collect();
                assert_eq!(states, [State::Absent, State::Unknown, State::Present], "{r:?}");
                assert!(r[1].to - r[1].from < 1e-8);
                assert!((r[2].from - least).abs() <= digits * least, "{least}: {r:?}");
            }
        }
    }
    assert_eq!(count, if cfg!(debug_assertions) { 31 } else { 36 });
}
