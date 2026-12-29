//! Отказы процесса: номер сообщения каталога и причина (`f_process.md`,
//! раздел 8; FR-PRC-018).

use core::fmt;

use tay4_core::Error;

use crate::error::BuildError;
use crate::random::TooManySteps;

/// Почему счёт остановился раньше конца окна. FR-PRC-018, М-G-009.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Halt {
    /// «Ресурс шагов»: больше 10⁷ внутренних шагов, в том числе до старта.
    /// М-F-013.
    StepBudget,
    /// «Исчерпана память истории» или журнала событий. М-F-010.
    Memory,
    /// «Точность шага». М-F-013.
    StepAccuracy,
    /// «Событие»: момент переключения не найти, или переключения неразличимы.
    /// М-F-016.
    Event,
    /// «Слишком много переключений»: больше предела `max_switches` — полмиллиона на
    /// окно и на вариант поиска минимума. М-F-016.
    Switches,
    /// «Скользящий режим»: переключения идут на одном пороге, а время стоит. У
    /// закона нет гистерезиса (тип 6, квантователь), и дальше основной режим не
    /// продвинется. Процесс можно посчитать в режиме 1.1: его шаг постоянен. Этот
    /// совет обязан быть в сообщении. М-F-016.
    Sliding,
    /// «Неустойчивость шага РК4» — до старта, только режим 1.1. М-F-011.
    Rk4Unstable,
    /// «Неконечное состояние».
    NotFinite,
    /// «Переполнение»: решение или интеграл больше наибольшего f64. Так
    /// кончается расходящийся процесс.
    Overflow,
}

/// Отказ процесса.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum ProcessError {
    /// Система не собралась: MSG-007…MSG-012, MSG-042.
    Build(BuildError),
    /// MSG-014: запаздывание не помещается в историю. В окнах «Анализ» та же
    /// причина — MSG-051 внутри MSG-048. М-F-010, М-F-012.
    DelayTooLong,
    /// MSG-072: режим 1.1, N включена, K ≠ 0, а запаздывание G не больше
    /// половины шага. М-F-012.
    DelayBelowStep,
    /// MSG-065, «ресурс шагов»: у воздействия слишком много фронтов. М-F-007.
    TooManyEdges(TooManySteps),
    /// MSG-050: окно пусто, начинается до нуля или в нём нет интервалов.
    /// М-F-002.
    Interval,
    /// MSG-065: счёт остановлен. Готовая часть кривой остаётся.
    Halted {
        /// Причина.
        halt: Halt,
        /// Время последней принятой точки, с. До старта — ноль.
        at: f64,
    },
    /// Прервано пользователем: можно продолжить. Сообщения нет.
    Cancelled,
    /// Вариант изменился: продолжать нечего, нужен новый расчёт. М-F-019.
    OtherVariant,
    /// Вызов не согласован с процессом: длина начального состояния, повторный
    /// запуск после отказа. Это ошибка программы — MSG-067.
    Misuse,
}

impl ProcessError {
    /// Номер сообщения каталога (`output-shell.md`); `None` — сообщения нет.
    #[must_use]
    pub const fn message(&self) -> Option<&'static str> {
        Some(match self {
            Self::Build(e) => e.message(),
            Self::DelayTooLong => "MSG-014",
            Self::DelayBelowStep => "MSG-072",
            Self::TooManyEdges(_) | Self::Halted { .. } => "MSG-065",
            Self::Interval => "MSG-050",
            Self::Misuse => "MSG-067",
            Self::Cancelled | Self::OtherVariant => return None,
        })
    }

    /// Причина остановки счёта; `None` — счёт не начинался или прерван.
    #[must_use]
    pub const fn halt(&self) -> Option<Halt> {
        match self {
            Self::Halted { halt, .. } => Some(*halt),
            Self::TooManyEdges(_) => Some(Halt::StepBudget),
            _ => None,
        }
    }

    /// Отказ ядра в момент `at`.
    pub(crate) fn core(e: Error, at: f64) -> Self {
        let halt = match e {
            Error::Cancelled => return Self::Cancelled,
            Error::DelayTooLong => return Self::DelayTooLong,
            Error::StepBudget => Halt::StepBudget,
            Error::HistoryMemory => Halt::Memory,
            Error::StepAccuracy => Halt::StepAccuracy,
            Error::EventFailure => Halt::Event,
            Error::SwitchBudget => Halt::Switches,
            Error::Sliding => Halt::Sliding,
            Error::Rk4Unstable => Halt::Rk4Unstable,
            Error::RangeHigh | Error::RangeLow => Halt::Overflow,
            Error::NotFinite => Halt::NotFinite,
            // Длины, сетка, область определения: до них дело не доходит, если
            // система собрана верно.
            _ => return Self::Misuse,
        };
        Self::Halted { halt, at }
    }
}

impl From<BuildError> for ProcessError {
    fn from(e: BuildError) -> Self {
        Self::Build(e)
    }
}

impl From<TooManySteps> for ProcessError {
    fn from(e: TooManySteps) -> Self {
        Self::TooManyEdges(e)
    }
}

impl fmt::Display for ProcessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message().unwrap_or("—"))
    }
}

impl core::error::Error for ProcessError {}

/// Результат процесса.
pub type Result<T> = core::result::Result<T, ProcessError>;
