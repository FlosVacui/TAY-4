//! Таблицы без окна: числа рядов, CSV и `Control.tab` (`i_output.md`;
//! FR-CLI-006…013, FR-CLI-017, FR-CLI-019, FR-OUT-002…006, FR-OUT-016).
//!
//! [`Session`] собирает систему и отдаёт готовые ряды: командная строка пишет их
//! в файлы, модуль Python — в массивы. Счёт один, поэтому числа совпадают до
//! бита. Значения, которого нет, в ряду нет, а причина названа кодом.
//!
//! Файлов, времени и слов сообщений здесь нет (ADR-0002, правила 3 и 4). Слова
//! есть только в `Control.tab`: его вид задан CONTROL 1.1.

pub mod csv;
pub mod layout;
pub mod minimum;
pub mod number;
pub mod series;
pub mod sheet;

pub use csv::{Csv, CsvFormat};
pub use layout::RootsOf;
pub use minimum::{FieldError, Fields, Minimum, MinimumRow};
pub use series::{
    BodeRow, FrequencyQuality, MagnitudeRow, Nodes, NyquistRow, PointNote, Quality, RootSet,
    Session, Setup, Step, StepIndicators, StepNote, StepPlan, TableError,
};
pub use sheet::{Encoding, Unencodable, block, clean, encode, is_sheet};
