//! Описывающая функция и гармоническая линеаризация: автоколебания, их устойчивость,
//! сравнение с процессом, область по усилению и букве (FR-ANL-005, FR-ANL-006).
//! Считает `control::harmonic`.

use tay4_control::harmonic::{
    CycleDetails, DETAILED, HarmonicError, HarmonicModel, HarmonicReport, ZoneKind, describing,
    zones,
};
use tay4_control::{Letter, Mode, Position};
use tay4_core::Complex;
use tay4_core::freq::Channel;
use tay4_core::harmonic::{
    Cause, Cycle, CycleStability, Describing, Doubt, PlanePoint, Region, Stretch, Verdict,
    threshold_scale,
};
use tay4_core::math::exp10;

use super::plot::{Columns, axis, complex_plane, curve, fitted, mark, number_text, runs, say};
use super::plot::{Doubt as Flaw, omega_text};
use super::process;
use super::roots::{absent, five, item};
use super::routh::grid_number;
use super::{Task, done};
use crate::Envelope;
use crate::diagram::{
    Curve, CurveRole, Diagram, DiagramKind, Frame, Mark, MarkKind, MarkValue, Param, PointCode,
    Quantity, Range as PlotRange, Scale, Viewport, Zoom,
};
use crate::number::{Unit, Value};
use crate::problem::{MsgCode, Problem, ReasonCode, Severity, from_core};
use crate::reply::{
    Cell, CellCode, ColumnSpec, CycleKind, Indicator, IndicatorGroup, IndicatorId, PlotPlace, Row,
    StudyResult, Table, TableKind,
};
use crate::request::RegionBy;
use crate::system::from_build;

type Answer = Result<Envelope<StudyResult>, Problem>;

/// Отказ гармонической линеаризации словами контракта. MSG-034, MSG-035.
fn refusal(error: &HarmonicError) -> Problem {
    let no = |reason| Problem::new(MsgCode::M034).because(reason);
    match error {
        HarmonicError::Build(e) => from_build(e),
        HarmonicError::NotIncluded => {
            Problem::new(MsgCode::M035).because(ReasonCode::HarmonicNotIncluded)
        }
        HarmonicError::Undefined => {
            Problem::new(MsgCode::M035).because(ReasonCode::HarmonicUndefined)
        }
        HarmonicError::LetterInNonlinearity => no(ReasonCode::RegionLetterInLaw),
        HarmonicError::ShiftedMean => no(ReasonCode::HarmonicShifted),
        HarmonicError::Calc(e) => from_core(*e),
        _ => Problem::internal(),
    }
}

// ------------------------------------------------------------ описывающая функция

/// Узлов на оси амплитуд.
const NODES: u32 = 2000;

/// Правый край оси амплитуд: 1, 2 или 5 на степень десяти и не меньше пяти порогов.
/// Шаг сетки тогда круглый, и «N(3)» — узел, а не точка между узлами.
fn nice_end(scale: f64) -> f64 {
    let least = 5.0 * scale;
    let power = exp10(tay4_core::math::log10(least).floor());
    let ends = [1.0, 2.0, 5.0, 10.0].map(|k| k * power);
    ends.into_iter().find(|x| *x >= least * (1.0 - 1e-12)).unwrap_or(ends[3])
}

/// Наибольшее Re N(a): амплитуда и значение. `None` — внутри оси его нет: у насыщения
/// и зоны нечувствительности |N| больше всего на краю.
fn peak(law: &Describing, a: &[f64], re: &[f64]) -> Option<(f64, f64)> {
    let best = (0..re.len()).filter(|&k| re[k].is_finite()).max_by(|&i, &j| {
        // Из равных — первый: полка начинается с него
        re[i].total_cmp(&re[j]).then(j.cmp(&i))
    })?;
    let size = re[best];
    let first = re.iter().copied().find(|x| x.is_finite())?;
    let last = re.last().copied()?;
    // У полки последние знаки гуляют: выше края — значит заметно выше
    let above = |x: f64| size - x > 1e-9 * size.abs();
    if !above(first) || !above(last) || best == 0 || best + 1 >= a.len() {
        return None;
    }
    let value = |x: f64| law.at(x).map_or(f64::NEG_INFINITY, |n| n.re);
    let (mut low, mut high) = (a[best - 1], a[best + 1]);
    for _ in 0..80 {
        let (x, y) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
        if value(x) < value(y) { low = x } else { high = y }
    }
    let at = f64::midpoint(low, high);
    // У скачка N третьи доли сходятся к его краю: узел может быть выше
    if value(at) >= size { Some((at, value(at))) } else { Some((a[best], size)) }
}

/// N(a) закона N. Линейная часть не нужна. FR-ANL-005.
pub(super) fn describing_function(task: &Task<'_>) -> Answer {
    use IndicatorId as I;
    let law = describing(&task.variant, &task.values).map_err(|e| refusal(&e))?;
    let end = nice_end(threshold_scale(&law));
    let a: Vec<f64> = (1..=NODES).map(|k| end * f64::from(k) / f64::from(NODES)).collect();
    let n: Vec<Option<Complex>> = a.iter().map(|&a| law.at(a)).collect();
    // Ниже порога выход постоянен, и коэффициента нет
    let holes = runs(n.iter().map(|n| n.is_none().then_some(Flaw::Empty(PointCode::Gap))));
    let part =
        |f: fn(Complex) -> f64| -> Vec<f64> { n.iter().map(|n| n.map_or(f64::NAN, f)).collect() };
    let (re, im) = (part(|z| z.re), part(|z| z.im));
    let top = peak(&law, &a, &re);
    let mut c = Columns::default();
    let x = c.add(a.clone());
    let mut line = |id, role, y| Curve { runs: holes.clone(), ..curve(id, role, x, c.add(y)) };
    let curves = if law.is_real() {
        vec![line("describing", CurveRole::Main, re)]
    } else {
        vec![line("describingRe", CurveRole::Main, re), line("describingIm", CurveRole::Second, im)]
    };
    // У реле с нулевым порогом N у нуля бесконечен: область — по остальной оси
    let from = a.len() / 10;
    let shown: Vec<_> =
        curves.iter().map(|k| (&c.get(k.x)[from..], &c.get(k.y)[from..], 0)).collect();
    let mut home = crate::area::fit(&shown, 1, Scale::Linear, false, None);
    home.x = PlotRange { from: 0.0, to: end };
    let mut marks = Vec::new();
    let place = |(x, y)| PlotPlace { diagram: DiagramKind::DescribingFunction, x, y };
    let edge = |id| absent(id, Problem::note(ReasonCode::GainPeakAtEdge));
    let items = match top {
        Some((x, y)) => {
            let value = MarkValue { quantity: Quantity::Amplitude, value: five(x, Unit::None) };
            let on = curves[0].id.clone();
            marks.push(Mark { value: Some(value), curve: Some(on), ..mark(MarkKind::Peak, x, y) });
            let own =
                |id, v| Indicator { at: Some(place((x, y))), ..item(id, five(v, Unit::None)) };
            vec![own(I::GainPeak, y), own(I::GainPeakAmplitude, x)]
        }
        None => vec![edge(I::GainPeak), edge(I::GainPeakAmplitude)],
    };
    let diagram = Diagram {
        kind: DiagramKind::DescribingFunction,
        frame: Frame::Plain,
        x: axis(Quantity::Amplitude, Unit::None),
        y: vec![axis(Quantity::HarmonicGain, Unit::None)],
        curves,
        marks,
        guides: Vec::new(),
        home,
        zoom: Zoom::Free,
    };
    let meta = StudyResult {
        diagrams: vec![diagram],
        indicators: vec![IndicatorGroup { subject: Vec::new(), cycle: None, items }],
        ..StudyResult::default()
    };
    Ok(Envelope { columns: c.0, ..done(meta) })
}

// ---------------------------------------------------------------- автоколебания

/// Окно процесса, если его не задали: 0…50 с.
const WINDOW: &str = "50";

/// Во сколько раз амплитуда y больше, чем выхода N, на частоте ω: дальше по прямой
/// цепи стоят W, а при порядке N → R → W — ещё и R.
struct Path(Vec<Channel>);

impl Path {
    fn new(task: &Task<'_>) -> Result<Self, Problem> {
        let model = task.model()?;
        let [w, r, ..] = model.links();
        let first = task.variant.order() == Some(tay4_control::BlockOrder::NR);
        let links = if first { vec![w, r] } else { vec![w] };
        let all = links.into_iter().map(|tf| Channel::from_tf(tf).map_err(from_core));
        Ok(Self(all.collect::<Result<_, _>>()?))
    }

    /// Амплитуда y у решения. `None` — на этой частоте звено не считается.
    fn output(&self, cycle: &Cycle) -> Option<f64> {
        let size = |ch: &Channel| ch.at(cycle.omega).ok()?.modulus().ok();
        self.0
            .iter()
            .try_fold(cycle.gain.abs() * cycle.amplitude, |all, ch| Some(all * size(ch)?))
            .filter(|a| a.is_finite())
    }
}

const fn doubt_reason(doubt: Doubt) -> ReasonCode {
    match doubt {
        Doubt::UnstablePlant => ReasonCode::CycleUnstablePlant,
        Doubt::ShiftedMean => ReasonCode::HarmonicShifted,
        Doubt::OtherGrowingMode => ReasonCode::CycleOtherMode,
        Doubt::NoChange => ReasonCode::CycleNoChange,
        Doubt::NoCount => ReasonCode::CycleNoCount,
        Doubt::Crowded => ReasonCode::CycleCrowded,
    }
}

const fn kind_of(d: &CycleDetails) -> CycleKind {
    match &d.stability {
        Some(s) => match s.verdict {
            CycleStability::Stable => CycleKind::Stable,
            CycleStability::Unstable => CycleKind::Unstable,
            CycleStability::Undetermined => CycleKind::Undetermined,
        },
        None => CycleKind::Undetermined,
    }
}

/// Строка решения: амплитуды, частота, мера точности. М-K-043.
fn solution(d: &CycleDetails, output: Option<f64>) -> IndicatorGroup {
    use IndicatorId as I;
    let note = Problem::note;
    let at = d.place.map(|z| PlotPlace { diagram: DiagramKind::Harmonic, x: z.re, y: z.im });
    let doubt = d.stability.as_ref().and_then(|s| s.doubt).map(|w| note(doubt_reason(w)));
    let output = match output {
        Some(a) => item(I::CycleAmplitude, five(a, Unit::None)),
        None => absent(I::CycleAmplitude, note(ReasonCode::NotDefined)),
    };
    let measure = match d.filtering {
        Some(f) if f.distortion.is_finite() => {
            let value = Value::significant(100.0 * f.distortion, Unit::Percent, 2);
            let reason = if d.is_trusted() {
                None
            } else if f.is_trusted() {
                Some(note(ReasonCode::CycleMeasureUseless))
            } else {
                Some(note(ReasonCode::CycleApproximate))
            };
            Indicator { reason, ..item(I::CycleDistortion, value) }
        }
        Some(_) => absent(I::CycleDistortion, note(ReasonCode::Overflow)),
        None => absent(I::CycleDistortion, note(ReasonCode::NotDefined)),
    };
    let items = vec![
        Indicator { at, reason: doubt, ..item(I::CycleInput, five(d.cycle.amplitude, Unit::None)) },
        output,
        Indicator { at, ..item(I::CycleFrequency, five(d.cycle.omega, Unit::RadPerS)) },
        measure,
    ];
    IndicatorGroup { subject: Vec::new(), cycle: Some(kind_of(d)), items }
}

/// Неразобранные области, по замечанию на причину: охват и число участков.
fn unresolved(regions: &[Region]) -> Vec<Problem> {
    let bound = |x: f64| if x.is_finite() { number_text(x, 4) } else { "∞".into() };
    [
        (Cause::Unresolved, ReasonCode::CyclesTouch),
        (Cause::Threshold, ReasonCode::CyclesAtThreshold),
        (Cause::Continuum, ReasonCode::CyclesContinuum),
        (Cause::Budget, ReasonCode::CyclesBudget),
    ]
    .into_iter()
    .filter_map(|(cause, reason)| {
        let own: Vec<&Region> = regions.iter().filter(|r| r.cause == cause).collect();
        let hull = |f: fn(&Region) -> (f64, f64)| {
            own.iter().map(|r| f(r)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        };
        let (omega, a) = (hull(|r| r.omega)?, hull(|r| r.amplitude)?);
        let note = Problem::note(reason).count("count", own.len());
        let note = note.text("from", bound(omega.0)).text("to", bound(omega.1));
        Some(note.text("first", bound(a.0)).text("second", bound(a.1)))
    })
    .collect()
}

/// Вывод словами: есть, нет, не определено — и почему.
fn verdict_notes(report: &HarmonicReport) -> Vec<Problem> {
    let mut notes = Vec::new();
    match report.verdict() {
        Verdict::Absent => notes.push(Problem::note(ReasonCode::CyclesAbsent)),
        Verdict::Undetermined => notes.push(Problem::note(ReasonCode::CyclesUndetermined)),
        Verdict::Present if !report.cycles.is_complete() => {
            notes.push(Problem::note(ReasonCode::CyclesPartly));
        }
        Verdict::Present => {}
    }
    if report.shifted_mean {
        notes.push(Problem::note(ReasonCode::HarmonicShifted));
    }
    notes.extend(unresolved(&report.cycles.unresolved));
    let (from, to) = report.cycles.checked;
    if (from, to) != (0.0, f64::INFINITY) {
        let note = Problem::note(ReasonCode::CyclesChecked).text("from", omega_text(from));
        notes.push(note.text("to", if to.is_finite() { omega_text(to) } else { "∞".into() }));
    }
    let found = report.details.len();
    if found > DETAILED {
        let note = Problem::note(ReasonCode::CyclesMany).count("count", found);
        notes.push(note.count("shown", DETAILED));
    }
    notes
}

/// Кривая на плоскости: точек за кругом показа и разрывов нет.
fn plane(
    c: &mut Columns,
    (id, role): (&str, CurveRole),
    along: Quantity,
    points: &[PlanePoint],
    radius: f64,
) -> Curve {
    let inside: Vec<Option<Complex>> =
        points.iter().map(|p| p.z.filter(|z| z.abs() <= radius)).collect();
    let holes = runs(inside.iter().map(|z| z.is_none().then_some(Flaw::Empty(PointCode::Gap))));
    let part =
        |f: fn(Complex) -> f64| inside.iter().map(|z| z.map_or(f64::NAN, f)).collect::<Vec<_>>();
    let param = Param { quantity: along, col: c.add(points.iter().map(|p| p.parameter).collect()) };
    let (x, y) = (c.add(part(|z| z.re)), c.add(part(|z| z.im)));
    Curve { param: Some(param), runs: holes, ..curve(id, role, x, y) }
}

/// Область показа: у найденных решений — они и начало координат, иначе весь круг.
fn home(places: &[Complex], curves: &[Curve], c: &Columns) -> Viewport {
    let far = places.iter().map(|z| z.abs()).fold(0.0, f64::max);
    if far == 0.0 || !far.is_finite() {
        return fitted(curves, c, 1, Scale::Linear);
    }
    let hull = |f: fn(&Complex) -> f64, (before, after)| {
        let ends = places.iter().map(f).fold((0.0_f64, 0.0_f64), |(a, b), x| (a.min(x), b.max(x)));
        PlotRange { from: ends.0 - before * far, to: ends.1 + after * far }
    };
    // Решения — левее нуля: справа достаточно полоски
    Viewport { x: hull(|z| z.re, (0.3, 0.15)), y: vec![hull(|z| z.im, (0.4, 0.4))] }
}

/// Метод против процесса, в процентах от процесса: ближайшее по амплитуде решение,
/// сначала среди устойчивых. FR-ANL-006, UC-08.
fn compared(groups: &[IndicatorGroup], own: &[Indicator]) -> Option<Problem> {
    use IndicatorId as I;
    let value = |items: &[Indicator], id| {
        items.iter().find(|i| i.id == id).and_then(|i| i.value).map(|v| v.n)
    };
    let (a, omega) = (value(own, I::CycleAmplitude)?, value(own, I::CycleFrequency)?);
    let stable = groups.iter().any(|g| g.cycle == Some(CycleKind::Stable));
    let near = groups
        .iter()
        .filter(|g| !stable || g.cycle == Some(CycleKind::Stable))
        .filter_map(|g| {
            Some((value(&g.items, I::CycleAmplitude)?, value(&g.items, I::CycleFrequency)?))
        })
        .min_by(|x, y| (x.0 - a).abs().total_cmp(&(y.0 - a).abs()));
    let Some(near) = near else {
        // Вокруг середины колеблется реле с одной полярностью: метод такого не видит
        let shifted = if value(own, I::CycleMean).is_some() { "yes" } else { "no" };
        let note = Problem::note(ReasonCode::CycleOnlyProcess).text("shifted", shifted);
        return Some(note.severity(Severity::Warning));
    };
    let share = |x: f64, y: f64| number_text(100.0 * (x / y - 1.0), 2);
    let note = Problem::note(ReasonCode::CycleCompared);
    Some(note.text("amplitude", share(near.0, a)).text("omega", share(near.1, omega)))
}

/// Годограф, −1/N(a), решения и сравнение с процессом. FR-ANL-006.
pub(super) fn harmonic(task: &Task<'_>, to: Option<&str>) -> Answer {
    use IndicatorId as I;
    let mode = Mode::from(task.mode);
    let model = HarmonicModel::build(&task.variant, &task.values, mode, task.pade)
        .map_err(|e| refusal(&e))?;
    let report = model.report(task.cancel).map_err(|e| refusal(&e))?;
    let drawn = model.curves(&report);
    let shown = &report.details[..report.details.len().min(DETAILED)];

    let mut c = Columns::default();
    let curves = vec![
        plane(
            &mut c,
            ("nyquist", CurveRole::Main),
            Quantity::Omega,
            &drawn.hodograph,
            drawn.radius,
        ),
        plane(
            &mut c,
            ("harmonic", CurveRole::Second),
            Quantity::Amplitude,
            &drawn.gain,
            drawn.radius,
        ),
    ];
    let places: Vec<Complex> = shown.iter().filter_map(|d| d.place).collect();
    let home = home(&places, &curves, &c);
    let mut diagram = complex_plane(DiagramKind::Harmonic, curves, home);
    for d in shown {
        let Some(z) = d.place else { continue };
        let kind = match kind_of(d) {
            CycleKind::Stable => MarkKind::StableCycle,
            CycleKind::Unstable => MarkKind::UnstableCycle,
            _ => MarkKind::DoubtfulCycle,
        };
        let value = five(d.cycle.amplitude, Unit::None);
        diagram.marks.push(Mark {
            value: Some(MarkValue { quantity: Quantity::Amplitude, value }),
            curve: Some("harmonic".into()),
            ..mark(kind, z.re, z.im)
        });
    }

    let path = Path::new(task)?;
    let mut groups: Vec<_> = shown.iter().map(|d| solution(d, path.output(&d.cycle))).collect();
    let mut notes = verdict_notes(&report);
    // Почему устойчивость или точность под вопросом — один раз на причину
    for g in &groups {
        say(&mut notes, g.items.iter().filter_map(|i| i.reason.clone()));
    }
    if model.differs_from_process() {
        notes.push(Problem::note(ReasonCode::HarmonicOtherScheme).severity(Severity::Warning));
    }
    let to = to.unwrap_or(WINDOW);
    notes.push(Problem::note(ReasonCode::HarmonicZeroInput).text("to", to));
    let own = if model.differs_from_process() {
        Err(Problem::note(ReasonCode::HarmonicOtherScheme))
    } else {
        process::cycle(task, to)
    };
    let own = match own {
        Ok(items) => items,
        // Прервали — ответа нет; отказ процесса линеаризации не мешает
        Err(p) if p.reason == Some(ReasonCode::Interrupted) => return Err(p),
        Err(p) => [I::CycleAmplitude, I::CycleFrequency].map(|id| absent(id, p.clone())).into(),
    };
    notes.extend(compared(&groups, &own));
    if groups.is_empty() {
        let why = match report.verdict() {
            Verdict::Absent => ReasonCode::CyclesAbsent,
            _ => ReasonCode::CyclesUndetermined,
        };
        let all = [I::CycleInput, I::CycleAmplitude, I::CycleFrequency, I::CycleDistortion];
        let items = all.map(|id| absent(id, Problem::note(why))).into();
        groups.push(IndicatorGroup { subject: Vec::new(), cycle: Some(CycleKind::Method), items });
    }
    // Середина есть только у процесса: в остальных строках сказано почему
    if own.iter().any(|i| i.id == I::CycleMean) {
        let zero = absent(I::CycleMean, Problem::note(ReasonCode::CycleAroundZero));
        groups.iter_mut().for_each(|g| g.items.insert(2, zero.clone()));
    }
    let only = |id| absent(id, Problem::note(ReasonCode::CycleMethodOnly));
    let items = [vec![only(I::CycleInput)], own, vec![only(I::CycleDistortion)]].concat();
    groups.push(IndicatorGroup { subject: Vec::new(), cycle: Some(CycleKind::Process), items });
    if mode == Mode::Compat11 {
        // В основном режиме запаздывание точное, дробь — только в этом
        notes.extend(task.pade_note());
    }
    let meta = StudyResult {
        diagrams: vec![diagram],
        indicators: groups,
        notes,
        subject: task.subject(),
        ..StudyResult::default()
    };
    Ok(Envelope { columns: c.0, ..done(meta) })
}

// ------------------------------------------------------------------- область

/// Законы с полосой реле δ: у остальных «по формуле» и «по закону процесса» — одно.
const fn has_band(kind: u8) -> bool {
    matches!(kind, 2..=6)
}

const fn zone_code(kind: ZoneKind) -> CellCode {
    match kind {
        ZoneKind::Present => CellCode::CyclePresent,
        ZoneKind::Absent => CellCode::CycleAbsent,
        ZoneKind::AbsentPartly => CellCode::CycleAbsentPartly,
        ZoneKind::AbsentAtNodes => CellCode::CycleAbsentAtNodes,
        ZoneKind::Border => CellCode::CycleBorder,
        ZoneKind::Unknown => CellCode::CycleUnknown,
    }
}

/// При каких усилениях или значениях буквы автоколебания есть. FR-ANL-006, М-K-042.
pub(super) fn region(task: &Task<'_>, by: RegionBy, from: &str, to: &str) -> Answer {
    let range = |text: &str| Ok::<f64, Problem>(grid_number(text)?.exact().to_f64().value());
    let (low, high) = (range(from)?, range(to)?);
    if low >= high {
        return Err(Problem::new(MsgCode::M037));
    }
    let mode = Mode::from(task.mode);
    let model = HarmonicModel::build(&task.variant, &task.values, mode, task.pade)
        .map_err(|e| refusal(&e))?;
    let letter = match by {
        RegionBy::K => None,
        RegionBy::A => Some((Letter::A, 0)),
        RegionBy::B => Some((Letter::B, 1)),
    };
    let find = |classical: bool| -> Result<Vec<Stretch>, HarmonicError> {
        match letter {
            None if classical => model.classical().over_gain(low, high, task.cancel),
            None => model.over_gain(low, high, task.cancel),
            Some((letter, _)) => HarmonicModel::over_letter(
                &task.variant,
                &task.values,
                (letter, low, high),
                (mode, task.pade),
                classical,
                task.cancel,
            ),
        }
    };
    match letter {
        None if low <= 0.0 => {
            return Err(Problem::new(MsgCode::M037).because(ReasonCode::RegionGainPositive));
        }
        // Буква только в N — отказ ядра, её нет нигде — сказать сразу
        Some((letter, k)) => {
            let own = task.variant.selected(Position::N).params();
            let in_law = own.iter().any(|v| v.letter() == Some(letter));
            if !in_law && !task.linear_letters()[k] {
                return Err(Problem::new(MsgCode::M034).because(ReasonCode::RegionNoLetter));
            }
        }
        None => {}
    }
    let name = match by {
        RegionBy::K => "K",
        RegionBy::A => "A",
        RegionBy::B => "B",
    };
    let band = has_band(model.describing().law().kind());
    let methods: &[bool] = if band { &[true, false] } else { &[false] };
    let number = |x: f64| Cell::Value { value: five(x, Unit::None), code: None, near: None };
    let sign = |code| Cell::Code { code, reason: None };
    let mut rows = Vec::new();
    let mut notes = Vec::new();
    for &classical in methods {
        let found = zones(&find(classical).map_err(|e| refusal(&e))?);
        let method = if classical { CellCode::ByFormula } else { CellCode::ByLaw };
        for (i, z) in found.iter().enumerate() {
            let first = if i == 0 { sign(method) } else { Cell::Blank {} };
            let end = if z.kind == ZoneKind::Border { Cell::Blank {} } else { number(z.to) };
            let from =
                if z.kind == ZoneKind::Border { f64::midpoint(z.from, z.to) } else { z.from };
            let cells = vec![first, number(from), end, sign(zone_code(z.kind))];
            rows.push(Row { cells, subject: Vec::new() });
        }
        let say = |reason| {
            let note = Problem::note(reason).text("name", name);
            note.text(
                "method",
                if classical {
                    "formula"
                } else if band {
                    "law"
                } else {
                    "one"
                },
            )
        };
        let start = found.iter().position(|z| z.kind == ZoneKind::Present);
        match start {
            // Начало участка — граница, если слева от него доказано или проверено «нет»
            Some(k) if by == RegionBy::K && k > 0 => {
                let least = say(ReasonCode::RegionLeast);
                notes.push(least.text("value", number_text(found[k].from, 5)));
            }
            Some(_) => {}
            None if found.iter().all(|z| z.kind != ZoneKind::Unknown) => {
                notes.push(say(ReasonCode::RegionAbsent).text("from", from).text("to", to));
            }
            None => {}
        }
    }
    let limits = Problem::note(ReasonCode::RegionLimits).text("name", name);
    notes.push(limits.text("from", from).text("to", to));
    notes.push(Problem::note(ReasonCode::RegionZeroInput));
    if model.differs_from_process() {
        notes.push(Problem::note(ReasonCode::HarmonicOtherScheme).severity(Severity::Warning));
    }
    if mode == Mode::Compat11 {
        // Модель собирает `control`: о дроби надо узнать отдельно
        task.model()?;
        notes.extend(task.pade_note());
    }
    let column = |quantity| ColumnSpec { quantity, unit: Unit::None, value: None, subject: vec![] };
    let columns =
        [Quantity::Method, Quantity::ZoneFrom, Quantity::ZoneTo, Quantity::ZoneState].map(column);
    // Буква области — не «при каком значении», остальные — да
    let others = task.subject().into_iter().filter(|s| format!("{:?}", s.letter) != name);
    let others: Vec<_> = others.collect();
    let table = Table {
        kind: TableKind::CycleRegion,
        columns: columns.into(),
        rows,
        preamble: others.clone(),
    };
    let meta =
        StudyResult { tables: vec![table], notes, subject: others, ..StudyResult::default() };
    Ok(done(meta))
}

#[cfg(test)]
mod tests {
    use tay4_core::harmonic::Cycles;

    use super::*;

    #[test]
    fn the_axis_ends_at_a_round_number() {
        for (scale, want) in [(1.8, 10.0), (1.0, 5.0), (0.4, 2.0), (0.0021, 0.02), (3.0, 20.0)] {
            let end = nice_end(scale);
            assert!((end / want - 1.0).abs() < 1e-12, "{scale}: {end}");
        }
    }

    /// «Нет» — только доказанное; неполный поиск назван неполным, с частотами.
    #[test]
    fn words_of_the_verdict() {
        let found = Cycle {
            amplitude: 1.0,
            amplitude_error: 0.0,
            omega: 2.0,
            omega_error: 0.0,
            gain: Complex::new(1.0, 0.0),
        };
        let say = |found: Vec<Cycle>, checked, shifted_mean| {
            let cycles = Cycles { found, unresolved: Vec::new(), checked };
            let report = HarmonicReport { cycles, details: Vec::new(), shifted_mean };
            let reasons = verdict_notes(&report).into_iter().filter_map(|n| n.reason);
            reasons.collect::<Vec<_>>()
        };
        use ReasonCode as R;
        let (all, part) = ((0.0, f64::INFINITY), (0.0, 1e3));
        assert_eq!(say(vec![], all, false), [R::CyclesAbsent]);
        assert_eq!(say(vec![], part, false), [R::CyclesUndetermined, R::CyclesChecked]);
        assert_eq!(say(vec![], all, true), [R::CyclesUndetermined, R::HarmonicShifted]);
        assert_eq!(say(vec![found], all, false), []);
        assert_eq!(say(vec![found], part, false), [R::CyclesPartly, R::CyclesChecked]);
    }

    /// Процесс идёт к устойчивому режиму, даже если по амплитуде ближе неустойчивый.
    #[test]
    fn the_process_is_compared_with_a_stable_cycle() {
        use IndicatorId as I;
        let row = |cycle, a, omega| IndicatorGroup {
            subject: Vec::new(),
            cycle: Some(cycle),
            items: vec![
                item(I::CycleAmplitude, five(a, Unit::None)),
                item(I::CycleFrequency, five(omega, Unit::RadPerS)),
            ],
        };
        let own = row(CycleKind::Process, 1.0, 2.0).items;
        let share = |rows: &[IndicatorGroup]| {
            let note = compared(rows, &own).unwrap();
            (format!("{:?}", note.args["amplitude"]), format!("{:?}", note.args["omega"]))
        };
        let near = row(CycleKind::Unstable, 1.01, 2.0);
        let far = row(CycleKind::Stable, 1.1, 1.9);
        let found = share(&[near.clone(), far]);
        assert!(found.0.contains("\"10\"") && found.1.contains("\"-5\""), "{found:?}");
        assert!(share(&[near]).0.contains("\"1\""));
        // У процесса числа нет — сравнивать нечего
        assert_eq!(compared(&[], &[absent(I::CycleAmplitude, Problem::internal())]), None);
    }

    #[test]
    fn regions_are_said_once_per_cause() {
        let r = |omega, amplitude, cause| Region { omega, amplitude, cause };
        let all = [
            r((1.0, 2.0), (0.5, 1.0), Cause::Unresolved),
            r((0.0, 1.0), (0.0, f64::INFINITY), Cause::Budget),
            r((3.0, 4.0), (0.2, 0.3), Cause::Unresolved),
        ];
        let notes = unresolved(&all);
        assert_eq!(notes.len(), 2);
        let text = |n: &Problem, k: &str| format!("{:?}", n.args[k]);
        assert!(
            text(&notes[0], "from").contains("\"1\"") && text(&notes[0], "to").contains("\"4\"")
        );
        assert!(text(&notes[0], "first").contains("0.2") && text(&notes[0], "count").contains('2'));
        assert!(text(&notes[1], "second").contains('∞'));
    }
}
