//! Поиск минимума для программ без окна: проверка полей, строка на каждый
//! вариант сетки, итог и кривые лучших (`g_minimum.md`; FR-CLI-019, FR-MIN-003…012).
//!
//! Считает [`Search`]. Здесь — то, что нужно таблице сверх него: варианты по
//! порядку обхода, в том числе не посчитанные из-за прерывания, и коды причин.

use std::sync::{Mutex, PoisonError};

use tay4_core::cancel::Cancel;
use tay4_core::grid::{Grid, GridNumber, LOCUS_LAST};
use tay4_core::poly::RBig;

use super::series::{Session, Setup};
use crate::error::LoopReason;
use crate::minimum::{self, Limits, Range, Refusal, Report, Request, Scores, Search, Skip, Watch};
use crate::process::curve::Curve;
use crate::process::error::Halt;
use crate::value::{Letter, NumberText};
use crate::variant::{LetterValues, Variant};
use crate::{BlockOrder, CalcParams};

/// Наибольшее число вариантов в сетке: каждый — строка таблицы. FR-CLI-019.
pub const MAX_VARIANTS: u64 = 1_000_000;

/// Поля поиска.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fields {
    /// «От», «до», «шаг» для A. `None` — буква стоит на своём значении.
    pub a: Option<Range>,
    /// То же для B.
    pub b: Option<Range>,
    /// tрег; пусто — по корням каждого варианта. М-G-003.
    pub settling: NumberText,
    /// Нужны кривые e(t) лучших вариантов.
    pub curves: bool,
}

/// Почему поиск не начинается.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FieldError {
    /// Не задано ни одного диапазона.
    NoRange,
    /// Шаг — ноль: вместо сетки вышло бы одно значение.
    ZeroStep(Letter),
    /// Шаг не больше 10⁻¹⁰: сетка приняла бы его за ноль. М-G-001.
    TinyStep(Letter),
    /// Шаг ведёт прочь от «до».
    WrongWay(Letter),
    /// Значений больше 10 001: сетка молча кончилась бы раньше «до». М-G-001.
    TooManyValues(Letter),
    /// Вариантов больше [`MAX_VARIANTS`].
    TooManyVariants(u64),
    /// Диапазон задан, а буквы в схеме нет.
    Absent(Letter),
    /// Отказ самого поиска: MSG-006, MSG-015.
    Search(Refusal),
}

impl From<Refusal> for FieldError {
    fn from(e: Refusal) -> Self {
        Self::Search(e)
    }
}

fn exact(field: &NumberText) -> GridNumber {
    let value = || GridNumber::try_from(field.number().value());
    // Число поля конечно, до нуля дело не доходит
    field.text().parse().or_else(|_| value()).unwrap_or_default()
}

/// Число значений буквы.
fn values(letter: Letter, range: &Range) -> Result<u64, FieldError> {
    let [from, to, step] = [&range.from, &range.to, &range.step].map(exact);
    let last = Grid::by_step(&from, &to, &step, LOCUS_LAST + 1).last();
    if last > LOCUS_LAST {
        return Err(FieldError::TooManyValues(letter));
    }
    // Шаг длиннее отрезка — тоже одно значение, но так просили
    let way = to.exact() - from.exact();
    let small = RBig::ONE / RBig::from(10_000_000_000_u64);
    let (step, back) = (step.exact(), -step.exact());
    if way == RBig::ZERO {
        return Ok(1);
    }
    if *step == RBig::ZERO {
        return Err(FieldError::ZeroStep(letter));
    }
    if *step <= small && back <= small {
        return Err(FieldError::TinyStep(letter));
    }
    if &way * step < RBig::ZERO {
        return Err(FieldError::WrongWay(letter));
    }
    Ok(last as u64 + 1)
}

/// Последнее значение буквы, если это не «до»: шаг не укладывается в диапазон, и
/// сетка кончается раньше или за ним. М-G-001, FR-MIN-003.
fn other_end(range: &Range, nodes: &Grid) -> Option<f64> {
    let [from, to, step] = [&range.from, &range.to, &range.step].map(exact);
    let end = from.exact() + step.exact() * RBig::from(nodes.last());
    (end != *to.exact()).then(|| nodes.node(nodes.last()).ok()).flatten()
}

impl Fields {
    /// Проверка, для которой вариант не нужен.
    ///
    /// # Errors
    /// [`FieldError`], кроме `Absent` и `Search`.
    pub fn check(&self) -> Result<(), FieldError> {
        if self.a.is_none() && self.b.is_none() {
            return Err(FieldError::NoRange);
        }
        let count = |letter, range: &Option<Range>| {
            range.as_ref().map_or(Ok(1), |range| values(letter, range))
        };
        let total = count(Letter::A, &self.a)? * count(Letter::B, &self.b)?;
        if total > MAX_VARIANTS { Err(FieldError::TooManyVariants(total)) } else { Ok(()) }
    }
}

/// Вариант сетки — строка таблицы.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinimumRow {
    /// Номер обхода: при каждом B — все A. М-G-002.
    pub number: u64,
    /// A и B; буквы в схеме нет — ноль, узел вне диапазона — `None`.
    pub letters: [Option<f64>; 2],
    /// Оценки или причина пропуска; `None` — до варианта счёт не дошёл.
    pub outcome: Option<Result<Scores, Skip>>,
}

impl MinimumRow {
    /// Оценки посчитанного варианта.
    #[must_use]
    pub fn scores(&self) -> Option<Scores> {
        self.outcome.and_then(Result::ok)
    }

    /// Почему оценок нет; у посчитанного варианта — пусто.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self.outcome {
            None => NOT_COUNTED,
            Some(Ok(_)) => "",
            Some(Err(skip)) => skip_code(skip),
        }
    }
}

/// Код варианта, до которого счёт не дошёл.
pub const NOT_COUNTED: &str = "notCounted";

/// Код причины пропуска. У отказов процесса — те же имена, что у причин
/// сообщений (ADR-0004, раздел 7).
#[must_use]
pub const fn skip_code(skip: Skip) -> &'static str {
    match skip {
        Skip::Unstable => "unstable",
        Skip::OnThreshold => "onThreshold",
        Skip::NoRoots => "noRoots",
        Skip::NodeOutOfRange => "nodeOutOfRange",
        Skip::DegenerateLoop(LoopReason::NonlinearLoop) => "nonlinearLoop",
        Skip::DegenerateLoop(_) => "degenerateLoop",
        Skip::DelayBelowStep => "delayBelowStep",
        Skip::Process(halt) => match halt {
            Halt::StepBudget => "stepLimit",
            Halt::Memory => "memoryLimit",
            Halt::StepAccuracy => "stepAccuracy",
            Halt::Event => "tooManySwitches",
            Halt::Switches => "switchLimit",
            Halt::Sliding => "slidingMode",
            Halt::Rk4Unstable => "unstableStep",
            Halt::NotFinite => "notANumber",
            Halt::Overflow => "overflow",
        },
    }
}

/// Поиск вместе со строками таблицы.
#[derive(Clone, Debug)]
pub struct Minimum {
    search: Search,
    /// Узлы A и B.
    nodes: [Grid; 2],
    used: [bool; 2],
    other_ends: [Option<f64>; 2],
    outcomes: Vec<Option<Result<Scores, Skip>>>,
}

impl Minimum {
    /// Подготовка. Собирать систему заранее не нужно: значения A и B, которые стоят
    /// в варианте, могут и не годиться.
    ///
    /// Буква без диапазона стоит на своём значении из `letters`; C и D — оттуда же.
    ///
    /// # Errors
    /// [`FieldError`].
    pub fn new(
        variant: &Variant,
        letters: &LetterValues,
        setup: Setup,
        fields: &Fields,
    ) -> Result<Self, FieldError> {
        let used = variant.letter_use().ab;
        if used == 0 {
            return Err(Refusal::NoLetters.into());
        }
        fields.check()?;
        let mut variant = variant.clone();
        for letter in Letter::ALL {
            variant.letters.set(letter, letters.get(letter).into());
        }
        let range = |bit, letter, range: &Option<Range>| match range {
            Some(_) if used & bit == 0 => Err(FieldError::Absent(letter)),
            Some(range) => Ok(range.clone()),
            None if used & bit == 0 => Ok(Range::default()),
            None => {
                let only = NumberText::from(letters.get(letter));
                Ok(Range { from: only.clone(), to: only, step: NumberText::default() })
            }
        };
        let a = range(1, Letter::A, &fields.a)?;
        let b = range(2, Letter::B, &fields.b)?;
        let mut params = CalcParams::default();
        params.set_mode(setup.mode);
        params.set_pade(setup.pade);
        let search = Search::new(&Request {
            variant: &variant,
            params: &params,
            order: BlockOrder::RN,
            a: &a,
            b: &b,
            settling: &fields.settling,
            curves: fields.curves,
            // Кривые лучших есть при любом пределе, остальные здесь не нужны
            limits: Limits { max_curves: 0, ..Limits::default() },
        })?;
        // Не больше MAX_VARIANTS: приведение точно
        let outcomes = vec![None; search.total() as usize];
        let used = [1, 2].map(|bit| used & bit != 0);
        let nodes = [a.grid(), b.grid()];
        let given = [fields.a.as_ref(), fields.b.as_ref()];
        let end = |k: usize| given[k].and_then(|range| other_end(range, &nodes[k]));
        let other_ends = [end(0), end(1)];
        Ok(Self { search, nodes, used, other_ends, outcomes })
    }

    /// Есть ли в схеме A и B.
    #[must_use]
    pub fn used(&self) -> [bool; 2] {
        self.used
    }

    /// Последние значения A и B, если шаг не укладывается в диапазон и это не «до».
    #[must_use]
    pub fn other_ends(&self) -> [Option<f64>; 2] {
        self.other_ends
    }

    /// Вариантов в сетке.
    #[must_use]
    pub fn total(&self) -> u64 {
        self.search.total()
    }

    /// Перебор. `false` — прервано; повторный вызов считает остаток.
    pub fn run(&mut self, cancel: &dyn Cancel, watch: &dyn Watch) -> bool {
        let keep = Keep { outcomes: Mutex::new(&mut self.outcomes), watch };
        self.search.run(cancel, &keep)
    }

    /// Итог по посчитанному.
    #[must_use]
    pub fn report(&self) -> Report {
        self.search.report()
    }

    /// Строка на каждый вариант сетки, по порядку обхода. Варианты после ошибки,
    /// которая прервала перебор, — не посчитаны, хотя бы другие потоки до них и
    /// дошли: так строки не зависят от числа потоков.
    pub fn rows(&self) -> impl Iterator<Item = MinimumRow> + '_ {
        let end = self.report().failure.map_or(u64::MAX, |f| f.0);
        let nodes = self
            .nodes
            .each_ref()
            .map(|g| (0..=g.last()).map(|i| g.node(i).ok()).collect::<Vec<_>>());
        self.outcomes.iter().zip(0..).map(move |(outcome, number)| {
            // Оба номера узлов не больше 10 000: приведение точно
            let row = nodes[0].len() as u64;
            let (i, j) = ((number % row) as usize, (number / row) as usize);
            let outcome = outcome.filter(|_| number < end);
            MinimumRow { number, letters: [nodes[0][i], nodes[1][j]], outcome }
        })
    }

    /// Кривые e(t) лучших по I₁, I₂ и tрег, если заказаны. М-G-010.
    #[must_use]
    pub fn best_curves(&self) -> [Option<&Curve>; 3] {
        self.search.best_curves()
    }
}

/// Складывает варианты по местам и передаёт ход счёта дальше.
struct Keep<'a> {
    outcomes: Mutex<&'a mut Vec<Option<Result<Scores, Skip>>>>,
    watch: &'a dyn Watch,
}

impl Watch for Keep<'_> {
    fn prepared(&self, done: u64) {
        self.watch.prepared(done);
    }

    fn started(&self, number: u64) {
        self.watch.started(number);
    }

    fn progress(&self, number: u64, share: f64) {
        self.watch.progress(number, share);
    }

    fn variant(&self, variant: minimum::Variant, done: u64) {
        let mut all = self.outcomes.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(place) = all.get_mut(variant.number as usize) {
            *place = Some(variant.outcome);
        }
        drop(all);
        self.watch.variant(variant, done);
    }
}

impl Session {
    /// Поиск минимума на той же схеме, с теми же C и D, режимом и порядком Паде.
    /// Значения A и B, с которыми собрана система, действуют у буквы без диапазона.
    ///
    /// # Errors
    /// [`FieldError`].
    pub fn minimum(&self, fields: &Fields) -> Result<Minimum, FieldError> {
        Minimum::new(self.variant(), self.letters(), self.setup(), fields)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheme::Position;
    use crate::value::Value;

    /// Другой поток мог дойти до варианта после ошибки раньше, чем она нашлась. В
    /// строках его нет: в итоге поиска — тоже.
    #[test]
    fn variants_after_the_failure_are_not_counted() {
        let mut v = Variant::default();
        for (p, kind, params) in [
            (Position::R, 1, &["1"][..]),
            (Position::W, 3, &["1", "1"]),
            (Position::InF, 8, &["1", "A"]),
        ] {
            v.select(p, kind).unwrap();
            for (i, t) in params.iter().enumerate() {
                v.set_param(p, kind, i, Value::parse(t).unwrap()).unwrap();
            }
        }
        let text = |t: &str| NumberText::parse(t).unwrap();
        let a = Some(Range { from: text("2"), to: text("-3"), step: text("-1") });
        let fields = Fields { a, settling: text("5"), ..Fields::default() };
        let letters = LetterValues::default();
        let mut m = Minimum::new(&v, &letters, Setup::default(), &fields).unwrap();
        m.run(&(), &());
        assert_eq!(m.report().failure.as_ref().map(|f| f.0), Some(2));
        m.outcomes[3] = m.outcomes[0];
        let codes: Vec<_> = m.rows().map(|r| r.code()).collect();
        assert_eq!(codes, ["", "", NOT_COUNTED, NOT_COUNTED, NOT_COUNTED, NOT_COUNTED]);
    }
}
