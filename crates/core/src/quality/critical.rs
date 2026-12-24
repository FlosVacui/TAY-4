//! Критическое значение параметра Kкр по годографу корней (М-K-113, М-K-114).
//!
//! Корни в узлах сетки показывают, какие ветви сменили сторону. Само значение
//! параметра уточняется делением пополам по точному числу правых и осевых
//! корней (М-D-008), а не по знаку Re: у самой границы он тонет в погрешности
//! корня. Частота — мнимая часть корня многочлена в найденной точке.

use super::roots::Counts;
use super::{Indicator, Missing, RootPoint, RootSide};
use crate::U;
use crate::cancel::Cancel;
use crate::complex::{Complex, ComplexDd};
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::poly::Bounded;
use crate::routh::{NodePoly, RootCount, Routh, Stability, routh};

/// Корни характеристического многочлена при одном значении параметра.
#[derive(Clone, Debug, PartialEq)]
pub struct LocusNode {
    /// Значение параметра.
    pub value: f64,
    /// Корни; группа — одна запись ([`RootPoint`]).
    pub roots: Vec<RootPoint>,
}

/// Куда корни уходят через мнимую ось при росте параметра. М-K-113.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Вправо.
    Right,
    /// Влево.
    Left,
    /// Касание: корень вышел на ось и вернулся. Это не Kкр. М-K-114.
    Touch,
    /// С одной стороны события корень стоит на оси: событие в крайнем узле
    /// сетки либо начало или конец отрезка, где корень с оси не сходит.
    OnAxis,
}

/// Граница устойчивости всей системы. М-K-113.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Boundary {
    /// Дальше система неустойчива.
    Destabilizes,
    /// Дальше система устойчива.
    Stabilizes,
}

/// Событие на мнимой оси. Пара ±jω — одно событие. М-K-113.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing {
    /// Значение параметра.
    pub value: f64,
    /// Частота ω ≥ 0, рад/с.
    pub omega: f64,
    /// Направление этой ветви; об устойчивости всей системы оно не говорит.
    pub direction: Direction,
    /// Число правых и осевых корней всей системы до события.
    pub before: RootCount,
    /// То же после события.
    pub after: RootCount,
    /// Номера узлов, между которыми лежит событие.
    pub nodes: (usize, usize),
}

impl Crossing {
    /// Подпись о границе устойчивости всей системы: с одной стороны события
    /// система устойчива (R₊ = R₀ = 0), с другой — нет. М-K-113.
    #[must_use]
    pub fn boundary(&self) -> Option<Boundary> {
        let stable = |c: RootCount| c.stability() == Stability::Stable;
        match (stable(self.before), stable(self.after)) {
            (true, false) => Some(Boundary::Destabilizes),
            (false, true) => Some(Boundary::Stabilizes),
            _ => None,
        }
    }

    /// Пересечение оси, то есть Kкр: не касание и не [`Direction::OnAxis`].
    #[must_use]
    pub fn is_critical(&self) -> bool {
        matches!(self.direction, Direction::Right | Direction::Left)
    }
}

/// События годографа на мнимой оси. М-K-114.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Critical {
    /// Все события по возрастанию параметра, при равных — по возрастанию ω.
    pub events: Vec<Crossing>,
    /// Номера соседних узлов, между которыми событие возможно, но не найдено:
    /// корень ушёл через бесконечность, внутри шага система вырождена, у неё есть
    /// незатухающая пара ±jω, которая от параметра не зависит, встречные пересечения не разделились или ветвь подошла к оси и повернула.
    /// Сетку надо сгустить.
    pub unresolved: Vec<(usize, usize)>,
}

impl Critical {
    /// Kкр — первое по параметру пересечение.
    ///
    /// # Errors
    /// [`Missing::NoCrossing`]; [`Missing::Unresolved`] — пересечений не
    /// найдено, но утверждать, что их нет, нельзя.
    pub fn first(&self) -> Indicator<Crossing> {
        let none =
            if self.unresolved.is_empty() { Missing::NoCrossing } else { Missing::Unresolved };
        self.events.iter().find(|e| e.is_critical()).copied().ok_or(none)
    }

    pub(super) fn finish(mut self) -> Self {
        self.events.sort_by(|a, b| a.value.total_cmp(&b.value).then(a.omega.total_cmp(&b.omega)));
        self.unresolved.sort_unstable();
        self.unresolved.dedup();
        self
    }
}

/// Проверка узлов: числа годны, параметр не убывает.
pub(super) fn check(nodes: &[LocusNode]) -> Result<()> {
    for n in nodes {
        n.roots.iter().try_for_each(RootPoint::check)?;
        if !n.value.is_finite() {
            return Err(Error::NotFinite);
        }
    }
    if nodes.windows(2).any(|w| w[1].value < w[0].value) {
        return Err(Error::OutOfDomain);
    }
    Ok(())
}

/// Корень в узле и сопоставленный ему корень следующего узла.
pub(super) type Link = (RootPoint, RootPoint);

/// Записи по одной на корень: группа повторена μ раз.
fn expand(roots: &[RootPoint]) -> Vec<RootPoint> {
    roots.iter().flat_map(|r| core::iter::repeat_n(*r, r.multiplicity)).collect()
}

/// Ветви между соседними узлами: назначение с наименьшей суммой квадратов
/// расстояний. Если порядок изменился, лишние корни пары не получают. М-K-021.
pub(super) fn follow(from: &[RootPoint], to: &[RootPoint]) -> Vec<Link> {
    let (a, b) = (expand(from), expand(to));
    let scale = a.iter().chain(&b).map(|r| r.z.abs()).fold(0.0, f64::max);
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let cost = |p: &RootPoint, q: &RootPoint| {
        let d = Complex::new(p.z.re / scale - q.z.re / scale, p.z.im / scale - q.z.im / scale);
        d.re * d.re + d.im * d.im
    };
    if a.len() <= b.len() {
        let map = assign(a.len(), b.len(), |i, j| cost(&a[i], &b[j]));
        map.into_iter().enumerate().map(|(i, j)| (a[i], b[j])).collect()
    } else {
        let map = assign(b.len(), a.len(), |i, j| cost(&a[j], &b[i]));
        map.into_iter().enumerate().map(|(i, j)| (a[j], b[i])).collect()
    }
}

/// Задача назначения: столбец каждой строки, `rows` ≤ `columns`. Если ближайшие
/// столбцы у всех строк разные, это и есть оптимум; иначе — венгерский метод.
pub(super) fn assign(
    rows: usize,
    columns: usize,
    cost: impl Fn(usize, usize) -> f64,
) -> Vec<usize> {
    let mut taken = vec![false; columns];
    let nearest = (0..rows).map(|i| {
        let best = (0..columns).fold((0, f64::INFINITY), |best, j| {
            let c = cost(i, j);
            if c < best.1 { (j, c) } else { best }
        });
        (!core::mem::replace(&mut taken[best.0], true)).then_some(best.0)
    });
    if let Some(map) = nearest.collect::<Option<Vec<usize>>>() {
        return map;
    }
    // Нулевые строка и столбец — служебные: owner[0] — вставляемая строка.
    let (mut u, mut v) = (vec![0.0; rows + 1], vec![0.0; columns + 1]);
    let mut owner = vec![0; columns + 1];
    for row in 1..=rows {
        owner[0] = row;
        let mut column = 0;
        let mut slack = vec![f64::INFINITY; columns + 1];
        let mut from = vec![0; columns + 1];
        let mut used = vec![false; columns + 1];
        while owner[column] != 0 {
            used[column] = true;
            let i = owner[column];
            let (mut delta, mut next) = (f64::INFINITY, 0);
            for j in (1..=columns).filter(|&j| !used[j]) {
                let reduced = cost(i - 1, j - 1) - u[i] - v[j];
                if reduced < slack[j] {
                    (slack[j], from[j]) = (reduced, column);
                }
                if slack[j] < delta {
                    (delta, next) = (slack[j], j);
                }
            }
            for j in 0..=columns {
                if used[j] {
                    u[owner[j]] += delta;
                    v[j] -= delta;
                } else {
                    slack[j] -= delta;
                }
            }
            column = next;
        }
        while column != 0 {
            owner[column] = owner[from[column]];
            column = from[column];
        }
    }
    let mut map = vec![0; rows];
    for (j, &i) in owner.iter().enumerate().skip(1) {
        if i > 0 {
            map[i - 1] = j - 1;
        }
    }
    map
}

/// Стороны известны и разные.
fn opposite(a: RootSide, b: RootSide) -> bool {
    a != b && a != RootSide::Axis && b != RootSide::Axis
}

/// Доля прямой между двумя значениями Re, где она проходит через ноль.
pub(super) fn zero_share(re1: f64, re2: f64) -> f64 {
    -re1 / (re2 - re1)
}

/// Ветвь подошла к оси в среднем из трёх узлов и повернула: вершина параболы
/// по трём Re лежит за осью или в десять раз ближе к ней, чем узел. Возвращает
/// значение параметра в вершине.
pub(super) fn turning(nodes: &[LocusNode], a: &Link, b: &Link) -> Option<f64> {
    let [n0, n1, n2] = nodes else { return None };
    let (x0, x1, x2) = (n0.value, n1.value, n2.value);
    let side = a.0.side();
    if side == RootSide::Axis || a.1.side() != side || b.1.side() != side {
        return None;
    }
    // расстояния до оси
    let (r0, r1, r2) = (a.0.z.re.abs(), a.1.z.re.abs(), b.1.z.re.abs());
    if !(r1 < r0 && r1 <= r2) || x0 == x1 || x1 == x2 {
        return None;
    }
    let (s1, s2) = ((r1 - r0) / (x1 - x0), (r2 - r1) / (x2 - x1));
    let shift = -(s1 * (x2 - x1) + s2 * (x1 - x0)) / (2.0 * (s2 - s1));
    // наклон в узле и кривизна
    let slope = (s1 * (x2 - x1) + s2 * (x1 - x0)) / (x2 - x0);
    let depth = r1 + slope * shift / 2.0;
    (depth <= 0.1 * r1).then_some(x1 + shift)
}

/// Смена числа корней между двумя соседними значениями параметра.
#[derive(Clone, Copy)]
struct Change {
    /// Последнее значение с прежним числом и первое с новым.
    low: f64,
    high: f64,
    before: Routh,
    after: Routh,
    /// Первое и последнее значения, при которых корень лежит на оси точно.
    axis: Option<(f64, f64)>,
    nodes: (usize, usize),
}

struct Search<'a, S> {
    system: S,
    cancel: &'a dyn Cancel,
}

/// Столько раз внутри одного отрезка число корней меняться не должно: корней
/// не больше предела порядка, остальное — шум округления коэффициентов.
const MAX_CHANGES: usize = 200;

impl<E: From<Error>, S: Fn(f64) -> core::result::Result<NodePoly, E>> Search<'_, S> {
    /// Точное число корней; `None` — система вырождена.
    fn count(&self, value: f64) -> core::result::Result<Option<Routh>, E> {
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled.into());
        }
        let NodePoly::Poly(d) = (self.system)(value)? else { return Ok(None) };
        match routh(&d, self.cancel) {
            Ok(r) => Ok(Some(r)),
            Err(Error::ZeroPolynomial) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Все смены числа корней на отрезке. `false` — список неполон: внутри
    /// встретилось вырождение или смен слишком много.
    fn changes(
        &self,
        (mut low, mut before): (f64, Routh),
        (end, last): (f64, Routh),
        nodes: (usize, usize),
        out: &mut Vec<Change>,
    ) -> core::result::Result<bool, E> {
        let width = (end - low) * f64::EPSILON * f64::EPSILON;
        for _ in 0..MAX_CHANGES {
            if before.count == last.count {
                return Ok(true);
            }
            let (mut high, mut after) = (end, last);
            loop {
                // половины складываются: разность концов могла бы переполниться
                let middle = 0.5 * low + 0.5 * high;
                if middle <= low || middle >= high || high - low <= width {
                    break;
                }
                let Some(c) = self.count(middle)? else { return Ok(false) };
                if c.count == before.count {
                    low = middle;
                } else {
                    (high, after) = (middle, c);
                }
            }
            let axis = [(low, before), (high, after)]
                .into_iter()
                .max_by_key(|(_, c)| c.count.axis)
                .filter(|_| before.count.axis != after.count.axis)
                .map(|(x, _)| (x, x));
            out.push(Change { low, high, before, after, axis, nodes });
            (low, before) = (high, after);
        }
        Ok(before.count == last.count)
    }

    /// Продолжение той же смены: разрыв между ними — соседние f64, шум
    /// ([`noise_width`]) или короткий отрезок, где корень стоит на оси точно:
    /// малый свободный член по М-B-003 считается нулём. У касания скорость корня
    /// стремится к нулю, а полоса — к бесконечности, поэтому разрыв не шире
    /// 10⁻⁶ шага сетки.
    fn joins(
        &self,
        last: &Change,
        next: &Change,
        links: &[Link],
        nodes: &[LocusNode],
    ) -> core::result::Result<bool, E> {
        let gap = next.low - last.high;
        let step = nodes[next.nodes.1].value - nodes[next.nodes.0].value;
        if gap <= 16.0 * f64::EPSILON * last.high.abs().max(next.low.abs()) {
            return Ok(true);
        }
        if gap > 1e-6 * step {
            return Ok(false);
        }
        if last.after.count.axis > last.before.count.axis {
            return Ok(true);
        }
        let h = 1e-4 * step;
        let poly = |x: f64| (self.system)(x);
        let (NodePoly::Poly(d), NodePoly::Poly(low), NodePoly::Poly(high)) =
            (poly(last.high)?, poly(last.high - h)?, poly(last.high + h)?)
        else {
            return Ok(false);
        };
        let omegas = self.frequencies(last.high, last, links, size(last, nodes))?;
        Ok(omegas.into_iter().any(|omega| gap <= noise_width(&d, (&low, &high), h, omega)))
    }

    /// Число корней одно и то же на концах отрезка и в пробных точках.
    fn is_constant(
        &self,
        start: Routh,
        (low, high): (f64, f64),
        end: Routh,
    ) -> core::result::Result<bool, E> {
        let mut same = start.count == end.count;
        for share in [0.137, 0.381, 0.619, 0.853] {
            let c = self.count(low + share * (high - low))?;
            same &= c.is_some_and(|c| c.count == start.count);
        }
        Ok(same)
    }

    /// Частоты событий: корни на оси при значении параметра `value`. Нулевые
    /// корни, которые есть по обе стороны события, не считаются.
    fn frequencies(
        &self,
        value: f64,
        c: &Change,
        links: &[Link],
        size: f64,
    ) -> core::result::Result<Vec<f64>, E> {
        let NodePoly::Poly(d) = (self.system)(value)? else { return Ok(Vec::new()) };
        let d = d.flush_noise();
        let standing = c.before.zero_roots.min(c.after.zero_roots);
        let coeffs = d.poly().coeffs();
        let coeffs = &coeffs[..coeffs.len() - standing.min(coeffs.len() - 1)];
        let same = |a: f64, b: f64| (a - b).abs() <= NEAR * size;
        let mut found: Vec<(f64, f64)> = Vec::new();
        for (a, b) in links {
            let f = zero_share(a.z.re, b.z.re);
            let f = if (0.0..=1.0).contains(&f) { f } else { 0.5 };
            let guess = a.z.im.abs() + f * (b.z.im.abs() - a.z.im.abs());
            let Some(z) = polish(coeffs, guess) else { continue };
            let (re, omega) = (z.re.abs(), z.im.abs());
            if re <= NEAR * size && !found.iter().any(|x| same(x.1, omega)) {
                found.push((re, if omega <= NEAR * re.max(1e-10 * size) { 0.0 } else { omega }));
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let moved = c.before.count.right.abs_diff(c.after.count.right);
        let mut need = moved.max(c.before.count.axis.abs_diff(c.after.count.axis));
        if need == 0 {
            // касание: счёт по обе стороны один
            return Ok(found.first().map(|x| x.1).into_iter().collect());
        }
        // Нужно столько корней, на сколько изменился счёт: ближайшие к оси.
        // Одному корню пара ±jω не соответствует: он ушёл через бесконечность.
        let mut out = Vec::new();
        for (_, omega) in found {
            let roots = if omega == 0.0 { 1 } else { 2 };
            if roots <= need {
                need -= roots;
                out.push(omega);
            }
        }
        Ok(out)
    }
}

/// Доля размера набора корней: ближе неё к оси корень считается вышедшим на
/// ось. Многократный корень у границы отходит от неё на ε^(1/μ).
const NEAR: f64 = 1e-4;

/// Ширина полосы значений параметра, где сторону корня jω решает округление
/// коэффициентов до f64 и счёт корней дрожит: T(Re p)/|∂Re p/∂A|
/// (tolerances.md, таблица 5.1).
///
/// `d` — многочлен в точке события, `around` — на расстоянии `h` по обе стороны.
/// Ошибка корня — 8(n + 1)u·B_M(ω)/|D_p|, его скорость — −D_A/D_p.
pub(super) fn noise_width(d: &Bounded, around: (&Bounded, &Bounded), h: f64, omega: f64) -> f64 {
    let z = Complex::new(0.0, omega).into();
    let at = |d: &Bounded| horner(d.poly().coeffs(), z);
    let slope = at(d).1;
    let speed = ((at(around.1).0 - at(around.0).0) / slope).to_f64().re.abs() / (2.0 * h);
    let bound = d.majorant().iter().fold(0.0, |s, m| s * omega + m);
    8.0 * (d.degree() + 1) as f64 * U * bound / slope.abs() / speed
}

/// Значение многочлена и его производной.
fn horner(coeffs: &[Dd], z: ComplexDd) -> (ComplexDd, ComplexDd) {
    coeffs.iter().fold((ComplexDd::ZERO, ComplexDd::ZERO), |(p, dp), &c| {
        (p * z + ComplexDd::new(c, Dd::ZERO), dp * z + p)
    })
}

/// Размер набора корней в узлах вокруг события.
fn size(c: &Change, nodes: &[LocusNode]) -> f64 {
    let around = &nodes[c.nodes.0..=c.nodes.1];
    around.iter().flat_map(|n| &n.roots).map(|r| r.z.abs()).fold(0.0, f64::max)
}

/// Корень многочлена рядом с j·`omega`: метод Ньютона в double-double.
fn polish(coeffs: &[Dd], omega: f64) -> Option<Complex> {
    let mut z = ComplexDd::from(Complex::new(0.0, omega));
    let mut step = f64::INFINITY;
    for _ in 0..100 {
        let (p, dp) = horner(coeffs, z);
        if p.abs() == 0.0 {
            break;
        }
        if dp.abs() == 0.0 {
            return None;
        }
        let shift = p / dp;
        let size = shift.abs();
        // шаг перестал уменьшаться у самого корня: точность исчерпана
        if !size.is_finite() || (size >= step && size <= 1e-12 * z.abs()) {
            break;
        }
        (z, step) = (z - shift, size);
        if size <= 1e-25 * z.abs() {
            break;
        }
    }
    let z = z.to_f64();
    z.is_finite().then_some(z)
}

/// Критические значения параметра: все пересечения мнимой оси с уточнением.
/// Основной режим. М-K-113, М-K-114.
///
/// `nodes` — корни в узлах сетки по возрастанию параметра, `system` собирает
/// характеристический многочлен при любом его значении или объявляет его
/// вырожденным: такой шаг попадает в [`Critical::unresolved`]. Между узлами число
/// правых и осевых корней делением пополам доводится до двух соседних f64.
///
/// Встречные пересечения внутри одного шага разделяются пробными точками; если
/// не удалось — [`Critical::unresolved`]. Туда же попадают шаги, где ветвь
/// подошла к оси и повернула, а пробная точка события не нашла.
///
/// # Errors
/// Отказ `system`; [`Error::NotFinite`], [`Error::OutOfDomain`] — узлы
/// негодны; [`Error::Cancelled`] — отмена: неполный список неотличим от
/// полного.
pub fn critical<E: From<Error>>(
    nodes: &[LocusNode],
    system: impl Fn(f64) -> core::result::Result<NodePoly, E>,
    cancel: &dyn Cancel,
) -> core::result::Result<Critical, E> {
    check(nodes)?;
    let search = Search { system, cancel };
    let mut out = Critical::default();
    let links: Vec<Vec<Link>> =
        nodes.windows(2).map(|w| follow(&w[0].roots, &w[1].roots)).collect();
    // пробные точки у поворотов ветвей
    let mut turns: Vec<(usize, f64)> = Vec::new();
    for (k, w) in links.windows(2).enumerate() {
        for a in &w[0] {
            for b in w[1].iter().filter(|b| b.0 == a.1) {
                turns.extend(turning(&nodes[k..k + 3], a, b).map(|x| (k, x)));
            }
        }
    }
    let mut changes: Vec<Change> = Vec::new();
    // счёт в правом узле прошлого отрезка: внутри — `None` у вырождения
    let mut here: Option<Option<Routh>> = None;
    for (k, link) in links.iter().enumerate() {
        let (a, b) = (&nodes[k], &nodes[k + 1]);
        let mut probes: Vec<f64> = link
            .iter()
            .filter(|(p, q)| opposite(p.side(), q.side()))
            .map(|(p, q)| a.value + zero_share(p.z.re, q.z.re) * (b.value - a.value))
            .collect();
        let turned: Vec<f64> =
            turns.iter().map(|t| t.1).filter(|&x| x > a.value && x < b.value).collect();
        let crossed = !probes.is_empty();
        let known = |n: &LocusNode| Counts::of(&n.roots).axis == 0;
        let same = Counts::of(&a.roots) == Counts::of(&b.roots);
        if a.value == b.value || (known(a) && known(b) && same && !crossed && turned.is_empty()) {
            here = None;
            continue;
        }
        let start = match here {
            Some(c) => c,
            None => search.count(a.value)?,
        };
        let end = search.count(b.value)?;
        here = Some(end);
        let (Some(start), Some(end)) = (start, end) else {
            out.unresolved.push((k, k + 1));
            continue;
        };
        // Незатухающая пара стоит на оси при всех значениях: после округления
        // коэффициентов её сторона случайна, и счёт корней ничего не доказывает.
        let undamped = |r: &RootPoint| r.side() == RootSide::Axis && r.z.im != 0.0;
        if link.iter().any(|(p, q)| undamped(p) && undamped(q)) {
            if !search.is_constant(start, (a.value, b.value), end)? {
                out.unresolved.push((k, k + 1));
            }
            continue;
        }
        // между соседними пересечениями разных ветвей
        probes.sort_by(f64::total_cmp);
        let mut points: Vec<f64> =
            probes.windows(2).map(|w| 0.5 * w[0] + 0.5 * w[1]).chain(turned.clone()).collect();
        points.sort_by(f64::total_cmp);
        points.dedup();
        points.retain(|&x| x > a.value && x < b.value);
        let found = changes.len();
        let mut complete = true;
        let mut low = (a.value, start);
        for x in points {
            let Some(c) = search.count(x)? else {
                complete = false;
                continue;
            };
            complete &= search.changes(low, (x, c), (k, k + 1), &mut changes)?;
            low = (x, c);
        }
        complete &= search.changes(low, (b.value, end), (k, k + 1), &mut changes)?;
        let missed = changes.len() == found && (crossed || !turned.is_empty());
        if !complete || missed {
            out.unresolved.push((k, k + 1));
        }
    }
    let mut merged: Vec<Change> = Vec::with_capacity(changes.len());
    for c in changes {
        let joined = match merged.last() {
            Some(last) => search.joins(last, &c, &links[last.nodes.0], nodes)?,
            None => false,
        };
        match merged.last_mut() {
            Some(last) if joined => {
                last.axis = match (last.axis, c.axis) {
                    (Some(a), Some(b)) => Some((a.0, b.1)),
                    (a, b) => a.or(b),
                };
                (last.high, last.after, last.nodes.1) = (c.high, c.after, c.nodes.1);
            }
            _ => merged.push(c),
        }
    }
    for c in merged {
        let (before, after) = (c.before.count, c.after.count);
        let direction = if before.axis != after.axis {
            Direction::OnAxis
        } else if before.right < after.right {
            Direction::Right
        } else if before.right > after.right {
            Direction::Left
        } else {
            Direction::Touch
        };
        let value = c.axis.map_or(0.5 * c.low + 0.5 * c.high, |(a, b)| 0.5 * a + 0.5 * b);
        let omegas = search.frequencies(value, &c, &links[c.nodes.0], size(&c, nodes))?;
        if omegas.is_empty() {
            out.unresolved.push((c.nodes.0, c.nodes.0 + 1));
        }
        out.events.extend(omegas.into_iter().map(|omega| Crossing {
            value,
            omega,
            direction,
            before,
            after,
            nodes: c.nodes,
        }));
    }
    Ok(out.finish())
}
