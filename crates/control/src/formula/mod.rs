//! Звено-формула, тип 21: разбор текста и значение (М-B-015;
//! FR-SCH-015…FR-SCH-017).
//!
//! Работа идёт в два шага. [`Formula::parse`] проверяет запись и переводит её в
//! список действий; значения A и B для этого не нужны. [`Formula::eval`]
//! вычисляет дробь N(p)/D(p)·e^(−τp). Поэтому ошибка записи всегда старше
//! ошибки, которая возникает при текущих A и B.

mod exact;
mod ratio;
mod syntax;
#[cfg(test)]
mod tests;

pub use ratio::FormulaValue;

use crate::value::{Letter, Scalar};
use tay4_core::poly::RBig;

/// Наибольшая длина формулы, знаков. FR-INP-026.
pub const MAX_FORMULA_LEN: usize = 400;
/// Наибольшая вложенность скобок. FR-SCH-017.
pub const MAX_DEPTH: usize = 64;
/// Наибольший показатель степени. FR-SCH-015.
pub const MAX_POWER: u32 = 1000;
/// Предел степени промежуточных многочленов 4L. М-B-015.
pub const MAX_INTERMEDIATE_DEGREE: usize = 4 * crate::MAX_ORDER;

/// Пробные значения A и B для диалога: разные величины и знаки, круглых чисел,
/// на которых формула случайно вырождается, нет. FR-SCH-017.
const PROBES: [Scalar; 5] = [
    Scalar::finite(1.5),
    Scalar::finite(2.5),
    Scalar::finite(0.3),
    Scalar::finite(40.0),
    Scalar::finite(-1.5),
];

/// Причина отказа формулы. FR-SCH-017.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FormulaReason {
    /// Формула пуста.
    Empty,
    /// Длиннее [`MAX_FORMULA_LEN`] знаков.
    TooLong,
    /// Недопустимый знак.
    BadCharacter,
    /// Лишняя закрывающая скобка.
    ExtraParenthesis,
    /// Скобка не закрыта; место — открывающая скобка.
    UnclosedParenthesis,
    /// Пропущен знак действия перед числом.
    MissingOperator,
    /// Пропущено выражение.
    MissingExpression,
    /// Неизвестное имя: допустимы p, A, B, exp.
    UnknownName,
    /// Неверная запись числа.
    BadNumber,
    /// Показатель степени — не целое число от нуля.
    BadExponent,
    /// Показатель степени больше 1000.
    ExponentTooLarge,
    /// Степень степени без скобок.
    PowerOfPower,
    /// После exp нет скобки.
    ExpWithoutParenthesis,
    /// Скобки вложены глубже [`MAX_DEPTH`].
    TooDeep,
    /// Деление на нуль.
    DivisionByZero,
    /// Число слишком велико.
    NumberTooLarge,
    /// Произведение ненулевых чисел ниже 2⁻⁹⁶⁹: при сборке это MSG-042
    /// «коэффициенты вне диапазона» (М-B-040, п. 4).
    NumberTooSmall,
    /// Степень итогового многочлена больше предела порядка.
    DegreeTooHigh,
    /// Степень промежуточного многочлена больше 240.
    IntermediateDegreeTooHigh,
    /// Степень больше предела после подстановки дроби Паде (М-B-030).
    PadeDegreeTooHigh,
    /// Аргумент exp не приводится к виду −a·p, a ≥ 0.
    BadExpArgument,
    /// Внутри exp есть другой exp.
    NestedExp,
    /// Итоговое запаздывание отрицательно.
    NegativeDelay,
    /// У слагаемых разные запаздывания.
    DelayMismatch,
}

/// Отказ формулы: причина и место.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FormulaError {
    /// Причина.
    pub reason: FormulaReason,
    /// Номер знака с единицы; за концом формулы — длина + 1. `None`, если
    /// ошибка относится ко всей формуле.
    pub position: Option<usize>,
}

impl FormulaError {
    pub(crate) fn whole(reason: FormulaReason) -> Self {
        Self { reason, position: None }
    }

    fn at(reason: FormulaReason, position: usize) -> Self {
        Self { reason, position: Some(position) }
    }
}

/// Действие в обратной польской записи; `usize` — место знака с единицы.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Number(f64),
    P,
    Letter(Letter),
    Negate,
    Add(usize),
    Sub(usize),
    Mul(usize),
    Div(usize),
    Pow(u32, usize),
    Exp(usize),
}

/// Разобранная формула. М-B-015.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    ops: Vec<Op>,
    /// Точные значения чисел в порядке записи.
    numbers: Vec<RBig>,
}

impl Formula {
    /// Разбор записи. М-B-015, FR-SCH-015.
    ///
    /// # Errors
    /// Ошибка записи — первая по тексту.
    pub fn parse(text: &str) -> Result<Self, FormulaError> {
        syntax::parse(text).map(|(ops, numbers)| Self { ops, numbers })
    }

    /// Дробь N(p)/D(p)·e^(−τp) при данных A и B. М-B-015.
    ///
    /// # Errors
    /// Ошибка вычисления: деление на нуль, запаздывание, степень, диапазон.
    pub fn eval(&self, a: Scalar, b: Scalar) -> Result<FormulaValue, FormulaError> {
        ratio::eval(&self.ops, a, b)
    }

    /// Запаздывание τ точно, по десятичным записям чисел и букв. М-F-012.
    ///
    /// Имеет смысл, только если [`Formula::eval`] при тех же A и B не отказала.
    /// `None` — точного значения нет: аргумент exp сводится к −a·p лишь через
    /// степени выше восьмой.
    #[must_use]
    pub fn exact_delay(&self, a: Scalar, b: Scalar) -> Option<RBig> {
        exact::delay(&self.ops, &self.numbers, &a.exact(), &b.exact())
    }

    /// Встречается ли буква в формуле.
    #[must_use]
    pub fn uses(&self, letter: Letter) -> bool {
        self.ops.contains(&Op::Letter(letter))
    }

    /// Можно ли принять формулу в диалоге: формула, неверная только при текущих
    /// A и B, принимается. FR-SCH-017.
    ///
    /// Если при текущих A и B формула не считается, пробуются пять значений
    /// каждой буквы во всех сочетаниях: верна хоть одна проба — формула годна.
    ///
    /// # Errors
    /// Ошибка при **текущих** A и B, если не верна ни одна проба.
    pub fn check(&self, a: Scalar, b: Scalar) -> Result<(), FormulaError> {
        let Err(refusal) = self.eval(a, b) else { return Ok(()) };
        // буквы, которой в формуле нет, перебирать незачем
        let probes = |l: Letter| &PROBES[..if self.uses(l) { PROBES.len() } else { 1 }];
        let (first, second) = (probes(Letter::A), probes(Letter::B));
        let any = (self.uses(Letter::A) || self.uses(Letter::B))
            && first.iter().any(|&a| second.iter().any(|&b| self.eval(a, b).is_ok()));
        if any { Ok(()) } else { Err(refusal) }
    }

    /// Буквы A и B в тексте формулы, даже если она записана неверно.
    /// М-V-005, шаг 4. Прописных A и B в `p`, `exp` и числах не бывает.
    pub fn letters_in(text: &str) -> impl Iterator<Item = Letter> + '_ {
        text.chars().filter_map(|c| match c {
            'A' => Some(Letter::A),
            'B' => Some(Letter::B),
            _ => None,
        })
    }
}
