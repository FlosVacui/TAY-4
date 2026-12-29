//! Переходная и весовая по корням для дробей из стандартного ввода — для сверки
//! `crates/core/scripts/response_check.py`.
//!
//! Строка: число коэффициентов числителя и они сами, то же для знаменателя,
//! затем моменты времени. Вместо числа коэффициентов — ноль и число множителей,
//! дальше сами множители: порядок 60 одним многочленом в f64 точно не записать.
//! Ответ — строка JSON.
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::io::BufRead as _;

use tay4_core::response::{Estimate, RootResponse};
use tay4_core::{Bounded, Poly};

fn main() {
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let mut s = line.split_whitespace().map(|x| x.parse::<f64>().unwrap());
        let mut poly = || {
            let mut next = || s.next().unwrap();
            let one = |n: f64, next: &mut dyn FnMut() -> f64| {
                Bounded::from(&Poly::new((0..n as usize).map(|_| next()).collect()).unwrap())
            };
            let n = next();
            if n > 0.0 {
                return one(n, &mut next);
            }
            let parts: Vec<Bounded> = (0..next() as usize)
                .map(|_| {
                    let n = next();
                    one(n, &mut next)
                })
                .collect();
            Bounded::product(&parts.iter().collect::<Vec<_>>()).unwrap()
        };
        let (num, den) = (poly(), poly());
        let r = match RootResponse::new(&num, &den, &()) {
            Ok(r) => r,
            Err(e) => {
                println!("{{\"error\": \"{e}\"}}");
                continue;
            }
        };
        let show = |x: Estimate| format!("[{:e}, {:e}]", x.value, x.error);
        let nodes: Vec<String> = s
            .map(|t| match (r.step(t), r.weight(t)) {
                (Ok(h), Ok(w)) => format!("[{}, {}]", show(h), show(w)),
                _ => "null".into(),
            })
            .collect();
        println!(
            "{{\"nodes\": [{}], \"settles\": {}}}",
            nodes.join(", "),
            r.final_value().is_some()
        );
    }
}
