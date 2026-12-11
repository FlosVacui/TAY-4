//! П. 4: double-double. TwoProd Деккера против mul_add; своя реализация
//! против twofloat и xprec (биты, точность — через scripts/ddcheck_ref.py —
//! и скорость); цена Горнера порядка 60 на 801 частоте.
//!
//! ddcheck <файл значений для сверки с mpmath>

use core_spike::SplitMix;
use core_spike::dd::{DD, ldexp, two_prod, two_prod_scaled};
use core_spike::horner::{PreparedPoly, horner_jw_dd};
use std::io::Write;
use std::time::Instant;
use twofloat::TwoFloat;
use xprec::Df64;

trait Ddn: Copy {
    fn of(x: f64) -> Self;
    fn add(self, o: Self) -> Self;
    fn sub(self, o: Self) -> Self;
    fn mul(self, o: Self) -> Self;
    fn parts(self) -> (f64, f64);
}

impl Ddn for DD {
    fn of(x: f64) -> Self {
        DD::new(x)
    }
    fn add(self, o: Self) -> Self {
        DD::add(self, o)
    }
    fn sub(self, o: Self) -> Self {
        DD::sub(self, o)
    }
    fn mul(self, o: Self) -> Self {
        DD::mul(self, o)
    }
    fn parts(self) -> (f64, f64) {
        (self.hi, self.lo)
    }
}

impl Ddn for TwoFloat {
    fn of(x: f64) -> Self {
        TwoFloat::from(x)
    }
    fn add(self, o: Self) -> Self {
        self + o
    }
    fn sub(self, o: Self) -> Self {
        self - o
    }
    fn mul(self, o: Self) -> Self {
        self * o
    }
    fn parts(self) -> (f64, f64) {
        (self.hi(), self.lo())
    }
}

impl Ddn for Df64 {
    fn of(x: f64) -> Self {
        Df64::new(x)
    }
    fn add(self, o: Self) -> Self {
        self + o
    }
    fn sub(self, o: Self) -> Self {
        self - o
    }
    fn mul(self, o: Self) -> Self {
        self * o
    }
    fn parts(self) -> (f64, f64) {
        (self.hi(), self.lo())
    }
}

/// Комплексный Горнер в jω без масштаба (значения до 1e120 — в диапазоне).
fn horner<T: Ddn>(c: &[T], w: f64) -> (T, T) {
    let wd = T::of(w);
    let mut re = c[0];
    let mut im = T::of(0.0);
    for &ck in &c[1..] {
        let nr = ck.sub(wd.mul(im));
        let ni = wd.mul(re);
        re = nr;
        im = ni;
    }
    (re, im)
}

fn binom60<T: Ddn>() -> Vec<T> {
    // (p+1)^60: биномиальные коэффициенты точны в double-double (< 2^106)
    let mut c: Vec<u128> = vec![1];
    for _ in 0..60 {
        let mut n = vec![1u128; c.len() + 1];
        for i in 1..c.len() {
            n[i] = c[i - 1] + c[i];
        }
        c = n;
    }
    c.iter()
        .map(|&v| {
            let hi = v as f64;
            let lo = (v as i128 - hi as i128) as f64;
            T::of(hi).add(T::of(lo))
        })
        .collect()
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

fn bench<F: FnMut() -> f64>(mut f: F) -> f64 {
    let mut s = f();
    let mut t = vec![];
    for _ in 0..20 {
        let a = Instant::now();
        s += f();
        t.push(a.elapsed().as_secs_f64() * 1e3);
    }
    std::hint::black_box(s);
    median(t)
}

fn main() {
    let out_path = std::env::args().nth(1).expect("файл значений");
    // 1. TwoProd против mul_add
    let mut g = SplitMix(0xDEC);
    let n = 10_000_000;
    let (mut eq, mut ne, mut eq_s, mut ne_s, mut skipped) = (0u64, 0u64, 0u64, 0u64, 0u64);
    for i in 0..n {
        let ea = (g.next_u64() % 1200) as i32 - 600;
        let eb = (g.next_u64() % 1200) as i32 - 600;
        let a = g.range(-2.0, 2.0) * ldexp(1.0, ea / 2);
        let b = g.range(-2.0, 2.0) * ldexp(1.0, eb / 2);
        let p = a * b;
        let fma = a.mul_add(b, -p);
        if i % 2 == 0 {
            let (_, e) = two_prod(a, b);
            if e.to_bits() == fma.to_bits() || (e == 0.0 && fma == 0.0) { eq += 1 } else { ne += 1 }
        }
        match two_prod_scaled(a, b) {
            Ok((p2, e2)) => {
                if p2 == p && (e2.to_bits() == fma.to_bits() || (e2 == 0.0 && fma == 0.0)) { eq_s += 1 } else { ne_s += 1 }
            }
            Err(_) => skipped += 1,
        }
    }
    println!("twoprod_vs_mul_add equal {eq} differ {ne}");
    println!("twoprod_scaled_vs_mul_add equal {eq_s} differ {ne_s} refused(MSG-042) {skipped}");

    // 2. Горнер (p+1)^60 на 801 частоте тремя реализациями
    let om: Vec<f64> = (0..=800).map(|i| libm::pow(10.0, -2.0 + 0.005 * i as f64)).collect();
    let c_own: Vec<DD> = binom60();
    let c_tf: Vec<TwoFloat> = binom60();
    let c_xp: Vec<Df64> = binom60();
    let pp = PreparedPoly::new(&c_own);
    let mut f = std::fs::File::create(&out_path).unwrap();
    let (mut same_tf, mut same_xp) = (0, 0);
    for &w in &om {
        let (a, b) = horner(&c_own, w);
        let (c, d) = horner(&c_tf, w);
        let (e, h) = horner(&c_xp, w);
        let (ar, ai) = (a.parts(), b.parts());
        let (cr, ci) = (c.parts(), d.parts());
        let (er, ei) = (e.parts(), h.parts());
        if (ar, ai) == (cr, ci) {
            same_tf += 1;
        }
        if (ar, ai) == (er, ei) {
            same_xp += 1;
        }
        // спецификационный путь М-B-006: Горнер с отдельным порядком
        let z = horner_jw_dd(&pp, w);
        writeln!(
            f,
            "{:e} {:e} {:e} {:e} {:e} {:e} {:e} {:e} {:e} {:e} {:e} {:e} {:e} {:e} {:e} {:e} {:e} {}",
            w, ar.0, ar.1, ai.0, ai.1, cr.0, cr.1, ci.0, ci.1, er.0, er.1, ei.0, ei.1,
            z.m.re.hi, z.m.re.lo, z.m.im.hi, z.m.im.lo, z.e
        )
        .unwrap();
    }
    println!("horner60_bits_equal own=twofloat {same_tf}/801 own=xprec {same_xp}/801");
    let t_own = bench(|| om.iter().map(|&w| horner(&c_own, w).0.parts().0).sum());
    let t_tf = bench(|| om.iter().map(|&w| horner(&c_tf, w).0.parts().0).sum());
    let t_xp = bench(|| om.iter().map(|&w| horner(&c_xp, w).0.parts().0).sum());
    let c_f: Vec<f64> = c_own.iter().map(|x| x.hi + x.lo).collect();
    let t_f = bench(|| {
        om.iter()
            .map(|&w| {
                let (mut re, mut im) = (c_f[0], 0.0);
                for &ck in &c_f[1..] {
                    let nr = ck - w * im;
                    im = w * re;
                    re = nr;
                }
                re
            })
            .sum()
    });
    println!("horner60x801_ms own {t_own:.4} twofloat {t_tf:.4} xprec {t_xp:.4} f64 {t_f:.4}");

    // 3. Пропускная способность умножения double-double (10^6 операций)
    let xs: Vec<f64> = (0..1000).map(|_| g.range(0.5, 2.0)).collect();
    let mul_own = bench(|| { let mut a = DD::new(1.0); for _ in 0..1000 { for &x in &xs { a = a.mul(DD::new(x)); a = a.mul(DD::new(1.0 / x)); } } a.hi });
    let mul_tf = bench(|| { let mut a = TwoFloat::from(1.0); for _ in 0..1000 { for &x in &xs { a = a * TwoFloat::from(x); a = a * TwoFloat::from(1.0 / x); } } a.hi() });
    let mul_xp = bench(|| { let mut a = Df64::new(1.0); for _ in 0..1000 { for &x in &xs { a = a * Df64::new(x); a = a * Df64::new(1.0 / x); } } a.hi() });
    println!("dd_mul_2e6_ms own {mul_own:.3} twofloat {mul_tf:.3} xprec {mul_xp:.3}");
    println!("fma_target_feature {}", cfg!(target_feature = "fma"));
}
