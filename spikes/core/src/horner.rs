//! М-B-006, М-E-002: значение многочлена в jω схемой Горнера с отдельным
//! двоичным порядком. Две версии: double-double (основная) и f64 (для
//! сравнения в п. 6).

use crate::dd::{CDD, DD, ilogb, ldexp};

/// Мантисса и порядок: x = m·2^e, |m| ∈ [1/2; 1).
fn split_exp(x: DD) -> Option<(DD, i32)> {
    let k = ilogb(x.hi)? + 1;
    let s = ldexp(1.0, -k);
    if s != 0.0 && s.is_finite() {
        Some((x.mul_pow2(s), k))
    } else {
        Some((DD { hi: ldexp(x.hi, -k), lo: ldexp(x.lo, -k) }, k))
    }
}

#[inline]
fn scale_dd(x: DD, k: i32) -> DD {
    DD { hi: ldexp(x.hi, k), lo: ldexp(x.lo, k) }
}

/// Значение (re + j·im)·2^e.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaledC {
    pub m: CDD,
    pub e: i32,
    pub zero: bool,
}

impl ScaledC {
    fn normalize(&mut self) {
        let mx = self.m.re.hi.abs().max(self.m.im.hi.abs());
        if mx == 0.0 {
            self.zero = true;
            self.e = 0;
            self.m = CDD::ZERO;
            return;
        }
        let k = ilogb(mx).unwrap() + 1;
        if k != 0 {
            self.m.re = scale_dd(self.m.re, -k);
            self.m.im = scale_dd(self.m.im, -k);
            self.e += k;
        }
    }

    /// lg|z| в f64.
    pub fn lg_abs(&self) -> f64 {
        if self.zero {
            return f64::NEG_INFINITY;
        }
        let a = libm::hypot(self.m.re.to_f64(), self.m.im.to_f64());
        libm::log10(a) + (self.e as f64) * core::f64::consts::LOG10_2
    }

    /// Частное self/other: мантисса (double-double) и порядок.
    pub fn div(&self, other: &ScaledC) -> (CDD, i32) {
        (self.m.div(other.m), self.e - other.e)
    }
}

/// Подготовленный многочлен: мантиссы и порядки коэффициентов.
pub struct PreparedPoly {
    pub coef: Vec<Option<(DD, i32)>>,
}

impl PreparedPoly {
    pub fn new(a: &[DD]) -> Self {
        PreparedPoly { coef: a.iter().map(|&x| split_exp(x)).collect() }
    }
}

/// Горнер в jω в double-double с масштабом (М-B-006).
pub fn horner_jw_dd(p: &PreparedPoly, omega: f64) -> ScaledC {
    let (wm, we) = split_exp(DD::new(omega)).map(|(m, e)| (m.hi, e)).unwrap_or((0.0, 0));
    let mut z = ScaledC { m: CDD::ZERO, e: 0, zero: true };
    for (k, c) in p.coef.iter().enumerate() {
        if k > 0 && !z.zero {
            // z ← jω·z
            if wm == 0.0 {
                z.zero = true;
                z.m = CDD::ZERO;
                z.e = 0;
            } else {
                let re = z.m.im.mul_f64(-wm);
                let im = z.m.re.mul_f64(wm);
                z.m = CDD { re, im };
                z.e += we;
                z.normalize();
            }
        }
        if let Some((m, e)) = *c {
            if z.zero {
                z = ScaledC { m: CDD { re: m, im: DD::ZERO }, e, zero: false };
            } else {
                let d = z.e - e;
                if d >= 0 {
                    if d < 1100 {
                        z.m.re = z.m.re.add(scale_dd(m, -d));
                    }
                } else if -d < 1100 {
                    z.m.re = scale_dd(z.m.re, d).add(m);
                    z.m.im = scale_dd(z.m.im, d);
                    z.e = e;
                } else {
                    z.m = CDD { re: m, im: DD::ZERO };
                    z.e = e;
                }
            }
            z.normalize();
        }
    }
    z
}

/// То же в f64: мантиссы f64, тот же порядок (для сравнения f64 / dd).
pub fn horner_jw_f64(a: &[f64], omega: f64) -> (f64, f64, i32) {
    let sp = |x: f64| -> Option<(f64, i32)> {
        let k = ilogb(x)? + 1;
        Some((ldexp(x, -k), k))
    };
    let (wm, we) = sp(omega).unwrap_or((0.0, 0));
    let (mut re, mut im, mut e, mut zero) = (0.0f64, 0.0f64, 0i32, true);
    let norm = |re: &mut f64, im: &mut f64, e: &mut i32, zero: &mut bool| {
        let mx = re.abs().max(im.abs());
        if mx == 0.0 {
            *zero = true;
            *e = 0;
            return;
        }
        let k = ilogb(mx).unwrap() + 1;
        *re = ldexp(*re, -k);
        *im = ldexp(*im, -k);
        *e += k;
    };
    for (k, &c) in a.iter().enumerate() {
        if k > 0 && !zero {
            let (r2, i2) = (-im * wm, re * wm);
            re = r2;
            im = i2;
            e += we;
            norm(&mut re, &mut im, &mut e, &mut zero);
        }
        if let Some((m, ce)) = sp(c) {
            if zero {
                re = m;
                im = 0.0;
                e = ce;
                zero = false;
            } else {
                let d = e - ce;
                if d >= 0 {
                    if d < 1100 {
                        re += ldexp(m, -d);
                    }
                } else if -d < 1100 {
                    re = ldexp(re, d) + m;
                    im = ldexp(im, d);
                    e = ce;
                } else {
                    re = m;
                    im = 0.0;
                    e = ce;
                }
            }
            norm(&mut re, &mut im, &mut e, &mut zero);
        }
    }
    if zero { (0.0, 0.0, 0) } else { (re, im, e) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::poly;

    fn binom60() -> Vec<DD> {
        let f: Vec<Vec<DD>> = (0..60).map(|_| vec![DD::ONE, DD::ONE]).collect();
        poly::product(&f).unwrap()
    }

    #[test]
    fn p_plus_1_pow60() {
        // М-B-006: lg|(1+jω)^60| при ω = 1, 3, 1e6
        let p = PreparedPoly::new(&binom60());
        let v = horner_jw_dd(&p, 1.0).lg_abs();
        assert!((v - 9.03089986991944).abs() < 1e-13, "{v}");
        let v = horner_jw_dd(&p, 3.0).lg_abs();
        assert!((v - 30.0).abs() < 1e-13, "{v}");
        let v = horner_jw_dd(&p, 1e6).lg_abs();
        assert!((v - 360.000000000013).abs() < 1e-11, "{v}");
    }

    #[test]
    fn simple_point() {
        // 2/(j+3) = 0,6 − 0,2j
        let n = PreparedPoly::new(&[DD::new(2.0)]);
        let d = PreparedPoly::new(&[DD::ONE, DD::new(3.0)]);
        let (m, e) = horner_jw_dd(&n, 1.0).div(&horner_jw_dd(&d, 1.0));
        let (re, im) = m.to_c64();
        let (re, im) = (ldexp(re, e), ldexp(im, e));
        assert!((re - 0.6).abs() < 1e-16 && (im + 0.2).abs() < 1e-16);
    }
}
