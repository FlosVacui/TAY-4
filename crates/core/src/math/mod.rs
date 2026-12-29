//! Элементарные функции с одинаковыми битами на всех ОС (ADR-0002, правило 1).
//!
//! Единственное место ядра, где можно вызывать функции `libm`. `f64::sin`,
//! `powf`, `mul_add` и другие неточно заданные функции запрещены `clippy.toml`:
//! их биты зависят от ОС (отчёт 2.3, раздел 4).
//!
//! Точность (замер против mpmath — `docs/reports/5.1-core.md`): ошибка каждой
//! функции меньше 1 ULP, кроме [`pow`] при |y| > 2³¹. [`atan2`] своя, через double-double, потому что у
//! `libm` она ошибается на 1,4 ULP.
//!
//! `sqrt`, `abs`, `floor`, `trunc`, `round_ties_even` IEEE 754 задаёт точно —
//! их берут прямо у f64. `f64::max` и `min` при нулях разного знака вправе
//! вернуть любой из них: результат, где важен знак нуля, через них не считать.

// Здесь и только здесь снят запрет clippy.toml.
#![allow(clippy::disallowed_methods)]

mod atan;

pub use atan::{atan, atan2};

/// ln 10.
pub const LN_10: f64 = core::f64::consts::LN_10;
/// lg 2.
pub const LOG10_2: f64 = core::f64::consts::LOG10_2;

/// Синус; аргумент в радианах.
#[inline]
#[must_use]
pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}

/// Косинус; аргумент в радианах.
#[inline]
#[must_use]
pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}

/// Тангенс; аргумент в радианах.
#[inline]
#[must_use]
pub fn tan(x: f64) -> f64 {
    libm::tan(x)
}

/// Экспонента.
#[inline]
#[must_use]
pub fn exp(x: f64) -> f64 {
    libm::exp(x)
}

/// e^x − 1 без потери цифр при малых x.
#[inline]
#[must_use]
pub fn expm1(x: f64) -> f64 {
    libm::expm1(x)
}

/// Натуральный логарифм.
#[inline]
#[must_use]
pub fn ln(x: f64) -> f64 {
    libm::log(x)
}

/// ln(1 + x) без потери цифр при малых x.
#[inline]
#[must_use]
pub fn log1p(x: f64) -> f64 {
    libm::log1p(x)
}

/// Десятичный логарифм.
#[inline]
#[must_use]
pub fn log10(x: f64) -> f64 {
    libm::log10(x)
}

/// Степень `x^y`.
///
/// При |y| ≤ 2³¹ ошибка меньше 1 ULP. При |y| > 2³¹ это не так: результат конечен
/// и не ноль только у x рядом с единицей, и `libm` ошибается не больше чем на
/// 1 + |y·ln x| ULP — до сотен ULP, худший замер 643. Обе границы — замер, а не
/// доказательство. Таких показателей в формулах ТАУ-4 нет.
#[inline]
#[must_use]
pub fn pow(x: f64, y: f64) -> f64 {
    libm::pow(x, y)
}

/// Гипотенуза √(x² + y²) без лишнего переполнения.
#[inline]
#[must_use]
pub fn hypot(x: f64, y: f64) -> f64 {
    libm::hypot(x, y)
}

/// `10^x`. При целом x — ближайшее f64 к степени десяти: край декады
/// логарифмической оси не должен зависеть от последнего бита (М-H-015).
#[must_use]
pub fn exp10(x: f64) -> f64 {
    if x == x.trunc() && x.abs() < 400.0 {
        // приведение точно: x целый и меньше 400
        return pow10i(x as i32);
    }
    libm::pow(10.0, x)
}

/// `10^k`, округлённое до ближайшего f64; за краем диапазона — 0 или ∞.
#[must_use]
pub fn pow10i(k: i32) -> f64 {
    decimal(1, k)
}

/// `m·10^k`, округлённое до ближайшего f64. Разбор десятичной записи в Rust
/// округляет верно и не зависит от ОС.
pub(crate) fn decimal(m: u32, k: i32) -> f64 {
    format!("{m}e{k}").parse().unwrap_or(f64::NAN)
}

/// Двоичный порядок k: |x| = m·2^k, 1 ≤ m < 2. У 0, NaN и ∞ порядка нет.
#[inline]
#[must_use]
pub fn exponent(x: f64) -> Option<i32> {
    let bits = x.to_bits();
    // 11 бит порядка помещаются в i32 всегда
    let e = ((bits >> 52) & 0x7FF) as i32;
    match e {
        0x7FF => None,
        0 => {
            let m = bits & ((1 << 52) - 1);
            // субнормальное: значение m·2⁻¹⁰⁷⁴
            (m != 0).then(|| 63 - m.leading_zeros() as i32 - 1074)
        }
        _ => Some(e - 1023),
    }
}

/// `x·2^k` с одним округлением; точно, если результат нормальный.
#[inline]
#[must_use]
pub fn ldexp(x: f64, k: i32) -> f64 {
    if (-1022..=1023).contains(&k) {
        // 2^k нормальна, умножение округляет один раз
        x * f64::from_bits(((k + 1023) as u64) << 52)
    } else {
        libm::scalbn(x, k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponent_of_edge_values() {
        assert_eq!(exponent(1.0), Some(0));
        assert_eq!(exponent(-0.75), Some(-1));
        assert_eq!(exponent(f64::MAX), Some(1023));
        assert_eq!(exponent(f64::MIN_POSITIVE), Some(-1022));
        assert_eq!(exponent(f64::MIN_POSITIVE / 2.0), Some(-1023));
        assert_eq!(exponent(f64::from_bits(1)), Some(-1074));
        assert_eq!(exponent(f64::from_bits(3)), Some(-1073));
        for x in [0.0, -0.0, f64::NAN, f64::INFINITY] {
            assert_eq!(exponent(x), None);
        }
    }

    #[test]
    fn ldexp_edges() {
        assert_eq!(ldexp(3.0, 4), 48.0);
        assert_eq!(ldexp(1.0, 1023), f64::from_bits(0x7FE0_0000_0000_0000));
        assert_eq!(ldexp(1.0, 1024), f64::INFINITY);
        assert_eq!(ldexp(1.0, -1022), f64::MIN_POSITIVE);
        assert_eq!(ldexp(1.0, -1074), f64::from_bits(1));
        assert_eq!(ldexp(f64::from_bits(1), 1074 + 1023), ldexp(1.0, 1023));
        // одно округление: 0,75·2⁻¹⁰⁷⁴ → 2⁻¹⁰⁷⁴; половина — к чётному
        assert_eq!(ldexp(0.75, -1074), f64::from_bits(1));
        assert_eq!(ldexp(0.5, -1074), 0.0);
        assert_eq!(ldexp(1.5, -1074), f64::from_bits(2));
    }

    #[test]
    fn powers_of_ten_are_exact() {
        assert_eq!(exp10(3.0), 1000.0);
        assert_eq!(exp10(22.0), 1e22);
        assert_eq!(exp10(-1.0), 0.1);
        assert_eq!(exp10(-5.0), 1e-5);
        assert_eq!(exp10(308.0), 1e308);
        assert_eq!(exp10(309.0), f64::INFINITY);
        assert_eq!(exp10(-324.0), 0.0);
        assert_eq!(exp10(1e9), f64::INFINITY);
        assert_eq!(exp10(-1e9), 0.0);
        assert!(exp10(f64::NAN).is_nan());
        assert!((exp10(0.5) / 3.162_277_660_168_379_5 - 1.0).abs() < 3e-16);
        for k in -300..=300 {
            assert_eq!(log10(pow10i(k)).round(), f64::from(k));
        }
    }

    #[test]
    fn elementary_functions_reference_points() {
        // mpmath, 30 знаков; допуск 1 ULP.
        let near = |y: f64, r: f64| assert!((y - r).abs() <= r.abs() * f64::EPSILON, "{y} {r}");
        near(sin(1.0), 0.841_470_984_807_896_5);
        near(cos(1.0), 0.540_302_305_868_139_7);
        near(tan(1.0), 1.557_407_724_654_902_2);
        near(exp(1.0), core::f64::consts::E);
        near(expm1(1e-3), 1.000_500_166_708_341_7e-3);
        assert_eq!(expm1(-1e-18), -1e-18);
        near(ln(10.0), LN_10);
        near(log1p(1e-3), 9.995_003_330_835_332e-4);
        assert_eq!(log1p(-1e-18), -1e-18);
        near(log10(2.0), LOG10_2);
        near(pow(2.0, 0.5), core::f64::consts::SQRT_2);
        near(hypot(3e200, 4e200), 5e200);
    }
}
