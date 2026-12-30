//! Снимок: закреплённый вариант системы вместе с параметрами счёта, от которых
//! зависит его кривая (FR-GRF-028, FR-GRF-029; `variant-v3.md`, раздел 3.1).
//!
//! Расчёт снимков не касается: они лежат в файле рядом с вариантом и
//! возвращаются в сеанс.

use tay4_core::pade::PadeOrder;

use crate::calc::Mode;
use crate::linear::Opening;
use crate::value::NumberText;
use crate::variant::Variant;

/// Снимков в файле, не больше: восемь закреплённых вручную и семейство без
/// последней кривой. FR-GRF-028, FR-GRF-029.
pub const MAX_SNAPSHOTS: usize = 19;
/// Длина строк, которые программа только возвращает сеансу, знаков.
pub const MAX_SNAPSHOT_TEXT: usize = 64;

/// Диапазон, как его ввели.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Range {
    /// От.
    pub from: String,
    /// До.
    pub to: String,
    /// Шаг.
    pub step: String,
}

/// Параметры счёта, от которых зависит кривая. У снимка они свои.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotParams {
    /// Режим.
    pub mode: Mode,
    /// Порядок дроби Паде.
    pub pade: PadeOrder,
    /// Шаг счёта кривых.
    pub step: String,
    /// Точка размыкания Найквиста.
    pub open_nyquist: Opening,
    /// Точка размыкания ЛАЧХ.
    pub open_bode: Opening,
    /// Точка размыкания исследования «Система».
    pub open_system: Opening,
    /// Длительность процесса; пусто — подбирает ядро.
    pub time_to: String,
    /// Диапазон A годографа.
    pub locus_a: Range,
}

/// Окно процесса, сдвинутое «Продолжить».
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    /// Левая граница исходного окна.
    pub from: String,
    /// Правая граница.
    pub to: String,
    /// Сколько раз окно сдвигалось.
    pub shifts: u32,
    /// Сколько узлов пройдено.
    pub nodes: u32,
}

/// Семейство по A, к которому относится снимок. FR-GRF-029.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Family {
    /// Что ввели: «от, до, шаг».
    pub range: Range,
    /// Значение A последней кривой.
    pub last: String,
}

/// Снимок.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    /// Система. Названия и своих снимков у неё нет, `unknown` — незнакомые поля
    /// самого снимка.
    pub variant: Variant,
    /// Параметры счёта.
    pub params: SnapshotParams,
    /// Окно процесса; `None` — начальное.
    pub resume: Option<Resume>,
    /// Семейство; `None` — закреплён вручную.
    pub family: Option<Family>,
    /// Номер стиля кривой, с единицы.
    pub slot: u8,
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && NumberText::parse(text).is_ok()
}

fn is_positive(text: &str) -> bool {
    is_number(text) && NumberText::parse(text).is_ok_and(|n| n.number().value() > 0.0)
}

fn is_short(text: &str) -> bool {
    text.chars().count() <= MAX_SNAPSHOT_TEXT && !text.chars().any(|c| c.is_ascii_control())
}

impl Snapshot {
    /// Первое негодное поле: имя объекта (пусто — сам снимок) и имя поля.
    /// Правило одно для чтения и для записи: записанное всегда прочтётся.
    #[must_use]
    pub fn bad_field(&self) -> Option<(&'static str, &'static str)> {
        let p = &self.params;
        let orders = p.mode.pade_orders();
        let mut checks = vec![
            ("", "slot", (1..=MAX_SNAPSHOTS).contains(&self.slot.into())),
            ("params", "pade", orders.contains(&p.pade)),
            ("params", "step", is_positive(&p.step)),
            ("params", "timeTo", p.time_to.is_empty() || is_positive(&p.time_to)),
            ("locusA", "from", is_number(&p.locus_a.from)),
            ("locusA", "to", is_number(&p.locus_a.to)),
            ("locusA", "step", is_positive(&p.locus_a.step)),
        ];
        if let Some(f) = &self.family {
            checks.extend([
                ("family", "from", is_short(&f.range.from)),
                ("family", "to", is_short(&f.range.to)),
                ("family", "step", is_short(&f.range.step)),
                ("family", "last", NumberText::parse(&f.last).is_ok()),
            ]);
        }
        if let Some(r) = &self.resume {
            checks
                .extend([("resume", "from", is_short(&r.from)), ("resume", "to", is_short(&r.to))]);
        }
        checks.into_iter().find(|(.., good)| !good).map(|(object, field, _)| (object, field))
    }
}
