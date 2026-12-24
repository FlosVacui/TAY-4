//! Свойства кривой: установление, вершины, пересечения уровней, колебания
//! (М-K-085, М-K-091…096).

use core::cell::Cell;

use super::{Indicator, Missing};
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::math::ldexp;

/// Наименьшее число узлов. М-K-097.
const MIN_NODES: usize = 10;
/// Меньше этого |y∞| показатели не определены. М-K-090.
const NEAR_ZERO: f64 = 1e-9;
/// Наименьшее превышение u − 1, которое считается максимумом: 10⁻⁶ % (порог σ
/// из М-K-091). Меньшее — шум интегратора, а не перерегулирование.
pub(super) const MIN_OVERSHOOT: f64 = 1e-8;

/// Кривая в узлах сетки выдачи. М-K-085.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    t: Vec<f64>,
    y: Vec<f64>,
}

impl Curve {
    /// Кривая, у которой каждая точка — узел.
    ///
    /// # Errors
    /// [`Error::LengthMismatch`] — длины столбцов разные.
    pub fn new(t: &[f64], y: &[f64]) -> Result<Self> {
        if t.len() != y.len() {
            return Err(Error::LengthMismatch);
        }
        Ok(Self { t: t.to_vec(), y: y.to_vec() })
    }

    /// Кривая со скачками: у скачка две точки с одной абсциссой, из них узел —
    /// не больше чем одна. Показатели берут только узлы. ADR-0004, «Скачок».
    ///
    /// # Errors
    /// [`Error::LengthMismatch`] — длины столбцов разные.
    pub fn with_nodes(t: &[f64], y: &[f64], is_node: &[bool]) -> Result<Self> {
        if t.len() != y.len() || t.len() != is_node.len() {
            return Err(Error::LengthMismatch);
        }
        let pick = |x: &[f64]| x.iter().zip(is_node).filter(|p| *p.1).map(|p| *p.0).collect();
        Ok(Self { t: pick(t), y: pick(y) })
    }

    /// Времена узлов.
    #[must_use]
    pub fn times(&self) -> &[f64] {
        &self.t
    }

    /// Значения в узлах.
    #[must_use]
    pub fn values(&self) -> &[f64] {
        &self.y
    }

    /// Годится ли кривая для показателей: число узлов, конечность, все
    /// соседние пары времени. М-K-097.
    ///
    /// # Errors
    /// [`Missing::TooFewPoints`], [`Missing::NotFinite`],
    /// [`Missing::TimeNotIncreasing`].
    pub fn check(&self) -> Indicator<()> {
        if self.t.len() < MIN_NODES {
            return Err(Missing::TooFewPoints);
        }
        if !self.t.iter().chain(&self.y).all(|x| x.is_finite()) {
            return Err(Missing::NotFinite);
        }
        if self.t.windows(2).any(|w| w[1] <= w[0]) {
            return Err(Missing::TimeNotIncreasing);
        }
        Ok(())
    }

    /// Число узлов хвоста: 5 %, не меньше одного. М-K-090.
    pub(super) fn tail_len(&self) -> usize {
        (self.y.len() / 20).max(1)
    }

    /// Среднее последних 5 % узлов. М-K-090.
    ///
    /// # Errors
    /// Как у [`Curve::check`].
    pub fn tail_mean(&self) -> Indicator {
        self.check()?;
        let n = self.y.len();
        super::finite(ldexp(mean(&self.y[n - self.tail_len()..]).to_f64(), SHIFT))
    }
}

/// Среднее и превышение считаются в double-double от чисел, уменьшенных в 2⁶⁴
/// раз: иначе сумма и разбиение множителей переполнились бы у края f64. Потери
/// внизу неважны: |y∞| не меньше 10⁻⁹.
const SHIFT: i32 = 64;

fn scaled(y: f64) -> Dd {
    ldexp(y, -SHIFT).into()
}

/// Среднее, уменьшенное в 2⁶⁴ раз.
fn mean(y: &[f64]) -> Dd {
    y.iter().fold(Dd::ZERO, |s, &x| s + scaled(x)) / Dd::from(y.len() as f64)
}

/// Та же кривая между узлами: плотный вывод интегратора или формула. По ней
/// уточняются вершины и пересечения. М-K-094, М-F-014.
pub trait Model {
    /// y и dy/dt в момент `t` внутри окна; `None` — значения нет.
    fn at(&self, t: f64) -> Option<(f64, f64)>;
}

impl<F: Fn(f64) -> Option<(f64, f64)>> Model for F {
    fn at(&self, t: f64) -> Option<(f64, f64)> {
        self(t)
    }
}

/// Чем найдены вершины и пересечения. М-K-094.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Method {
    /// По узлам: парабола по трём точкам и линейная интерполяция, ошибка O(h²).
    Nodes,
    /// По модели между узлами: ошибки сетки нет.
    Model,
}

/// Вершина. М-K-091, М-K-092.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peak {
    /// Момент вершины, с.
    pub time: f64,
    /// Значение y в вершине; по узлам — y самого узла, не вершины параболы.
    pub value: f64,
    /// Превышение u − 1. Считается без потери разрядов.
    pub excess: f64,
}

/// Последний выход из полосы. М-K-094.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exit {
    /// Момент входа в полосу, с; кривая всегда внутри полосы — ноль; последний
    /// узел вне полосы — время этого узла.
    pub time: f64,
    /// i_last — номер последнего узла перед входом в полосу; `None` — выхода не
    /// было.
    pub node: Option<usize>,
}

/// Точка нормированной кривой.
#[derive(Clone, Copy, Debug)]
pub(super) struct Point {
    pub(super) t: f64,
    pub(super) y: f64,
    /// y со знаком y∞: порядок точек без ошибки деления.
    pub(super) v: f64,
    /// y/y∞.
    pub(super) u: f64,
    /// Последний узел не позже точки.
    pub(super) node: usize,
}

/// Кривая, нормированная установившимся значением: u = y/y∞. М-K-091.
///
/// Если модель известна, к узлам добавлены уточнённые вершины и впадины.
/// Поэтому вершина между узлами, которая выходит за полосу, не теряется.
pub struct Profile<'a> {
    points: Vec<Point>,
    y_inf: f64,
    nodes: usize,
    tail: usize,
    drift: f64,
    model: Option<&'a dyn Model>,
    /// Модель отказала при уточнении пересечения.
    failed: Cell<bool>,
}

impl<'a> Profile<'a> {
    /// Нормированная кривая. Если модель хоть где-то не дала конечного
    /// значения, всё считается по узлам: [`Profile::method`]. М-K-091, М-K-094.
    ///
    /// # Errors
    /// Как у [`Curve::check`]; [`Missing::NearZero`]; [`Missing::NotFinite`] —
    /// y/y∞ вне диапазона.
    pub fn new(curve: &Curve, y_inf: f64, model: Option<&'a dyn Model>) -> Indicator<Self> {
        curve.check()?;
        super::finite(y_inf)?;
        if y_inf.abs() < NEAR_ZERO {
            return Err(Missing::NearZero);
        }
        let sign = if y_inf < 0.0 { -1.0 } else { 1.0 };
        let point = |t: f64, y: f64, node| Point { t, y, v: sign * y, u: y / y_inf, node };
        let nodes: Vec<Point> =
            curve.t.iter().zip(&curve.y).enumerate().map(|(i, (&t, &y))| point(t, y, i)).collect();
        if !nodes.iter().all(|p| p.u.is_finite()) {
            return Err(Missing::NotFinite);
        }
        let (n, tail) = (nodes.len(), curve.tail_len());
        let before = mean(&curve.y[n - 2 * tail..n - tail]);
        let drift = ((before - scaled(y_inf)) / scaled(y_inf)).to_f64().abs();
        let refined = model.and_then(|m| Some((with_extrema(&nodes, m, &point)?, m)));
        let (points, model) = match refined {
            Some((points, m)) => (points, Some(m)),
            None => (nodes, None),
        };
        Ok(Self { points, y_inf, nodes: n, tail, drift, model, failed: Cell::new(false) })
    }

    /// Чем найдены вершины и пересечения. Если модель отказала на уже
    /// запрошенном пересечении, ответ — [`Method::Nodes`]: числа этого профиля
    /// смешанные, его надо построить заново без модели.
    #[must_use]
    pub fn method(&self) -> Method {
        if self.model.is_some() && !self.failed.get() { Method::Model } else { Method::Nodes }
    }

    /// Дрейф: |среднее предыдущих 5 % узлов / y∞ − 1|. М-K-095.
    #[must_use]
    pub fn drift(&self) -> f64 {
        self.drift
    }

    fn peak(&self, time: f64, p: &Point) -> Peak {
        let excess = (scaled(p.y) - scaled(self.y_inf)) / scaled(self.y_inf);
        Peak { time, value: p.y, excess: excess.to_f64() }
    }

    /// Наибольшее значение кривой, в том числе на краю окна; второе поле —
    /// оно в последней точке. При равных — первое. М-K-091.
    #[must_use]
    pub fn maximum(&self) -> (Peak, bool) {
        let first = self.points[0];
        let (k, p) = self
            .points
            .iter()
            .enumerate()
            .fold((0, first), |best, (i, p)| if p.v > best.1.v { (i, *p) } else { best });
        (self.peak(p.t, &p), k + 1 == self.points.len())
    }

    /// Локальные максимумы: vᵢ > vᵢ₋₁, vᵢ ≥ vᵢ₊₁.
    fn tops(&self) -> impl Iterator<Item = &[Point]> {
        self.points.windows(3).filter(|w| w[1].v > w[0].v && w[1].v >= w[2].v)
    }

    /// Первый локальный максимум выше 1 + `level`. М-K-092.
    #[must_use]
    pub fn first_peak(&self, level: f64) -> Option<Peak> {
        self.tops().find_map(|w| {
            // по модели вершина — сама точка
            let time = if self.model.is_some() { w[1].t } else { vertex(w) };
            let peak = self.peak(time, &w[1]);
            (peak.excess > level).then_some(peak)
        })
    }

    /// Момент первого перехода уровня `level` (доля y∞) снизу вверх. М-K-093.
    #[must_use]
    pub fn first_rise(&self, level: f64) -> Option<f64> {
        let i = self.points.iter().position(|p| p.u >= level)?;
        let Some(before) = i.checked_sub(1).map(|j| self.points[j]) else {
            return Some(self.points[0].t);
        };
        Some(self.cross(&before, &self.points[i], level, |u| u >= level))
    }

    /// Последний выход из полосы ±`band`. М-K-094.
    #[must_use]
    pub fn last_exit(&self, band: f64) -> Exit {
        let (low, high) = (1.0 - band, 1.0 + band);
        let outside = |p: &Point| p.u > high || p.u < low;
        let Some(i) = self.points.iter().rposition(outside) else {
            return Exit { time: 0.0, node: None };
        };
        let p = self.points[i];
        let time = match self.points.get(i + 1) {
            None => p.t,
            Some(next) if p.u > high => self.cross(&p, next, high, |u| u <= high),
            Some(next) => self.cross(&p, next, low, |u| u >= low),
        };
        Exit { time, node: Some(p.node) }
    }

    /// Процесс установился: последний выход раньше последних 10 % узлов, дрейф
    /// не больше 0,2 полосы. М-K-095.
    ///
    /// # Errors
    /// [`Missing::LateExit`], [`Missing::Drift`].
    pub fn settled(&self, band: f64) -> Indicator<()> {
        // Узлов не меньше 10, поэтому двух хвостов хватает всегда.
        debug_assert!(self.nodes >= 2 * self.tail);
        if self.last_exit(band).node.is_some_and(|i| i >= self.nodes - self.nodes / 10) {
            return Err(Missing::LateExit);
        }
        if self.drift > 0.2 * band { Err(Missing::Drift) } else { Ok(()) }
    }

    /// Число локальных максимумов выше 1 + `band` раньше `until`. М-K-096.
    #[must_use]
    pub fn oscillations(&self, band: f64, until: f64) -> usize {
        self.tops().filter(|w| w[1].u > 1.0 + band && w[1].t < until).count()
    }

    /// Момент между соседними точками, где кривая переходит уровень: `after` в
    /// точке `a` ложно, в `b` — истинно.
    fn cross(&self, a: &Point, b: &Point, level: f64, after: impl Fn(f64) -> bool) -> f64 {
        if let Some(model) = self.model {
            let u = |t: f64| Some(model.at(t)?.0 / self.y_inf).filter(|u| u.is_finite());
            if let Some(t) = bisect(a.t, b.t, |t| u(t).map(&after)) {
                return t;
            }
            self.failed.set(true);
        }
        a.t + (b.t - a.t) * ((level - a.u) / (b.u - a.u))
    }
}

/// Вершина параболы по трём точкам, где средняя — локальный максимум. М-K-092.
///
/// Наклоны слева s₁ > 0 и справа s₂ ≤ 0, поэтому парабола всегда выпукла вверх,
/// а вершина лежит между серединами отрезков: ограничивать её не нужно.
fn vertex(w: &[Point]) -> f64 {
    let (h1, h2) = (w[1].t - w[0].t, w[2].t - w[1].t);
    let (s1, s2) = ((w[1].u - w[0].u) / h1, (w[2].u - w[1].u) / h2);
    let t = w[1].t + (s1 * h2 + s2 * h1) / (2.0 * (s1 - s2));
    // разность u могла исчезнуть при делении на y∞, наклон — переполниться
    if t.is_finite() { t } else { w[1].t }
}

/// Делить нечего: середина совпала с концом отрезка.
fn narrow(a: f64, b: f64, middle: f64) -> bool {
    middle <= a || middle >= b
}

/// Граница, где условие из ложного становится истинным.
fn bisect(mut a: f64, mut b: f64, after: impl Fn(f64) -> Option<bool>) -> Option<f64> {
    loop {
        let middle = a + (b - a) / 2.0;
        if narrow(a, b, middle) {
            return Some(b);
        }
        if after(middle)? {
            b = middle;
        } else {
            a = middle;
        }
    }
}

/// Узлы и уточнённые по модели вершины и впадины. `None` — модель отказала.
fn with_extrema(
    nodes: &[Point],
    model: &dyn Model,
    point: &impl Fn(f64, f64, usize) -> Point,
) -> Option<Vec<Point>> {
    let mut out: Vec<Point> = Vec::with_capacity(nodes.len());
    out.push(nodes[0]);
    for w in nodes.windows(3) {
        let top = w[1].v > w[0].v && w[1].v >= w[2].v;
        let bottom = w[1].v < w[0].v && w[1].v <= w[2].v;
        out.push(w[1]);
        if !top && !bottom {
            continue;
        }
        // знак, с которым y в точке — максимум
        let sign = if top == (w[1].v == w[1].y) { 1.0 } else { -1.0 };
        let (t, y) = summit(model, w, sign)?;
        // хуже узла точка быть не может: тогда вершина — сам узел
        if sign * y <= sign * w[1].y {
            continue;
        }
        if t < w[1].t {
            out.pop();
            out.extend([point(t, y, w[0].node), w[1]]);
        } else {
            out.push(point(t, y, w[1].node));
        }
    }
    out.extend(nodes.last());
    Some(out)
}

/// Максимум s·y между крайними из трёх узлов: деление пополам по знаку
/// производной. На изломе (реле) сходится к излому.
pub(super) fn summit(model: &dyn Model, w: &[Point], s: f64) -> Option<(f64, f64)> {
    let at = |t: f64| {
        let (y, dy) = model.at(t)?;
        (y.is_finite() && dy.is_finite()).then_some((s * y, s * dy))
    };
    let slope = at(w[1].t)?.1;
    if slope == 0.0 {
        return Some((w[1].t, w[1].y));
    }
    // Внутри (a, b) есть максимум, если с одного края кривая входит вверх, а
    // другой край не выше его. Это условие деление сохраняет.
    let up = slope > 0.0;
    let ((mut a, mut fa), (mut b, mut fb)) = if up {
        ((w[1].t, s * w[1].y), (w[2].t, s * w[2].y))
    } else {
        ((w[0].t, s * w[0].y), (w[1].t, s * w[1].y))
    };
    let (mut a_up, mut b_down) = (up, !up);
    loop {
        let t = a + (b - a) / 2.0;
        let (f, slope) = at(t)?;
        if slope == 0.0 || narrow(a, b, t) {
            return Some((t, s * f));
        }
        if slope > 0.0 {
            if b_down || fb <= f {
                (a, fa, a_up) = (t, f, true);
            } else {
                (b, fb, b_down) = (t, f, false);
            }
        } else if a_up || fa <= f {
            (b, fb, b_down) = (t, f, true);
        } else {
            (a, fa, a_up) = (t, f, false);
        }
    }
}
