//! Время Рауса и определителей: медиана 21 прогона, мкс; наибольший промежуток
//! между опросами отмены на самых тяжёлых входах.
//!
//! `cargo run --release --example routh_bench`. Входы — (p + 1)ⁿ со сдвигом
//! корней: без запроса точного пересчёта и с запросом.
// Время читает пример, не ядро.
#![allow(
    clippy::unwrap_used,
    clippy::print_stdout,
    clippy::disallowed_types,
    clippy::disallowed_methods
)]

use std::hint::black_box;
use std::sync::Mutex;
use std::time::Instant;

use tay4_core::cancel::Cancel;
use tay4_core::math::ldexp;
use tay4_core::pade::{PadeOrder, pade_fraction};
use tay4_core::routh::{hurwitz, hurwitz_exact, routh};
use tay4_core::{Bounded, Poly};

fn median(f: impl Fn()) -> f64 {
    let mut t: Vec<f64> = (0..21)
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    t.sort_by(f64::total_cmp);
    t[10]
}

fn lags(times: &[f64]) -> Bounded {
    let one = Bounded::from(&Poly::new(vec![1.0]).unwrap());
    times.iter().fold(one, |p, &t| p.mul(&(&Poly::new(vec![t, 1.0]).unwrap()).into()).unwrap())
}

/// (Tp + 1)…·Q₁₀(τp) + K·Q₁₀(−τp), дважды: порядок `lags + 20`.
fn delayed(count: usize) -> Bounded {
    let t: Vec<f64> = (0..count).map(|k| 0.2 + 0.07 * k as f64).collect();
    let e = [0.45, 0.86].map(|t| pade_fraction(PadeOrder::try_from(10).unwrap(), t).unwrap());
    let den = lags(&t).mul(&e[0].den.clone().into()).unwrap();
    let den = den.mul(&e[1].den.clone().into()).unwrap();
    let num = Bounded::from(e[0].num.clone()).mul(&e[1].num.clone().into()).unwrap();
    den.add(&num).unwrap()
}

/// Тот же многочлен с a₁ = 0: Δ₁ = 0, и остальные миноры считаются по одному.
fn without_second(d: &Bounded) -> Bounded {
    let mut c = d.poly().to_f64().coeffs().to_vec();
    c[1] = 0.0;
    (&Poly::new(c).unwrap()).into()
}

/// Отмена, которая никогда не наступает и помнит самый долгий промежуток, мс.
struct Gap(Mutex<(Instant, f64)>);

impl Cancel for Gap {
    fn is_cancelled(&self) -> bool {
        let mut state = self.0.lock().unwrap();
        let now = Instant::now();
        state.1 = state.1.max((now - state.0).as_secs_f64() * 1e3);
        state.0 = now;
        false
    }
}

/// Всё время счёта и самый долгий промежуток без опроса, мс.
fn gap(f: impl Fn(&Gap)) -> (f64, f64) {
    let start = Instant::now();
    let watch = Gap(Mutex::new((start, 0.0)));
    f(&watch);
    let total = start.elapsed().as_secs_f64() * 1e3;
    _ = watch.is_cancelled();
    (total, watch.0.into_inner().unwrap().1)
}

/// Коэффициенты со случайными мантиссами и порядками из [−span; span]; у
/// `even` нечётные места пусты: тогда работает цепочка Штурма.
fn wide(degree: usize, span: i32, even: bool) -> Bounded {
    let mut state = 53_u64;
    let mut next = || {
        state =
            state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        state
    };
    let c = (0..=degree).map(|k| {
        let (m, e) = (next(), next() >> 33);
        let e = (e % (2 * span as u64 + 1)) as i32 - span;
        let x = ldexp(1.0 + (m >> 12) as f64 / (1_u64 << 52) as f64, e);
        if even && k % 2 == 1 { 0.0 } else { x }
    });
    (&Poly::new(c.collect()).unwrap()).into()
}

fn main() {
    let spread: Vec<f64> = (0..10).map(|k| 0.1 * 1.5_f64.powi(k)).collect();
    println!("| Вход | Степень | Пересчёт | Раус, мкс | Δ, мкс |\n|---|---|---|---|---|");
    for (name, d) in [
        ("10 звеньев первого порядка", lags(&spread)),
        ("5 звеньев, два запаздывания", delayed(5)),
        ("20 звеньев, два запаздывания", delayed(20)),
        ("40 звеньев, два запаздывания", delayed(40)),
        ("5 звеньев, два запаздывания, a₁ = 0", without_second(&delayed(5))),
    ] {
        let r = routh(&d, &()).unwrap();
        println!(
            "| {name} | {} | {} | {:.0} | {:.0} |",
            r.degree,
            if r.recheck.is_some() { "да" } else { "нет" },
            median(|| _ = black_box(routh(black_box(&d), &()))),
            median(|| _ = black_box(hurwitz(black_box(&d), &()))),
        );
    }

    println!(
        "\n| Вход степени 60 | Раус, мс | Без опроса, мс | Δ, мс | Без опроса, мс |\n|---|---|---|---|---|"
    );
    for (name, d) in [
        ("40 звеньев, два запаздывания", delayed(40)),
        ("случайные порядки ±100", wide(60, 100, false)),
        ("чётный, порядки ±100", wide(60, 100, true)),
        ("случайные порядки ±1000", wide(60, 1000, false)),
        ("40 звеньев, два запаздывания, a₁ = 0", without_second(&delayed(40))),
    ] {
        let exact = d.poly().to_exact();
        let r = gap(|w| _ = black_box(routh(&d, w)));
        let h = gap(|w| _ = black_box(hurwitz_exact(&exact, w)));
        println!("| {name} | {:.1} | {:.2} | {:.0} | {:.2} |", r.0, r.1, h.0, h.1);
    }
}
