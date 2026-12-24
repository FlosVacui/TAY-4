//! Отказы модели и таблиц — сообщениями каталога. Нужны программам без окна:
//! командной строке и модулю Python (ADR-0004, раздел 7).

use tay4_control::files::{FileError, Loss, Warning};
use tay4_control::process::{Halt, ProcessError};
use tay4_control::tables::TableError;
use tay4_control::{BuildError, FormulaError};

use crate::problem::{MsgCode, Problem, ReasonCode, Severity, from_core};
use crate::{system, variant};

/// Отказ сборки системы. `b_scheme.md`, раздел 3.
#[must_use]
pub fn build(error: &BuildError) -> Problem {
    system::from_build(error)
}

/// Отказ разбора формулы: причина и место знака. М-B-015.
#[must_use]
pub fn formula(error: &FormulaError) -> Problem {
    system::formula_field(error)
}

/// Файл варианта отвергнут: причина и место. `variant-v3.md`, раздел 7.
#[must_use]
pub fn file(error: &FileError) -> Problem {
    variant::from_file(error)
}

/// Предупреждение чтения варианта.
#[must_use]
pub fn file_warning(warning: &Warning) -> Problem {
    variant::warning(warning)
}

/// Что не войдёт в файл старого формата. `variant-v3.md`, раздел 10.2.
#[must_use]
pub fn file_loss(loss: &Loss) -> Problem {
    variant::loss(loss)
}

/// Отказ или остановка процесса. FR-PRC-018, М-F-013. У остановки в
/// подстановке `t` — время последней принятой точки.
#[must_use]
pub fn process(error: &ProcessError) -> Problem {
    let halted = |halt| Problem::new(MsgCode::M065).because(halt_reason(halt));
    match error {
        ProcessError::Build(e) => build(e),
        ProcessError::DelayTooLong => Problem::new(MsgCode::M014),
        ProcessError::DelayBelowStep => Problem::new(MsgCode::M072),
        ProcessError::TooManyEdges(_) => halted(Halt::StepBudget),
        ProcessError::Interval => Problem::new(MsgCode::M050),
        ProcessError::Halted { halt, at } => {
            halted(*halt).arg("t", crate::problem::ArgValue::Number(*at))
        }
        ProcessError::Cancelled => interrupted(),
        // OtherVariant, Misuse и новое — ошибки вызывающего кода
        _ => Problem::internal(),
    }
}

/// Счёт прерван пользователем.
#[must_use]
pub fn interrupted() -> Problem {
    Problem::new(MsgCode::M034).because(ReasonCode::Interrupted).severity(Severity::Info)
}

/// Таблица не построена.
#[must_use]
pub fn table(error: &TableError) -> Problem {
    match error {
        TableError::Build(e) => build(e),
        TableError::Core(e) => from_core(*e),
        TableError::Process(e) => process(e),
        TableError::RootsNotSeparated => {
            Problem::new(MsgCode::M034).because(ReasonCode::NoConvergence)
        }
        _ => Problem::internal(),
    }
}

fn halt_reason(halt: Halt) -> ReasonCode {
    match halt {
        Halt::StepBudget => ReasonCode::StepLimit,
        Halt::Memory => ReasonCode::MemoryLimit,
        Halt::StepAccuracy => ReasonCode::StepAccuracy,
        Halt::Event => ReasonCode::TooManySwitches,
        Halt::Sliding => ReasonCode::SlidingMode,
        Halt::Rk4Unstable => ReasonCode::UnstableStep,
        Halt::NotFinite => ReasonCode::NotANumber,
        Halt::Overflow => ReasonCode::Overflow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Номер сообщения — тот же, что у самого отказа процесса.
    #[test]
    fn process_errors_keep_their_messages() {
        let halted = |halt| ProcessError::Halted { halt, at: 1.5 };
        let halts = [
            Halt::StepBudget,
            Halt::Memory,
            Halt::StepAccuracy,
            Halt::Event,
            Halt::Sliding,
            Halt::Rk4Unstable,
            Halt::NotFinite,
            Halt::Overflow,
        ];
        let all = [
            ProcessError::Build(BuildError::ZeroOrder),
            ProcessError::DelayTooLong,
            ProcessError::DelayBelowStep,
            ProcessError::Interval,
            ProcessError::Misuse,
        ];
        for e in all.into_iter().chain(halts.map(halted)) {
            assert_eq!(process(&e).msg.map(MsgCode::text), e.message(), "{e:?}");
        }
        let reasons: std::collections::HashSet<_> = halts.map(halt_reason).into();
        assert_eq!(reasons.len(), halts.len());
        for e in [
            TableError::Core(tay4_core::Error::Cancelled),
            TableError::Process(ProcessError::Cancelled),
        ] {
            assert!(e.is_cancelled());
            assert_eq!(table(&e), interrupted());
        }
        let roots = table(&TableError::RootsNotSeparated);
        assert_eq!(roots.reason, Some(ReasonCode::NoConvergence));
    }
}
