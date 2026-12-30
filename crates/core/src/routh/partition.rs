//! D-разбиение по одной и по двум величинам (М-K-060…063).
//!
//! Сторона границы решается Раусом: η > 0 ⇔ R₊ = R₀ = 0, η = 0 ⇔ R₊ = 0 и
//! R₀ > 0. Это точнее, чем знак η по корням: у самой границы он тонет в их
//! погрешности. Само число η (график, центр спорной клетки) даёт вызывающая
//! сторона.

use std::collections::BTreeMap;

use super::sweep::{Degeneracy, NodePoly, count, map_ordered};
use super::{Stability, poll};
use crate::cancel::{Cancel, Latch};
use crate::error::Error;
use crate::grid::Grid;
use crate::poly::Bounded;
use crate::quality::{Crossing, Direction, Escape, LocusNode, critical, stands_on_axis};
use crate::roots::find;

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
    /// Номера соседних узлов, между которыми граница возможна, но не определена:
    /// [`crate::quality::Critical::unresolved`].
    pub unresolved: Vec<(usize, usize)>,
    /// Уходы корня через бесконечность, как у годографа. Граница среди них — и в
    /// [`Partition1::boundaries`].
    pub escapes: Vec<Escape>,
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
    /// клетки — ноль или неизвестна, внутри ребра встретился узел без стороны либо
    /// граница проходит так, что по углам её не видно, — дважды через одно ребро,
    /// сразу за узлом на границе или петлёй внутри клетки.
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
///
/// Если η так мало, что пара могла бы стоять на оси, решают сами корни, как у годографа:
/// по Раусу сторона такой пары — округление коэффициентов (R-bug010-9).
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
    if let (Some(value), NodePoly::Poly(d)) = (eta, node)
        && kind != NodeKind::Boundary
        && value.abs() <= NEGLIGIBLE * root_bound(d)
    {
        match find(d, cancel) {
            Ok(roots) if stands_on_axis(&LocusNode::new(0.0, &roots)) => {
                return Ok(EtaNode { kind: NodeKind::Boundary, eta: Some(0.0) });
            }
            Err(Error::Cancelled) => return Err(Error::Cancelled.into()),
            _ => {}
        }
    }
    Ok(EtaNode { kind, eta })
}

/// Меньшая доля наибольшего корня у η — повод спросить сами корни. С запасом к точности,
/// с которой пара считается стоящей на оси.
const NEGLIGIBLE: f64 = 1e-9;

/// Не меньше модуля любого корня (оценка Коши).
fn root_bound(d: &Bounded) -> f64 {
    let c = d.poly().coeffs();
    let lead = c[0].to_f64().abs();
    1.0 + c.iter().skip(1).map(|x| x.to_f64().abs() / lead).fold(0.0, f64::max)
}

/// Точка границы между узлами с разными сторонами. М-K-061, М-K-062.
///
/// Деление пополам до |x₂ − x₁| ≤ 10⁻¹⁴·max(|x₂|, min(1, h)), h — расстояние
/// между соседними узлами сетки. `None` — внутри встретился узел без стороны.
pub(super) fn crossing<E>(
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
    let ends = (x1, x2);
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
        let around = || -> Result<[NodeKind; 2], E> {
            let away = NEAR * (ends.1 - ends.0);
            Ok([side(middle - away)?, side(middle + away)?])
        };
        match side(middle)? {
            // Корень лишь коснулся оси или прошёл через неё у системы, которая и так
            // неустойчива: граница дальше
            NodeKind::Boundary => match around()? {
                [_, after] if after == from => x1 = middle,
                [before, _] if before == to => x2 = middle,
                _ => return Ok(Some(middle)),
            },
            k if k == from => x1 = middle,
            k if k == to => x2 = middle,
            // Ушли все корни: граница здесь, если по обе стороны от этой точки разное
            NodeKind::NoRoots => return Ok((around()? == [from, to]).then_some(middle)),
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
    partition_1d_in_portions(grid, &node, &node, eta, cancel, |_, _| {})
}

/// То же, что [`partition_1d`], с отдачей готовых узлов по ходу счёта. М-K-061.
///
/// `ready` получает номер первого узла порции и её узлы: по порядку, без
/// пропусков, в потоке вызвавшего. Числа от приёмника и размера порции не
/// зависят. Границы ищутся после всех узлов и есть только в ответе. При ошибке
/// и отмене отданные узлы недействительны.
///
/// `beyond(x)` — то же, что `node(x)`, но и там, где системы нет, а многочлен есть:
/// 1 + R·G = 0. По нему ищутся границы, которых не видно по узлам: одно значение,
/// при котором система не собирается, соседей не прячет. М-B-034.
///
/// # Errors
/// Как у [`partition_1d`].
pub fn partition_1d_in_portions<E: From<Error> + Send>(
    grid: &Grid,
    node: impl Fn(f64) -> Result<NodePoly, E> + Sync,
    beyond: impl Fn(f64) -> Result<NodePoly, E> + Sync,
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
    // деление пополам приходит и туда, где 1 + R·G = 0
    let side = |x: f64| -> Result<NodeKind, E> {
        poll(cancel)?;
        kind(&beyond(x)?, cancel)
    };
    let mut found = map_ordered::<_, E>(x.len(), |i| {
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
    let hidden = hidden(&x, &beyond, cancel)?;
    // Узел отнесён к границе по корням, а по Раусу — нет: медленная пара бывает рядом с
    // осью, а не на ней, и место точнее знает поиск
    let mut boundaries: Vec<f64> = Vec::new();
    for (i, b) in found.drain(..).enumerate().filter_map(|(i, b)| Some((i, b?))) {
        let near = |(step, value): &&(usize, f64)| {
            let width = NEAR * (x[step + 1] - x[*step]).abs();
            (*step == i || step + 1 == i) && (value - b).abs() <= width
        };
        let place = hidden.boundaries.iter().find(near).map(|h| h.1);
        let by_roots = nodes[i].kind == NodeKind::Boundary && side(b)? != NodeKind::Boundary;
        boundaries.push(place.filter(|_| by_roots).unwrap_or(b));
    }
    // найденное по знакам остаётся до бита, добавляется только то, чего по ним не видно
    let own = boundaries.clone();
    for &(step, value) in &hidden.boundaries {
        let near = NEAR * (x[step + 1] - x[step]).abs();
        if !own.iter().any(|b| (b - value).abs() <= near) {
            boundaries.push(value);
        }
    }
    let falling = x.first() > x.last();
    boundaries.sort_by(|a, b| if falling { b.total_cmp(a) } else { a.total_cmp(b) });
    let Hidden { unresolved, escapes, .. } = hidden;
    Ok(Partition1 { x, nodes, boundaries, unresolved, escapes })
}

/// Ближе этой доли шага две границы — одна, найденная двумя способами.
const NEAR: f64 = 1e-6;

/// Корни в узле линии.
#[derive(Clone)]
enum Found {
    Roots(LocusNode),
    /// Многочлена нет: система вырождена.
    Bare,
    /// Корни не разделились.
    Lost,
}

/// Границы устойчивости вдоль линии узлов: номер шага и значение.
#[derive(Default)]
struct Hidden {
    boundaries: Vec<(usize, f64)>,
    unresolved: Vec<(usize, usize)>,
    escapes: Vec<Escape>,
}

/// Событие, за которым система устойчива с одной стороны и не устойчива с другой, либо
/// точка, где она стоит на самой границе.
fn is_border(e: &Crossing) -> bool {
    let of = |s: Stability| [e.before, e.after].map(|c| c.stability() == s);
    match e.direction {
        // корень стоит на оси: с одной стороны граница, с другой — нет
        Direction::OnAxis => {
            let [a, b] = of(Stability::Boundary);
            a != b
        }
        Direction::Touch => of(Stability::Stable) == [true, true],
        _ => e.boundary().is_some(),
    }
}

/// Все границы на линии узлов `x`, а не только видимые по знакам η в них: узел может
/// стоять на границе, а две границы — попасть в один шаг. Ищет тот же поиск, что у
/// годографа ([`critical`]), поэтому окна отвечают одинаково. М-K-061, BUG-013.
///
/// Линия делится на участки у узлов, где многочлена нет. От такого узла участок
/// начинается на [`NEAR`] шага в сторону: само вырождение границей не считается. Там, где
/// 1 + R·G = 0, многочлен есть, и линия не рвётся.
fn hidden<E: From<Error> + Send>(
    x: &[f64],
    node: &(impl Fn(f64) -> Result<NodePoly, E> + Sync),
    cancel: &dyn Cancel,
) -> Result<Hidden, E> {
    let mut out = Hidden::default();
    let roots_at = |x: f64| -> Result<Found, E> {
        poll(cancel)?;
        let NodePoly::Poly(d) = node(x)? else { return Ok(Found::Bare) };
        match find(&d, cancel) {
            Ok(roots) => Ok(Found::Roots(LocusNode::new(x, &roots))),
            Err(Error::Cancelled) => Err(Error::Cancelled.into()),
            // корней в самом узле нет только у нулевого многочлена
            Err(Error::ZeroPolynomial) => Ok(Found::Bare),
            Err(_) => Ok(Found::Lost),
        }
    };
    let at = map_ordered::<_, E>(x.len(), |i| roots_at(x[i]))?;
    let bare = |k: &Found| matches!(k, Found::Bare);
    // номер шага у каждого значения участка
    let mut parts: Vec<Vec<(usize, f64, Option<usize>)>> = vec![Vec::new()];
    for (i, k) in at.iter().enumerate() {
        if !bare(k) {
            let step = i.min(x.len().saturating_sub(2));
            if let Some(part) = parts.last_mut() {
                part.push((step, x[i], Some(i)));
            }
            continue;
        }
        if i > 0 && !bare(&at[i - 1]) {
            let near = x[i] + NEAR * (x[i - 1] - x[i]);
            if let Some(part) = parts.last_mut() {
                part.push((i - 1, near, None));
            }
        }
        parts.push(Vec::new());
        if at.get(i + 1).is_some_and(|k| !bare(k)) {
            let near = x[i] + NEAR * (x[i + 1] - x[i]);
            if let Some(part) = parts.last_mut() {
                part.push((i, near, None));
            }
        }
    }
    for mut part in parts {
        if part.len() < 2 {
            continue;
        }
        if part[0].1 > part[part.len() - 1].1 {
            part.reverse();
        }
        let roots = map_ordered::<_, E>(part.len(), |k| {
            let found = match part[k].2 {
                Some(i) => at[i].clone(),
                None => roots_at(part[k].1)?,
            };
            Ok(if let Found::Roots(node) = found { Some(node) } else { None })
        })?;
        // шаг между соседними значениями участка — меньший из их номеров
        let step = |k: usize| part[k].0.min(part[k + 1].0);
        let Some(nodes) = roots.into_iter().collect::<Option<Vec<_>>>() else {
            out.unresolved.extend((0..part.len() - 1).map(|k| (step(k), step(k) + 1)));
            continue;
        };
        let q = critical(&nodes, node, cancel)?;
        // без корней η не определена, и границей такой узел не бывает
        let empty = |value: f64, k: usize| {
            let near = NEAR * (nodes[k + 1].value - nodes[k].value).abs();
            nodes[k..k + 2].iter().any(|n| n.roots.is_empty() && (n.value - value).abs() <= near)
        };
        let events = q.events.iter().filter(|e| is_border(e)).map(|e| (e.value, e.nodes.0));
        let escapes = q.escapes.iter().filter(|e| e.boundary().is_some());
        out.boundaries.extend(escapes.map(|e| (step(e.nodes.0), e.value)));
        out.escapes.extend(q.escapes.iter().map(|e| {
            let k = step(e.nodes.0);
            Escape { nodes: (k, k + 1), ..*e }
        }));
        out.boundaries.extend(events.filter(|(v, k)| !empty(*v, *k)).map(|(v, k)| (step(k), v)));
        out.unresolved.extend(q.unresolved.iter().map(|u| (step(u.0), step(u.0) + 1)));
    }
    out.unresolved.sort_unstable();
    out.unresolved.dedup();
    Ok(out)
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
    partition_2d_in_rows(a, b, &node, &node, eta, cancel, |_, _| {})
}

/// То же, что [`partition_2d`], с отдачей готовых строк по ходу счёта. М-K-062.
///
/// `ready` получает номер строки j и её узлы, как в
/// [`partition_1d_in_portions`], и `beyond` — оттуда же. Отрезки границы есть только в
/// ответе.
///
/// # Errors
/// Как у [`partition_1d`].
pub fn partition_2d_in_rows<E: From<Error> + Send>(
    a: &Grid,
    b: &Grid,
    node: impl Fn(f64, f64) -> Result<NodePoly, E> + Sync,
    beyond: impl Fn(f64, f64) -> Result<NodePoly, E> + Sync,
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
            // деление пополам приходит и туда, где 1 + R·G = 0
            kind(&beyond(x, y)?, cancel)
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
    unresolved.extend(unseen(&a, &b, &rows, &beyond, cancel)?);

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

/// Клетки, где граница проходит иначе, чем видно по углам. Каждая линия сетки
/// просматривается целиком ([`hidden`]): на ребре с разными сторонами граница одна, с
/// одинаковыми — ни одной. Петлю внутри клетки выдаёт только её центр. BUG-013.
fn unseen<E: From<Error> + Send>(
    a: &[f64],
    b: &[f64],
    rows: &[Vec<EtaNode>],
    node: &(impl Fn(f64, f64) -> Result<NodePoly, E> + Sync),
    cancel: &dyn Cancel,
) -> Result<Vec<(usize, usize)>, E> {
    // номера шагов линии, где границ не столько, сколько говорят её концы
    let odd =
        |x: &[f64], kinds: &[NodeKind], line: &(dyn Fn(f64) -> Result<NodePoly, E> + Sync)| {
            let found = hidden(x, &line, cancel)?;
            let inner = |k: usize| {
                let near = NEAR * (x[k + 1] - x[k]).abs();
                let inside = |v: f64| (v - x[k]).abs() > near && (v - x[k + 1]).abs() > near;
                found.boundaries.iter().filter(|(s, v)| *s == k && inside(*v)).count()
            };
            let sided = |k: usize| kinds[k].has_side() && kinds[k + 1].has_side();
            let steps = (0..x.len() - 1).filter(|&k| {
                let expected = usize::from(opposite(kinds[k], kinds[k + 1]));
                sided(k) && (inner(k) != expected || found.unresolved.contains(&(k, k + 1)))
            });
            Ok::<_, E>(steps.collect::<Vec<usize>>())
        };
    let (width, height) = (a.len() - 1, b.len() - 1);
    let mut out = Vec::new();
    for (j, row) in rows.iter().enumerate() {
        let kinds: Vec<_> = row.iter().map(|n| n.kind).collect();
        for i in odd(a, &kinds, &|x| node(x, b[j]))? {
            out.extend(
                [j.checked_sub(1), (j < height).then_some(j)].into_iter().flatten().map(|j| (i, j)),
            );
        }
    }
    for (i, &x) in a.iter().enumerate() {
        let kinds: Vec<_> = rows.iter().map(|row| row[i].kind).collect();
        for j in odd(b, &kinds, &|y| node(x, y))? {
            out.extend(
                [i.checked_sub(1), (i < width).then_some(i)].into_iter().flatten().map(|i| (i, j)),
            );
        }
    }
    let center = map_ordered::<_, E>(width * height, |k| {
        poll(cancel)?;
        let (i, j) = (k % width, k / width);
        let corners = [rows[j][i], rows[j][i + 1], rows[j + 1][i], rows[j + 1][i + 1]];
        let first = corners[0].kind;
        if !matches!(first, NodeKind::Stable | NodeKind::Unstable)
            || corners.iter().any(|c| c.kind != first)
        {
            return Ok(None);
        }
        let middle = node(0.5 * a[i] + 0.5 * a[i + 1], 0.5 * b[j] + 0.5 * b[j + 1])?;
        Ok(opposite(first, kind::<E>(&middle, cancel)?).then_some((i, j)))
    })?;
    out.extend(center.into_iter().flatten());
    // угол без стороны: у такой клетки границу не строят
    let sided = |&(i, j): &(usize, usize)| {
        [rows[j][i], rows[j][i + 1], rows[j + 1][i], rows[j + 1][i + 1]]
            .iter()
            .all(|n| n.kind.has_side())
    };
    out.retain(sided);
    Ok(out)
}
