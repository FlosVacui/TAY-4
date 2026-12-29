//! Корни и частотные характеристики против эталона.
//!
//! Допуск `ПД`: числа эталона — оракул CONTROL 2, в котором запаздывание
//! заменено дробью Паде 4. От точного счёта он отличается до 10⁻⁵ (UC-04), от
//! остальных — в пределах f64. Кривые сверяются в узлах эталона по четырём
//! соседним точкам ядра (кубический многочлен).

use tay4_api::Envelope;
use tay4_api::diagram::{DiagramKind, MarkKind};
use tay4_api::problem::ReasonCode;
use tay4_api::reply::{Cell, IndicatorId, StudyResult, Table};
use tay4_api::request::Study;

type Reply = Envelope<StudyResult>;

fn near(got: f64, want: f64, limit: f64, what: &str) {
    assert!((got - want).abs() <= limit, "{what}: в ядре {got}, в эталоне {want}");
}

pub(super) fn compare(study: &Study, got: &Reply, wanted: &Reply, name: &str) {
    match study {
        Study::RootTable { .. } => {
            let part = |t: &Table, re: usize| pairs(t, re, re + 1);
            same_points(&part(&got.meta.tables[0], 2), &part(&wanted.meta.tables[0], 1), name);
        }
        // Эталон карты — корни замкнутой системы: у ТАУ-4 они отдельной кривой
        Study::PoleZero { .. } => {
            same_points(&points(got, "closed"), &points(wanted, "poles"), name);
        }
        Study::RootLocus { .. } => locus(got, wanted, name),
        Study::Nyquist { .. } => {
            curve(got, wanted, "nyquist", "nyquist", name, false);
            marks(got, wanted, name);
        }
        Study::Nichols { .. } => curve(got, wanted, "nichols", "nichols", name, true),
        Study::FreqTable { .. } => {
            let rows = |r: &Reply| {
                let t = &r.meta.tables[0];
                let line = |k: usize| [0, 1, 2].map(|c| number(&t.rows[k].cells[c]).unwrap());
                (0..t.rows.len()).map(line).collect::<Vec<_>>()
            };
            let (a, b) = (rows(got), rows(wanted));
            assert_eq!(a.len(), b.len(), "{name}: {a:?} {b:?}");
            for (x, y) in a.iter().flatten().zip(b.iter().flatten()) {
                near(*x, *y, 1e-5 * y.abs().max(1.0), name);
            }
        }
        Study::Process { .. } => {
            process(got, wanted, name);
            return;
        }
        // Окно эталона своё: сверяется общая часть
        Study::Weight {} => {
            // Эталон с запаздыванием округлил τ до шага 0,01 с (О-1): это не допуск
            // ядра, а ошибка эталона, и у границы устойчивости она растёт. Там же h
            // сверяется с точным процессом, а w — с h (модуль `consistent`)
            let limit = if name.starts_with("uc-04") { 0.04 } else { 1e-8 };
            for id in ["weight", "step"] {
                close(got, wanted, id, limit, name);
            }
            return;
        }
        Study::StepByRoots {} => {
            close(got, wanted, "stepRoots", 1e-9, name);
            return;
        }
        // Эталон — ручной расчёт без полосы реле: расходится в четвёртом знаке
        Study::DescribingFunction {} => {
            within(got, wanted, ("describingRe", "describing"), name, false, Some(2e-4));
            return;
        }
        Study::Harmonic { .. } => {
            cycles(got, wanted, name);
            return;
        }
        Study::PhasePortrait {} => {
            close(got, wanted, "trajectory", 1e-8, name);
            return;
        }
        _ => {
            let ids: Vec<_> = wanted.meta.diagrams[0].curves.iter().map(|c| &c.id).collect();
            for id in ids {
                curve(got, wanted, id, id, name, false);
            }
            marks(got, wanted, name);
        }
    }
    indicators(got, wanted, name);
}

/// Те же автоколебания: устойчивость, амплитуда и частота. М-K-042.
fn cycles(got: &Reply, wanted: &Reply, name: &str) {
    for theirs in &wanted.meta.indicators {
        let mine = got.meta.indicators.iter().find(|g| g.cycle == theirs.cycle);
        let mine = mine.unwrap_or_else(|| panic!("{name}: нет {:?}", theirs.cycle));
        for w in &theirs.items {
            let g = mine.items.iter().find(|i| i.id == w.id).unwrap();
            let (g, w_) = (g.value.unwrap().n, w.value.unwrap().n);
            near(g, w_, 3e-4, &format!("{name}: {:?}", w.id));
        }
    }
    for m in &wanted.meta.diagrams[0].marks {
        let own = got.meta.diagrams[0].marks.iter().find(|o| o.kind == m.kind).unwrap();
        near(own.x, m.x, 1e-3, name);
        near(own.y, m.y, 1e-3, name);
    }
}

fn number(cell: &Cell) -> Option<f64> {
    if let Cell::Value { value, .. } = cell { Some(value.n) } else { None }
}

/// Корни таблицы: пустая Im — ноль, строка без корня пропущена.
fn pairs(t: &Table, re: usize, im: usize) -> Vec<(f64, f64)> {
    let one = |r: &tay4_api::reply::Row| {
        Some((number(&r.cells[re])?, number(&r.cells[im]).unwrap_or(0.0)))
    };
    t.rows.iter().filter_map(one).collect()
}

fn points(r: &Reply, id: &str) -> Vec<(f64, f64)> {
    let c = r.meta.diagrams[0].curves.iter().find(|c| c.id == id).unwrap();
    let (x, y) = (&r.columns[c.x as usize], &r.columns[c.y as usize]);
    x.iter().copied().zip(y.iter().copied()).collect()
}

/// Те же корни в любом порядке; допуск кратных шире: их чувствительность выше.
fn same_points(got: &[(f64, f64)], wanted: &[(f64, f64)], name: &str) {
    assert_eq!(got.len(), wanted.len(), "{name}: число корней");
    let mut free = got.to_vec();
    for &(x, y) in wanted {
        let far = |p: &(f64, f64)| (p.0 - x).hypot(p.1 - y);
        let best = (0..free.len()).min_by(|&a, &b| far(&free[a]).total_cmp(&far(&free[b])));
        let p = free.swap_remove(best.unwrap());
        assert!(far(&p) <= 1e-8 * x.hypot(y).max(1.0), "{name}: корень {p:?}, а нужно {x}, {y}");
    }
}

fn locus(got: &Reply, wanted: &Reply, name: &str) {
    // Корни при одном A — у всех ветвей под одним номером
    let at = |r: &Reply| {
        let d = &r.meta.diagrams[0];
        let a = r.columns[d.curves[0].param.unwrap().col as usize].clone();
        let node = |k: usize| {
            d.curves
                .iter()
                .filter(|c| r.columns[c.x as usize].len() > k)
                .map(|c| (r.columns[c.x as usize][k], r.columns[c.y as usize][k]))
                .collect::<Vec<_>>()
        };
        (a.clone(), (0..a.len()).map(node).collect::<Vec<_>>())
    };
    let ((a, mine), (b, theirs)) = (at(got), at(wanted));
    assert_eq!(a.len(), b.len(), "{name}: узлы");
    for (k, (x, y)) in a.iter().zip(&b).enumerate() {
        near(*x, *y, 1e-12, name);
        same_points(&mine[k], &theirs[k], &format!("{name}, A = {x}"));
    }
}

/// Гладкая кривая — с допуском `limit`, до доли её размаха.
fn close(got: &Reply, wanted: &Reply, id: &str, limit: f64, name: &str) {
    within(got, wanted, (id, id), name, false, Some(limit));
}

/// Шаг точек кривой у момента `t`.
fn cell(r: &Reply, t: f64) -> f64 {
    let at = &r.columns[r.meta.diagrams[0].curves[0].x as usize];
    let k = at.partition_point(|&v| v < t).clamp(1, at.len() - 1);
    at[k] - at[k - 1]
}

/// Процесс. Эталон без запаздывания — сумма по корням, с запаздыванием — свой РК4,
/// реле — оракул с точными моментами переключений.
fn process(got: &Reply, wanted: &Reply, name: &str) {
    use IndicatorId as I;
    let relay = wanted.meta.indicators[0].items.iter().any(|i| i.id == I::CycleAmplitude);
    close(got, wanted, "y", if relay { 1e-3 } else { 1e-6 }, name);
    let jumps = |r: &Reply| {
        let c = r.meta.diagrams[0].curves.iter().find(|c| c.id == "x")?;
        Some(c.jumps.iter().map(|j| r.columns[c.x as usize][j.at as usize]).collect::<Vec<_>>())
    };
    if let (Some(a), Some(b)) = (jumps(got), jumps(wanted)) {
        assert_eq!(a.len(), b.len(), "{name}: переключений");
        for (a, b) in a.iter().zip(&b) {
            near(*a, *b, 1e-6, &format!("{name}: переключение"));
        }
    }
    let mine = &got.meta.indicators[0].items;
    // Вершина эталона с запаздыванием — узел его сетки: точнее шага она неизвестна
    let delayed = name.starts_with("uc-04");
    for w in &wanted.meta.indicators[0].items {
        let g = mine.iter().find(|g| g.id == w.id).unwrap();
        let what = format!("{name}: {:?}", w.id);
        match (g.value, w.value) {
            (Some(g), Some(v)) => {
                // Амплитуда — по последнему периоду окна, эталон — по установившемуся
                let share = if matches!(w.id, I::CycleAmplitude | I::CycleFrequency) {
                    7e-3
                } else if delayed {
                    3e-5
                } else {
                    2e-6
                };
                let coarse = w.id == I::PeakTime && delayed;
                let grid = if coarse { cell(wanted, v.n) } else { 0.0 };
                near(g.n, v.n, (share * v.n.abs().max(1.0)).max(grid), &what);
            }
            (None, None) => assert_eq!(g.reason, w.reason, "{what}"),
            // Без установившегося значения вершины нет (М-K-091)
            (None, Some(_)) if matches!(w.id, I::Maximum | I::PeakTime) => {
                let why = g.reason.as_ref().unwrap().reason;
                let known = [ReasonCode::Unstable, ReasonCode::NotSettled, ReasonCode::CycleLasts]
                    .map(Some);
                assert!(known.contains(&why), "{what}: {why:?}");
            }
            // В последние 10 % окна вошёл в полосу — ещё не установился (М-K-095);
            // эталон этого не проверяет
            (None, Some(v)) if w.id == I::SettlingTime => {
                let d = &got.meta.diagrams[0];
                let end = d.home.x.to;
                let why = g.reason.as_ref().unwrap().reason;
                assert_eq!(why, Some(ReasonCode::NotSettled), "{what}");
                assert!(v.n >= 0.9 * end, "{what}: {} из {end}", v.n);
            }
            other => panic!("{what}: {other:?}, {:?}", g.reason),
        }
    }
}

/// Значения кривой эталона — на кривой ядра. Общая ось — параметр, если он
/// есть, иначе x. `turns` — x — это фаза.
fn curve(got: &Reply, wanted: &Reply, id: &str, their: &str, name: &str, turns: bool) {
    within(got, wanted, (id, their), name, turns, None);
}

fn within(
    got: &Reply,
    wanted: &Reply,
    (id, their): (&str, &str),
    name: &str,
    turns: bool,
    own: Option<f64>,
) {
    let read = |r: &Reply, id: &str| {
        let d = &r.meta.diagrams[0];
        let c = d.curves.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("{name}: {id}"));
        let col = |i: u32| r.columns[i as usize].clone();
        let t = c.param.map_or(c.x, |p| p.col);
        (col(t), col(c.x), col(c.y))
    };
    let ((t, x, y), (at, u, v)) = (read(got, id), read(wanted, their));
    // Точки без значения (разрывы линии) в сравнении не участвуют
    // и вторая точка скачка соседней кривой — тоже: сама эта кривая там гладкая
    let double = |k: usize| k > 0 && t[k] == t[k - 1];
    let keep: Vec<usize> = (0..t.len()).filter(|&k| y[k].is_finite() && !double(k)).collect();
    let t: Vec<f64> = keep.iter().map(|&k| t[k]).collect();
    let size = |c: &[f64]| c.iter().copied().filter(|v| v.abs() < 50.0).fold(1.0, f64::max);
    for (k, &w) in at.iter().enumerate().filter(|(_, w)| t[0] <= **w && **w <= t[t.len() - 1]) {
        let i = t.partition_point(|&v| v < w).clamp(2, t.len() - 2);
        let nodes = [i - 2, i - 1, i, i + 1];
        for (part, (mine, theirs)) in [(&x, &u), (&y, &v)].into_iter().enumerate() {
            let weight = |n: usize| {
                let others = nodes.iter().filter(|&&m| m != n);
                others.map(|&m| (w - t[m]) / (t[n] - t[m])).product::<f64>()
            };
            let mut value: f64 = nodes.iter().map(|&n| weight(n) * mine[keep[n]]).sum();
            // Фазу эталона развёртывает сетка в 0,02 декады: при запаздывании она
            // теряет обороты, а ядро — нет. Сверяется угол
            if (part == 0 && turns) || (part == 1 && id.ends_with("Phase")) {
                value -= ((value - theirs[k]) / 360.0).round() * 360.0;
            }
            // У интегратора концы кривой уходят далеко за поле
            if theirs[k].abs() > 50.0 && !turns && value.abs() > 50.0 && id == "nyquist" {
                continue;
            }
            let limit = own.unwrap_or(2e-3) * size(theirs) + 1e-6 * theirs[k].abs();
            near(value, theirs[k], limit, &format!("{name}: {id}, ω = {w}"));
        }
    }
}

/// Каждая отметка эталона есть и у ядра, на том же месте.
fn marks(got: &Reply, wanted: &Reply, name: &str) {
    let (a, b) = (&got.meta.diagrams[0].marks, &wanted.meta.diagrams[0].marks);
    let known = |k: MarkKind| {
        matches!(
            k,
            MarkKind::Frequency
                | MarkKind::GainCrossover
                | MarkKind::PhaseCrossover
                | MarkKind::Resonance
                | MarkKind::Bandwidth
        )
    };
    for m in b.iter().filter(|m| known(m.kind)) {
        let far = |x: &tay4_api::diagram::Mark| (x.x - m.x).hypot(x.y - m.y);
        let same = a.iter().filter(|x| x.kind == m.kind && x.axis == m.axis);
        let best = same.min_by(|x, y| far(x).total_cmp(&far(y)));
        let best = best.unwrap_or_else(|| panic!("{name}: нет отметки {:?}", m.kind));
        let limit = 2e-5 * m.x.hypot(m.y).max(1.0);
        assert!(far(best) <= limit, "{name}: {:?} {best:?}, а нужно {m:?}", m.kind);
    }
}

/// Показатели эталона, кроме тех, что ещё не подключены.
fn indicators(got: &Reply, wanted: &Reply, name: &str) {
    let items = |r: &Reply| r.meta.indicators.first().map_or(Vec::new(), |g| g.items.clone());
    let mine = items(got);
    // У годографа первая группа — первый A, а η, μ и ψ эталона — у выбранного.
    // Kкр эталона — линейная интерполяция между узлами (М-K-113)
    let locus = got.meta.diagrams.first().is_some_and(|d| d.kind == DiagramKind::RootLocus);
    if locus {
        let critical = [IndicatorId::CriticalA, IndicatorId::CriticalFrequency];
        for w in items(wanted).iter().filter(|w| critical.contains(&w.id)) {
            let g = mine.iter().find(|g| g.id == w.id).unwrap();
            match (g.value, w.value) {
                (Some(g), Some(w)) => near(g.n, w.n, 5e-3 * w.n.abs(), name),
                (None, None) => {}
                other => panic!("{name}: {:?} {other:?}", w.id),
            }
        }
        return;
    }
    for w in items(wanted) {
        let Some(g) = mine.iter().find(|g| g.id == w.id) else {
            panic!("{name}: нет {:?}", w.id)
        };
        match (g.value, w.value) {
            // Допуск — ошибка дроби Паде 4 и тернарного поиска оракула
            (Some(g), Some(v)) => {
                near(g.n, v.n, 2e-5 * v.n.abs().max(1.0), &format!("{name}: {:?}", w.id));
            }
            (None, None) => {}
            // η, μ и ψ у неустойчивой системы в эталоне нет, по М-K-110…112 — есть
            (Some(_), None) => {
                let why = w.reason.as_ref().unwrap().reason;
                assert_eq!(why, Some(ReasonCode::Unstable), "{name}: {:?}", w.id);
            }
            // Без колебаний периода нет: Delphi писала ψ = 0 (М-K-112)
            (None, Some(v)) if w.id == IndicatorId::Damping && v.n == 0.0 => {
                let why = g.reason.as_ref().unwrap().reason;
                assert_eq!(why, Some(ReasonCode::NoOscillation), "{name}");
            }
            (None, Some(v)) => panic!("{name}: {:?} = {}, а в ядре {:?}", w.id, v.n, g.reason),
        }
    }
}

/// Лучшие по каждому критерию — те же варианты с теми же оценками, что пометил
/// эталон среди всех.
pub(super) fn minimum(got: &Reply, wanted: &Reply, name: &str) {
    let (mine, all) = (&got.meta.tables[0], &wanted.meta.tables[0]);
    let read = |row: &tay4_api::reply::Row, k: usize| number(&row.cells[k]).unwrap();
    for (criterion, best) in mine.rows.iter().enumerate() {
        let marked = |r: &&tay4_api::reply::Row| {
            matches!(&r.cells[criterion + 1], Cell::Value { code: Some(_), .. })
        };
        let theirs = all.rows.iter().find(marked).unwrap();
        // Столбцы: у ядра — критерий, вариант и буквы, у эталона — только A
        let first = best.cells.len() - 3;
        near(read(best, 2), read(theirs, 0), 0.0, &format!("{name}: A лучшего"));
        // Delphi не доходит до конца отрезка один-пять шагов (Q-006): потеряно не больше
        // пяти слагаемых по h·|e|, |e| ≤ 1, а отрезок длиннее tрег не больше чем в 1,7 раза
        let settling = read(theirs, 3);
        let lost = 5.0 * 1.7 * settling / 2000.0;
        for (k, limit) in [(0, lost), (1, lost), (2, 0.0)] {
            let (g, w) = (read(best, first + k), read(theirs, 1 + k));
            near(g, w, limit, &format!("{name}: критерий {criterion}, столбец {k}"));
        }
    }
}
