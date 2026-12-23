//! «Параметры счёта» и режим расчёта (FR-PRC-001; `b_scheme.md`, раздел 5).
//!
//! Они живут до выхода из программы: ни в файл варианта, ни в настройки не
//! пишутся (`variant-v3.md`, раздел 2).

use tay4_core::pade::PadeOrder;

use crate::linear::Opening;
use crate::value::{NumberText, Scalar};

/// Режим расчёта. `b_scheme.md`, раздел 5.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Основной: точное запаздывание, причуды 1.1 исправлены.
    #[default]
    Main,
    /// Совместимость 1.1: методы 1.1 без её причуд.
    Compat11,
}

impl Mode {
    /// Порядки Паде, доступные в режиме. ОМ-B-2, М-B-052.
    #[must_use]
    pub fn pade_orders(self) -> &'static [PadeOrder] {
        match self {
            Self::Main => &PadeOrder::ALL,
            Self::Compat11 => &[PadeOrder::P2, PadeOrder::P4],
        }
    }
}

/// Список «Шаг счёта кривых». FR-PRC-001.
pub const STEPS: [&str; 5] = ["0.1", "0.05", "0.025", "0.01", "0.005"];

/// «Параметры счёта» сеанса и точки размыкания. FR-PRC-001, FR-SCH-003.
///
/// Точка размыкания у Найквиста и у ЛАЧХ своя.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalcParams {
    mode: Mode,
    pade: PadeOrder,
    step: usize,
    digits: u8,
    /// Точка размыкания критерия Найквиста.
    pub nyquist_opening: Opening,
    /// Точка размыкания ЛАЧХ и ЛФЧХ.
    pub bode_opening: Opening,
}

impl Default for CalcParams {
    /// Основной режим, Паде 4, шаг 0.01, 6 знаков, размыкание в h.
    fn default() -> Self {
        Self {
            mode: Mode::Main,
            pade: PadeOrder::P4,
            step: 3,
            digits: 6,
            nyquist_opening: Opening::H,
            bode_opening: Opening::H,
        }
    }
}

impl CalcParams {
    /// Режим расчёта.
    #[must_use]
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Порядок дроби Паде.
    #[must_use]
    pub fn pade(&self) -> PadeOrder {
        self.pade
    }

    /// Шаг счёта кривых S — точная десятичная дробь. М-F-002.
    #[must_use]
    pub fn step(&self) -> Scalar {
        STEPS
            .get(self.step)
            .and_then(|t| NumberText::parse(t).ok())
            .map_or(Scalar::ZERO, |n| n.number())
    }

    /// Число десятичных знаков в таблицах, 4…8.
    #[must_use]
    pub fn digits(&self) -> u8 {
        self.digits
    }

    /// Смена режима. Порядок Паде, которого в режиме нет, заменяется порядком
    /// по умолчанию 4.
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        if !mode.pade_orders().contains(&self.pade) {
            self.pade = PadeOrder::P4;
        }
    }

    /// Порядок Паде; `false` и прежнее значение, если в режиме такого нет.
    pub fn set_pade(&mut self, pade: PadeOrder) -> bool {
        let ok = self.mode.pade_orders().contains(&pade);
        if ok {
            self.pade = pade;
        }
        ok
    }

    /// Шаг по тексту из [`STEPS`]; `false` и прежнее значение, если его там нет.
    pub fn set_step(&mut self, text: &str) -> bool {
        let found = STEPS.iter().position(|&t| t == text);
        self.step = found.unwrap_or(self.step);
        found.is_some()
    }

    /// Число знаков; `false` и прежнее значение вне 4…8.
    pub fn set_digits(&mut self, digits: u8) -> bool {
        let ok = (4..=8).contains(&digits);
        if ok {
            self.digits = digits;
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_limits() {
        let mut p = CalcParams::default();
        assert_eq!((p.mode(), p.pade(), p.digits()), (Mode::Main, PadeOrder::P4, 6));
        assert_eq!(p.step().value(), 0.01);
        assert_eq!((p.nyquist_opening, p.bode_opening), (Opening::H, Opening::H));
        for d in 0..=20 {
            assert_eq!(p.set_digits(d), (4..=8).contains(&d));
        }
        assert_eq!(p.digits(), 8);
        for t in STEPS {
            assert!(p.set_step(t));
            assert_eq!(p.step(), NumberText::parse(t).unwrap().number());
        }
        assert!(!p.set_step("0.02"));
        assert_eq!(p.step().value(), 0.005);
    }

    #[test]
    fn pade_orders_by_mode() {
        let mut p = CalcParams::default();
        assert!(PadeOrder::ALL.into_iter().all(|o| p.set_pade(o)));
        assert_eq!(p.pade(), PadeOrder::P10);
        p.set_mode(Mode::Compat11);
        assert_eq!((p.mode(), p.pade()), (Mode::Compat11, PadeOrder::P4));
        assert!(!p.set_pade(PadeOrder::P6));
        assert_eq!(p.pade(), PadeOrder::P4);
        assert!(p.set_pade(PadeOrder::P2));
        p.set_mode(Mode::Main);
        assert_eq!(p.pade(), PadeOrder::P2);
    }
}
