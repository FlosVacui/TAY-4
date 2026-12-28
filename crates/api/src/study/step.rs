//! Переходная характеристика по корням: кривая, формула и сверка с численной
//! (FR-ANL-013). Считает `control::step`.

use tay4_control::process::study::{INTERVALS, step_response};
use tay4_control::step::{StepRefusal, overlay_nodes, step_by_roots};
use tay4_core::math::{cos, exp, sin};
use tay4_core::quality::Missing;
use tay4_core::response::{Mode, Refusal, RootResponse};
use tay4_core::{Error, U};

use super::functions::{number, power, product, sym};
use super::plot::{Columns, Doubt, axis, curve, fitted, number_text, runs, span};
use super::process::{Setup, Stop};
use super::response::refused;
use super::roots::{absent, five, item, missing, why};
use super::{Task, done};
use crate::Envelope;
use crate::diagram::{
    Curve, CurveRole, Diagram, DiagramKind, Frame, Guide, Join, PointCode, PointRun, Quantity,
    Scale, Zoom,
};
use crate::formula::{MathNode, Term};
use crate::number::{Unit, Value};
use crate::problem::{MsgCode, Place, Problem, ReasonCode, Severity, from_core};
use crate::reply::{
    FormulaId, Indicator, IndicatorGroup, IndicatorId, IndicatorSource, NamedFormula, PlotPlace,
    StudyResult,
};
use crate::system::from_build;

/// Значащих цифр в формуле: столько же, сколько в панели, и больше, если иначе она
/// даёт другую кривую (у полюсов −1 и −1,00001 пять цифр одинаковы).
const DIGITS: (u32, u32) = (5, 15);
/// Насколько записанная формула может отойти от кривой, в долях наибольшего.
const WRITTEN: f64 = 0.01;
/// Моментов, в которые это проверяется.
const CHECKS: usize = 100;

/// Почему формулы нет. М-K-083, MSG-034.
fn refusal(error: &StepRefusal) -> Problem {
    let no = |reason| Problem::new(MsgCode::M034).because(reason);
    match error {
        StepRefusal::Build(e) => from_build(e),
        StepRefusal::Nonlinear => no(ReasonCode::StepNonlinear),
        StepRefusal::Delay(position) => no(ReasonCode::StepDelay)
            .at(Place { position: Some((*position).into()), ..Place::default() }),
        StepRefusal::Roots(r) => match r {
            Refusal::ImproperFraction => no(ReasonCode::StepImproper),
            Refusal::ClosePoles => no(ReasonCode::StepClosePoles),
            Refusal::RootsNotSeparated => no(ReasonCode::RootsNotSeparated),
            Refusal::Calc(e) => from_core(*e),
            _ => Problem::internal(),
        },
        _ => Problem::internal(),
    }
}

fn sum(mut items: Vec<Term>) -> MathNode {
    match (items.pop(), items.is_empty()) {
        (None, _) => sym("0"),
        (Some(Term { minus: false, node }), true) => node,
        (Some(last), _) => {
            items.push(last);
            MathNode::Sum { items }
        }
    }
}

/// Число с обозначениями: единица при них не пишется.
fn scaled(x: f64, digits: u32, rest: Vec<MathNode>) -> MathNode {
    let mut all = number(x, digits);
    if !rest.is_empty() && all == number(1.0, digits) {
        all.clear();
    }
    all.extend(rest);
    product(all)
}

/// С такого расхождения с кривой, в процентах, формулой пользоваться нельзя.
const UNFIT: f64 = 1.0;
/// Доля, меньше которой одно число рядом с другим — шум: в пяти цифрах формулы и на
/// кривой её не видно.
const NOISE: f64 = 1e-12;

/// Полюс на мнимой оси: вещественная часть — шум.
fn on_axis(mode: &Mode) -> bool {
    mode.pole.re.abs() <= NOISE * mode.pole.im.abs()
}

/// Слагаемые одной составляющей, по степеням t: c·t^k·e^(αt) или
/// t^k·e^(αt)·(A·cos βt + B·sin βt). М-K-082.
fn parts(mode: &Mode, digits: u32) -> Vec<Term> {
    let grow = (!on_axis(mode)).then(|| {
        let node = scaled(mode.pole.re, digits, vec![sym("t")]);
        power(sym("e"), sum(vec![Term { minus: mode.pole.re < 0.0, node }]))
    });
    let mut out = Vec::new();
    for k in 0..mode.step.len() {
        // t^k·e^(αt)
        let mut shape = match k {
            0 => Vec::new(),
            1 => vec![sym("t")],
            _ => vec![power(sym("t"), product(number(k as f64, digits)))],
        };
        shape.extend(grow.clone());
        let (a, b) = mode.amplitudes(k);
        let term = |c: f64, rest| Term { minus: c < 0.0, node: scaled(c, digits, rest) };
        if !mode.is_pair() {
            if a != 0.0 {
                out.push(term(a, shape));
            }
            continue;
        }
        let least = NOISE * a.abs().max(b.abs());
        let waves: Vec<_> = [(a, "cos"), (b, "sin")]
            .into_iter()
            .filter(|(c, _)| c.abs() > least)
            .map(|(c, name)| {
                let arg = Box::new(scaled(mode.pole.im, digits, vec![sym("t")]));
                (c, MathNode::Call { name: name.into(), arg })
            })
            .collect();
        // Скобки нужны, только если выносить есть что и из чего
        if waves.len() < 2 || shape.is_empty() {
            out.extend(waves.into_iter().map(|(c, wave)| {
                let rest = shape.iter().cloned().chain([wave]).collect();
                term(c, rest)
            }));
        } else {
            shape.push(sum(waves.into_iter().map(|(c, wave)| term(c, vec![wave])).collect()));
            out.push(Term { minus: false, node: MathNode::Mul { items: shape } });
        }
    }
    out
}

/// h(t) = свободный член + сумма составляющих, числами. FR-ANL-013.
fn formula(h: &RootResponse, digits: u32) -> MathNode {
    let free = h.constant();
    let mut items = Vec::new();
    if free != 0.0 {
        items.push(Term { minus: free < 0.0, node: scaled(free, digits, Vec::new()) });
    }
    items.extend(h.modes().iter().flat_map(|m| parts(m, digits)));
    sum(items)
}

/// h(t) по формуле с округлёнными числами — как её прочтут.
fn written(h: &RootResponse, digits: u32, t: f64) -> f64 {
    let round = |x: f64| number_text(x, digits).parse().unwrap_or(x);
    let one = |m: &Mode| {
        let turn = round(m.pole.im) * t;
        let sum = (0..m.step.len()).rev().fold(0.0, |sum, k| {
            let (a, b) = m.amplitudes(k);
            sum * t + round(a) * cos(turn) + round(b) * sin(turn)
        });
        sum * exp(round(m.pole.re) * t)
    };
    round(h.constant()) + h.modes().iter().map(one).sum::<f64>()
}

/// Сколько цифр нужно, чтобы по записи получалась та же кривая.
fn enough(h: &RootResponse, t: &[f64], largest: f64) -> u32 {
    let nodes = || t.iter().step_by((t.len() / CHECKS).max(1));
    let same = |digits: &u32| {
        nodes().all(|&t| {
            let far = (written(h, *digits, t) - h.formula(t)).abs();
            far <= WRITTEN * largest || !far.is_finite()
        })
    };
    (DIGITS.0..DIGITS.1).find(same).unwrap_or(DIGITS.1)
}

/// Погрешность формулы в процентах — вверх до двух значащих цифр: она взята по узлам, и
/// между ними бывает больше. R-5.6b-33.
fn rough(x: f64) -> f64 {
    let text = format!("{x:.1e}");
    let near = text.parse().unwrap_or(x);
    let up = || {
        let (digits, order) = text.split_once('e')?;
        let digits: u32 = digits.replace('.', "").parse().ok()?;
        format!("{}e{}", digits + 1, order.parse::<i32>().ok()? - 1).parse().ok()
    };
    if near < x { up().unwrap_or(x) } else { near }
}

/// Слова о формуле, которая расходится с кривой. От [`UNFIT`] процентов она уже не
/// приближённая, а негодная.
fn formula_note(error: f64) -> Problem {
    let percent = rough(100.0 * error);
    let reason = if percent < UNFIT { ReasonCode::StepApproximate } else { ReasonCode::StepUnfit };
    let note = Problem::note(reason).text("error", number_text(percent, 2));
    note.severity(Severity::Warning)
}

/// Почему предела нет: неустойчива или на границе. Кратный полюс на самой
/// оси и в нуле растёт, как правый.
fn no_limit(h: &RootResponse) -> ReasonCode {
    let grows = |m: &Mode| if on_axis(m) { m.multiplicity > 1 } else { m.pole.re > 0.0 };
    if h.modes().iter().any(grows) { why(Missing::Unstable) } else { ReasonCode::OnBoundary }
}

/// h(t) в узлах. Верных цифр в какой-то момент нет — NaN: линия рвётся, а соседние
/// точки верны. Растущая составляющая ушла за f64 — кривая кончается раньше окна.
fn sampled(h: &RootResponse, t: &[f64]) -> Vec<f64> {
    let one = |&t: &f64| match h.step(t) {
        Ok(e) => Some(e.value),
        Err(Error::StepAccuracy) => Some(f64::NAN),
        Err(_) => None,
    };
    t.iter().map_while(one).collect()
}

/// Разрывы кривой и слова о них.
fn breaks(t: &[f64], values: &[f64]) -> (Vec<PointRun>, Vec<Problem>) {
    let empty = |v: &f64| v.is_nan().then_some(Doubt::Empty(PointCode::Undetermined));
    let gaps = runs(values.iter().map(empty));
    let note =
        |r: &PointRun| span(ReasonCode::StepUndetermined, t[r.from as usize], t[r.to as usize]);
    let notes = gaps.iter().map(note).collect();
    (gaps, notes)
}

/// h(t) по корням, около ста численных точек для сверки и расхождение.
/// М-K-082…М-K-084.
pub(super) fn step(task: &Task<'_>) -> Result<Envelope<StudyResult>, Problem> {
    use IndicatorId as I;
    let h = step_by_roots(&task.variant, &task.values, task.pade, task.cancel)
        .map_err(|e| refusal(&e))?;
    let setup = Setup::new(task, None, None, Some(INTERVALS))?;
    let t = setup.grid.nodes().to_vec();
    let values = sampled(&h, &t);
    if values.len() < 2 {
        return Err(from_core(Error::RangeHigh));
    }
    let t = t[..values.len()].to_vec();
    let (gaps, lost) = breaks(&t, &values);
    let largest = values.iter().filter(|v| !v.is_nan()).fold(0.0, |a: f64, v| a.max(v.abs()));
    let numeric = step_response(&setup.model, &setup.grid, &setup.settings, &Stop(task.cancel))
        .map_err(|e| refused(&e));
    let digits = enough(&h, &t, largest);
    let mut notes = setup.notes;
    let mut c = Columns::default();
    let (x, y) = (c.add(t), c.add(values));
    let own = task.subject();
    let mut curves = vec![Curve {
        runs: gaps,
        subject: own.clone(),
        ..curve("stepRoots", CurveRole::Main, x, y)
    }];
    let place = |x, y| PlotPlace { diagram: DiagramKind::StepByRoots, x, y };
    let difference = match numeric {
        Ok(found) => {
            let (t, all) = (&found.curve.t, found.curve.column(0));
            let nodes = overlay_nodes(t.len());
            let pick = |from: &[f64]| nodes.iter().map(|&k| from[k]).collect::<Vec<_>>();
            let (x, y) = (c.add(pick(t)), c.add(pick(all)));
            curves.push(Curve {
                join: Join::None,
                subject: own.clone(),
                ..curve("stepNumeric", CurveRole::Second, x, y)
            });
            // Где у формулы нет верных цифр, сверять нечего
            let known = |(t, _): &(&f64, &f64)| h.step(**t) != Err(Error::StepAccuracy);
            let (t, all): (Vec<_>, Vec<_>) = t.iter().zip(all).filter(known).unzip();
            h.deviation(&t, &all).map_err(from_core)
        }
        Err(p) if p.reason == Some(ReasonCode::Interrupted) => return Err(p),
        Err(p) => Err(p),
    };
    let mut home = fitted(&curves, &c, 1, Scale::Linear);
    home.x.from = 0.0;
    let steady = match h.final_value() {
        Some(v) => Indicator {
            source: Some(IndicatorSource::ExactLimit),
            ..item(I::SteadyState, five(v, Unit::None))
        },
        None => missing(I::SteadyState, no_limit(&h)),
    };
    // По той формуле, что показана, в долях наибольшего: у кривой, которая выросла до
    // 10¹⁶, «−5253» в нуле — это её последняя цифра, а не ошибка (R-5.6b-32). Ниже
    // точности самих чисел h — ноль
    let start = h.formula(0.0);
    let scale = h.final_value().map_or(largest, |y| largest.max(y.abs()));
    let start = if start.abs() <= 8.0 * U * scale { 0.0 } else { 100.0 * start / scale };
    let start = item(I::StepAtZero, Value::significant(start, Unit::Percent, 2));
    let mut items = vec![steady, start];
    match difference {
        Ok(d) => {
            let at = h.step(d.at).ok().map(|y| place(d.at, y.value));
            let value = Value::significant(d.max, Unit::None, 2);
            items.push(Indicator { at, ..item(I::StepDeviation, value) });
            items.push(Indicator { at, ..item(I::StepDeviationTime, five(d.at, Unit::S)) });
        }
        Err(p) => {
            items.extend([I::StepDeviation, I::StepDeviationTime].map(|id| absent(id, p.clone())))
        }
    }
    notes.extend(lost);
    if h.is_formula_approximate() {
        notes.push(formula_note(h.formula_error()));
    }
    if h.modes().iter().any(|m| m.doubtful) {
        notes.push(Problem::note(ReasonCode::RootDoubtful));
    }
    let guides = h.final_value().map(|y| Guide::Level { axis: 0, y }).into_iter().collect();
    let diagram = Diagram {
        kind: DiagramKind::StepByRoots,
        frame: Frame::Plain,
        x: axis(Quantity::Time, Unit::S),
        y: vec![axis(Quantity::Signal, Unit::None)],
        curves,
        marks: Vec::new(),
        guides,
        home,
        zoom: Zoom::Process,
    };
    let meta = StudyResult {
        diagrams: vec![diagram],
        indicators: vec![IndicatorGroup { subject: own.clone(), cycle: None, items }],
        notes,
        formulas: vec![NamedFormula { id: FormulaId::StepResponse, node: formula(&h, digits) }],
        subject: own,
        ..StudyResult::default()
    };
    Ok(Envelope { columns: c.0, ..done(meta) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::{FormulaStyle, write};
    use crate::number::Lang;
    use tay4_core::{Bounded, Poly};

    fn response(factors: &[&[f64]]) -> RootResponse {
        let one = |c: &[f64]| Bounded::from(&Poly::new(c.to_vec()).unwrap());
        let den = factors.iter().fold(one(&[1.0]), |d, f| d.mul(&one(f)).unwrap());
        RootResponse::new(&one(&[1.0]), &den, &()).unwrap()
    }

    /// Погрешность округляется только вверх, и граница между «приближённая» и «не
    /// годится» — по тому числу, которое показано. R-5.6b-33.
    #[test]
    fn the_error_of_the_formula_is_rounded_up() {
        for (x, want) in [
            (2.41e-6, 2.5e-6),
            (2.5e-6, 2.5e-6),
            (0.0991, 0.1),
            (0.999, 1.0),
            (0.15, 0.15),
            (21.02, 22.0),
            (168.0, 170.0),
        ] {
            assert_eq!(rough(x), want, "{x}");
        }
        let reason = |x| formula_note(x).reason.unwrap();
        assert_eq!(reason(0.009_8), ReasonCode::StepApproximate);
        // показано было бы «1 %»
        assert_eq!(reason(0.009_95), ReasonCode::StepUnfit);
        assert_eq!(reason(1.68), ReasonCode::StepUnfit);
    }

    /// Далеко за движением у (p² + 1)³ верных цифр нет: это разрыв с причиной, а
    /// точки по обе стороны целы.
    #[test]
    fn a_moment_without_digits_is_a_gap() {
        let h = response(&[&[1.0, 0.0, 1.0][..]; 3]);
        let t = [0.0, 10.0, 1e8, 1e9, 20.0];
        let values = sampled(&h, &t);
        assert_eq!(
            values.iter().map(|v| v.is_nan()).collect::<Vec<_>>(),
            [false, false, true, true, false]
        );
        let (gaps, notes) = breaks(&t, &values);
        let run = PointRun { from: 2, to: 3, code: PointCode::Undetermined, empty: true };
        assert_eq!(gaps, [run]);
        assert_eq!(notes, [span(ReasonCode::StepUndetermined, 1e8, 1e9)]);
        // рост за f64 — не разрыв, а конец кривой
        let h = response(&[&[1.0, -1.0], &[1.0, -1.0]]);
        assert_eq!(sampled(&h, &[0.0, 1.0, 1e3, 2.0]).len(), 2);
    }

    /// Пяти цифр у полюсов −1 и −1,00001 мало: по записи вышло бы −1·e^(−t) без
    /// t·e^(−t).
    #[test]
    fn close_poles_get_more_digits() {
        let h = response(&[&[1.0, 1.0], &[1.0, 1.00001]]);
        let t: Vec<f64> = (0..200).map(|k| 0.05 * f64::from(k)).collect();
        let digits = enough(&h, &t, 1.0);
        assert!((6..=10).contains(&digits), "{digits}");
        let text = write(&formula(&h, digits), FormulaStyle::Text, Lang::En).unwrap();
        assert!(text.contains("e^(\u{2212}1.00001"), "{text}");
        for t in t {
            assert!((written(&h, digits, t) - h.step(t).unwrap().value).abs() < 0.01, "{t}");
        }
        // обычной системе хватает пяти
        let h = response(&[&[1.0, 1.0], &[1.0, 2.0]]);
        assert_eq!(enough(&h, &[0.0, 0.5, 1.0, 5.0], 0.5), 5);
    }
}
