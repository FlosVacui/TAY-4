//! Исследования, которые считает ядро. Здесь выбор вида и общее для видов;
//! чего здесь нет, отвечает «ещё не подключено».

mod csv;
mod cycle;
mod frequency;
mod functions;
mod harmonic;
mod minimum;
mod partition;
pub(crate) mod plot;
mod process;
mod response;
mod roots;
mod routh;
mod step;
mod summary;

pub(crate) use functions::link_formula;
pub(crate) use roots::heavy_locus;
pub(crate) use routh::steps;
pub(crate) use summary::trial;

use std::sync::atomic::{AtomicBool, Ordering};

use tay4_control::slider::shortest_text;
use tay4_control::{Letter, LetterValues, LinearModel, Scalar, Variant};
use tay4_core::cancel::Cancel;
use tay4_core::pade::PadeOrder;
use tay4_core::poly::Bounded;
use tay4_core::roots::{axis_groups, find};
use tay4_core::routh::{Degeneracy, NodePoly, RootGroup};

use crate::Envelope;
use crate::diagram::Subject;
use crate::number::{Unit, Value};
use crate::problem::{Problem, ReasonCode};
use crate::reply::StudyResult;
use crate::request::{CalcMode, JobRequest, Study};
use crate::run::{Outcome, Sink};
use crate::system::{self, NodeError};

/// Система запроса и всё, что нужно каждому виду.
struct Task<'a> {
    variant: Variant,
    values: LetterValues,
    pade: PadeOrder,
    /// Значащих цифр в таблицах.
    digits: u32,
    mode: CalcMode,
    /// Шаг счёта кривых текстом.
    step: String,
    /// Ползунок ещё движется: кривую вторым расчётом не проверять.
    draft: bool,
    cancel: &'a dyn Cancel,
    /// Хоть в одной собранной системе запаздывание заменено дробью Паде.
    delayed: AtomicBool,
}

/// Посчитать подключённое исследование.
pub(crate) fn run(
    request: &JobRequest,
    columns: &[Vec<f64>],
    sink: &mut dyn Sink,
    cancel: &dyn Cancel,
) -> Outcome {
    // Готовая кривая: система не нужна
    if let Study::CurveIndicators { diagram, band, steady } = &request.study {
        return finished(process::of_points(*diagram, *band, *steady, columns));
    }
    match &request.study {
        Study::Figure(figure) => return crate::figure::run(figure, columns, cancel),
        Study::CurvesCsv { diagrams, series, names, header, decimal } => {
            return csv::curves(diagrams, series, names, header, *decimal, columns, cancel);
        }
        _ => {}
    }
    let connected = matches!(
        request.study,
        Study::Summary {}
            | Study::TransferFunctions { .. }
            | Study::RouthGrid { .. }
            | Study::Hurwitz {}
            | Study::DPartition1 { .. }
            | Study::DPartition2 { .. }
            | Study::RootTable { .. }
            | Study::RootLocus { .. }
            | Study::RootLocusK { .. }
            | Study::PoleZero { .. }
            | Study::Nyquist { .. }
            | Study::Bode { .. }
            | Study::ClosedBode {}
            | Study::Magnitude { .. }
            | Study::FreqTable { .. }
            | Study::Nichols { .. }
            | Study::Sensitivity { .. }
            | Study::Process { .. }
            | Study::Weight {}
            | Study::PhasePortrait {}
            | Study::Minimum { .. }
            | Study::DescribingFunction {}
            | Study::Harmonic { .. }
            | Study::CycleRegion { .. }
            | Study::StepByRoots {}
    );
    if !connected {
        return Outcome::Failed(Problem::not_ready(), None);
    }
    if cancel.is_cancelled() {
        return Outcome::Cancelled(None);
    }
    let task = match Task::new(request, cancel) {
        Ok(task) => task,
        Err(problem) => return Outcome::Failed(problem, None),
    };
    let answer = match &request.study {
        Study::Summary {} => Ok(summary::summary(&task)),
        Study::TransferFunctions { open } => functions::transfer_functions(&task, *open),
        Study::Hurwitz {} => routh::hurwitz_table(&task),
        Study::RouthGrid { a, b } => return routh::grid(&task, a.as_ref(), b.as_ref(), sink),
        Study::DPartition1 { letter, range } => partition::one(&task, *letter, range, sink),
        Study::DPartition2 { a, b } => partition::two(&task, a, b, sink),
        Study::RootTable { of } => roots::table(&task, *of),
        Study::PoleZero { open } => roots::pole_zero(&task, *open),
        Study::RootLocus { a } => return roots::by_letter(&task, a, sink),
        Study::RootLocusK { open } => return roots::by_gain(&task, *open, sink),
        Study::Process { from, to, second, band, resume } => {
            // Без левой границы окно начинается с нуля, без правой его подбирает ядро
            let from = from.as_deref().unwrap_or("0");
            let window = to.as_deref().map(|to| (from, to));
            let (second, band) = (*second, *band);
            let wish = process::Wish { window, second, band, resume: resume.as_ref() };
            return process::process(&task, request, &wish, sink);
        }
        Study::Minimum { a, b, settling, show } => {
            let wish = minimum::Wish { a, b: b.as_ref(), settling, show: *show };
            return minimum::minimum(&task, request, &wish, sink);
        }
        Study::DescribingFunction {} => harmonic::describing_function(&task),
        Study::Harmonic { to } => harmonic::harmonic(&task, to.as_deref()),
        Study::CycleRegion { by, from, to } => harmonic::region(&task, *by, from, to),
        Study::StepByRoots {} => step::step(&task),
        Study::Weight {} => response::weight(&task),
        Study::PhasePortrait {} => response::phase_portrait(&task),
        other => return frequency_answer(&task, other),
    };
    finished(answer)
}

/// Частотные виды: у прерванного счёта остаётся готовая часть кривой
/// (FR-FRQ-023).
fn frequency_answer(task: &Task<'_>, study: &Study) -> Outcome {
    let answer = match study {
        Study::Nyquist { open, marks, popov } => {
            frequency::nyquist(task, *open, marks.as_ref(), *popov)
        }
        Study::Bode { open, decades } => frequency::bode(task, *open, *decades),
        Study::ClosedBode {} => frequency::closed_bode(task),
        Study::Magnitude { log } => frequency::magnitude(task, *log),
        Study::FreqTable { open } => frequency::table(task, *open),
        Study::Nichols { open } => frequency::nichols(task, *open),
        Study::Sensitivity { open } => frequency::sensitivity(task, *open),
        _ => Err(Problem::not_ready()),
    };
    answer.unwrap_or_else(|problem| finished(Err(problem)))
}

fn finished(answer: Result<Envelope<StudyResult>, Problem>) -> Outcome {
    match answer {
        Ok(result) => Outcome::Done(result),
        // Без части: у этих видов она не показывается
        Err(p) if p.reason == Some(ReasonCode::Interrupted) => Outcome::Cancelled(None),
        Err(problem) => Outcome::Failed(problem, None),
    }
}

impl<'a> Task<'a> {
    fn new(request: &JobRequest, cancel: &'a dyn Cancel) -> Result<Self, Problem> {
        let variant = system::variant(&request.system)?;
        let values = system::values(&variant);
        let pade = system::pade(&request.calc)?;
        // Предел — разрядность f64; сеанс держит свои границы
        let digits = request.calc.digits.clamp(1, 17);
        let calc = &request.calc;
        Ok(Self {
            variant,
            values,
            pade,
            digits,
            mode: calc.mode,
            step: calc.step.clone(),
            draft: request.draft,
            cancel,
            delayed: AtomicBool::new(false),
        })
    }

    fn model(&self) -> Result<LinearModel, Problem> {
        self.build(&self.values).map_err(|e| system::from_build(&e))
    }

    fn build(&self, values: &LetterValues) -> tay4_control::error::Result<LinearModel> {
        let model = LinearModel::build(&self.variant, values, self.pade)?;
        if model.links().iter().any(|link| link.delay() > 0.0) {
            self.delayed.store(true, Ordering::Relaxed);
        }
        Ok(model)
    }

    /// Число таблицы: значащих цифр — сколько просит запрос.
    fn number(&self, x: f64) -> Value {
        Value::significant(x, Unit::None, self.digits)
    }

    /// Числа посчитаны по дроби Паде: сказать об этом под ответом.
    fn pade_note(&self) -> Option<Problem> {
        let order = self.pade.order() as usize;
        let delayed = self.delayed.load(Ordering::Relaxed);
        delayed.then(|| Problem::note(ReasonCode::PadeUsed).count("order", order))
    }

    /// Группы корней для звёздочки Рауса. М-D-009.
    fn root_groups(&self, d: &Bounded, level: u32) -> Option<Vec<RootGroup>> {
        axis_groups(d, level, self.cancel)
    }

    /// η = −max Re корней; `None` — корни не разделены. М-K-012.
    fn stability_degree(&self, d: &Bounded) -> Option<f64> {
        let roots = find(d, self.cancel).ok()?;
        // «+ 0» убирает минус нуль; на границе устойчивости η — точный ноль
        roots::qualities(&roots)?.eta.ok().map(|e| e.value + 0.0)
    }

    /// A и B, которые есть в звеньях W, R, H, G. М-V-005, FR-RTH-001.
    fn linear_letters(&self) -> [bool; 2] {
        let used = self.variant.letter_use().ab_links;
        [used & 1 != 0, used & 2 != 0]
    }

    /// При каких A, B посчитано: только те буквы, что есть в звеньях.
    fn subject(&self) -> Vec<Subject> {
        [Letter::A, Letter::B]
            .into_iter()
            .zip(self.linear_letters())
            .filter(|(_, used)| *used)
            .map(|(letter, _)| {
                let text = self.variant.letters.get(letter).text();
                subject(letter, if text.is_empty() { "0" } else { text })
            })
            .collect()
    }

    /// Многочлен узла сетки. Вырождение петли узел помечает, остальные отказы
    /// сборки прекращают обход (О-17, FR-RTH-009).
    fn node(&self, a: Option<f64>, b: Option<f64>) -> Result<NodePoly, NodeError> {
        let scalar = |x: Option<f64>, own: Scalar| x.map_or(Ok(own), Scalar::try_from);
        let values = LetterValues {
            a: scalar(a, self.values.a)?,
            b: scalar(b, self.values.b)?,
            ..self.values
        };
        let own = |letter, x: Option<f64>| Some(subject(letter, &shortest_text(x?)));
        let place = || [own(Letter::A, a), own(Letter::B, b)].into_iter().flatten().collect();
        node_poly(self.build(&values), place)
    }
}

fn node_poly(
    model: tay4_control::error::Result<LinearModel>,
    place: impl FnOnce() -> Vec<Subject>,
) -> Result<NodePoly, NodeError> {
    use tay4_control::{BuildError, LoopReason};
    match model {
        Ok(m) => Ok(NodePoly::Poly(m.characteristic().clone())),
        Err(BuildError::DirectLoop(LoopReason::ZeroCharacteristic)) => {
            Ok(NodePoly::Degenerate(Degeneracy::ZeroPolynomial))
        }
        Err(BuildError::DirectLoop(LoopReason::DegenerateLoop)) => {
            Ok(NodePoly::Degenerate(Degeneracy::Declared))
        }
        Err(e) => Err(NodeError::Build(e, place())),
    }
}

fn subject(letter: Letter, text: &str) -> Subject {
    let letter = match letter {
        Letter::A => crate::diagram::Letter::A,
        Letter::B => crate::diagram::Letter::B,
        Letter::C => crate::diagram::Letter::C,
        Letter::D => crate::diagram::Letter::D,
    };
    Subject { letter, text: text.to_owned() }
}

/// Числа узлов, где система вырождена, — по замечанию на причину (М-D-010).
fn degenerate_notes(zero: usize, declared: usize) -> Vec<Problem> {
    let note = |reason, n| (n > 0).then(|| Problem::note(reason).count("count", n));
    [
        note(ReasonCode::NodesZeroCharacteristic, zero),
        note(ReasonCode::NodesDegenerateLoop, declared),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn done(meta: StudyResult) -> Envelope<StudyResult> {
    Envelope::new(StudyResult { complete: true, ..meta })
}
