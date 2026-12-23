//! Обход сетки A×B (М-D-002) и общий для сеток счёт узлов.

use std::sync::atomic::{AtomicBool, Ordering};

use super::cell::{Cell, Proximity, RootGroup, axis_proximity};
use super::{Routh, routh};
use crate::cancel::Cancel;
use crate::error::{Error, Result};
use crate::grid::Grid;
use crate::poly::Bounded;

/// Многочлен узла от вызывающей стороны.
#[derive(Clone, Debug, PartialEq)]
pub enum NodePoly {
    /// Характеристический многочлен с мажорантой.
    Poly(Bounded),
    /// Узел вырожден (в CONTROL — MSG-011).
    Degenerate(Degeneracy),
}

/// Причина вырождения узла. М-D-002.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Degeneracy {
    /// D ≡ 0.
    ZeroPolynomial,
    /// D не ноль, но вызывающая сторона объявила узел вырожденным (в CONTROL —
    /// «1+K = 0, D ≢ 0», М-B-034).
    Declared,
}

/// Результат узла. М-D-002, М-D-010.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeResult {
    /// Счётчики и близость к оси.
    Count {
        /// Результат Рауса.
        routh: Routh,
        /// Близость к оси.
        proximity: Proximity,
    },
    /// Вырождение с причиной.
    Degenerate(Degeneracy),
    /// Численный отказ Рауса: счёт сетки идёт дальше.
    Failed(Error),
}

impl NodeResult {
    /// Содержимое клетки. М-D-010.
    #[must_use]
    pub const fn cell(&self) -> Cell {
        match self {
            Self::Count { routh, proximity } => {
                Cell::Count { right: routh.count.right, near_axis: proximity.is_near() }
            }
            Self::Degenerate(_) => Cell::Degenerate,
            Self::Failed(_) => Cell::Failed,
        }
    }
}

/// Таблица Рауса по сетке. М-D-002.
#[derive(Clone, Debug, PartialEq)]
pub struct RouthTable {
    /// Значения A — столбцы.
    pub a: Vec<f64>,
    /// Значения B — строки, все узлы сетки.
    pub b: Vec<f64>,
    /// Посчитанные строки: `rows[j][i]` — узел (aᵢ, bⱼ). После прерывания их
    /// меньше, чем значений B.
    pub rows: Vec<Vec<NodeResult>>,
}

impl RouthTable {
    /// Счёт прерван: посчитаны не все строки. М-D-002.
    #[must_use]
    pub fn is_partial(&self) -> bool {
        self.rows.len() < self.b.len()
    }

    /// Число вырожденных узлов с этой причиной — для итоговой строки. М-D-010.
    #[must_use]
    pub fn degenerate(&self, reason: Degeneracy) -> usize {
        let same = |x: &&NodeResult| **x == NodeResult::Degenerate(reason);
        self.rows.iter().flatten().filter(same).count()
    }
}

/// Считает `f(0)…f(n − 1)`. С признаком сборки `parallel` — в пуле потоков
/// вызывающей стороны. Порядок ответа и выбор ошибки (с наименьшим индексом) от
/// числа потоков не зависят.
#[cfg(feature = "parallel")]
pub(super) fn map_ordered<T: Send, E: Send>(
    n: usize,
    f: impl Fn(usize) -> core::result::Result<T, E> + Sync,
) -> core::result::Result<Vec<T>, E> {
    use rayon::prelude::*;
    let all: Vec<_> = (0..n).into_par_iter().map(&f).collect();
    all.into_iter().collect()
}

/// Считает `f(0)…f(n − 1)` по порядку до первой ошибки.
#[cfg(not(feature = "parallel"))]
pub(super) fn map_ordered<T: Send, E: Send>(
    n: usize,
    f: impl Fn(usize) -> core::result::Result<T, E> + Sync,
) -> core::result::Result<Vec<T>, E> {
    (0..n).map(f).collect()
}

/// Отмена, запоминающая первое «да»: ответ окончателен, и источник больше не
/// спрашивают — ни в других потоках, ни на следующем шаге.
pub(super) struct Latch<'a> {
    source: &'a dyn Cancel,
    stopped: AtomicBool,
}

impl<'a> Latch<'a> {
    pub(super) fn new(source: &'a dyn Cancel) -> Self {
        Self { source, stopped: AtomicBool::new(false) }
    }
}

impl Cancel for Latch<'_> {
    fn is_cancelled(&self) -> bool {
        let stopped = self.stopped.load(Ordering::Relaxed) || self.source.is_cancelled();
        if stopped {
            self.stopped.store(true, Ordering::Relaxed);
        }
        stopped
    }
}

/// Почему строка таблицы не досчитана.
enum Stop<E> {
    Cancelled,
    Assembly(E),
}

/// Сетка Рауса. М-D-002, М-D-010.
///
/// - `node(a, b)` собирает многочлен узла. Ошибка сборки прекращает обход
///   (FR-RTH-009), вырождение — нет.
/// - `groups(d, level)` отдаёт группы корней для звёздочки, см.
///   [`axis_proximity`].
/// - Отмена опрашивается до и после каждого узла и внутри точного пересчёта.
///   Посчитанные целиком строки остаются, начатая отбрасывается. `node` и
///   `groups` в долгом счёте опрашивают отмену сами; что они вернут после «да»,
///   не важно.
///
/// # Errors
/// Ошибка сборки узла, первая по порядку обхода; ошибки [`Grid::nodes`].
pub fn routh_table<E: From<Error> + Send>(
    a: &Grid,
    b: &Grid,
    node: impl Fn(f64, f64) -> core::result::Result<NodePoly, E> + Sync,
    groups: impl Fn(&Bounded, u32) -> Option<Vec<RootGroup>> + Sync,
    cancel: &dyn Cancel,
) -> core::result::Result<RouthTable, E> {
    routh_table_in_rows(a, b, node, groups, cancel, |_, _| {})
}

/// То же, что [`routh_table`], с отдачей готовых строк по ходу счёта. М-D-002.
///
/// `ready` получает номер строки j и её клетки. Строки идут по порядку, без
/// пропусков, в потоке вызвавшего; вместе они составляют ответ, числа от
/// приёмника не зависят. При ошибке отданные строки недействительны
/// (FR-RTH-009).
///
/// # Errors
/// Как у [`routh_table`].
pub fn routh_table_in_rows<E: From<Error> + Send>(
    a: &Grid,
    b: &Grid,
    node: impl Fn(f64, f64) -> core::result::Result<NodePoly, E> + Sync,
    groups: impl Fn(&Bounded, u32) -> Option<Vec<RootGroup>> + Sync,
    cancel: &dyn Cancel,
    mut ready: impl FnMut(usize, &[NodeResult]),
) -> core::result::Result<RouthTable, E> {
    let cancel = &Latch::new(cancel);
    let (a, b) = (a.nodes()?, b.nodes()?);
    let mut rows: Vec<Vec<NodeResult>> = Vec::with_capacity(b.len());
    for &y in &b {
        let row = map_ordered(a.len(), |i| {
            if cancel.is_cancelled() {
                return Err(Stop::Cancelled);
            }
            let result = node(a[i], y).map(|d| node_result(d, &groups, cancel));
            match result {
                _ if cancel.is_cancelled() => Err(Stop::Cancelled),
                Ok(x) => Ok(x),
                Err(e) => Err(Stop::Assembly(e)),
            }
        });
        match row {
            Ok(row) => {
                ready(rows.len(), &row);
                rows.push(row);
            }
            Err(Stop::Cancelled) => break,
            Err(Stop::Assembly(e)) => return Err(e),
        }
    }
    Ok(RouthTable { a, b, rows })
}

fn node_result(
    node: NodePoly,
    groups: &impl Fn(&Bounded, u32) -> Option<Vec<RootGroup>>,
    cancel: &dyn Cancel,
) -> NodeResult {
    let d = match node {
        NodePoly::Poly(d) => d,
        NodePoly::Degenerate(reason) => return NodeResult::Degenerate(reason),
    };
    match count(&d, cancel) {
        Ok(Some(routh)) => {
            let proximity = axis_proximity(routh.count, |level| groups(&d, level));
            NodeResult::Count { routh, proximity }
        }
        Ok(None) => NodeResult::Degenerate(Degeneracy::ZeroPolynomial),
        Err(e) => NodeResult::Failed(e),
    }
}

/// Раус узла; `None` — D ≡ 0.
pub(super) fn count(d: &Bounded, cancel: &dyn Cancel) -> Result<Option<Routh>> {
    match routh(d, cancel) {
        Ok(r) => Ok(Some(r)),
        Err(Error::ZeroPolynomial) => Ok(None),
        Err(e) => Err(e),
    }
}
