//! Показатели методами 1.1: правые прямоугольники для I₁, I₂ и линейная
//! интерполяция Kкр (М-K-098, М-K-113).
//!
//! Остальные показатели в обоих режимах считаются одинаково (`k2_analysis.md`,
//! раздел 5): у совместимости нет модели между узлами, и
//! [`step_quality`](super::step_quality) работает по узлам сама.

use super::critical::{Link, check, follow, turning, zero_share};
use super::roots::Counts;
use super::{
    Critical, Crossing, Direction, IntegralSource, Integrals, LocusNode, RootPoint, RootSide,
    finite,
};
use crate::error::Result;
use crate::routh::RootCount;

/// I₁ и I₂ правыми прямоугольниками с шагом `h`. `e` — ошибка в узлах
/// h, 2h, 3h…: точка t = 0 в сумму не входит. М-K-098, М-G-007.
///
/// Порядок (|e|·h)·|e| задан спецификацией: готовый e² мог бы переполниться.
#[must_use]
pub fn integrals(h: f64, e: &[f64]) -> Integrals {
    let (mut i1, mut i2) = (0.0, 0.0);
    for e in e {
        let area = e.abs() * h;
        i1 += area;
        i2 += area * e.abs();
    }
    Integrals {
        i1: finite(i1),
        i2: finite(i2),
        horizon: h * e.len() as f64,
        source: IntegralSource::Rectangles,
    }
}

/// Последнее известное положение ветви и выход на ось после него.
#[derive(Clone, Copy)]
struct Track {
    now: RootPoint,
    known: Option<(usize, RootPoint)>,
    axis: Option<(usize, RootPoint)>,
}

impl Track {
    fn start(node: usize, root: RootPoint) -> Self {
        let on_axis = root.side() == RootSide::Axis;
        let at = Some((node, root));
        Self { now: root, known: at.filter(|_| !on_axis), axis: at.filter(|_| on_axis) }
    }
}

/// Критические значения параметра линейной интерполяцией по узлам. М-K-113,
/// М-K-114.
///
/// Проверяется каждая ветвь, а не только самый правый корень, как в CONTROL 2.
/// Число правых корней в узлах — по их кругам; внутри шага оно меняется по
/// направлениям событий.
///
/// # Errors
/// [`Error::NotFinite`](crate::Error::NotFinite),
/// [`Error::OutOfDomain`](crate::Error::OutOfDomain) — узлы негодны.
pub fn critical(nodes: &[LocusNode]) -> Result<Critical> {
    check(nodes)?;
    let mut out = Critical::default();
    let mut tracks: Vec<Track> = Vec::new();
    let mut previous: Vec<Link> = Vec::new();
    for (k, w) in nodes.windows(2).enumerate() {
        let mut links = follow(&w[0].roots, &w[1].roots);
        for a in &previous {
            for b in links.iter().filter(|b| b.0 == a.1) {
                if let Some(x) = turning(&nodes[k - 1..k + 2], a, b) {
                    out.unresolved.push(if x > w[0].value { (k, k + 1) } else { (k - 1, k) });
                }
            }
        }
        previous.clone_from(&links);
        let mut steps: Vec<(Track, RootPoint)> = Vec::with_capacity(links.len());
        for t in tracks {
            // ветвь без пары закончилась: порядок упал
            if let Some(i) = links.iter().position(|l| l.0 == t.now) {
                steps.push((t, links.swap_remove(i).1));
            }
        }
        // новые ветви: все в первом узле, а дальше — если порядок вырос
        steps.extend(links.into_iter().map(|(from, to)| (Track::start(k, from), to)));
        tracks = Vec::with_capacity(steps.len());
        for (mut t, now) in steps {
            t.now = now;
            if now.side() == RootSide::Axis {
                t.axis = t.axis.or(Some((k + 1, now)));
            } else {
                out.events.extend(event(nodes, &t, k + 1));
                (t.known, t.axis) = (Some((k + 1, now)), None);
            }
            tracks.push(t);
        }
    }
    // корень остался на оси до последнего узла
    for t in &tracks {
        if let (Some((from, _)), Some((at, root))) = (t.known, t.axis) {
            out.events.push(raw(
                nodes[at].value,
                root.z.im,
                Direction::OnAxis,
                (from, nodes.len() - 1),
            ));
        }
    }
    pair(&mut out.events);
    let mut out = out.finish();
    tally(nodes, &mut out.events);
    Ok(out)
}

fn raw(value: f64, im: f64, direction: Direction, nodes: (usize, usize)) -> Crossing {
    let none = RootCount { right: 0, axis: 0 };
    Crossing { value, omega: im.abs(), direction, before: none, after: none, nodes }
}

/// Событие ветви, которая в узле `at` получила известную сторону.
fn event(nodes: &[LocusNode], t: &Track, at: usize) -> Option<Crossing> {
    let right = t.now.side() == RootSide::Right;
    let towards = if right { Direction::Right } else { Direction::Left };
    match (t.known, t.axis) {
        (None, Some((on, root))) => {
            // Стояла на оси с первого узла: нулевой корень при A = 0.
            Some(raw(nodes[on].value, root.z.im, Direction::OnAxis, (on, at)))
        }
        (Some((from, before)), Some((on, root))) => {
            let direction = if before.side() == t.now.side() { Direction::Touch } else { towards };
            Some(raw(nodes[on].value, root.z.im, direction, (from, at)))
        }
        (Some((from, a)), None) if a.side() != t.now.side() => {
            let f = zero_share(a.z.re, t.now.z.re);
            let (x1, x2) = (nodes[from].value, nodes[at].value);
            let (w1, w2) = (a.z.im.abs(), t.now.z.im.abs());
            Some(raw(x1 + f * (x2 - x1), w1 + f * (w2 - w1), towards, (from, at)))
        }
        _ => None,
    }
}

/// Пара ±jω — одно событие. У нулевой частоты двойников нет.
pub(super) fn pair(events: &mut Vec<Crossing>) {
    let mut out: Vec<(Crossing, usize)> = Vec::with_capacity(events.len());
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs());
    for e in events.drain(..) {
        let same = |(x, count): &&mut (Crossing, usize)| {
            *count == 1
                && x.omega > 0.0
                && x.nodes == e.nodes
                && x.direction == e.direction
                && near(x.value, e.value)
                && near(x.omega, e.omega)
        };
        match out.iter_mut().find(same) {
            Some((_, count)) => *count = 2,
            None => out.push((e, 1)),
        }
    }
    events.extend(out.into_iter().map(|x| x.0));
}

/// Число правых корней до и после каждого события.
fn tally(nodes: &[LocusNode], events: &mut [Crossing]) {
    let mut from = None;
    let mut now = RootCount { right: 0, axis: 0 };
    for e in events {
        if from != Some(e.nodes.0) {
            (from, now) = (Some(e.nodes.0), Counts::of(&nodes[e.nodes.0].roots).into());
        }
        let roots = if e.omega > 0.0 { 2 } else { 1 };
        e.before = now;
        match e.direction {
            Direction::Right => now.right += roots,
            Direction::Left => now.right = now.right.saturating_sub(roots),
            Direction::OnAxis => now = Counts::of(&nodes[e.nodes.1].roots).into(),
            Direction::Touch => {}
        }
        e.after = now;
    }
}
