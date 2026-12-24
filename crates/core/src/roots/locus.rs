//! Корневой годограф: точки по узлам параметра (М-C-030…033), ветви
//! (М-K-021) и пересечения мнимой оси (М-K-022).
//!
//! Параметр — буква A или коэффициент K: ядро получает готовые узлы
//! ([`crate::grid::Grid::nodes`], у годографа по K — сетка М-K-020) и функцию
//! «значение → характеристический многочлен». Корни в каждом узле ищутся с
//! нуля, без прогрева соседними (М-C-031), поэтому узел не зависит ни от
//! шага, ни от числа потоков.

use super::{Root, Roots, Side, Status};
use crate::cancel::{Cancel, Latch};
use crate::complex::Complex;
use crate::error::{Error, Result};
use crate::poly::Bounded;
use crate::routh::{RootCount, routh};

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
    /// Номер ветви в узле перед событием.
    pub branch: usize,
    /// Номера узлов, между которыми лежит событие.
    pub nodes: (usize, usize),
    /// Точное число правых и осевых корней всей системы перед событием
    /// (М-D-008).
    pub before: RootCount,
    /// То же после события.
    pub after: RootCount,
}

impl Crossing {
    /// «Дальше устойчива»: после события корней справа и на оси нет, а до него
    /// были. М-K-022.
    #[must_use]
    pub fn stabilizes(&self) -> bool {
        let stable = RootCount { right: 0, axis: 0 };
        self.after == stable && self.before != stable
    }
}

/// События на мнимой оси. М-K-022.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Crossings {
    /// Пересечения и касания по порядку значений параметра.
    pub events: Vec<Crossing>,
    /// «Пересечение не определено»: номера узлов, между которыми корень сменил
    /// сторону, но точку найти не удалось — он прыгнул, ушёл через
    /// бесконечность или его круг слишком велик.
    pub unresolved: Vec<(usize, usize)>,
}

/// Корни при одном значении параметра и номера их ветвей.
struct Slice {
    value: f64,
    roots: Vec<Root>,
    branch: Vec<usize>,
}

impl Slice {
    fn new(value: f64, roots: &Roots) -> Self {
        let roots = roots.as_slice().to_vec();
        Self { value, branch: (0..roots.len()).collect(), roots }
    }

    /// Корень каждой ветви в следующем наборе; номера ветвей переходят туда.
    fn follow(&self, next: &mut Self) -> Vec<Option<usize>> {
        let map = assign(&places(&self.roots), &places(&next.roots));
        next.branch = vec![usize::MAX; next.roots.len()];
        for (&branch, j) in self.branch.iter().zip(&map) {
            if let Some(j) = *j {
                next.branch[j] = branch;
            }
        }
        map
    }

    /// Размер набора: наибольший модуль корня.
    fn size(&self) -> f64 {
        self.roots.iter().map(|r| r.z.abs()).fold(0.0, f64::max)
    }

    /// Круг корня мал: «на оси» — это место, а не незнание.
    fn is_sharp(&self, root: &Root) -> bool {
        root.radius <= SHARP * self.size()
    }
}

/// Доля размера набора: круг или скачок больше неё пересечения не определяет.
const SHARP: f64 = 1e-6;

/// Стороны разные, и обе известны.
fn opposite(a: Side, b: Side) -> bool {
    a != b && a != Side::Axis && b != Side::Axis
}

/// Направление смены стороны.
fn towards(side: Side) -> Direction {
    if side == Side::Right { Direction::Right } else { Direction::Left }
}

/// Событие до точного счёта корней.
#[derive(Clone, Copy)]
struct Found {
    value: f64,
    root: Root,
    direction: Direction,
    branch: usize,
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

    /// Пересечения мнимой оси всеми ветвями. М-K-022.
    ///
    /// Событие — смена стороны корня; корень на оси (|re| ≤ r) стороны не
    /// имеет. Отрезок между узлами, где сторона сменилась, делится пополам,
    /// пока не станет уже 10⁻¹⁴·max(1, |K|) или корень не попадёт на ось. В
    /// каждой середине ветви прослеживаются заново в обеих половинах, поэтому
    /// ошибка сопоставления далёких узлов не даёт ложного события. Число правых
    /// корней до и после события считается точно (М-D-008) и обязано измениться
    /// согласно направлениям; иначе — [`Crossings::unresolved`].
    ///
    /// Касание видно, только если корень оказался на оси в узле. Не видны два
    /// встречных пересечения между соседними узлами: сетка должна быть частой.
    ///
    /// # Errors
    /// Отказ сборки или поиска корней внутри отрезка; [`Error::Cancelled`] —
    /// отмена: неполный список событий был бы неотличим от полного.
    pub fn crossings<E: From<Error>>(
        &self,
        system: impl Fn(f64) -> core::result::Result<Bounded, E>,
        finder: Finder,
        cancel: &dyn Cancel,
    ) -> core::result::Result<Crossings, E> {
        let search = Search { system, finder, cancel };
        let mut out = Crossings::default();
        let Some(first) = self.roots.first() else { return Ok(out) };
        let mut here = Slice::new(self.values[0], first);
        // последняя известная сторона ветви и первый узел на оси после неё
        let mut last: Vec<Option<(usize, Side)>> = vec![None; here.roots.len()];
        let mut on_axis: Vec<Option<(usize, Root, bool)>> = vec![None; here.roots.len()];
        for k in 0..self.roots.len() {
            let mut found: Vec<(Found, usize)> = Vec::new();
            for (root, &b) in here.roots.iter().zip(&here.branch) {
                if b == usize::MAX {
                    continue;
                }
                let side = root.side();
                if side == Side::Axis {
                    on_axis[b].get_or_insert((k, *root, here.is_sharp(root)));
                    continue;
                }
                if let (Some((from, before)), Some((at, root, sharp))) = (last[b], on_axis[b]) {
                    let direction = if side == before { Direction::Touch } else { towards(side) };
                    if sharp {
                        let value = self.values[at];
                        found.push((Found { value, root, direction, branch: b }, from));
                    } else if direction != Direction::Touch {
                        out.unresolved.push((from, k));
                    }
                }
                (last[b], on_axis[b]) = (Some((k, side)), None);
            }
            // события в узле: соседи по отрезку — узлы с известной стороной
            while let Some(&(Found { value, .. }, from)) = found.first() {
                let same: Vec<Found> =
                    found.extract_if(.., |(f, _)| f.value == value).map(|(f, _)| f).collect();
                search.confirm(&same, (from, k), self, &mut out)?;
            }
            let Some(next) = self.roots.get(k + 1) else { break };
            let mut next = Slice::new(self.values[k + 1], next);
            let map = here.follow(&mut next);
            let crossed =
                here.roots.iter().zip(&map).any(|(root, j)| {
                    j.is_some_and(|j| opposite(root.side(), next.roots[j].side()))
                });
            if crossed {
                let mut found = Vec::new();
                let complete = search.walk(&here, &next, &mut found)?;
                if !complete {
                    out.unresolved.push((k, k + 1));
                }
                while let Some(&Found { value, .. }) = found.first() {
                    let same: Vec<Found> = found.extract_if(.., |f| f.value == value).collect();
                    search.confirm(&same, (k, k + 1), self, &mut out)?;
                }
            }
            here = next;
        }
        out.unresolved.dedup();
        Ok(out)
    }
}

/// Поиск событий внутри отрезка.
struct Search<'a, S> {
    system: S,
    finder: Finder,
    cancel: &'a dyn Cancel,
}

impl<E: From<Error>, S: Fn(f64) -> core::result::Result<Bounded, E>> Search<'_, S> {
    fn poll(&self) -> Result<()> {
        if self.cancel.is_cancelled() { Err(Error::Cancelled) } else { Ok(()) }
    }

    fn slice(&self, value: f64) -> core::result::Result<Slice, E> {
        self.poll()?;
        Ok(Slice::new(value, &(self.finder)(&(self.system)(value)?, self.cancel)?))
    }

    /// Деление отрезка пополам. Ответ `false` — у какой-то ветви смена стороны
    /// есть, а точки нет.
    fn walk(
        &self,
        low: &Slice,
        high: &Slice,
        found: &mut Vec<Found>,
    ) -> core::result::Result<bool, E> {
        let map = assign(&places(&low.roots), &places(&high.roots));
        let pairs = || {
            let ends = low.roots.iter().zip(&low.branch).zip(&map);
            ends.filter_map(|((a, &branch), j)| j.map(|j| (a, high.roots[j], branch)))
        };
        let crossed = |a: &Root, b: &Root| opposite(a.side(), b.side());
        if !pairs().any(|(a, b, _)| crossed(a, &b)) {
            return Ok(true);
        }
        let middle = low.value + (high.value - low.value) / 2.0;
        let narrow = (high.value - low.value).abs() <= 1e-14 * high.value.abs().max(1.0);
        if narrow || middle == low.value || middle == high.value {
            let near = SHARP * low.size().max(high.size());
            let mut complete = true;
            for (a, b, branch) in pairs().filter(|(a, b, _)| crossed(a, b)) {
                if (a.z - b.z).abs() <= near {
                    let root = if a.z.re.abs() < b.z.re.abs() { *a } else { b };
                    let direction = towards(b.side());
                    found.push(Found { value: middle, root, direction, branch });
                } else {
                    complete = false;
                }
            }
            return Ok(complete);
        }
        let mut centre = self.slice(middle)?;
        let first = low.follow(&mut centre);
        let second = assign(&places(&centre.roots), &places(&high.roots));
        let mut on_axis = Vec::new();
        let mut complete = true;
        for (i, j) in first.iter().enumerate() {
            let end = j.and_then(|j| second[j]);
            let (Some(j), Some(k)) = (*j, end) else {
                // порядок упал: ветвь через середину не прошла
                let side = map[i].map(|k| high.roots[k].side());
                complete &= !side.is_some_and(|s| opposite(low.roots[i].side(), s));
                continue;
            };
            let (root, end) = (centre.roots[j], high.roots[k].side());
            if root.side() == Side::Axis && opposite(low.roots[i].side(), end) {
                if centre.is_sharp(&root) {
                    let direction = towards(end);
                    on_axis.push(Found { value: middle, root, direction, branch: low.branch[i] });
                } else {
                    complete = false;
                }
            }
        }
        complete &= self.walk(low, &centre, found)?;
        found.extend(on_axis);
        complete &= self.walk(&centre, high, found)?;
        Ok(complete)
    }

    /// Точный счёт корней по обе стороны событий с одним значением параметра.
    /// Точки счёта отходят от события, пока разность не совпадёт с
    /// направлениями: вплотную к нему ответ решает округление коэффициентов.
    fn confirm(
        &self,
        same: &[Found],
        nodes: (usize, usize),
        locus: &Locus,
        out: &mut Crossings,
    ) -> core::result::Result<(), E> {
        let Some(&Found { value, .. }) = same.first() else { return Ok(()) };
        let count = |d: Direction| same.iter().filter(|f| f.direction == d).count();
        let (right, left) = (count(Direction::Right), count(Direction::Left));
        let ends = (locus.values[nodes.0], locus.values[nodes.1]);
        let forward = if ends.0 <= ends.1 { 1.0 } else { -1.0 };
        let clamp = |x: f64| x.max(ends.0.min(ends.1)).min(ends.0.max(ends.1));
        // корни на оси, которые есть и вдали от события: общий множитель p
        let standing = [nodes.0, nodes.1].map(|k| locus.roots[k].count(Side::Axis));
        let standing = standing[0].min(standing[1]);
        let mut h = 1e-14 * value.abs().max(1.0);
        loop {
            let sides = [clamp(value - forward * h), clamp(value + forward * h)];
            let mut counts = [None; 2];
            for (x, c) in sides.into_iter().zip(&mut counts) {
                self.poll()?;
                *c = match routh(&(self.system)(x)?, self.cancel) {
                    Ok(r) => Some(r.count),
                    Err(Error::ZeroPolynomial) => None,
                    Err(e) => return Err(e.into()),
                };
            }
            if let [Some(before), Some(after)] = counts
                && before.axis.max(after.axis) <= standing
                && before.right + right == after.right + left
            {
                let event = |f: &Found| Crossing {
                    value: f.value,
                    root: f.root,
                    direction: f.direction,
                    branch: f.branch,
                    nodes,
                    before,
                    after,
                };
                out.events.extend(same.iter().map(event));
                return Ok(());
            }
            if sides == [ends.0, ends.1] {
                out.unresolved.push(nodes);
                return Ok(());
            }
            h *= 4.0;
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
