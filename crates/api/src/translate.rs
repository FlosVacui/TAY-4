//! Отказы модели и таблиц — сообщениями каталога. Нужны программам без окна:
//! командной строке и модулю Python (ADR-0004, раздел 7).

use tay4_control::files::{FileError, Loss, Warning};
use tay4_control::minimum::{Refusal, Report, SearchError};
use tay4_control::process::{Halt, ProcessError, Sensitivity};
use tay4_control::tables::TableError;
use tay4_control::tables::minimum::{FieldError, Fields, MAX_VARIANTS, Minimum};
use tay4_control::tables::number::shortest;
use tay4_control::{BuildError, FormulaError, Letter};

use crate::problem::{MsgCode, Problem, ReasonCode, Severity, from_core};
use crate::study::plot::number_text;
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
pub fn field_error(error: &FieldError, fields: &Fields) -> (Option<MsgCode>, String) {
    let letter = |l: &Letter| l.text();
    match error {
        FieldError::NoRange => (None, "Не задан диапазон ни для A, ни для B".into()),
        FieldError::ZeroStep(l) => (None, format!("Диапазон {}: шаг равен нулю", letter(l))),
        FieldError::TinyStep(l) => {
            (None, format!("Диапазон {}: шаг слишком мал, нужно больше 1e-10", letter(l)))
        }
        FieldError::WrongWay(l) => {
            let range = if *l == Letter::A { &fields.a } else { &fields.b };
            let range = range.clone().unwrap_or_default();
            let [from, to, step] =
                [&range.from, &range.to, &range.step].map(|x| x.number().value());
            let sign =
                if to < from { "отрицательным" } else { "положительным" };
            let words = format!(
                "Диапазон {}: от {} до {} шаг должен быть {sign}, {}",
                letter(l),
                plain(from),
                plain(to),
                plain(-step)
            );
            (None, words)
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

/// Что в полях поиска понято не буквально: конец диапазона и слишком большое время
/// регулирования. Перебору это не мешает. FR-CLI-019, FR-MIN-003, FR-MIN-004.
#[must_use]
pub fn field_warnings(found: &Minimum, fields: &Fields) -> Vec<String> {
    let ranges = [(Letter::A, &fields.a), (Letter::B, &fields.b)];
    let ends = ranges.into_iter().zip(found.other_ends());
    let ends = ends.filter_map(|((letter, range), end)| {
        let (end, to) = (plain(end?), plain(range.as_ref()?.to.number().value()));
        let name = letter.text();
        Some(format!("шаг не укладывается в диапазон: последнее {name} — {end}, а не {to}"))
    });
    let settling = fields.settling.number().value();
    let settling = (settling > 50.0)
        .then(|| format!("время регулирования {} с заменено на 50 с", plain(settling)));
    ends.chain(settling).collect()
}

fn plain(x: f64) -> String {
    shortest(x).unwrap_or_default()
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

/// До какого момента кривая процесса гарантирована: второй, более точный расчёт с ней
/// разошёлся или не удался. М-F-016.
#[must_use]
pub fn doubt(s: &Sensitivity) -> Problem {
    doubted(s, ReasonCode::CurveSensitive, ReasonCode::CurveUnchecked)
}

/// То же о траектории портрета из x₁(0) = `start`·u.
#[must_use]
pub fn doubtful_track(start: f64, s: &Sensitivity) -> Problem {
    let note = doubted(s, ReasonCode::TrackSensitive, ReasonCode::TrackUnchecked);
    note.text("value", number_text(start, 2))
}

/// То же о варианте поиска минимума, выбранном по номеру.
#[must_use]
pub fn doubtful_variant(number: u32, s: &Sensitivity) -> Problem {
    let note = doubted(s, ReasonCode::VariantSensitive, ReasonCode::VariantUnchecked);
    note.count("number", number as usize)
}

/// То же о лучших вариантах поиска минимума. Один вариант, лучший по всем критериям,
/// назван один раз.
#[must_use]
pub fn doubtful_best(report: &Report) -> Vec<Problem> {
    let best = report.best.iter().take(report.criteria).flatten();
    let same = report.best[0].is_some_and(|b| best.clone().all(|x| x.number == b.number));
    let count = if same { 1 } else { report.criteria };
    let names = if same { ["all"; 3] } else { ["first", "second", "settling"] };
    let all = names.into_iter().zip(&report.best).take(count);
    all.filter_map(|(criterion, best)| {
        let s = best.as_ref()?.sensitivity?;
        let note = doubted(&s, ReasonCode::BestSensitive, ReasonCode::BestUnchecked);
        Some(note.text("criterion", criterion))
    })
    .collect()
}

fn doubted(s: &Sensitivity, known: ReasonCode, unknown: ReasonCode) -> Problem {
    let note = Problem::note(if s.error.is_some() { known } else { unknown });
    let note = note.severity(Severity::Warning).text("from", number_text(s.from, 3));
    match s.error {
        Some(e) => note.text("error", number_text(e, 2)),
        None => note,
    }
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
        Halt::Switches => ReasonCode::SwitchLimit,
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
            Halt::Switches,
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
            Halt::Switches,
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
