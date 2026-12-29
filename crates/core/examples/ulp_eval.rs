//! Считает функцию `math` в заданных точках для замера ошибки в ULP.
//!
//! `ulp_eval <функция> <вход> <выход>`: вход — f64 little-endian подряд (у
//! функций двух переменных — парами), выход — значения. Точки готовит и
//! сравнивает с mpmath `crates/core/scripts/ulp_check.py`.
// Файлы читает пример, не ядро.
#![allow(clippy::unwrap_used, clippy::panic, clippy::disallowed_methods)]

use std::{env, fs};

use tay4_core::math;

fn main() {
    let args: Vec<String> = env::args().collect();
    let [_, name, input, output] = args.as_slice() else {
        panic!("нужны функция, вход и выход")
    };
    let bytes = fs::read(input).unwrap();
    let x: Vec<f64> = bytes.as_chunks().0.iter().map(|&b| f64::from_le_bytes(b)).collect();
    let one = |f: fn(f64) -> f64| x.iter().map(|&x| f(x)).collect::<Vec<_>>();
    let two = |f: fn(f64, f64) -> f64| x.as_chunks().0.iter().map(|&[a, b]| f(a, b)).collect();
    let y: Vec<f64> = match name.as_str() {
        "sin" => one(math::sin),
        "cos" => one(math::cos),
        "tan" => one(math::tan),
        "exp" => one(math::exp),
        "expm1" => one(math::expm1),
        "ln" => one(math::ln),
        "log1p" => one(math::log1p),
        "log10" => one(math::log10),
        "exp10" => one(math::exp10),
        "atan" => one(math::atan),
        "atan2" => two(math::atan2),
        "hypot" => two(math::hypot),
        "pow" => two(math::pow),
        _ => panic!("нет функции {name}"),
    };
    fs::write(output, y.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()).unwrap();
}
