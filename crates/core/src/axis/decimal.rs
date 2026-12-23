//! Точная десятичная запись f64 (М-H-003). Округление — по точному двоичному
//! значению, половина — от нуля. `format!` округляет половину к чётному,
//! поэтому здесь свой счёт на длинных целых.

use core::cmp::Ordering;

use dashu_int::UBig;

use crate::math::{exponent, log10};

/// |v| = m·2^e точно; у нуля m = 0.
fn parts(v: f64) -> (UBig, i32) {
    let Some(k) = exponent(v) else { return (UBig::ZERO, 0) };
    // порядок младшего бита: у субнормальных — −1074
    let e = (k - 52).max(-1074);
    let fraction = v.to_bits() & ((1 << 52) - 1);
    let hidden = if k >= -1022 { 1 << 52 } else { 0 };
    (UBig::from(fraction | hidden), e)
}

fn pow10(k: u32) -> UBig {
    UBig::from(10_u8).pow(k as usize)
}

/// Дробь num/den, равная |v|·10^k.
fn ratio(v: f64, k: i32) -> (UBig, UBig) {
    let (mut num, e) = parts(v);
    let mut den = UBig::ONE;
    if e >= 0 {
        num <<= e.unsigned_abs() as usize;
    } else {
        den <<= e.unsigned_abs() as usize;
    }
    if k >= 0 {
        num *= pow10(k.unsigned_abs());
    } else {
        den *= pow10(k.unsigned_abs());
    }
    (num, den)
}

/// |v|·10^k, округлённое до целого; половина — вверх.
fn round_scaled(v: f64, k: i32) -> UBig {
    let (num, den) = ratio(v, k);
    ((num << 1) + &den) / (den << 1)
}

/// Наибольшее E, при котором 10^E ≤ |v|; v ≠ 0. М-H-003, п. 3.
pub(super) fn decimal_exponent(v: f64) -> i32 {
    let at_least = |e: i32| {
        let (num, den) = ratio(v, -e);
        num.cmp(&den) != Ordering::Less
    };
    // |lg v| ≤ 324, приведение точно; у края декады логарифм может ошибиться
    // на единицу, поэтому поиск идёт сверху и точно
    let mut e = log10(v.abs()).floor() as i32 + 1;
    while !at_least(e) {
        e -= 1;
    }
    e
}

/// Запись с `d` знаками после точки, половина от нуля. Минус остаётся и у
/// нуля: «-0.00» (Str в Delphi).
pub(super) fn fixed(v: f64, d: u32) -> String {
    let digits = round_scaled(v, d.cast_signed()).to_string();
    let d = d as usize;
    let digits = format!("{digits:0>width$}", width = d + 1);
    let (whole, frac) = digits.split_at(digits.len() - d);
    let sign = if v.is_sign_negative() { "-" } else { "" };
    let dot = if d > 0 { "." } else { "" };
    format!("{sign}{whole}{dot}{frac}")
}

/// Экспоненциальная запись, `p` значащих цифр, без хвостовых нулей и «+».
fn scientific(v: f64, e: i32, p: i32) -> String {
    let digits = round_scaled(v, p - 1 - e).to_string();
    // перенос разряда: 9,99…→10,0…
    let e = if digits.len() > p.unsigned_abs() as usize { e + 1 } else { e };
    let digits = digits.trim_end_matches('0');
    let (whole, frac) = digits.split_at(1);
    let sign = if v < 0.0 { "-" } else { "" };
    let dot = if frac.is_empty() { "" } else { "." };
    format!("{sign}{whole}{dot}{frac}E{e}")
}

/// Fmt из М-H-003; v и step конечны, step > 0.
pub(super) fn tick_label(v: f64, step: f64) -> String {
    if v.abs() < step * 1e-6 || v == 0.0 {
        return "0".to_owned();
    }
    // разряд шага; lg step ∈ [−324; 309], приведение точно
    let place = (log10(step) + 1e-9).floor() as i32;
    if (1e-4..1e6).contains(&v.abs()) {
        return fixed(v, (-place).max(0).unsigned_abs());
    }
    let e = decimal_exponent(v);
    scientific(v, e, (e - place + 1).clamp(4, 17))
}
