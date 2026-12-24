//! Поиск минимума: перебор сетки A × B, в каждом узле — процесс, I₁, I₂ и tрег
//! (`docs/math/g_minimum.md`, М-G-001…М-G-011).
//!
//! | Что | Где |
//! |---|---|
//! | Сетка, tрег, буквы, пределы — вход | [`Request`], [`Range`], [`Limits`] |
//! | Перебор, отмена, «Продолжить» | [`Search`] |
//! | Готовый вариант по ходу счёта | [`Watch`], [`Variant`] |
//! | Итог: число, лучшие, пропуски, сообщение | [`Report`], [`Best`], [`Skip`] |
//! | tрег по корням, горизонт | [`settling_time`], [`horizon`] |
//! | Подпись и строки таблицы | [`table`] |
//!
//! **Потоки.** С признаком сборки `parallel` варианты считаются в пуле, из
//! которого вызван [`Search::run`]. Номер варианта поток берёт из общей очереди,
//! поэтому тяжёлый вариант занимает один поток, а остальные идут дальше. Итог от
//! числа потоков и порядка завершения не зависит до бита (М-G-008).

mod plan;
mod search;
pub mod table;
mod tally;
mod variant;

#[cfg(test)]
mod tests;

pub use plan::{Limits, Range, Refusal, Request, horizon, settling_time};
pub use search::{Search, SearchError, Watch};
pub use tally::{Best, End, Notes, Report, Rival, SkipCount};
pub use variant::{Scores, Skip, Variant};
