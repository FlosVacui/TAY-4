//! Внутренние решения и оценки: стадия 3, центр группы, теорема Руше,
//! степень 2 с мажорантой. Числа выведены на простых множителях.

use super::super::cluster::center;
use super::super::compat::grouped;
use super::super::disk::Disk;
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
    let r = find(&with_majorant(&[1.0, 2.0, 1.0], &[3.0, 5.0, 7.0]), &()).unwrap();
    assert_eq!(sizes(&r), [2, 2]);
    near(r.as_slice()[0].radius, (1184.0 * U_DD).sqrt() / 2.0 + crate::U, 1e-9);
    near(r.as_slice()[0].sensitivity, (crate::U * 15.0).sqrt(), 1e-12);
    // простые корни −1 и −2: √Δ = 1
    let big = 1e13;
    let r = find(&with_majorant(&[1.0, 3.0, 2.0], &[2.0, 5.0, big]), &()).unwrap();
    let noise = 16.0 * 17.0 + 48.0 * (3.0 * 2.0 + 2.0 * ((big - 2.0) + 2.0 * 1.0));
    // от шума Δ: у большего корня η/(2√Δ), у меньшего η/(4√Δ|q|), q = −2
    for (r, x, share) in [(r.as_slice()[0], 1.0, 8.0), (r.as_slice()[1], 2.0, 2.0)] {
        let excess = x * x + 2.0 * x + (big - 2.0);
        near(r.radius, U_DD * (noise / share + 24.0 * excess) + crate::U * x, 1e-9);
        near(r.sensitivity, crate::U * (2.0 * x * x + 5.0 * x + big), 1e-12);
    }
}

#[test]
fn m_c_004_no_cancellation() {
    // отношение корней 10²⁴: вычитание потеряло бы 24 цифры из 32
    for sign in [1.0, -1.0] {
        let r = find(&from_f64(&[1.0, sign * 1e12, 1.0]), &()).unwrap();
        let mut z = values(&r);
        z.sort_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
        assert_eq!(z, [(-sign * 1e-12, 0.0), (-sign * 1e12, 0.0)]);
        // неровные числа: поправка a₂/a₁² ≈ 10⁻²⁴ за пределами f64
        let (a1, a2) = (1_234_567_890_123.456_7, 1.7);
        let r = find(&from_f64(&[1.0, sign * a1, a2]), &()).unwrap();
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
        let nodes = w.stage3(&start(z), 500, &()).unwrap();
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
        assert_eq!(w.stage3(&z, 0, &()).unwrap().failed, failed, "{delta:e}");
    }
}

#[test]
fn m_c_016_total_limit_counts_both_stages() {
    let (d, m) = system60();
    let p = Bounded::new(d.to_dd().unwrap(), m.to_dd().unwrap().to_f64()).unwrap();
    let nodes = work(&p, 488.0).solve(Limits { single: 60, total: 16 }, &()).unwrap();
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
    // центр — корень T₁, начало сдвинуто
    let z = [point(-1.0, 3e-9), point(-1.0, -1e-9)];
    let far = |_| f64::INFINITY;
    let c = center(&w, &z, &[1e-8, 2e-8], far).unwrap();
    assert!((c.c - point(-1.0, 0.0)).abs() < 1e-31);
    // R₀ = [3·ε₀/T₂]^½, ε₀ = u_d(12 + 32)·16, T₂ = 2
    let r0 = (3.0 * U_DD * 44.0 * 16.0 / 2.0).sqrt();
    near(c.radius, r0 + crate::U, 1e-6);
    // Чужой круг ближе R₀ или радиус покрытия меньше: остаётся покрытие,
    // оно — от центра вместе с кругом
    let c = center(&w, &z, &[1e-8, 2e-8], |_| 0.9 * r0).unwrap();
    near(c.radius, 2.1e-8, 1e-12);
    assert_eq!(c.error, c.radius);
    // Два корня −1 ± δ: T₀ = −2δ² против 16·u_d·(12·16 + 32·16).
    // Граница δ = 1,667·10⁻¹⁴
    for (delta, fits) in [(1.6e-14, true), (1.73e-14, false)] {
        let square = Dd::from(delta) * delta;
        // ((p + 1)² − δ²)(p + 3)
        let a = [Dd::ONE, Dd::from(5.0), Dd::from(7.0) - square, Dd::from(3.0) - square * 3.0];
        let w = Work::new(&a, &[1.0, 5.0, 7.0, 3.0], 32.0).unwrap();
        let z = [point(-1.0, delta), point(-1.0, -delta)];
        assert_eq!(center(&w, &z, &[delta; 2], far).is_some(), fits, "{delta:e}");
    }
    // ложный центр: пара −1 и −3 — не двойной корень
    assert!(center(&w, &[point(-1.0, 0.0), point(-3.0, 0.0)], &[1.5; 2], far).is_none());
}

/// Ровно μ корней в круге |p + 1| ≤ r?
fn rouche(w: &Work, mu: usize, r: f64) -> bool {
    Disk::new(w.input(), point(-1.0, 0.0), r).holds(mu, r)
}

#[test]
fn m_c_052_rouche() {
    let w = work(&double(), 32.0);
    // T₂ = 2, T₃ = 1: 2r² > r³ при r < 2
    assert!(rouche(&w, 2, 1.9) && !rouche(&w, 2, 2.1));
    assert!(!rouche(&w, 1, 1e-3) && !rouche(&w, 3, 1.0));
    assert!(rouche(&w, 3, 2.1));
    // Ошибки сборки x = 32·u_d·M при всех Mᵢ = M, r = ½:
    // 0,5 − x > 4x + 3x + 0,125 + 0,125x, граница x = 0,04615
    for (x, holds) in [(0.0455, true), (0.0468, false)] {
        let m = x / (32.0 * U_DD);
        let w = Work::new(&[1.0, 5.0, 7.0, 3.0].map(Dd::from), &[m; 4], 32.0).unwrap();
        assert_eq!(rouche(&w, 2, 0.5), holds, "{x}");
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

/// RV-5.4-1, R-5.4-1: снятый ненулевой коэффициент сдвигает корни, и это видно
/// в r, s и стороне.
#[test]
fn m_c_002_removed_coefficients_move_the_other_roots() {
    let covers = |r: &Roots, z: (f64, f64)| {
        r.as_slice().iter().any(|x| (x.z - Complex::new(z.0, z.1)).abs() <= x.radius)
    };
    // Точные корни +4·10⁻⁷ ± j; без поправки ответ был «слева» без метки
    let p = with_majorant(&[1.0, 2e-7, 1.0, 1e-6], &[1.0, 1.0, 1.0, 1e9]);
    let r = find(&p, &()).unwrap();
    assert_eq!((r.status(), r.count(Side::Left), marks(&r)), (Status::Ready, 0, 3));
    assert!(covers(&r, (4.000005e-7, 1.0)) && covers(&r, (-1.0000002e-6, 0.0)), "{r:?}");
    near(r.as_slice()[1].radius, 1e-6, 1e-3);
    // s — по полной мажоранте: ρ·10⁹/|a'(j)| = ρ·10⁹/2
    near(r.as_slice()[1].sensitivity, crate::U * 1e9 / 2.0, 1e-6);
    // сдвиг 10⁻¹³ корня −1
    let p = with_majorant(&[1.0, 3.0, 2.0, 1e-13], &[1.0, 3.0, 2.0, 1000.0]);
    let r = find(&p, &()).unwrap();
    assert_eq!(r.status(), Status::Ready);
    let one = r.as_slice()[1];
    assert!(one.z.re == -1.0 && one.radius >= 2e-13 && one.radius < 2.1e-13, "{one:?}");
    // Старший коэффициент, оба режима: корни [1; 10⁻⁷; 1] сдвинуты вправо
    let p = with_majorant(&[1e-6, 1.0, 1e-7, 1.0], &[1e9, 1.0, 1.0, 1.0]);
    for r in [find(&p, &()).unwrap(), super::super::compat::find(&p, &()).unwrap()] {
        assert_eq!((r.status(), r.as_slice().len()), (Status::Ready, 2));
        assert_eq!((r.count(Side::Left), marks(&r)), (0, 2));
        assert!(covers(&r, (4.5e-7, 1.0)), "{r:?}");
    }
    // Снят точный ноль: r прежний, растёт только s
    let p = with_majorant(&[1.0, 3.0, 2.0, 0.0], &[1.0, 3.0, 2.0, 1000.0]);
    let r = find(&p, &()).unwrap().as_slice()[1];
    near(r.radius, crate::U, 1e-9);
    near(r.sensitivity, crate::U * 1006.0, 1e-12);
}

#[test]
fn m_c_002_zero_circle_and_failure() {
    // Два нулевых корня от p²: точные — корни p² + bp + c с |b|, |c| у порога;
    // круг нуля обязан их накрыть
    let e = EPS_ZERO;
    let p = with_majorant(&[1.0, 0.99 * e * 1e6, 0.99 * e * 1e6], &[1.0, 1e6, 1e6]);
    let r = find(&p, &()).unwrap();
    assert_eq!((r.status(), r.as_slice().len(), r.groups().len()), (Status::Ready, 2, 1));
    let g = r.groups()[0];
    assert!(g.radius >= (0.99 * e * 1e6_f64).sqrt() && g.radius == g.center_error);
    // Снятый член больше соседнего корня: доказать нечего — неудача
    let p = with_majorant(&[1.0, 1e-7, 1e-6], &[1.0, 1e-7, 1e9]);
    let r = find(&p, &()).unwrap();
    assert_eq!((r.status(), marks(&r)), (Status::NotConverged, 2));
}

/// RV-5.4-1, R-5.4-3: радиус по Руше и ошибка центра.
#[test]
fn m_c_018_radius_of_a_multiple_root() {
    let power = |k| find(&once(&power(&plus(RBig::ONE), k)), &()).unwrap();
    for k in [12, 25] {
        // R₀ = (n·ε₀)^(1/n), ε₀ = u_d(4n + 8(n + 1))·2ⁿ
        let n = k as f64;
        let noise = U_DD * (12.0 * n + 8.0) * ldexp(1.0, k as i32);
        let radius = crate::math::pow(n * noise, 1.0 / n);
        let r = power(k);
        let g = r.groups()[0];
        assert_eq!((r.groups().len(), g.multiplicity, g.center.re), (1, k, -1.0));
        near(g.radius, radius, 1e-9);
        assert!(g.center_error >= crate::U && g.center_error < 1.001 * crate::U, "{g:?}");
        assert_eq!((g.side(), r.count(Side::Left)), (Side::Left, k));
    }
    // (p + 1)⁶⁰: ошибка сборки сдвигает корни на величину порядка 1
    let g = power(60).groups()[0];
    // R₀ = 0,72 теореме Руше не удовлетворяет, 2R₀ — да
    let noise = U_DD * 728.0 * ldexp(1.0, 60);
    near(g.radius, 2.0 * crate::math::pow(60.0 * noise, 1.0 / 60.0), 1e-9);
    assert_eq!(g.side(), Side::Axis);
}

#[test]
fn m_d_009_center_error_formula() {
    // (p² + 2δp + δ²·k)(p + 3) около нуля: центр c = 0 при корнях со средним −δ
    let d = 1e-9;
    let a = [1.0, 3.0 + 2.0 * d, 6.0 * d, 3e-17].map(Dd::from);
    let w = Work::new(&a, &a.map(|x| x.hi()), 32.0).unwrap();
    let disk = Disk::new(w.input(), ComplexDd::ZERO, 1e-8);
    let start = 4e-8;
    assert!(disk.holds(2, start));
    let e = disk.center_error(2, start);
    // среднее корней отстоит на δ (с точностью δ²): оценка не меньше и близка
    assert!(e >= d * (1.0 - 1e-8) && e < 1.1 * d, "{e:e}");
}

#[test]
fn m_c_017_huge_majorant_is_a_failure() {
    // R-5.4-6: степень 2, оценка за пределом
    let p = with_majorant(&[1.0, 3.0, 1.0], &[1.0, 1e300, 1.0]);
    let r = find(&p, &()).unwrap();
    for x in r.as_slice() {
        assert!(x.radius <= 1e300 && x.sensitivity <= 1e300);
    }
    let p = with_majorant(&[1e-140, 0.0, 1e140], &[1e-140, 1e300, 1e140]);
    let r = find(&p, &()).unwrap();
    assert_eq!((r.status(), marks(&r)), (Status::NotConverged, 2));
    assert!(r.as_slice().iter().all(|x| x.radius == 1e300));
}

#[test]
fn m_c_004_small_root_of_a_wide_pair() {
    // корни −10¹⁶ и −10⁻¹⁶: раньше меньший попадал «на ось»
    let r = find(&from_f64(&[1.0, 1e16, 1.0]), &()).unwrap();
    let small = r.as_slice()[0];
    near(small.radius, crate::U * 1e-16, 1e-3);
    assert_eq!(r.count(Side::Left), 2);
}

#[test]
fn m_c_023_inside_the_circle_the_sign_means_nothing() {
    let at = |re| find_side(circle(re, 0.0, 1e-3));
    assert_eq!([at(5e-4), at(1e-3), at(1.1e-3)], [Side::Axis, Side::Axis, Side::Right]);
    assert_eq!([at(-1e-3), at(-1.1e-3)], [Side::Axis, Side::Left]);
}

fn find_side(c: Circle) -> Side {
    let r = Roots::assemble(vec![c], false);
    assert_eq!(r.as_slice()[0].side(), r.groups()[0].side());
    r.groups()[0].side()
}

/// М-C-002: сдвиг и чувствительность по формулам на (p + 1)(p + 2)(p + 4)p с
/// малыми крайними коэффициентами.
#[test]
fn m_c_002_shift_formula() {
    let (lead, tail) = (1e-8, 3e-8);
    let (big_lead, big_tail) = (1e8, 1e9);
    let c = [lead, 1.0, 7.0, 14.0, 8.0, tail];
    let p = with_majorant(&c, &[big_lead, 1.0, 7.0, 14.0, 8.0, big_tail]);
    let r = find(&p, &()).unwrap();
    assert_eq!((r.status(), r.as_slice().len()), (Status::Ready, 4));
    // нулевой корень: порог ε₀M против a = 8
    near(r.as_slice()[0].radius, EPS_ZERO * big_tail / 8.0, 1e-12);
    for (g, slope) in r.groups()[1..].iter().zip([3.0, 2.0, 6.0]) {
        let z = g.center.re.abs();
        // степени n − k − ν₀: у старшего 4, у младшего −1
        let power = z * z * z * z;
        let shift = (lead * power + tail / z) / slope;
        near(g.radius, 2.0 * shift, 1e-7);
        assert_eq!(g.center_error, g.radius);
        let kept = ((z + 7.0) * z + 14.0) * z + 8.0;
        let full = kept + big_lead * power + big_tail / z;
        near(g.sensitivity, crate::U * full / slope, 1e-9);
        assert!(g.doubtful);
    }
    // те же корни с точными нулями по краям: r обычный, s тот же
    let p =
        with_majorant(&[0.0, 1.0, 7.0, 14.0, 8.0, 0.0], &[big_lead, 1.0, 7.0, 14.0, 8.0, big_tail]);
    let exact = find(&p, &()).unwrap();
    for (a, b) in exact.groups()[1..].iter().zip(&r.groups()[1..]) {
        assert!(a.radius < 6.0 * crate::U * a.center.abs());
        near(a.sensitivity, b.sensitivity, 1e-9);
    }
}

/// У группы сдвигается весь круг, а ошибка центра остаётся малой.
#[test]
fn m_c_002_shift_of_a_group() {
    let tail = 1e-20;
    let p = with_majorant(&[1.0, 5.0, 7.0, 3.0, tail], &[1.0, 5.0, 7.0, 3.0, 1.0]);
    let r = find(&p, &()).unwrap();
    let g = r.groups()[1];
    assert_eq!((r.status(), g.multiplicity, g.center.re), (Status::Ready, 2, -1.0));
    // Δ = (10⁻²⁰/2)^½ и свой радиус R₀ + u
    let own = find(&double(), &()).unwrap().groups()[0].radius;
    near(g.radius, own + 2.0 * (tail / 2.0_f64).sqrt(), 1e-2);
    // s — по полной мажоранте: B = 16 + 1, до корня −3 расстояние 2
    near(g.sensitivity, (crate::U * 17.0 / 2.0).sqrt(), 1e-9);
    // общий множитель многочлена ничего не меняет
    let c = [1.0, 5.0, 7.0, 3.0, tail].map(|x| 8.0 * x);
    let scaled = find(&with_majorant(&c, &[8.0, 40.0, 56.0, 24.0, 8.0]), &()).unwrap();
    for (a, b) in scaled.groups().iter().zip(r.groups()) {
        assert_eq!(a.center, b.center);
        near(a.radius, b.radius, 1e-12);
        near(a.sensitivity, b.sensitivity, 1e-12);
    }
    // среднее пары сдвигается только во втором порядке
    assert!(g.center_error >= crate::U && g.center_error < 1e-3 * g.radius, "{g:?}");
}

#[test]
fn m_c_002_zero_circle_grows_and_overlaps() {
    // p² + 2,25p: порог даёт r = 1,5, а снятый корень — −2,25; хватает 2r
    let m = 2.2500001 / EPS_ZERO;
    let r = find(&with_majorant(&[1.0, 2.25, 0.0], &[1.0, m, 0.0]), &()).unwrap();
    assert_eq!((r.status(), r.as_slice().len()), (Status::Ready, 2));
    near(r.groups()[0].radius, 3.0, 1e-6);
    // p² + p + 0,05: в каждом круге ровно свой корень, но 0,92 + 0,1 > 1 —
    // круги пересеклись, корни не разделены
    let near_zero = |m: f64| with_majorant(&[1.0, 1.0, 0.05], &[1.0, 1.0, m / EPS_ZERO]);
    assert_eq!(find(&near_zero(0.92), &()).unwrap().status(), Status::NotConverged);
    assert_eq!(find(&near_zero(0.88), &()).unwrap().status(), Status::Ready);
}

/// Оценка центра — против перебора по мелкой сетке радиусов.
#[test]
fn m_d_009_center_error_scans_both_ways() {
    // p⁴ + p³·1 + p² + 10⁻⁶ у нуля: T = [10⁻⁶; 0; 1; 1; 1]
    let c = [1.0, 1.0, 1.0, 0.0, 1e-6].map(Dd::from);
    let w = Work::new(&c, &c.map(|x| x.hi()), 40.0).unwrap();
    let disk = Disk::new(w.input(), ComplexDd::ZERO, 0.1);
    let bound = |r: f64| {
        let (below, above) = (1e-6 / (r * r), r + r * r);
        let rest = 1.0 - below - above;
        if rest > 0.0 { r * ln(1.0 + below * above / rest) / 2.0 } else { 1.0 }
    };
    let best = (1..60_000).map(|k| bound(f64::from(k) * 1e-5)).fold(1.0, f64::min);
    for start in [1.2e-3, 0.02, 0.55] {
        assert!(disk.holds(2, start), "{start}");
        near(disk.center_error(2, start), best, 0.01);
    }
}

#[test]
fn m_c_004_double_root_center_error() {
    let m = 1e13;
    let r = find(&with_majorant(&[1.0, 2.0, 1.0], &[m; 3]), &()).unwrap();
    let g = r.groups()[0];
    assert_eq!(g.multiplicity, 2);
    // u|x| + γu_d(X₁ + 2|x|X₀)/(2|a₀|), γ = 24
    let loss = 24.0 * U_DD * ((m - 2.0) + 2.0 * (m - 1.0)) / 2.0;
    near(g.center_error, crate::U + loss, 1e-9);
    // тот же корень в масштабе 2: [4; 4; 1], x = −½
    let r = find(&with_majorant(&[4.0, 4.0, 1.0], &[4.0 * m, 2.0 * m, m]), &()).unwrap();
    near(r.groups()[0].center_error, (crate::U + loss) / 2.0, 1e-9);
}

#[test]
fn m_c_018_rejected_members_are_marked() {
    let w = work(&degree48(false), 392.0);
    let nodes = w.solve(Limits::SPEC, &()).unwrap();
    let (c, failed) = circles(&w, &nodes);
    assert!(failed && c.iter().all(|c| c.rejected && c.multiplicity == 1));
}

/// Форма для звёздочки Рауса: ошибка центра вместо радиуса группы.
#[test]
fn m_d_009_axis_groups() {
    let p = once(&power(&plus(RBig::ONE), 25));
    let r = find(&p, &()).unwrap();
    let g = axis_groups(&p, 0, &()).unwrap();
    assert_eq!((g.len(), g[0].multiplicity, g[0].center.re), (1, 25, -1.0));
    assert_eq!((g[0].radius, g[0].noise), (r.groups()[0].center_error, r.groups()[0].sensitivity));
    assert!(g[0].radius + g[0].noise < 1.0 && r.groups()[0].radius > 0.1);
    // точнее обычного счёта ничего нет; неразделённые корни не отдаются
    assert_eq!(axis_groups(&p, 1, &()), None);
    assert_eq!(axis_groups(&degree48(false), 0, &()), None);
}

/// Круг группы не задевает чужой круг, а не только чужой центр.
#[test]
fn m_c_018_strangers_count_with_their_radius() {
    // p²(p − 10); шум только в T₀: R₀ = (3·ε₀/10)^½ = 1,2
    let noise = 1.44 * 10.0 / 3.0;
    let m = [1.0, 10.0, 0.0, noise / (32.0 * U_DD)];
    let run = |stranger: f64| {
        let a = [1.0, -10.0, 0.0, 0.0].map(Dd::from);
        let w = Work::new(&a, &m, 32.0).unwrap();
        let nodes = Nodes {
            z: [(0.0, 1.0), (0.0, -1.0), (10.0, 0.0)]
                .map(|(re, im)| Complex::new(re, im).into())
                .to_vec(),
            r: vec![1.1, 1.1, stranger],
            isolated: false,
            failed: false,
            coincident: false,
            passes: [0; 2],
        };
        let (c, failed) = circles(&w, &nodes);
        assert!(!failed && c[0].multiplicity == 2, "{c:?}");
        c[0].r
    };
    // до чужого круга 9: хватает R₀; до чужого круга 1,1 < R₀: радиус покрытия
    near(run(1.0), 1.2, 1e-9);
    near(run(8.9), 2.1, 1e-12);
}
