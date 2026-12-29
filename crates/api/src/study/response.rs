//! Исследования на готовом процессе: переходная и весовая функции (FR-ANL-012),
//! фазовый портрет (FR-ANL-007). Публикуется только полный результат (М-F-019).

use tay4_control::process::study::{INTERVALS, PhaseTrack, portrait, step_response};
use tay4_control::process::{Curve as Track, ProcessError, Sensitivity, curve::JumpNode as Node};
use tay4_core::quality::Missing;

use super::Task;
use super::plot::{Columns, axis, curve, fitted, mark, number_text};
use super::process::{Setup, Stop, refusal, subjects};
use super::roots::{absent, five, item, why};
use crate::Envelope;
use crate::diagram::{
    Curve, CurveRole, Diagram, DiagramKind, Frame, Jump, JumpNode, MarkKind, Param, Quantity,
    Scale, Zoom,
};
use crate::number::Unit;
use crate::problem::{MsgCode, Problem, ReasonCode};
use crate::reply::{Indicator, IndicatorGroup, IndicatorId, PlotPlace, StudyResult};
use crate::translate::{doubt, doubtful_track};

type Answer = Result<Envelope<StudyResult>, Problem>;

/// Отказ исследования: процесс не посчитан, и вот почему. MSG-048, MSG-051.
pub(super) fn refused(error: &ProcessError) -> Problem {
    match error {
        ProcessError::DelayTooLong => Problem::new(MsgCode::M051),
        other => refusal(other, false),
    }
}

/// Скачки столбца `i`.
fn jumps(track: &Track, i: usize) -> Vec<Jump> {
    let y = track.column(i);
    let own = track.jumps.iter().filter(|j| y[j.at] != y[j.at + 1]);
    own.map(|j| Jump {
        // точек — две тысячи узлов и события
        at: j.at as u32,
        node: if j.node == Node::Right { JumpNode::Right } else { JumpNode::None },
    })
    .collect()
}

fn answer(
    task: &Task<'_>,
    diagram: Diagram,
    c: Columns,
    items: Vec<Indicator>,
    notes: Vec<Problem>,
) -> Envelope<StudyResult> {
    let own = subjects(task);
    let meta = StudyResult {
        diagrams: vec![diagram],
        indicators: vec![IndicatorGroup { subject: own.clone(), cycle: None, items }],
        notes,
        subject: own,
        complete: true,
        ..StudyResult::default()
    };
    Envelope { meta, columns: c.0, blobs: Vec::new() }
}

/// w(t) и h(t) — реакция на единичную ступеньку. М-K-080, М-K-081.
pub(super) fn weight(task: &Task<'_>) -> Answer {
    use IndicatorId as I;
    let setup = Setup::new(task, None, None, Some(INTERVALS))?;
    let found = step_response(&setup.model, &setup.grid, &setup.settings, &Stop(task.cancel));
    let found = found.map_err(|e| refused(&e))?;
    let own = subjects(task);
    let mut c = Columns::default();
    let t = c.add(found.curve.t.clone());
    let mut line = |id, role, i| {
        let y = c.add(found.curve.column(i).to_vec());
        Curve { jumps: jumps(&found.curve, i), subject: own.clone(), ..curve(id, role, t, y) }
    };
    let curves = vec![line("weight", CurveRole::Main, 1), line("step", CurveRole::Second, 0)];
    let mut home = fitted(&curves, &c, 1, Scale::Linear);
    home.x.from = 0.0;
    home.x.to = setup.grid.to().to_f64().value();
    let diagram = Diagram {
        kind: DiagramKind::Weight,
        frame: Frame::Plain,
        x: axis(Quantity::Time, Unit::S),
        y: vec![axis(Quantity::Signal, Unit::None)],
        curves,
        marks: Vec::new(),
        guides: Vec::new(),
        home,
        zoom: Zoom::Process,
    };
    let peak = |id, value| {
        let k = found.curve.t.iter().position(|&t| t == found.w_max_at);
        let y = k.and_then(|k| found.curve.column(1).get(k)).copied();
        let at = y.map(|y| PlotPlace { diagram: DiagramKind::Weight, x: found.w_max_at, y });
        Indicator { at, ..item(id, value) }
    };
    let trusted = is_trusted(found.sensitivity, &found.curve);
    let items = vec![
        item(I::StepEnd, five(found.h_end, Unit::None)),
        item(I::WeightArea, five(found.area, Unit::None)),
        peak(I::WeightPeak, five(found.w_max, Unit::PerS)),
        peak(I::WeightPeakTime, five(found.w_max_at, Unit::S)),
    ];
    let items = if trusted { items } else { items.into_iter().map(unreliable).collect() };
    let mut notes = setup.notes;
    notes.extend(found.sensitivity.map(|s| doubt(&s)));
    if found.nonlinear {
        notes.push(Problem::note(ReasonCode::WeightNonlinear));
    }
    Ok(answer(task, diagram, c, items, notes))
}

/// Гарантирована ли кривая настолько, что числа с неё верны во всех показанных цифрах.
fn is_trusted(s: Option<Sensitivity>, track: &Track) -> bool {
    let top = track.column(0).iter().fold(0.0, |a: f64, y| a.max(y.abs()));
    s.is_none_or(|s| !s.is_visible(top))
}

/// Показатель без числа: кривая, с которой он взят, не гарантирована.
fn unreliable(i: Indicator) -> Indicator {
    absent(i.id, Problem::note(ReasonCode::CurveUnreliable))
}

/// Имя траектории портрета: по нему подпись — «x₁(0) = −u».
fn track_id(s: f64) -> &'static str {
    match s {
        x if x <= -1.0 => "trackMinusOne",
        x if x < 0.0 => "trackMinusHalf",
        0.0 => "trajectory",
        x if x < 1.0 => "trackHalf",
        _ => "trackOne",
    }
}

/// Фазовый портрет: пять траекторий y, ẏ. М-K-051, М-K-052.
pub(super) fn phase_portrait(task: &Task<'_>) -> Answer {
    let setup = Setup::new(task, None, None, Some(INTERVALS))?;
    let found = portrait(&setup.model, &setup.grid, &setup.settings, &Stop(task.cancel));
    let found = found.map_err(|e| refused(&e))?;
    let own = subjects(task);
    let mut c = Columns::default();
    let mut curves = Vec::new();
    let mut marks = Vec::new();
    for (i, PhaseTrack { s, curve: track, .. }) in found.tracks.iter().enumerate() {
        let (y, v) = (c.add(track.column(0).to_vec()), c.add(track.column(1).to_vec()));
        let param = Some(Param { quantity: Quantity::Time, col: c.add(track.t.clone()) });
        let role = if i == 0 { CurveRole::Main } else { CurveRole::Branch };
        let id = track_id(*s);
        curves.push(Curve { param, subject: own.clone(), ..curve(id, role, y, v) });
        if let (Some(&y), Some(&v)) = (track.column(0).first(), track.column(1).first()) {
            marks.push(crate::diagram::Mark {
                curve: Some(id.into()),
                ..mark(MarkKind::Start, y, v)
            });
        }
    }
    let home = fitted(&curves, &c, 1, Scale::Linear);
    let diagram = Diagram {
        kind: DiagramKind::PhasePortrait,
        frame: Frame::Plain,
        x: axis(Quantity::Signal, Unit::None),
        y: vec![axis(Quantity::Derivative, Unit::PerS)],
        curves,
        marks,
        guides: Vec::new(),
        home,
        zoom: Zoom::Free,
    };
    let scale = if found.scale.is_finite() {
        item(IndicatorId::PortraitScale, five(found.scale, Unit::None))
    } else {
        absent(IndicatorId::PortraitScale, Problem::note(why(Missing::NotFinite)))
    };
    // Масштаб — конец траектории из нуля
    let trusted = found.tracks.first().is_none_or(|t| is_trusted(t.sensitivity, &t.curve));
    let scale = if trusted { scale } else { unreliable(scale) };
    let mut notes = setup.notes;
    let doubtful = found.tracks.iter().filter_map(|t| Some((t.s, t.sensitivity?)));
    notes.extend(doubtful.map(|(s, doubt)| doubtful_track(s, &doubt)));
    let end = number_text(setup.grid.to().to_f64().value(), 5);
    notes.push(Problem::note(ReasonCode::PortraitWindow).text("to", end));
    for (s, e) in &found.failed {
        notes.push(Problem::note(ReasonCode::TrackFailed).text("value", number_text(*s, 2)));
        // Причина — следом за тем, к чему она относится
        notes.extend(refused(e).reason.map(Problem::note));
    }
    Ok(answer(task, diagram, c, vec![scale], notes))
}
