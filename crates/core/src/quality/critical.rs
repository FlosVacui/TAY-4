//! Критическое значение параметра Kкр по годографу корней (М-K-113, М-K-114).
//!
//! Корни в узлах сетки показывают, какие ветви сменили сторону. Само значение
//! параметра уточняется делением пополам по точному числу правых и осевых
//! корней (М-D-008), а не по знаку Re: у самой границы он тонет в погрешности
//! корня. Частота — мнимая часть корня многочлена в найденной точке.

use super::roots::Counts;
use super::{Indicator, Missing, RootPoint, RootSide};
use crate::U;
use crate::cancel::{Cancel, Latch};
use crate::complex::{Complex, ComplexDd};
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::math::{exp10, log10};
use crate::poly::Bounded;
use crate::roots::Roots;
use crate::routh::{NodePoly, RootCount, Routh, Stability, map_ordered, routh};

/// Корни характеристического многочлена при одном значении параметра.
#[derive(Clone, Debug, PartialEq)]
pub struct LocusNode {
    /// Значение параметра.
    pub value: f64,
    /// Корни; группа — одна запись ([`RootPoint`]).
    pub roots: Vec<RootPoint>,
}

impl LocusNode {
    /// Узел по найденным корням: одна запись на группу, иначе кратность
    /// умножится. М-K-022.
    #[must_use]
    pub fn new(value: f64, roots: &Roots) -> Self {
        Self { value, roots: roots.groups().iter().map(RootPoint::from).collect() }
    }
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
    /// Номера соседних узлов, между которыми событие возможно, но не определено:
    /// корень ушёл через бесконечность, внутри шага система вырождена, встречные
    /// пересечения не разделились или ветвь подошла к оси и повернула. Сетку
    /// надо сгустить.
    pub unresolved: Vec<(usize, usize)>,
    /// Номера соседних узлов, между которыми пара ±jω не сходит с оси. Границы
    /// устойчивости там нет, события других ветвей не ищутся.
    pub undamped: Vec<(usize, usize)>,
}

impl Critical {
    /// Kкр — первое по параметру пересечение.
    ///
    /// # Errors
    /// - [`Missing::Unresolved`], [`Missing::UndampedPair`] — до найденного
    ///   пересечения или в одном шаге с ним есть нерешённый шаг: назвать это
    ///   пересечение первым нельзя. Само оно остаётся в [`Critical::events`];
    /// - [`Missing::BoundaryAtEdge`] — пересечений нет, но на краю диапазона
    ///   граница устойчивости: [`Critical::edge`];
    /// - [`Missing::NoCrossing`].
    pub fn first(&self) -> Indicator<Crossing> {
        let crossing = self.events.iter().find(|e| e.is_critical());
        let blocked = |steps: &[(usize, usize)]| {
            steps.iter().any(|s| crossing.is_none_or(|c| s.0 < c.nodes.1))
        };
        if blocked(&self.unresolved) {
            return Err(Missing::Unresolved);
        }
        if blocked(&self.undamped) {
            return Err(Missing::UndampedPair);
        }
        let edge = self.edge().map_or(Missing::NoCrossing, |_| Missing::BoundaryAtEdge);
        crossing.copied().ok_or(edge)
    }

    /// Граница устойчивости, которая не пересечение: корень стоит на оси в
    /// крайнем узле сетки или на целом отрезке значений.
    ///
    /// Нулевой корень при нулевом значении параметра сюда не входит: так
    /// начинается годограф любой системы с интегратором.
    #[must_use]
    pub fn edge(&self) -> Option<Crossing> {
        let start = |e: &Crossing| e.value == 0.0 && e.omega == 0.0;
        // с одной стороны корень на оси и правых нет, с другой — не так
        let on_border = |c: RootCount| c.stability() == Stability::Boundary;
        let border = |e: &&Crossing| on_border(e.before) != on_border(e.after);
        let mut on_axis = self.events.iter().filter(|e| e.direction == Direction::OnAxis);
        on_axis.find(|e| border(e) && !start(e)).copied()
    }

    pub(super) fn finish(mut self) -> Self {
        self.events.sort_by(|a, b| a.value.total_cmp(&b.value).then(a.omega.total_cmp(&b.omega)));
        for steps in [&mut self.unresolved, &mut self.undamped] {
            steps.sort_unstable();
            steps.dedup();
        }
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
    let place = |r: &RootPoint| Complex::new(r.z.re / scale, r.z.im / scale);
    let (p, q): (Vec<Complex>, Vec<Complex>) =
        (a.iter().map(place).collect(), b.iter().map(place).collect());
    let cost = |i: usize, j: usize| {
        let d = p[i] - q[j];
        d.re * d.re + d.im * d.im
    };
    if a.len() <= b.len() {
        let map = assign(a.len(), b.len(), cost);
        map.into_iter().enumerate().map(|(i, j)| (a[i], b[j])).collect()
    } else {
        let map = assign(b.len(), a.len(), |i, j| cost(j, i));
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

/// Ветвь подошла к оси в среднем из трёх узлов и повернула: [`turn`].
/// Возвращает значение параметра в вершине.
pub(super) fn turning(nodes: &[LocusNode], a: &Link, b: &Link) -> Option<f64> {
    let [n0, n1, n2] = nodes else { return None };
    let side = a.0.side();
    if side == RootSide::Axis || a.1.side() != side || b.1.side() != side {
        return None;
    }
    turn([(n0.value, a.0.z.re), (n1.value, a.1.z.re), (n2.value, b.1.z.re)])
}

/// Re по трём значениям параметра одного знака, среднее — ближе всех к оси, а
/// вершина параболы лежит за осью или в десять раз ближе к ней, чем среднее.
/// Возвращает значение параметра в вершине.
fn turn([(x0, y0), (x1, y1), (x2, y2)]: [(f64, f64); 3]) -> Option<f64> {
    let (r0, r1, r2) = (y0.abs(), y1.abs(), y2.abs());
    if y0 * y1 <= 0.0 || y1 * y2 <= 0.0 || !(r1 < r0 && r1 <= r2) || x0 == x1 || x1 == x2 {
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

/// Почему шаг не решён.
#[derive(Clone, Copy)]
enum Gap {
    Unresolved,
    Undamped,
}

/// Старший (`leading`) или свободный коэффициент сменил знак.
struct Flip {
    step: usize,
    value: f64,
    leading: bool,
}

/// Что найдено внутри одного шага сетки.
#[derive(Default)]
struct Part {
    changes: Vec<Change>,
    gap: Option<Gap>,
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

    /// Значения, при которых старший или свободный коэффициент меняет знак: корень
    /// уходит через бесконечность или через ноль.
    ///
    /// По корням в узлах этого не видно: ушёл один, пришёл другой, и их число
    /// справа прежнее. Перемены ищутся делением сетки пополам по знакам на концах.
    /// Чётное их число между узлами одного знака останется незамеченным: у
    /// D(p, A), линейного по A, его не бывает.
    fn flips(&self, nodes: &[LocusNode]) -> core::result::Result<Vec<Flip>, E> {
        let coeffs = |x: f64| -> core::result::Result<Option<Vec<f64>>, E> {
            let NodePoly::Poly(d) = (self.system)(x)? else { return Ok(None) };
            Ok(Some(d.flush_noise().poly().coeffs().iter().map(|c| c.to_f64()).collect()))
        };
        let mut out = Vec::new();
        let (Some(first), Some(last)) = (nodes.first(), nodes.last()) else { return Ok(out) };
        let (Some(a), Some(b)) = (coeffs(first.value)?, coeffs(last.value)?) else {
            return Ok(out);
        };
        // формально старшие и свободные коэффициенты бывают нулями при всех A
        let used = |i: &usize| a[*i] != 0.0 || b[*i] != 0.0;
        let indices = 0..a.len().min(b.len());
        let (Some(top), Some(low)) = (indices.clone().find(used), indices.rev().find(used)) else {
            return Ok(out);
        };
        let signs = |x: f64| -> core::result::Result<Option<[f64; 2]>, E> {
            let sign = |c: f64| if c == 0.0 { 0.0 } else { c.signum() };
            Ok(coeffs(x)?.filter(|c| c.len() > low).map(|c| [sign(c[top]), sign(c[low])]))
        };
        let mut stack = vec![(0, nodes.len() - 1, signs(first.value)?, signs(last.value)?)];
        while let Some((i, j, a, b)) = stack.pop() {
            // у вырожденного узла знаков нет: его шаги и так не решены
            let (Some(sa), Some(sb)) = (a, b) else { continue };
            if sa == sb {
                continue;
            }
            if j > i + 1 {
                let k = usize::midpoint(i, j);
                let c = signs(nodes[k].value)?;
                stack.extend([(i, k, a, c), (k, j, c, b)]);
                continue;
            }
            for n in 0..2 {
                if sa[n] * sb[n] >= 0.0 {
                    continue;
                }
                let (mut low, mut high) = (nodes[i].value, nodes[j].value);
                for _ in 0..60 {
                    let middle = 0.5 * low + 0.5 * high;
                    match signs(middle)? {
                        Some(s) if s[n] == sa[n] => low = middle,
                        Some(_) => high = middle,
                        None => (low, high) = (middle, middle),
                    }
                }
                out.push(Flip { step: i, value: 0.5 * low + 0.5 * high, leading: n == 0 });
            }
        }
        Ok(out)
    }

    /// Один шаг сетки: смены числа корней между узлами `k` и `k + 1`.
    fn step(
        &self,
        k: usize,
        nodes: &[LocusNode],
        links: &[Vec<Link>],
        flips: &[Flip],
    ) -> core::result::Result<Part, E> {
        // спокойный шаг корней не считает, поэтому отмена опрашивается и здесь
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled.into());
        }
        let (a, b, link) = (&nodes[k], &nodes[k + 1], &links[k]);
        let mut out = Part::default();
        if a.value == b.value {
            return Ok(out);
        }
        // повороты ветвей в левом и в правом узле, вершина которых внутри шага
        let mut turned: Vec<f64> = Vec::new();
        for m in k.saturating_sub(1)..=k {
            let Some(w) = nodes.get(m..m + 3) else { continue };
            for l in links[m].iter().filter(|l| l.1.z.re.abs() < l.0.z.re.abs()) {
                for next in links[m + 1].iter().filter(|next| next.0 == l.1) {
                    let Some(x) = turning(w, l, next) else { continue };
                    if x > a.value && x < b.value && self.is_near(x, l.1.z)? {
                        turned.push(x);
                    }
                }
            }
        }
        let mut probes: Vec<f64> = link
            .iter()
            .filter(|(p, q)| opposite(p.side(), q.side()))
            .map(|(p, q)| a.value + zero_share(p.z.re, q.z.re) * (b.value - a.value))
            .collect();
        let crossed = !probes.is_empty();
        // Круги корней не в счёт: корень, который стоит на месте, не ушёл.
        let moved: Vec<&Link> = link
            .iter()
            .filter(|(p, q)| p.z.im >= 0.0 || q.z.im >= 0.0)
            .filter(|(p, q)| wander(p.z, q.z) > 1.0 && (p.z - q.z).abs() > p.radius + q.radius)
            .collect();
        // знак коэффициента сменился: пробные точки по обе стороны каждой смены
        let mut marks: Vec<f64> = flips.iter().filter(|f| f.step == k).map(|f| f.value).collect();
        let (left, right) = (Counts::of(&a.roots), Counts::of(&b.roots));
        let quiet = left.axis == 0 && left == right && !crossed && marks.is_empty();
        if quiet && turned.is_empty() && moved.is_empty() {
            return Ok(out);
        }
        // Незатухающая пара стоит на оси при всех значениях: после округления
        // коэффициентов её сторона случайна, и счёт корней ничего не доказывает.
        for l in link {
            if self.stands(l, a.value, b.value)? {
                out.gap = Some(Gap::Undamped);
                return Ok(out);
            }
        }
        let (Some(start), Some(end)) = (self.count(a.value)?, self.count(b.value)?) else {
            out.gap = Some(Gap::Unresolved);
            return Ok(out);
        };
        // между соседними пересечениями разных ветвей
        probes.sort_by(f64::total_cmp);
        let mut points: Vec<f64> = turned.clone();
        points.extend(probes.windows(2).map(|w| 0.5 * w[0] + 0.5 * w[1]));
        if !marks.is_empty() {
            marks.extend([a.value, b.value]);
            marks.sort_by(f64::total_cmp);
            points.extend(marks.windows(2).map(|w| 0.5 * w[0] + 0.5 * w[1]));
        }
        // пара на оси в обоих узлах, но не между ними: счёт на концах один и тот же
        if link.iter().any(undamped) {
            points.push(0.5 * a.value + 0.5 * b.value);
        }
        // ход далеко ушедших ветвей и повороты у самой оси внутри шага
        let mut near = !turned.is_empty();
        for (p, q) in moved {
            let (low, high) = ((a.value, p.z), (b.value, q.z));
            let inner = self.trace(low, high)?;
            points.extend(inner.iter().map(|x| x.0));
            let way: Vec<Place> = core::iter::once(low).chain(inner).chain([high]).collect();
            for w in way.windows(3) {
                let Some(x) = turn([w[0], w[1], w[2]].map(|(x, z)| (x, z.re))) else { continue };
                if self.is_near(x, w[1].1)? {
                    near = true;
                    points.push(x);
                }
            }
        }
        points.sort_by(f64::total_cmp);
        points.dedup();
        points.retain(|&x| x > a.value && x < b.value);
        let mut complete = true;
        let mut low = (a.value, start);
        for x in points {
            let Some(c) = self.count(x)? else {
                complete = false;
                continue;
            };
            complete &= self.changes(low, (x, c), (k, k + 1), &mut out.changes)?;
            low = (x, c);
        }
        complete &= self.changes(low, (b.value, end), (k, k + 1), &mut out.changes)?;
        if !complete || (out.changes.is_empty() && (crossed || near)) {
            out.gap = Some(Gap::Unresolved);
        }
        Ok(out)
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
        let omegas = self.frequencies(last.high, last, links)?;
        Ok(omegas.into_iter().any(|omega| gap <= noise_width(&d, (&low, &high), h, omega)))
    }

    /// Пара стоит на оси не только в обоих узлах, но и между ними.
    fn stands(&self, link: &Link, low: f64, high: f64) -> core::result::Result<bool, E> {
        if !undamped(link) {
            return Ok(false);
        }
        for share in [0.381, 0.853] {
            let NodePoly::Poly(d) = (self.system)(low + share * (high - low))? else {
                return Ok(false);
            };
            let (a, b) = (link.0.z.im.abs(), link.1.z.im.abs());
            let z = polish(d.poly().coeffs(), Complex::new(0.0, a + share * (b - a)));
            if !z.is_some_and(|z| z.re.abs() <= 1e-9 * z.im.abs()) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Поворот у самой оси подтверждён: при значении `x` в вершине параболы
    /// корень действительно рядом с осью или уже за ней. Иначе это излом или
    /// другая ветвь.
    fn is_near(&self, x: f64, node: Complex) -> core::result::Result<bool, E> {
        let NodePoly::Poly(d) = (self.system)(x)? else { return Ok(true) };
        let z = polish(d.poly().coeffs(), Complex::new(0.0, node.im));
        Ok(z.is_none_or(|z| z.re * node.re <= 0.0 || z.re.abs() <= 0.1 * node.re.abs()))
    }

    /// Ход ветви внутри шага: точки между концами. Пополам делится та часть, где
    /// корень сместился дальше всего по сравнению с расстоянием до оси
    /// ([`wander`]), пока такие части есть и их не больше [`PARTS`]. Корень в
    /// середине — метод Ньютона от среднего концов. М-K-114.
    fn trace(&self, low: Place, high: Place) -> core::result::Result<Vec<Place>, E> {
        let mut parts = vec![(low, high, 0)];
        while parts.len() < PARTS {
            let far =
                |p: &(Place, Place, usize)| if p.2 < DEPTH { wander(p.0.1, p.1.1) } else { 0.0 };
            let worst = (0..parts.len()).max_by(|&i, &j| far(&parts[i]).total_cmp(&far(&parts[j])));
            let Some(i) = worst.filter(|&i| far(&parts[i]) > 1.0) else { break };
            let (a, b, depth) = parts[i];
            let value = 0.5 * a.0 + 0.5 * b.0;
            let guess = Complex::new(0.5 * a.1.re + 0.5 * b.1.re, 0.5 * a.1.im + 0.5 * b.1.im);
            let NodePoly::Poly(d) = (self.system)(value)? else { break };
            // без корня значение всё равно пробное: счёт корней в нём нужен
            let middle = (value, polish(d.poly().coeffs(), guess).unwrap_or(guess));
            parts[i] = (a, middle, depth + 1);
            parts.insert(i + 1, (middle, b, depth + 1));
        }
        Ok(parts.iter().skip(1).map(|p| p.0).collect())
    }

    /// Частоты событий: корни на оси при значении параметра `value`. Нулевые
    /// корни, которые есть по обе стороны события, не считаются.
    ///
    /// Каждый корень сравнивается с самим собой, а не с размером всего набора:
    /// рядом с быстрым корнем медленная пара ±jω не должна стать нулём.
    fn frequencies(
        &self,
        value: f64,
        c: &Change,
        links: &[Link],
    ) -> core::result::Result<Vec<f64>, E> {
        let standing = c.before.zero_roots.min(c.after.zero_roots);
        let coeffs = |x: f64| -> core::result::Result<Option<Vec<Dd>>, E> {
            let NodePoly::Poly(d) = (self.system)(x)? else { return Ok(None) };
            let d = d.flush_noise();
            let all = d.poly().coeffs();
            Ok(Some(all[..all.len() - standing.min(all.len() - 1)].to_vec()))
        };
        let (Some(d), Some(low), Some(high)) = (coeffs(value)?, coeffs(c.low)?, coeffs(c.high)?)
        else {
            return Ok(Vec::new());
        };
        // Корень проходит через ноль, когда свободный член — ноль или меняет знак.
        let constant = |d: &[Dd]| d[d.len() - 1].to_f64();
        let (before, after) = (constant(&low), constant(&high));
        let zero = [before, constant(&d), after].contains(&0.0) || (before < 0.0) != (after < 0.0);
        // Кратный нуль в стороне от нуля на ничтожную долю — всё ещё нуль.
        // Доля — от наименьшего корня узлов, который точно не нуль.
        let sizes = links.iter().flat_map(|(a, b)| [a, b]).filter(|r| r.z.abs() > r.radius);
        let sizes = sizes.map(|r| r.z.abs());
        let least = if zero { 1e-7 * sizes.fold(f64::INFINITY, f64::min) } else { 0.0 };
        let moved = c.before.count.right.abs_diff(c.after.count.right);
        let mut need = moved.max(c.before.count.axis.abs_diff(c.after.count.axis));
        let mut found: Vec<(f64, f64)> = Vec::new();
        let mut accept = |guess: f64| {
            let Some(z) = polish(&d, Complex::new(0.0, guess)) else { return 0 };
            let (re, omega) = (z.re.abs(), z.im.abs());
            let known = found.iter().any(|x| (x.1 - omega).abs() <= NEAR * omega);
            if omega > least && re <= NEAR * omega && !known {
                found.push((re / omega, omega));
            }
            found.len()
        };
        let mut pairs = 0;
        for (a, b) in links {
            let (from, to) = (a.z.im.abs(), b.z.im.abs());
            let f = zero_share(a.z.re, b.z.re);
            let f = if (0.0..=1.0).contains(&f) { f } else { 0.5 };
            for guess in [from + f * (to - from), from, to] {
                pairs = accept(guess);
            }
        }
        // На грубой сетке корни узлов далеки от события: перебор всей оси.
        if 2 * pairs + usize::from(zero) < need.max(1) {
            for guess in dips(&d) {
                accept(guess);
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        if need == 0 {
            // касание: счёт по обе стороны один
            let pair = found.first().map(|x| x.1);
            return Ok((if zero { Some(0.0) } else { pair }).into_iter().collect());
        }
        let mut out = Vec::new();
        if zero {
            out.push(0.0);
            need -= 1;
        }
        // Остаток — пары, ближайшие к оси. Одному корню пара не соответствует: он
        // ушёл через бесконечность.
        for (_, omega) in found {
            if need >= 2 {
                need -= 2;
                out.push(omega);
            }
        }
        Ok(out)
    }
}

/// Пара ±jω стоит на оси в обоих узлах.
fn undamped(link: &Link) -> bool {
    [link.0, link.1].iter().all(|r| r.side() == RootSide::Axis && r.z.im != 0.0)
}

/// Значение параметра и корень ветви при нём.
type Place = (f64, Complex);

/// Смещение корня, делённое на расстояние до оси от ближнего к ней конца. Больше
/// единицы — между концами корень мог пересечь ось дважды. М-K-114.
fn wander(a: Complex, b: Complex) -> f64 {
    let shift = (a - b).abs();
    if shift == 0.0 { 0.0 } else { shift / a.re.abs().min(b.re.abs()) }
}

/// Наибольшее число частей одного шага и делений пополам подряд: при 2⁻²⁰ шага
/// встречные пересечения разделять незачем.
const PARTS: usize = 128;
const DEPTH: usize = 20;

/// Наибольшее |Re|/ω корня, который считается вышедшим на ось, и наименьшая
/// относительная разность двух частот. Многократный корень у границы отходит от
/// неё на ε^(1/μ).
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

/// Частоты, около которых |D(jω)| проваливается относительно суммы модулей
/// слагаемых: там у многочлена могут быть корни ±jω. Сетка — 40 точек на декаду
/// между границами модулей корней (Фудзивара).
fn dips(coeffs: &[Dd]) -> Vec<f64> {
    let c: Vec<f64> = coeffs.iter().map(|x| x.to_f64().abs()).collect();
    let nonzero = |x: &f64| *x > 0.0;
    let (Some(first), Some(last)) = (c.iter().position(nonzero), c.iter().rposition(nonzero))
    else {
        return Vec::new();
    };
    // lg наибольшего |cₖ/c₀|^(1/k)
    let bound = |c: &mut dyn Iterator<Item = &f64>| {
        let lead = c.next().map_or(0.0, |x| log10(*x));
        let share = |(k, x): (usize, &f64)| (log10(*x) - lead) / (k + 1) as f64;
        c.enumerate().filter(|x| *x.1 > 0.0).map(share).fold(f64::NEG_INFINITY, f64::max)
    };
    let body = &c[first..=last];
    let (high, low) = (bound(&mut body.iter()) + 0.4, -bound(&mut body.iter().rev()) - 0.4);
    let count = (40.0 * (high - low)).clamp(0.0, 4000.0) as usize;
    let at = |i: usize| exp10(low + (high - low) * i as f64 / count.max(1) as f64);
    let depth = |omega: f64| {
        let p = horner(coeffs, Complex::new(0.0, omega).into()).0.abs();
        p / c.iter().fold(0.0, |s, a| s * omega + a)
    };
    let values: Vec<f64> = (0..=count).map(|i| depth(at(i))).collect();
    let dip = |i: &usize| values[*i] < values[*i - 1] && values[*i] <= values[*i + 1];
    (1..count).filter(dip).map(at).collect()
}

/// Корень многочлена рядом с `start`: метод Ньютона в double-double.
fn polish(coeffs: &[Dd], start: Complex) -> Option<Complex> {
    let mut z = ComplexDd::from(start);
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
/// Встречные пересечения внутри одного шага разделяются пробными точками: если
/// корень за шаг сместился дальше, чем до оси, шаг делится до 128 частей. Не
/// удалось — [`Critical::unresolved`]. Туда же попадают шаги, где ветвь подошла к
/// оси и повернула, а пробная точка события не нашла.
///
/// Шаги независимы: с признаком сборки `parallel` они считаются в пуле потоков
/// вызывающей стороны, и ответ от числа потоков не зависит.
///
/// # Errors
/// Отказ `system`; [`Error::NotFinite`], [`Error::OutOfDomain`] — узлы
/// негодны; [`Error::Cancelled`] — отмена: неполный список неотличим от
/// полного.
pub fn critical<E: From<Error> + Send>(
    nodes: &[LocusNode],
    system: impl Fn(f64) -> core::result::Result<NodePoly, E> + Sync,
    cancel: &dyn Cancel,
) -> core::result::Result<Critical, E> {
    check(nodes)?;
    let cancel = &Latch::new(cancel);
    let search = Search { system, cancel };
    let steps = nodes.len().saturating_sub(1);
    let links = map_ordered::<_, E>(steps, |k| Ok(follow(&nodes[k].roots, &nodes[k + 1].roots)))?;
    let flips = search.flips(nodes)?;
    let parts = map_ordered::<_, E>(steps, |k| search.step(k, nodes, &links, &flips))?;
    let mut out = Critical::default();
    let mut changes: Vec<Change> = Vec::new();
    for (k, part) in parts.into_iter().enumerate() {
        match part.gap {
            Some(Gap::Unresolved) => out.unresolved.push((k, k + 1)),
            Some(Gap::Undamped) => out.undamped.push((k, k + 1)),
            None => {}
        }
        changes.extend(part.changes);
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
        // Незатухающая пара ушла через бесконечность: на оси корня нет, а её
        // частота у самого события — случайное большое число.
        let gone =
            |f: &Flip| f.leading && (f.value - value).abs() <= 4.0 * f64::EPSILON * value.abs();
        let omegas = if flips.iter().any(gone) {
            Vec::new()
        } else {
            search.frequencies(value, &c, &links[c.nodes.0])?
        };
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
