//! D-разбиение по одной и по двум величинам (М-K-060…063).
//!
//! Сторона границы решается Раусом: η > 0 ⇔ R₊ = R₀ = 0, η = 0 ⇔ R₊ = 0 и
//! R₀ > 0. Это точнее, чем знак η по корням: у самой границы он тонет в их
//! погрешности. Само число η (график, центр спорной клетки) даёт вызывающая
//! сторона.

use std::collections::BTreeMap;

use super::sweep::{Degeneracy, NodePoly, count, map_ordered};
use super::{Stability, poll};
use crate::cancel::Cancel;
use crate::cancel::Latch;
use crate::error::Error;
use crate::grid::Grid;
use crate::poly::Bounded;

/// Узлов порции на поток у D-разбиения по одной величине: на порядке 60 это
/// десятки миллисекунд. На ответ не влияет.
const PER_THREAD: usize = 4;

/// Потоков в пуле вызвавшего.
fn threads() -> usize {
    #[cfg(feature = "parallel")]
    return rayon::current_num_threads();
    #[cfg(not(feature = "parallel"))]
    1
}

/// Положение узла относительно границы устойчивости. М-K-060.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeKind {
    /// η > 0.
    Stable,
    /// η = 0 точно.
    Boundary,
    /// η < 0.
    Unstable,
    /// D — ненулевая константа: корней нет, η не определена (М-K-012).
    NoRoots,
    /// Вырождение с причиной; в границе не участвует.
    Degenerate(Degeneracy),
}

impl NodeKind {
    /// Есть ли у узла сторона: только такие узлы участвуют в границе.
    const fn has_side(self) -> bool {
        matches!(self, Self::Stable | Self::Boundary | Self::Unstable)
    }
}

/// Узел D-разбиения: сторона и число η, если его удалось посчитать.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EtaNode {
    /// Сторона.
    pub kind: NodeKind,
    /// η = −max Re pᵢ; на границе — ровно 0.
    pub eta: Option<f64>,
}

/// D-разбиение по одной величине. М-K-061.
#[derive(Clone, Debug, PartialEq)]
pub struct Partition1 {
    /// Узлы по порядку.
    pub x: Vec<f64>,
    /// Стороны и η в узлах.
    pub nodes: Vec<EtaNode>,
    /// Все найденные границы по порядку узлов. Если η = 0 в нескольких узлах
    /// подряд, это отрезок границы: здесь только его концы.
    pub boundaries: Vec<f64>,
}

/// Отрезок границы: два конца (a, b).
pub type Segment = [(f64, f64); 2];

/// D-разбиение по двум величинам. М-K-062.
#[derive(Clone, Debug, PartialEq)]
pub struct Partition2 {
    /// Значения A.
    pub a: Vec<f64>,
    /// Значения B.
    pub b: Vec<f64>,
    /// `rows[j][i]` — узел (aᵢ, bⱼ).
    pub rows: Vec<Vec<EtaNode>>,
    /// Граница η = 0.
    pub segments: Vec<Segment>,
    /// Клетки (i, j), где граница есть, но не построена: η в центре спорной
    /// клетки — ноль или неизвестна либо внутри ребра встретился узел без
    /// стороны.
    pub unresolved: Vec<(usize, usize)>,
}

/// Число узлов с данной стороной. М-K-063.
fn tally<'a>(nodes: impl Iterator<Item = &'a EtaNode>, kind: NodeKind) -> usize {
    nodes.filter(|x| x.kind == kind).count()
}

impl Partition1 {
    /// Число узлов вида `kind` — для текста панели. М-K-063.
    #[must_use]
    pub fn count(&self, kind: NodeKind) -> usize {
        tally(self.nodes.iter(), kind)
    }
}

impl Partition2 {
    /// Число узлов вида `kind` — для текста панели. М-K-063.
    #[must_use]
    pub fn count(&self, kind: NodeKind) -> usize {
        tally(self.rows.iter().flatten(), kind)
    }
}

/// Сторона узла. М-K-060.
fn kind<E: From<Error>>(node: &NodePoly, cancel: &dyn Cancel) -> Result<NodeKind, E> {
    let d = match node {
        NodePoly::Poly(d) => d,
        NodePoly::Degenerate(reason) => return Ok(NodeKind::Degenerate(*reason)),
    };
    Ok(match count(d, cancel)? {
        None => NodeKind::Degenerate(Degeneracy::ZeroPolynomial),
        Some(r) if r.degree == 0 => NodeKind::NoRoots,
        Some(r) => match r.stability() {
            Stability::Stable => NodeKind::Stable,
            Stability::Boundary => NodeKind::Boundary,
            Stability::Unstable(_) => NodeKind::Unstable,
        },
    })
}

/// Узел вместе с η.
fn eta_node<E: From<Error>>(
    node: &NodePoly,
    eta: &impl Fn(&Bounded) -> Option<f64>,
    cancel: &dyn Cancel,
) -> Result<EtaNode, E> {
    let kind = kind::<E>(node, cancel)?;
    let eta = match (kind, node) {
        // Знак решён точно, а у числа по корням остался бы шум или −0.
        (NodeKind::Boundary, _) => Some(0.0),
        (NodeKind::Stable | NodeKind::Unstable, NodePoly::Poly(d)) => eta(d),
        _ => None,
    };
    // Поиск корней мог прерваться сам: такой узел в ответ не идёт.
    poll(cancel)?;
    Ok(EtaNode { kind, eta })
}

/// Точка границы между узлами с разными сторонами. М-K-061, М-K-062.
///
/// Деление пополам до |x₂ − x₁| ≤ 10⁻¹⁴·max(|x₂|, min(1, h)), h — расстояние
/// между соседними узлами сетки. `None` — внутри встретился узел без стороны.
fn crossing<E>(
    (mut x1, from): (f64, NodeKind),
    (mut x2, to): (f64, NodeKind),
    side: impl Fn(f64) -> Result<NodeKind, E>,
) -> Result<Option<f64>, E> {
    if from == NodeKind::Boundary {
        return Ok(Some(x1));
    }
    if to == NodeKind::Boundary {
        return Ok(Some(x2));
    }
    let scale = (x2 - x1).abs().min(1.0);
    loop {
        // Половины складываются: разность концов могла бы переполниться.
        let middle = 0.5 * x1 + 0.5 * x2;
        // Совпасть с концом середина может только у субнормальных чисел: там
        // допуск округляется до нуля.
        let close = (x2 - x1).abs() <= 1e-14 * x2.abs().max(scale);
        if close || middle == x1 || middle == x2 {
            return Ok(Some(middle));
        }
        match side(middle)? {
            NodeKind::Boundary => return Ok(Some(middle)),
            k if k == from => x1 = middle,
            k if k == to => x2 = middle,
            _ => return Ok(None),
        }
    }
}

/// D-разбиение по одной величине. М-K-061.
///
/// `node(x)` собирает многочлен, `eta(d)` считает η по корням. Граница — узел с
/// η = 0 или точка между соседними узлами с разными знаками η.
///
/// # Errors
/// Ошибка сборки узла прекращает обход (О-17); [`Error::Cancelled`] — отмена;
/// ошибки [`Grid::nodes`].
pub fn partition_1d<E: From<Error> + Send>(
    grid: &Grid,
    node: impl Fn(f64) -> Result<NodePoly, E> + Sync,
    eta: impl Fn(&Bounded) -> Option<f64> + Sync,
    cancel: &dyn Cancel,
) -> Result<Partition1, E> {
    partition_1d_in_portions(grid, node, eta, cancel, |_, _| {})
}

/// То же, что [`partition_1d`], с отдачей готовых узлов по ходу счёта. М-K-061.
///
/// `ready` получает номер первого узла порции и её узлы: по порядку, без
/// пропусков, в потоке вызвавшего. Числа от приёмника и размера порции не
/// зависят. Границы ищутся после всех узлов и есть только в ответе. При ошибке
/// и отмене отданные узлы недействительны.
///
/// # Errors
/// Как у [`partition_1d`].
pub fn partition_1d_in_portions<E: From<Error> + Send>(
    grid: &Grid,
    node: impl Fn(f64) -> Result<NodePoly, E> + Sync,
    eta: impl Fn(&Bounded) -> Option<f64> + Sync,
    cancel: &dyn Cancel,
    mut ready: impl FnMut(usize, &[EtaNode]),
) -> Result<Partition1, E> {
    let cancel = &Latch::new(cancel);
    let x = grid.nodes()?;
    let mut nodes: Vec<EtaNode> = Vec::with_capacity(x.len());
    while nodes.len() < x.len() {
        let start = nodes.len();
        let size = (x.len() - start).min(PER_THREAD * threads());
        nodes.extend(map_ordered::<_, E>(size, |i| {
            poll(cancel)?;
            eta_node(&node(x[start + i])?, &eta, cancel)
        })?);
        ready(start, &nodes[start..]);
    }
    let side = |x: f64| -> Result<NodeKind, E> {
        poll(cancel)?;
        kind(&node(x)?, cancel)
    };
    let found = map_ordered::<_, E>(x.len(), |i| {
        let here = nodes[i].kind;
        let next = nodes.get(i + 1);
        if here == NodeKind::Boundary {
            // Внутренние узлы отрезка границы не выводятся.
            let boundary = |n: Option<&EtaNode>| n.is_some_and(|n| n.kind == here);
            let inner = boundary(next) && boundary(i.checked_sub(1).and_then(|i| nodes.get(i)));
            return Ok((!inner).then_some(x[i]));
        }
        match next {
            Some(next) if opposite(here, next.kind) => {
                crossing((x[i], here), (x[i + 1], next.kind), side)
            }
            _ => Ok(None),
        }
    })?;
    Ok(Partition1 { x, nodes, boundaries: found.into_iter().flatten().collect() })
}

/// Знаки η строго разные.
fn opposite(a: NodeKind, b: NodeKind) -> bool {
    matches!(
        (a, b),
        (NodeKind::Stable, NodeKind::Unstable) | (NodeKind::Unstable, NodeKind::Stable)
    )
}

/// Ребро сетки: от узла (i, j) вдоль A или вдоль B.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Edge {
    j: usize,
    i: usize,
    along_b: bool,
}

/// Рёбра клетки (i, j): снизу, справа, сверху, слева. Вершины v₀…v₃ — против
/// часовой стрелки от (i, j). М-K-062.
fn cell_edges(i: usize, j: usize) -> [Edge; 4] {
    [
        Edge { i, j, along_b: false },
        Edge { i: i + 1, j, along_b: true },
        Edge { i, j: j + 1, along_b: false },
        Edge { i, j, along_b: true },
    ]
}

/// Пары рёбер, соединяемые отрезками; `None` — спорная клетка не разрешена.
/// Биты `inside` — вершины с η > 0. М-K-062: метод квадратов.
fn squares(inside: [bool; 4], center: Option<f64>) -> Option<&'static [(usize, usize)]> {
    let code = inside.iter().rev().fold(0, |c, &x| 2 * c + u8::from(x));
    // Спорная клетка: при η > 0 в центре устойчивые углы соединены через него.
    // Ноль и NaN её не решают.
    let center = center.filter(|c| c.abs() > 0.0).map(|c| c > 0.0);
    Some(match code {
        1 | 14 => &[(3, 0)],
        2 | 13 => &[(0, 1)],
        3 | 12 => &[(3, 1)],
        4 | 11 => &[(1, 2)],
        6 | 9 => &[(0, 2)],
        7 | 8 => &[(2, 3)],
        5 | 10 => {
            if center? == (code == 5) {
                &[(0, 1), (2, 3)]
            } else {
                &[(3, 0), (1, 2)]
            }
        }
        _ => &[],
    })
}

/// D-разбиение по двум величинам. М-K-062.
///
/// `node(a, b)` собирает многочлен, `eta(d)` считает η по корням. Точка границы
/// на ребре находится делением пополам, общая точка двух клеток — одна.
///
/// # Errors
/// Как у [`partition_1d`].
pub fn partition_2d<E: From<Error> + Send>(
    a: &Grid,
    b: &Grid,
    node: impl Fn(f64, f64) -> Result<NodePoly, E> + Sync,
    eta: impl Fn(&Bounded) -> Option<f64> + Sync,
    cancel: &dyn Cancel,
) -> Result<Partition2, E> {
    partition_2d_in_rows(a, b, node, eta, cancel, |_, _| {})
}

/// То же, что [`partition_2d`], с отдачей готовых строк по ходу счёта. М-K-062.
///
/// `ready` получает номер строки j и её узлы, как в
/// [`partition_1d_in_portions`]. Отрезки границы есть только в ответе.
///
/// # Errors
/// Как у [`partition_1d`].
pub fn partition_2d_in_rows<E: From<Error> + Send>(
    a: &Grid,
    b: &Grid,
    node: impl Fn(f64, f64) -> Result<NodePoly, E> + Sync,
    eta: impl Fn(&Bounded) -> Option<f64> + Sync,
    cancel: &dyn Cancel,
    mut ready: impl FnMut(usize, &[EtaNode]),
) -> Result<Partition2, E> {
    let cancel = &Latch::new(cancel);
    let (a, b) = (a.nodes()?, b.nodes()?);
    let width = a.len();
    let mut rows: Vec<Vec<EtaNode>> = Vec::with_capacity(b.len());
    for (j, &y) in b.iter().enumerate() {
        let row = map_ordered::<_, E>(width, |i| {
            poll(cancel)?;
            eta_node(&node(a[i], y)?, &eta, cancel)
        })?;
        ready(j, &row);
        rows.push(row);
    }
    let corners =
        |i: usize, j: usize| [rows[j][i], rows[j][i + 1], rows[j + 1][i + 1], rows[j + 1][i]];

    // Клетки, через которые проходит граница, и нужные рёбра.
    let mut unresolved = Vec::new();
    let mut lines: Vec<((usize, usize), Edge, Edge)> = Vec::new();
    for j in 0..b.len() - 1 {
        for i in 0..width - 1 {
            let v = corners(i, j);
            if !v.iter().all(|x| x.kind.has_side()) {
                continue;
            }
            // Знак η в центре c = (v₀ + v₁ + v₂ + v₃)/4 — это знак суммы.
            let sum = v.iter().try_fold(0.0, |s, x| x.eta.map(|e| s + e));
            let inside = v.map(|x| x.kind == NodeKind::Stable);
            let edges = cell_edges(i, j);
            match squares(inside, sum) {
                Some(pairs) => {
                    lines.extend(pairs.iter().map(|&(p, q)| ((i, j), edges[p], edges[q])));
                }
                None => unresolved.push((i, j)),
            }
        }
    }

    let mut points: BTreeMap<Edge, Option<(f64, f64)>> =
        lines.iter().flat_map(|&(_, p, q)| [(p, None), (q, None)]).collect();
    let keys: Vec<Edge> = points.keys().copied().collect();
    let found = map_ordered::<_, E>(keys.len(), |k| {
        let Edge { i, j, along_b } = keys[k];
        let from = rows[j][i].kind;
        let side = |x: f64, y: f64| -> Result<NodeKind, E> {
            poll(cancel)?;
            kind(&node(x, y)?, cancel)
        };
        if along_b {
            let ends = ((b[j], from), (b[j + 1], rows[j + 1][i].kind));
            crossing(ends.0, ends.1, |y| side(a[i], y)).map(|y| y.map(|y| (a[i], y)))
        } else {
            let ends = ((a[i], from), (a[i + 1], rows[j][i + 1].kind));
            crossing(ends.0, ends.1, |x| side(x, b[j])).map(|x| x.map(|x| (x, b[j])))
        }
    })?;
    points.extend(keys.into_iter().zip(found));

    let mut segments = Vec::with_capacity(lines.len());
    for (cell, p, q) in lines {
        match (points[&p], points[&q]) {
            // Граница лишь касается вершины: отрезка нет, вершина уже отмечена.
            (Some(p), Some(q)) if p == q => {}
            (Some(p), Some(q)) => segments.push([p, q]),
            _ => unresolved.push(cell),
        }
    }
    unresolved.sort_unstable_by_key(|&(i, j)| (j, i));
    unresolved.dedup();
    Ok(Partition2 { a, b, rows, segments, unresolved })
}
