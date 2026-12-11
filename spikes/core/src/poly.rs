//! Многочлены (М-B-001: индекс 0 — старший коэффициент), свёртка в f64 и в
//! double-double (М-B-002, М-B-040), дробь Паде (М-B-021).

use crate::dd::{DD, RangeError, quick_two_sum, two_prod_scaled};

/// Произведение двух double-double с масштабом TwoProd (М-B-040).
pub fn dd_mul_checked(a: DD, b: DD) -> Result<DD, RangeError> {
    if a.hi == 0.0 || b.hi == 0.0 {
        return Ok(DD::ZERO);
    }
    let (p, e) = two_prod_scaled(a.hi, b.hi)?;
    let e = e + (a.hi * b.lo + a.lo * b.hi);
    let (hi, lo) = quick_two_sum(p, e);
    if !hi.is_finite() {
        return Err(RangeError::Overflow);
    }
    Ok(DD { hi, lo })
}

pub fn mul_f64(a: &[f64], b: &[f64]) -> Vec<f64> {
    let mut r = vec![0.0; a.len() + b.len() - 1];
    for (i, &x) in a.iter().enumerate() {
        for (j, &y) in b.iter().enumerate() {
            r[i + j] += x * y;
        }
    }
    r
}

pub fn mul_dd(a: &[DD], b: &[DD]) -> Result<Vec<DD>, RangeError> {
    let mut r = vec![DD::ZERO; a.len() + b.len() - 1];
    for (i, &x) in a.iter().enumerate() {
        for (j, &y) in b.iter().enumerate() {
            r[i + j] = r[i + j].add(dd_mul_checked(x, y)?);
        }
    }
    Ok(r)
}

/// Сумма с выравниванием по младшим степеням.
pub fn add_dd(a: &[DD], b: &[DD]) -> Vec<DD> {
    let n = a.len().max(b.len());
    let mut r = vec![DD::ZERO; n];
    for (i, &x) in a.iter().enumerate() {
        r[n - a.len() + i] = r[n - a.len() + i].add(x);
    }
    for (i, &x) in b.iter().enumerate() {
        r[n - b.len() + i] = r[n - b.len() + i].add(x);
    }
    r
}

pub fn to_dd(a: &[f64]) -> Vec<DD> {
    a.iter().map(|&x| DD::new(x)).collect()
}

pub fn to_f64(a: &[DD]) -> Vec<f64> {
    a.iter().map(|x| x.to_f64()).collect()
}

/// Множитель (T p + 1) в double-double.
pub fn lag(t: f64) -> Vec<DD> {
    vec![DD::new(t), DD::ONE]
}

/// Произведение множителей.
pub fn product(factors: &[Vec<DD>]) -> Result<Vec<DD>, RangeError> {
    let mut r = vec![DD::ONE];
    for f in factors {
        r = mul_dd(&r, f)?;
    }
    Ok(r)
}

/// Таблица Паде М-B-021: a_0 … a_ν (a_0 — свободный член Q_ν(x)).
pub fn pade_table(nu: usize) -> &'static [f64] {
    match nu {
        2 => &[12.0, 6.0, 1.0],
        4 => &[1680.0, 840.0, 180.0, 20.0, 1.0],
        6 => &[665280.0, 332640.0, 75600.0, 10080.0, 840.0, 42.0, 1.0],
        8 => &[518918400.0, 259459200.0, 60540480.0, 8648640.0, 831600.0, 55440.0, 2520.0, 72.0, 1.0],
        10 => &[
            670442572800.0,
            335221286400.0,
            79394515200.0,
            11762150400.0,
            1210809600.0,
            90810720.0,
            5045040.0,
            205920.0,
            5940.0,
            110.0,
            1.0,
        ],
        _ => panic!("порядок Паде {nu} не поддерживается (только чётные 2…10)"),
    }
}

/// Q_ν(s·τ·p) по убыванию степеней p, s = ±1 (М-B-022).
pub fn pade_poly(nu: usize, tau: f64, sign: f64) -> Result<Vec<DD>, RangeError> {
    let a = pade_table(nu);
    // коэффициент при p^k: a_k (s τ)^k
    let mut pw = DD::ONE;
    let mut asc = Vec::with_capacity(nu + 1);
    let st = sign * tau;
    for (k, &ak) in a.iter().enumerate() {
        if k > 0 {
            pw = dd_mul_checked(pw, DD::new(st))?;
        }
        asc.push(dd_mul_checked(pw, DD::new(ak))?);
    }
    asc.reverse();
    Ok(asc)
}

/// Значение вещественного многочлена в f64 (Горнер).
pub fn eval_real(a: &[f64], x: f64) -> f64 {
    let mut s = 0.0;
    for &c in a {
        s = s * x + c;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conv() {
        assert_eq!(mul_f64(&[1.0, 1.0], &[2.0, 1.0]), vec![2.0, 3.0, 1.0]);
    }
    #[test]
    fn pade_value() {
        // Q4(-1)/Q4(1) = 1001/2721
        let n = to_f64(&pade_poly(4, 1.0, -1.0).unwrap());
        let d = to_f64(&pade_poly(4, 1.0, 1.0).unwrap());
        assert_eq!(eval_real(&n, 1.0), 1001.0);
        assert_eq!(eval_real(&d, 1.0), 2721.0);
    }
}
