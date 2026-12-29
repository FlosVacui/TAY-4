//! М-C-050…052: совместимость 1.1.

use super::super::compat::{Bairstow, find};
use super::*;

fn raw(p: &Bounded, original: bool) -> Bairstow {
    let mut b = Bairstow::new(p.poly().coeffs());
    b.original = original;
    b.run(&()).unwrap();
    b
}

fn sorted(p: &Bounded, original: bool) -> Vec<Complex> {
    let mut z: Vec<Complex> = raw(p, original).z.iter().map(|z| z.to_f64()).collect();
    z.sort_by(|a, b| b.re.total_cmp(&a.re).then(b.im.total_cmp(&a.im)));
    z
}

#[track_caller]
fn matches(z: &[Complex], want: &[(f64, f64)], tol: f64) {
    assert_eq!(z.len(), want.len());
    for (z, &(re, im)) in z.iter().zip(want) {
        near_z(*z, re, im, tol);
    }
}

#[test]
fn m_c_051_false_factor() {
    // левый столбец — прототип 1.1, правый — ТАУ-4
    type Values = &'static [(f64, f64)];
    const H: f64 = 0.866025;
    let cases: [(&[f64], Values, Values); 5] = [
        (
            &[1.0, 1.0, 0.0, 1.0],
            &[(0.5, H), (0.5, -H), (-2.0, 0.0)],
            &[(0.232785616, 0.792551993), (0.232785616, -0.792551993), (-1.465571232, 0.0)],
        ),
        (
            &[1.0, 0.0, 0.0, -1.0],
            &[(1.0, 0.0), (0.0, 0.0), (-1.0, 0.0)],
            &[(1.0, 0.0), (-0.5, H), (-0.5, -H)],
        ),
        (
            &[1.0, 0.0, 1.0, 1.0],
            &[(0.5, H), (0.5, -H), (-0.5, 0.0)],
            &[(0.341163902, 1.161541400), (0.341163902, -1.161541400), (-0.682327804, 0.0)],
        ),
        (
            &[0.5, 1.0, 0.0, 4.0],
            &[(1.0, 1.732051), (1.0, -1.732051), (-4.0, 0.0)],
            &[(0.465571232, 1.585103985), (0.465571232, -1.585103985), (-2.931142464, 0.0)],
        ),
        (
            &[0.5, 1.0, 0.0, 3.9],
            &[(0.458404339, 1.569720030), (0.458404339, -1.569720030), (-2.916808679, 0.0)],
            &[(0.458404339, 1.569720030), (0.458404339, -1.569720030), (-2.916808679, 0.0)],
        ),
    ];
    for (a, old, new) in cases {
        let p = from_f64(a);
        matches(&sorted(&p, true), old, 1e-6);
        matches(&sorted(&p, false), new, 1e-6);
        let r = find(&p, &()).unwrap();
        assert_eq!((r.status(), marks(&r)), (Status::Ready, 0), "{a:?}");
        assert_eq!(r.as_slice().len(), 3);
    }
}

/// Вход, на котором метод застревает.
pub(super) const STALLED: [f64; 10] = [
    8.22752278660603e62,
    1.1591269220898192e-69,
    -5.605193857299268e-45,
    -1.8446744073709552e19,
    2.6502705971675765e72,
    -5.666839779443574e22,
    -3.190147189883798e37,
    0.0,
    1.2554203470773362e58,
    2.4758800785707605e27,
];

/// Метод не сходится или числа выходят за диапазон: порог падает до 10⁰,
/// принимается текущий множитель (М-C-051, п. 4, 5).
#[test]
fn m_c_051_guards() {
    // 3 множителя по 26 серий из 100 итераций
    let b = raw(&from_f64(&STALLED), false);
    assert_eq!((b.iterations, b.failed, b.z.len()), (7802, true, 9));
    let cases: [&[f64]; 5] = [
        &STALLED,
        &[1e150, -1e290, 1e5, 1e250],
        &[1e-140, 1e150, 1e-140, 1e140, 1.0],
        &[1.0, 1e160, -1e10, 1e160, 3.0, -1e170],
        &[1e100, 1e-80, 1e200, 1e-50, 1e90],
    ];
    for a in cases {
        let p = from_f64(a);
        let b = raw(&p, false);
        assert_eq!(b.z.len(), a.len() - 1, "{a:?}");
        assert!(b.z.iter().all(|z| z.is_finite()));
        let r = find(&p, &()).unwrap();
        assert_eq!(r.as_slice().len(), a.len() - 1);
        // молчаливой ошибки нет: либо признак неудачи, либо верные круги
        let exact = super::super::find(&p, &()).unwrap();
        for x in exact.as_slice() {
            let inside = r.as_slice().iter().any(|y| (x.z - y.z).abs() <= x.radius + y.radius);
            assert!(inside || r.status() == Status::NotConverged, "{a:?}: {x:?}");
        }
    }
}

#[test]
fn m_c_052_estimates() {
    let r = find(&uc03(1.0), &()).unwrap();
    near_z(r.as_slice()[0].z, -0.790803986262, 1.125285124111, 1e-11);
    assert_eq!(marks(&r), 0);
    let r = find(&wilkinson(5, -1), &()).unwrap();
    assert_eq!(marks(&r), 0);
    for (r, want) in r.as_slice().iter().zip([5.0, 4.0, 3.0, 2.0, 1.0]) {
        near_z(r.z, want, 0.0, 1e-10);
        assert!((r.z.re - want).abs() <= r.radius, "{r:?}");
    }
    // кратные корни: значения метода, метки по кругам
    let r = find(&once(&power(&plus(RBig::ONE), 4)), &()).unwrap();
    assert_eq!((marks(&r), sizes(&r)), (4, vec![1; 4]));
    let err = r.as_slice().iter().map(|r| (r.z + Complex::ONE).abs()).fold(0.0, f64::max);
    near(err, 1e-3, 0.5);
    let r = find(&once(&power(&ints(&[1, 1, 1]), 3)), &()).unwrap();
    assert_eq!(marks(&r), 6);
    let f = [dec(1, 30), dec(2, 30), dec(1, 0), dec(1, -30)].map(plus);
    assert_eq!(marks(&find(&once(&Poly::product(&f).unwrap()), &()).unwrap()), 4);
}

#[test]
fn m_c_052_wilkinson_20() {
    for sign in [1, -1] {
        let p = wilkinson(20, sign);
        let r = find(&p, &()).unwrap();
        assert_eq!((r.status(), r.as_slice().len(), marks(&r)), (Status::NotConverged, 20, 20));
        assert!(r.as_slice().iter().all(|r| r.z.is_finite() && r.radius.is_finite()));
    }
    // три совпавших приближения с модулем 17,081693 за 132 итерации
    let b = raw(&wilkinson(20, -1), false);
    let same = |z: &ComplexDd| b.z.iter().filter(|w| *w == z).count();
    let triple = b.z.iter().find(|z| same(z) == 3);
    assert_eq!(b.iterations, 132);
    near(triple.unwrap().abs(), 17.081693, 1e-6);
}

#[test]
fn m_c_052_structural_zeros() {
    let r = find(&once(&ints(&[1, 1, 0, 0, 0])), &()).unwrap();
    assert_eq!((r.status(), marks(&r), sizes(&r)), (Status::Ready, 0, vec![3, 3, 3, 1]));
    assert!(r.as_slice()[..3].iter().all(|r| r.radius == 0.0 && r.sensitivity == 0.0));
    assert_eq!(r.as_slice()[3].z.re, -1.0);
}

/// Две группы записей, разные в double-double и равные после округления до f64:
/// корней столько же, сколько записей.
#[test]
fn m_c_052_groups_equal_after_rounding() {
    let w = work(&once(&power(&plus(RBig::ONE), 4)), 40.0);
    let near = ComplexDd::new(Dd::from_sum(-1.0, 1e-25), Dd::ZERO);
    let one = ComplexDd::new(Dd::from(-1.0), Dd::ZERO);
    let (circles, failed) = super::super::compat::grouped(&w, &[one, near, one, near]);
    assert!(failed);
    let r = Roots::assemble(circles, failed);
    assert_eq!((r.as_slice().len(), r.groups().len()), (4, 2));
}

/// RV-5.4-2, R-5.4-11: отдельный круг компоненты бывает пуст, и сторона оси по
/// нему ложна.
#[test]
fn m_c_052_circle_covers_its_component() {
    // (p² + p/128 + 1/256² + (13/8)²)³(p + 5/2)(p + 11/4)(p + 4): коэффициенты
    // точны, все корни слева. Два круга Бэрстоу стояли справа.
    let part = |n: i64, d: i64| RBig::from(n) / RBig::from(d);
    let (e, w) = (part(1, 256), part(13, 8));
    let pair = Poly::new(vec![RBig::ONE, part(1, 128), &e * &e + &w * &w]).unwrap();
    let real = [part(5, 2), part(11, 4), part(4, 1)].map(plus);
    let p = Poly::product(&[power(&pair, 3), Poly::product(&real).unwrap()]).unwrap();
    assert_eq!(p.to_dd().unwrap().to_exact(), p);
    let p = once(&p);
    let r = find(&p, &()).unwrap();
    assert_eq!((r.status(), r.as_slice().len(), r.count(Side::Right)), (Status::Ready, 9, 0));
    // значения метода прежние: они правее оси и с меткой
    let far = r.as_slice()[0];
    assert!(far.z.re > 0.1 && far.doubtful && far.side() == Side::Axis, "{far:?}");
    assert_eq!(r.groups()[0].center_error, far.radius);
    // круг каждой записи компоненты накрывает все её корни
    let truth =
        [(-1.0 / 256.0, 1.625), (-1.0 / 256.0, -1.625), (-2.5, 0.0), (-2.75, 0.0), (-4.0, 0.0)];
    let inside = |x: &Root| {
        truth.iter().filter(|z| (x.z - Complex::new(z.0, z.1)).abs() <= x.radius).count()
    };
    assert!(r.as_slice().iter().all(|x| inside(x) >= 1));
    assert!(inside(&far) >= 2, "{far:?}");
    // раздельные круги не меняются
    let r = find(&wilkinson(5, -1), &()).unwrap();
    assert!(r.as_slice().iter().all(|x| x.radius < 1e-9));
}
