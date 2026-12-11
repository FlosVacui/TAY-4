//! Точный Раус (М-D-008): целая таблица с делением строк на НОД, при особой
//! строке — цепочка Штурма по b(jx) в рациональных дробях. Сетка М-D-001.
//! Один и тот же код для двух библиотек: `num-bigint`/`num-rational` и
//! `dashu-int`/`dashu-ratio`.

use core::fmt::Debug;

pub trait BigI: Clone + PartialEq + Debug {
    fn zero() -> Self;
    fn from_i64(v: i64) -> Self;
    fn from_u64(v: u64) -> Self;
    fn shl(&self, k: u32) -> Self;
    fn add(&self, o: &Self) -> Self;
    fn sub(&self, o: &Self) -> Self;
    fn mul(&self, o: &Self) -> Self;
    fn neg(&self) -> Self;
    fn sign(&self) -> i32;
    /// НОД, неотрицательный.
    fn gcd(&self, o: &Self) -> Self;
    fn div_exact(&self, o: &Self) -> Self;
    fn is_one(&self) -> bool;
}

pub trait BigQ: Clone + PartialEq + Debug {
    type I: BigI;
    fn from_int(i: &Self::I) -> Self;
    fn from_frac(n: &Self::I, d: &Self::I) -> Self;
    fn add(&self, o: &Self) -> Self;
    fn sub(&self, o: &Self) -> Self;
    fn mul(&self, o: &Self) -> Self;
    fn div(&self, o: &Self) -> Self;
    fn neg(&self) -> Self;
    fn sign(&self) -> i32;
    fn is_zero(&self) -> bool {
        self.sign() == 0
    }
    /// Сравнение с целым.
    fn cmp_i64(&self, v: i64) -> core::cmp::Ordering;
    /// Округление к ближайшему целому, половина к чётному (|x| ≤ 10⁹).
    fn round_half_even(&self) -> i64;
}

// ------------------------------------------------------------ num

pub mod nr {
    use super::*;
    use num_bigint::BigInt;
    use num_integer::Integer;
    use num_rational::BigRational;
    use num_traits::{One, Signed, Zero};

    impl BigI for BigInt {
        fn zero() -> Self {
            <BigInt as Zero>::zero()
        }
        fn from_i64(v: i64) -> Self {
            BigInt::from(v)
        }
        fn from_u64(v: u64) -> Self {
            BigInt::from(v)
        }
        fn shl(&self, k: u32) -> Self {
            self << k
        }
        fn add(&self, o: &Self) -> Self {
            self + o
        }
        fn sub(&self, o: &Self) -> Self {
            self - o
        }
        fn mul(&self, o: &Self) -> Self {
            self * o
        }
        fn neg(&self) -> Self {
            -self
        }
        fn sign(&self) -> i32 {
            if self.is_zero() { 0 } else if self.is_positive() { 1 } else { -1 }
        }
        fn gcd(&self, o: &Self) -> Self {
            Integer::gcd(self, o)
        }
        fn div_exact(&self, o: &Self) -> Self {
            self / o
        }
        fn is_one(&self) -> bool {
            One::is_one(self)
        }
    }

    impl BigQ for BigRational {
        type I = BigInt;
        fn from_int(i: &BigInt) -> Self {
            BigRational::from_integer(i.clone())
        }
        fn from_frac(n: &BigInt, d: &BigInt) -> Self {
            BigRational::new(n.clone(), d.clone())
        }
        fn add(&self, o: &Self) -> Self {
            self + o
        }
        fn sub(&self, o: &Self) -> Self {
            self - o
        }
        fn mul(&self, o: &Self) -> Self {
            self * o
        }
        fn div(&self, o: &Self) -> Self {
            self / o
        }
        fn neg(&self) -> Self {
            -self
        }
        fn sign(&self) -> i32 {
            if Zero::is_zero(self) { 0 } else if self.is_positive() { 1 } else { -1 }
        }
        fn cmp_i64(&self, v: i64) -> core::cmp::Ordering {
            self.cmp(&BigRational::from_integer(BigInt::from(v)))
        }
        fn round_half_even(&self) -> i64 {
            let fl = self.floor();
            let frac = self - &fl;
            let half = BigRational::new(BigInt::from(1), BigInt::from(2));
            let f: i64 = fl.to_integer().try_into().unwrap();
            match frac.cmp(&half) {
                core::cmp::Ordering::Less => f,
                core::cmp::Ordering::Greater => f + 1,
                core::cmp::Ordering::Equal => {
                    if f % 2 == 0 { f } else { f + 1 }
                }
            }
        }
    }

    pub type I = BigInt;
    pub type Q = BigRational;
}

// ------------------------------------------------------------ dashu

pub mod dz {
    use super::*;
    use dashu_base::{Gcd, Sign, Signed};
    use dashu_int::IBig;
    use dashu_ratio::RBig;

    impl BigI for IBig {
        fn zero() -> Self {
            IBig::ZERO
        }
        fn from_i64(v: i64) -> Self {
            IBig::from(v)
        }
        fn from_u64(v: u64) -> Self {
            IBig::from(v)
        }
        fn shl(&self, k: u32) -> Self {
            self << (k as usize)
        }
        fn add(&self, o: &Self) -> Self {
            self + o
        }
        fn sub(&self, o: &Self) -> Self {
            self - o
        }
        fn mul(&self, o: &Self) -> Self {
            self * o
        }
        fn neg(&self) -> Self {
            -self
        }
        fn sign(&self) -> i32 {
            if *self == IBig::ZERO {
                0
            } else if self.sign() == Sign::Positive {
                1
            } else {
                -1
            }
        }
        fn gcd(&self, o: &Self) -> Self {
            if *self == IBig::ZERO {
                return if o.sign() == Sign::Negative { -o.clone() } else { o.clone() };
            }
            if *o == IBig::ZERO {
                return if self.sign() == Sign::Negative { -self.clone() } else { self.clone() };
            }
            IBig::from(Gcd::gcd(self, o))
        }
        fn div_exact(&self, o: &Self) -> Self {
            self / o
        }
        fn is_one(&self) -> bool {
            *self == IBig::ONE
        }
    }

    impl BigQ for RBig {
        type I = IBig;
        fn from_int(i: &IBig) -> Self {
            RBig::from(i.clone())
        }
        fn from_frac(n: &IBig, d: &IBig) -> Self {
            // знак переносим в числитель
            if d.sign() == Sign::Negative {
                RBig::from_parts(-n.clone(), (-d.clone()).try_into().unwrap())
            } else {
                RBig::from_parts(n.clone(), d.clone().try_into().unwrap())
            }
        }
        fn add(&self, o: &Self) -> Self {
            self + o
        }
        fn sub(&self, o: &Self) -> Self {
            self - o
        }
        fn mul(&self, o: &Self) -> Self {
            self * o
        }
        fn div(&self, o: &Self) -> Self {
            self / o
        }
        fn neg(&self) -> Self {
            -self
        }
        fn sign(&self) -> i32 {
            if self.is_zero() {
                0
            } else if self.is_positive() {
                1
            } else {
                -1
            }
        }
        fn cmp_i64(&self, v: i64) -> core::cmp::Ordering {
            self.partial_cmp(&RBig::from(v)).unwrap()
        }
        fn round_half_even(&self) -> i64 {
            let fl = self.floor();
            let frac = self - &RBig::from(fl.clone());
            let half = RBig::from_parts(IBig::ONE, dashu_int::UBig::from(2u8));
            let f: i64 = fl.try_into().unwrap();
            match frac.partial_cmp(&half).unwrap() {
                core::cmp::Ordering::Less => f,
                core::cmp::Ordering::Greater => f + 1,
                core::cmp::Ordering::Equal => {
                    if f % 2 == 0 { f } else { f + 1 }
                }
            }
        }
    }

    pub type I = IBig;
    pub type Q = RBig;
}

// ------------------------------------------------------------ общий код

/// Разложение конечного f64 в (знаковая мантисса, показатель): x = m·2^e.
fn decompose(x: f64) -> (i64, i32) {
    let bits = x.to_bits();
    let sign = if bits >> 63 == 1 { -1i64 } else { 1 };
    let ex = ((bits >> 52) & 0x7ff) as i32;
    let frac = (bits & ((1u64 << 52) - 1)) as i64;
    if ex == 0 {
        (sign * frac, -1074)
    } else {
        (sign * (frac | (1i64 << 52)), ex - 1075)
    }
}

/// Итог Рауса: (правые, на оси), признак точного пересчёта через Штурма.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouthResult {
    pub right: usize,
    pub axis: usize,
    pub sturm: bool,
}

fn trim<Q: BigQ>(mut p: Vec<Q>) -> Vec<Q> {
    while p.len() > 1 && p[0].is_zero() {
        p.remove(0);
    }
    p
}

fn is_zero_poly<Q: BigQ>(p: &[Q]) -> bool {
    p.iter().all(|c| c.is_zero())
}

fn deg<Q: BigQ>(p: &[Q]) -> usize {
    p.len() - 1
}

/// Остаток от деления a на b над Q (оба без старших нулей, b ≠ 0).
fn rem<Q: BigQ>(a: &[Q], b: &[Q]) -> Vec<Q> {
    let mut r: Vec<Q> = a.to_vec();
    let db = deg(b);
    while r.len() > db && !is_zero_poly(&r) {
        if r.len() - 1 < db {
            break;
        }
        let f = r[0].div(&b[0]);
        for (i, bi) in b.iter().enumerate() {
            r[i] = r[i].sub(&f.mul(bi));
        }
        r.remove(0);
        // снять новые старшие нули
        while r.len() > 1 && r[0].is_zero() {
            r.remove(0);
        }
        if r.len() - 1 < db {
            break;
        }
    }
    trim(r)
}

fn derivative<Q: BigQ>(p: &[Q]) -> Vec<Q> {
    let n = deg(p);
    if n == 0 {
        return vec![p[0].sub(&p[0])];
    }
    (0..n)
        .map(|k| p[k].mul(&Q::from_int(&Q::I::from_i64((n - k) as i64))))
        .collect()
}

/// Знаковая последовательность и V(−∞) − V(+∞).
fn chain_index<Q: BigQ>(f0: Vec<Q>, f1: Vec<Q>) -> (i64, Vec<Q>) {
    let mut ch = vec![f0, f1];
    loop {
        let l = ch.len();
        let r = rem(&ch[l - 2], &ch[l - 1]);
        if is_zero_poly(&r) {
            break;
        }
        ch.push(r.iter().map(|c| c.neg()).collect());
    }
    let var = |signs: Vec<i32>| -> i64 {
        let mut v = 0;
        let mut prev = 0;
        for s in signs {
            if s == 0 {
                continue;
            }
            if prev != 0 && s != prev {
                v += 1;
            }
            prev = s;
        }
        v
    };
    let plus: Vec<i32> = ch.iter().map(|p| p[0].sign()).collect();
    let minus: Vec<i32> = ch
        .iter()
        .map(|p| if deg(p) % 2 == 1 { -p[0].sign() } else { p[0].sign() })
        .collect();
    let g = ch.last().unwrap().clone();
    (var(minus) - var(plus), g)
}

/// М-D-008, шаги 3–6: цепочка Штурма по целому b.
fn sturm<Q: BigQ>(b: &[Q::I]) -> (usize, usize) {
    let n = b.len() - 1;
    let flip = b[0].sign() < 0;
    let bq: Vec<Q> = b
        .iter()
        .map(|x| Q::from_int(&if flip { x.neg() } else { x.clone() }))
        .collect();
    let zero = bq[0].sub(&bq[0]);
    let mut f0 = vec![zero.clone(); n + 1];
    let mut f1 = vec![zero.clone(); n + 1];
    for k in 0..=n {
        if k % 2 == 0 {
            let s = if (k / 2) % 2 == 0 { bq[k].clone() } else { bq[k].neg() };
            f0[k] = s;
        } else {
            let s = if ((k - 1) / 2) % 2 == 0 { bq[k].clone() } else { bq[k].neg() };
            f1[k] = s;
        }
    }
    let f0 = trim(f0);
    let f1 = trim(f1);
    let (i_idx, g) = if is_zero_poly(&f1) { (0, f0) } else { chain_index(f0, f1) };
    let g_deg = deg(&g);
    let mut h: i64 = 0;
    let mut gg = g;
    while deg(&gg) > 0 {
        let d = derivative(&gg);
        let (c, last) = chain_index(gg.clone(), trim(d));
        h += c;
        gg = last;
    }
    let n_i = n as i64;
    let g_i = g_deg as i64;
    let right2 = n_i - g_i - i_idx;
    assert!(right2 >= 0 && right2 % 2 == 0, "инвариант М-D-008 нарушен");
    assert!(g_i - h >= 0 && (g_i - h) % 2 == 0, "инвариант М-D-008 нарушен");
    ((right2 / 2 + (g_i - h) / 2) as usize, h as usize)
}

/// Точный Раус по коэффициентам f64 (М-D-003 шаги 2–3, М-D-008, М-D-009).
pub fn routh_exact<Q: BigQ>(coef: &[f64]) -> RouthResult {
    type I<Q> = <Q as BigQ>::I;
    let mut s = 0;
    while s + 1 < coef.len() && coef[s] == 0.0 {
        s += 1;
    }
    let mut e = coef.len();
    while e > s + 1 && coef[e - 1] == 0.0 {
        e -= 1;
    }
    let nz = coef.len() - e;
    let a = &coef[s..e];
    let n = a.len() - 1;
    if n == 0 {
        return RouthResult { right: 0, axis: nz, sturm: false };
    }
    // целые
    let parts: Vec<(i64, i32)> = a.iter().map(|&x| decompose(x)).collect();
    let emin = parts.iter().filter(|p| p.0 != 0).map(|p| p.1).min().unwrap();
    let mut b: Vec<I<Q>> = parts
        .iter()
        .map(|&(m, ex)| {
            let v = I::<Q>::from_i64(m);
            if m == 0 { v } else { v.shl((ex - emin) as u32) }
        })
        .collect();
    let mut g = I::<Q>::zero();
    for x in &b {
        g = g.gcd(x);
    }
    if !g.is_one() {
        b = b.iter().map(|x| x.div_exact(&g)).collect();
    }
    // таблица
    let len = n / 2 + 2;
    let mut r0 = vec![I::<Q>::zero(); len];
    let mut r1 = vec![I::<Q>::zero(); len];
    for k in 0..=n {
        if k % 2 == 0 {
            r0[k / 2] = b[k].clone();
        } else {
            r1[k / 2] = b[k].clone();
        }
    }
    let mut firsts = vec![r0[0].sign(), r1[0].sign()];
    let mut singular = r1[0].sign() == 0;
    let (mut prev2, mut prev) = (r0, r1);
    if !singular {
        for _ in 2..=n {
            let p0 = prev[0].clone();
            let q0 = prev2[0].clone();
            let sg = p0.sign();
            let mut row = vec![I::<Q>::zero(); len];
            let mut gg = I::<Q>::zero();
            for j in 0..len - 1 {
                let d = p0.mul(&prev2[j + 1]).sub(&q0.mul(&prev[j + 1]));
                let d = if sg < 0 { d.neg() } else { d };
                gg = gg.gcd(&d);
                row[j] = d;
            }
            if gg.sign() == 0 || row[0].sign() == 0 {
                singular = true;
                break;
            }
            if !gg.is_one() {
                for x in row.iter_mut() {
                    *x = x.div_exact(&gg);
                }
            }
            firsts.push(row[0].sign());
            prev2 = prev;
            prev = row;
        }
    }
    if !singular {
        let mut v = 0;
        for w in firsts.windows(2) {
            if w[0] != w[1] {
                v += 1;
            }
        }
        return RouthResult { right: v, axis: nz, sturm: false };
    }
    let (right, axis) = sturm::<Q>(&b);
    RouthResult { right, axis: axis + nz, sturm: true }
}

/// Десятичная строка → точная дробь («-0,35», «1e-3», «2.75»).
pub fn parse_decimal<Q: BigQ>(s: &str) -> Q {
    let s = s.trim().replace(',', ".");
    let (mant, exp) = match s.find(['e', 'E']) {
        Some(i) => (&s[..i], s[i + 1..].parse::<i32>().unwrap()),
        None => (&s[..], 0),
    };
    let (neg, mant) = match mant.strip_prefix('-') {
        Some(m) => (true, m),
        None => (false, mant.strip_prefix('+').unwrap_or(mant)),
    };
    let (ip, fp) = match mant.find('.') {
        Some(i) => (&mant[..i], &mant[i + 1..]),
        None => (mant, ""),
    };
    let ten = Q::I::from_i64(10);
    let mut num = Q::I::zero();
    for ch in ip.chars().chain(fp.chars()) {
        num = num.mul(&ten).add(&Q::I::from_i64(ch.to_digit(10).unwrap() as i64));
    }
    if neg {
        num = num.neg();
    }
    let e10 = exp - fp.len() as i32;
    let mut p = Q::I::from_i64(1);
    for _ in 0..e10.unsigned_abs() {
        p = p.mul(&ten);
    }
    if e10 >= 0 {
        Q::from_int(&num.mul(&p))
    } else {
        Q::from_frac(&num, &p)
    }
}

/// М-D-001: последний индекс сетки по точным десятичным строкам.
pub fn grid_last_index<Q: BigQ>(x0: &str, x1: &str, h: &str) -> i64 {
    let h = parse_decimal::<Q>(h);
    let eta = Q::from_frac(&Q::I::from_i64(1), &Q::I::from_i64(10_000_000_000));
    let habs = if h.sign() < 0 { h.neg() } else { h.clone() };
    if habs.sub(&eta).sign() <= 0 {
        return 0;
    }
    let q = parse_decimal::<Q>(x1).sub(&parse_decimal::<Q>(x0)).div(&h);
    if q.cmp_i64(1_000_000_000) == core::cmp::Ordering::Greater {
        return 19;
    }
    if q.cmp_i64(-1_000_000_000) == core::cmp::Ordering::Less {
        return 0;
    }
    q.round_half_even().clamp(0, 19)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn both(c: &[f64]) -> (usize, usize) {
        let a = routh_exact::<nr::Q>(c);
        let b = routh_exact::<dz::Q>(c);
        assert_eq!(a, b);
        (a.right, a.axis)
    }

    #[test]
    fn control_numbers_d008() {
        assert_eq!(both(&[1.0, 0.0, 0.0, 0.0, 1.0]), (2, 0));
        assert_eq!(both(&[1.0, 0.0, 0.0, 0.0, -1.0]), (1, 2));
        assert_eq!(both(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0]), (3, 0));
        // (p²+1)(p⁴+1) = p⁶ + p⁴ + p² + 1
        assert_eq!(both(&[1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0]), (2, 2));
        assert_eq!(both(&[1.0, 0.0, 6.0, 20.0, -256.0, 0.0, -1536.0, -5120.0]), (3, 2));
        assert_eq!(both(&[-2.0, -16.0, -30.0, 0.0, 24.0, 192.0, 392.0, 256.0, 480.0]), (1, 4));
    }

    #[test]
    fn control_numbers_d006_d007() {
        assert_eq!(both(&[1.0, 1.0, 1.0, 1.0]), (0, 2));
        assert_eq!(both(&[1.0, -1.0, 1.0, -1.0]), (1, 2));
        assert_eq!(both(&[1.0, 0.0, 2.0, 0.0, 1.0]), (0, 4));
        assert_eq!(both(&[1.0, 0.0, 3.0, 0.0, 3.0, 0.0, 1.0]), (0, 6));
        // (p²+1)²(p−1) = p⁵ − p⁴ + 2p³ − 2p² + p − 1
        assert_eq!(both(&[1.0, -1.0, 2.0, -2.0, 1.0, -1.0]), (1, 4));
        // (p²−1)(p²+4)(p+2) = p⁵ + 2p⁴ + 3p³ + 6p² − 4p − 8
        assert_eq!(both(&[1.0, 2.0, 3.0, 6.0, -4.0, -8.0]), (1, 2));
        assert_eq!(both(&[1.0, 15.0, 75.0, 1125.0]), (0, 2));
        assert_eq!(both(&[1.0, 1.0, 2.0, 2.0, 3.0]), (2, 0));
        assert_eq!(both(&[1.0, 1.0, 2.0, 2.0, 3.0, 5.0]), (2, 0));
    }

    #[test]
    fn regular_and_zero_roots() {
        // (p+1)^3 устойчив; p(p+1) — один нулевой
        assert_eq!(both(&[1.0, 3.0, 3.0, 1.0]), (0, 0));
        assert_eq!(both(&[1.0, 1.0, 0.0]), (0, 1));
        assert_eq!(both(&[1.0, -3.0, 2.0]), (2, 0));
    }

    #[test]
    fn grid_control_numbers() {
        for (x0, x1, h, n) in [
            ("1", "12", "1", 11),
            ("0", "0.35", "0.1", 4),
            ("0", "0.15", "0.1", 2),
            ("0", "0.25", "0.1", 2),
            ("0", "0.45", "0.1", 4),
            ("0", "0.34999999999999999", "0.1", 3),
            ("10000", "10000.349999999999", "0.1", 3),
            ("1e15", "1000000000000007", "2.75", 3),
            ("0", "1", "5e-11", 0),
            ("1", "0", "0.1", 0),
        ] {
            assert_eq!(grid_last_index::<nr::Q>(x0, x1, h), n.min(19), "{x0} {x1} {h}");
            assert_eq!(grid_last_index::<dz::Q>(x0, x1, h), n.min(19), "{x0} {x1} {h}");
        }
    }
}
