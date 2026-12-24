//! Корни многочленов и пересечения оси со стандартного ввода — для сверки с
//! оракулом. Числа f64 записаны битами в hex.
//!
//! - `main|compat a₀.hi,a₀.lo,a₁.hi,… M₀,M₁,…` — корни. Ответ: состояние, на
//!   каждый корень `re,im,r,s,μ,метка`, на каждую группу `g:re,im,E,r,μ`.
//! - `locus P Q K₀,K₁,…` — пересечения оси корнями P + K·Q. Ответ: на событие
//!   `K,re,im,r,направление,до,после,дальше_устойчива`, на неопределённое —
//!   `?:узел,узел`.
//!
//! Вызывают `roots_check.py` и `crossings_check.py`.
#![allow(clippy::unwrap_used, clippy::panic, clippy::print_stdout)]

use tay4_core::poly::RBig;
use tay4_core::roots::locus::locus;
use tay4_core::roots::{compat, find};
use tay4_core::{Bounded, Dd, Error, Poly};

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

/// P + K·Q в точных дробях, один раз округлённые до double-double.
fn crossings(p: &str, q: &str, values: &str) -> String {
    let exact = |s: &str| Poly::<RBig>::from_f64(&floats(s)).unwrap();
    let (p, q) = (exact(p), exact(q));
    let system = |k: f64| -> Result<Bounded, Error> {
        Ok(p.add(&q.mul(&Poly::<RBig>::from_f64(&[k])?)?)?.to_dd()?.into())
    };
    let l = locus(&floats(values), system, find, &()).unwrap();
    let c = l.crossings(system, find, &()).unwrap();
    let event = |c: &tay4_core::roots::locus::Crossing| {
        let bits = hex([c.value, c.root.z.re, c.root.z.im, c.root.radius]);
        let (before, after, stable) = (c.before, c.after, u8::from(c.stabilizes()));
        format!("{bits},{:?},{},{},{stable}", c.direction, before.right, after.right)
    };
    let unresolved = c.unresolved.iter().map(|(a, b)| format!("?:{a},{b}"));
    c.events.iter().map(event).chain(unresolved).collect::<Vec<_>>().join(" ")
}

fn main() {
    for line in std::io::stdin().lines() {
        let line = line.unwrap();
        match line.split(' ').collect::<Vec<_>>()[..] {
            ["locus", p, q, values] => println!("{}", crossings(p, q, values)),
            [mode, a, m] => println!("{}", roots(mode, a, m)),
            _ => panic!("строка входа: {line}"),
        }
    }
}
