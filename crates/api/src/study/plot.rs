//! Общее для диаграмм: столбцы, кривые, особые участки и слова о них.

use tay4_core::freq::PointCode as Flaw;

use crate::diagram::{
    Axis, Col, Curve, CurveRole, Diagram, DiagramKind, Frame, Join, Mark, MarkKind, MarkValue,
    PointCode, PointRun, Quantity, Scale, TickRule, Viewport, Zoom,
};
use crate::number::{Lang, Unit, Value, format_value};
use crate::problem::{Problem, ReasonCode};

/// Столбцы ответа.
#[derive(Default)]
pub(super) struct Columns(pub(super) Vec<Vec<f64>>);

impl Columns {
    pub(super) fn add(&mut self, column: Vec<f64>) -> Col {
        self.0.push(column);
        // столбцов у ответа — десятки
        self.0.len() as Col - 1
    }

    pub(super) fn get(&self, i: Col) -> &[f64] {
        &self.0[i as usize]
    }
}

pub(super) fn axis(quantity: Quantity, unit: Unit) -> Axis {
    let ticks = if quantity == Quantity::Phase { TickRule::Phase } else { TickRule::Nice125 };
    Axis { quantity, unit, scale: Scale::Linear, ticks }
}

/// Ось частот: логарифмическая или линейная.
pub(super) fn omega_axis(log: bool) -> Axis {
    let line = axis(Quantity::Omega, Unit::RadPerS);
    if log { Axis { scale: Scale::Log10, ticks: TickRule::Decades, ..line } } else { line }
}

pub(super) fn curve(id: &str, role: CurveRole, x: Col, y: Col) -> Curve {
    Curve {
        id: id.into(),
        role,
        axis: 0,
        x,
        y,
        param: None,
        join: Join::Line,
        runs: Vec::new(),
        jumps: Vec::new(),
        subject: Vec::new(),
    }
}

pub(super) fn mark(kind: MarkKind, x: f64, y: f64) -> Mark {
    Mark { kind, x, y, axis: 0, curve: None, value: None, subject: Vec::new() }
}

/// Отметка частоты на кривой: рядом стоит ω.
pub(super) fn omega_mark(kind: MarkKind, omega: f64, at: (f64, f64), on: &str) -> Mark {
    let value = Value::significant(omega, Unit::RadPerS, 5);
    Mark {
        value: Some(MarkValue { quantity: Quantity::Omega, value }),
        curve: Some(on.into()),
        ..mark(kind, at.0, at.1)
    }
}

/// Плоскость корней или АФХ: равный масштаб.
pub(super) fn complex_plane(kind: DiagramKind, curves: Vec<Curve>, home: Viewport) -> Diagram {
    Diagram {
        kind,
        frame: Frame::Equal,
        x: axis(Quantity::Re, Unit::None),
        y: vec![axis(Quantity::Im, Unit::None)],
        curves,
        marks: Vec::new(),
        guides: Vec::new(),
        home,
        zoom: Zoom::Free,
    }
}

/// Область, в которую вписаны все кривые.
pub(super) fn fitted(curves: &[Curve], c: &Columns, axes: usize, scale: Scale) -> Viewport {
    let points: Vec<_> = curves.iter().map(|k| (c.get(k.x), c.get(k.y), k.axis as usize)).collect();
    crate::area::fit(&points, axes, scale, false, None)
}

/// Что не так с точкой: причина и есть ли значение.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Doubt {
    /// Значения нет.
    Empty(PointCode),
    /// Значение есть, верить ему нельзя.
    Shaky(PointCode),
}

/// Причина ядра словами контракта: ωτ вне f64 — тоже переполнение (ADR-0004).
pub(super) const fn code(flaw: Flaw) -> PointCode {
    match flaw {
        Flaw::Pole => PointCode::Pole,
        Flaw::ZeroModulus => PointCode::ZeroModulus,
        Flaw::Undetermined => PointCode::Undetermined,
        Flaw::DelayOverflow | Flaw::Overflow => PointCode::Overflow,
    }
}

/// Особые участки: соседние точки с одной причиной — один участок.
pub(super) fn runs(doubts: impl IntoIterator<Item = Option<Doubt>>) -> Vec<PointRun> {
    let mut runs: Vec<PointRun> = Vec::new();
    // точек у кривой не больше 100 000
    for (i, doubt) in (0_u32..).zip(doubts) {
        let (code, empty) = match doubt {
            None => continue,
            Some(Doubt::Empty(code)) => (code, true),
            Some(Doubt::Shaky(code)) => (code, false),
        };
        match runs.last_mut() {
            Some(r) if r.to + 1 == i && r.code == code && r.empty == empty => r.to = i,
            _ => runs.push(PointRun { from: i, to: i, code, empty }),
        }
    }
    runs
}

/// Частота текстом для сообщения: знак языка ставит словарь.
pub(super) fn omega_text(omega: f64) -> String {
    number_text(omega, 5)
}

/// Число текстом для сообщения, `digits` значащих цифр.
pub(super) fn number_text(x: f64, digits: u32) -> String {
    let value = Value::significant(x, Unit::None, digits);
    format_value(&value, Lang::En).unwrap_or_default().replace('\u{2212}', "-")
}

/// Замечание об участке частот: `from` и `to`, у одной частоты — одна.
pub(super) fn span(reason: ReasonCode, from: f64, to: f64) -> Problem {
    let (from, to) = (omega_text(from), omega_text(to));
    let single = if from == to { "yes" } else { "no" };
    Problem::note(reason).text("from", from).text("to", to).text("single", single)
}

/// Больше стольких участков одной кривой словами не перечисляется.
const NAMED: usize = 4;

/// Особые участки словами: линия на рисунке рвётся, и надо сказать почему.
pub(super) fn run_notes(omega: &[f64], runs: &[PointRun]) -> Vec<Problem> {
    let reason = |code| match code {
        PointCode::Pole => Some(ReasonCode::CurvePole),
        PointCode::ZeroModulus => Some(ReasonCode::CurveZero),
        PointCode::Undetermined => Some(ReasonCode::CurveUndetermined),
        PointCode::Overflow => Some(ReasonCode::CurveOverflow),
        PointCode::PhaseUnreliable => Some(ReasonCode::PhaseDoubtful),
        PointCode::ModulusUnreliable => Some(ReasonCode::ModulusDoubtful),
        _ => None,
    };
    let of =
        |r: &PointRun| Some(span(reason(r.code)?, omega[r.from as usize], omega[r.to as usize]));
    let mut notes: Vec<_> = runs.iter().filter_map(of).collect();
    if notes.len() > NAMED {
        let rest = notes.len() - NAMED;
        notes.truncate(NAMED);
        notes.push(Problem::note(ReasonCode::MoreRuns).count("count", rest));
    }
    notes
}

/// Добавить замечания, которых ещё нет: о двух кривых одного канала говорится
/// один раз.
pub(super) fn say(notes: &mut Vec<Problem>, more: impl IntoIterator<Item = Problem>) {
    for note in more {
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_with_one_reason_are_one_run() {
        use Doubt::{Empty, Shaky};
        let points = [
            None,
            Some(Empty(PointCode::Pole)),
            Some(Empty(PointCode::Undetermined)),
            Some(Empty(PointCode::Undetermined)),
            Some(Shaky(PointCode::Undetermined)),
            None,
            Some(Shaky(PointCode::PhaseUnreliable)),
        ];
        let run = |from, to, code, empty| PointRun { from, to, code, empty };
        let want = [
            run(1, 1, PointCode::Pole, true),
            run(2, 3, PointCode::Undetermined, true),
            run(4, 4, PointCode::Undetermined, false),
            run(6, 6, PointCode::PhaseUnreliable, false),
        ];
        assert_eq!(runs(points), want);
        let omega: Vec<f64> = (0..7).map(|k| 0.5 * f64::from(k)).collect();
        let notes = run_notes(&omega, &want);
        let text = |n: &Problem, k: &str| format!("{:?}", n.args[k]);
        assert_eq!(notes[0].reason, Some(ReasonCode::CurvePole));
        assert!(
            text(&notes[0], "single").contains("yes") && text(&notes[0], "from").contains("0.5")
        );
        assert!(text(&notes[1], "from").contains('1') && text(&notes[1], "to").contains("1.5"));
        // Длинный список сокращается, и это сказано
        let many: Vec<_> = (0..7).map(|k| run(k, k, PointCode::Pole, true)).collect();
        let notes = run_notes(&omega, &many);
        assert_eq!((notes.len(), notes[4].reason), (5, Some(ReasonCode::MoreRuns)));
    }
}
