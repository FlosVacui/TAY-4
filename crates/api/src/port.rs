//! Сообщения порта «окно ↔ служебный процесс» (ADR-0004, раздел 1). Их
//! разбирает диспетчер на TypeScript, поэтому здесь только описание типов.

use serde::{Deserialize, Serialize};

use crate::Envelope;
use crate::problem::Problem;
use crate::reply::{Chunk, StudyResult};
use crate::request::JobRequest;

/// Очерёдность внутри очереди.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub enum Priority {
    /// Активная вкладка.
    Active,
    /// Видимая.
    Visible,
    /// «На виду» в Показателях.
    Held,
    /// Открепленная.
    Detached,
}

/// Что новая задача делает с прежней того же ключа (ADR-0003, раздел 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub enum Replace {
    /// Отменяет.
    Cancel,
    /// Текущая досчитывается, из ждущих остаётся последняя.
    Latest,
    /// Ничего: каждая доводится до конца.
    Queue,
}

/// Окно → ядро.
#[allow(missing_docs, clippy::large_enum_variant, reason = "только описание типов: см. ADR-0004")]
#[derive(ts_rs::TS)]
#[ts(tag = "t", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ToCore {
    /// Новая задача.
    Start {
        /// Растёт в пределах порта.
        id: u32,
        /// Вид: `freq.nyquist`.
        place: String,
        /// Кривая семейства.
        #[ts(optional)]
        part: Option<String>,
        priority: Priority,
        replace: Replace,
        request: Envelope<JobRequest>,
    },
    /// Сменить очерёдность.
    Priority { id: u32, priority: Priority },
    /// Прервать задачу.
    Cancel { id: u32 },
    /// Прервать все части места.
    CancelPlace { place: String },
}

/// Ядро → окно. На каждую задачу — ровно одно завершающее событие: `done`,
/// `cancelled` или `failed`.
#[allow(missing_docs, clippy::large_enum_variant, reason = "только описание типов: см. ADR-0004")]
#[derive(ts_rs::TS)]
#[ts(tag = "t", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum FromCore {
    /// Порт открыт.
    Ready { version: Version },
    /// Ход счёта.
    Progress { id: u32, done: u32, total: u32 },
    /// Перед первым куском: оси, исходная область, кривые без точек.
    Begin { id: u32, frame: Envelope<StudyResult> },
    /// Прибавка.
    Chunk { id: u32, part: Envelope<Chunk> },
    /// Готово.
    Done {
        id: u32,
        /// Счёт без ожидания в очереди, мс.
        core_ms: f64,
        result: Envelope<StudyResult>,
    },
    /// Прервано.
    Cancelled {
        id: u32,
        #[ts(optional)]
        result: Option<Envelope<StudyResult>>,
    },
    /// Отказ.
    Failed {
        id: u32,
        problem: Problem,
        #[ts(optional)]
        result: Option<Envelope<StudyResult>>,
    },
}

/// Версия контракта и программы.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    /// Хеш `generated.ts`.
    pub hash: String,
    /// Версия ядра.
    pub core: String,
}
