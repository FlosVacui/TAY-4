//! Контракт ТАУ-4: CONTROL между ядром и интерфейсом (ADR-0004).
//!
//! Три входа: [`run()`] — долгий счёт, [`sync()`] — быстрые функции, [`version()`] —
//! версия. Типы запросов и ответов описаны здесь один раз; TypeScript получает
//! их через `ts-rs` в `app/contract/generated.ts` (тест `contract`, признак
//! сборки `ts`).
//!
//! Правил расчёта здесь нет: они в `tay4-core` и `tay4-control`, а правила
//! рисунка — в `tay4-figure`. Как запрос становится моделью — `system`, какие
//! исследования подключены — `study`.

pub mod area;
pub mod check;
pub mod diagram;
pub mod field;
pub mod figure;
pub mod formula;
pub mod labels;
pub mod number;
#[cfg(feature = "ts")]
pub mod port;
pub mod problem;
pub mod quick;
pub mod reply;
pub mod request;
pub mod run;
mod study;
mod system;
#[cfg(feature = "text")]
pub mod text;
pub mod translate;
pub mod variant;

pub use problem::Problem;
pub use quick::{SyncReply, SyncRequest, sync};
pub use reply::StudyResult;
pub use request::JobRequest;
pub use run::{Outcome, Sink, run};

/// Обёртка сообщения: описание, столбцы чисел и готовые файлы.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Envelope<M> {
    /// Описание, JSON. В нём — номера столбцов.
    pub meta: M,
    /// Столбцы чисел.
    #[cfg_attr(feature = "ts", ts(type = "Float64Array[]"))]
    pub columns: Vec<Vec<f64>>,
    /// Готовые файлы: SVG, PDF, PNG, CSV, таблицы, варианты.
    #[cfg_attr(feature = "ts", ts(type = "Uint8Array[]"))]
    pub blobs: Vec<Vec<u8>>,
}

impl<M> Envelope<M> {
    /// Обёртка без столбцов и файлов.
    pub const fn new(meta: M) -> Self {
        Self { meta, columns: Vec::new(), blobs: Vec::new() }
    }
}

/// Типы TypeScript, с которыми собрано это ядро.
const CONTRACT: &str = include_str!("../../../app/contract/generated.ts");

/// Хеш контракта и версия программы. Стороны сверяют хеш при запуске: не
/// совпал — MSG-064.
#[must_use]
pub fn version() -> (String, &'static str) {
    (contract_hash(CONTRACT), env!("CARGO_PKG_VERSION"))
}

/// Метка типов: FNV-1a, 64 бита, — нужна метка сборки, а не защита.
///
/// Считается по самим типам: комментарии, пробелы и концы строк не входят, и
/// правка описания не делает собранные WASM и N-API чужими.
#[must_use]
pub fn contract_hash(text: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut rest = text;
    while !rest.is_empty() {
        let (code, comment) = rest.split_at(rest.find("/*").unwrap_or(rest.len()));
        for line in code.lines().filter(|line| !line.trim_start().starts_with("//")) {
            for b in line.bytes().filter(|b| !b.is_ascii_whitespace()) {
                hash = (hash ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        rest = comment.find("*/").map_or("", |end| &comment[end + 2..]);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::contract_hash;

    /// Известное значение FNV-1a; описание и вёрстка метку не меняют, тип — да.
    #[test]
    fn hash_is_over_types_only() {
        assert_eq!(contract_hash("a"), "af63dc4c8601ec8c");
        let plain = contract_hash("export type A = { x: number };");
        let described =
            "// шапка\n/**\n * Описание.\n */\r\nexport type A = {\n/** Ось. */\nx: number };\n";
        assert_eq!(contract_hash(described), plain);
        assert_ne!(contract_hash("export type A = { x: string };"), plain);
        assert_ne!(contract_hash("export type A = { y: number };"), plain);
    }
}
