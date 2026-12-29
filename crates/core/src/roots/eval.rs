//! Значения многочлена в точке с оценкой ошибки (М-C-011) и поправка Ньютона.

use crate::complex::{Complex, ComplexDd, Cx, Real};
use crate::dd::Dd;
use crate::math::{exponent, ln};

/// Наибольший радиус и чувствительность: дальше — «оценки нет» (М-C-017).
pub(super) const LIMIT: f64 = 1e300;

/// Значение схемой Горнера вместе с производной. М-C-011.
///
/// При |z| > 1 считается обращённый многочлен: `p` — это Q = a(z)/zⁿ, `d` — его
/// производная по w = 1/z. Степени |z|ⁿ поэтому не выходят за диапазон f64.
pub(super) struct Value<T> {
    /// P или Q.
    pub(super) p: Cx<T>,
    d: Cx<T>,
    /// Bₐ в том же масштабе, что и `p`.
    pub(super) b: f64,
    w: Option<Cx<T>>,
}

/// Значение и производная в точке z, |z| = `az`. М-C-011.
#[inline]
pub(super) fn horner<T: Real>(a: &[T], z: Cx<T>, az: f64) -> Value<T> {
    #[inline]
    fn run<'a, T: Real + 'a>(
        mut a: impl Iterator<Item = &'a T>,
        z: Cx<T>,
        az: f64,
    ) -> (Cx<T>, Cx<T>, f64) {
        let first = a.next().map_or(T::ZERO, |&x| x);
        a.fold((Cx::new(first, T::ZERO), Cx::ZERO, first.approx().abs()), |(p, d, b), &ak| {
            let q = p * z;
            (Cx::new(q.re + ak, q.im), d * z + p, b * az + ak.approx().abs())
        })
    }
    if az <= 1.0 {
        let (p, d, b) = run(a.iter(), z, az);
        Value { p, d, b, w: None }
    } else {
        let w = Cx::ONE / z;
        let (p, d, b) = run(a.iter().rev(), w, 1.0 / az);
        Value { p, d, b, w: Some(w) }
    }
}

impl<T: Real> Value<T> {
    /// Поправка Ньютона N = a(z)/a'(z); не конечна, если a'(z) = 0. М-C-011.
    #[inline]
    pub(super) fn newton(&self, z: Cx<T>, degree: T) -> Cx<T> {
        match self.w {
            None => self.p / self.d,
            Some(w) => z * self.p / (self.p * degree - w * self.d),
        }
    }
}

/// Значение без производной и Bₐ в масштабе М-C-011.
#[inline]
pub(super) fn value<T: Real>(a: &[T], z: Cx<T>, az: f64) -> (Cx<T>, f64) {
    #[inline]
    fn run<'a, T: Real + 'a>(
        mut a: impl Iterator<Item = &'a T>,
        z: Cx<T>,
        az: f64,
    ) -> (Cx<T>, f64) {
        let first = a.next().map_or(T::ZERO, |&x| x);
        a.fold((Cx::new(first, T::ZERO), first.approx().abs()), |(p, b), &ak| {
            let q = p * z;
            (Cx::new(q.re + ak, q.im), b * az + ak.approx().abs())
        })
    }
    if az <= 1.0 { run(a.iter(), z, az) } else { run(a.iter().rev(), Cx::ONE / z, 1.0 / az) }
}

/// Σ mₖ|z|ⁿ⁻ᵏ для неотрицательных mₖ в масштабе М-C-011.
#[inline]
pub(super) fn bound(m: &[f64], az: f64) -> f64 {
    if az <= 1.0 {
        m.iter().fold(0.0, |b, x| b * az + x)
    } else {
        m.iter().rev().fold(0.0, |b, x| b * (1.0 / az) + x)
    }
}

/// Поправка к логарифму: снятый в [`horner`] множитель |z|ⁿ.
#[inline]
pub(super) fn ln_scale(degree: usize, az: f64) -> f64 {
    if az > 1.0 { degree as f64 * ln(az) } else { 0.0 }
}

/// Быстрое 1/d; у краёв диапазона — деление по Смиту.
#[inline]
pub(super) fn inverse(d: Complex) -> Complex {
    let q = d.re * d.re + d.im * d.im;
    if (1e-290..1e300).contains(&q) { Cx::new(d.re / q, -d.im / q) } else { Cx::ONE / d }
}

/// 1/d в double-double: приближение f64 и шаг Ньютона w(2 − d·w) — вдвое
/// дешевле трёх делений Смита, точность та же.
#[inline]
pub(super) fn inverse_dd(d: ComplexDd) -> ComplexDd {
    let near = d.to_f64();
    let q = near.re * near.re + near.im * near.im;
    if !(1e-250..1e250).contains(&q) {
        return ComplexDd::ONE / d;
    }
    let w = Complex::new(near.re / q, -near.im / q);
    // 1 − d·w мало, поэтому поправке хватает f64
    let rest = Complex::new(
        (Dd::ONE - (d.re * w.re - d.im * w.im)).to_f64(),
        -(d.re * w.im + d.im * w.re).to_f64(),
    );
    let fix = w * rest;
    Cx::new(Dd::from_sum(w.re, fix.re), Dd::from_sum(w.im, fix.im))
}

/// ln ∏ dᵢ: мантисса и двоичный порядок ведутся отдельно, произведение не
/// переполняется. `None` — есть нулевой или нечисловой множитель. М-C-017.
pub(super) fn ln_product(d: impl Iterator<Item = f64>) -> Option<f64> {
    const SAFE: core::ops::Range<f64> = 1e-100..1e100;
    let (mut m, mut e) = (1.0_f64, 0_i32);
    let mut split = |x: f64| -> Option<f64> {
        if SAFE.contains(&x) {
            return Some(x);
        }
        let k = exponent(x)?;
        e += k;
        Some(crate::math::ldexp(x, -k))
    };
    for x in d {
        let x = split(x)?;
        m = split(m * x)?;
    }
    Some(ln(m) + f64::from(e) * core::f64::consts::LN_2)
}

/// eˡ, но не больше [`LIMIT`]; NaN тоже даёт предел: оценки нет.
pub(super) fn exp_limited(l: f64) -> f64 {
    if l < 690.0 { crate::math::exp(l) } else { LIMIT }
}

/// √x в double-double (Карп): приближение f64 и одна поправка.
pub(super) fn sqrt(x: Dd) -> Dd {
    if x.hi() <= 0.0 {
        return Dd::ZERO;
    }
    let y = x.hi().sqrt();
    let rest = x - Dd::from_prod(y, y);
    Dd::from_sum(y, rest.hi() / (2.0 * y))
}

/// Коэффициенты Тейлора Tₖ(c) = a⁽ᵏ⁾(c)/k! и их мажоранты. М-C-018, шаги 3–4.
pub(super) struct Taylor {
    /// Tₖ.
    pub(super) t: Vec<ComplexDd>,
    /// B по |aᵢ|.
    pub(super) b: Vec<f64>,
    /// B по мажоранте Mᵢ.
    pub(super) bm: Vec<f64>,
}

/// Tₖ(c) для k = 0…`last` повторным делением на (p − c).
pub(super) fn taylor(a: &[Dd], m: &[f64], c: ComplexDd, last: usize) -> Taylor {
    let n = a.len() - 1;
    let ac = c.abs();
    let mut t: Vec<ComplexDd> = a.iter().map(|&x| Cx::new(x, Dd::ZERO)).collect();
    let mut b: Vec<f64> = a.iter().map(|x| x.hi().abs()).collect();
    let mut bm = m.to_vec();
    let mut out = Taylor { t: Vec::new(), b: Vec::new(), bm: Vec::new() };
    for k in 0..=last.min(n) {
        for i in 1..=n - k {
            t[i] = t[i - 1] * c + t[i];
            b[i] += b[i - 1] * ac;
            bm[i] += bm[i - 1] * ac;
        }
        out.t.push(t[n - k]);
        out.b.push(b[n - k]);
        out.bm.push(bm[n - k]);
    }
    out
}
