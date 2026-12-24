//! Корневой годограф: точки по узлам параметра (М-C-030…033) и ветви
//! (М-K-021). Пересечения мнимой оси ищет не он, а критическое усиление
//! (М-K-113, М-K-114).
//!
//! Параметр — буква A или коэффициент K: ядро получает готовые узлы
//! ([`crate::grid::Grid::nodes`], у годографа по K — сетка М-K-020) и функцию
//! «значение → характеристический многочлен». Корни в каждом узле ищутся с
//! нуля, без прогрева соседними (М-C-031), поэтому узел не зависит ни от
//! шага, ни от числа потоков.

use super::{Root, Roots, Status};
use crate::cancel::{Cancel, Latch};
use crate::complex::Complex;
use crate::error::{Error, Result};
use crate::poly::Bounded;

/// Метод поиска корней: [`super::find`] или [`super::compat::find`].
/// Отмену опрашивает сам на каждой итерации.
pub type Finder = fn(&Bounded, &dyn Cancel) -> Result<Roots>;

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
/// остаются узлы от первого до последнего посчитанного подряд (FR-ROO-008).
/// Прервать можно и нулевой узел: тогда годограф пуст. С признаком сборки `parallel` узлы считаются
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
    let cancel = &Latch::new(cancel);
    let node = |k: usize| -> Option<core::result::Result<Roots, E>> {
        if cancel.is_cancelled() {
            return None;
        }
        match system(values[k]).map(|p| finder(&p, cancel)) {
            Ok(Err(Error::Cancelled)) => None,
            Ok(r) => Some(r.map_err(E::from)),
            Err(e) => Some(Err(e)),
        }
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
    /// Номер узла, с которого ветвь начинается: ноль или узел, где вырос
    /// порядок.
    pub start: usize,
    /// Корни в узлах start, start + 1… Ветвь кончается раньше годографа, если
    /// порядок упал.
    pub roots: Vec<Root>,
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
    /// расстояний. Порядок упал — лишние ветви заканчиваются, вырос — корни без
    /// пары начинают новые. Каждый корень каждого узла лежит ровно на одной
    /// ветви. М-K-021.
    #[must_use]
    pub fn branches(&self) -> Vec<Branch> {
        let mut branches: Vec<Branch> = Vec::new();
        let mut alive: Vec<usize> = Vec::new();
        for (start, next) in self.roots.iter().enumerate() {
            let next = next.as_slice();
            let ends: Vec<Complex> =
                alive.iter().filter_map(|&b| branches[b].roots.last()).map(|r| r.z).collect();
            let target = assign(&ends, &places(next));
            let mut still = Vec::with_capacity(next.len());
            let mut free = vec![true; next.len()];
            for (&b, t) in alive.iter().zip(target) {
                if let Some(t) = t {
                    branches[b].roots.push(next[t]);
                    free[t] = false;
                    still.push(b);
                }
            }
            for (&root, _) in next.iter().zip(&free).filter(|(_, free)| **free) {
                still.push(branches.len());
                branches.push(Branch { start, roots: vec![root] });
            }
            alive = still;
        }
        branches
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
///
/// Ограничение: квадраты считаются в f64. Рядом с корнями дальше 10¹² от
/// остальных малые расстояния теряются, и малые ветви могут поменяться
/// номерами.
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
