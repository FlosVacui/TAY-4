//! Ошибки ядра. Ядро не паникует на входных данных (ADR-0002, правило 3):
//! каждая причина отказа — вариант [`Error`] с постоянным кодом, а текст
//! сообщения и его язык выбирает интерфейс.

use core::fmt;

/// Причина отказа.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Error {
    /// На входе NaN или бесконечность.
    NotFinite,
    /// Произведение ненулевых чисел ниже границы точного счёта 2⁻⁹⁶⁹
    /// (М-B-040, п. 4; в CONTROL — MSG-042, «коэффициенты вне диапазона»).
    RangeLow,
    /// Переполнение (М-B-040, п. 7; в CONTROL — MSG-042, «переполнение»).
    RangeHigh,
    /// Деление на ноль.
    DivisionByZero,
    /// У многочлена нет ни одного коэффициента.
    EmptyPolynomial,
    /// Длины связанных массивов не согласованы.
    LengthMismatch,
    /// Порядок дроби Паде не из ряда 2, 4, 6, 8, 10 (М-B-021).
    PadeOrder,
    /// Дробь Паде строится только при положительном запаздывании.
    Delay,
    /// Узлы сплайна не возрастают строго, их меньше двух или размер таблицы
    /// вне допустимых пределов (М-H-016).
    SplineNodes,
    /// Аргумент вне области определения.
    OutOfDomain,
    /// Шаг делений оси не положителен.
    AxisStep,
    /// Размах оси так мал рядом с её значениями, что соседние деления
    /// в f64 не различаются (М-H-002).
    AxisTooNarrow,
    /// Степень многочлена больше предела [`crate::poly::MAX_DEGREE`].
    DegreeTooHigh,
    /// Счёт прекращён по просьбе вызывающего ([`crate::cancel::Cancel`]).
    Cancelled,
    /// Числитель выбранного канала тождественно нулевой (М-E-001; в CONTROL —
    /// MSG-013).
    ZeroChannel,
    /// Текст — не десятичное число по грамматике М-V-001 (узлы сетки, М-D-001).
    DecimalSyntax,
    /// Все коэффициенты многочлена неотличимы от нуля: D ≡ 0 (М-D-003; в
    /// CONTROL — MSG-011).
    ZeroPolynomial,
    /// Нарушен инвариант счёта корней (М-D-008, шаг 6): ошибка реализации.
    RootCountInvariant,
    /// Степень больше предела поиска корней
    /// [`crate::roots::MAX_ROOT_DEGREE`].
    RootDegree,
    /// Точность не достигается: шагом больше наименьшего (М-F-013, «точность шага»)
    /// или суммой по корням в этот момент (М-K-083).
    StepAccuracy,
    /// Исчерпан предел внутренних шагов (М-F-013, «ресурс шагов»).
    StepBudget,
    /// История запаздывания не помещается в отведённую память
    /// (М-F-010, «исчерпана память истории»).
    HistoryMemory,
    /// Переключение не найти или не различить (М-F-016, «событие»).
    EventFailure,
    /// Шаг РК4 раскачивает устойчивую моду (М-F-011, «неустойчивость шага РК4»).
    Rk4Unstable,
    /// Запаздывание длиннее кольца истории (М-F-010, М-F-012; в CONTROL — MSG-014).
    DelayTooLong,
    /// Времена выдачи не возрастают, лежат до текущего времени или не
    /// согласованы с постоянным шагом (М-F-002, М-F-019).
    TimeGrid,
    /// Скольжение: переключения сгущаются на одном пороге, время почти не
    /// движется (М-F-016, «скользящий режим»).
    Sliding,
    /// Переключений больше предела на окно (М-F-016, «слишком много переключений»).
    SwitchBudget,
}

impl Error {
    /// Постоянный код ошибки. Коды не переиспользуются и не меняются.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::NotFinite => "CORE-001",
            Self::RangeLow => "CORE-002",
            Self::RangeHigh => "CORE-003",
            Self::DivisionByZero => "CORE-004",
            Self::EmptyPolynomial => "CORE-005",
            Self::LengthMismatch => "CORE-006",
            Self::PadeOrder => "CORE-007",
            Self::Delay => "CORE-008",
            Self::SplineNodes => "CORE-009",
            Self::OutOfDomain => "CORE-010",
            Self::AxisStep => "CORE-011",
            Self::AxisTooNarrow => "CORE-012",
            Self::DegreeTooHigh => "CORE-013",
            Self::Cancelled => "CORE-014",
            Self::ZeroChannel => "CORE-050",
            Self::DecimalSyntax => "CORE-030",
            Self::ZeroPolynomial => "CORE-031",
            Self::RootCountInvariant => "CORE-032",
            Self::RootDegree => "CORE-040",
            Self::StepAccuracy => "CORE-060",
            Self::StepBudget => "CORE-061",
            Self::HistoryMemory => "CORE-062",
            Self::EventFailure => "CORE-063",
            Self::Rk4Unstable => "CORE-064",
            Self::DelayTooLong => "CORE-065",
            Self::TimeGrid => "CORE-066",
            Self::Sliding => "CORE-067",
            Self::SwitchBudget => "CORE-068",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl core::error::Error for Error {}

/// Результат функций ядра.
pub type Result<T> = core::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique_and_printed() {
        let all = [
            Error::NotFinite,
            Error::RangeLow,
            Error::RangeHigh,
            Error::DivisionByZero,
            Error::EmptyPolynomial,
            Error::LengthMismatch,
            Error::PadeOrder,
            Error::Delay,
            Error::SplineNodes,
            Error::OutOfDomain,
            Error::AxisStep,
            Error::AxisTooNarrow,
            Error::DegreeTooHigh,
            Error::Cancelled,
        ];
        for (i, e) in all.iter().enumerate() {
            assert_eq!(e.code(), format!("CORE-{:03}", i + 1));
            assert_eq!(e.to_string(), e.code());
        }
        assert_eq!(Error::RootDegree.code(), "CORE-040");
        // частотные характеристики: CORE-050…059
        assert_eq!(Error::ZeroChannel.to_string(), "CORE-050");
    }

    #[test]
    fn routh_codes_start_at_30() {
        let all = [Error::DecimalSyntax, Error::ZeroPolynomial, Error::RootCountInvariant];
        for (i, e) in all.iter().enumerate() {
            assert_eq!(e.code(), format!("CORE-{:03}", i + 30));
        }
    }

    #[test]
    fn ode_codes_have_their_own_range() {
        let all = [
            Error::StepAccuracy,
            Error::StepBudget,
            Error::HistoryMemory,
            Error::EventFailure,
            Error::Rk4Unstable,
            Error::DelayTooLong,
            Error::TimeGrid,
            Error::Sliding,
            Error::SwitchBudget,
        ];
        for (i, e) in all.iter().enumerate() {
            assert_eq!(e.code(), format!("CORE-{:03}", i + 60));
        }
    }
}
