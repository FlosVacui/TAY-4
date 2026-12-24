//! Переходная и весовая замкнутой системы по корням характеристического
//! многочлена (М-K-082…М-K-084; FR-ANL-013).
//!
//! Счёт — в `tay4_core::response`; здесь — какая дробь берётся и когда формула
//! неприменима: включена N или есть запаздывание.

use core::fmt;

use tay4_core::cancel::Cancel;
use tay4_core::pade::PadeOrder;
use tay4_core::response::{Refusal, RootResponse};

use crate::error::BuildError;
use crate::linear::{Channel, LinearModel};
use crate::scheme::Position;
use crate::variant::{LetterValues, Variant};

/// Почему характеристики по корням нет. М-K-083.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StepRefusal {
    /// Схема не собралась или у Φ нулевой числитель (MSG-013): h ≡ 0.
    Build(BuildError),
    /// Включена нелинейность N.
    Nonlinear,
    /// Запаздывание τ ≥ 10⁻¹⁰ в этом звене. М-B-020.
    Delay(Position),
    /// Причина ядра: CORE-080 — дробь не строго правильная, CORE-081 — полюс в
    /// нуле, CORE-082 — полюсы кратные или близкие, CORE-083 — корни не
    /// найдены; диапазон, отмена.
    Roots(Refusal),
}

impl StepRefusal {
    /// Номер сообщения каталога.
    #[must_use]
    pub const fn message(&self) -> &'static str {
        match self {
            Self::Build(e) => e.message(),
            _ => "MSG-034",
        }
    }
}

impl fmt::Display for StepRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl core::error::Error for StepRefusal {}

impl From<BuildError> for StepRefusal {
    fn from(e: BuildError) -> Self {
        Self::Build(e)
    }
}

/// h(t) и w(t) замкнутой системы от f к y при единичной ступеньке, нулевых g,
/// v, z и нулевом начальном состоянии. М-K-080, М-K-082.
///
/// `pade` нужен только сборке: у системы без запаздываний дробей Паде нет.
///
/// # Errors
/// [`StepRefusal`]; порядок проверок — М-K-083.
pub fn step_by_roots(
    variant: &Variant,
    letters: &LetterValues,
    pade: PadeOrder,
    cancel: &dyn Cancel,
) -> Result<RootResponse, StepRefusal> {
    let model = LinearModel::build(variant, letters, pade)?;
    if variant.is_nonlinear() {
        return Err(StepRefusal::Nonlinear);
    }
    let delayed = Position::LINKS.into_iter().zip(model.links()).find(|(_, l)| l.delay() != 0.0);
    if let Some((position, _)) = delayed {
        return Err(StepRefusal::Delay(position));
    }
    let f = model.reduced(Channel::Closed)?;
    RootResponse::new(&f.num, &f.den, cancel).map_err(StepRefusal::Roots)
}

/// Номера узлов численной кривой, которые накладываются на аналитическую:
/// каждый N/100-й и последний, всего около 100. М-K-084.
#[must_use]
pub fn overlay_nodes(count: usize) -> Vec<usize> {
    let Some(last) = count.checked_sub(1) else { return Vec::new() };
    let mut out: Vec<usize> = (0..=last).step_by((last / 100).max(1)).collect();
    if out.last() != Some(&last) {
        out.push(last);
    }
    out
}

#[cfg(test)]
mod tests;
