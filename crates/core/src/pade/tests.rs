use super::*;
use crate::poly::{JwPoly, RBig};

/// Градусов в радиане.
const DEGREES: f64 = 180.0 / core::f64::consts::PI;

fn near(a: f64, b: f64, rel: f64) {
    assert!((a / b - 1.0).abs() < rel, "{a:e} против {b:e}");
}

#[test]
fn m_b_020_delay_classes() {
    use Delay::{Negative, None, Present};
    let cases = [
        (0.0, None),
        (5e-11, None),
        (-5e-11, None),
        (1e-10, Present(1e-10)),
        (1e-10_f64.next_down(), None),
        (-1e-10, Negative),
        ((-1e-10_f64).next_up(), None),
        (0.5, Present(0.5)),
        (-0.5, Negative),
    ];
    for (tau, class) in cases {
        assert_eq!(classify_delay(tau), Ok(class), "{tau:e}");
    }
    assert_eq!(classify_delay(f64::NAN), Err(Error::NotFinite));
    assert_eq!(classify_delay(f64::INFINITY), Err(Error::NotFinite));
}

#[test]
fn m_b_021_table_from_factorials() {
    let fact = |n: u32| (1..=u128::from(n)).product::<u128>();
    for o in PadeOrder::ALL {
        let nu = o.order();
        let formula: Vec<f64> =
            (0..=nu).map(|k| (fact(2 * nu - k) / (fact(k) * fact(nu - k))) as f64).collect();
        assert_eq!(o.coeffs(), formula, "ν = {nu}");
        assert_eq!(PadeOrder::try_from(nu), Ok(o));
    }
    for nu in [0, 1, 3, 5, 7, 9, 11, 12] {
        assert_eq!(PadeOrder::try_from(nu), Err(Error::PadeOrder));
    }
}

#[test]
fn m_b_021_values_at_one() {
    let at_one = |o| {
        let f = pade_fraction(o, 1.0).unwrap();
        (f.num.eval(&Dd::ONE).unwrap().to_f64(), f.den.eval(&Dd::ONE).unwrap().to_f64())
    };
    assert_eq!(at_one(PadeOrder::P2), (7.0, 19.0));
    assert_eq!(at_one(PadeOrder::P4), (1001.0, 2721.0));
    near(1001.0 / 2721.0, 0.367_879_46, 1e-7);
    // Порядок 10 воспроизводит e⁻¹ до последнего бита f64.
    let (n, d) = at_one(PadeOrder::P10);
    assert!((n / d - 0.367_879_441_171_442_33).abs() < 1e-16);
}

#[test]
fn m_b_022_substitution() {
    // Тип 20: K = 3, τ = 0,5, ν = 2 → [0,75; −9; 36] / [0,25; 3; 12]
    let f = pade_fraction(PadeOrder::P2, 0.5).unwrap();
    let three = Poly::new(vec![Dd::from(3.0)]).unwrap();
    assert_eq!(f.num.mul(&three).unwrap().to_f64().coeffs(), [0.75, -9.0, 36.0]);
    assert_eq!(f.den.to_f64().coeffs(), [0.25, 3.0, 12.0]);
}

#[test]
fn fraction_refuses_bad_delay() {
    let f = |tau| pade_fraction(PadeOrder::P10, tau);
    assert_eq!(f(0.0), Err(Error::Delay));
    assert_eq!(f(-1.0), Err(Error::Delay));
    assert_eq!(f(f64::NAN), Err(Error::NotFinite));
    assert_eq!(f(f64::NEG_INFINITY), Err(Error::NotFinite));
    assert_eq!(f(1e-30), Err(Error::RangeLow));
    assert_eq!(f(1e31), Err(Error::RangeHigh));
    // Порог η ещё в диапазоне: старший коэффициент 10⁻¹⁰⁰.
    near(f(1e-10).unwrap().den.coeffs()[0].to_f64(), 1e-100, 1e-15);
}

/// Q(z)Q(−z) − Q′(−z)Q(z) − Q′(z)Q(−z) = z^(2ν): производная ln(e^z·Q(−z)/Q(z)).
#[test]
fn m_b_023_derivative_identity() {
    for o in PadeOrder::ALL {
        let nu = o.order() as usize;
        let q: Vec<RBig> = o.coeffs().iter().rev().map(|&a| RBig::try_from(a).unwrap()).collect();
        // коэффициент при z^(ν−i) стоит под индексом i
        let derivative: Vec<RBig> =
            q[..nu].iter().enumerate().map(|(i, a)| a * RBig::from(nu - i)).collect();
        let mirror = |p: &[RBig]| {
            let n = p.len() - 1;
            let flip = |(i, a): (usize, &RBig)| {
                if (n - i).is_multiple_of(2) { a.clone() } else { -a.clone() }
            };
            Poly::new(p.iter().enumerate().map(flip).collect()).unwrap()
        };
        let plain = |p: &[RBig]| Poly::new(p.to_vec()).unwrap();
        let sum = plain(&q)
            .mul(&mirror(&q))
            .and_then(|p| p.add(&mirror(&derivative).mul(&plain(&q))?.neg()))
            .and_then(|p| p.add(&plain(&derivative).mul(&mirror(&q))?.neg()))
            .unwrap();
        let mut monomial = vec![RBig::ZERO; 2 * nu + 1];
        monomial[0] = RBig::ONE;
        assert_eq!(sum.coeffs(), monomial, "ν = {nu}");
    }
}

#[test]
fn m_b_023_unit_modulus_on_the_axis() {
    for o in PadeOrder::ALL {
        let f = pade_fraction(o, 0.7).unwrap();
        for w in [0.0, 0.3, 1.0, 7.0, 1e3] {
            let (n, d) = (JwPoly::from(&f.num).at(w).unwrap(), JwPoly::from(&f.den).at(w).unwrap());
            // Q(−jx) сопряжено Q(jx): модули равны до бита
            assert_eq!(n.mantissa().conj(), d.mantissa());
            assert_eq!(n.exponent(), d.exponent());
        }
    }
}

#[test]
fn m_b_023_phase_error() {
    near(phase_error(PadeOrder::P2, 1.0).unwrap(), 1.306_56e-3, 5e-6);
    near(phase_error_leading(PadeOrder::P2, 1.0), 1.388_89e-3, 5e-6);
    near(phase_error(PadeOrder::P4, 1.0).unwrap(), 3.8231e-8, 2e-5);
    near(phase_error_leading(PadeOrder::P4, 1.0), 3.936_76e-8, 2e-6);
    // UC-04, градусы: τ, δφ при ν = 2 и ν = 4
    let w = 1.671_394_817_01;
    let rows = [
        (0.1755, 0.000_171_926, 3.6172e-11),
        (0.351, 0.005_416_72, 1.8381e-8),
        (0.5265, 0.040_062_3, 6.9777e-7),
        (0.702, 0.162_567, 9.1301e-6),
    ];
    for (tau, d2, d4) in rows {
        near(phase_error(PadeOrder::P2, w * tau).unwrap() * DEGREES, d2, 2e-5);
        near(phase_error(PadeOrder::P4, w * tau).unwrap() * DEGREES, d4, 2e-5);
    }
    for o in PadeOrder::ALL {
        assert_eq!(phase_error(o, 0.0), Ok(0.0));
        // При малых x — главный член.
        near(phase_error(o, 1e-3).unwrap(), phase_error_leading(o, 1e-3), 1e-6);
    }
}

#[test]
fn m_b_023_phase_limits() {
    // x, при котором |δφ| = 10⁻³ рад и 1°
    let table = [
        (PadeOrder::P2, 0.947, 1.72),
        (PadeOrder::P4, 3.19, 4.56),
        (PadeOrder::P6, 5.96, 7.74),
        (PadeOrder::P8, 8.98, 11.09),
        (PadeOrder::P10, 12.17, 14.55),
    ];
    for (o, milli, degree) in table {
        for (x, half, limit) in [
            (milli, if o == PadeOrder::P2 { 5e-4 } else { 5e-3 }, 1e-3),
            (degree, 5e-3, 1.0 / DEGREES),
        ] {
            assert!(phase_error(o, x - half).unwrap() < limit, "{o:?} {x}");
            assert!(phase_error(o, x + half).unwrap() > limit, "{o:?} {x}");
        }
    }
}

#[test]
fn m_b_023_phase_against_direct_formula() {
    // δφ = x − 2·arg Q(jx), развёртка по монотонности. При x ≥ 1 разность ещё
    // не теряет цифр у ν = 2.
    let direct = |x: f64| x - 2.0 * crate::math::atan2(6.0 * x, 12.0 - x * x);
    for x in [1.0, 2.0, 5.0, 20.0, 63.5, 64.0, 65.0, 200.0, 1e4] {
        near(phase_error(PadeOrder::P2, x).unwrap(), direct(x), 1e-12);
    }
    // При больших x фаза дроби стремится к −νπ.
    for o in PadeOrder::ALL {
        let x = 1e9;
        let limit = x - f64::from(o.order()) * core::f64::consts::PI;
        assert!((phase_error(o, x).unwrap() - limit).abs() < 1e-6);
    }
    assert!(phase_error(PadeOrder::P10, 1e300).unwrap() > 0.99e300);
    assert_eq!(phase_error(PadeOrder::P2, -1.0), Err(Error::OutOfDomain));
    assert_eq!(phase_error(PadeOrder::P2, f64::NAN), Err(Error::NotFinite));
}
