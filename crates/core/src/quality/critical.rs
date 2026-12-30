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
use crate::poly::{Bounded, Poly};
use crate::roots::{Roots, find};
use crate::routh::{Degeneracy, NodePoly, RootCount, Routh, Stability, map_ordered, routh};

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
        boundary(self.before, self.after)
    }

    /// Пересечение оси, то есть Kкр: не касание и не [`Direction::OnAxis`].
    #[must_use]
    pub fn is_critical(&self) -> bool {
        matches!(self.direction, Direction::Right | Direction::Left)
    }
}

/// Корень ушёл через бесконечность: старший коэффициент обратился в ноль. На оси
/// его нет ни при каком шаге сетки, но число правых корней меняется, и вместе с ним
/// бывает — устойчивость. М-K-114.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Escape {
    /// Значение параметра.
    pub value: f64,
    /// Число правых и осевых корней до и после.
    pub before: RootCount,
    /// То же после.
    pub after: RootCount,
    /// Номера узлов, между которыми это случилось.
    pub nodes: (usize, usize),
}

impl Escape {
    /// Граница устойчивости всей системы: как у [`Crossing::boundary`].
    #[must_use]
    pub fn boundary(&self) -> Option<Boundary> {
        boundary(self.before, self.after)
    }
}

fn boundary(before: RootCount, after: RootCount) -> Option<Boundary> {
    let stable = |c: RootCount| c.stability() == Stability::Stable;
    match (stable(before), stable(after)) {
        (true, false) => Some(Boundary::Destabilizes),
        (false, true) => Some(Boundary::Stabilizes),
        _ => None,
    }
}

/// События годографа на мнимой оси. М-K-114.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Critical {
    /// Все события по возрастанию параметра, при равных — по возрастанию ω.
    pub events: Vec<Crossing>,
    /// Номера соседних узлов, между которыми событие возможно, но не определено:
    /// корень ушёл через бесконечность вместе с другим событием, внутри шага
    /// система вырождена,
    /// незатухающая пара сошла с оси или ветвь повернула так близко к оси, что
    /// касание от промаха не отличить. Сетку надо сгустить.
    pub unresolved: Vec<(usize, usize)>,
    /// Номера соседних узлов, между которыми пара ±jω не сходит с оси. Границы
    /// устойчивости там нет, события других ветвей не ищутся.
    pub undamped: Vec<(usize, usize)>,
    /// Уходы корня через бесконечность по возрастанию параметра. Назвать
    /// пересечение первым они не мешают.
    pub escapes: Vec<Escape>,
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
        self.escapes.sort_by(|a, b| a.value.total_cmp(&b.value));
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
    let turn = turn([(n0.value, a.0.z.re), (n1.value, a.1.z.re), (n2.value, b.1.z.re)])?;
    (turn.1 <= 0.1 * a.1.z.re.abs()).then_some(turn.0)
}

/// Re по трём значениям параметра одного знака, среднее — ближе всех к оси.
/// Возвращает вершину параболы: значение параметра и расстояние до оси;
/// отрицательное — вершина уже за осью.
fn turn([(x0, y0), (x1, y1), (x2, y2)]: Bend) -> Option<(f64, f64)> {
    let (r0, r1) = (y0.abs(), y1.abs());
    if r1 < r0 { vertex([(x0, y0), (x1, y1), (x2, y2)]) } else { None }
}

/// Как [`turn`], но крайние точки могут стоять от оси так же, как средняя: у
/// симметричной вершины так и выходит.
fn vertex([(x0, y0), (x1, y1), (x2, y2)]: Bend) -> Option<(f64, f64)> {
    let (r0, r1, r2) = (y0.abs(), y1.abs(), y2.abs());
    if y0 * y1 <= 0.0 || y1 * y2 <= 0.0 || r1 > r0.min(r2) || x0 == x1 || x1 == x2 {
        return None;
    }
    if r0 == r1 && r1 == r2 {
        return Some((x1, r1));
    }
    let (s1, s2) = ((r1 - r0) / (x1 - x0), (r2 - r1) / (x2 - x1));
    let shift = -(s1 * (x2 - x1) + s2 * (x1 - x0)) / (2.0 * (s2 - s1));
    // наклон в узле и кривизна
    let slope = (s1 * (x2 - x1) + s2 * (x1 - x0)) / (x2 - x0);
    Some((x1 + shift, r1 + slope * shift / 2.0))
}

/// Ветви шага, в котором корень ушёл через бесконечность. Самый далёкий корень
/// одного конца — тот же, что самый далёкий у другого, хотя между ними вся
/// плоскость. По расстоянию он достался бы чужой ветви, и её скачок выглядел бы
/// поворотом у оси.
fn through_infinity(a: &LocusNode, b: &LocusNode) -> Vec<Link> {
    let farthest = |n: &LocusNode| {
        let real = n.roots.iter().enumerate().filter(|(_, r)| r.z.im == 0.0 && r.multiplicity == 1);
        real.max_by(|x, y| x.1.z.abs().total_cmp(&y.1.z.abs())).map(|(i, _)| i)
    };
    let (Some(i), Some(j)) = (farthest(a), farthest(b)) else { return follow(&a.roots, &b.roots) };
    let rest = |n: &LocusNode, i: usize| [&n.roots[..i], &n.roots[i + 1..]].concat();
    let mut links = follow(&rest(a, i), &rest(b, j));
    links.push((a.roots[i], b.roots[j]));
    links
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
    /// Пара на оси в крайнем узле: она найдена по корням, и порядок там может падать.
    edge: bool,
    nodes: (usize, usize),
}

/// Старший или свободный коэффициент сменил знак.
struct Flip {
    step: usize,
    value: f64,
    /// Старший обратился в ноль внутри шага: корень ушёл через бесконечность.
    leaves: bool,
}

/// Узлы, добавленные внутри шага.
#[derive(Default)]
struct Inner {
    nodes: Vec<LocusNode>,
    /// Ветви шага целиком: годятся, если узлов не добавлено.
    links: Vec<Link>,
    /// Пробные значения, где система вырождена или корни не найдены.
    blind: Vec<f64>,
}

/// Ветви, которые проходят ось при одном значении параметра: ω и направление.
#[derive(Default)]
struct Found {
    events: Vec<(f64, Direction)>,
    /// Счёт корней сменился сильнее, чем объясняют найденные ветви.
    lost: bool,
}

/// Что найдено внутри одного шага сетки.
#[derive(Default)]
struct Part {
    changes: Vec<Change>,
    /// Событие возможно, но не определено.
    unresolved: bool,
}

struct Search<'a, S> {
    system: S,
    cancel: &'a dyn Cancel,
}

/// Столько раз внутри одного отрезка число корней меняться не должно: корней
/// не больше предела порядка, остальное — шум округления коэффициентов.
const MAX_CHANGES: usize = 200;

impl<E: From<Error> + Send, S: Fn(f64) -> core::result::Result<NodePoly, E> + Sync> Search<'_, S> {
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

    /// Коэффициенты по возрастанию степени; шум — точные нули. `None` — система
    /// вырождена.
    ///
    /// Счёт — от свободного члена: там, где старший коэффициент обратился в ноль,
    /// многочлен короче, и от старшей степени номера съехали бы.
    fn powers(&self, x: f64) -> core::result::Result<Option<Vec<f64>>, E> {
        let NodePoly::Poly(d) = (self.system)(x)? else { return Ok(None) };
        Ok(Some(d.flush_noise().poly().coeffs().iter().rev().map(|c| c.to_f64()).collect()))
    }

    /// Значения, при которых старший или свободный коэффициент меняет знак: корень
    /// уходит через бесконечность или через ноль.
    ///
    /// По корням в узлах этого не видно: ушёл один, пришёл другой, и их число
    /// справа прежнее. Знаки сравниваются в каждом узле: по краям всей сетки судить
    /// нельзя, перемены в разных её местах дают на краях тот же набор (R-bug010-2).
    /// Чётное число перемен внутри одного шага по знакам не видно; его выдаёт скорость
    /// старшего коэффициента ([`Search::approach`]).
    ///
    /// Сборка меняет знак всего многочлена, чтобы старший коэффициент остался
    /// положительным. Поэтому сравниваются знаки всех коэффициентов: ушёл через
    /// бесконечность один корень — сменились остальные. Обратились в ноль сразу и
    /// старший, и свободный — сменились только средние.
    ///
    /// `sides` — соседние значения для [`Search::leaves`] у шага с этим номером.
    fn flips(
        &self,
        nodes: &[LocusNode],
        sides: impl Fn(usize, f64) -> [f64; 2],
    ) -> core::result::Result<Vec<Flip>, E> {
        let mut out = Vec::new();
        let coeff = |c: &[f64], k: usize| c.get(k).copied().unwrap_or(0.0);
        let all = map_ordered::<_, E>(nodes.len(), |k| self.powers(nodes[k].value))?;
        // формально старшие и свободные коэффициенты бывают нулями при всех A
        let known = || all.iter().flatten();
        let used = |k: &usize| known().any(|c| coeff(c, *k) != 0.0);
        let powers = 0..known().map(Vec::len).max().unwrap_or(0);
        let (Some(low), Some(top)) = (powers.clone().find(used), powers.rev().find(used)) else {
            return Ok(out);
        };
        let signs = |c: &[f64]| -> Vec<i8> {
            let sign = |c: f64| i8::from(c > 0.0) - i8::from(c < 0.0);
            (low..=top).map(|k| sign(coeff(c, k))).collect()
        };
        for i in 0..nodes.len().saturating_sub(1) {
            let j = i + 1;
            // у вырожденного узла знаков нет: его шаги и так не решены
            let (Some(a), Some(b)) = (&all[i], &all[j]) else { continue };
            let (sa, sb) = (signs(a), signs(b));
            if sa == sb {
                continue;
            }
            let (from, to) = (nodes[i].value, nodes[j].value);
            for n in 0..sa.len() {
                let outer = n == 0 || n == top - low;
                if sa[n] == sb[n] {
                    continue;
                }
                // ноль ровно в узле
                if sa[n] == 0 || sb[n] == 0 {
                    if outer {
                        let value = if sa[n] == 0 { from } else { to };
                        out.push(Flip { step: i, value, leaves: false });
                    }
                    continue;
                }
                let (mut x, mut y) = (from, to);
                for _ in 0..60 {
                    let middle = 0.5 * x + 0.5 * y;
                    match self.powers(middle)?.map(|c| signs(&c)) {
                        Some(s) if s[n] == sa[n] => x = middle,
                        Some(_) => y = middle,
                        None => (x, y) = (middle, middle),
                    }
                }
                let value = 0.5 * x + 0.5 * y;
                let inside = value > from && value < to;
                let leaves = inside && self.leaves(value, sides(i, value))?;
                if outer || leaves {
                    out.push(Flip { step: i, value, leaves });
                }
            }
        }
        Ok(out)
    }

    /// Коэффициенты ([`Search::powers`]) при соседних значениях `sides`, кроме `x`.
    fn around(&self, x: f64, sides: [f64; 2]) -> core::result::Result<Vec<Vec<f64>>, E> {
        let mut out = Vec::with_capacity(2);
        for side in sides {
            if side != x
                && let Some(c) = self.powers(side)?
            {
                out.push(c);
            }
        }
        Ok(out)
    }

    /// При значении `x` старший коэффициент обращается в ноль: корень уходит через
    /// бесконечность, и на оси его нет.
    ///
    /// `sides` — два соседних значения внутри сетки, на 10⁻³ её шага в стороны.
    /// Коэффициент сравнивается с собой же рядом, а не с постоянным допуском:
    /// место события известно с ошибкой, которую у A = 0 не выразить долей |A|.
    /// Общий множитель многочлена на ответ не влияет.
    fn leaves(&self, x: f64, sides: [f64; 2]) -> core::result::Result<bool, E> {
        let Some(here) = self.powers(x)? else { return Ok(true) };
        let around = self.around(x, sides)?;
        let nonzero = |c: &Vec<f64>| c.iter().rposition(|v| *v != 0.0);
        let Some(top) = around.iter().filter_map(nonzero).max() else { return Ok(false) };
        let coeff = |c: &[f64], k: usize| c.get(k).copied().unwrap_or(0.0).abs();
        // доля старшего коэффициента: остальные — в долях своих соседних значений
        let share = |c: &[f64]| {
            let rest = (0..top).filter_map(|k| {
                let near = around.iter().map(|c| coeff(c, k)).fold(0.0, f64::max);
                (near > 0.0).then(|| coeff(c, k) / near)
            });
            coeff(c, top) / rest.fold(0.0, f64::max)
        };
        // с одной стороны он может остаться нулём: порядок меняется в самом узле
        let near = around.iter().map(|c| share(c)).fold(0.0, f64::max);
        Ok(share(&here) <= VANISHED * near)
    }

    /// Уход корней через бесконечность — всё, что случилось при значении `x`: корни,
    /// которые остались конечными, на оси не стоят, и число нулевых не менялось.
    ///
    /// Уйти может и несколько сразу: при 1 + R·G = 0 обращаются в ноль все коэффициенты,
    /// где стоит эта сумма (R-bug010-12). Конечные корни — у многочлена без них.
    /// `sides` — как у [`Search::leaves`].
    fn is_alone(
        &self,
        x: f64,
        (before, after): (&Routh, &Routh),
        sides: [f64; 2],
    ) -> core::result::Result<bool, E> {
        // нулевые корни, которые стоят на месте, уходу не помеха
        let still = before.zero_roots.min(after.zero_roots);
        if before.count.axis != still || after.count.axis != still {
            return Ok(false);
        }
        let (Some(here), around) = (self.powers(x)?, self.around(x, sides)?) else {
            return Ok(false);
        };
        // доля каждого коэффициента от него же рядом; тот, что нуль и рядом, — тоже нуль
        let coeff = |c: &[f64], k: usize| c.get(k).copied().unwrap_or(0.0).abs();
        let count = around.iter().map(Vec::len).max().unwrap_or(0);
        let share = |k: usize| {
            let near = around.iter().map(|c| coeff(c, k)).fold(0.0, f64::max);
            if near > 0.0 { coeff(&here, k) / near } else { 0.0 }
        };
        let shares: Vec<f64> = (0..count).map(share).collect();
        let least = VANISHED * shares.iter().copied().fold(0.0, f64::max);
        let Some(top) = shares.iter().rposition(|s| *s > least) else { return Ok(false) };
        if top < still || shares[still] <= least {
            // вместе со старшим исчез и свободный член: через ноль прошёл другой корень
            return Ok(false);
        }
        let finite: Vec<f64> = here[still..=top].iter().rev().copied().collect();
        match find(&(&Poly::new(finite)?).into(), self.cancel) {
            Ok(roots) => Ok(!roots.groups().iter().any(|g| is_still(&RootPoint::from(g)))),
            Err(Error::Cancelled) => Err(Error::Cancelled.into()),
            Err(_) => Ok(false),
        }
    }

    /// Повороты ветвей в узле `k + 1`, которые дошли до оси или неотличимы от этого:
    /// значение параметра и «неотличим». `skip` — шаги, которые не разбираются.
    ///
    /// Поворот ищется один раз и достаётся тому шагу, где найден: вершина первой
    /// параболы бывает в одном шаге, а пересечение — в соседнем (BUG-010).
    fn turns(
        &self,
        k: usize,
        nodes: &[LocusNode],
        links: &[Vec<Link>],
        skip: impl Fn(usize) -> bool,
    ) -> core::result::Result<Vec<(f64, bool)>, E> {
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled.into());
        }
        let mut out = Vec::new();
        let w = &nodes[k..k + 3];
        for l in links[k].iter().filter(|l| l.1.z.re.abs() < l.0.z.re.abs() && l.1.z.im >= 0.0) {
            for next in links[k + 1].iter().filter(|next| next.0 == l.1) {
                let way = [(&w[0], l.0), (&w[1], l.1), (&w[2], next.1)];
                let Some((x, _)) = turn(way.map(|(n, r)| (n.value, r.z.re))) else { continue };
                if skip(k + usize::from(x > w[1].value)) {
                    continue;
                }
                let way = way.map(|(n, root)| Place { node: n.clone(), root });
                match self.dive(way)? {
                    Turn::Clear => {}
                    Turn::Crosses(x) => out.push((x, false)),
                    Turn::Near(x) => out.push((x, true)),
                }
            }
        }
        Ok(out)
    }

    /// Пара, которая стоит на оси ровно в узле `at`, рядом с ним с неё сходит: число
    /// корней в самом узле и первое значение в сторону `to`, где пара уже в стороне, с его
    /// числом корней. `None` — пары на оси нет или решить нельзя.
    ///
    /// В узле решают корни, а не счёт по Раусу: сторону пары на оси он выбирает по
    /// округлению коэффициентов, и рядом с узлом тоже (BUG-014).
    fn settled(&self, at: &LocusNode, to: f64) -> core::result::Result<Option<Settled>, E> {
        let sum = |n: &LocusNode, of: &dyn Fn(&RootPoint) -> bool| {
            n.roots.iter().filter(|r| of(r)).map(|r| r.multiplicity).sum::<usize>()
        };
        let zeros = |n: &LocusNode| sum(n, &|r| r.z == Complex::ZERO);
        // двойной нуль — та же пара, но при ω = 0
        if (!undamped(at) && zeros(at) < 2) || at.value == to {
            return Ok(None);
        }
        let right = |r: &RootPoint| r.z.re > 0.0 && !is_still(r);
        let count = RootCount { right: sum(at, &right), axis: sum(at, &is_still) };
        for share in EDGE {
            let x = at.value + share * (to - at.value);
            let Some(node) = self.node(x)? else { return Ok(None) };
            let pair = |r: &RootPoint| r.z.im != 0.0 && is_exact(r);
            if node.roots.iter().any(pair) || (!undamped(at) && zeros(&node) == zeros(at)) {
                continue;
            }
            // остальные корни сторону не сменили, иначе рядом есть и другое событие
            let right_here = |r: &RootPoint| r.z.re > 0.0 && !is_exact(r);
            let same = |(p, q): &Link| is_still(p) || right(p) == right_here(q);
            if !follow(&at.roots, &node.roots).iter().all(same) {
                return Ok(None);
            }
            // сторона решена, когда корни и счёт по Раусу согласны
            let Some(c) = self.count(x)? else { return Ok(None) };
            if c.count.right == sum(&node, &right_here) {
                let at = Routh { count, zero_roots: zeros(at), ..c };
                return Ok(Some(Settled { at, x, inside: c }));
            }
        }
        Ok(None)
    }

    /// Окрестность внутреннего узла `at`, в котором пара стоит на оси. Событие там одно, и
    /// место его — узел: по Раусу рядом выходило ещё одно, ложное (R-bug010-10). `near` —
    /// куда смотреть в обе стороны, `steps` — номера соседних шагов.
    fn stand(
        &self,
        at: &LocusNode,
        near: [f64; 2],
        steps: (usize, usize),
    ) -> core::result::Result<Option<Stand>, E> {
        // пара рядом с осью, но не на ней
        if !at.roots.iter().any(is_exact) {
            return Ok(None);
        }
        let Some(a) = self.settled(at, near[0])? else { return Ok(None) };
        let Some(b) = self.settled(at, near[1])? else { return Ok(None) };
        // Пара вернулась на свою сторону. Если от оси она отошла не сразу, между узлом и
        // этим местом могло быть и два перехода: их найдёт общий поиск
        let far = |s: &Settled, to: f64| (s.x - at.value) / (to - at.value) > 2.0 * EDGE[1];
        if a.inside.count == b.inside.count && (far(&a, near[0]) || far(&b, near[1])) {
            return Ok(None);
        }
        // Медленная пара рядом с осью тоже кажется стоящей на ней, а место её события —
        // дальше от узла: его найдёт общий поиск
        let mut found = Vec::new();
        self.changes((a.x, a.inside), (b.x, b.inside), steps, &mut found)?;
        let away = |x: f64| {
            let to = if x < at.value { near[0] } else { near[1] };
            (x - at.value) / (to - at.value) > EDGE[0]
        };
        if found.iter().any(|c| away(c.low) || away(c.high)) {
            return Ok(None);
        }
        // Все перемены — в стороне от узла: место события точное, общий поиск найдёт его же
        if let (Some(first), Some(last)) = (found.first(), found.last()) {
            let band = self.band(at, near)?;
            if first.low > at.value + band || last.high < at.value - band {
                return Ok(None);
            }
        }
        let order = order(at);
        if [&a, &b].iter().any(|s| s.inside.degree != order) {
            // заодно уходит корень через бесконечность: решает общий поиск
            return Ok(None);
        }
        let change = Change {
            low: a.x,
            high: b.x,
            before: a.inside,
            after: b.inside,
            axis: Some((at.value, at.value)),
            edge: false,
            nodes: steps,
        };
        Ok(Some(Stand { from: Some(a), to: Some(b), change }))
    }

    /// Насколько место события может отойти от узла `at`, в котором пара стоит на оси:
    /// 10⁻¹³ шага либо полоса, где сторону пары решает одно округление коэффициентов
    /// ([`noise_width`] без запаса).
    fn band(&self, at: &LocusNode, near: [f64; 2]) -> core::result::Result<f64, E> {
        let step = (near[1] - at.value).max(at.value - near[0]);
        let least = 1e-13 * step;
        let Some(pair) = at.roots.iter().find(|r| r.z.im > 0.0 && is_exact(r)) else {
            return Ok(least);
        };
        let h = 1e-4 * (near[1] - at.value).min(at.value - near[0]);
        let poly = |x: f64| (self.system)(x);
        let (NodePoly::Poly(d), NodePoly::Poly(low), NodePoly::Poly(high)) =
            (poly(at.value)?, poly(at.value - h)?, poly(at.value + h)?)
        else {
            return Ok(least);
        };
        let width = noise_width(&d, (&low, &high), h, pair.z.im) / (4 * (d.degree() + 1)) as f64;
        Ok(if width.is_finite() { least.max(width.min(EDGE[0] * step)) } else { least })
    }

    /// Один шаг сетки: смены числа корней между узлами `k` и `k + 1`.
    ///
    /// `stands` — узлы, где пара стоит на оси: их окрестности уже разобраны.
    fn step(
        &self,
        k: usize,
        nodes: &[LocusNode],
        links: &[Vec<Link>],
        flips: &[Flip],
        turns: &[(f64, bool)],
        stands: &[Stand],
    ) -> core::result::Result<Part, E> {
        // спокойный шаг корней не считает, поэтому отмена опрашивается и здесь
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled.into());
        }
        let (a, b, link) = (&nodes[k], &nodes[k + 1], &links[k]);
        let mut out = Part::default();
        let known = |x: f64| stands.iter().any(|s| s.covers(x));
        if a.value == b.value || stands.iter().any(|s| s.covers(a.value) && s.covers(b.value)) {
            return Ok(out);
        }
        // повороты ветвей, которые дошли до оси или неотличимы от этого внутри шага
        let own = turns.iter().filter(|t| t.0 > a.value && t.0 <= b.value && !known(t.0));
        let near = own.clone().any(|t| t.1);
        let turned: Vec<f64> = own.map(|t| t.0).collect();
        // край области внутри шага
        let start = stands.iter().filter(|s| s.covers(a.value)).find_map(|s| s.to.as_ref());
        let end = stands.iter().filter(|s| s.covers(b.value)).find_map(|s| s.from.as_ref());
        // у пары, которая стоит на оси, сторона случайна
        let still =
            |(p, q): &Link| (start.is_some() && is_still(p)) || (end.is_some() && is_still(q));
        let crossed = link.iter().any(|l| opposite(l.0.side(), l.1.side()) && !still(l));
        // знак коэффициента сменился: пробные точки по обе стороны каждой смены
        let mut marks: Vec<f64> = flips.iter().filter(|f| f.step == k).map(|f| f.value).collect();
        let (left, right) = (Counts::of(&a.roots), Counts::of(&b.roots));
        let whole = start.is_none() && end.is_none();
        let quiet = left.axis == 0 && left == right && !crossed && whole && marks.is_empty();
        if quiet && turned.is_empty() {
            return Ok(out);
        }
        let place = |s: Option<&Settled>, x: f64| match s {
            Some(s) => Ok(Some((s.x, s.inside))),
            None => self.count(x).map(|c| c.map(|c| (x, c))),
        };
        let (Some(mut low), Some(high)) = (place(start, a.value)?, place(end, b.value)?) else {
            out.unresolved = true;
            return Ok(out);
        };
        let mut points: Vec<f64> = turned.clone();
        if !marks.is_empty() {
            marks.extend([a.value, b.value]);
            marks.sort_by(f64::total_cmp);
            points.extend(marks.windows(2).map(|w| 0.5 * w[0] + 0.5 * w[1]));
        }
        points.sort_by(f64::total_cmp);
        points.dedup();
        points.retain(|&x| x > a.value && x < b.value);
        let mut complete = true;
        let nodes = (k, k + 1);
        points.retain(|&x| x > low.0 && x < high.0);
        for x in points {
            let Some(c) = self.count(x)? else {
                complete = false;
                continue;
            };
            complete &= self.changes(low, (x, c), nodes, &mut out.changes)?;
            low = (x, c);
        }
        complete &= self.changes(low, high, nodes, &mut out.changes)?;

        if !complete || (out.changes.is_empty() && (crossed || near)) {
            out.unresolved = true;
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
            out.push(Change { low, high, before, after, axis, edge: false, nodes });
            (low, before) = (high, after);
        }
        Ok(before.count == last.count)
    }

    /// Продолжение той же смены: разрыв между ними — соседние f64, шум
    /// ([`noise_width`]) или короткий отрезок, где корень стоит на оси точно:
    /// малый свободный член по М-B-003 считается нулём. У касания скорость корня
    /// стремится к нулю, а полоса — к бесконечности, поэтому разрыв не шире
    /// 10⁻⁶ шага исходной сетки `step`.
    fn joins(
        &self,
        last: &Change,
        next: &Change,
        links: &[Link],
        step: f64,
        sides: [f64; 2],
    ) -> core::result::Result<bool, E> {
        let gap = next.low - last.high;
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
        let omegas = self.frequencies(last.high, last, links, sides)?;
        Ok(omegas
            .events
            .into_iter()
            .any(|(omega, _)| gap <= noise_width(&d, (&low, &high), h, omega)))
    }

    /// Корни при значении параметра, которого нет в сетке. `None` — система
    /// вырождена или корни не найдены.
    fn node(&self, value: f64) -> core::result::Result<Option<LocusNode>, E> {
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled.into());
        }
        let NodePoly::Poly(d) = (self.system)(value)? else { return Ok(None) };
        match find(&d, self.cancel) {
            Ok(roots) => {
                let node = LocusNode::new(value, &roots);
                Ok(node.roots.iter().all(|r| r.check().is_ok()).then_some(node))
            }
            Err(Error::Cancelled) => Err(Error::Cancelled.into()),
            Err(_) => Ok(None),
        }
    }

    /// При значении `x` на оси есть пара ±jω с точностью [`STANDING`]. По кругу
    /// корня об этом не судят: округление коэффициентов в него не входит, а у
    /// почти кратных корней он велик.
    fn has_pair(&self, x: f64) -> core::result::Result<bool, E> {
        let NodePoly::Poly(d) = (self.system)(x)? else { return Ok(false) };
        let Some(node) = self.node(x)? else { return Ok(false) };
        let mut upper = node.roots.iter().filter(|r| r.z.im > 0.0);
        Ok(upper.any(|r| {
            polish(d.poly().coeffs(), r.z).is_some_and(|z| z.re.abs() <= STANDING * z.im.abs())
        }))
    }

    /// Пара стоит на оси хотя бы в одном узле и между узлами. Во втором узле она бывает
    /// двойным нулём.
    fn holds(&self, a: &LocusNode, b: &LocusNode) -> core::result::Result<bool, E> {
        if a.value == b.value || (!undamped(a) && !undamped(b)) {
            return Ok(false);
        }
        for share in [0.381, 0.853] {
            if !self.has_pair(a.value + share * (b.value - a.value))? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Незатухающая пара: стоит на оси и поодаль от шага.
    ///
    /// `far` — значения на 0,01 исходного шага в обе стороны от отрезка. У самого
    /// пересечения короткий отрезок похож на стоящую пару, а поодаль — нет. За край
    /// сетки не выходить: в самом крайнем узле пара может стоять и одна (BUG-014).
    fn stands(
        &self,
        a: &LocusNode,
        b: &LocusNode,
        far: [Option<f64>; 2],
    ) -> core::result::Result<bool, E> {
        if !self.holds(a, b)? {
            return Ok(false);
        }
        for x in far.into_iter().flatten() {
            if self.has_pair(x)? {
                return Ok(true);
            }
        }
        // отойти некуда: сетка — один этот шаг
        Ok(far == [None, None])
    }

    /// Шаги, соседние со стоящей парой, в которых она ещё не сошла с оси: пара
    /// уходит внутри шага или у нуля неотличима от двойного нуля. Что происходит
    /// там с другими ветвями, счёт корней не покажет.
    fn leaving(
        &self,
        nodes: &[LocusNode],
        standing: &[bool],
    ) -> core::result::Result<Vec<bool>, E> {
        let mut out = vec![false; standing.len()];
        let on_axis = |n: &LocusNode| {
            let still = n.roots.iter().filter(|r| is_still(r));
            still.map(|r| r.multiplicity).sum::<usize>() >= 2
        };
        let clings = |from: &LocusNode, to: &LocusNode| -> core::result::Result<bool, E> {
            let x = from.value + 1e-3 * (to.value - from.value);
            Ok(on_axis(from) && x != from.value && self.node(x)?.is_some_and(|n| on_axis(&n)))
        };
        for k in (0..standing.len()).filter(|&k| standing[k]) {
            let mut j = k + 1;
            while j < standing.len() && !standing[j] && clings(&nodes[j], &nodes[j + 1])? {
                out[j] = true;
                j += 1;
            }
            let mut j = k;
            while j > 0 && !standing[j - 1] && clings(&nodes[j], &nodes[j - 1])? {
                out[j - 1] = true;
                j -= 1;
            }
        }
        Ok(out)
    }

    /// Во сколько раз путь корня к оси за шаг длиннее расстояния до неё, если от концов
    /// шага он идёт с той же скоростью −D_A/D_p. Больше единицы — корень мог дойти до
    /// оси и вернуться, и по его местам в узлах этого не видно. М-K-114.
    ///
    /// Ветви между узлами здесь не сопоставляются: у каждого конца хватает своих корней.
    /// Корни, скорость которых не определена ([`has_speed`]), в счёт не идут.
    ///
    /// Второе число — то же для старшего коэффициента: больше единицы — внутри шага он
    /// мог обратиться в ноль, и корень ушёл через бесконечность.
    fn approach(&self, a: &LocusNode, b: &LocusNode) -> (f64, f64) {
        let step = b.value - a.value;
        let own = |n: &LocusNode, inward: f64| {
            let small = SHARE * inward;
            let at = |x: f64| match (self.system)(x) {
                Ok(NodePoly::Poly(d)) => Some(d),
                _ => None,
            };
            let (Some(d), Some(next)) = (at(n.value), at(n.value + small)) else {
                return (0.0, 0.0);
            };
            let (d, next) = (d.poly().coeffs(), next.poly().coeffs());
            // сборка держит старший коэффициент положительным и меняет знак всего
            let same = |s: f64, (x, y): (&Dd, &Dd)| s + x.to_f64().signum() * y.to_f64().signum();
            let pairs = d.iter().rev().zip(next.iter().rev());
            let sign = if pairs.fold(0.0, same) < 0.0 { -1.0 } else { 1.0 };
            let one = |r: &RootPoint| {
                let z = r.z.into();
                let ((p, slope), (q, _)) = (horner(d, z), horner(next, z));
                let q = ComplexDd::new(q.re * sign, q.im * sign);
                // за шаг, в долях расстояния до оси; плюс — к оси
                -((p - q) / slope).to_f64().re / r.z.re / SHARE
            };
            let simple = n.roots.iter().filter(|r| has_speed(r) && r.z.im >= 0.0);
            let roots = simple.map(one).filter(|x| x.is_finite()).fold(0.0, f64::max);
            let fall = (1.0 - (next[0] / d[0]).to_f64() * sign) / SHARE;
            let fall = if d.len() != next.len() { f64::MAX } else { fall };
            (roots, if fall.is_finite() { fall } else { 0.0 })
        };
        let (left, right) = (own(a, step), own(b, -step));
        (left.0.max(right.0), left.1.max(right.1))
    }

    /// Больше единицы — шаг надо делить: корень мог дойти до оси незаметно.
    fn reach(&self, a: &LocusNode, b: &LocusNode, links: &[Link]) -> f64 {
        let far = distance(links);
        if far > 1.0 {
            far
        } else if order(a) != order(b) {
            // У одного из концов порядок ниже: корень ушёл через бесконечность, пары ему
            // нет, и где он был внутри шага, неизвестно (BUG-010)
            f64::MAX
        } else {
            // Уход и другое событие в одном шаге по знакам не различить: делить, пока не
            // разойдутся
            let (roots, lead) = self.approach(a, b);
            roots.max(lead)
        }
    }

    /// Узлы, которых сетке не хватает внутри шага. М-K-114.
    ///
    /// - **Ноль параметра.** При большом |A| корни D = P + A·Q стоят у корней Q по
    ///   обе стороны нуля, а возле него уходят к корням P: по концам шага этого
    ///   не видно.
    /// - **Середины частей,** где корень сместился дальше, чем до оси ([`wander`]), шёл
    ///   к ней так быстро, что успел бы дойти ([`Search::approach`]), или его нет в одном
    ///   из концов ([`Search::reach`]). Первой делится худшая часть; частей не больше [`PARTS`].
    fn insert(&self, a: &LocusNode, b: &LocusNode) -> core::result::Result<Inner, E> {
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled.into());
        }
        let mut out = Inner { links: follow(&a.roots, &b.roots), ..Inner::default() };
        if a.value == b.value || self.holds(a, b)? {
            return Ok(out);
        }
        let through_zero = a.value < 0.0 && b.value > 0.0;
        if !through_zero && self.reach(a, b, &out.links) <= 1.0 {
            return Ok(out);
        }
        let mut parts: Vec<(LocusNode, LocusNode, usize, f64)> = Vec::new();
        let part = |a: &LocusNode, b: &LocusNode, depth: usize| {
            let far =
                if depth < DEPTH { self.reach(a, b, &follow(&a.roots, &b.roots)) } else { 0.0 };
            (a.clone(), b.clone(), depth, far)
        };
        let zero = if through_zero { self.node(0.0)? } else { None };
        if through_zero && zero.is_none() {
            out.blind.push(0.0);
        }
        match zero {
            Some(zero) => parts.extend([part(a, &zero, 0), part(&zero, b, 0)]),
            None => parts.push(part(a, b, 0)),
        }
        while parts.len() < PARTS {
            let worst = (0..parts.len()).max_by(|&i, &j| parts[i].3.total_cmp(&parts[j].3));
            let Some(i) = worst.filter(|&i| parts[i].3 > 1.0) else { break };
            let (low, high, depth, _) = &parts[i];
            let value = 0.5 * low.value + 0.5 * high.value;
            let inside = value > low.value && value < high.value;
            let Some(middle) = (if inside { self.node(value)? } else { None }) else {
                if inside {
                    out.blind.push(value);
                }
                parts[i].3 = 0.0;
                continue;
            };
            let halves = [part(low, &middle, depth + 1), part(&middle, high, depth + 1)];
            parts.splice(i..=i, halves);
        }
        out.nodes = parts.into_iter().skip(1).map(|p| p.0).collect();
        Ok(out)
    }

    /// Поворот ветви у оси: вершина уточняется, пока не выяснится, дошла ли ветвь до
    /// оси. М-K-114.
    ///
    /// «Не дошла» — только когда ни один корень не успел бы пройти внутри отрезка и
    /// половины пути до оси ([`Search::approach`]). Одного удачного предсказания параболы
    /// мало: у несимметричной вершины оно сбывается и вдали от неё, пока конец отрезка
    /// ещё в сотни раз дальше от оси, чем середина (BUG-010). У группы корней скорости
    /// нет ([`has_speed`]), и вместо неё отрезок сжимается до [`is_flat`], а парабола проверяется внутри
    /// обеих его половин ([`fits`]). Не вышло — ответа нет: [`Turn::Near`].
    fn dive(&self, mut w: [Place; 3]) -> core::result::Result<Turn, E> {
        for step in 0..60 {
            let bend = w.each_ref().map(Place::bend);
            let middle = bend[1].0;
            let Some((top, depth)) = vertex(bend) else { return Ok(Turn::Near(middle)) };
            let far = |a: &Place, b: &Place| self.approach(&a.node, &b.node).0 <= SAFE;
            let safe = far(&w[0], &w[1]) && far(&w[1], &w[2]);
            let grouped = w.iter().any(|p| !has_speed(&p.root));
            if safe && !grouped {
                return Ok(Turn::Clear);
            }
            let flat = safe && is_flat(bend, depth);
            let tried = if flat {
                vec![0.5 * bend[0].0 + 0.5 * middle, 0.5 * middle + 0.5 * bend[2].0]
            } else {
                vec![next(bend, top, step)]
            };
            let mut found = Vec::with_capacity(2);
            for x in tried {
                match self.branch(&w, x)? {
                    Ok(place) => found.push(place),
                    Err(turn) => return Ok(turn),
                }
            }
            if flat && found.iter().all(|p| fits(bend, p.bend())) {
                return Ok(Turn::Clear);
            }
            w = found.into_iter().fold(w, narrowed);
        }
        Ok(Turn::Near(w[1].node.value))
    }

    /// Та же ветвь при значении `x` внутри отрезка `w`. `Err` — ответ о повороте уже
    /// ясен: корень на оси, за осью или его не найти.
    ///
    /// Ветвь узнаётся сопоставлением всех корней ([`follow`]), а не по близости к одному
    /// месту: у оси может стоять чужая пара, и ближе окажется она (BUG-010).
    fn branch(
        &self,
        w: &[Place; 3],
        x: f64,
    ) -> core::result::Result<core::result::Result<Place, Turn>, E> {
        let middle = w[1].node.value;
        if x <= w[0].node.value || x >= w[2].node.value || x == middle {
            return Ok(Err(Turn::Near(middle)));
        }
        let Some(node) = self.node(x)? else { return Ok(Err(Turn::Near(x))) };
        // от ближней из двух соседних точек
        let side = if x > middle { &w[2] } else { &w[0] };
        let from = if (x - middle).abs() <= (side.node.value - x).abs() { &w[1] } else { side };
        let links = follow(&from.node.roots, &node.roots);
        let Some(&(_, root)) = links.iter().find(|l| l.0 == from.root) else {
            return Ok(Err(Turn::Near(x)));
        };
        if root.side() == RootSide::Axis {
            return Ok(Err(Turn::Near(x)));
        }
        if root.z.re * w[1].root.z.re < 0.0 {
            return Ok(Err(Turn::Crosses(x)));
        }
        Ok(Ok(Place { node, root }))
    }

    /// Частоты событий: корни на оси при значении параметра `value`. Нулевые
    /// корни, которые есть по обе стороны события, не считаются.
    ///
    /// Направление у каждой ветви своё: при одном значении вещественный корень
    /// может уйти влево, а пара — вправо.
    ///
    /// Каждый корень сравнивается с самим собой, а не с размером всего набора:
    /// рядом с быстрым корнем медленная пара ±jω не должна стать нулём.
    fn frequencies(
        &self,
        value: f64,
        c: &Change,
        links: &[Link],
        sides: [f64; 2],
    ) -> core::result::Result<Found, E> {
        let standing = c.before.zero_roots.min(c.after.zero_roots);
        let coeffs = |x: f64| -> core::result::Result<Option<Vec<Dd>>, E> {
            let NodePoly::Poly(d) = (self.system)(x)? else { return Ok(None) };
            let d = d.flush_noise();
            let all = d.poly().coeffs();
            Ok(Some(all[..all.len() - standing.min(all.len() - 1)].to_vec()))
        };
        let (Some(d), Some(low), Some(high)) = (coeffs(value)?, coeffs(c.low)?, coeffs(c.high)?)
        else {
            return Ok(Found::default());
        };
        // Корень проходит через ноль, когда свободный член — ноль или меняет знак. Знак
        // всего многочлена не в счёт: его меняет и сборка.
        let constant = |d: &[Dd]| d[d.len() - 1].to_f64();
        let around = self.around(value, sides)?;
        let size =
            |k: usize| around.iter().filter_map(|c| c.get(k)).fold(0.0, |s, x| x.abs().max(s));
        let usual: Vec<f64> = (standing..standing + d.len()).map(size).collect();
        let zero =
            [&low, &d, &high].iter().any(|d| constant(d) == 0.0) || turned(&low, &high, &usual);
        // Кратный нуль в стороне от нуля на ничтожную долю — всё ещё нуль.
        // Доля — от наименьшего корня узлов, который точно не нуль.
        let sizes = links.iter().flat_map(|(a, b)| [a, b]).filter(|r| r.z.abs() > r.radius);
        let sizes = sizes.map(|r| r.z.abs());
        let least = if zero { 1e-7 * sizes.fold(f64::INFINITY, f64::min) } else { 0.0 };
        let net = c.after.count.right as i64 - c.before.count.right as i64;
        let on_axis = c.before.count.axis != c.after.count.axis;
        // Простой нуль: сторона корня −cₙ/cₙ₋₁ по обе стороны события известна, и в
        // смену счёта он вносит ±1. Остальное — пары, даже если они идут навстречу.
        let side = |d: &[Dd]| {
            let before = if d.len() > 1 { d[d.len() - 2].to_f64() } else { 0.0 };
            -(constant(d) * before.signum()).signum() * f64::from(before != 0.0)
        };
        let (s1, s2) = (side(&low), side(&high));
        let step = if zero && !on_axis && s1 * s2 < 0.0 { s2 as i64 } else { 0 };
        let step = if (net - step) % 2 == 0 { step } else { 0 };
        let rest = net - step;
        let mut need =
            (rest.unsigned_abs() as usize).max(c.before.count.axis.abs_diff(c.after.count.axis));
        if zero && step == 0 {
            need = need.saturating_sub(1);
        }
        let way = |n: i64| if n > 0 { Direction::Right } else { Direction::Left };
        let whole = if on_axis {
            Direction::OnAxis
        } else if net == 0 {
            Direction::Touch
        } else {
            way(net)
        };
        let mut out = Found::default();
        if zero {
            out.events.push((0.0, if step == 0 { whole } else { way(step) }));
        }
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
        if 2 * pairs < need || (pairs == 0 && !zero) {
            for guess in dips(&d) {
                accept(guess);
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Остаток — пары, ближайшие к оси; у касания счёт по обе стороны один.
        // Одному корню пара не соответствует: он ушёл через бесконечность.
        let count = if need == 0 && !zero { 1 } else { need / 2 };
        let pair = if on_axis || rest == 0 { whole } else { way(rest) };
        out.events.extend(found.iter().take(count).map(|x| (x.1, pair)));
        out.lost = !on_axis && found.len() < count;
        Ok(out)
    }
}

/// Во сколько раз коэффициент, который обратился в ноль, меньше самого себя рядом,
/// на 10⁻³ шага: место события найдено до последних разрядов, и от обычного хода
/// коэффициента такую малость отделяют порядки.
const VANISHED: f64 = 1e-6;

/// Свободный член сменил знак относительно остальных коэффициентов. `a` и `b` —
/// многочлены по обе стороны события, соседние f64: другие коэффициенты за него
/// знака не меняют, и по ним видно, сменился ли знак у всего многочлена.
///
/// `usual` — размеры коэффициентов поодаль, по возрастанию степени. Вес — в их
/// долях: у пары ±jω один из коэффициентов в самом событии — шум около нуля, и знак
/// его случаен.
fn turned(a: &[Dd], b: &[Dd], usual: &[f64]) -> bool {
    let pairs = a.iter().rev().zip(b.iter().rev()).zip(usual);
    let weight = |((x, y), size): ((&Dd, &Dd), &f64)| {
        if *size > 0.0 { (x.to_f64() / size) * (y.to_f64() / size) } else { 0.0 }
    };
    let whole = pairs.skip(1).map(weight).fold(0.0, |s, w| s + w);
    let (own, other) = (a[a.len() - 1].to_f64(), b[b.len() - 1].to_f64());
    (own < 0.0) != ((other < 0.0) != (whole < 0.0))
}

/// Наибольшее |Re|/|z| корня, который не отличить от стоящего на оси.
const STANDING: f64 = 1e-9;

/// Корень на оси: по своему кругу или с точностью [`STANDING`].
fn is_still(r: &RootPoint) -> bool {
    r.side() == RootSide::Axis || r.z.re.abs() <= STANDING * r.z.abs()
}

/// Корень на оси с точностью, до которой его находят: место события от узла не отличить.
/// Своему кругу верят, пока он мал: у почти кратных корней он велик.
fn is_exact(r: &RootPoint) -> bool {
    let size = r.z.abs();
    let own = if r.radius <= STANDING * size { r.radius } else { 0.0 };
    r.z.re.abs() <= own.max(ROUND * size)
}

/// Правых корней нет, а на оси хотя бы один стоит. Решают корни: у D-разбиения и у
/// годографа правило одно (BUG-014).
pub(crate) fn stands_on_axis(node: &LocusNode) -> bool {
    node.roots.iter().all(|r| is_exact(r) || r.z.re < 0.0) && node.roots.iter().any(is_exact)
}

/// Наибольшее |Re|/|z| пары, которую от оси отделяет одно округление коэффициентов.
const ROUND: f64 = 1e-12;

/// В узле на оси стоит пара ±jω.
fn undamped(node: &LocusNode) -> bool {
    node.roots.iter().any(|r| r.z.im != 0.0 && is_still(r))
}

/// Точка поворота: все корни при одном значении параметра и корень ветви среди них.
#[derive(Clone)]
struct Place {
    node: LocusNode,
    root: RootPoint,
}

impl Place {
    /// Значение параметра и Re ветви.
    fn bend(&self) -> (f64, f64) {
        (self.node.value, self.root.z.re)
    }
}

/// Доля шага, на которой берётся разность для скорости: на меньшей она тонет в
/// округлении коэффициентов.
const SHARE: f64 = 1e-4;

/// Число корней узла.
fn order(n: &LocusNode) -> usize {
    n.roots.iter().map(|r| r.multiplicity).sum()
}

/// Пара сошла с оси, на которой стояла в узле.
struct Settled {
    /// Число корней в самом узле.
    at: Routh,
    /// Первое значение рядом, где пара уже в стороне, и число корней там.
    x: f64,
    inside: Routh,
}

/// Узел, в котором пара стоит на оси, и что с ней вокруг него. У крайнего узла сетки
/// одной стороны нет.
struct Stand {
    from: Option<Settled>,
    to: Option<Settled>,
    /// Смена числа корней, которая здесь случилась.
    change: Change,
}

impl Stand {
    /// Значение внутри окрестности узла, края включены.
    fn covers(&self, x: f64) -> bool {
        self.range().0 <= x && x <= self.range().1
    }

    /// Крайний узел сетки `value`.
    fn at_edge(value: f64, s: Settled, nodes: (usize, usize)) -> Self {
        let first = s.x > value;
        let change = Change {
            low: value.min(s.x),
            high: value.max(s.x),
            before: if first { s.at } else { s.inside },
            after: if first { s.inside } else { s.at },
            axis: Some((value, value)),
            edge: true,
            nodes,
        };
        let (from, to) = if first { (None, Some(s)) } else { (Some(s), None) };
        Self { from, to, change }
    }

    fn range(&self) -> (f64, f64) {
        let value = |s: &Option<Settled>, own: f64| s.as_ref().map_or(own, |s| s.x);
        (value(&self.from, self.change.low), value(&self.to, self.change.high))
    }
}

/// На какой доле шага от узла смотреть, сошла ли пара с оси.
const EDGE: [f64; 3] = [1e-9, 1e-6, 1e-3];

/// Скорость корня −D_A/D_p определена: он простой. У группы D_p — ноль.
fn has_speed(r: &RootPoint) -> bool {
    r.multiplicity == 1
}

/// Какую долю пути до оси корень может пройти за отрезок, чтобы считать, что он до неё
/// не дошёл. У излома вида √x доля не меньше половины при любом сжатии.
const SAFE: f64 = 0.5;
/// Во сколько раз концы сжатого отрезка могут быть дальше от оси, чем середина. У
/// гладкой вершины отношение падает к единице, у излома не меняется при любом сжатии:
/// чем ближе к единице, тем труднее принять склон излома за вершину.
const FLAT: f64 = 1.2;
/// Насколько корень внутри сжатого отрезка может отойти от параболы, в долях расстояния
/// до оси.
const FIT: f64 = 0.05;

/// Три точки поворота: значение параметра и Re.
type Bend = [(f64, f64); 3];

/// Расстояния до оси и наклоны обеих половин.
fn slopes(w: Bend) -> ([f64; 3], f64, f64) {
    let r = w.map(|p| p.1.abs());
    (r, (r[1] - r[0]) / (w[1].0 - w[0].0), (r[2] - r[1]) / (w[2].0 - w[1].0))
}

/// Отрезок сжат: до оси от концов почти столько же, сколько от середины, и вершина
/// параболы к оси не уходит.
fn is_flat(w: Bend, depth: f64) -> bool {
    let r = w.map(|p| p.1.abs());
    r[0].max(r[2]) <= FLAT * r[1] && depth >= 0.5 * r[1]
}

/// Точка лежит на параболе, проведённой через три точки отрезка.
fn fits(w: Bend, (x, y): (f64, f64)) -> bool {
    let (r, s1, s2) = slopes(w);
    let bend = (s2 - s1) / (w[2].0 - w[0].0);
    let guess = r[1] + (x - w[1].0) * (s1 + bend * (x - w[0].0));
    (y.abs() - guess).abs() <= FIT * r[1]
}

/// Где искать корень дальше: в вершине параболы, затем на таком расстоянии от середины,
/// где отрезок стал бы сжатым, затем в середине большей половины. Одними вершинами
/// парабола подходит к своей с одной стороны, и отрезок почти не сжимается.
fn next(w: Bend, vertex: f64, step: usize) -> f64 {
    let (r, s1, s2) = slopes(w);
    let middle = w[1].0;
    let left = middle - w[0].0 > w[2].0 - middle;
    let half = 0.5 * middle + 0.5 * if left { w[0].0 } else { w[2].0 };
    if step.is_multiple_of(3) && vertex != middle {
        return vertex;
    }
    let reach = (0.5 * (FLAT - 1.0) * r[1] * (w[2].0 - w[0].0) / (s2 - s1)).sqrt();
    if step % 3 == 1 && reach < (half - middle).abs() {
        return if left { middle - reach } else { middle + reach };
    }
    half
}

/// Отрезок с новой точкой внутри: середина — ближайшая к оси.
fn narrowed(w: [Place; 3], new: Place) -> [Place; 3] {
    let (x, y) = new.bend();
    let [(low, _), (middle, r), (high, _)] = w.each_ref().map(Place::bend);
    // вторая из двух точек могла остаться за концом, который сдвинула первая
    if x <= low || x >= high || x == middle {
        return w;
    }
    let [a, b, c] = w;
    match (x > middle, y.abs() < r.abs()) {
        (true, true) => [b, new, c],
        (true, false) => [a, b, new],
        (false, true) => [a, new, b],
        (false, false) => [new, b, c],
    }
}

/// Чем кончился поворот ветви у оси.
enum Turn {
    /// До оси ветвь не дошла.
    Clear,
    /// При этом значении она уже за осью.
    Crosses(f64),
    /// При этом значении от оси её не отличить.
    Near(f64),
}

/// Смещение корня, делённое на расстояние до оси от ближнего к ней конца. Больше
/// единицы — между концами корень мог пересечь ось дважды. М-K-114.
fn wander(a: Complex, b: Complex) -> f64 {
    let shift = (a - b).abs();
    if shift == 0.0 { 0.0 } else { shift / a.re.abs().min(b.re.abs()) }
}

/// Наибольший [`wander`] ветвей шага. Круги корней не в счёт: корень, который
/// стоит на месте, не ушёл.
fn distance(links: &[Link]) -> f64 {
    let upper = links.iter().filter(|(p, q)| p.z.im >= 0.0 || q.z.im >= 0.0);
    let moved = upper.filter(|(p, q)| (p.z - q.z).abs() > p.radius + q.radius);
    moved.map(|(p, q)| wander(p.z, q.z)).fold(0.0, f64::max)
}

/// Наибольшее число частей одного шага и делений пополам подряд: при 2⁻²⁰ шага
/// встречные пересечения разделять незачем.
const PARTS: usize = 128;
const DEPTH: usize = 20;

/// Наибольшее |Re|/ω корня, который считается вышедшим на ось, и наименьшая
/// относительная разность двух частот. Многократный корень у границы отходит от
/// неё на ε^(1/μ).
const NEAR: f64 = 1e-4;

/// Относительная погрешность корня в узле сетки, при которой узел считается
/// заново.
const ROUGH: f64 = 1e-9;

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

/// Что видно в шаге сетки по корням его концов, до поиска. М-K-114.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepView {
    /// Корень мог дойти до оси: сменилось число правых, осевых или всех корней,
    /// ветвь перешла ось, сместилась дальше, чем до оси, или повернула вплотную к
    /// ней. Такой шаг из сетки убирать нельзя.
    pub event: bool,
    /// Столько раз поиск, скорее всего, найдёт здесь корни заново. Растёт у
    /// скоплений корней: их дрожь поиск разбирает как повороты ветвей.
    pub solves: usize,
}

/// Осмотр шагов сетки без счёта корней: где искать обязательно и во что обойдётся
/// [`critical`] на всей сетке. От скорости машины не зависит.
///
/// # Errors
/// Как у [`critical`], без отказов сборки.
pub fn survey(nodes: &[LocusNode], cancel: &dyn Cancel) -> Result<Vec<StepView>> {
    check(nodes)?;
    let cancel = &Latch::new(cancel);
    let steps = nodes.len().saturating_sub(1);
    let links = map_ordered(steps, |k| {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(follow(&nodes[k].roots, &nodes[k + 1].roots))
    })?;
    let mut out: Vec<StepView> = Vec::with_capacity(steps);
    for (k, link) in links.iter().enumerate() {
        let (a, b) = (&nodes[k], &nodes[k + 1]);
        // встречные переходы число корней не меняют, но сам переход длиннее пути до оси
        let far = distance(link) > 1.0;
        let moved = Counts::of(&a.roots) != Counts::of(&b.roots);
        // круг корня накрывает ось: шаг разбирается точным счётом по Раусу
        let leans = a.roots.iter().any(|r| r.side() == RootSide::Axis && r.z.abs() > 0.0);
        let solves = usize::from(is_rough(a)) + FAR_SOLVES * usize::from(far || leans);
        out.push(StepView { event: far || moved, solves });
    }
    // повороты: вершина — в одном из двух шагов тройки
    for k in 1..steps {
        for l in links[k - 1].iter().filter(|l| l.1.z.im >= 0.0) {
            for next in links[k].iter().filter(|next| next.0 == l.1) {
                let at = |n: usize, r: &RootPoint| (nodes[n].value, r.z.re);
                let way = [at(k - 1, &l.0), at(k, &l.1), at(k + 1, &next.1)];
                let Some((_, depth)) = turn(way) else { continue };
                out[k].solves += TURN_SOLVES;
                if depth <= 0.5 * l.1.z.re.abs() {
                    out[k - 1].event = true;
                    out[k].event = true;
                }
            }
        }
    }
    Ok(out)
}

/// Корней заново на шаг, который делится или разбирается по Раусу, и на поворот
/// ветви: по замеру.
const FAR_SOLVES: usize = 8;
const TURN_SOLVES: usize = 2;

/// Грубые корни узла: поиск найдёт их заново.
fn is_rough(n: &LocusNode) -> bool {
    n.roots.iter().any(|r| r.radius > ROUGH * r.z.abs())
}

/// Критические значения параметра: все пересечения мнимой оси с уточнением.
/// Основной режим. М-K-113, М-K-114.
///
/// `nodes` — корни в узлах сетки по возрастанию параметра, `system` собирает
/// характеристический многочлен при любом его значении или объявляет его
/// вырожденным: такой шаг попадает в [`Critical::unresolved`]. Между узлами число
/// правых и осевых корней делением пополам доводится до двух соседних f64.
///
/// Шаг, где корень сместился дальше, чем до оси, делится до 128 частей: корни в
/// серединах ищет [`find`], и часть разбирается как обычный шаг. Так же узлом
/// становится нуль параметра внутри шага. Если `system` там не собирается, шаг —
/// [`Critical::unresolved`], а не отказ. Поворот ветви у оси уточняется, пока не
/// выяснится, дошла ли она до неё.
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
    // При нуле параметра система может и не собраться (порядок нулевой, T = 0). Это
    // не отказ поиска, а особая точка: в сетку её поставил он сам.
    let system = |x: f64| match system(x) {
        Err(_) if x == 0.0 && !cancel.is_cancelled() => {
            Ok(NodePoly::Degenerate(Degeneracy::Declared))
        }
        r => r,
    };
    let search = Search { system, cancel };
    // Грубые корни (метод 1.1 на высоком порядке) пересчитываются: рядом с точными
    // корнями добавленных узлов их ошибка выглядит поворотом ветви.
    let exact;
    let nodes = if nodes.iter().any(is_rough) {
        exact = map_ordered::<_, E>(nodes.len(), |k| {
            let own = if is_rough(&nodes[k]) { search.node(nodes[k].value)? } else { None };
            Ok(own.unwrap_or_else(|| nodes[k].clone()))
        })?;
        &exact[..]
    } else {
        nodes
    };
    let steps = nodes.len().saturating_sub(1);
    let inner = map_ordered::<_, E>(steps, |k| search.insert(&nodes[k], &nodes[k + 1]))?;
    let mut out = Critical::default();
    // где корни не нашлись: номер исходного шага и значение
    let mut blind: Vec<(usize, f64)> = Vec::new();
    // узлы вместе с добавленными и номер исходного шага у каждого нового
    let mut fine: Vec<LocusNode> = Vec::with_capacity(nodes.len());
    let mut home: Vec<usize> = Vec::with_capacity(nodes.len());
    let mut links: Vec<Vec<Link>> = Vec::with_capacity(nodes.len());
    for (k, inner) in inner.into_iter().enumerate() {
        fine.push(nodes[k].clone());
        blind.extend(inner.blind.into_iter().map(|x| (k, x)));
        if inner.nodes.is_empty() {
            links.push(inner.links);
        } else {
            let all = [&nodes[k..=k], &inner.nodes[..], &nodes[k + 1..k + 2]].concat();
            links.extend(all.windows(2).map(|w| follow(&w[0].roots, &w[1].roots)));
        }
        fine.extend(inner.nodes);
        home.resize(fine.len(), k);
    }
    fine.extend(nodes.last().cloned());
    let (grid, nodes) = (nodes, &fine[..]);
    let steps = nodes.len().saturating_sub(1);
    // на 10⁻³ исходного шага в стороны: добавленные узлы бывают ближе погрешности
    let sides = |k: usize, value: f64| {
        let away = 1e-3 * (grid[home[k] + 1].value - grid[home[k]].value);
        [(value - away).max(grid[0].value), (value + away).min(grid[grid.len() - 1].value)]
    };
    let flips = search.flips(nodes, sides)?;
    for f in flips.iter().filter(|f| f.leaves) {
        links[f.step] = through_infinity(&nodes[f.step], &nodes[f.step + 1]);
    }
    let links = links;
    let standing = map_ordered::<_, E>(steps, |k| {
        let (low, high) = (&grid[home[k]], &grid[home[k] + 1]);
        let away = 0.01 * (high.value - low.value);
        let far = [
            Some(nodes[k].value - away).filter(|x| *x >= grid[0].value),
            Some(nodes[k + 1].value + away).filter(|x| *x <= nodes[steps].value),
        ];
        search.stands(&nodes[k], &nodes[k + 1], far)
    })?;
    let leaving = search.leaving(nodes, &standing)?;
    // узлы, в которых пара стоит на оси, а вокруг — нет
    let stands = map_ordered::<_, E>(nodes.len(), |k| {
        let near = [k.checked_sub(1), (k < steps).then_some(k)];
        let busy = |s: usize| standing[s] || (near[0].is_some() && near[1].is_some() && leaving[s]);
        if near.iter().flatten().any(|&s| busy(s)) {
            return Ok(None);
        }
        let own = &nodes[k];
        let (left, right) =
            (near[0].map(|s| grid[home[s]].value), near[1].map(|s| grid[home[s] + 1].value));
        let one = |to, steps| {
            Ok::<_, E>(search.settled(own, to)?.map(|s| Stand::at_edge(own.value, s, steps)))
        };
        match (left, right) {
            (Some(a), Some(b)) => search.stand(own, [a, b], (k - 1, k + 1)),
            (None, Some(b)) => one(b, (0, 1)),
            (Some(a), None) => one(a, (steps - 1, steps)),
            (None, None) => Ok(None),
        }
    })?;
    let mut known: Vec<Stand> = Vec::new();
    for s in stands.into_iter().flatten() {
        // две окрестности не пересекаются: вторую разбирает общий поиск
        if known.last().is_none_or(|last| last.range().1 < s.range().0) {
            known.push(s);
        }
    }
    let stands = known;
    // Незатухающая пара: после округления коэффициентов её сторона случайна, и
    // счёт корней ничего не доказывает. Такие шаги не разбираются.
    let turns = map_ordered::<_, E>(steps.saturating_sub(1), |k| {
        search.turns(k, nodes, &links, |step| standing[step] || leaving[step])
    })?;
    let parts = map_ordered::<_, E>(steps, |k| {
        if standing[k] {
            return Ok(Part::default());
        }
        if leaving[k] {
            return Ok(Part { unresolved: true, ..Part::default() });
        }
        let turns = turns[k.saturating_sub(1)..turns.len().min(k + 1)].concat();
        search.step(k, nodes, &links, &flips, &turns, &stands)
    })?;
    out.undamped.extend((0..steps).filter(|&k| standing[k]).map(|k| (home[k], home[k] + 1)));
    let mut changes: Vec<Change> = Vec::new();
    for (k, part) in parts.into_iter().enumerate() {
        if part.unresolved {
            out.unresolved.push((home[k], home[k] + 1));
        }
        changes.extend(part.changes);
    }
    changes.extend(stands.iter().map(|s| s.change));
    changes.sort_by(|a, b| a.low.total_cmp(&b.low).then(a.high.total_cmp(&b.high)));
    // Уход корня через бесконечность меняет их число справа. Число прежнее — значит, тут
    // же другой корень прошёл через ось, и развести их нельзя. У ухода в самом узле
    // смена бывает и по другую его сторону, поэтому смотрятся все шаги.
    for f in flips.iter().filter(|f| f.leaves && !standing[f.step] && !leaving[f.step]) {
        // от исходного шага: у самого ухода добавленные узлы стоят теснее, чем ошибка места
        let k = home[f.step];
        let reach = 1e-6 * (grid[k + 1].value - grid[k].value);
        let near = |c: &Change| c.low - reach <= f.value && f.value <= c.high + reach;
        if !changes.iter().any(near) {
            out.unresolved.push((home[f.step], home[f.step] + 1));
        }
    }
    let mut merged: Vec<Change> = Vec::with_capacity(changes.len());
    for c in changes {
        let joined = match merged.last() {
            Some(last) => {
                let k = home[c.nodes.0];
                let step = grid[k + 1].value - grid[k].value;
                search.joins(
                    last,
                    &c,
                    &links[last.nodes.0],
                    step,
                    sides(last.nodes.0, last.high),
                )?
            }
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
    // Отрезок накрыл узел, где коэффициент — точный ноль: событие в нём. Рядом с уходом
    // корень огромен, и по нему ничего не решить.
    let place = |c: &Change| {
        let mut zeros = flips.iter().map(|f| f.value).filter(|x| c.low <= *x && *x <= c.high);
        let exact = zeros.find(|x| nodes[c.nodes.0..=c.nodes.1].iter().any(|n| n.value == *x));
        let middle = exact.unwrap_or(0.5 * c.low + 0.5 * c.high);
        c.axis.map_or(middle, |(a, b)| 0.5 * a + 0.5 * b)
    };
    // Несколько корней ушли разом: коэффициенты обращаются в ноль в соседних f64, и число
    // корней между ними меняется ступенями. Это один уход (R-bug010-12)
    let mut whole: Vec<(Change, bool)> = Vec::with_capacity(merged.len());
    for c in merged {
        let k = home[c.nodes.0];
        let reach = 1e-6 * (grid[k + 1].value - grid[k].value);
        let value = place(&c);
        let leaves = !c.edge && search.leaves(value, sides(c.nodes.0, value))?;
        match whole.last_mut() {
            Some((last, true)) if leaves && c.low - last.high <= reach => {
                (last.high, last.after, last.nodes.1) = (c.high, c.after, c.nodes.1);
                last.axis = None;
            }
            _ => whole.push((c, leaves)),
        }
    }
    for (c, leaves) in whole {
        let (before, after) = (c.before.count, c.after.count);
        let value = place(&c);
        // номера исходных узлов
        let within = (home[c.nodes.0], home[c.nodes.1 - 1] + 1);
        // Корень ушёл через бесконечность: на оси его нет, а частота, найденная рядом, —
        // случайное число. Если тут же произошло и другое событие, разделить их нельзя:
        // шаг не определён (М-K-114).
        let near = sides(c.nodes.0, value);
        if leaves && search.is_alone(value, (&c.before, &c.after), near)? {
            out.escapes.push(Escape { value, before, after, nodes: within });
            continue;
        }
        let found = if leaves {
            Found::default()
        } else {
            search.frequencies(value, &c, &links[c.nodes.0], near)?
        };
        if found.events.is_empty() || found.lost {
            out.unresolved.push((within.0, within.0 + 1));
        }
        out.events.extend(found.events.into_iter().map(|(omega, direction)| Crossing {
            value,
            omega,
            direction,
            before,
            after,
            nodes: within,
        }));
    }
    // У самого ухода корня через бесконечность он не помещается в f64: там корней не
    // нашли, но что случилось, известно
    for (k, x) in blind {
        let near = 1e-6 * (grid[k + 1].value - grid[k].value);
        if !out.escapes.iter().any(|e| (e.value - x).abs() <= near) {
            out.unresolved.push((k, k + 1));
        }
    }
    Ok(out.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Poly;

    type Shape = fn(f64) -> (f64, f64);

    /// Пара s ± jω и, если `beside`, рядом с ней пара −0,3 ± j√5.
    fn search(shape: Shape, beside: bool) -> Search<'static, impl Fn(f64) -> Result<NodePoly>> {
        let system = move |a: f64| {
            let (s, w) = shape(a);
            let (b, d, e, f) = (-2.0 * s, s * s + w * w, 0.6, 5.09);
            let all = if beside {
                vec![1.0, b + e, d + b * e + f, d * e + b * f, d * f]
            } else {
                vec![1.0, b, d]
            };
            Ok(NodePoly::Poly((&Poly::new(all)?).into()))
        };
        Search { system, cancel: &() }
    }

    /// Первая парабола ставит вершину в правый шаг, а пересечение — в левом: ему оно и
    /// достаётся. BUG-010.
    #[test]
    fn m_k_114_a_turn_belongs_to_the_step_where_it_is_found() {
        let shape: Shape = |a| {
            let (x, skew, c) = (a - 0.718_756, -1.385_08, 0.993_32);
            (0.000_656_67 - x * x * (c + x * (skew + x * (skew * skew / c / 3.2 + 0.01))), 2.0)
        };
        let search = search(shape, false);
        let nodes: Vec<LocusNode> =
            [0.0, 1.0, 2.0].map(|x| search.node(x).unwrap().unwrap()).to_vec();
        let links: Vec<_> = nodes.windows(2).map(|w| follow(&w[0].roots, &w[1].roots)).collect();
        let found = search.turns(0, &nodes, &links, |_| false).unwrap();
        assert!(!found.is_empty() && found.iter().all(|t| !t.1 && t.0 < 1.0), "{found:?}");
        // левый шаг находит оба пересечения, правый — ничего
        let count = |k: usize| {
            let part = search.step(k, &nodes, &links, &[], &found, &[]).unwrap();
            (part.changes.is_empty(), part.unresolved)
        };
        assert_eq!((count(0), count(1)), ((false, false), (true, false)));
    }

    /// К прямой между соседними точками ближе чужая пара, но ветвь остаётся своей.
    /// BUG-010.
    #[test]
    fn m_k_114_a_turn_keeps_its_own_branch() {
        let search = search(|a| (-0.02 - 4.0 * (a - 0.5) * (a - 0.5), 2.0), true);
        let place = |x: f64| {
            let node = search.node(x).unwrap().unwrap();
            let own = |r: &&RootPoint| r.z.im > 0.0 && (r.z.im - 2.0).abs() < 1e-6;
            Place { root: *node.roots.iter().find(own).unwrap(), node }
        };
        let w = [place(0.0), place(0.2), place(1.0)];
        for x in [0.5, 0.6] {
            let Ok(found) = search.branch(&w, x).unwrap() else { panic!("{x}") };
            assert!((found.root.z.im - 2.0).abs() < 1e-6, "{x} {:?}", found.root);
        }
    }

    /// Скорость корня показывает, что за шаг он дошёл бы до оси, хотя в узлах почти не
    /// сдвинулся.
    #[test]
    fn m_k_114_speed_tells_what_places_do_not() {
        let near = |shape: Shape| {
            let search = search(shape, true);
            let node = |x: f64| search.node(x).unwrap().unwrap();
            let (a, b) = (node(0.0), node(1.0));
            (distance(&follow(&a.roots, &b.roots)), search.approach(&a, &b).0)
        };
        // до оси и обратно: −1 → 0 → −1
        let (moved, approach) = near(|a| (-4.0 * (a - 0.5) * (a - 0.5), 2.0));
        assert!(moved < 1e-9 && (approach - 4.0).abs() < 1e-3, "{moved} {approach}");
        // слева стоит, а справа уходит от оси: обратный путь виден с правого конца
        assert!((near(|a| (-1.0 - 3.0 * a * a, 2.0)).1 - 1.5).abs() < 1e-3);
        // от оси и обратно, стоит, медленно идёт к ней
        for shape in [
            (|a| (-1.0 + 0.9 * (a - 0.5) * (a - 0.5), 2.0)) as Shape,
            |_| (-1.0, 2.0),
            |a| (-1.0 + 0.3 * a, 2.0),
        ] {
            assert!(near(shape).1 < 1.0);
        }
    }
    /// Сборка меняет знак всего многочлена там, где старший коэффициент прошёл через
    /// ноль. Скорость корня от этого не меняется.
    #[test]
    fn m_k_114_speed_ignores_the_sign_of_the_whole_polynomial() {
        let near = |flip: f64| {
            let system = move |a: f64| {
                let k = if a > 0.0 { flip } else { 1.0 };
                // к оси корень идёт только от левого конца: там знак и меняется
                let s = -1.0 - 3.0 * (1.0 - a) * (1.0 - a);
                let all = [1.0, -2.0 * s, s * s + 4.0].map(|c| c * k);
                Ok::<_, Error>(NodePoly::Poly((&Poly::new(all.to_vec())?).into()))
            };
            let search = Search { system, cancel: &() };
            let node = |x: f64| search.node(x).unwrap().unwrap();
            search.approach(&node(0.0), &node(1.0)).0
        };
        assert!((near(1.0) - 1.5).abs() < 1e-3);
        assert_eq!(near(-1.0), near(1.0));
    }
}
