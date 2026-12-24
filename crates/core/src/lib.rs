//! Численное ядро ТАУ-4: числа, многочлены, дробь Паде, сплайны, деления осей,
//! частотные характеристики, гармоническая линеаризация, переходная по корням.
//!
//! Ядро ничего не знает о схеме CONTROL: звенья, буквы и сборка системы живут
//! в `tay4-control`. Границы и правила — `docs/adr/ADR-0002.md`, формулы —
//! `docs/math/`: каждая публичная функция ссылается на свой блок М-x.
//!
//! # Одинаковые биты
//! Результат обязан совпадать до бита на всех ОС и в WASM (NFR-ACC-002):
//! - вся арифметика — IEEE 754 binary64, без FMA;
//! - элементарные функции — только из [`math`], не из ОС;
//! - порядок действий задан кодом и не зависит от числа потоков.

pub mod axis;
pub mod cancel;
pub mod complex;
pub mod dd;
pub mod error;
pub mod freq;
pub mod grid;
pub mod harmonic;
pub mod math;
pub mod nonlin;
pub mod ode;
pub mod pade;
pub mod poly;
pub mod quality;
pub mod response;
pub mod roots;
pub mod routh;
pub mod spline;
pub mod tf;

/// Закрывает типажи ядра от внешних реализаций: новый метод не сломает чужой код.
mod sealed {
    pub trait Sealed {}
    impl Sealed for f64 {}
    impl Sealed for crate::dd::Dd {}
    impl Sealed for dashu_ratio::RBig {}
}

pub use complex::{Complex, ComplexDd};
pub use dd::Dd;
pub use error::{Error, Result};
pub use poly::{Bounded, Poly};
pub use tf::Tf;

/// Единица округления f64: u = 2⁻⁵³ (`b_scheme.md`, раздел 2).
pub const U: f64 = f64::EPSILON / 2.0;
/// Единица double-double для допусков: 2⁻¹⁰⁴ = 4u² (`tolerances.md`, раздел 2).
/// Берётся с множителем накопления; одна операция ошибается до 5u² ([`Dd`]).
pub const U_DD: f64 = f64::EPSILON * f64::EPSILON;
/// Порог неотличимости суммы от нуля: ε₀ = 2⁻⁴⁹ (М-B-003).
pub const EPS_ZERO: f64 = 8.0 * f64::EPSILON;
/// Малое абсолютное число: η = 10⁻¹⁰ (`b_scheme.md`, раздел 2).
pub const ETA: f64 = 1e-10;

#[cfg(test)]
mod tests {
    #[test]
    fn constants_are_powers_of_two() {
        assert_eq!(super::U, 1.0 / 9_007_199_254_740_992.0);
        assert_eq!(super::U_DD, crate::math::ldexp(1.0, -104));
        assert_eq!(super::EPS_ZERO, crate::math::ldexp(1.0, -49));
    }
}
