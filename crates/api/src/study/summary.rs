//! Сводка: порядок, устойчивость, метки NL и NG, запаздывания, ошибки сборки.

use tay4_control::{BlockOrder, BuildError, LinearModel, Position, ProcessModel, link};
use tay4_core::routh::{Stability, routh};

use super::{Task, done};
use crate::Envelope;
use crate::problem::{Problem, from_core};
use crate::reply::{StabilityState, StudyResult, Summary};
use crate::system::{each_from_build, from_build};

/// Сводка есть всегда: система, которая не собралась, — это тоже ответ.
pub(super) fn summary(task: &Task<'_>) -> Envelope<StudyResult> {
    let mut problems = Vec::new();
    let mut order = 0;
    let mut state = StabilityState::Unknown;
    let mut right = 0;
    match LinearModel::build(&task.variant, &task.values, task.pade) {
        Ok(model) => match routh(model.characteristic(), task.cancel) {
            Ok(r) => {
                // порядок не больше 60
                order = model.order() as u32;
                right = r.count.right as u32;
                state = match r.stability() {
                    Stability::Stable => StabilityState::Stable,
                    Stability::Boundary => StabilityState::Border,
                    Stability::Unstable(_) => StabilityState::Unstable,
                };
            }
            Err(e) => problems.push(from_core(e)),
        },
        Err(e) => problems.extend(each_from_build(&e)),
    }
    // N и воздействия проверяет только сборка для процесса: на корни они не
    // влияют, но ошибка в них видна на схеме сразу
    if let Err(e) = ProcessModel::build(&task.variant, &task.values, BlockOrder::default()) {
        let known = |p: &Problem| {
            problems.iter().any(|q| {
                let place = |x: &Problem| x.at.as_ref().and_then(|a| a.position);
                q.msg == p.msg && place(q) == place(p)
            })
        };
        let more: Vec<_> = each_from_build(&e).into_iter().filter(|p| !known(p)).collect();
        problems.extend(more);
    }
    let delayed = |p: &Position| {
        let view = link::view(&task.variant, *p, &task.values);
        matches!(view, Ok(Some(v)) if v.tf.delay() > 0.0)
    };
    let summary = Summary {
        order,
        state,
        right,
        nonlinear: task.variant.is_nonlinear(),
        negative: task.variant.has_negative(),
        delayed: Position::LINKS.into_iter().filter(delayed).map(Into::into).collect(),
        problems,
    };
    done(StudyResult { summary: Some(summary), ..StudyResult::default() })
}

/// Собирается ли система для корней и частотных расчётов, а с точкой
/// размыкания — есть ли числитель разомкнутой системы (М-K-137).
pub(crate) fn trial(
    task: &(tay4_control::Variant, tay4_core::pade::PadeOrder),
    open: Option<tay4_control::Opening>,
) -> Option<Problem> {
    let (variant, pade) = task;
    let build = || -> Result<(), BuildError> {
        let model = LinearModel::build(variant, &(&variant.letters).into(), *pade)?;
        open.map_or(Ok(()), |o| model.reduced(tay4_control::Channel::Open(o)).map(drop))
    };
    build().err().map(|e| from_build(&e))
}
