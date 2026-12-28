//! Частотные характеристики (FR-FRQ-*, FR-ANL-004, FR-ANL-010, FR-ANL-011,
//! FR-QLT-003, FR-QLT-004). Точки, фазу и частоты считает `core::freq`; здесь —
//! выбор канала, сетки и слова о том, чего нет.

use tay4_control::{Channel, Opening};
use tay4_core::freq::{
    Absence, AxisPoint, BodePoint, Cause, Channel as Response, Critical, Cut, Field, Found, Limit,
    MagnitudePoint, Nyquist, Outcome as Search, Peak, PeakPlace, Phase, PointCode as Flaw, Range,
    bandwidth, bode as levels, bode_grid, frequency_table, magnitude as moduli, magnitude_grid,
    margins, mark_series, nyquist as hodograph, peak,
};
use tay4_core::math::{atan2, exp10, log10, pow};
use tay4_core::poly::Bounded;
use tay4_core::tf::Trust;

use super::plot::{
    Columns, Doubt, axis, code, complex_plane, curve, fitted, mark, omega_axis, omega_mark,
    omega_text, run_notes, runs, say, span,
};
use super::roots::{absent, five, item, missing};
use super::routh::grid_number;
use super::{Task, done};
use crate::Envelope;
use crate::diagram::{
    self, Axis, CurveRole, Diagram, DiagramKind, Frame, Guide, Mark, MarkKind, MarkValue, Param,
    PointCode, PointRun, Quantity, Scale, Viewport, Zoom,
};
use crate::number::{Unit, Value};
use crate::problem::{MsgCode, Problem, ReasonCode, Severity, from_core};
use crate::reply::{
    Cell, ColumnSpec, Indicator, IndicatorGroup, IndicatorId, PlotPlace, Row, StudyResult, Table,
    TableKind,
};
use crate::request::{CalcMode, Decades, OpenAt, StepGrid};
use crate::run::Outcome;
use crate::system::from_build;

type Answer = Result<Outcome, Problem>;

// ------------------------------------------------------------------ канал

impl Task<'_> {
    /// Канал окна: с точным запаздыванием, в совместимости — с дробью Паде
    /// (FR-FRQ-006).
    fn response(&self, channel: Channel) -> Result<Response, Problem> {
        let model = self.model()?;
        let found = match self.mode {
            CalcMode::Main => model.frequency(channel),
            CalcMode::Compat11 => model.frequency_pade(channel),
        };
        found.map_err(|e| from_build(&e))
    }

    /// Развёрнутая фаза до `to`: продолжением оно же находит нули и полюсы на
    /// оси. М-E-006.
    fn phase<'c>(&self, response: &'c Response, to: f64) -> Result<Phase<'c>, Problem> {
        Phase::track(response, to, self.cancel).map_err(from_core)
    }

    /// Замечание о Паде нужно, только если дробь участвовала в счёте.
    fn compat_note(&self) -> Option<Problem> {
        (self.mode == CalcMode::Compat11).then(|| self.pade_note()).flatten()
    }

    fn answer(&self, parts: Parts) -> Outcome {
        let Parts { diagram, columns, mut notes, items, complete } = parts;
        // Прервано до первой точки: показывать нечего, прежняя кривая остаётся
        if !complete && columns.0.iter().all(Vec::is_empty) {
            return Outcome::Cancelled(None);
        }
        notes.extend(self.compat_note());
        let indicators = if items.is_empty() {
            Vec::new()
        } else {
            vec![IndicatorGroup { subject: self.subject(), cycle: None, items }]
        };
        let meta = StudyResult {
            diagrams: vec![diagram],
            notes,
            indicators,
            subject: self.subject(),
            complete,
            ..StudyResult::default()
        };
        let result = Envelope { meta, columns: columns.0, blobs: Vec::new() };
        if complete { Outcome::Done(result) } else { Outcome::Cancelled(Some(result)) }
    }
}

/// Диаграмма и всё, что к ней.
struct Parts {
    diagram: Diagram,
    columns: Columns,
    notes: Vec<Problem>,
    items: Vec<Indicator>,
    complete: bool,
}

/// Верх диапазона панели «Показатели», рад/с. М-K-004.
const TOP: f64 = 1e4;

// ------------------------------------------------------------------ точки

/// Величина точки и почему она сомнительна.
type Reading = (Result<f64, Flaw>, Option<PointCode>);

fn doubt(reading: &Reading) -> Option<Doubt> {
    match reading {
        (Err(flaw), _) => Some(Doubt::Empty(code(*flaw))),
        (Ok(_), Some(code)) => Some(Doubt::Shaky(*code)),
        (Ok(_), None) => None,
    }
}

/// Столбец величины и его особые участки.
fn column(readings: &[Reading]) -> (Vec<f64>, Vec<PointRun>) {
    let values = readings.iter().map(|r| r.0.unwrap_or(f64::NAN)).collect();
    (values, runs(readings.iter().map(doubt)))
}

fn shaky(trust: Trust, code: PointCode) -> Option<PointCode> {
    (trust == Trust::Unreliable).then_some(code)
}

fn level_of(p: &BodePoint) -> Reading {
    (p.level, shaky(p.trust, PointCode::ModulusUnreliable))
}

fn phase_of(p: &BodePoint) -> Reading {
    (p.phase.degrees, shaky(p.phase.trust, PointCode::PhaseUnreliable))
}

/// Сетка вместе с частотами, которым нужна своя точка: события и полюсы.
fn with_nodes(mut grid: Vec<f64>, more: impl IntoIterator<Item = f64>) -> Vec<f64> {
    let (Some(&from), Some(&to)) = (grid.first(), grid.last()) else { return grid };
    grid.extend(more.into_iter().filter(|w| (from..=to).contains(w)));
    grid.sort_by(f64::total_cmp);
    grid.dedup();
    grid
}

/// Узлы вокруг максимума: пик у границы устойчивости уже шага сетки, и без них
/// он вышел бы треугольником.
fn around(omega: f64) -> impl Iterator<Item = f64> {
    let share = move |k: i32| omega * pow(2.0, -0.25 * f64::from(k));
    (8..56).flat_map(move |k| [omega - share(k), omega + share(k)])
}

fn axis_nodes(phase: &Phase<'_>) -> Vec<f64> {
    phase.axis_points().iter().map(|p| p.omega).collect()
}

/// lg ω от −3 до 3, `n` интервалов. М-K-030, М-K-070.
fn window(n: u32) -> Vec<f64> {
    (0..=n).map(|i| exp10(-3.0 + 6.0 * f64::from(i) / f64::from(n))).collect()
}

/// Скачок фазы между соседними точками, при котором линия не проводится: треть
/// поля в 450°. FR-FRQ-014, М-E-007.
const STEEP: f64 = 150.0;

/// Линия фазы. С запаздыванием фаза может уйти между точками сетки на пол-оборота
/// и больше: там линия рвётся. Без запаздывания большой скачок бывает только у
/// резонанса, и рвать его незачем: полюсы на оси — отдельные узлы.
struct PhaseLine {
    omega: Vec<f64>,
    degrees: Vec<f64>,
    runs: Vec<PointRun>,
    /// С этой частоты сетка редка для фазы.
    steep: Option<f64>,
}

fn phase_line(omega: &[f64], readings: &[Reading], delayed: bool) -> PhaseLine {
    let mut line = PhaseLine {
        omega: Vec::with_capacity(omega.len()),
        degrees: Vec::with_capacity(omega.len()),
        runs: Vec::new(),
        steep: None,
    };
    let mut doubts = Vec::with_capacity(omega.len());
    let mut last: Option<f64> = None;
    for (&w, reading) in omega.iter().zip(readings) {
        let now = reading.0.ok();
        if let (true, Some(a), Some(b)) = (delayed, last, now)
            && (a - b).abs() >= STEEP
        {
            line.steep = line.steep.or(line.omega.last().copied());
            line.omega.push(w);
            line.degrees.push(f64::NAN);
            doubts.push(Some(Doubt::Empty(PointCode::Gap)));
        }
        line.omega.push(w);
        line.degrees.push(now.unwrap_or(f64::NAN));
        doubts.push(doubt(reading));
        last = now;
    }
    line.runs = runs(doubts);
    line
}

/// Клеток по 90° в поле фазы: FR-GRF-015, FR-FRQ-016.
const PHASE_FIELD: f64 = 450.0;

/// Исходное поле фазы и замечание, если в него вошло не всё. Вся фаза, когда она
/// помещается в пять клеток, иначе пять клеток от её верха, то есть обычно
/// −450…0°; `turn` — уровень критической частоты: он обязан быть виден.
fn phase_field(full: diagram::Range, turn: Option<f64>) -> (diagram::Range, Option<Problem>) {
    if full.to - full.from <= PHASE_FIELD {
        return (full, None);
    }
    let top = ((full.to / 90.0).ceil() * 90.0).min(180.0);
    let seen = |t: &f64| (top - PHASE_FIELD..=top).contains(t);
    let top = turn.filter(|t| !seen(t)).map_or(top, |t| t + 270.0);
    let field = diagram::Range { from: top - PHASE_FIELD, to: top };
    let text = |x: f64| super::plot::number_text(x, 5);
    let note = Problem::note(ReasonCode::PhaseClipped)
        .text("from", text(full.from))
        .text("to", text(full.to));
    (field, Some(note))
}

/// Крайние конечные значения столбца.
fn extent(values: &[f64]) -> diagram::Range {
    let finite = values.iter().copied().filter(|v| v.is_finite());
    let (from, to) =
        finite.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    diagram::Range { from, to }
}

/// Поле фазы на готовой диаграмме ЛАЧХ: вторая ось y.
fn clip_phase(
    home: &mut Viewport,
    curves: &[diagram::Curve],
    c: &Columns,
    turn: Option<f64>,
) -> Option<Problem> {
    let full = extent(c.get(curves[1].y));
    let (field, note) = phase_field(full, turn);
    if note.is_some() {
        home.y[1] = field;
    }
    note
}

/// События, которых в окне частот нет: в панели они есть, и это сказано.
fn outside(events: &[(&str, f64)], inside: impl Fn(f64) -> bool) -> Vec<Problem> {
    let note = |&(name, omega): &(&str, f64)| {
        Problem::note(ReasonCode::EventOutside).text("name", name).text("omega", omega_text(omega))
    };
    events.iter().filter(|e| !inside(e.1)).map(note).collect()
}

fn steep_note(steep: Option<f64>) -> Option<Problem> {
    steep.map(|w| Problem::note(ReasonCode::PhaseTooFast).text("from", omega_text(w)))
}

fn is_delayed(response: &Response) -> bool {
    !response.is_rational() || response.delay().to_f64() != 0.0
}

// ------------------------------------------------------------------- поиск

/// Участки, где поиск ничего не утверждает, — словами. ОМ-E-6.
fn search_notes<T>(search: &Search<T>) -> Vec<Problem> {
    let reason = |cause| match cause {
        Cause::Unresolved => ReasonCode::SearchIncomplete,
        Cause::Untrusted => ReasonCode::SearchUntrusted,
    };
    let mut notes: Vec<_> =
        search.gaps.iter().take(3).map(|g| span(reason(g.cause), g.from, g.to)).collect();
    if let Found::Interval { from, to } = search.found {
        notes.push(span(ReasonCode::SearchInterval, from, to));
    }
    notes
}

/// Почему события нет. Утверждать «нет» можно, только если поиск полный.
fn why_none<T>(search: &Search<T>, plain: ReasonCode) -> Problem {
    if let Found::Interval { from, to } = search.found {
        return span(ReasonCode::SearchInterval, from, to);
    }
    let absence = if let Found::None(a) = search.found { a } else { Absence::NotFound };
    if absence == Absence::NotFound
        && let Some(problem) = search_notes(search).into_iter().next()
    {
        return problem;
    }
    Problem::note(match absence {
        Absence::NotFound => plain,
        Absence::BelowUnity => ReasonCode::BelowUnity,
        Absence::AboveUnity => ReasonCode::AboveUnity,
        Absence::OnlyInJump => ReasonCode::OnlyInJump,
        Absence::Untrusted => ReasonCode::Untrusted,
        Absence::ZeroAtOrigin => ReasonCode::ZeroAtOrigin,
        Absence::PoleAtOrigin => ReasonCode::PoleAtOrigin,
        Absence::Unbounded => ReasonCode::Unbounded,
    })
}

/// Запасы разомкнутой системы. FR-QLT-003.
struct Reserve {
    cut: Option<Cut>,
    critical: Option<Critical>,
    items: Vec<Indicator>,
    notes: Vec<Problem>,
}

impl Reserve {
    /// `place` — где событие стоит на диаграмме окна.
    fn find(
        task: &Task<'_>,
        phase: &Phase<'_>,
        place: impl Fn(f64) -> Option<PlotPlace>,
    ) -> Result<Self, Problem> {
        use IndicatorId as I;
        let found = margins(phase, Range::PANEL, task.cancel).map_err(from_core)?;
        let mut notes = search_notes(&found.cut);
        say(&mut notes, search_notes(&found.critical));
        let mut items = Vec::new();
        let cut = found.cut.value().copied();
        if let Some(c) = &cut {
            let at = place(c.omega);
            items.push(Indicator { at, ..item(I::GainCrossover, five(c.omega, Unit::RadPerS)) });
            items.push(match c.phase_margin() {
                Ok(margin) => item(I::PhaseMargin, Value::fixed(margin, Unit::Deg, 1)),
                Err(_) => missing(I::PhaseMargin, ReasonCode::NotDefined),
            });
            if c.phase.trust == Trust::Unreliable {
                // Число выводится с пометкой (М-E-011)
                let doubt = span(ReasonCode::PhaseDoubtful, c.omega, c.omega);
                items[1].reason = Some(doubt.clone());
                say(&mut notes, [doubt]);
            }
        } else {
            let why = why_none(&found.cut, ReasonCode::NoGainCrossover);
            items.extend([I::GainCrossover, I::PhaseMargin].map(|id| absent(id, why.clone())));
        }
        let critical = found.critical.value().copied();
        if let Some(c) = &critical {
            let at = place(c.omega);
            items.push(Indicator { at, ..item(I::PhaseCrossover, five(c.omega, Unit::RadPerS)) });
            items.push(item(I::GainMargin, Value::fixed(c.gain_margin(), Unit::DB, 1)));
            if c.trust == Trust::Unreliable {
                let doubt = span(ReasonCode::ModulusDoubtful, c.omega, c.omega);
                items[3].reason = Some(doubt.clone());
                say(&mut notes, [doubt]);
            }
        } else {
            let why = why_none(&found.critical, ReasonCode::NoPhaseCrossover);
            items.extend([I::PhaseCrossover, I::GainMargin].map(|id| absent(id, why.clone())));
        }
        Ok(Self { cut, critical, items, notes })
    }

    fn omegas(&self) -> Vec<f64> {
        self.events().iter().map(|e| e.1).collect()
    }

    /// События с именами для замечаний.
    fn events(&self) -> Vec<(&'static str, f64)> {
        let cut = self.cut.iter().map(|c| ("cut", c.omega));
        cut.chain(self.critical.iter().map(|c| ("critical", c.omega))).collect()
    }

    /// Те же события отметками; `place` — координаты на кривой `on`.
    fn marks(&self, on: &str, place: impl Fn(f64) -> Option<(f64, f64)>) -> Vec<Mark> {
        let cut = self.cut.iter().map(|c| (MarkKind::GainCrossover, c.omega));
        let critical = self.critical.iter().map(|c| (MarkKind::PhaseCrossover, c.omega));
        cut.chain(critical)
            .filter_map(|(kind, omega)| Some(omega_mark(kind, omega, place(omega)?, on)))
            .collect()
    }
}

/// Показатели АЧХ замкнутой системы. FR-QLT-004.
struct Hump {
    peak: Option<Peak>,
    band: Option<f64>,
    items: Vec<Indicator>,
    notes: Vec<Problem>,
}

impl Hump {
    /// `place` — где точка частоты стоит на диаграмме окна.
    fn find(
        task: &Task<'_>,
        response: &Response,
        level: bool,
        place: impl Fn(f64) -> Option<PlotPlace>,
    ) -> Result<Self, Problem> {
        use IndicatorId as I;
        let limit = response.limit_at_zero().map_err(from_core)?;
        let top = peak(response, TOP, task.cancel).map_err(from_core)?;
        let fall = bandwidth(response, TOP, task.cancel).map_err(from_core)?;
        let mut notes = search_notes(&top);
        say(&mut notes, search_notes(&fall));
        let mut items = vec![match limit {
            Limit::Finite(v) => item(I::ZeroGain, five(v.abs(), Unit::None)),
            Limit::Zero => item(I::ZeroGain, five(0.0, Unit::None)),
            Limit::Infinite => missing(I::ZeroGain, ReasonCode::PoleAtOrigin),
        }];
        if let Some(p) = top.value() {
            let at = place(p.omega);
            // Есть непроверенный участок: больший модуль мог остаться там
            let doubt = (!top.is_complete()).then(|| why_none(&top, ReasonCode::NotDefined));
            let reason = doubt.clone();
            items.push(Indicator { at, reason, ..item(I::PeakModulus, five(p.value, Unit::None)) });
            if level {
                items.push(item(I::PeakLevel, five(20.0 * log10(p.value), Unit::DB)));
            }
            items.push(match (p.ratio, &doubt) {
                // Глобальность не доказана: M за показатель не выдаётся
                (_, Some(doubt)) => absent(I::ResonancePeak, doubt.clone()),
                (Some(ratio), None) => item(I::ResonancePeak, five(ratio, Unit::None)),
                (None, None) => missing(I::ResonancePeak, ReasonCode::ZeroAtOrigin),
            });
            items.push(match (p.place, doubt) {
                // И «резонанса нет» тоже не сказать
                (_, Some(doubt)) => absent(I::ResonanceFrequency, doubt),
                (PeakPlace::Inside, None) => {
                    let at = place(p.omega);
                    let value = five(p.omega, Unit::RadPerS);
                    Indicator { at, ..item(I::ResonanceFrequency, value) }
                }
                (PeakPlace::Origin, None) => {
                    missing(I::ResonanceFrequency, ReasonCode::NoResonance)
                }
                (PeakPlace::Edge, None) => missing(I::ResonanceFrequency, ReasonCode::PeakAtEdge),
            });
            if p.trust == Trust::Unreliable {
                say(&mut notes, [span(ReasonCode::ModulusDoubtful, p.omega, p.omega)]);
            }
        } else {
            let why = why_none(&top, ReasonCode::NotDefined);
            let all = [I::PeakModulus, I::ResonancePeak, I::ResonanceFrequency];
            items.extend(all.map(|id| absent(id, why.clone())));
        }
        items.push(if let Some(&w) = fall.value() {
            Indicator { at: place(w), ..item(I::Bandwidth, five(w, Unit::RadPerS)) }
        } else {
            absent(I::Bandwidth, why_none(&fall, ReasonCode::NoBandwidth))
        });
        let peak = top.value().copied().filter(|p| p.place == PeakPlace::Inside);
        Ok(Self { peak, band: fall.value().copied(), items, notes })
    }

    fn omegas(&self) -> Vec<f64> {
        self.events().iter().map(|e| e.1).collect()
    }

    fn events(&self) -> Vec<(&'static str, f64)> {
        let peak = self.peak.iter().map(|p| ("peak", p.omega));
        peak.chain(self.band.map(|w| ("band", w))).collect()
    }

    /// Свои точки кривой: события и подробности пика.
    fn nodes(&self) -> Vec<f64> {
        let near = self.peak.iter().flat_map(|p| around(p.omega));
        self.omegas().into_iter().chain(near).collect()
    }

    fn marks(&self, on: &str, place: impl Fn(f64) -> Option<(f64, f64)>) -> Vec<Mark> {
        let peak = self.peak.iter().map(|p| (MarkKind::Resonance, p.omega));
        let band = self.band.iter().map(|&w| (MarkKind::Bandwidth, w));
        peak.chain(band)
            .filter_map(|(kind, omega)| Some(omega_mark(kind, omega, place(omega)?, on)))
            .collect()
    }
}

// ---------------------------------------------------------------- Найквист

/// Точек по стороне поля для шага кривой: отрезок ломаной — около 1/500 поля, и
/// увеличенный в несколько раз рисунок остаётся гладким.
const PIXELS: f64 = 500.0;

/// Начальное поле: [−3; 2] × [−2; 3], расширенное до проб. М-E-007, п. 4.
fn field(probes: &[(f64, f64)]) -> Viewport {
    let (mut x, mut y) = ((-3.0, 2.0), (-2.0, 3.0));
    for &(u, v) in probes.iter().filter(|(u, v)| u.abs() < 10.0 && v.abs() < 10.0) {
        x = (f64::min(x.0, 1.05 * u), f64::max(x.1, 1.05 * u));
        y = (f64::min(y.0, 1.05 * v), f64::max(y.1, 1.05 * v));
    }
    let range = |(from, to)| diagram::Range { from, to };
    Viewport { x: range(x), y: vec![range(y)] }
}

/// Отметка заданной частоты: знаков после точки — 4, 3 или 2. FR-FRQ-013.
fn frequency_mark(omega: f64, at: (f64, f64), on: &str) -> Mark {
    let digits = match omega {
        w if w < 1.0 => 4,
        w if w < 10.0 => 3,
        _ => 2,
    };
    let value = Value::fixed(omega, Unit::RadPerS, digits);
    Mark {
        value: Some(MarkValue { quantity: Quantity::Omega, value }),
        curve: Some(on.into()),
        ..mark(MarkKind::Frequency, at.0, at.1)
    }
}

fn mark_omegas(marks: Option<&StepGrid>) -> Result<Vec<f64>, Problem> {
    let Some(g) = marks else { return Ok(Vec::new()) };
    let read = |t: &String| grid_number(t);
    let (from, to, step) = (read(&g.from)?, read(&g.to)?, read(&g.step)?);
    mark_series(from.exact(), to.exact(), step.exact()).map_err(from_core)
}

/// Критерий Найквиста и кривая Попова. FR-FRQ-007…013.
pub(super) fn nyquist(
    task: &Task<'_>,
    open: OpenAt,
    marks: Option<&StepGrid>,
    popov: bool,
) -> Answer {
    let response = task.response(Channel::Open(open.into()))?;
    let phase = task.phase(&response, TOP)?;
    let wanted = mark_omegas(marks)?;
    let step = grid_number(&task.step)?.to_f64();
    let point = |w: f64, popov: bool| {
        let p = response.at(w).ok()?;
        let z = if popov { p.popov() } else { p.nyquist() }.ok()?;
        Some((z.re, z.im))
    };
    let probes = if wanted.is_empty() {
        (-4..=4).filter_map(|x| point(exp10(f64::from(x)), false)).collect()
    } else {
        wanted.iter().filter_map(|&w| point(w, false)).collect::<Vec<_>>()
    };
    let home = field(&probes);
    let place = |w| {
        let (x, y) = point(w, false)?;
        Some(PlotPlace { diagram: DiagramKind::Nyquist, x, y })
    };
    let reserve = Reserve::find(task, &phase, place)?;
    let spread = |r: diagram::Range| (r.from, r.to);
    let (x, y) = (spread(home.x), spread(home.y[0]));
    let screen = Field { x, y, pixel: ((x.1 - x.0) / PIXELS, (y.1 - y.0) / PIXELS) };
    // Частоты событий — тоже узлы: курсор встаёт точно на них
    let mut nodes = phase.axis_points();
    nodes.extend(reserve.omegas().iter().map(|&omega| AxisPoint { omega, zeros: 0, poles: 0 }));

    let mut c = Columns::default();
    let (mut curves, mut dots, mut notes) = (Vec::new(), Vec::new(), Vec::new());
    let mut complete = true;
    for (id, role, popov) in
        [("nyquist", CurveRole::Main, false), ("popov", CurveRole::Second, true)]
            .into_iter()
            .filter(|(_, _, own)| popov || !own)
    {
        let built = hodograph(&response, popov, step, &screen, &wanted, &nodes, task.cancel)
            .map_err(from_core)?;
        complete &= built.complete;
        if let Some(from) = built.truncated {
            say(&mut notes, [Problem::note(ReasonCode::CurveCut).text("from", omega_text(from))]);
        }
        for p in built.points.iter().filter(|p| p.mark.is_some()) {
            match p.at {
                Ok(z) => dots.push(frequency_mark(p.omega, (z.re, z.im), id)),
                Err(_) => say(&mut notes, [span(ReasonCode::MarkSkipped, p.omega, p.omega)]),
            }
        }
        let line = path(&built);
        // Разрыв линии за полем — не особенность системы: о нём не говорится
        let named: Vec<_> =
            line.runs.iter().copied().filter(|r| r.code != PointCode::Gap).collect();
        say(&mut notes, run_notes(&line.omega, &named));
        let param = Param { quantity: Quantity::Omega, col: c.add(line.omega) };
        let (x, y) = (c.add(line.x), c.add(line.y));
        let own = curve(id, role, x, y);
        let subject = task.subject();
        curves.push(diagram::Curve { param: Some(param), runs: line.runs, subject, ..own });
    }
    let mut diagram = complex_plane(DiagramKind::Nyquist, curves, home);
    diagram.guides = vec![Guide::CriticalPoint, Guide::UnitCircle];
    if let Some(phase) = reserve.cut.as_ref().and_then(|c| c.phase.degrees.ok()) {
        diagram.guides.push(Guide::MarginArc { phase });
    }
    diagram.marks = reserve.marks("nyquist", |w| point(w, false));
    diagram.marks.append(&mut dots);
    say(&mut notes, reserve.notes);
    Ok(task.answer(Parts { diagram, columns: c, notes, items: reserve.items, complete }))
}

struct PlanePath {
    omega: Vec<f64>,
    x: Vec<f64>,
    y: Vec<f64>,
    runs: Vec<PointRun>,
}

fn path(built: &Nyquist) -> PlanePath {
    let n = built.points.len();
    let mut line =
        PlanePath { omega: Vec::with_capacity(n), x: Vec::new(), y: Vec::new(), runs: Vec::new() };
    let mut doubts = Vec::with_capacity(n);
    let mut last = false;
    for p in &built.points {
        let here = p.at.is_ok();
        if last && here && !p.joined {
            line.omega.push(p.omega);
            line.x.push(f64::NAN);
            line.y.push(f64::NAN);
            doubts.push(Some(Doubt::Empty(PointCode::Gap)));
        }
        line.omega.push(p.omega);
        line.x.push(p.at.map_or(f64::NAN, |z| z.re));
        line.y.push(p.at.map_or(f64::NAN, |z| z.im));
        doubts.push(match p.at {
            Err(flaw) => Some(Doubt::Empty(code(flaw))),
            Ok(_) => shaky(p.trust, PointCode::PhaseUnreliable).map(Doubt::Shaky),
        });
        last = here;
    }
    line.runs = runs(doubts);
    line
}

// -------------------------------------------------------------------- ЛАЧХ

/// Сдвиг s по декадам запроса. FR-FRQ-014.
fn shift_of(d: Decades) -> Result<i32, Problem> {
    let known = (1..=3).contains(&d.to) && d.from == d.to - 4;
    if known { Ok(d.to) } else { Err(Problem::bad_request()) }
}

/// «Авто»: окно, где видны частоты событий; иначе — исходное, s = 2.
fn best_shift(omegas: &[f64]) -> i32 {
    let seen = |s: i32| {
        let (from, to) = (exp10(f64::from(s - 4)), exp10(f64::from(s)));
        omegas.iter().filter(|w| (from..=to).contains(*w)).count()
    };
    let better = |best: i32, s: i32| if seen(s) > seen(best) { s } else { best };
    [1, 3].into_iter().fold(2, better)
}

/// Оси ЛАЧХ и ЛФЧХ: уровень слева, фаза справа.
fn bode_axes() -> (Axis, Vec<Axis>) {
    let level = axis(Quantity::Decibel, Unit::DB);
    (omega_axis(true), vec![level, axis(Quantity::Phase, Unit::Deg)])
}

/// Две кривые одного канала и замечания к ним.
struct Pair {
    curves: Vec<diagram::Curve>,
    notes: Vec<Problem>,
    complete: bool,
}

/// L и φ на сетке `grid`; `turn` — поправка фазы, градусы.
fn pair(
    task: &Task<'_>,
    phase: &Phase<'_>,
    delayed: bool,
    grid: &[f64],
    names: [&str; 2],
    turn: impl Fn(&[Reading]) -> f64,
    c: &mut Columns,
) -> Result<Pair, Problem> {
    let built = levels(phase, grid, task.cancel).map_err(from_core)?;
    let omega: Vec<f64> = built.points.iter().map(|p| p.omega).collect();
    let mut degrees: Vec<Reading> = built.points.iter().map(phase_of).collect();
    let turn = turn(&degrees);
    for reading in &mut degrees {
        reading.0 = reading.0.map(|d| d + turn);
    }
    let (level, level_runs) = column(&built.points.iter().map(level_of).collect::<Vec<_>>());
    let line = phase_line(&omega, &degrees, delayed);
    let mut notes = run_notes(&omega, &level_runs);
    let named: Vec<_> = line.runs.iter().copied().filter(|r| r.code != PointCode::Gap).collect();
    say(&mut notes, run_notes(&line.omega, &named));
    say(&mut notes, steep_note(line.steep));
    let w = c.add(omega);
    let own = if line.steep.is_some() { c.add(line.omega) } else { w };
    let subject = task.subject();
    let first = curve(names[0], CurveRole::Main, w, c.add(level));
    let second = curve(names[1], CurveRole::Second, own, c.add(line.degrees));
    let curves = vec![
        diagram::Curve { runs: level_runs, subject: subject.clone(), ..first },
        diagram::Curve { runs: line.runs, axis: 1, subject, ..second },
    ];
    Ok(Pair { curves, notes, complete: built.complete })
}

/// ЛАЧХ и ЛФЧХ разомкнутой системы. FR-FRQ-014…016.
pub(super) fn bode(task: &Task<'_>, open: OpenAt, decades: Option<Decades>) -> Answer {
    let response = task.response(Channel::Open(open.into()))?;
    let phase = task.phase(&response, TOP)?;
    let level = |w: f64| response.at(w).ok()?.level().ok();
    let place = |x| Some(PlotPlace { diagram: DiagramKind::Bode, x, y: level(x)? });
    let mut reserve = Reserve::find(task, &phase, place)?;
    let shift = match decades {
        Some(d) => shift_of(d)?,
        None => best_shift(&reserve.omegas()),
    };
    let grid = bode_grid(shift).map_err(from_core)?;
    let (from, to) = (grid[0], grid[grid.len() - 1]);
    let grid = with_nodes(grid, axis_nodes(&phase).into_iter().chain(reserve.omegas()));
    let mut c = Columns::default();
    let names = ["openL", "openPhase"];
    let built = pair(task, &phase, is_delayed(&response), &grid, names, |_| 0.0, &mut c)?;
    let mut home = fitted(&built.curves, &c, 2, Scale::Log10);
    home.x = diagram::Range { from, to };
    // Уровень события — по опоре ЛФЧХ, а не панели
    let turn = reserve.critical.as_ref().map(|c| c.turn - phase.panel_shift());
    let clipped = clip_phase(&mut home, &built.curves, &c, turn);
    let (x, y) = bode_axes();
    // Событие за краем окна отметки не получает, но в панели оно есть
    let inside = |w: f64| (from..=to).contains(&w);
    let degrees = |w: f64| phase.at(&response.at(w).ok()?).degrees.ok();
    let mut marks = reserve.marks(names[0], |w| Some((w, level(w).filter(|_| inside(w))?)));
    let below = reserve.marks(names[1], |w| Some((w, degrees(w).filter(|_| inside(w))?)));
    marks.extend(below.into_iter().map(|m| Mark { axis: 1, ..m }));
    for i in &mut reserve.items {
        i.at = i.at.filter(|p| inside(p.x));
    }
    let diagram = Diagram {
        kind: DiagramKind::Bode,
        frame: Frame::Plain,
        x,
        y,
        curves: built.curves,
        marks,
        guides: vec![Guide::Level { axis: 0, y: 0.0 }, Guide::Level { axis: 1, y: -180.0 }],
        home,
        zoom: Zoom::Levels,
    };
    let mut notes = outside(&reserve.events(), inside);
    notes.extend(clipped);
    say(&mut notes, built.notes);
    say(&mut notes, reserve.notes);
    let (items, complete) = (reserve.items, built.complete);
    Ok(task.answer(Parts { diagram, columns: c, notes, items, complete }))
}

/// ЛАЧХ и ЛФЧХ замкнутой системы. FR-ANL-010, М-K-070.
pub(super) fn closed_bode(task: &Task<'_>) -> Answer {
    /// Больше интервалов сетка не получает.
    const MOST: f64 = 40_000.0;
    let response = task.response(Channel::Closed)?;
    let phase = task.phase(&response, 1e3)?;
    let level = |w: f64| response.at(w).ok()?.level().ok();
    let kind = DiagramKind::ClosedBode;
    let place = |x| Some(PlotPlace { diagram: kind, x, y: level(x)? });
    let mut hump = Hump::find(task, &response, true, place)?;
    let delays = if task.mode == CalcMode::Main { task.delays()? } else { 0.0 };
    let need = (6.0 * core::f64::consts::LN_10 * 1000.0 * delays / 0.3).ceil();
    // число интервалов не больше 40 000: приведение точно
    let n = need.clamp(2400.0, MOST) as u32;
    let extra = axis_nodes(&phase).into_iter().chain(hump.nodes());
    let grid = with_nodes(window(n), extra);
    let mut c = Columns::default();
    // Начало фазы — главное значение, дальше — по непрерывности
    let turn = |all: &[Reading]| {
        let first = all.iter().find_map(|r| r.0.ok()).unwrap_or(0.0);
        -360.0 * ((first - 180.0) / 360.0).ceil()
    };
    let names = ["closedL", "closedPhase"];
    let built = pair(task, &phase, is_delayed(&response), &grid, names, turn, &mut c)?;
    let mut home = fitted(&built.curves, &c, 2, Scale::Log10);
    let (from, to) = (1e-3, 1e3);
    home.x = diagram::Range { from, to };
    let clipped = clip_phase(&mut home, &built.curves, &c, None);
    let (x, y) = bode_axes();
    let inside = |w: f64| (from..=to).contains(&w);
    let marks = hump.marks(names[0], |w| Some((w, level(w).filter(|_| inside(w))?)));
    for i in &mut hump.items {
        i.at = i.at.filter(|p| inside(p.x));
    }
    let mut notes = outside(&hump.events(), inside);
    notes.extend(clipped);
    say(&mut notes, built.notes);
    if need > MOST {
        notes.push(Problem::note(ReasonCode::GridTooCoarse));
    }
    say(&mut notes, hump.notes);
    let diagram = Diagram {
        kind,
        frame: Frame::Plain,
        x,
        y,
        curves: built.curves,
        marks,
        guides: vec![Guide::Level { axis: 0, y: 0.0 }],
        home,
        zoom: Zoom::Levels,
    };
    let (items, complete) = (hump.items, built.complete);
    Ok(task.answer(Parts { diagram, columns: c, notes, items, complete }))
}

impl Task<'_> {
    /// Σ|τ| звеньев, с.
    fn delays(&self) -> Result<f64, Problem> {
        Ok(self.model()?.links().iter().map(|link| link.delay().abs()).sum())
    }
}

// --------------------------------------------------------------------- АЧХ

/// Правый и верхний край области АЧХ (М-H-011).
const EDGE: f64 = 50.0;

fn modulus_of(p: &MagnitudePoint) -> Reading {
    (p.value, shaky(p.trust, PointCode::ModulusUnreliable))
}

/// АЧХ замкнутой системы. FR-FRQ-018.
pub(super) fn magnitude(task: &Task<'_>, log: bool) -> Answer {
    let response = task.response(Channel::Closed)?;
    let phase = task.phase(&response, if log { 100.0 } else { EDGE })?;
    let modulus = |w: f64| response.at(w).ok()?.modulus().ok();
    let kind = DiagramKind::Magnitude;
    let place = |x| Some(PlotPlace { diagram: kind, x, y: modulus(x)? });
    let mut hump = Hump::find(task, &response, false, place)?;
    let last = if log { 100.0 } else { EDGE };
    let mut grid = magnitude_grid(last).map_err(from_core)?;
    grid.retain(|&w| w <= last);
    if !log {
        // Линейная ось начинается в нуле: там — предел A(0)
        grid.insert(0, 0.0);
    }
    let grid = with_nodes(grid, axis_nodes(&phase).into_iter().chain(hump.nodes()));
    let built = moduli(&response, &grid, task.cancel).map_err(from_core)?;
    let omega: Vec<f64> = built.points.iter().map(|p| p.omega).collect();
    let (values, runs) = column(&built.points.iter().map(modulus_of).collect::<Vec<_>>());
    let mut notes = outside(&hump.events(), |w| w <= last);
    say(&mut notes, run_notes(&omega, &runs));
    say(&mut notes, core::mem::take(&mut hump.notes));
    // Исходное поле — 5 на 2,5; отметки в нём должны быть видны
    let right = hump.omegas().iter().fold(5.0, |m, w| f64::max(m, 1.2 * w)).min(EDGE);
    let high = |p: &Peak| 1.1 * p.value;
    let up = hump.peak.iter().map(high).chain(values.first().map(|v| 1.1 * v));
    let up = up.fold(2.5, f64::max).min(EDGE);
    let home = Viewport {
        x: if log {
            diagram::Range { from: 0.01, to: last }
        } else {
            diagram::Range { from: 0.0, to: right }
        },
        y: vec![diagram::Range { from: 0.0, to: up }],
    };
    let marks = hump.marks("magnitude", |w| Some((w, modulus(w).filter(|_| w <= last)?)));
    let mut c = Columns::default();
    let (x, y) = (c.add(omega), c.add(values));
    let own = curve("magnitude", CurveRole::Main, x, y);
    let diagram = Diagram {
        kind,
        frame: Frame::Plain,
        x: omega_axis(log),
        y: vec![axis(Quantity::Modulus, Unit::None)],
        curves: vec![diagram::Curve { runs, subject: task.subject(), ..own }],
        marks,
        guides: Vec::new(),
        home,
        zoom: Zoom::NonNegative,
    };
    let (items, complete) = (hump.items, built.complete);
    Ok(task.answer(Parts { diagram, columns: c, notes, items, complete }))
}

// --------------------------------------------------------- таблица частот

/// Таблица частот: срез и уровни ±180°. FR-FRQ-019…022.
pub(super) fn table(task: &Task<'_>, open: OpenAt) -> Answer {
    let response = task.response(Channel::Open(open.into()))?;
    let phase = task.phase(&response, TOP)?;
    let found = frequency_table(&phase, Range::TABLE, task.cancel).map_err(from_core)?;
    let mut notes = Vec::new();
    let mut rows = Vec::new();
    let number = |n: f64, unit| {
        let value = Value { unit, ..task.number(n) };
        Cell::Value { value, code: None, near: None }
    };
    let interval =
        |from: f64, to: f64| Cell::Empty { reason: span(ReasonCode::SearchInterval, from, to) };
    let varies = || Cell::Empty { reason: Problem::note(ReasonCode::NotDefined) };
    // Частоты нет, но участок не проверен: в клетке — его границы (FR-FRQ-022)
    let unsure =
        |notes: Vec<Problem>| notes.into_iter().next().map(|reason| Cell::Empty { reason });
    let row = |cells: [Cell; 3]| Row { cells: cells.into(), subject: Vec::new() };
    match &found.cut.found {
        Found::At(c) => {
            let degrees = match c.phase.degrees {
                Ok(d) => number(d, Unit::Deg),
                Err(_) => Cell::Empty { reason: Problem::note(ReasonCode::NotDefined) },
            };
            if c.phase.trust == Trust::Unreliable {
                say(&mut notes, [span(ReasonCode::PhaseDoubtful, c.omega, c.omega)]);
            }
            rows.push(row([number(c.omega, Unit::RadPerS), number(0.0, Unit::DB), degrees]));
        }
        Found::Interval { from, to } => {
            rows.push(row([interval(*from, *to), number(0.0, Unit::DB), varies()]));
        }
        Found::None(_) => {
            let cell = unsure(search_notes(&found.cut));
            rows.extend(cell.map(|c| row([c, number(0.0, Unit::DB), varies()])));
        }
    }
    say(&mut notes, search_notes(&found.cut));
    for (level, side) in [(180.0, &found.plus), (-180.0, &found.minus)] {
        match &side.found {
            Found::At(c) => {
                if c.trust == Trust::Unreliable {
                    say(&mut notes, [span(ReasonCode::ModulusDoubtful, c.omega, c.omega)]);
                }
                rows.push(row([
                    number(c.omega, Unit::RadPerS),
                    number(c.level, Unit::DB),
                    number(level, Unit::Deg),
                ]));
            }
            Found::Interval { from, to } => {
                rows.push(row([interval(*from, *to), varies(), number(level, Unit::Deg)]));
            }
            Found::None(_) => {
                let cell = unsure(search_notes(side));
                rows.extend(cell.map(|c| row([c, varies(), number(level, Unit::Deg)])));
            }
        }
        say(&mut notes, search_notes(side));
    }
    if found.is_empty() {
        notes.push(Problem::new(MsgCode::M017).severity(Severity::Info));
    }
    // Показатели панели — по своему диапазону, 10⁻⁴…10⁴
    let reserve = Reserve::find(task, &phase, |_| None)?;
    notes.extend(task.compat_note());
    let column = |quantity, unit| ColumnSpec { quantity, unit, value: None, subject: Vec::new() };
    let columns = vec![
        column(Quantity::Omega, Unit::RadPerS),
        column(Quantity::Decibel, Unit::DB),
        column(Quantity::Phase, Unit::Deg),
    ];
    let preamble = task.subject();
    let meta = StudyResult {
        tables: vec![Table { kind: TableKind::Frequencies, columns, rows, preamble }],
        indicators: vec![IndicatorGroup {
            subject: task.subject(),
            cycle: None,
            items: reserve.items,
        }],
        notes,
        ..StudyResult::default()
    };
    Ok(Outcome::Done(done(meta)))
}

// ----------------------------------------------------------------- Николс

/// Диаграмма Николса. FR-ANL-004, М-K-030…032.
pub(super) fn nichols(task: &Task<'_>, open: OpenAt) -> Answer {
    let response = task.response(Channel::Open(open.into()))?;
    let phase = task.phase(&response, TOP)?;
    // Опора фазы — та же, что у панели запасов
    let shift = phase.panel_shift();
    let point = |w: f64| {
        let p = response.at(w).ok()?;
        Some((phase.at(&p).degrees.ok()? + shift, p.level().ok()?))
    };
    let kind = DiagramKind::Nichols;
    let inside = |w: f64| (1e-3..=1e3).contains(&w);
    let place = |w| {
        let (x, y) = point(w).filter(|_| inside(w))?;
        Some(PlotPlace { diagram: kind, x, y })
    };
    let reserve = Reserve::find(task, &phase, place)?;
    let grid = with_nodes(window(1200), axis_nodes(&phase).into_iter().chain(reserve.omegas()));
    let built = levels(&phase, &grid, task.cancel).map_err(from_core)?;
    let omega: Vec<f64> = built.points.iter().map(|p| p.omega).collect();
    // Точка есть, только если есть и уровень, и фаза; сомнение — любое из двух
    let both = |p: &BodePoint| -> Reading {
        let ((level, a), (degrees, b)) = (level_of(p), phase_of(p));
        (level.and(degrees.map(|d| d + shift)), b.or(a))
    };
    let readings: Vec<Reading> = built.points.iter().map(both).collect();
    let line = phase_line(&omega, &readings, is_delayed(&response));
    let mut height = built.points.iter();
    // У вставленного разрыва уровня нет: точки сетки идут по порядку
    let level: Vec<f64> = line
        .runs_mask()
        .into_iter()
        .map(|gap| if gap { f64::NAN } else { next_level(&mut height) })
        .collect();
    let named: Vec<_> = line.runs.iter().copied().filter(|r| r.code != PointCode::Gap).collect();
    let mut notes = vec![Problem::note(ReasonCode::UnwrappedPhase)];
    say(&mut notes, run_notes(&line.omega, &named));
    say(&mut notes, steep_note(line.steep));
    let finite = line.degrees.iter().copied().filter(|d| d.is_finite());
    let (low, high) = finite.fold((-180.0, -180.0), |(a, b), d| (f64::min(a, d), f64::max(b, d)));
    let mut c = Columns::default();
    let param = Param { quantity: Quantity::Omega, col: c.add(line.omega) };
    let (x, y) = (c.add(line.degrees), c.add(level));
    let own = curve("nichols", CurveRole::Main, x, y);
    let subject = task.subject();
    let curves = vec![diagram::Curve { param: Some(param), runs: line.runs, subject, ..own }];
    let mut home = fitted(&curves, &c, 1, Scale::Linear);
    let turn = reserve.critical.as_ref().map(|c| c.turn);
    let (field, clipped) = phase_field(extent(c.get(x)), turn);
    if clipped.is_some() {
        // Уровень — только той части кривой, что попала в поле
        let part =
            c.get(x).iter().zip(c.get(y)).filter(|(d, _)| (field.from..=field.to).contains(*d));
        let level = extent(&part.map(|(_, l)| *l).collect::<Vec<_>>());
        let gap = 0.05 * (level.to - level.from);
        home.x = field;
        home.y[0] = diagram::Range { from: level.from - gap, to: level.to + gap };
    }
    notes.extend(clipped);
    say(&mut notes, outside(&reserve.events(), inside));
    home.x.from = home.x.from.min(-200.0);
    home.x.to = home.x.to.max(-160.0);
    home.y[0].from = home.y[0].from.min(-5.0);
    home.y[0].to = home.y[0].to.max(5.0);
    let mut guides = vec![Guide::Level { axis: 0, y: 0.0 }];
    // −180° + 360°k внутри размаха фазы; k = 0 — всегда. М-K-031
    let first = ((low + 180.0) / 360.0 - 1e-9).ceil() as i64;
    let last = ((high + 180.0) / 360.0 + 1e-9).floor() as i64;
    for k in first..=last {
        guides.push(Guide::CriticalLevel { phase: -180.0 + 360.0 * k as f64 });
    }
    let marks = reserve.marks("nichols", |w| point(w).filter(|_| inside(w)));
    say(&mut notes, reserve.notes);
    let diagram = Diagram {
        kind,
        frame: Frame::Plain,
        x: axis(Quantity::Phase, Unit::Deg),
        y: vec![axis(Quantity::Decibel, Unit::DB)],
        curves,
        marks,
        guides,
        home,
        zoom: Zoom::Free,
    };
    let (items, complete) = (reserve.items, built.complete);
    Ok(task.answer(Parts { diagram, columns: c, notes, items, complete }))
}

impl PhaseLine {
    /// Какие точки — вставленные разрывы.
    fn runs_mask(&self) -> Vec<bool> {
        let mut mask = vec![false; self.omega.len()];
        for r in self.runs.iter().filter(|r| r.code == PointCode::Gap) {
            mask[r.from as usize..=r.to as usize].fill(true);
        }
        mask
    }
}

fn next_level<'p>(points: &mut impl Iterator<Item = &'p BodePoint>) -> f64 {
    // Без фазы точки на диаграмме нет, даже если уровень известен
    let level = |p: &BodePoint| p.phase.degrees.and(p.level).unwrap_or(f64::NAN);
    points.next().map_or(f64::NAN, level)
}

// --------------------------------------------------------- чувствительность

/// Граница модулей корней многочлена (Фудзивара): дальше неё корней нет.
fn root_bound(p: &Bounded) -> Option<f64> {
    let c: Vec<f64> = p.reduce_degree().poly().coeffs().iter().map(|c| c.to_f64()).collect();
    let lead = c.first().copied().filter(|&a| a != 0.0)?;
    let part = |(k, a): (usize, &f64)| {
        if *a == 0.0 { 0.0 } else { pow((a / lead).abs(), 1.0 / (k as f64 + 1.0)) }
    };
    let bound = 2.0 * c[1..].iter().enumerate().map(part).fold(0.0, f64::max);
    bound.is_finite().then_some(bound)
}

/// До какой частоты искать максимум |S| и насколько |S| может быть больше
/// найденного дальше неё. У дроби с корнями не дальше ρ при ω ≥ cρ
/// |S| ≤ |S(∞)|·((c + 1)/(c − 1))ⁿ, n — число полюсов и нулей в паре.
/// `None` — доказать нельзя: запаздывание или размах коэффициентов.
fn horizon(response: &Response) -> Option<(f64, f64)> {
    const FAR: f64 = 1000.0;
    if is_delayed(response) {
        return None;
    }
    let (num, den) = response.ratio().ok()??;
    let (num, den) = (num.reduce_degree(), den.reduce_degree());
    let (n, d) = (num.degree(), den.degree());
    let radius = root_bound(&num)?.max(root_bound(&den)?);
    if n > d {
        return None;
    }
    let to = (FAR * radius).max(1e3);
    let head = |p: &Bounded| p.poly().coeffs()[0].to_f64();
    let limit = if n == d { (head(&num) / head(&den)).abs() } else { 0.0 };
    // |jω − z| ≤ ω(1 + 1/c), |jω − p| ≥ ω(1 − 1/c), ω ≥ 1
    let up = pow(1.0 + 1.0 / FAR, n as f64) / pow(1.0 - 1.0 / FAR, d as f64);
    let ratio = (head(&num) / head(&den)).abs();
    let beyond = if n == d { limit * up } else { ratio * up * pow(to, n as f64 - d as f64) };
    (to.is_finite() && beyond.is_finite()).then_some((to, beyond))
}

/// Функции чувствительности S и T. FR-ANL-011, М-K-072, М-K-073.
pub(super) fn sensitivity(task: &Task<'_>, open: OpenAt) -> Answer {
    use IndicatorId as I;
    let model = task.model()?;
    let opening: Opening = open.into();
    let both = match task.mode {
        CalcMode::Main => model.sensitivity(opening),
        CalcMode::Compat11 => model.sensitivity_pade(opening),
    };
    let both = both.map_err(|e| from_build(&e))?;
    let mut c = Columns::default();
    let (mut curves, mut marks) = (Vec::new(), Vec::new());
    let (mut items, mut notes) = (Vec::new(), Vec::new());
    let mut complete = true;
    let kind = DiagramKind::Sensitivity;
    let names = [
        (
            "sensitivity",
            CurveRole::Main,
            [I::SensitivityPeak, I::SensitivityLevel, I::SensitivityFrequency],
        ),
        (
            "complementary",
            CurveRole::Second,
            [I::ComplementaryPeak, I::ComplementaryLevel, I::ComplementaryFrequency],
        ),
    ];
    for (response, (id, role, [height, level, place])) in both.iter().zip(names) {
        let phase = task.phase(response, 1e3)?;
        let proof = horizon(response);
        let top = peak(response, proof.map_or(TOP, |p| p.0), task.cancel).map_err(from_core)?;
        say(&mut notes, search_notes(&top));
        let own = top.value().copied();
        let extra = own
            .iter()
            .filter(|p| p.place == PeakPlace::Inside)
            .flat_map(|p| around(p.omega).chain([p.omega]));
        let grid = with_nodes(window(2400), axis_nodes(&phase).into_iter().chain(extra));
        let built = levels(&phase, &grid, task.cancel).map_err(from_core)?;
        complete &= built.complete;
        let omega: Vec<f64> = built.points.iter().map(|p| p.omega).collect();
        let (values, runs) = column(&built.points.iter().map(level_of).collect::<Vec<_>>());
        say(&mut notes, run_notes(&omega, &runs));
        let (x, y) = (c.add(omega), c.add(values));
        let line = curve(id, role, x, y);
        curves.push(diagram::Curve { runs, subject: task.subject(), ..line });
        if let Some(p) = own {
            let shown = (1e-3..=1e3).contains(&p.omega);
            let at = (p.omega, 20.0 * log10(p.value));
            let spot = PlotPlace { diagram: kind, x: at.0, y: at.1 };
            items.push(Indicator {
                at: shown.then_some(spot),
                ..item(height, five(p.value, Unit::None))
            });
            items.push(item(level, five(at.1, Unit::DB)));
            items.push(match p.place {
                PeakPlace::Edge => missing(place, ReasonCode::PeakAtEdge),
                _ => item(place, five(p.omega, Unit::RadPerS)),
            });
            if shown && p.place == PeakPlace::Inside {
                marks.push(omega_mark(MarkKind::Resonance, p.omega, at, id));
            }
        } else {
            let why = why_none(&top, ReasonCode::NotDefined);
            items.extend([height, level, place].map(|i| absent(i, why.clone())));
        }
        let sure = |p: &Peak| {
            let beyond = proof.is_some_and(|(_, beyond)| beyond <= p.value);
            top.is_complete() && beyond && p.trust == Trust::Reliable
        };
        if own.as_ref().is_some_and(|p| !sure(p)) {
            // Полнота поиска — FR-ANL-011
            let to = omega_text(proof.map_or(TOP, |p| p.0));
            say(&mut notes, [Problem::note(ReasonCode::PeakSearchLimited).text("to", to)]);
        }
        if height == I::SensitivityPeak {
            items.extend(bounds(own.filter(sure).map(|p| p.value)));
        }
    }
    let mut home = fitted(&curves, &c, 1, Scale::Log10);
    home.x = diagram::Range { from: 1e-3, to: 1e3 };
    let diagram = Diagram {
        kind,
        frame: Frame::Plain,
        x: omega_axis(true),
        y: vec![axis(Quantity::Decibel, Unit::DB)],
        curves,
        marks,
        guides: vec![Guide::Level { axis: 0, y: 0.0 }],
        home,
        zoom: Zoom::None,
    };
    Ok(task.answer(Parts { diagram, columns: c, notes, items, complete }))
}

/// Нижние оценки запасов по Ms — только если максимум доказанно глобальный.
/// М-K-073.
fn bounds(proven: Option<f64>) -> [Indicator; 2] {
    let all = [IndicatorId::GainMarginBound, IndicatorId::PhaseMarginBound];
    match proven {
        None => all.map(|id| missing(id, ReasonCode::PeakNotProven)),
        // Ms ≤ 1: оценок формула не даёт
        Some(ms) if ms <= 1.0 => all.map(|id| missing(id, ReasonCode::NotDefined)),
        Some(ms) => {
            let half = 1.0 / (2.0 * ms);
            let angle = 2.0 * atan2(half, (1.0 - half * half).sqrt());
            let degrees = angle * 180.0 / core::f64::consts::PI;
            let level = 20.0 * log10(ms / (ms - 1.0));
            [
                item(all[0], Value::fixed(level, Unit::DB, 1)),
                item(all[1], Value::fixed(degrees, Unit::Deg, 1)),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_window_follows_the_events() {
        assert_eq!(best_shift(&[]), 2);
        assert_eq!(best_shift(&[1.0, 50.0]), 2);
        assert_eq!(best_shift(&[0.002, 1.0]), 1);
        assert_eq!(best_shift(&[2.0, 500.0]), 3);
        // Поровну — исходное окно
        assert_eq!(best_shift(&[0.05, 500.0]), 2);
        assert!(shift_of(Decades { from: -2, to: 2 }).is_ok_and(|s| s == 2));
        assert!(shift_of(Decades { from: 0, to: 4 }).is_err());
    }

    /// М-K-073.
    #[test]
    fn margin_bounds() {
        let [gain, phase] = bounds(Some(1.619_663_445_976));
        let value = |i: &Indicator| i.value.unwrap().n;
        assert!((value(&gain) - 8.345_378_058_652).abs() < 1e-10);
        assert!((value(&phase) - 35.962_543_792_988).abs() < 1e-10);
        assert!(bounds(None).iter().all(|i| i.value.is_none()));
    }

    /// Фаза с запаздыванием рвётся там, где сетка за ней не успевает.
    #[test]
    fn steep_phase_is_broken_only_with_delay() {
        let read = |d: f64| -> Reading { (Ok(d), None) };
        let all = [read(0.0), read(-10.0), read(-200.0), read(-210.0)];
        let omega = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(phase_line(&omega, &all, false).steep, None);
        let line = phase_line(&omega, &all, true);
        assert_eq!((line.steep, line.omega.len()), (Some(2.0), 5));
        assert_eq!(line.runs_mask(), [false, false, true, false, false]);
    }
}
