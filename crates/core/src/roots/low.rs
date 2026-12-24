//! Степени 1 и 2 по формулам в double-double (М-C-003, М-C-004).
//!
//! К оценкам спецификации добавлена ошибка сборки γ·`u_d`·(M − |a|): без неё
//! круг не покрывал бы корень, если коэффициент получен сокращением больших
//! слагаемых. У многочлена без сокращений добавка равна нулю.

use super::cluster::{Circle, RHO};
use super::eval::{LIMIT, bound, sqrt};
use crate::complex::Complex;
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::math::{exponent, ldexp, ln};
use crate::{U, U_DD};

/// x·2^k; отказ, если число не представимо нормальным f64.
fn unscale(x: f64, k: i32) -> Result<f64> {
    let y = ldexp(x, k);
    if !y.is_finite() {
        Err(Error::RangeHigh)
    } else if x != 0.0 && y.abs() < f64::MIN_POSITIVE {
        Err(Error::RangeLow)
    } else {
        Ok(y)
    }
}

/// Корень a₀p + a₁, a₁ ≠ 0. М-C-003.
pub(super) fn linear(a: [Dd; 2], m: &[f64], gamma: f64) -> Result<Circle> {
    let order = |x: Dd| exponent(x.hi()).unwrap_or(0);
    let (e0, e1) = (order(a[0]), order(a[1]));
    let x = -(a[1].ldexp(-e1) / a[0].ldexp(-e0));
    let x = unscale(x.to_f64(), e1 - e0)?;
    // B_M(x)/|a₀| = |x|·(M₀/|a₀| + M₁/|a₁|)
    let kappa: f64 = a.iter().zip(m).map(|(a, m)| m / a.abs().to_f64()).sum();
    let r = x.abs() * (U + U_DD * (8.0 + gamma * kappa));
    let s = x.abs() * (RHO * kappa);
    Ok(Circle::simple(Complex::new(x, 0.0), r.min(LIMIT), s.min(LIMIT)))
}

/// Корни a₀p² + a₁p + a₂, a₂ ≠ 0. М-C-004.
pub(super) fn quadratic(a: [Dd; 3], m: &[f64], gamma: f64) -> Result<Vec<Circle>> {
    // Замена p = 2^σ·t и нормировка: |a₀| ≈ |a₂|, наибольший модуль ≈ 1
    let binary = |x: Dd| {
        exponent(x.hi())
            .map(|e| f64::from(e) + ln(ldexp(x.hi().abs(), -e)) / core::f64::consts::LN_2)
    };
    let sigma = match (binary(a[0]), binary(a[2])) {
        (Some(x), Some(y)) => ((y - x) / 2.0).round() as i32,
        _ => 0,
    };
    let power = [2 * sigma, sigma, 0];
    let orders = || a.iter().zip(power).filter_map(|(x, k)| exponent(x.hi()).map(|e| e + k));
    let top = orders().max().unwrap_or(0) + 1;
    if orders().any(|e| e - top < -969) {
        return Err(Error::RangeLow);
    }
    let [a0, a1, a2] = [0, 1, 2].map(|k| a[k].ldexp(power[k] - top));
    let m: Vec<f64> =
        m.iter().zip(power).map(|(&x, k)| ldexp(x, k - top).min(ldexp(1.0, 900))).collect();
    let size = [a0, a1, a2].map(|x| x.hi().abs());
    // доля мажоранты сверх |a|: сколько потеряно на сокращениях
    let excess: Vec<f64> = m.iter().zip(size).map(|(m, a)| (m - a).max(0.0)).collect();

    let (square, product) = (a1 * a1, a0 * a2 * 4.0);
    let delta = square - product;
    let noise = 16.0 * U_DD * (square.to_f64() + product.abs().to_f64())
        + 2.0
            * gamma
            * U_DD
            * (size[1] * excess[1] + 2.0 * (size[0] * excess[2] + size[2] * excess[0]));
    // B(z)/(|a₀|·gap) по мажоранте b без переполнения |z|²
    let rate = |b: &[f64], az: f64, gap: f64| {
        let v = bound(b, az);
        if az > 1.0 { v / size[0] * (az / gap) * az } else { v / (size[0] * gap) }
    };
    let circle = |re: Dd, im: Dd, r: f64, s: f64, multiplicity: usize| -> Result<Circle> {
        let z = Complex::new(unscale(re.to_f64(), sigma)?, unscale(im.to_f64(), sigma)?);
        // предел М-C-017: признак неудачи ставит вызывающий
        let limited = |x: f64| ldexp(x, sigma).min(LIMIT);
        Ok(Circle { multiplicity, ..Circle::simple(z, limited(r), limited(s)) })
    };
    if delta.abs().to_f64() <= noise {
        let x = -a1 / (a0 * 2.0);
        let ax = x.hi().abs();
        let r = noise.sqrt() / (2.0 * size[0]) + U * ax;
        let double = circle(x, Dd::ZERO, r, (RHO * rate(&m, ax, 1.0)).sqrt(), 2)?;
        // Центр −a₁/(2a₀) точен до округления и ошибки сборки a₁ и a₀
        let loss = gamma * U_DD * (excess[1] + 2.0 * ax * excess[0]) / (2.0 * size[0]);
        let center_error = ldexp(U * ax + 8.0 * U_DD * ax + loss, sigma).min(double.r);
        return Ok(vec![Circle { center_error, ..double }]);
    }
    let root = sqrt(delta.abs());
    let gap = root.to_f64() / size[0];
    let spread = noise / (2.0 * root.to_f64() * size[0]);
    // округление корня и ошибка сборки коэффициентов
    let own = |az: f64| U * az + gamma * U_DD * rate(&excess, az, gap);
    if delta.hi() > 0.0 {
        let q = -(a1 + if a1.hi() < 0.0 { -root } else { root }) * 0.5;
        // δq = η_Δ/(4√Δ): у меньшего корня a₂/q ошибка относительная и малая
        let small = noise / (4.0 * root.to_f64() * q.hi().abs());
        [(q / a0, spread), (a2 / q, (a2 / q).hi().abs() * small)]
            .map(|(x, from_delta)| {
                let ax = x.hi().abs();
                circle(x, Dd::ZERO, from_delta + own(ax), RHO * rate(&m, ax, gap), 1)
            })
            .into_iter()
            .collect()
    } else {
        let re = -a1 / (a0 * 2.0);
        let im = root / (a0.abs() * 2.0);
        let az = Complex::new(re.to_f64(), im.to_f64()).abs();
        let (r, s) = (spread + own(az), RHO * rate(&m, az, gap));
        [im, -im].map(|im| circle(re, im, r, s, 1)).into_iter().collect()
    }
}
