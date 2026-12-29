//! Модель CONTROL: из варианта собирается система, с которой работают расчёты.
//!
//! Порядок работы:
//! 1. [`Variant`] — вариант: девять позиций схемы, параметры каждого типа,
//!    буквы A–D, порядок блоков R и N. Состав — `docs/architecture/variant-v3.md`.
//! 2. [`LinearModel`] — сборка «многочлены»: корни, Раус, годограф, частотные
//!    расчёты. Запаздывание в многочленах заменено дробью Паде.
//! 3. [`ProcessModel`] — сборка «звенья»: процесс и поиск минимума.
//!    Запаздывание точное, есть нелинейность N и воздействия f, g, v, z.
//! 4. [`Response`] — значения каналов в jω с точным запаздыванием или, для
//!    совместимости 1.1, по многочленам с Паде.
//! 5. Отдельно и быстро: [`link::view`] — приведённый вид одного звена,
//!    [`Variant::preview`] — копия с пробным значением. Пробная сборка — те же
//!    [`LinearModel::build`] и [`ProcessModel::build`]: ответ «принять ли
//!    значение» не расходится с настоящим счётом.
//! 6. [`slider`] — ползунок: значение по положению и его запись.
//! 7. [`minimum`] — поиск минимума: перебор A × B по I₁, I₂ и tрег.
//! 8. [`harmonic`], [`step`] — исследования окна «Анализ»: автоколебания по
//!    гармонической линеаризации, переходная и весовая по корням.
//! 9. [`files`] — чтение и запись вариантов: байты v3, `.vrt` и JSON CONTROL 2.
//! 10. [`tables`] — ряды чисел, CSV и `Control.tab` для командной строки и Python.
//!
//! Формулы — `docs/math/b_scheme.md`, `f_process.md`, `k_input_vrt.md`. Каждая
//! публичная функция ссылается на свой блок М-x. Сборка — чистая функция входов
//! (FR-SCH-028): вариант она не меняет. Отказ — [`BuildError`] с номером MSG,
//! текст выбирает интерфейс.

pub mod calc;
pub mod error;
pub mod files;
pub mod formula;
mod freq;
pub mod harmonic;
pub mod linear;
pub mod link;
pub mod minimum;
pub mod process;
pub mod quality;
pub mod random;
pub mod response;
pub mod scheme;
pub mod signal;
pub mod slider;
pub mod snapshot;
pub mod step;
pub mod tables;
pub mod value;
pub mod variant;

#[cfg(test)]
mod testing;

pub use calc::{CalcParams, Mode};
pub use error::{BadElement, BuildError, LoopReason, RangeReason};
pub use files::{FileError, Format, Loaded};
pub use formula::{Formula, FormulaError, FormulaReason};
pub use harmonic::{HarmonicError, HarmonicModel, HarmonicReport};
pub use linear::{Channel, ChannelFraction, CharacteristicFamily, LinearModel, Opening};
pub use link::LinkView;
pub use process::ProcessModel;
pub use process::{Grid, Halt, Process, ProcessError, Quantity, Settings};
pub use random::{DelphiRandom, TooManySteps};
// Типы ядра, из которых состоят модели.
pub use response::{ChannelPoint, JwTerms, Response};
pub use scheme::{BlockOrder, Position};
pub use signal::{Edge, Side, Signal, Signals, Timeline};
pub use snapshot::{Family, Range, Resume, Snapshot, SnapshotParams};
pub use step::{StepRefusal, step_by_roots};
pub use tay4_core::nonlin::{Memory, Nonlinearity};
pub use tay4_core::tf::{Tf, Trust};
pub use value::{EntryError, EntryReason, Letter, NumberText, Scalar, Value};
pub use variant::{LetterUse, LetterValues, Letters, Record, Variant};

/// Предел порядка системы L = 60 (`b_scheme.md`, раздел 2; FR-SCH-020).
pub const MAX_ORDER: usize = 60;
