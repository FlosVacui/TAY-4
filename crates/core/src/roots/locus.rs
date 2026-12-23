//! Корневой годограф: точки по узлам параметра (М-C-030…033), ветви
//! (М-K-021) и пересечения мнимой оси (М-K-022).
//!
//! Параметр — буква A или коэффициент K: ядро получает готовые узлы и функцию
//! «значение → характеристический многочлен». Корни в каждом узле ищутся с
//! нуля, без прогрева соседними (М-C-031), поэтому узел не зависит ни от
//! шага, ни от числа потоков.

use core::sync::atomic::{AtomicBool, Ordering};

use super::{Root, Roots, Side, Status};
use crate::cancel::Cancel;
use crate::complex::Complex;
use crate::error::{Error, Result};
use crate::poly::Bounded;

/// Метод поиска корней: [`super::find`] или [`super::compat::find`].
pub type Finder = fn(&Bounded) -> Result<Roots>;

/// Узлов в порции — не больше.
const MAX_PORTION: usize = 256;

/// Узлов в порции при `order` корнях: время узла растёт примерно как n², и
/// порция должна занимать десятки миллисекунд даже на порядке 60. На ответ
/// размер порции не влияет.
pub(super) fn portion_size(order: usize, threads: usize) -> usize {
    let per_thread = (4096 / (order * order).max(1)).max(1);
    per_thread.saturating_mul(threads).min(MAX_PORTION)
}

/// Потоков в пуле вызвавшего.
fn threads() -> usize {
    #[cfg(feature = "parallel")]
    return rayon::current_num_threads();
    #[cfg(not(feature = "parallel"))]
    1
}

/// Годограф: значения параметра и корни в них. М-C-031.
#[derive(Clone, Debug, PartialEq)]
pub struct Locus {
    values: Vec<f64>,
    roots: Vec<Roots>,
}

/// Корни во всех узлах `values`. М-C-031.
///
/// `system` собирает многочлен при значении параметра. Отмена — не отказ:
/// остаются узлы от первого до последнего посчитанного подряд, нулевой узел
/// считается всегда (FR-ROO-008). С признаком сборки `parallel` узлы считаются
/// в потоках `rayon`, результат тот же до бита.
///
/// # Errors
/// Отказ сборки или поиска в узле с наименьшим номером (FR-ROO-007): годографа
/// тогда нет.
pub fn locus<E: From<Error> + Send>(
    values: &[f64],
    system: impl Fn(f64) -> core::result::Result<Bounded, E> + Sync,
    finder: Finder,
    cancel: &dyn Cancel,
) -> core::result::Result<Locus, E> {
    locus_in_portions(values, system, finder, cancel, |_, _| {})
}

/// То же, что [`locus`], с отдачей готовых узлов по ходу счёта. М-C-031.
///
/// `ready` получает номер первого узла порции и её корни. Порции идут по
/// порядку, без пропусков, в потоке вызвавшего; вместе они составляют ответ.
/// Размер порции зависит от порядка и числа потоков.
/// При отказе отданные порции недействительны: годографа нет (FR-ROO-007).
///
/// # Errors
/// Как у [`locus`].
pub fn locus_in_portions<E: From<Error> + Send>(
    values: &[f64],
    system: impl Fn(f64) -> core::result::Result<Bounded, E> + Sync,
    finder: Finder,
    cancel: &dyn Cancel,
    mut ready: impl FnMut(usize, &[Roots]),
) -> core::result::Result<Locus, E> {
    // Ответ «отменено» окончателен для всех потоков
    let stopped = AtomicBool::new(false);
    let node = |k: usize| -> Option<core::result::Result<Roots, E>> {
        if k > 0 {
            if stopped.load(Ordering::Relaxed) {
                return None;
            }
            if cancel.is_cancelled() {
                stopped.store(true, Ordering::Relaxed);
                return None;
            }
        }
        Some(system(values[k]).and_then(|p| finder(&p).map_err(E::from)))
    };
    let mut roots: Vec<Roots> = Vec::with_capacity(values.len());
    // первая порция — один узел: по нему виден порядок
    let mut size = 1;
    while roots.len() < values.len() {
        let start = roots.len();
        let end = values.len().min(start + size);
        for r in portion(start..end, node).map_while(|r| r) {
            roots.push(r?);
        }
        if roots.len() > start {
            ready(start, &roots[start..]);
        }
        if roots.len() < end {
            break;
        }
        size = portion_size(roots[start].as_slice().len(), threads());
    }
    Ok(Locus { values: values[..roots.len()].to_vec(), roots })
}

/// Узлы порции по порядку номеров.
#[cfg(feature = "parallel")]
fn portion<T: Send>(
    range: core::ops::Range<usize>,
    node: impl Fn(usize) -> T + Sync + Send,
) -> impl Iterator<Item = T> {
    use rayon::prelude::*;
    range.into_par_iter().map(node).collect::<Vec<T>>().into_iter()
}

/// Узлы порции по порядку номеров.
#[cfg(not(feature = "parallel"))]
fn portion<T>(
    range: core::ops::Range<usize>,
    node: impl Fn(usize) -> T,
) -> impl Iterator<Item = T> {
    range.map(node)
}

/// Начальные границы осей окна годографа. М-C-032.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisLimits {
    /// Наименьшая Re.
    pub x_min: f64,
    /// Наибольшая Re.
    pub x_max: f64,
    /// Наименьшая Im.
    pub y_min: f64,
    /// Наибольшая Im.
    pub y_max: f64,
}

/// Непрерывная ветвь годографа. М-K-021.
#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    /// Корни в узлах 0, 1, 2… Ветвь короче годографа, если порядок упал.
    pub roots: Vec<Root>,
}

/// Куда ветвь уходит через мнимую ось. М-K-022.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Вправо.
    Right,
    /// Влево.
    Left,
    /// Корень попал в узле на ось и вернулся: касание, а не пересечение.
    Touch,
}

/// Пересечение или касание мнимой оси одной ветвью. М-K-022.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing {
    /// Значение параметра.
    pub value: f64,
    /// Корень в этой точке: ω = |im|. Пара ±jω даёт два события.
    pub root: Root,
    /// Направление этой ветви. Об устойчивости всей системы оно не говорит.
    pub direction: Direction,
    /// Номер ветви.
    pub branch: usize,
    /// Номера узлов, между которыми лежит событие.
    pub nodes: (usize, usize),
}

impl Locus {
    /// Посчитанные значения параметра. Последнее — текущее значение после
    /// счёта (М-C-030).
    #[must_use]
    pub fn values(&self) -> &[f64] {
        &self.values
    }

    /// Корни в узлах, по одному набору на значение. М-C-031.
    #[must_use]
    pub fn roots(&self) -> &[Roots] {
        &self.roots
    }

    /// Точки: номер узла, значение параметра, корень. М-C-031.
    pub fn points(&self) -> impl Iterator<Item = (usize, f64, &Root)> {
        let nodes = self.values.iter().zip(&self.roots).enumerate();
        nodes.flat_map(|(k, (&a, r))| r.as_slice().iter().map(move |z| (k, a, z)))
    }

    /// Во всех узлах поиск удался? Если нет — одно сообщение после счёта.
    /// М-C-031, п. 3.
    #[must_use]
    pub fn converged(&self) -> bool {
        self.roots.iter().all(|r| r.status() != Status::NotConverged)
    }

    /// Границы осей при первом построении: далёкие корни (|re| ≥ 10 или
    /// |im| ≥ 10) не учитываются. М-C-032.
    #[must_use]
    pub fn axis_limits(&self) -> AxisLimits {
        let start = AxisLimits { x_min: -3.0, x_max: 2.0, y_min: -0.5, y_max: 2.0 };
        let near = |z: &Complex| z.re.abs() < 10.0 && z.im.abs() < 10.0;
        self.points().map(|(_, _, r)| r.z).filter(near).fold(start, |l, z| AxisLimits {
            x_min: l.x_min.min(1.05 * z.re),
            x_max: l.x_max.max(1.05 * z.re),
            y_min: l.y_min,
            y_max: l.y_max.max(1.05 * z.im.abs()),
        })
    }

    /// Ветви: соседние наборы сопоставлены по наименьшей сумме квадратов
    /// расстояний. Ветвей столько, сколько корней в нулевом узле; если порядок
    /// упал, лишние заканчиваются, новые не начинаются. М-K-021.
    #[must_use]
    pub fn branches(&self) -> Vec<Branch> {
        let Some((first, others)) = self.roots.split_first() else { return Vec::new() };
        let mut branches: Vec<Branch> =
            first.as_slice().iter().map(|&r| Branch { roots: vec![r] }).collect();
        let mut alive: Vec<usize> = (0..branches.len()).collect();
        for next in others {
            let next = next.as_slice();
            let ends: Vec<Complex> =
                alive.iter().filter_map(|&b| branches[b].roots.last()).map(|r| r.z).collect();
            let target = assign(&ends, &places(next));
            let mut still = Vec::with_capacity(alive.len());
            for (&b, t) in alive.iter().zip(target) {
                if let Some(t) = t {
                    branches[b].roots.push(next[t]);
                    still.push(b);
                }
            }
            alive = still;
        }
        branches
    }

    /// Пересечения мнимой оси всеми ветвями, по возрастанию номера ветви и
    /// номера узла. М-K-022.
    ///
    /// Событие — смена стороны корня между узлами; узел, где корень на оси
    /// (|re| ≤ r), стороны не имеет. Внутри скобки — деление пополам до
    /// 10⁻¹⁴·max(1, |K|) или до попадания корня на ось. Касание видно, только
    /// если корень оказался на оси в узле; два пересечения одной ветви между
    /// соседними узлами не видны. Устойчивость всей системы по обе стороны
    /// решает точный счёт правых корней (М-D-008), здесь его нет.
    ///
    /// # Errors
    /// Отказ сборки или поиска корней внутри скобки; [`Error::Cancelled`] —
    /// отмена: неполный список событий был бы неотличим от полного.
    pub fn crossings<E: From<Error>>(
        &self,
        branches: &[Branch],
        system: impl Fn(f64) -> core::result::Result<Bounded, E>,
        finder: Finder,
        cancel: &dyn Cancel,
    ) -> core::result::Result<Vec<Crossing>, E> {
        let solve = |value: f64| -> core::result::Result<Roots, E> {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled.into());
            }
            finder(&system(value)?).map_err(E::from)
        };
        let mut events = Vec::new();
        for (index, branch) in branches.iter().enumerate() {
            let mut last: Option<(usize, Side)> = None;
            for (k, root) in branch.roots.iter().enumerate() {
                let side = root.side();
                if side == Side::Axis {
                    continue;
                }
                let found = match last {
                    Some((from, before)) if before != side => {
                        let direction =
                            if side == Side::Right { Direction::Right } else { Direction::Left };
                        let start = branch.roots[from].z;
                        let (value, root) = self.refine((from, k), start, before, &solve)?;
                        Some((from, value, root, direction))
                    }
                    Some((from, _)) if k > from + 1 => {
                        let on_axis = branch.roots[from + 1];
                        Some((from, self.values[from + 1], on_axis, Direction::Touch))
                    }
                    _ => None,
                };
                if let Some((from, value, root, direction)) = found {
                    let nodes = (from, k);
                    events.push(Crossing { value, root, direction, branch: index, nodes });
                }
                last = Some((k, side));
            }
        }
        Ok(events)
    }

    /// Деление пополам между узлами `nodes`; `start` — корень ветви в левом.
    fn refine<E>(
        &self,
        nodes: (usize, usize),
        start: Complex,
        before: Side,
        solve: &impl Fn(f64) -> core::result::Result<Roots, E>,
    ) -> core::result::Result<(f64, Root), E> {
        let (mut low, mut high) = (self.values[nodes.0], self.values[nodes.1]);
        let first = self.roots[nodes.0].as_slice();
        let mut left = places(first);
        let mut track = left.iter().position(|z| *z == start).unwrap_or(0);
        let mut best = (low, first[track]);
        loop {
            let middle = low + (high - low) / 2.0;
            let set = solve(middle)?;
            let z = places(set.as_slice());
            // порядок упал внутри скобки: остаётся последняя найденная точка
            let Some(i) = assign(&left, &z).get(track).copied().flatten() else {
                return Ok(best);
            };
            let root = set.as_slice()[i];
            best = (middle, root);
            let narrow = (high - low).abs() <= 1e-14 * high.abs().max(1.0);
            if narrow || root.side() == Side::Axis {
                return Ok(best);
            }
            if root.side() == before {
                (low, left, track) = (middle, z, i);
            } else {
                high = middle;
            }
        }
    }
}

fn places(roots: &[Root]) -> Vec<Complex> {
    roots.iter().map(|r| r.z).collect()
}

/// Число знаков после точки у значения параметра выбранной точки. М-C-033.
#[must_use]
pub fn value_decimals(value: f64) -> u32 {
    match value.abs() {
        a if a < 1.0 => 4,
        a if a < 10.0 => 3,
        _ => 2,
    }
}

/// Назначение: каждому `from[i]` — номер в `to` или `None`, если точек в `to`
/// меньше. Сумма квадратов расстояний наименьшая. М-K-021.
pub(super) fn assign(from: &[Complex], to: &[Complex]) -> Vec<Option<usize>> {
    let (n, m) = (from.len(), to.len());
    if n == 0 || m == 0 {
        return vec![None; n];
    }
    // общий масштаб: квадраты не переполняются
    let size = |z: &Complex| z.re.abs().max(z.im.abs());
    let top = from.iter().chain(to).map(size).fold(f64::MIN_POSITIVE, f64::max);
    let cost = |i: usize, j: usize| {
        let x = from[i].re / top - to[j].re / top;
        let y = from[i].im / top - to[j].im / top;
        x * x + y * y
    };
    if n > m {
        let mut out = vec![None; n];
        for (j, i) in hungarian(m, n, |j, i| cost(i, j)).into_iter().enumerate() {
            out[i] = Some(j);
        }
        return out;
    }
    // Если ближайшие точки у всех разные, это уже наименьшая сумма
    let nearest = |i: usize| (1..m).fold(0, |b, j| if cost(i, j) < cost(i, b) { j } else { b });
    let greedy: Vec<usize> = (0..n).map(nearest).collect();
    let mut taken = vec![false; m];
    let distinct = greedy.iter().all(|&j| !core::mem::replace(&mut taken[j], true));
    let found = if distinct { greedy } else { hungarian(n, m, cost) };
    found.into_iter().map(Some).collect()
}

/// Венгерский алгоритм с потенциалами, строк n ≤ m столбцов. Возвращает
/// столбец каждой строки.
pub(super) fn hungarian(n: usize, m: usize, cost: impl Fn(usize, usize) -> f64) -> Vec<usize> {
    // Строки и столбцы — с единицы; столбец 0 — начало дополняющего пути
    let (mut u, mut v) = (vec![0.0; n + 1], vec![0.0; m + 1]);
    let mut row_of = vec![0_usize; m + 1];
    for i in 1..=n {
        row_of[0] = i;
        let mut j0 = 0;
        let mut least = vec![f64::INFINITY; m + 1];
        let mut way = vec![0_usize; m + 1];
        let mut used = vec![false; m + 1];
        while row_of[j0] != 0 {
            used[j0] = true;
            let i0 = row_of[j0];
            let (mut delta, mut j1) = (f64::INFINITY, 0);
            for j in (1..=m).filter(|&j| !used[j]) {
                let c = cost(i0 - 1, j - 1) - u[i0] - v[j];
                if c < least[j] {
                    (least[j], way[j]) = (c, j0);
                }
                if least[j] < delta {
                    (delta, j1) = (least[j], j);
                }
            }
            for j in 0..=m {
                if used[j] {
                    u[row_of[j]] += delta;
                    v[j] -= delta;
                } else {
                    least[j] -= delta;
                }
            }
            j0 = j1;
        }
        while j0 != 0 {
            row_of[j0] = row_of[way[j0]];
            j0 = way[j0];
        }
    }
    let mut out = vec![0; n];
    for j in (1..=m).filter(|&j| row_of[j] != 0) {
        out[row_of[j] - 1] = j - 1;
    }
    out
}
