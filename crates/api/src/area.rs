//! Видимая область диаграммы: применение и вписывание (М-H-011, М-H-012,
//! М-H-006b).

use serde::{Deserialize, Serialize};
use tay4_core::math::{exp10, log10};

use crate::diagram::{Range, Scale, Viewport, Zoom};

/// Действие над областью. Точка — в единицах осей.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ViewAction {
    /// Задать область: рамка, «Выбор области», «Назад».
    Set {
        /// Новая область; концы можно дать в любом порядке.
        view: Viewport,
    },
    /// Колесо: одно деление от себя — 0,8, к себе — 1,25.
    Wheel {
        /// Точка под курсором по x.
        x: f64,
        /// То же по каждой оси y.
        y: Vec<f64>,
        /// Делений; больше нуля — к себе.
        steps: i32,
    },
    /// Сдвиг: содержимое идёт за мышью.
    Pan {
        /// Откуда, x.
        #[serde(rename = "fromX")]
        from_x: f64,
        /// Куда, x.
        #[serde(rename = "toX")]
        to_x: f64,
        /// Откуда по каждой оси y.
        #[serde(rename = "fromY")]
        from_y: Vec<f64>,
        /// Куда.
        #[serde(rename = "toY")]
        to_y: Vec<f64>,
    },
}

/// Верхняя граница времени и частоты области (М-H-011, п. 5).
const TOP: f64 = 50.0;
/// Делений колеса за одно действие: дальше f64 теряет размах.
const MAX_STEPS: i32 = 40;

/// Наименьший размах оси w(a, b).
fn least_span(a: f64, b: f64) -> f64 {
    (a.abs().max(b.abs()) / 1_099_511_627_776.0).max(1e-9)
}

fn wide(r: Range) -> bool {
    r.from.is_finite() && r.to.is_finite() && r.to - r.from >= least_span(r.from, r.to)
}

/// Применить действие. `None` — область не меняется (М-H-011, «выйти без
/// изменений»).
#[must_use]
pub fn apply(
    current: &Viewport,
    action: &ViewAction,
    zoom: Zoom,
    x_scale: Scale,
) -> Option<Viewport> {
    if zoom == Zoom::None || (x_scale == Scale::Log10 && zoom != Zoom::Levels) {
        return None;
    }
    let mut next = match action {
        ViewAction::Set { view } => view.clone(),
        ViewAction::Wheel { x, y, steps } => {
            let steps = (*steps).clamp(-MAX_STEPS, MAX_STEPS);
            let factor = if steps < 0 { 0.8 } else { 1.25 };
            let k = (0..steps.unsigned_abs()).fold(1.0, |k, _| k * factor);
            let around =
                |r: Range, c: f64| Range { from: c - (c - r.from) * k, to: c + (r.to - c) * k };
            Viewport {
                x: around(current.x, *x),
                y: current.y.iter().zip(y).map(|(&r, &c)| around(r, c)).collect(),
            }
        }
        ViewAction::Pan { from_x, to_x, from_y, to_y } => {
            let shift = |r: Range, d: f64| Range { from: r.from - d, to: r.to - d };
            let dy = from_y.iter().zip(to_y).map(|(a, b)| b - a);
            Viewport {
                x: shift(current.x, to_x - from_x),
                y: current.y.iter().zip(dy).map(|(&r, d)| shift(r, d)).collect(),
            }
        }
    };
    if next.y.len() != current.y.len() || next.y.is_empty() {
        return None;
    }
    if zoom == Zoom::Levels {
        next.x = current.x;
    }
    for r in core::iter::once(&mut next.x).chain(&mut next.y) {
        if r.from > r.to {
            core::mem::swap(&mut r.from, &mut r.to);
        }
    }
    if !fits(&next) {
        return None;
    }
    if matches!(zoom, Zoom::Process | Zoom::NonNegative) {
        next.x = clamp(next.x)?;
    }
    if zoom == Zoom::NonNegative {
        for r in &mut next.y {
            *r = clamp(*r)?;
        }
    }
    (fits(&next) && next != *current).then_some(next)
}

fn fits(v: &Viewport) -> bool {
    wide(v.x) && v.y.iter().copied().all(wide)
}

/// Отрезок внутри [0; 50]; `None` — целиком не правее нуля.
fn clamp(r: Range) -> Option<Range> {
    (r.to > 0.0).then(|| Range { from: r.from.max(0.0), to: r.to.min(TOP) })
}

/// Вписать кривые (М-H-006b). `points` — пары столбцов (x, y) с номером оси y.
///
/// `ratio` — ширина поля к высоте для равного масштаба, `None` — масштаб
/// независимый. На логарифмической оси запас и вырождение считаются в декадах.
#[must_use]
pub fn fit(
    points: &[(&[f64], &[f64], usize)],
    axes: usize,
    x_scale: Scale,
    unit_circle: bool,
    ratio: Option<f64>,
) -> Viewport {
    const EMPTY: Range = Range { from: f64::INFINITY, to: f64::NEG_INFINITY };
    let log = x_scale == Scale::Log10;
    let mut x = EMPTY;
    let mut y = vec![EMPTY; axes.max(1)];
    let widen = |r: &mut Range, v: f64| {
        r.from = r.from.min(v);
        r.to = r.to.max(v);
    };
    for &(xs, ys, axis) in points {
        for (&a, &b) in xs.iter().zip(ys) {
            if !a.is_finite() || !b.is_finite() || (log && a <= 0.0) {
                continue;
            }
            widen(&mut x, if log { log10(a) } else { a });
            if let Some(r) = y.get_mut(axis) {
                widen(r, b);
            }
        }
    }
    if unit_circle {
        x = Range { from: x.from.min(-1.2), to: x.to.max(0.2) };
        for r in &mut y {
            *r = Range { from: r.from.min(-0.2), to: r.to.max(0.2) };
        }
    }
    x = margin(x);
    for r in &mut y {
        *r = margin(*r);
    }
    if let (Some(ratio), [only]) = (ratio.filter(|r| r.is_finite() && *r > 0.0), y.as_mut_slice()) {
        let k = ((x.to - x.from) / ratio).max(only.to - only.from);
        let centred = |r: Range, half: f64| {
            let c = f64::midpoint(r.from, r.to);
            Range { from: c - half, to: c + half }
        };
        x = centred(x, k * ratio / 2.0);
        *only = centred(*only, k / 2.0);
    }
    if log {
        x = Range { from: exp10(x.from), to: exp10(x.to) };
    }
    Viewport { x, y }
}

/// Пустой набор, вырождение и запас 5 % (М-H-006b, п. 3–4).
fn margin(r: Range) -> Range {
    let r = if r.from > r.to { Range { from: -1.0, to: 1.0 } } else { r };
    let c = f64::midpoint(r.from, r.to);
    let tiny = c.abs() / 1_099_511_627_776.0;
    let r = if r.to - r.from < tiny.max(1e-12) {
        let half = tiny.max(1.0);
        Range { from: c - half, to: c + half }
    } else {
        r
    };
    let pad = 0.05 * (r.to - r.from);
    Range { from: r.from - pad, to: r.to + pad }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(a: f64, b: f64, c: f64, d: f64) -> Viewport {
        Viewport { x: Range { from: a, to: b }, y: vec![Range { from: c, to: d }] }
    }
    fn set(zoom: Zoom, v: Viewport) -> Option<Viewport> {
        apply(&view(1.0, 2.0, 1.0, 2.0), &ViewAction::Set { view: v }, zoom, Scale::Linear)
    }
    fn near(a: &Viewport, b: &Viewport) -> bool {
        let ends = |v: &Viewport| [v.x.from, v.x.to, v.y[0].from, v.y[0].to];
        ends(a).iter().zip(ends(b)).all(|(p, q)| (p - q).abs() < 1e-12)
    }

    /// Контрольные числа М-H-011.
    #[test]
    fn set_follows_the_table() {
        let p = Zoom::Process;
        assert_eq!(set(p, view(5.0, -3.0, 0.0, 7.0)), Some(view(0.0, 5.0, 0.0, 7.0)));
        assert_eq!(set(p, view(-3.0, 2.0, 0.0, 7.0)), Some(view(0.0, 2.0, 0.0, 7.0)));
        assert_eq!(set(p, view(0.0, -1.0, 0.0, 7.0)), None);
        assert_eq!(set(p, view(0.0, 60.0, 0.0, 7.0)), Some(view(0.0, 50.0, 0.0, 7.0)));
        assert_eq!(set(p, view(60.0, 70.0, 0.0, 7.0)), None);
        assert_eq!(set(p, view(-3.0, 1e-10, 0.0, 7.0)), None);
        assert_eq!(set(p, view(0.0, 1.0, 1e8, 1e8 + 5e-5)), None);
        assert!(set(p, view(0.0, 1.0, 1e8, 1e8 + 2e-4)).is_some());
        let m = Zoom::NonNegative;
        assert_eq!(set(m, view(0.0, 0.5, 60.0, 7.0)), Some(view(0.0, 0.5, 7.0, 50.0)));
        assert_eq!(set(m, view(0.0, 0.5, -1.0, 7.0)), Some(view(0.0, 0.5, 0.0, 7.0)));
        assert_eq!(set(m, view(0.0, 1.0, 60.0, 70.0)), None);
        assert_eq!(set(m, view(0.0, 0.0, 0.0, 7.0)), None);
        assert_eq!(set(Zoom::None, view(0.0, 1.0, 0.0, 1.0)), None);
        assert_eq!(set(Zoom::Free, view(f64::NAN, 1.0, 0.0, 1.0)), None);
    }

    /// Контрольные числа М-H-012 и М-H-013.
    #[test]
    fn wheel_keeps_the_point_and_pan_follows_the_mouse() {
        let start = view(0.0, 10.0, 0.0, 10.0);
        let wheel = |steps| {
            let action = ViewAction::Wheel { x: 3.0, y: vec![4.0], steps };
            apply(&start, &action, Zoom::Free, Scale::Linear).unwrap()
        };
        assert!(near(&wheel(-1), &view(0.6, 8.6, 0.8, 8.8)));
        assert!(near(&wheel(1), &view(-0.75, 11.75, -1.0, 11.5)));
        let pan = ViewAction::Pan { from_x: 0.4, to_x: 1.4, from_y: vec![9.6], to_y: vec![9.2] };
        let got = apply(&start, &pan, Zoom::Process, Scale::Linear).unwrap();
        assert!(near(&got, &view(0.0, 9.0, 0.4, 10.4)));
    }

    /// Контрольные числа М-H-006b.
    #[test]
    fn fit_follows_the_table() {
        let (x, y) = ([0.0, 10.0, f64::NAN], [0.0, 1.0, 5.0]);
        let data: &[(&[f64], &[f64], usize)] = &[(&x, &y, 0)];
        let free = |ratio| fit(data, 1, Scale::Linear, false, ratio);
        assert!(near(&free(None), &view(-0.5, 10.5, -0.05, 1.05)));
        assert!(near(&free(Some(1.0)), &view(-0.5, 10.5, -5.0, 6.0)));
        let none = fit(&[], 1, Scale::Linear, false, None);
        assert!(near(&none, &view(-1.1, 1.1, -1.1, 1.1)));
        let one = fit(&[(&[5.0], &[5.0], 0)], 1, Scale::Linear, false, None);
        assert!(near(&one, &view(3.9, 6.1, 3.9, 6.1)));
        let big = fit(&[(&[1e17], &[1e17], 0)], 1, Scale::Linear, false, None);
        assert!((big.x.to - big.x.from - 200_064.0).abs() < 64.0);
        let log = fit(&[(&[0.01, 100.0], &[0.0, 1.0], 0)], 1, Scale::Log10, false, None);
        assert!((log.x.from - 0.01 / exp10(0.2)).abs() < 1e-12);
    }

    /// ЛАЧХ: по вертикали — свободно, частоты задаёт настройка.
    #[test]
    fn levels_zoom_keeps_the_frequencies() {
        let range = |from, to| Range { from, to };
        let view =
            Viewport { x: range(0.01, 100.0), y: vec![range(-60.0, 20.0), range(-450.0, 0.0)] };
        let act = |action: &ViewAction, zoom| apply(&view, action, zoom, Scale::Log10);
        let wheel = ViewAction::Wheel { x: 1.0, y: vec![-20.0, -225.0], steps: 1 };
        let next = act(&wheel, Zoom::Levels).unwrap();
        assert_eq!((next.x, next.y[1]), (view.x, range(-506.25, 56.25)));
        let wanted =
            Viewport { x: range(1.0, 10.0), y: vec![range(0.0, 40.0), range(-900.0, 0.0)] };
        let set = act(&ViewAction::Set { view: wanted.clone() }, Zoom::Levels).unwrap();
        assert_eq!((set.x, set.y), (view.x, wanted.y));
        // Без этого правила логарифмическая ось масштаба не имеет
        assert_eq!(act(&wheel, Zoom::Free), None);
        assert_eq!(act(&wheel, Zoom::None), None);
    }
}
