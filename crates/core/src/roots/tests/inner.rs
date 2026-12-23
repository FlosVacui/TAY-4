//! Внутренние решения и оценки: стадия 3, центр группы, теорема Руше,
//! степень 2 с мажорантой. Числа выведены на простых множителях.

use super::super::cluster::center;
use super::super::compat::{grouped, rouche};
use super::super::eval::taylor;
use super::*;
use crate::U_DD;

fn point(hi: f64, lo: f64) -> ComplexDd {
    ComplexDd::new(Dd::from_sum(hi, lo), Dd::ZERO)
}

/// (p + 1)(p + 2)(p + 3).
fn three() -> Work {
    work(&once(&ints(&[1, 6, 11, 6])), 32.0)
}

/// (p + 1)²(p + 3).
fn double() -> Bounded {
    once(&ints(&[1, 5, 7, 3]))
}

#[test]
fn m_c_004_noise_from_the_majorant() {
    // шум Δ: 16u_d(4 + 4) + 48u_d(2·3 + 2(1·6 + 1·2)) = 1184u_d
    let r = find(&with_majorant(&[1.0, 2.0, 1.0], &[3.0, 5.0, 7.0])).unwrap();
    assert_eq!(sizes(&r), [2, 2]);
    near(r.as_slice()[0].radius, (1184.0 * U_DD).sqrt() / 2.0 + crate::U, 1e-9);
    near(r.as_slice()[0].sensitivity, (crate::U * 15.0).sqrt(), 1e-12);
    // простые корни −1 и −2: √Δ = 1
    let big = 1e13;
    let r = find(&with_majorant(&[1.0, 3.0, 2.0], &[2.0, 5.0, big])).unwrap();
    let noise = 16.0 * 17.0 + 48.0 * (3.0 * 2.0 + 2.0 * ((big - 2.0) + 2.0 * 1.0));
    for (r, x) in r.as_slice().iter().zip([1.0, 2.0]) {
        let excess = x * x + 2.0 * x + (big - 2.0);
        near(r.radius, U_DD * (noise / 2.0 + 24.0 * excess) + crate::U * x, 1e-9);
        near(r.sensitivity, crate::U * (2.0 * x * x + 5.0 * x + big), 1e-12);
    }
}

#[test]
fn m_c_004_no_cancellation() {
    // отношение корней 10²⁴: вычитание потеряло бы 24 цифры из 32
    for sign in [1.0, -1.0] {
        let r = find(&from_f64(&[1.0, sign * 1e12, 1.0])).unwrap();
        let mut z = values(&r);
        z.sort_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
        assert_eq!(z, [(-sign * 1e-12, 0.0), (-sign * 1e12, 0.0)]);
        // неровные числа: поправка a₂/a₁² ≈ 10⁻²⁴ за пределами f64
        let (a1, a2) = (1_234_567_890_123.456_7, 1.7);
        let r = find(&from_f64(&[1.0, sign * a1, a2])).unwrap();
        let small = values(&r).into_iter().map(|z| z.0.abs()).fold(f64::INFINITY, f64::min);
        near(small, a2 / a1, 2.3e-16);
    }
}

#[test]
fn m_c_016_stage_three_guards() {
    let w = work(&cube_minus_one(), 32.0);
    let start = |z: [f64; 3]| z.map(|x| Complex::new(x, 0.0));
    // совпавшие узлы и a' = 0 в начале: сдвиг, затем обычная сходимость
    for z in [[2.0, 2.0, -3.0], [0.0, 2.0, -3.0]] {
        let nodes = w.stage3(&start(z), 500);
        assert!(!nodes.failed && nodes.passes[1] < 40, "{:?}", nodes.passes);
        assert!(nodes.z.iter().all(|z| (z.abs() - 1.0).abs() < 1e-15));
        let sum = nodes.z.iter().fold(ComplexDd::ZERO, |s, &z| s + z);
        assert!(sum.abs() < 1e-30, "{:e}", sum.abs());
    }
}

#[test]
fn m_c_016_failure_threshold() {
    // Предел 0: неудача, если невязка больше 64·n·u_d·Bₐ. У −1 + δ невязка 2δ,
    // Bₐ = 24: граница δ = 1,136·10⁻²⁸. Стадия начинает с f64, поэтому сдвинут
    // не узел, а корень: свободный член 6 − 2δ.
    for (delta, failed) in [(1.12e-28, false), (1.15e-28, true)] {
        let c = [1.0, 6.0, 11.0, 6.0].map(Dd::from);
        let a = [c[0], c[1], c[2], Dd::from_sum(6.0, -2.0 * delta)];
        let w = Work::new(&a, &[1.0, 6.0, 11.0, 6.0], 32.0).unwrap();
        // у −2 и −3 граница больше: Bₐ = 60 и 120
        let z = [-1.0, -2.0, -3.0].map(|x| Complex::new(x, 0.0));
        assert_eq!(w.stage3(&z, 0).failed, failed, "{delta:e}");
    }
}

#[test]
fn m_c_016_total_limit_counts_both_stages() {
    let (d, m) = system60();
    let p = Bounded::new(d.to_dd().unwrap(), m.to_dd().unwrap().to_f64()).unwrap();
    let nodes = work(&p, 488.0).solve(Limits { single: 60, total: 16 });
    assert_eq!(nodes.passes, [14, 2]);
}

#[test]
fn m_c_016_polish() {
    let w = three();
    let run = |mut z: [ComplexDd; 3]| {
        w.polish(&mut z);
        z
    };
    let z = run([point(-1.0, 1e-10), point(-2.0, 1e-12), point(-3.0, 0.0)]);
    for (z, want) in z.iter().zip([-1.0, -2.0, -3.0]) {
        assert!((*z - point(want, 0.0)).abs() < 1e-30);
    }
    // шаг 10⁻¹⁰ против половины зазора: 0,75·10⁻¹⁰ — нет, 1,25·10⁻¹⁰ — да
    for (gap, moves) in [(1.5e-10, false), (2.5e-10, true)] {
        let first = point(-1.0, 1e-10);
        let z = run([first, point(-1.0, 1e-10 + gap), point(-3.0, 0.0)]);
        assert_eq!(z[0] != first, moves, "{gap:e}");
    }
}

#[test]
fn m_c_018_taylor() {
    // в точке −2 у (p+1)(p+2)(p+3): t³ − t; по модулям в точке 2: 60, 47, 12, 1
    let a = [1.0, 6.0, 11.0, 6.0].map(Dd::from);
    let t = taylor(&a, &[2.0, 12.0, 22.0, 13.0], point(-2.0, 0.0), 3);
    assert_eq!(t.t, [0.0, -1.0, 0.0, 1.0].map(|x| point(x, 0.0)));
    assert_eq!(t.b, [60.0, 47.0, 12.0, 1.0]);
    assert_eq!(t.bm, [121.0, 94.0, 24.0, 2.0]);
}

#[test]
fn m_c_018_center() {
    let w = work(&double(), 32.0);
    // центр — корень T₁, начало сдвинуто; радиус — от центра вместе с кругом
    let z = [point(-1.0, 3e-9), point(-1.0, -1e-9)];
    let (c, r) = center(&w, &z, &[1e-8, 2e-8]).unwrap();
    assert!((c - point(-1.0, 0.0)).abs() < 1e-31);
    near(r, 2.1e-8, 1e-12);
    // Два корня −1 ± δ: T₀ = −2δ² против 16·u_d·(12·16 + 32·16).
    // Граница δ = 1,667·10⁻¹⁴
    for (delta, fits) in [(1.6e-14, true), (1.73e-14, false)] {
        let square = Dd::from(delta) * delta;
        // ((p + 1)² − δ²)(p + 3)
        let a = [Dd::ONE, Dd::from(5.0), Dd::from(7.0) - square, Dd::from(3.0) - square * 3.0];
        let w = Work::new(&a, &[1.0, 5.0, 7.0, 3.0], 32.0).unwrap();
        let z = [point(-1.0, delta), point(-1.0, -delta)];
        assert_eq!(center(&w, &z, &[delta; 2]).is_some(), fits, "{delta:e}");
    }
    // ложный центр: пара −1 и −3 — не двойной корень
    assert!(center(&w, &[point(-1.0, 0.0), point(-3.0, 0.0)], &[1.5; 2]).is_none());
}

#[test]
fn m_c_052_rouche() {
    let w = work(&double(), 32.0);
    let c = point(-1.0, 0.0);
    // T₂ = 2, T₃ = 1: 2r² > r³ при r < 2
    assert!(rouche(&w, c, 2, 1.9) && !rouche(&w, c, 2, 2.1));
    assert!(!rouche(&w, c, 1, 1e-3) && !rouche(&w, c, 3, 1.0));
    assert!(rouche(&w, c, 3, 2.1));
    // Ошибки сборки x = 32·u_d·M при всех Mᵢ = M, r = ½:
    // 0,5 − x > 4x + 3x + 0,125 + 0,125x, граница x = 0,04615
    for (x, holds) in [(0.0455, true), (0.0468, false)] {
        let m = x / (32.0 * U_DD);
        let w = Work::new(&[1.0, 5.0, 7.0, 3.0].map(Dd::from), &[m; 4], 32.0).unwrap();
        assert_eq!(rouche(&w, c, 2, 0.5), holds, "{x}");
    }
}

#[test]
fn m_c_052_repeated_values() {
    let w = work(&double(), 32.0);
    let z = [-1.0, -1.0, -3.0].map(|x| point(x, 0.0));
    let (c, failed) = grouped(&w, &z);
    assert!(!failed);
    assert_eq!(c.iter().map(|c| c.multiplicity).collect::<Vec<_>>(), [2, 2, 1]);
    // R = [3·E_d(1)/2]^½ + u, E_d(1) = u_d(12 + 32)·16
    near(c[0].r, (3.0 * U_DD * 44.0 * 16.0 / 2.0).sqrt() + crate::U, 1e-9);
    // тот же набор как совпавшие узлы основного режима: общая граница Коши
    let c = compat_coincident(&w, &z);
    assert_eq!([c[0].r, c[2].r], [9.0, 11.0]);
    // ложный повтор и соседняя группа ближе радиуса
    let (c, failed) = grouped(&w, &[-1.0, -1.0, -3.5].map(|x| point(x, 0.0)));
    assert!(failed && c[0].r == 9.0);
    let (_, failed) = grouped(&w, &[z[0], z[0], point(-1.0, 1e-20)]);
    assert!(failed);
}
