//! Автоколебания систем из стандартного ввода — для сверки
//! `crates/core/scripts/harmonic_check.py`.
//!
//! Система — одна строка чисел через пробел: тип N, число параметров,
//! параметры; наибольшая частота; числитель и знаменатель. Сторона — число
//! слагаемых, у каждого запаздывание, число множителей, у множителя число
//! коэффициентов и сами коэффициенты по убыванию степеней. Ответ — строка JSON.
#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::disallowed_types)]

use std::fmt::Write as _;
use std::io::BufRead as _;
use std::time::Instant;

use tay4_core::freq::{Channel, Term};
use tay4_core::harmonic::{Describing, cycles, filtering, stability};
use tay4_core::nonlin::{MAX_PARAMS, Nonlinearity};
use tay4_core::{Bounded, Poly};

/// У стольких решений считаются устойчивость и искажение.
const DETAILS: usize = 12;

struct Numbers<'a>(core::str::SplitWhitespace<'a>);

impl Numbers<'_> {
    fn next(&mut self) -> f64 {
        self.0.next().unwrap().parse().unwrap()
    }

    fn count(&mut self) -> usize {
        self.next() as usize
    }

    fn side(&mut self) -> Vec<Term> {
        let terms = self.count();
        (0..terms)
            .map(|_| {
                let tau = self.next();
                let factors = self.count();
                let factor = |s: &mut Self| {
                    let n = s.count();
                    let c = (0..n).map(|_| s.next()).collect();
                    Bounded::from(&Poly::new(c).unwrap())
                };
                Term::new((0..factors).map(|_| factor(self)).collect(), tau.into()).unwrap()
            })
            .collect()
    }
}

fn number(x: f64) -> String {
    if x.is_finite() { format!("{x:e}") } else { "1e999".into() }
}

fn main() {
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let mut s = Numbers(line.split_whitespace());
        let kind = s.next() as u8;
        let mut p = [0.0; MAX_PARAMS];
        let n = s.count();
        (0..n).for_each(|i| p[i] = s.next());
        let up_to = s.next();
        let (num, den) = (s.side(), s.side());
        let law = Nonlinearity::new(kind, p).unwrap();
        let channel = Channel::new(&num, &den).unwrap();
        let Some(n) = Describing::new(&law) else {
            println!("{{\"none\": true}}");
            continue;
        };
        let start = Instant::now();
        let r = cycles(&channel, &n, up_to, &()).unwrap();
        let ms = start.elapsed().as_secs_f64() * 1e3;
        let mut out = String::from("{\"found\": [");
        for (i, c) in r.found.iter().enumerate() {
            let sep = if i == 0 { "" } else { ", " };
            let v = [c.amplitude, c.amplitude_error, c.omega, c.omega_error, c.gain.re, c.gain.im];
            write!(out, "{sep}[{}]", v.map(number).join(", ")).unwrap();
        }
        // устойчивость и искажение первых решений: Stable, Unstable, Undetermined
        out.push_str("], \"details\": [");
        for (i, c) in r.found.iter().enumerate().take(DETAILS) {
            let sep = if i == 0 { "" } else { ", " };
            let s = stability(&channel, &n, &r, i, &()).unwrap();
            let geometric = s.geometric.map_or("null".into(), |g| g.to_string());
            let f = filtering(&channel, &n, c).map_or(f64::NAN, |f| f.distortion);
            let f = if f.is_finite() { number(f) } else { "null".into() };
            write!(out, "{sep}[\"{:?}\", {geometric}, {f}]", s.verdict).unwrap();
        }
        out.push_str("], \"regions\": [");
        for (i, c) in r.unresolved.iter().enumerate() {
            let sep = if i == 0 { "" } else { ", " };
            let v = [c.omega.0, c.omega.1, c.amplitude.0, c.amplitude.1].map(number);
            write!(out, "{sep}[{}, \"{:?}\"]", v.join(", "), c.cause).unwrap();
        }
        let (from, to) = r.checked;
        println!("{out}], \"checked\": [{}, {}], \"ms\": {ms:.3}}}", number(from), number(to));
    }
}
