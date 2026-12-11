//! Частотная точка W(jω) = N/D: уровень (М-E-004), U, V и развёрнутая
//! фаза по корням (М-E-005).

use crate::cplx::C;
use crate::dd::{DD, ldexp};
use crate::horner::{PreparedPoly, horner_jw_dd, horner_jw_f64};
use crate::roots;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FreqPoint {
    pub l_db: f64,
    pub phase_deg: f64,
    pub u: f64,
    pub v: f64,
}

/// Подготовленная дробь: мантиссы коэффициентов, корни, опора фазы.
pub struct Rational {
    n: PreparedPoly,
    d: PreparedPoly,
    n_f64: Vec<f64>,
    d_f64: Vec<f64>,
    zeros: Vec<C>,
    poles: Vec<C>,
    phase0: f64,
}

fn low_order(a: &[DD]) -> (usize, f64) {
    // число нулевых младших коэффициентов и первый ненулевой
    let mut q = 0;
    for x in a.iter().rev() {
        if x.hi != 0.0 {
            return (q, x.to_f64());
        }
        q += 1;
    }
    (q, 0.0)
}

impl Rational {
    pub fn new(num: &[DD], den: &[DD]) -> Rational {
        let rn = roots::roots(num, roots::gamma_assembly(num.len() - 1));
        let rd = roots::roots(den, roots::gamma_assembly(den.len() - 1));
        let nonzero = |v: &Vec<C>| v.iter().copied().filter(|z| !(z.re == 0.0 && z.im == 0.0)).collect();
        let (qn, cn) = low_order(num);
        let (qd, cd) = low_order(den);
        let q = qn as f64 - qd as f64;
        let c = cn / cd;
        let pi = core::f64::consts::PI;
        let mut ph = if c < 0.0 { pi } else { 0.0 } + q * pi / 2.0;
        while ph >= pi {
            ph -= 2.0 * pi;
        }
        while ph < -pi {
            ph += 2.0 * pi;
        }
        Rational {
            n: PreparedPoly::new(num),
            d: PreparedPoly::new(den),
            n_f64: num.iter().map(|x| x.to_f64()).collect(),
            d_f64: den.iter().map(|x| x.to_f64()).collect(),
            zeros: nonzero(&rn.z),
            poles: nonzero(&rd.z),
            phase0: ph,
        }
    }

    /// Развёрнутая фаза в радианах (М-E-005; корней на оси нет).
    pub fn phase(&self, w: f64) -> f64 {
        let inc = |r: &C| -> f64 {
            let (a, b) = (r.re, r.im);
            libm::atan2(-a * w, a * a + b * (b - w))
        };
        let mut s = self.phase0;
        for z in &self.zeros {
            s += inc(z);
        }
        for p in &self.poles {
            s -= inc(p);
        }
        s
    }

    /// Точка в double-double (основной путь).
    pub fn point(&self, w: f64) -> FreqPoint {
        let zn = horner_jw_dd(&self.n, w);
        let zd = horner_jw_dd(&self.d, w);
        let l_db = 20.0 * (zn.lg_abs() - zd.lg_abs());
        let (m, e) = zn.div(&zd);
        let (re, im) = m.to_c64();
        FreqPoint {
            l_db,
            phase_deg: self.phase(w) * (180.0 / core::f64::consts::PI),
            u: ldexp(re, e),
            v: ldexp(im, e),
        }
    }

    /// Та же точка с Горнером в f64 (для сравнения f64 / double-double).
    pub fn point_f64(&self, w: f64) -> FreqPoint {
        let (nr, ni, ne) = horner_jw_f64(&self.n_f64, w);
        let (dr, di, de) = horner_jw_f64(&self.d_f64, w);
        let n = C::new(nr, ni);
        let d = C::new(dr, di);
        let lg = |z: C, e: i32| libm::log10(z.abs()) + (e as f64) * core::f64::consts::LOG10_2;
        let q = n.div(d);
        FreqPoint {
            l_db: 20.0 * (lg(n, ne) - lg(d, de)),
            phase_deg: self.phase(w) * (180.0 / core::f64::consts::PI),
            u: ldexp(q.re, ne - de),
            v: ldexp(q.im, ne - de),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_control_numbers() {
        // М-E-005: (1+p)/(p−1) при ω = 2: −53,1301023542°
        let r = Rational::new(&[DD::ONE, DD::ONE], &[DD::ONE, DD::new(-1.0)]);
        let p = r.point(2.0).phase_deg;
        assert!((p + 53.1301023542).abs() < 1e-9, "{p}");
        // (1+p)^-3 при ω = √3 даёт −180°, но кратный корень здесь не
        // группируется (М-C-018 в наброске нет); берём 1/((p+1)(p+2)(p+3))
        // при ω = 1: −(45° + atan 0,5 + atan 1/3) = −90°
        let d = crate::poly::product(&[vec![DD::ONE, DD::ONE], vec![DD::ONE, DD::new(2.0)], vec![DD::ONE, DD::new(3.0)]]).unwrap();
        let r = Rational::new(&[DD::ONE], &d);
        let p = r.point(1.0).phase_deg;
        assert!((p + 90.0).abs() < 1e-12, "{p}");
    }

    #[test]
    fn level_control_number() {
        // М-E-004: 2/(1+p) при ω = 1: L = 3,01029995664 дБ; ω = 2: (0,4; −0,8)
        let r = Rational::new(&[DD::new(2.0)], &[DD::ONE, DD::ONE]);
        assert!((r.point(1.0).l_db - 3.01029995664).abs() < 1e-10);
        let p = r.point(2.0);
        assert!((p.u - 0.4).abs() < 1e-16 && (p.v + 0.8).abs() < 1e-16);
    }
}
