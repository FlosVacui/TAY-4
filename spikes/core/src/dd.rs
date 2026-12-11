//! Double-double без FMA: TwoSum (Кнут), Split и TwoProd (Вельткамп–Деккер).
//! М-B-040, п. 2–3: произведение без FMA; масштаб операндов к [1; 2) в
//! `two_prod_scaled`.

/// Число double-double: значение `hi + lo`, |lo| ≤ ulp(hi)/2.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DD {
    pub hi: f64,
    pub lo: f64,
}

/// Единица округления f64.
pub const U: f64 = 1.1102230246251565e-16; // 2^-53
/// Точность арифметики double-double, 2^-106 (справочно).
pub const UD: f64 = 1.2325951644078310e-32;
/// u_d для оценок погрешности (М-C-014…017, tolerances.md): 2^-104,
/// запас к 2^-106 (`c_roots.md`, таблица обозначений).
pub const UD_EST: f64 = 4.930380657631324e-32;

#[inline(always)]
pub fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    let e = (a - (s - bb)) + (b - bb);
    (s, e)
}

#[inline(always)]
pub fn quick_two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let e = b - (s - a);
    (s, e)
}

const SPLITTER: f64 = 134217729.0; // 2^27 + 1

/// Разбиение Вельткампа: a = hi + lo, у hi и lo не больше 26 значащих бит.
#[inline(always)]
pub fn split(a: f64) -> (f64, f64) {
    let t = SPLITTER * a;
    let hi = t - (t - a);
    let lo = a - hi;
    (hi, lo)
}

/// TwoProd Деккера без FMA: p + e = a·b точно (если нет переполнения
/// в разбиении и потери младшего слова внизу диапазона).
#[inline(always)]
pub fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    let (ah, al) = split(a);
    let (bh, bl) = split(b);
    let e = ((ah * bh - p) + ah * bl + al * bh) + al * bl;
    (p, e)
}

/// Двоичный порядок: |x| = m·2^k, 1 ≤ m < 2. Для 0, inf, nan — None.
#[inline]
pub fn ilogb(x: f64) -> Option<i32> {
    let bits = x.to_bits();
    let ex = ((bits >> 52) & 0x7ff) as i32;
    if ex == 0x7ff {
        return None;
    }
    if ex == 0 {
        let m = bits & ((1u64 << 52) - 1);
        if m == 0 {
            return None;
        }
        // субнормальное: порядок по старшему биту мантиссы
        let lz = m.leading_zeros() as i32 - 12; // ведущие нули в 52-битном поле
        return Some(-1023 - lz);
    }
    Some(ex - 1023)
}

/// 2^k как f64 для -1022 ≤ k ≤ 1023 (точно).
#[inline(always)]
pub fn pow2(k: i32) -> f64 {
    debug_assert!((-1022..=1023).contains(&k));
    f64::from_bits(((k + 1023) as u64) << 52)
}

/// x·2^k точно, пока результат нормален; делается шагами, чтобы
/// промежуточная степень двойки была представима.
#[inline]
pub fn ldexp(mut x: f64, mut k: i32) -> f64 {
    while k > 1000 {
        x *= pow2(1000);
        k -= 1000;
    }
    while k < -1000 {
        x *= pow2(-1000);
        k += 1000;
    }
    x * pow2(k)
}

/// Отказ М-B-040 (MSG-042): произведение вне диапазона.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeError {
    Underflow,
    Overflow,
}

/// TwoProd с масштабом операндов к [1; 2) (М-B-040, п. 3–4).
pub fn two_prod_scaled(a: f64, b: f64) -> Result<(f64, f64), RangeError> {
    if a == 0.0 || b == 0.0 {
        return Ok((a * b, 0.0));
    }
    let ka = ilogb(a).ok_or(RangeError::Overflow)?;
    let kb = ilogb(b).ok_or(RangeError::Overflow)?;
    let a1 = ldexp(a, -ka);
    let b1 = ldexp(b, -kb);
    let (p, e) = two_prod(a1, b1);
    let k = ka + kb;
    // граница низа диапазона 2^-969
    if k + ilogb(p).unwrap_or(0) < -969 {
        return Err(RangeError::Underflow);
    }
    let ps = ldexp(p, k);
    let es = ldexp(e, k);
    if !ps.is_finite() {
        return Err(RangeError::Overflow);
    }
    Ok((ps, es))
}

impl DD {
    pub const ZERO: DD = DD { hi: 0.0, lo: 0.0 };
    pub const ONE: DD = DD { hi: 1.0, lo: 0.0 };

    #[inline(always)]
    pub const fn new(hi: f64) -> DD {
        DD { hi, lo: 0.0 }
    }

    #[inline(always)]
    pub fn from_sum(a: f64, b: f64) -> DD {
        let (s, e) = two_sum(a, b);
        DD { hi: s, lo: e }
    }

    #[inline(always)]
    pub fn from_prod(a: f64, b: f64) -> DD {
        let (p, e) = two_prod(a, b);
        DD { hi: p, lo: e }
    }

    /// Сложение с полной точностью (две TwoSum).
    #[inline(always)]
    pub fn add(self, b: DD) -> DD {
        let (s1, s2) = two_sum(self.hi, b.hi);
        let (t1, t2) = two_sum(self.lo, b.lo);
        let s2 = s2 + t1;
        let (s1, s2) = quick_two_sum(s1, s2);
        let s2 = s2 + t2;
        let (hi, lo) = quick_two_sum(s1, s2);
        DD { hi, lo }
    }

    #[inline(always)]
    pub fn neg(self) -> DD {
        DD { hi: -self.hi, lo: -self.lo }
    }

    #[inline(always)]
    pub fn sub(self, b: DD) -> DD {
        self.add(b.neg())
    }

    #[inline(always)]
    pub fn add_f64(self, b: f64) -> DD {
        let (s1, s2) = two_sum(self.hi, b);
        let s2 = s2 + self.lo;
        let (hi, lo) = quick_two_sum(s1, s2);
        DD { hi, lo }
    }

    #[inline(always)]
    pub fn mul(self, b: DD) -> DD {
        let (p, e) = two_prod(self.hi, b.hi);
        let e = e + (self.hi * b.lo + self.lo * b.hi);
        let (hi, lo) = quick_two_sum(p, e);
        DD { hi, lo }
    }

    #[inline(always)]
    pub fn mul_f64(self, b: f64) -> DD {
        let (p, e) = two_prod(self.hi, b);
        let e = e + self.lo * b;
        let (hi, lo) = quick_two_sum(p, e);
        DD { hi, lo }
    }

    /// Точное умножение на степень двойки.
    #[inline(always)]
    pub fn mul_pow2(self, s: f64) -> DD {
        DD { hi: self.hi * s, lo: self.lo * s }
    }

    pub fn div(self, b: DD) -> DD {
        let q1 = self.hi / b.hi;
        let r = self.sub(b.mul_f64(q1));
        let q2 = r.hi / b.hi;
        let r = r.sub(b.mul_f64(q2));
        let q3 = r.hi / b.hi;
        let (q1, q2) = quick_two_sum(q1, q2);
        DD { hi: q1, lo: q2 }.add_f64(q3)
    }

    #[inline(always)]
    pub fn abs(self) -> DD {
        if self.hi < 0.0 || (self.hi == 0.0 && self.lo < 0.0) {
            self.neg()
        } else {
            self
        }
    }

    #[inline(always)]
    pub fn to_f64(self) -> f64 {
        self.hi + self.lo
    }

    #[inline(always)]
    pub fn is_zero(self) -> bool {
        self.hi == 0.0
    }
}

/// Комплексное double-double.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CDD {
    pub re: DD,
    pub im: DD,
}

impl CDD {
    pub const ZERO: CDD = CDD { re: DD::ZERO, im: DD::ZERO };
    #[inline(always)]
    pub fn new(re: DD, im: DD) -> CDD {
        CDD { re, im }
    }
    #[inline(always)]
    pub fn from_f64(re: f64, im: f64) -> CDD {
        CDD { re: DD::new(re), im: DD::new(im) }
    }
    #[inline(always)]
    pub fn add(self, b: CDD) -> CDD {
        CDD { re: self.re.add(b.re), im: self.im.add(b.im) }
    }
    #[inline(always)]
    pub fn sub(self, b: CDD) -> CDD {
        CDD { re: self.re.sub(b.re), im: self.im.sub(b.im) }
    }
    #[inline(always)]
    pub fn mul(self, b: CDD) -> CDD {
        CDD {
            re: self.re.mul(b.re).sub(self.im.mul(b.im)),
            im: self.re.mul(b.im).add(self.im.mul(b.re)),
        }
    }
    /// Деление по Смиту (масштаб по большей компоненте делителя).
    pub fn div(self, b: CDD) -> CDD {
        if b.re.hi.abs() >= b.im.hi.abs() {
            let r = b.im.div(b.re);
            let den = b.re.add(b.im.mul(r));
            CDD {
                re: self.re.add(self.im.mul(r)).div(den),
                im: self.im.sub(self.re.mul(r)).div(den),
            }
        } else {
            let r = b.re.div(b.im);
            let den = b.re.mul(r).add(b.im);
            CDD {
                re: self.re.mul(r).add(self.im).div(den),
                im: self.im.mul(r).sub(self.re).div(den),
            }
        }
    }
    #[inline(always)]
    pub fn to_c64(self) -> (f64, f64) {
        (self.re.to_f64(), self.im.to_f64())
    }
    /// |z| в f64 (2–3 ulp, для оценок).
    #[inline(always)]
    pub fn abs_f64(self) -> f64 {
        crate::cplx::C::new(self.re.to_f64(), self.im.to_f64()).abs()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_prod_exact_examples() {
        // М-B-040, контрольное число: TwoProd(1e301, 1e-5)
        let (p, e) = two_prod_scaled(1e301, 1e-5).unwrap();
        assert_eq!(p, 1.0000000000000002e296);
        assert!((e / p + 2.856148226e279 / 1.0000000000000002e296).abs() < 1e-26);
        // a = 0x1.fffffffffffffp+511 в квадрате: без масштаба разбиение переполняется
        let a = f64::from_bits(0x5FEF_FFFF_FFFF_FFFF);
        let (p, e) = two_prod_scaled(a, a).unwrap();
        assert_eq!(p, f64::from_bits(0x7FEF_FFFF_FFFF_FFFE));
        assert_eq!(e, ldexp(1.0, 918));
        // низ диапазона
        assert_eq!(two_prod_scaled(1e-160, 1e-160), Err(RangeError::Underflow));
        assert!(two_prod_scaled(1e-145, 1e-145).is_ok());
    }

    #[test]
    fn ilogb_works() {
        assert_eq!(ilogb(1.0), Some(0));
        assert_eq!(ilogb(0.75), Some(-1));
        assert_eq!(ilogb(f64::MIN_POSITIVE), Some(-1022));
        assert_eq!(ilogb(f64::from_bits(1)), Some(-1074));
        assert_eq!(ilogb(0.0), None);
    }

    #[test]
    fn dd_div_mul_roundtrip() {
        let a = DD::new(1.0).div(DD::new(3.0));
        let b = a.mul_f64(3.0);
        assert!((b.hi - 1.0).abs() + b.lo.abs() < 1e-31);
    }
}
