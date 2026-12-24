//! Начало движения: ряд по t для всей суммы вычетов (М-K-082).
//!
//! N/D = Σ μ_j/p^(j+1) при |p| больше всех полюсов, поэтому сумма вычетов
//! N/D·e^(pt) — это Σ μ_j·t^j/j!. При малых t составляющие по корням почти
//! уничтожаются (h ~ t^k), а ряд точен относительно самого значения.

use crate::U_DD;
use crate::dd::Dd;
use crate::math::{exp, exponent, ldexp, ln};
use crate::poly::Bounded;

/// Членов ряда.
const TERMS: usize = 32;

/// Коэффициенты в замене p = 2^sigma·x.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Start {
    terms: Vec<(Dd, f64)>,
    sigma: i32,
    /// |μ_j| ≤ top·4^(j+1) (граница на |x| = 4).
    top: f64,
}

impl Start {
    /// `None` — коэффициенты вне f64.
    pub(super) fn new(num: &Bounded, den: &Bounded) -> Option<Self> {
        let (n, d) = (num.degree(), den.degree());
        let lead = den.poly().coeffs()[0];
        let size = lead.abs().to_f64();
        // масштаб, при котором |d_i/d₀| ≤ 1
        let root = |(i, m): (usize, &f64)| (ln(*m) - ln(size)) / i as f64;
        let sizes = den.majorant().iter().enumerate().skip(1).filter(|(_, m)| **m > 0.0);
        let largest = sizes.map(root).fold(f64::NEG_INFINITY, f64::max);
        let largest = if largest.is_finite() { largest } else { 0.0 };
        let sigma = exponent(exp(largest))? + 1;
        let unit = 8.0 * (d + 2) as f64 * U_DD;
        // коэффициенты делятся на d₀; степень i от старшей даёт 2^(−σi)
        let part = |p: &Bounded, i: usize, k: i32| {
            let (c, m) = (p.poly().coeffs()[i], p.majorant()[i]);
            let c = (c / lead).ldexp(k);
            (c, ldexp(m / size, k) * 2.0 * unit)
        };
        let den: Vec<_> = (0..=d).map(|i| part(den, i, -sigma * i as i32)).collect();
        // N·x/D: старшая степень числителя — при x^(n − d + 1)
        let skip = d - n - 1;
        let num: Vec<_> = (0..=n).map(|i| part(num, i, -sigma * (skip + i) as i32)).collect();
        let mut terms: Vec<(Dd, f64)> = Vec::with_capacity(TERMS);
        for j in 0..TERMS {
            let own = j.checked_sub(skip).and_then(|i| num.get(i));
            let (mut value, mut error) = own.copied().unwrap_or((Dd::ZERO, 0.0));
            for (i, (c, e)) in den.iter().enumerate().skip(1).take(j) {
                let (v, dv) = terms[j - i];
                let (a, b) = (c.abs().to_f64(), v.abs().to_f64());
                value = value - *c * v;
                error += a * dv + e * (b + dv) + 8.0 * U_DD * a * b;
            }
            error += 4.0 * U_DD * value.abs().to_f64();
            terms.push((value, error));
        }
        // на |x| = 4: |D/d₀| ≥ 4^d·(1 − Σ 4^(−i)) ≥ 4^d·⅔
        let high = num
            .iter()
            .enumerate()
            .map(|(i, (c, e))| ldexp(c.abs().to_f64() + e, -2 * (skip + i) as i32));
        let top = 1.51 * high.sum::<f64>() / 4.0;
        let ok = top.is_finite() && terms.iter().all(|t| t.0.is_finite() && t.1.is_finite());
        ok.then_some(Self { terms, sigma, top })
    }

    /// Сумма и ошибка; бесконечная ошибка — t уже не мало.
    pub(super) fn at(&self, t: f64) -> (Dd, f64) {
        let x = ldexp(t, self.sigma);
        if x > 4.0 {
            return (Dd::ZERO, f64::INFINITY);
        }
        let mut power = Dd::ONE;
        let (mut sum, mut error, mut size) = (Dd::ZERO, 0.0, 0.0);
        // (4x)^j/j!
        let mut bound = 1.0;
        for (j, (v, e)) in self.terms.iter().enumerate() {
            if j > 0 {
                power = power * x / Dd::from(j as f64);
                bound *= 4.0 * x / j as f64;
            }
            let v = *v * power;
            sum = sum + v;
            size += v.abs().to_f64();
            error += e * power.hi();
        }
        let j = self.terms.len() as f64;
        let rest = 4.0 * self.top * bound * (4.0 * x / j) / (1.0 - 4.0 * x / j);
        let error = (error + 16.0 * j * U_DD * size + rest) * (1.0 + 1e-9);
        (sum, error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Poly;
    use crate::math::expm1;

    #[test]
    fn m_k_082_series_at_the_start() {
        let poly = |c: &[f64]| Bounded::from(&Poly::new(c.to_vec()).unwrap());
        // 1/(p(p + a)): (1 − e^(−at))/a, в том числе при очень разных масштабах
        for a in [1e-9, 0.3, 7.0, 1e12] {
            let s = Start::new(&poly(&[1.0]), &poly(&[1.0, a, 0.0])).unwrap();
            for x in [1e-12, 1e-3, 0.1, 0.3] {
                let (v, e) = s.at(x / a);
                let want = -expm1(-x) / a;
                assert!(
                    (v.to_f64() - want).abs() <= 4e-16 * want && e <= 1e-16 * want,
                    "{a} {x} {e:e}"
                );
            }
            assert_eq!(s.at(100.0 / a).1, f64::INFINITY);
            // до самого края граница верна
            for k in 1..=40 {
                let x = 0.1 * f64::from(k);
                let ((v, e), want) = (s.at(x / a), -expm1(-x) / a);
                let far = (v.to_f64() - want).abs();
                assert!(far <= e + 1e-15 * want, "{a} {x}: {far:e} {e:e}");
            }
        }
        // t²/2 при почти двойном интеграторе и числитель со своей степенью
        let s = Start::new(&poly(&[1.0]), &poly(&[1.0, 0.0, 1e-30, 0.0])).unwrap();
        assert!((s.at(5.0).0.to_f64() - 12.5).abs() < 1e-14);
        let s = Start::new(&poly(&[3.0, 0.0, 2.0]), &poly(&[2.0, 0.0, 0.0, 0.0])).unwrap();
        assert!((s.at(1.5).0.to_f64() - (1.5 + 1.125)).abs() < 1e-15);
    }
}
