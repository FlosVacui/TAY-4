//! Переходная характеристика по корням: кривая, формула и сверка с численной
//! (FR-ANL-013). Считает `control::step`.

use tay4_control::process::study::{INTERVALS, step_response};
use tay4_control::step::{StepRefusal, overlay_nodes, step_by_roots};
use tay4_core::quality::Missing;
use tay4_core::response::{Mode, Refusal, RootResponse};

use super::functions::{number, power, product, sym};
use super::plot::{Columns, axis, curve, fitted};
use super::process::{Setup, Stop};
use super::response::refused;
use super::roots::{absent, five, item, missing, why};
use super::{Task, done};
use crate::Envelope;
use crate::diagram::{
    Curve, CurveRole, Diagram, DiagramKind, Frame, Guide, Join, Quantity, Scale, Zoom,
};
use crate::formula::{MathNode, Term};
use crate::number::{Unit, Value};
use crate::problem::{MsgCode, Place, Problem, ReasonCode, from_core};
use crate::reply::{
    FormulaId, Indicator, IndicatorGroup, IndicatorId, IndicatorSource, NamedFormula, PlotPlace,
    StudyResult,
};
use crate::system::from_build;

/// Значащих цифр в формуле: столько же, сколько в панели.
const DIGITS: u32 = 5;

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
            Refusal::PoleAtZero => no(ReasonCode::StepPoleAtZero),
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

/// Число с обозначением: единица при нём не пишется.
fn times(x: f64, rest: MathNode) -> MathNode {
    let one = Value::significant(x.abs(), Unit::None, DIGITS);
    let mut all =
        if number(1.0, DIGITS) == number(one.n, DIGITS) { vec![] } else { number(x, DIGITS) };
    all.push(rest);
    product(all)
}

/// Аргумент функции в скобках: `cos(0.5·t)`.
fn function(name: &str, x: f64) -> MathNode {
    MathNode::Call { name: name.into(), arg: Box::new(times(x, sym("t"))) }
}

/// Слагаемое одной составляющей: c·e^(αt) или e^(αt)·(A·cos βt + B·sin βt). М-K-082.
fn part(mode: &Mode) -> Term {
    let (a, b) = mode.amplitudes();
    let grow = (mode.pole.re != 0.0).then(|| {
        let node = times(mode.pole.re, sym("t"));
        power(sym("e"), sum(vec![Term { minus: mode.pole.re < 0.0, node }]))
    });
    if !mode.is_pair() {
        let node = match grow {
            Some(e) => times(a, e),
            None => product(number(a, DIGITS)),
        };
        return Term { minus: a < 0.0, node };
    }
    let wave = |c: f64, name| Term { minus: c < 0.0, node: times(c, function(name, mode.pole.im)) };
    let both = [wave(a, "cos"), wave(b, "sin")];
    let own = [a, b];
    let waves = both.into_iter().zip(own).filter(|(_, c)| *c != 0.0).map(|(t, _)| t).collect();
    let waves = sum(waves);
    let node = match grow {
        Some(e) => MathNode::Mul { items: vec![e, waves] },
        None => waves,
    };
    Term { minus: false, node }
}

/// h(t) = Φ(0) + сумма составляющих, числами. FR-ANL-013.
fn formula(h: &RootResponse) -> MathNode {
    let free = h.constant();
    let mut items = Vec::new();
    if free != 0.0 {
        items.push(Term { minus: free < 0.0, node: product(number(free, DIGITS)) });
    }
    items.extend(h.modes().iter().map(part));
    sum(items)
}

/// h(t) по корням, около ста численных точек для сверки и расхождение.
/// М-K-082…М-K-084.
pub(super) fn step(task: &Task<'_>) -> Result<Envelope<StudyResult>, Problem> {
    use IndicatorId as I;
    let h = step_by_roots(&task.variant, &task.values, task.pade, task.cancel)
        .map_err(|e| refusal(&e))?;
    let setup = Setup::new(task, None, None, Some(INTERVALS))?;
    let t = setup.grid.nodes().to_vec();
    // Растущая составляющая уходит за f64 — кривая кончается раньше окна
    let values: Vec<f64> = t.iter().map_while(|&t| h.step(t).ok().map(|e| e.value)).collect();
    if values.len() < 2 {
        return Err(from_core(tay4_core::Error::RangeHigh));
    }
    let t = t[..values.len()].to_vec();
    let numeric = step_response(&setup.model, &setup.grid, &setup.settings, &Stop(task.cancel))
        .map_err(|e| refused(&e));
    let mut notes = setup.notes;
    let mut c = Columns::default();
    let (x, y) = (c.add(t), c.add(values));
    let own = task.subject();
    let mut curves =
        vec![Curve { subject: own.clone(), ..curve("stepRoots", CurveRole::Main, x, y) }];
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
            h.deviation(t, all).map_err(from_core)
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
        None if h.modes().iter().any(|m| m.pole.re > 0.0) => {
            missing(I::SteadyState, why(Missing::Unstable))
        }
        None => missing(I::SteadyState, ReasonCode::OnBoundary),
    };
    let start = match h.step(0.0) {
        Ok(e) => item(I::StepAtZero, Value::significant(e.value, Unit::None, 2)),
        Err(e) => absent(I::StepAtZero, from_core(e)),
    };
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
        formulas: vec![NamedFormula { id: FormulaId::StepResponse, node: formula(&h) }],
        subject: own,
        ..StudyResult::default()
    };
    Ok(Envelope { columns: c.0, ..done(meta) })
}
