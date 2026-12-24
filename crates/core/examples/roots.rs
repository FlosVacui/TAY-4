//! Корни многочленов со стандартного ввода — для сверки с оракулом. Числа f64 записаны битами в hex.
//!
//! - `main|compat a₀.hi,a₀.lo,a₁.hi,… M₀,M₁,…` — корни. Ответ: состояние, на
//!   каждый корень `re,im,r,s,μ,метка`, на каждую группу `g:re,im,E,r,μ`.
//!
//! Вызывает `roots_check.py`.
#![allow(clippy::unwrap_used, clippy::panic, clippy::print_stdout)]

use tay4_core::roots::{compat, find};
use tay4_core::{Bounded, Dd, Poly};

fn floats(s: &str) -> Vec<f64> {
    s.split(',').map(|w| f64::from_bits(u64::from_str_radix(w, 16).unwrap())).collect()
}

fn hex(v: impl IntoIterator<Item = f64>) -> String {
    v.into_iter().map(|x| format!("{:016x}", x.to_bits())).collect::<Vec<_>>().join(",")
}

fn roots(mode: &str, a: &str, m: &str) -> String {
    let a = floats(a).chunks(2).map(|w| Dd::from_sum(w[0], w[1])).collect();
    let p = Bounded::new(Poly::new(a).unwrap(), Poly::new(floats(m)).unwrap()).unwrap();
    match if mode == "compat" { compat::find(&p, &()) } else { find(&p, &()) } {
        Ok(r) => {
            let mut out = vec![format!("{:?}", r.status())];
            out.extend(r.as_slice().iter().map(|x| {
                let bits = hex([x.z.re, x.z.im, x.radius, x.sensitivity]);
                format!("{bits},{},{}", x.multiplicity, u8::from(x.doubtful))
            }));
            out.extend(r.groups().iter().map(|g| {
                let bits = hex([g.center.re, g.center.im, g.center_error, g.radius]);
                format!("g:{bits},{}", g.multiplicity)
            }));
            out.join(" ")
        }
        Err(e) => e.to_string(),
    }
}

fn main() {
    for line in std::io::stdin().lines() {
        let line = line.unwrap();
        match line.split(' ').collect::<Vec<_>>()[..] {
            [mode, a, m] => println!("{}", roots(mode, a, m)),
            _ => panic!("строка входа: {line}"),
        }
    }
}
