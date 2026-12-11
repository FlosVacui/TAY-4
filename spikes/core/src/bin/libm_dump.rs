//! Аргументы и значения функций крейта `libm` (и для сравнения — функций
//! ОС через std) для замера ULP против mpmath (п. 3, scripts/libm_ulp.py).
//!
//! Использование: libm_dump <каталог> [множитель числа точек, по умолчанию 1]
//! Для каждой функции пишется `<имя>.bin`: u32 число аргументов k, u64 число
//! точек n, затем n записей по k+2 f64 (аргументы, libm, std), little-endian.

use core_spike::SplitMix;
use core_spike::dd::{ldexp, two_prod};
use std::io::Write;

type Gen = fn(&mut SplitMix, usize) -> Vec<f64>;

/// Случайное конечное число с любым показателем (включая субнормальные).
fn any_finite(g: &mut SplitMix) -> f64 {
    loop {
        let x = f64::from_bits(g.next_u64());
        if x.is_finite() && x != 0.0 {
            return x;
        }
    }
}

fn log_uniform(g: &mut SplitMix, e0: f64, e1: f64) -> f64 {
    let e = g.range(e0, e1);
    let m = 1.0 + g.unit();
    let s = if g.next_u64() & 1 == 0 { 1.0 } else { -1.0 };
    s * m * libm::exp2(e.floor()) // exp2 от целого — точная степень двойки
}

const PI2_HI: f64 = 1.5707963267948966; // π/2
const PI2_LO: f64 = 6.123233995736766e-17;

fn args_trig(g: &mut SplitMix, n: usize) -> Vec<f64> {
    let mut v = Vec::with_capacity(n + 32);
    let q = n / 4;
    for _ in 0..q {
        v.push(g.range(-2.0 * core::f64::consts::PI, 2.0 * core::f64::consts::PI));
    }
    for _ in 0..q {
        v.push(log_uniform(g, -30.0, 20.0));
    }
    for _ in 0..q {
        v.push(any_finite(g));
    }
    // около kπ/2: ближайшее f64 к k·π/2 и соседи
    for i in 0..(n - 3 * q) {
        let k = (g.next_u64() % 2_000_000) as f64 + 1.0;
        let (p, e) = two_prod(k, PI2_HI);
        let x = p + (e + k * PI2_LO);
        let off = (i % 5) as i64 - 2;
        v.push(f64::from_bits((x.to_bits() as i64 + off) as u64));
    }
    // известные трудные аргументы
    v.extend_from_slice(&[
        ldexp(6381956970095103.0, 797),
        ldexp(5261692873635770.0, 499),
        ldexp(8513237236467601.0, 1),
        f64::MAX,
        -f64::MAX,
        f64::MIN_POSITIVE,
        f64::from_bits(1),
        1e22,
        1e300,
        355.0,
        103_993.0,
    ]);
    v
}

fn args_exp(g: &mut SplitMix, n: usize) -> Vec<f64> {
    let mut v = Vec::with_capacity(n + 32);
    let a = n * 4 / 10;
    let b = n * 3 / 10;
    for _ in 0..a {
        v.push(g.range(-745.2, 709.8));
    }
    for _ in 0..b {
        v.push(log_uniform(g, -60.0, 3.0));
    }
    for _ in 0..(n - a - b) {
        v.push(g.range(-1.0, 1.0));
    }
    v.extend_from_slice(&[709.782712893384, 709.7827128933841, -708.3964185322641, -745.1332191019411, -745.1332191019412, -744.44007192138122, 1e-300, -1e-300, 0.5, 1.0, 2.0]);
    v
}

fn args_log(g: &mut SplitMix, n: usize) -> Vec<f64> {
    let mut v = Vec::with_capacity(n + 16);
    let a = n * 3 / 10;
    let b = n * 3 / 10;
    let c = n * 2 / 10;
    for _ in 0..a {
        v.push(any_finite(g).abs());
    }
    for _ in 0..b {
        v.push(g.range(0.5, 2.0));
    }
    for _ in 0..c {
        let k = (g.next_u64() % 200_001) as i64 - 100_000;
        v.push(1.0 + (k as f64) * ldexp(1.0, -52));
    }
    for _ in 0..(n - a - b - c) {
        v.push(log_uniform(g, -1000.0, 1000.0).abs());
    }
    v.extend_from_slice(&[f64::MIN_POSITIVE, f64::from_bits(1), f64::MAX, 1.0, 2.0, 10.0, 0.9999999999999999, 1.0000000000000002]);
    v
}

fn args_atan2(g: &mut SplitMix, n: usize) -> Vec<f64> {
    let mut v = Vec::with_capacity(2 * n + 16);
    let a = n * 4 / 10;
    let b = n * 3 / 10;
    for _ in 0..a {
        v.push(any_finite(g));
        v.push(any_finite(g));
    }
    for _ in 0..b {
        v.push(g.range(-10.0, 10.0));
        v.push(g.range(-10.0, 10.0));
    }
    for _ in 0..(n - a - b) {
        let x = g.range(-10.0, 10.0);
        let k = (g.next_u64() % 121) as i32 - 60;
        let s = if g.next_u64() & 1 == 0 { 1.0 } else { -1.0 };
        v.push(s * x.abs() * ldexp(1.0 + g.unit(), k));
        v.push(x);
    }
    v.extend_from_slice(&[1.0, 1.0, -1.0, -1.0, 1e-300, 1e300, 1e300, 1e-300, 0.0, -1.0, -0.0, -1.0]);
    v
}

fn args_sqrt(g: &mut SplitMix, n: usize) -> Vec<f64> {
    let mut v = Vec::with_capacity(n);
    for _ in 0..n / 2 {
        v.push(any_finite(g).abs());
    }
    for _ in 0..(n - n / 2) {
        v.push(g.range(0.0, 4.0));
    }
    v
}

fn args_pow10(g: &mut SplitMix, n: usize) -> Vec<f64> {
    (0..n).map(|_| g.range(-12.0, 12.0)).collect()
}

fn args_hypot(g: &mut SplitMix, n: usize) -> Vec<f64> {
    let mut v = Vec::with_capacity(2 * n);
    for i in 0..n {
        if i % 2 == 0 {
            v.push(g.range(-100.0, 100.0));
            v.push(g.range(-100.0, 100.0));
        } else {
            v.push(any_finite(g));
            v.push(any_finite(g));
        }
    }
    v
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(args.get(1).expect("каталог"));
    let mult: f64 = args.get(2).map(|s| s.parse().unwrap()).unwrap_or(1.0);
    std::fs::create_dir_all(&dir).unwrap();
    let m = |k: usize| ((k as f64) * mult) as usize;
    // (имя, число аргументов, генератор, число точек, libm, std)
    type F1 = fn(f64) -> f64;
    type F2 = fn(f64, f64) -> f64;
    enum F {
        One(F1, F1),
        Two(F2, F2),
    }
    let funcs: Vec<(&str, Gen, usize, F)> = vec![
        ("sin", args_trig, m(1_000_000), F::One(libm::sin, f64::sin)),
        ("cos", args_trig, m(1_000_000), F::One(libm::cos, f64::cos)),
        ("exp", args_exp, m(1_000_000), F::One(libm::exp, f64::exp)),
        ("ln", args_log, m(1_000_000), F::One(libm::log, f64::ln)),
        ("atan2", args_atan2, m(1_000_000), F::Two(libm::atan2, f64::atan2)),
        ("sqrt", args_sqrt, m(1_000_000), F::One(libm::sqrt, f64::sqrt)),
        ("log10", args_log, m(200_000), F::One(libm::log10, f64::log10)),
        ("pow10", args_pow10, m(200_000), F::One(|x| libm::pow(10.0, x), |x| 10f64.powf(x))),
        ("tan", args_trig, m(200_000), F::One(libm::tan, f64::tan)),
        ("hypot", args_hypot, m(200_000), F::Two(libm::hypot, f64::hypot)),
    ];
    for (i, (name, gen_fn, n, f)) in funcs.into_iter().enumerate() {
        let mut g = SplitMix(0x11B0 + i as u64);
        let a = gen_fn(&mut g, n);
        let k = match f {
            F::One(..) => 1,
            F::Two(..) => 2,
        };
        let cnt = a.len() / k;
        let mut buf = Vec::with_capacity(16 + cnt * (k + 2) * 8);
        buf.extend_from_slice(&(k as u32).to_le_bytes());
        buf.extend_from_slice(&(cnt as u64).to_le_bytes());
        let mut diff = 0usize;
        for j in 0..cnt {
            let (r1, r2) = match f {
                F::One(l, s) => (l(a[j]), s(a[j])),
                F::Two(l, s) => (l(a[2 * j], a[2 * j + 1]), s(a[2 * j], a[2 * j + 1])),
            };
            for t in 0..k {
                buf.extend_from_slice(&a[k * j + t].to_le_bytes());
            }
            buf.extend_from_slice(&r1.to_le_bytes());
            buf.extend_from_slice(&r2.to_le_bytes());
            if r1.to_bits() != r2.to_bits() {
                diff += 1;
            }
        }
        let mut file = std::fs::File::create(dir.join(format!("{name}.bin"))).unwrap();
        file.write_all(&buf).unwrap();
        println!("{name} {cnt} точек, libm ≠ std в {diff}");
    }
}
