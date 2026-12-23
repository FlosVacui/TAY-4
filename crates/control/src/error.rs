//! Отказы сборки. Каждый несёт номер сообщения каталога (MSG-…) и причину;
//! текст и язык выбирает интерфейс (ADR-0002, правило 3).

use core::fmt;

use crate::MAX_ORDER;
use crate::formula::FormulaError;
use crate::linear::Channel;
use crate::scheme::{FORMULA_TYPE, Position};

/// Причина отказа MSG-011. М-B-034, М-B-060.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LoopReason {
    /// Характеристический многочлен D тождественно нулевой.
    ZeroCharacteristic,
    /// 1 + K = 0, но D не тождественный ноль: понижается только его степень.
    DegenerateLoop,
    /// 1 + K = 0 в сборке «звенья»: D не строится и не проверялся.
    DegenerateLoopLinks,
    /// N включена, |K| > η и τ_G = 0: мгновенную петлю через N не разрешить.
    NonlinearLoop,
}

/// Причина отказа MSG-042. М-B-040, п. 4 и 7.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RangeReason {
    /// «Коэффициенты вне диапазона»: произведение ненулевых чисел ниже 2⁻⁹⁶⁹.
    TooSmall,
    /// «Переполнение».
    Overflow,
}

impl From<tay4_core::Error> for RangeReason {
    fn from(e: tay4_core::Error) -> Self {
        // Остальные отказы ядра при сборке — это тоже нечисловой результат.
        if e == tay4_core::Error::RangeLow { Self::TooSmall } else { Self::Overflow }
    }
}

/// Неверный элемент схемы: по нему интерфейс находит поле ввода.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BadElement {
    /// Позиция.
    pub position: Position,
    /// Выбранный тип.
    pub kind: u8,
    /// Номер параметра с нуля, как в [`crate::Variant::set_param`]. `None` —
    /// один параметр не назвать: тип не подходит позиции (усиление в W) или
    /// ошибка в тексте формулы.
    pub param: Option<usize>,
}

/// Отказ сборки системы. `b_scheme.md`, раздел 3.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BuildError {
    /// MSG-007: звенья заданы неверно. Порядок — W, R, H, G, N, f, g, v, z.
    BadElements(Vec<BadElement>),
    /// MSG-008: запаздывание в R; параметр — τ.
    DelayInR(BadElement),
    /// MSG-009: порядок системы больше предела [`MAX_ORDER`].
    OrderTooHigh {
        /// Порядок системы N_c.
        order: usize,
    },
    /// MSG-010: порядок системы равен нулю. Защита: раньше срабатывает MSG-007.
    ZeroOrder,
    /// MSG-011: недопустимое сочетание коэффициентов R и G.
    DirectLoop(LoopReason),
    /// MSG-012: неверная формула звена.
    Formula {
        /// Позиция звена.
        link: Position,
        /// Причина и место.
        error: FormulaError,
    },
    /// MSG-013: числитель канала тождественно нулевой.
    ZeroNumerator(Channel),
    /// MSG-042: коэффициенты не помещаются в диапазон точного счёта.
    Range {
        /// Звено, если отказ возник в его коэффициентах; `None` — при сборке.
        link: Option<BadElement>,
        /// Причина.
        reason: RangeReason,
    },
}

impl BuildError {
    /// Номер сообщения в каталоге (`output-shell.md`).
    #[must_use]
    pub const fn message(&self) -> &'static str {
        match self {
            Self::BadElements(_) => "MSG-007",
            Self::DelayInR(_) => "MSG-008",
            Self::OrderTooHigh { .. } => "MSG-009",
            Self::ZeroOrder => "MSG-010",
            Self::DirectLoop(_) => "MSG-011",
            Self::Formula { .. } => "MSG-012",
            Self::ZeroNumerator(_) => "MSG-013",
            Self::Range { .. } => "MSG-042",
        }
    }

    /// Предел порядка для текста MSG-009. М-B-032.
    #[must_use]
    pub const fn order_limit() -> usize {
        MAX_ORDER
    }

    /// Отказ диапазона при сборке, без привязки к звену.
    pub(crate) fn assembly(e: tay4_core::Error) -> Self {
        Self::Range { link: None, reason: e.into() }
    }

    /// Элементы, которые надо исправить. У отказов о системе в целом
    /// (MSG-009…MSG-011, MSG-013) список пуст.
    #[must_use]
    pub fn elements(&self) -> Vec<BadElement> {
        match self {
            Self::BadElements(list) => list.clone(),
            Self::DelayInR(e) | Self::Range { link: Some(e), .. } => vec![*e],
            Self::Formula { link, .. } => {
                vec![BadElement { position: *link, kind: FORMULA_TYPE, param: None }]
            }
            _ => Vec::new(),
        }
    }

    /// Отказ диапазона в коэффициентах звена.
    pub(crate) fn link(link: BadElement, e: tay4_core::Error) -> Self {
        Self::Range { link: Some(link), reason: e.into() }
    }
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl core::error::Error for BuildError {}

/// Результат сборки.
pub type Result<T> = core::result::Result<T, BuildError>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::Formula;
    use crate::linear::Opening;

    #[test]
    fn every_refusal_has_its_message() {
        let formula = Formula::parse("").unwrap_err();
        let w = BadElement { position: Position::W, kind: 3, param: Some(1) };
        let text = BadElement { position: Position::W, kind: 21, param: None };
        let all = [
            (BuildError::BadElements(vec![w, text]), "MSG-007"),
            (BuildError::DelayInR(w), "MSG-008"),
            (BuildError::OrderTooHigh { order: 61 }, "MSG-009"),
            (BuildError::ZeroOrder, "MSG-010"),
            (BuildError::DirectLoop(LoopReason::NonlinearLoop), "MSG-011"),
            (BuildError::Formula { link: Position::W, error: formula }, "MSG-012"),
            (BuildError::ZeroNumerator(Channel::Open(Opening::H)), "MSG-013"),
            (BuildError::assembly(tay4_core::Error::RangeLow), "MSG-042"),
        ];
        for (e, msg) in all {
            assert_eq!(e.message(), msg);
            assert_eq!(e.to_string(), msg);
        }
        assert_eq!(BuildError::order_limit(), 60);
        let e = BuildError::link(w, tay4_core::Error::RangeHigh);
        assert_eq!(e.elements(), [w]);
        assert_eq!(BuildError::DelayInR(w).elements(), [w]);
        assert_eq!(BuildError::BadElements(vec![w, text]).elements(), [w, text]);
        assert_eq!(BuildError::Formula { link: Position::W, error: formula }.elements(), [text]);
        assert!(BuildError::ZeroOrder.elements().is_empty());
        assert_eq!(e, BuildError::Range { link: Some(w), reason: RangeReason::Overflow });
    }
}
