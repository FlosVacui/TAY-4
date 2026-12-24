//! Поиск минимума: перебор сетки A × B, в каждом узле — процесс, I₁, I₂ и tрег
//! (`docs/math/g_minimum.md`, М-G-001…М-G-011).
//!
//! | Что | Где |
//! |---|---|
//! | Сетка, tрег, буквы, пределы — вход | [`Request`], [`Range`], [`Limits`] |
//! | Перебор, отмена, «Продолжить» | [`Search`] |
//! | Готовый вариант по ходу счёта | [`Watch`], [`Variant`] |
//! | Итог: число, лучшие, пропуски, сообщение | [`Report`], [`Best`], [`Skip`] |
//! | Лучший доказан или только среди посчитанных | [`Report::only_among_counted`] |
//! | Кривые e(t): лучших и любого варианта | [`Search::best_curves`], [`Search::curve`] |
//! | tрег по корням, горизонт | [`settling_time`], [`horizon`] |
//! | Подпись и строки таблицы | [`table`] |
//!
//! **Отрезок.** Сравнивать I₁ и I₂ можно только на одном отрезке. Поэтому в основном
//! режиме перебор идёт дважды: сначала по корням находится наибольший T, потом все
//! варианты считаются на [0; T]. Режим 1.1 считает каждый на своём (М-G-005).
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
pub use search::{CurveError, Search, SearchError, Watch};
pub use tally::{Best, Curves, End, Notes, Report, Rival, SkipCount, Slowest};
pub use variant::{Scores, Skip, Variant};
