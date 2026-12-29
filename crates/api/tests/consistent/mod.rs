//! Числа образца не спорят между собой: показатели пересчитываются из кривых и
//! таблиц того же ответа и сверяются между ответами одной системы (R-4.3-8).

use tay4_api::Envelope;
use tay4_api::diagram::{Curve, Diagram, DiagramKind, Guide, MarkKind};
use tay4_api::problem::ReasonCode;
use tay4_api::reply::{
    Cell, CellCode, IndicatorId as I, IndicatorSource, StabilityState, StudyResult,
};
use tay4_api::request::Study;

use crate::staged::{Answer, Scenario};

type Reply = Envelope<StudyResult>;

fn value(r: &Reply, id: I) -> Option<f64> {
    let item = r.meta.indicators.first()?.items.iter().find(|i| i.id == id)?;
    item.value.map(|v| v.n)
}

fn reason(r: &Reply, id: I) -> Option<ReasonCode> {
    let item = r.meta.indicators.first()?.items.iter().find(|i| i.id == id)?;
    item.reason.as_ref()?.reason
}

fn curve<'a>(r: &'a Reply, d: &'a Diagram, id: &str) -> (&'a [f64], &'a [f64], &'a Curve) {
    let c = d.curves.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("нет кривой {id}"));
    (&r.columns[c.x as usize], &r.columns[c.y as usize], c)
}

/// Значение кривой с возрастающей абсциссой — по соседним точкам.
fn at((x, y): (&[f64], &[f64]), t: f64) -> f64 {
    let k = x.partition_point(|&v| v < t).clamp(1, x.len() - 1);
    y[k - 1] + (y[k] - y[k - 1]) * (t - x[k - 1]) / (x[k] - x[k - 1])
}

fn near(got: f64, want: f64, limit: f64, what: &str) {
    assert!((got - want).abs() <= limit, "{what}: в ответе {got}, по кривой {want}");
}

/// Частота установившихся колебаний: по переходам через ноль вверх после 30 с.
fn cycle_frequency(t: &[f64], y: &[f64]) -> f64 {
    let ups: Vec<f64> = (1..t.len())
        .filter(|&k| t[k - 1] >= 30.0 && y[k - 1] < 0.0 && y[k] >= 0.0)
        .map(|k| t[k - 1] + (t[k] - t[k - 1]) * y[k - 1] / (y[k - 1] - y[k]))
        .collect();
    assert!(ups.len() >= 2, "меньше одного периода после 30 с");
    let period = (ups[ups.len() - 1] - ups[0]) / (ups.len() - 1) as f64;
    2.0 * std::f64::consts::PI / period
}

/// σ, y∞, максимум и tр — об одной и той же кривой с одной опорой.
/// h — интеграл от w: по Симпсону на каждой паре клеток.
fn weight(r: &Reply, d: &Diagram, name: &str) {
    let (t, w, own) = curve(r, d, "weight");
    let (_, h, _) = curve(r, d, "step");
    let bent = |k: usize| own.jumps.iter().any(|j| (k..=k + 2).contains(&(j.at as usize)));
    for k in (0..t.len() - 2).step_by(2).filter(|&k| !bent(k)) {
        let (a, b) = (t[k + 1] - t[k], t[k + 2] - t[k + 1]);
        // Между парами точек события шаг другой
        if (a - b).abs() > 1e-9 * a {
            continue;
        }
        let area = (w[k] + 4.0 * w[k + 1] + w[k + 2]) * a / 3.0;
        near(h[k + 2] - h[k], area, 1e-4 * a, &format!("{name}: h и w при t = {}", t[k]));
    }
}

fn process(r: &Reply, d: &Diagram, name: &str) {
    let (t, y, _) = curve(r, d, "y");
    let top = y.iter().copied().fold(f64::MIN, f64::max);
    let scale = top.abs();
    if let Some(maximum) = value(r, I::Maximum) {
        // Сетка показа грубее расчётной: максимум между точками чуть выше
        assert!(maximum >= top - 1e-9, "{name}: точка кривой выше максимума {maximum}");
        near(maximum, top, 0.03 * scale, &format!("{name}: максимум"));
        let at_mark = value(r, I::PeakTime).map(|t0| at((t, y), t0));
        if let Some(y0) = at_mark {
            near(y0, maximum, 0.03 * scale, &format!("{name}: y(tм)"));
        }
    }
    let steady = value(r, I::SteadyState);
    if let (Some(over), Some(steady), Some(top)) =
        (value(r, I::Overshoot), steady, value(r, I::Maximum))
    {
        near(over, (top / steady - 1.0) * 100.0, 1e-9 * over.abs(), &format!("{name}: σ"));
    }
    if let (Some(end), Some(steady)) = (value(r, I::SettlingTime), steady) {
        let far = |v: f64| (v / steady - 1.0).abs();
        // Полоса запроса — на графике
        let half = d.guides.iter().find_map(|g| match g {
            Guide::Band { from, to, .. } => Some((to - from).abs() / 2.0 / steady.abs()),
            _ => None,
        });
        let half = half.unwrap();
        assert!(end <= t[t.len() - 1], "{name}: tр = {end} за концом кривой");
        for (&t, &v) in t.iter().zip(y).filter(|(t, _)| **t >= end) {
            assert!(far(v) <= half + 1e-9, "{name}: после tр кривая вне полосы, t = {t}");
        }
        near(far(at((t, y), end)), half, 2e-3, &format!("{name}: край полосы в tр"));
    }
    if let Some(error) = value(r, I::SteadyError) {
        near(error, (1.0 - steady.unwrap()) * 100.0, 1e-9, &format!("{name}: ε"));
        // Без единичной обратной связи ε бывает любой: у UC-02 H = 0, и там −320 %
    }
    for g in &d.guides {
        if let Guide::Level { y, .. } = g {
            near(*y, steady.unwrap(), 1e-12 * scale, &format!("{name}: линия y∞"));
        }
    }
    if let (Some(ReasonCode::NotSettled), Some(steady)) = (reason(r, I::SettlingTime), steady) {
        let tail = y.iter().rev().take(y.len() / 5);
        let out = tail.into_iter().any(|v| (v / steady - 1.0).abs() > 0.05);
        // М-K-095. Условие 2: среднее предпоследних 5 % точек ещё не у y∞; условие 3:
        // в полосе, но уходит от y∞ и до выхода недалеко
        let part = y.len() / 20;
        let before = &y[y.len() - 2 * part..y.len() - part];
        let mean = before.iter().sum::<f64>() / part as f64 / steady - 1.0;
        let drifts = mean.abs() > 0.0099;
        let n = y.len() - 1;
        let off = y[n] / steady - 1.0;
        let speed = (y[n] - y[n - 1]) / (t[n] - t[n - 1]) / steady;
        let leaving = off * speed > 0.0 && off.abs() + 0.1 * t[n] * speed.abs() > 0.05;
        assert!(out || drifts || leaving, "{name}: «не установился», а кривая в полосе");
    }
    if let Some(a) = value(r, I::CycleAmplitude) {
        let late =
            t.iter().zip(y).filter(|(t, _)| **t >= 40.0).map(|(_, y)| *y).fold(f64::MIN, f64::max);
        near(a, late, 0.01 * a, &format!("{name}: амплитуда"));
        let omega = value(r, I::CycleFrequency).unwrap();
        near(omega, cycle_frequency(t, y), 0.005 * omega, &format!("{name}: частота цикла"));
    }
    // Одна опора на ответ; интегралы считаются вместе с кривой, опора им не нужна
    let states = |s: &IndicatorSource| *s == IndicatorSource::States;
    let sources = r.meta.indicators[0].items.iter().filter_map(|i| i.source);
    let sources: Vec<_> = sources.filter(|s| !states(s)).collect();
    let limits = sources.iter().filter(|s| **s == IndicatorSource::ExactLimit).count();
    assert!(limits == 0 || limits == sources.len(), "{name}: две опоры в одном ответе");
}

/// Запасы — по кривым L и φ.
fn bode(r: &Reply, d: &Diagram, name: &str) {
    let (w, l, _) = curve(r, d, "openL");
    let (_, p, _) = curve(r, d, "openPhase");
    let lg: Vec<f64> = w.iter().map(|w| tay4_core::math::log10(*w)).collect();
    let on = |y: &[f64], w: f64| at((&lg, y), tay4_core::math::log10(w));
    if let Some(c) = value(r, I::GainCrossover) {
        near(on(l, c), 0.0, 0.1, &format!("{name}: L(ωс)"));
        near(value(r, I::PhaseMargin).unwrap(), 180.0 + on(p, c), 0.05, &format!("{name}: γ"));
    } else {
        assert!(l.iter().all(|v| *v < 0.0), "{name}: срез есть, а показателя нет");
    }
    if let Some(c) = value(r, I::PhaseCrossover) {
        near(on(p, c), -180.0, 0.5, &format!("{name}: φ(ω180)"));
        near(value(r, I::GainMargin).unwrap(), -on(l, c), 0.1, &format!("{name}: Gm"));
    } else {
        assert!(p.iter().all(|v| *v > -180.0), "{name}: переход фазы есть, а показателя нет");
    }
}

fn magnitude(r: &Reply, d: &Diagram, name: &str) {
    let (w, a, _) = curve(r, d, "magnitude");
    let top = a.iter().copied().fold(f64::MIN, f64::max);
    // A(0) эталона — модуль в первом узле 10⁻⁴
    let zero = value(r, I::ZeroGain).unwrap();
    near(zero, a[0], 1e-6 * a[0], &format!("{name}: A(0)"));
    near(value(r, I::ResonancePeak).unwrap(), top / a[0], 0.01 * top / a[0], &format!("{name}: M"));
    if let Some(band) = value(r, I::Bandwidth) {
        near(at((w, a), band), a[0] / 2.0_f64.sqrt(), 0.01 * a[0], &format!("{name}: ωп"));
    }
}

fn numbers(r: &Reply, column: usize) -> Vec<f64> {
    r.meta.tables[0]
        .rows
        .iter()
        .filter_map(|row| match &row.cells[column] {
            Cell::Value { value, .. } => Some(value.n),
            _ => None,
        })
        .collect()
}

/// Im по строкам корней: у вещественного клетка пуста.
fn imaginary(r: &Reply) -> Vec<f64> {
    let root = |row: &&tay4_api::reply::Row| matches!(row.cells[2], Cell::Value { .. });
    let im = |row: &tay4_api::reply::Row| match &row.cells[3] {
        Cell::Value { value, .. } => value.n,
        _ => 0.0,
    };
    r.meta.tables[0].rows.iter().filter(root).map(im).collect()
}

fn roots(r: &Reply, name: &str) {
    let (re, im) = (numbers(r, 2), imaginary(r));
    if re.iter().any(|v| *v > 0.0) {
        return;
    }
    let eta = re.iter().map(|v| -v).fold(f64::MAX, f64::min);
    let mu = re.iter().zip(&im).map(|(a, b)| (b / a).abs()).fold(0.0, f64::max);
    if let (Some(e), Some(m)) = (value(r, I::StabilityDegree), value(r, I::OscillationIndex)) {
        near(e, eta, 1e-12, &format!("{name}: η"));
        near(m, mu, 1e-12 * mu.max(1.0), &format!("{name}: μ"));
    }
}

/// Переход ветвей через мнимую ось обязан давать Kкр, и наоборот.
fn locus(r: &Reply, d: &Diagram, name: &str) {
    let mut crossing = None;
    for c in &d.curves {
        let (x, a) = (&r.columns[c.x as usize], &r.columns[c.param.unwrap().col as usize]);
        for k in 1..x.len() {
            if (x[k - 1] < 0.0) != (x[k] < 0.0) && x[k - 1] != 0.0 {
                crossing = Some((a[k - 1], a[k]));
            }
        }
    }
    match (value(r, I::CriticalA), crossing) {
        (Some(k), Some((a, b))) => assert!((a..=b).contains(&k), "{name}: Kкр = {k} вне {a}…{b}"),
        (None, None) => {}
        (k, c) => panic!("{name}: Kкр = {k:?}, переход ветви — {c:?}"),
    }
}

fn check_one(answer: &Answer, name: &str) {
    let Some(r) = &answer.result else { return };
    for d in &r.meta.diagrams {
        match d.kind {
            DiagramKind::Process if !r.meta.indicators.is_empty() => process(r, d, name),
            DiagramKind::Weight => weight(r, d, name),
            DiagramKind::Bode if !r.meta.indicators.is_empty() => bode(r, d, name),
            DiagramKind::Magnitude => magnitude(r, d, name),
            DiagramKind::RootLocus => locus(r, d, name),
            _ => {}
        }
        // Отметки частот — только по просьбе запроса
        let marked = d.marks.iter().any(|m| m.kind == MarkKind::Frequency);
        let asked = matches!(&answer.study, Study::Nyquist { marks: Some(_), .. });
        assert_eq!(marked, asked, "{name}: отметки частот");
    }
    if matches!(answer.study, Study::RootTable { .. }) {
        roots(r, name);
    }
}

/// Раус, годограф и сводка — об одних и тех же правых корнях.
fn check_pairs(scenario: &Scenario) {
    let find = |same: &Answer, want: fn(&Study) -> bool| {
        let one = scenario.answers.iter().find(|a| a.system == same.system && want(&a.study));
        one.and_then(|a| a.result.as_ref())
    };
    for answer in &scenario.answers {
        let Some(r) = &answer.result else { continue };
        let name = format!("{} {:?}", scenario.id, answer.system.letters.a);
        if let Study::RouthGrid { .. } = answer.study {
            let locus = find(answer, |s| matches!(s, Study::RootLocus { .. }));
            let Some(locus) = locus else { continue };
            let d = &locus.meta.diagrams[0];
            for (k, row) in r.meta.tables[0].rows.iter().enumerate() {
                let Cell::Value { value: count, code, .. } = &row.cells[1] else {
                    panic!("{name}: Раус, строка {k}: не число")
                };
                // На границе корень годографа — ноль с ошибкой любого знака
                if *code == Some(CellCode::Border) {
                    continue;
                }
                let right =
                    d.curves.iter().filter(|c| locus.columns[c.x as usize][k] > 0.0).count();
                near(count.n, right as f64, 0.0, &format!("{name}: Раус, строка {k}"));
            }
        }
        if let (Study::Summary {}, Some(summary)) = (&answer.study, &r.meta.summary) {
            let table = find(answer, |s| {
                matches!(s, Study::RootTable { of: tay4_api::request::RootsOf::Closed })
            });
            let Some(table) = table else { continue };
            let right = numbers(table, 2).iter().filter(|v| **v > 0.0).count();
            assert_eq!(summary.right as usize, right, "{name}: сводка и таблица корней");
            assert_eq!(summary.state == StabilityState::Unstable, right > 0, "{name}");
        }
    }
}

pub(crate) fn check(scenario: &Scenario) {
    // Особые случаи — простые функции без системы
    if scenario.id == "special" {
        return;
    }
    for answer in &scenario.answers {
        let letter = answer.system.letters.a.as_deref().unwrap_or("—");
        check_one(answer, &format!("{} A = {letter}, {:?}", scenario.id, answer.study));
    }
    check_pairs(scenario);
}
