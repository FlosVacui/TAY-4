//! Корни многочленов со стандартного ввода — для сверки с оракулом.
//!
//! Строка входа: `режим a₀.hi,a₀.lo,a₁.hi,… M₀,M₁,…`, режим — `main` или
//! `compat`, f64 записаны битами в hex. Строка ответа: состояние и на каждый
//! корень `re,im,r,s,μ,метка`. Вызывает `crates/core/scripts/roots_check.py`.
#![allow(clippy::unwrap_used, clippy::panic, clippy::print_stdout)]

use tay4_core::roots::{compat, find};
use tay4_core::{Bounded, Dd, Poly};

fn floats(s: &str) -> Vec<f64> {
    s.split(',').map(|w| f64::from_bits(u64::from_str_radix(w, 16).unwrap())).collect()
}

fn main() {
    for line in std::io::stdin().lines() {
        let line = line.unwrap();
        let [mode, a, m] = line.split(' ').collect::<Vec<_>>()[..] else {
            panic!("строка входа: {line}")
        };
        let a = floats(a).chunks(2).map(|w| Dd::from_sum(w[0], w[1])).collect();
        let p = Bounded::new(Poly::new(a).unwrap(), Poly::new(floats(m)).unwrap()).unwrap();
        let answer = if mode == "compat" { compat::find(&p) } else { find(&p) };
        match answer {
            Ok(r) => {
                print!("{:?}", r.status());
                for x in r.as_slice() {
                    let bits = [x.z.re, x.z.im, x.radius, x.sensitivity].map(f64::to_bits);
                    let [re, im, r, s] = bits;
                    let mark = u8::from(x.doubtful);
                    print!(" {re:016x},{im:016x},{r:016x},{s:016x},{},{mark}", x.multiplicity);
                }
                println!();
            }
            Err(e) => println!("{e}"),
        }
    }
}
