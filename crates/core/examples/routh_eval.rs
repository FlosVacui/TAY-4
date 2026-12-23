//! Считает Раус, Гурвиц и узлы сеток по входам из файла.
//!
//! `routh_eval <вход>`; f64 записаны битами в hex, строки входа:
//! - `routh D` — пара (R₊, R₀) и строка первого запроса точного пересчёта;
//! - `minors D_hi D_lo` — определители: знак, мантисса двумя словами, порядок;
//! - `axis R₊ R₀ группы` — близость к оси; группа — Re c, μ, r, s через `:`;
//! - `grid от до шаг последний` — число узлов и сами узлы.
//!
//! Входы готовит и ответы проверяет `crates/core/scripts/routh_check.py`.
// Файл читает пример, не ядро.
#![allow(clippy::unwrap_used, clippy::panic, clippy::disallowed_methods, clippy::print_stdout)]

use std::fmt::Write;
use std::{env, fs};

use tay4_core::grid::{Grid, GridNumber};
use tay4_core::routh::{RootCount, RootGroup, axis_proximity, hurwitz, routh};
use tay4_core::{Bounded, Complex, Dd, Poly};

fn floats(text: &str) -> Vec<f64> {
    text.split(',').map(|w| f64::from_bits(u64::from_str_radix(w, 16).unwrap())).collect()
}

fn answer(line: &str) -> String {
    let fields: Vec<&str> = line.split(' ').collect();
    match fields[..] {
        ["routh", d] => {
            let d = Poly::new(floats(d)).unwrap();
            match routh(&(&d).into(), &()) {
                Ok(r) => {
                    let row = r.recheck.map_or(-1, |x| x.row as i64);
                    format!("{} {} {row}", r.count.right, r.count.axis)
                }
                Err(e) => e.to_string(),
            }
        }
        ["minors", hi, lo] => {
            let words = floats(hi).into_iter().zip(floats(lo));
            let d = Poly::new(words.map(|(a, b)| Dd::from_sum(a, b)).collect()).unwrap();
            let h = hurwitz(&Bounded::from(d), &()).unwrap();
            let mut out = String::from("m");
            for m in h.minors() {
                let (x, k) = m.parts();
                write!(out, " {:016x},{:016x},{k}", x.hi().to_bits(), x.lo().to_bits()).unwrap();
            }
            out
        }
        ["axis", right, axis, ref groups @ ..] => {
            let count = RootCount { right: right.parse().unwrap(), axis: axis.parse().unwrap() };
            let group = |text: &&str| {
                let v: Vec<&str> = text.split(':').collect();
                RootGroup {
                    center: Complex::new(floats(v[0])[0], 0.0),
                    multiplicity: v[1].parse().unwrap(),
                    radius: floats(v[2])[0],
                    noise: floats(v[3])[0],
                }
            };
            let groups: Vec<RootGroup> = groups.iter().map(group).collect();
            let p = axis_proximity(count, |level| (level == 0).then(|| groups.clone()));
            format!("{} {}", u8::from(p.is_near()), p.roots)
        }
        ["grid", from, to, step, last] => {
            let n = |s: &str| s.parse::<GridNumber>().unwrap();
            let g = Grid::by_step(&n(from), &n(to), &n(step), last.parse().unwrap());
            let nodes = g.nodes().unwrap();
            nodes.iter().fold(g.last().to_string(), |mut out, x| {
                write!(out, " {:016x}", x.to_bits()).unwrap();
                out
            })
        }
        _ => panic!("непонятная строка: {line}"),
    }
}

fn main() {
    let path = env::args().nth(1).unwrap();
    for line in fs::read_to_string(path).unwrap().lines() {
        println!("{}", answer(line));
    }
}
