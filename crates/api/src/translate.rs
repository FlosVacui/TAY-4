//! Отказы модели и таблиц — сообщениями каталога. Нужны программам без окна:
//! командной строке и модулю Python (ADR-0004, раздел 7).

use tay4_control::files::{FileError, Loss, Warning};
use tay4_control::minimum::{Refusal, Report, SearchError};
use tay4_control::process::{Halt, ProcessError};
use tay4_control::tables::TableError;
use tay4_control::tables::minimum::{FieldError, MAX_VARIANTS};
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

/// Поиск минимума не начался: номер сообщения, если он есть, и пояснение. Слова
/// общие для командной строки и Python, поэтому ключей в них нет. FR-CLI-019.
#[must_use]
pub fn field_error(error: &FieldError) -> (Option<MsgCode>, String) {
    let letter = |l: &tay4_control::Letter| l.text();
    match error {
        FieldError::NoRange => (None, "Не задан диапазон ни для A, ни для B".into()),
        FieldError::Step(l) => {
            let why = "шаг равен нулю или ведёт не к концу диапазона";
            (None, format!("Диапазон {}: {why}", letter(l)))
        }
        FieldError::TooManyValues(l) => {
            (None, format!("Диапазон {}: значений больше 10001, увеличьте шаг", letter(l)))
        }
        FieldError::TooManyVariants(n) => {
            (None, format!("Вариантов {n}, а можно не больше {MAX_VARIANTS}: увеличьте шаг"))
        }
        FieldError::Absent(l) => {
            (None, format!("Диапазон {0} задан, а буквы {0} в схеме нет", letter(l)))
        }
        FieldError::Search(Refusal::NoLetters) => {
            (Some(MsgCode::M006), "Букв A и B в схеме нет".into())
        }
        FieldError::Search(Refusal::NoSettlingTime) => {
            let why = "Система нелинейна: время регулирования нужно задать";
            (Some(MsgCode::M015), why.into())
        }
        FieldError::Search(Refusal::NegativeSettlingTime) => {
            (None, "Время регулирования меньше нуля".into())
        }
        _ => (Some(MsgCode::M067), String::new()),
    }
}

/// Ошибка, которая прервала поиск минимума. FR-MIN-009.
#[must_use]
pub fn search(error: &SearchError) -> Problem {
    match error {
        SearchError::Build(e) => build(e),
        SearchError::DelayTooLong => Problem::new(MsgCode::M014),
        _ => Problem::internal(),
    }
}

/// Ни один вариант не посчитан: MSG-015, а если все узлы пропущены из-за петли R и
/// G — MSG-011 или MSG-072. `None` — посчитанные есть. FR-MIN-012.
#[must_use]
pub fn nothing_counted(report: &Report) -> Option<Problem> {
    let msg = match (report.count, report.message(), report.loop_reason()) {
        (1.., ..) => return None,
        (_, "MSG-011", Some(reason)) => return Some(build(&BuildError::DirectLoop(reason))),
        (_, "MSG-072", _) => MsgCode::M072,
        _ => MsgCode::M015,
    };
    Some(Problem::new(msg))
}

/// Причина остановки процесса без номера сообщения: «Достигнут предел числа шагов».
#[must_use]
pub fn halt(halt: Halt) -> Problem {
    Problem::field(halt_reason(halt))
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

    /// Коды пропуска у отказов процесса — имена причин каталога.
    #[test]
    fn skip_codes_are_reason_codes() {
        use tay4_control::minimum::Skip;
        use tay4_control::tables::minimum::skip_code;
        for halt in [
            Halt::StepBudget,
            Halt::Memory,
            Halt::StepAccuracy,
            Halt::Event,
            Halt::Sliding,
            Halt::Rk4Unstable,
            Halt::NotFinite,
            Halt::Overflow,
        ] {
            assert_eq!(skip_code(Skip::Process(halt)), halt_reason(halt).text());
        }
    }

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
