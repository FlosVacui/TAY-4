//! Начало движения: ряд по t для всей суммы вычетов (М-K-082).
//!
//! N/D = Σ μ_j/p^(j+1) при |p| больше всех полюсов, поэтому сумма вычетов
//! N/D·e^(pt) — это Σ μ_j·t^j/j!. При малых t составляющие по корням почти
//! уничтожаются (h ~ t^k), а ряд точен относительно самого значения.

use crate::dd::Dd;
use crate::math::{exp, exponent, ldexp, ln};
use crate::poly::Bounded;
use crate::{U, U_DD};

/// Членов ряда.
const TERMS: usize = 64;
/// Наибольшее x = 2^sigma·t: дальше ряд всё равно хуже суммы по корням.
const LIMIT: f64 = 40.0;
/// Радиусы |x|, на которых |N/D| оценивается сверху.
const RADII: [f64; 9] = [0.4, 0.55, 0.7, 0.85, 1.0, 1.25, 1.5, 2.0, 3.0];

/// Коэффициенты в замене p = 2^sigma·x.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Start {
    /// μ_j/j! и ошибка.
    terms: Vec<(Dd, f64)>,
    sigma: i32,
    /// (R, top): |μ_j| ≤ top·R^(j+1).
    bounds: Vec<(f64, f64)>,
}

impl Start {
    /// `None` — коэффициенты вне f64 или старший неотличим от нуля.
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
        // относительная ошибка самого старшего коэффициента (R-5.6b-21)
        let doubt = unit * den.majorant()[0] / size;
        if doubt.is_nan() || doubt > 0.1 {
            return None;
        }
        // коэффициенты делятся на d₀; степень i от старшей даёт 2^(−σi)
        let part = |p: &Bounded, i: usize, k: i32| {
            let (c, m) = (p.poly().coeffs()[i], p.majorant()[i]);
            let c = (c / lead).ldexp(k);
            let own = ldexp(m / size, k) * 2.0 * unit;
            // MIN_POSITIVE: потеря, если число ушло ниже f64
            (c, own + 1.2 * doubt * c.abs().to_f64() + f64::MIN_POSITIVE)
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
            error += 4.0 * U_DD * value.abs().to_f64() + f64::MIN_POSITIVE;
            terms.push((value, error));
        }
        let bound = |&r: &f64| {
            let powers = || core::iter::successors(Some(1.0), move |p: &f64| Some(p / r));
            let whole = |x: &[(Dd, f64)]| -> f64 {
                x.iter().zip(powers()).map(|((c, e), p)| (c.abs().to_f64() + e) * p).sum()
            };
            // |D/d₀| ≥ R^d·(1 − Σ|d_i/d₀|·R^(−i)), и N·x/D ≤ Σ|n_i|·R^(−skip − i)/…
            let least = 1.0 - 1e-9 - whole(&den[1..]) / r;
            let shift = powers().nth(skip).unwrap_or(0.0);
            (least > 0.0).then(|| (r, (1.0 + 1e-9) * whole(&num) * shift / least / r))
        };
        let bounds: Vec<_> = RADII.iter().filter_map(bound).collect();
        let ok = !bounds.is_empty()
            && bounds.iter().all(|b| b.1.is_finite())
            && terms.iter().all(|t| t.0.is_finite() && t.1.is_finite());
        let mut factorial = Dd::ONE;
        for (j, (v, e)) in terms.iter_mut().enumerate().skip(1) {
            factorial = factorial * j as f64;
            *v = *v / factorial;
            *e = *e / factorial.hi() * (1.0 + 1e-9) + f64::MIN_POSITIVE;
        }
        ok.then_some(Self { terms, sigma, bounds })
    }

    /// Сумма и ошибка; бесконечная ошибка — t уже не мало.
    pub(super) fn at(&self, t: f64) -> (Dd, f64) {
        let x = ldexp(t, self.sigma);
        if x > LIMIT {
            return (Dd::ZERO, f64::INFINITY);
        }
        let mut power = Dd::ONE;
        let (mut sum, mut error, mut size) = (Dd::ZERO, 0.0, 0.0);
        // top·R·(Rx)^j/j! у каждого радиуса
        let mut tails: Vec<(f64, f64)> = self.bounds.iter().map(|(r, t)| (r * x, t * r)).collect();
        let mut rest = f64::INFINITY;
        for (j, (v, e)) in self.terms.iter().enumerate() {
            if j > 0 {
                power = power * x;
            }
            let v = *v * power;
            sum = sum + v;
            size += v.abs().to_f64();
            error += e * power.hi();
            // Σ_{i > j} (Rx)^i/i! ≤ (Rx)^(j+1)/(j+1)!/(1 − Rx/(j+2))
            let (next, after) = ((j + 1) as f64, (j + 2) as f64);
            rest = f64::INFINITY;
            for (step, tail) in &mut tails {
                *tail *= *step / next;
                if *step < 0.9 * after {
                    rest = rest.min(*tail / (1.0 - *step / after));
                }
            }
            if rest <= 1e-3 * U * sum.abs().to_f64() {
                break;
            }
        }
        let round = 16.0 * self.terms.len() as f64 * U_DD * size;
        (sum, (error + round + rest) * (1.0 + 1e-9))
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
            assert_eq!(s.at(1e3 / a).1, f64::INFINITY);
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

    /// До конца области ряда граница верна: и отброшенные члены, и накопленное
    /// округление в ней есть.
    #[test]
    fn m_k_082_series_bound_holds_to_the_end() {
        let poly = |c: &[f64]| Bounded::from(&Poly::new(c.to_vec()).unwrap());
        let s = Start::new(&poly(&[1.0]), &poly(&[1.0, 1.0, 0.0])).unwrap();
        for k in 1..=80 {
            let t = 0.25 * f64::from(k);
            let ((v, e), want) = (s.at(t), -expm1(-t));
            let far = (v.to_f64() - want).abs();
            assert!(far <= e + 1e-15 * want, "{t}: {far:e} {e:e}");
        }
        // w = e^(−t): слагаемые доходят до e^t, и ошибка каждого — в границе
        let s = Start::new(&poly(&[1.0]), &poly(&[1.0, 1.0])).unwrap();
        for t in [17.0, 18.0, 19.0] {
            let (v, e) = s.at(t);
            assert!((v.to_f64() - exp(-t)).abs() <= e + 1e-15 * exp(-t), "{t}: {v:?} {e:e}");
            assert!(e >= 1000.0 * U_DD * exp(t), "{t}: {e:e}");
        }
    }

    /// Два входа внутри общего допуска — два ответа внутри суммы границ, какой бы
    /// коэффициент ни сдвинулся; у старшего относительный допуск бывает велик
    /// (R-5.6b-21).
    #[test]
    fn m_k_082_series_carries_the_errors_of_its_data() {
        for lead in [2e-15, 1.0] {
            let own = [lead, 1.0, 1e-20, 1.0, 1e-20];
            let make = |moved: Option<usize>| {
                let one = |(i, c): (usize, &f64)| {
                    let shift = if moved == Some(i) { 32.0 * U_DD } else { 0.0 };
                    Dd::from(*c) + Dd::from(shift)
                };
                let c = own.iter().enumerate().map(one).collect();
                let den = Bounded::new(Poly::new(c).unwrap(), Poly::new(vec![1.0; 5]).unwrap());
                let num = Bounded::from(&Poly::new(vec![1.0]).unwrap());
                Start::new(&num, &den.unwrap()).unwrap()
            };
            let base = make(None);
            for i in 0..own.len() {
                // и почленно: запас на округление суммы закрыл бы потерю
                for ((a, da), (b, db)) in base.terms.iter().zip(&make(Some(i)).terms) {
                    let far = (*a - *b).abs().to_f64();
                    assert!(far <= da + db, "{lead} {i}: {far:e} {da:e} {db:e}");
                }
                for t in [0.5, 2.0] {
                    let ((a, da), (b, db)) = (base.at(t * lead), make(Some(i)).at(t * lead));
                    let far = (a - b).abs().to_f64();
                    assert!(far <= da + db, "{lead} {i} {t}: {far:e} {da:e} {db:e}");
                }
            }
        }
    }
}
