//! Ряды чисел для файлов и массивов: частотные кривые, процесс, корни,
//! показатели (FR-CLI-006…012).

use tay4_core::cancel::Cancel;
use tay4_core::freq::{
    self, Channel as FreqChannel, Margins, Outcome, Peak, Phase, PointCode, Range,
};
use tay4_core::math::{exp10, log10};
use tay4_core::ode::Options;
use tay4_core::pade::PadeOrder;
use tay4_core::poly::RBig;
use tay4_core::quality::{
    self, Band, Curve, Indicator, ModelFn, RootPoint, RootQuality, Steady, StepQuality,
};
use tay4_core::roots::{self, Roots, Status};
use tay4_core::tf::Trust;
use tay4_core::{Bounded, Error};

use crate::error::BuildError;
use crate::process::window::DurationSource;
use crate::process::{
    self, Grid, Process, ProcessError, ProcessModel, Quantity, Sensitivity, Settings, Settled,
    StepCheck, settle,
};
use crate::scheme::Position;
use crate::signal::Side;
use crate::variant::{LetterValues, Variant};
use crate::{BlockOrder, Channel, LinearModel, Mode, Opening};

/// Как считать: режим, Паде и точка размыкания. FR-CLI-005.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    /// Режим расчёта.
    pub mode: Mode,
    /// Порядок дроби Паде.
    pub pade: PadeOrder,
    /// Точка размыкания.
    pub opening: Opening,
}

impl Default for Setup {
    /// Основной режим, Паде 4, точка h.
    fn default() -> Self {
        Self { mode: Mode::Main, pade: PadeOrder::P4, opening: Opening::H }
    }
}

/// Почему таблицы нет.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum TableError {
    /// Система или канал не собираются.
    Build(BuildError),
    /// Отказ ядра.
    Core(Error),
    /// Процесс не начался.
    Process(ProcessError),
    /// Корни не разделены: числа есть, но не доказаны. М-C-022.
    RootsNotSeparated,
}

impl TableError {
    /// Счёт прервал пользователь?
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        matches!(self, Self::Core(Error::Cancelled) | Self::Process(ProcessError::Cancelled))
    }
}

impl From<BuildError> for TableError {
    fn from(e: BuildError) -> Self {
        Self::Build(e)
    }
}

impl From<Error> for TableError {
    fn from(e: Error) -> Self {
        Self::Core(e)
    }
}

impl From<ProcessError> for TableError {
    fn from(e: ProcessError) -> Self {
        Self::Process(e)
    }
}

type Result<T> = core::result::Result<T, TableError>;

/// Частоты таблицы: равномерно по lg ω. FR-CLI-006.
#[derive(Clone, Debug, PartialEq)]
pub struct Nodes {
    lg: Vec<f64>,
    omega: Vec<f64>,
}

impl Nodes {
    /// `count` частот от `from` до `to`; крайние — ровно границы.
    ///
    /// # Errors
    /// [`Error::OutOfDomain`] — нужно 0 < from < to и не меньше двух точек.
    pub fn new(from: f64, to: f64, count: usize) -> core::result::Result<Self, Error> {
        if !(from > 0.0 && from < to && to.is_finite() && count >= 2) {
            return Err(Error::OutOfDomain);
        }
        let last = count - 1;
        let (start, end) = (log10(from), log10(to));
        let at = |k: usize| match k {
            0 => (start, from),
            k if k == last => (end, to),
            k => {
                // точек не больше 10⁶: приведение точно
                let x = start + k as f64 * (end - start) / last as f64;
                (x, exp10(x))
            }
        };
        let (lg, omega) = (0..count).map(at).unzip();
        Ok(Self { lg, omega })
    }

    /// Частоты, заданные списком.
    ///
    /// # Errors
    /// [`Error::OutOfDomain`] — частота не положительна или не число.
    pub fn list(omega: &[f64]) -> core::result::Result<Self, Error> {
        if omega.iter().any(|w| !(*w > 0.0 && w.is_finite())) {
            return Err(Error::OutOfDomain);
        }
        Ok(Self { lg: omega.iter().map(|&w| log10(w)).collect(), omega: omega.to_vec() })
    }

    /// Частоты, рад/с.
    #[must_use]
    pub fn omega(&self) -> &[f64] {
        &self.omega
    }
}

/// Что не так с точкой: значения нет или ему нельзя верить. Коды — как у точек
/// диаграмм (ADR-0004, раздел 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PointNote {
    /// Полюс точно на этой частоте.
    Pole,
    /// Модуль равен нулю: уровня и фазы нет.
    ZeroModulus,
    /// Значение меньше ошибки счёта.
    Undetermined,
    /// Число больше предела f64.
    Overflow,
    /// Значение есть, номер оборота фазы не подтверждён.
    PhaseUnreliable,
    /// Значение есть, его ошибка велика.
    ModulusUnreliable,
}

impl PointNote {
    /// Все коды.
    pub const ALL: [Self; 6] = [
        Self::Pole,
        Self::ZeroModulus,
        Self::Undetermined,
        Self::Overflow,
        Self::PhaseUnreliable,
        Self::ModulusUnreliable,
    ];

    /// Код строкой.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Pole => "pole",
            Self::ZeroModulus => "zeroModulus",
            Self::Undetermined => "undetermined",
            Self::Overflow => "overflow",
            Self::PhaseUnreliable => "phaseUnreliable",
            Self::ModulusUnreliable => "modulusUnreliable",
        }
    }
}

impl From<PointCode> for PointNote {
    fn from(code: PointCode) -> Self {
        match code {
            PointCode::Pole => Self::Pole,
            PointCode::ZeroModulus => Self::ZeroModulus,
            PointCode::Undetermined => Self::Undetermined,
            PointCode::DelayOverflow | PointCode::Overflow => Self::Overflow,
        }
    }
}

fn unreliable(trust: Trust, note: PointNote) -> Option<PointNote> {
    (trust != Trust::Reliable).then_some(note)
}

/// Строка файла `/bode`. FR-CLI-007.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodeRow {
    /// lg ω.
    pub lg: f64,
    /// ω, рад/с.
    pub omega: f64,
    /// Уровень, дБ.
    pub level: Option<f64>,
    /// Непрерывная фаза на ветви панели запасов, градусы. М-E-011.
    pub phase: Option<f64>,
    /// Почему значения нет или ему нельзя верить.
    pub note: Option<PointNote>,
}

/// Строка файла `/nyquist`. FR-CLI-008.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NyquistRow {
    /// ω, рад/с.
    pub omega: f64,
    /// Действительная и мнимая части.
    pub at: Option<(f64, f64)>,
    /// Почему значения нет или ему нельзя верить.
    pub note: Option<PointNote>,
}

/// Строка файла `/ach`. FR-CLI-009.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MagnitudeRow {
    /// ω, рад/с.
    pub omega: f64,
    /// |Φ(jω)|.
    pub value: Option<f64>,
    /// Почему значения нет или ему нельзя верить.
    pub note: Option<PointNote>,
}

/// Окно процесса: правая граница и число интервалов выдачи. FR-CLI-010.
#[derive(Clone, Debug, PartialEq)]
pub struct StepPlan {
    /// Конец окна, с; `None` — как в окне процесса: по корням, у нелинейной
    /// системы 10 с. М-F-001.
    pub to: Option<RBig>,
    /// Число интервалов; узлов на один больше. М-F-002.
    pub intervals: usize,
}

impl Default for StepPlan {
    fn default() -> Self {
        Self { to: None, intervals: 2000 }
    }
}

/// Оговорка к посчитанному процессу: её обязан увидеть пользователь.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum StepNote {
    /// После этого момента кривая чувствительна к точности счёта. М-F-016.
    Sensitive {
        /// С какого момента, с.
        from: f64,
        /// На сколько расходятся два расчёта; `None` — дальше не проверено.
        error: Option<f64>,
    },
    /// Корни не найдены: длительность запасная, 10 с. М-F-001.
    DefaultDuration,
    /// Режим 1.1: устойчивость шага не проверена. М-F-011.
    StepUnchecked,
    /// Импульсы воздействий короче шага режима 1.1. М-F-012.
    ShortPulses(Vec<Position>),
}

/// Процесс от нулевого состояния.
#[derive(Clone, Debug)]
pub struct Step {
    /// Узлы выдачи, с.
    pub t: Vec<f64>,
    /// y.
    pub y: Vec<f64>,
    /// dy/dt.
    pub rate: Vec<f64>,
    /// Почему счёт остановился раньше конца окна; строки до этого момента
    /// верны.
    pub stop: Option<ProcessError>,
    /// Оговорки.
    pub notes: Vec<StepNote>,
    /// Конец окна, с.
    pub to: f64,
    process: Process,
}

/// Корни замкнутой и разомкнутой систем. FR-CLI-011.
#[derive(Clone, Debug, PartialEq)]
pub struct RootSet {
    /// Корни D.
    pub closed: Roots,
    /// Полюса разомкнутой системы.
    pub poles: Roots,
    /// Нули разомкнутой системы.
    pub zeros: Roots,
}

/// Частотные показатели. FR-QLT-003, FR-QLT-004.
#[derive(Clone, Debug)]
pub struct FrequencyQuality {
    /// Частота среза, критическая частота и запасы; отказ — у канала
    /// разомкнутой системы.
    pub margins: Result<Margins>,
    /// Наибольший |Φ|; отказ — у канала замкнутой системы.
    pub peak: Result<Outcome<Peak>>,
    /// Полоса пропускания.
    pub bandwidth: Result<Outcome<f64>>,
}

/// Показатели переходной характеристики.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepIndicators {
    /// Показатели кривой.
    pub quality: StepQuality,
    /// Установившаяся ошибка, %.
    pub error: Indicator,
    /// До какого момента кривая гарантирована; `None` — до конца. М-F-016.
    pub sensitivity: Option<Sensitivity>,
}

/// Содержание файла `/quality`. FR-CLI-012.
#[derive(Clone, Debug)]
pub struct Quality {
    /// Частотные показатели.
    pub frequency: FrequencyQuality,
    /// Показатели процесса.
    pub step: Result<StepIndicators>,
    /// Показатели корней характеристического многочлена.
    pub roots: Result<RootQuality>,
}

/// Собранная система и настройки: один вариант, одна точка размыкания.
#[derive(Clone, Debug)]
pub struct Session {
    variant: Variant,
    letters: LetterValues,
    setup: Setup,
    linear: LinearModel,
    process: core::result::Result<ProcessModel, BuildError>,
}

/// Отмена, которую можно передать туда, где нужен тип известного размера.
struct Ask<'a>(&'a dyn Cancel);

impl Cancel for Ask<'_> {
    fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }
}

/// Готовая кривая; неполная — это отмена.
fn whole<T>(curve: freq::Curve<T>) -> Result<Vec<T>> {
    if curve.complete { Ok(curve.points) } else { Err(Error::Cancelled.into()) }
}

impl Session {
    /// Сборка линейной системы и системы процесса. Значения букв, порядок R и N
    /// и зерно — из варианта; порядка в варианте нет — R, N. FR-CLI-003…005.
    ///
    /// Отказ сборки «звенья» не мешает корням и частотам: он вернётся, когда
    /// понадобится процесс.
    ///
    /// # Errors
    /// MSG-007…MSG-012, MSG-042.
    pub fn build(variant: &Variant, setup: Setup) -> core::result::Result<Self, BuildError> {
        Self::with_letters(variant, &LetterValues::from(&variant.letters), setup)
    }

    /// То же, но значения букв — числа: у них нет предела в 16 знаков, как у
    /// текста варианта.
    ///
    /// # Errors
    /// Как у [`Session::build`].
    pub fn with_letters(
        variant: &Variant,
        letters: &LetterValues,
        setup: Setup,
    ) -> core::result::Result<Self, BuildError> {
        let linear = LinearModel::build(variant, letters, setup.pade)?;
        let process = ProcessModel::build(variant, letters, BlockOrder::RN);
        Ok(Self { variant: variant.clone(), letters: *letters, setup, linear, process })
    }

    /// Вариант, по которому собрана система.
    #[must_use]
    pub fn variant(&self) -> &Variant {
        &self.variant
    }

    /// Значения букв, с которыми собрана система: у [`Session::with_letters`] — не
    /// те, что в варианте.
    #[must_use]
    pub fn letters(&self) -> &LetterValues {
        &self.letters
    }

    /// Настройки.
    #[must_use]
    pub fn setup(&self) -> Setup {
        self.setup
    }

    /// Линейная система с дробями Паде.
    #[must_use]
    pub fn linear(&self) -> &LinearModel {
        &self.linear
    }

    /// Канал для частотных расчётов: в режиме 1.1 — по дробям Паде. М-B-052.
    fn channel(&self, channel: Channel) -> Result<FreqChannel> {
        Ok(match self.setup.mode {
            Mode::Main => self.linear.frequency(channel)?,
            Mode::Compat11 => self.linear.frequency_pade(channel)?,
        })
    }

    pub(super) fn open(&self) -> Result<FreqChannel> {
        self.channel(Channel::Open(self.setup.opening))
    }

    /// ЛАЧХ и ЛФЧХ разомкнутой системы. FR-CLI-007; М-E-004…006.
    ///
    /// Ветвь фазы — как у панели запасов: в нуле −90° на каждый интегратор и ещё
    /// −180° при отрицательном коэффициенте (М-E-011).
    ///
    /// # Errors
    /// [`TableError`].
    pub fn bode(&self, nodes: &Nodes, cancel: &dyn Cancel) -> Result<Vec<BodeRow>> {
        let channel = self.open()?;
        let last = nodes.omega.iter().fold(0.0, |a: f64, &w| a.max(w));
        let phase = Phase::track(&channel, last, cancel)?;
        let shift = phase.panel_shift();
        let points = whole(freq::bode(&phase, &nodes.omega, cancel)?)?;
        let row = |(&lg, p): (&f64, freq::BodePoint)| BodeRow {
            lg,
            omega: p.omega,
            level: p.level.ok(),
            phase: p.phase.degrees.ok().map(|x| x + shift),
            note: (p.level.err().or(p.phase.degrees.err()))
                .map(PointNote::from)
                .or(unreliable(p.trust, PointNote::ModulusUnreliable))
                .or(unreliable(p.phase.trust, PointNote::PhaseUnreliable)),
        };
        Ok(nodes.lg.iter().zip(points).map(row).collect())
    }

    /// АФХ разомкнутой системы. FR-CLI-008; М-E-002…004.
    ///
    /// # Errors
    /// [`TableError`].
    pub fn nyquist(&self, nodes: &Nodes, cancel: &dyn Cancel) -> Result<Vec<NyquistRow>> {
        let channel = self.open()?;
        let mut rows = Vec::with_capacity(nodes.omega.len());
        for &omega in &nodes.omega {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled.into());
            }
            let p = channel.at(omega)?;
            let value = p.nyquist();
            // ошибка фазы сдвигает точку так же, как ошибка модуля
            let note = value.err().map(PointNote::from);
            rows.push(NyquistRow {
                omega,
                at: value.ok().map(|z| (z.re, z.im)),
                note: note
                    .or(unreliable(p.modulus_trust(), PointNote::ModulusUnreliable))
                    .or(unreliable(p.phase_trust(), PointNote::PhaseUnreliable)),
            });
        }
        Ok(rows)
    }

    /// АЧХ замкнутой системы. FR-CLI-009.
    ///
    /// # Errors
    /// [`TableError`].
    pub fn magnitude(&self, nodes: &Nodes, cancel: &dyn Cancel) -> Result<Vec<MagnitudeRow>> {
        let channel = self.channel(Channel::Closed)?;
        let row = |p: freq::MagnitudePoint| MagnitudeRow {
            omega: p.omega,
            value: p.value.ok(),
            note: (p.value.err().map(PointNote::from))
                .or(unreliable(p.trust, PointNote::ModulusUnreliable)),
        };
        Ok(whole(freq::magnitude(&channel, &nodes.omega, cancel)?)?.into_iter().map(row).collect())
    }

    /// Корни многочлена способом режима. М-C-001.
    pub(super) fn find(&self, p: &Bounded, cancel: &dyn Cancel) -> Result<Roots> {
        let found = match self.setup.mode {
            Mode::Main => roots::find(p, cancel)?,
            Mode::Compat11 => roots::compat::find(p, cancel)?,
        };
        if found.status() == Status::NotConverged {
            return Err(TableError::RootsNotSeparated);
        }
        Ok(found)
    }

    /// Корни замкнутой системы, полюса и нули разомкнутой. Общие множители не
    /// сокращаются (М-B-039). FR-CLI-011; М-C-001, М-C-021.
    ///
    /// # Errors
    /// [`TableError`].
    pub fn roots(&self, cancel: &dyn Cancel) -> Result<RootSet> {
        let (num, den) = self.linear.channel(Channel::Open(self.setup.opening))?;
        Ok(RootSet {
            closed: self.find(self.linear.characteristic(), cancel)?,
            poles: self.find(&den, cancel)?,
            zeros: self.find(&num, cancel)?,
        })
    }

    /// Процесс от нулевого состояния на воздействия варианта. FR-CLI-010.
    ///
    /// Счёт, остановленный раньше конца окна, — не отказ: готовая часть есть, а
    /// причина — в [`Step::stop`].
    ///
    /// # Errors
    /// [`TableError`]: процесс не начался или прерван пользователем.
    pub fn step(&self, plan: &StepPlan, cancel: &dyn Cancel) -> Result<Step> {
        let model = self.process.as_ref().map_err(|e| TableError::Build(e.clone()))?;
        let poles = process::poles(model, self.setup.pade, self.setup.mode, cancel)?;
        let mut notes = Vec::new();
        let to = plan.to.clone().unwrap_or_else(|| {
            let (to, source) = process::duration(model, poles.as_deref());
            if source == DurationSource::NoPoles {
                notes.push(StepNote::DefaultDuration);
            }
            to
        });
        let grid = Grid::new(&RBig::ZERO, &to, plan.intervals)?;
        // Шагов не меньше, чем узлов, а плотный вывод хранит каждый: обычной
        // памяти хватает на 1,2 миллиона
        let mut options = Options::default();
        options.max_bytes *= plan.intervals.div_ceil(1_000_000).clamp(1, 2);
        let settings = Settings {
            mode: self.setup.mode,
            outputs: vec![Quantity::Y, Quantity::Rate],
            dense: true,
            poles,
            options,
            ..Settings::default()
        };
        let Settled { process, out, end } = settle(model, &grid, &settings, &Ask(cancel))?;
        let stop = end.err();
        if let Some(s) = process.sensitivity() {
            notes.push(StepNote::Sensitive { from: s.from, error: s.error });
        }
        if process.step_check() == StepCheck::NoPoles {
            notes.push(StepNote::StepUnchecked);
        }
        if !process.short_pulses().is_empty() {
            notes.push(StepNote::ShortPulses(process.short_pulses().to_vec()));
        }
        Ok(Step {
            t: out.times().to_vec(),
            y: out.column(0).collect(),
            rate: out.column(1).collect(),
            stop,
            notes,
            to: to.to_f64().value(),
            process,
        })
    }

    /// Показатели посчитанного процесса. М-K-090…096; ОД-6.
    ///
    /// Опора — точный предел, если он есть. В основном режиме времена
    /// уточняются между узлами по решению, в режиме 1.1 берутся по узлам.
    ///
    /// # Errors
    /// [`TableError`].
    pub fn step_quality(
        &self,
        step: &Step,
        band: Band,
        cancel: &dyn Cancel,
    ) -> Result<StepIndicators> {
        let state =
            crate::quality::steady_state(step.process.model(), self.setup.pade, step.to, cancel)?;
        // У недосчитанной кривой нет ни хвоста, ни конца
        let steady = if step.stop.is_some() {
            Steady::Absent(quality::Missing::Interrupted)
        } else {
            state.basis()
        };
        let curve = Curve::new(&step.t, &step.y)?;
        let dense = step.process.dense();
        let model = dense.map(|d| {
            ModelFn::new(move |t: f64| d.at(t, Side::At), d.moments().collect::<Vec<_>>())
        });
        let mut quality = quality::step_quality(
            &curve,
            steady,
            band,
            model.as_ref().map(|m| m as &dyn quality::Model),
        );
        let sensitivity = step.process.sensitivity();
        if sensitivity.is_some() {
            quality.distrust();
        }
        Ok(StepIndicators { error: state.error_for(&quality), quality, sensitivity })
    }

    /// Показатели корней характеристического многочлена. М-K-110…112.
    ///
    /// # Errors
    /// [`TableError`].
    pub fn root_quality(&self, cancel: &dyn Cancel) -> Result<RootQuality> {
        let closed = self.find(self.linear.characteristic(), cancel)?;
        let point = |g: &roots::Group| RootPoint {
            z: g.center,
            radius: g.radius,
            multiplicity: g.multiplicity,
            doubtful: g.doubtful,
        };
        let points: Vec<_> = closed.groups().iter().map(point).collect();
        Ok(quality::root_quality(&points)?)
    }

    /// Запасы разомкнутой и пик замкнутой системы в диапазоне `range`.
    /// М-E-011, М-K-100…103.
    ///
    /// # Errors
    /// Только отмена: отказ канала остаётся в своей величине.
    pub fn frequency_quality(&self, range: Range, cancel: &dyn Cancel) -> Result<FrequencyQuality> {
        let closed = self.channel(Channel::Closed);
        let margins = self.open().and_then(|ch| {
            let phase = Phase::track(&ch, range.to(), cancel)?;
            Ok(freq::margins(&phase, range, cancel)?)
        });
        let of_closed = |e: &TableError| e.clone();
        let peak = closed
            .as_ref()
            .map_err(of_closed)
            .and_then(|ch| Ok(freq::peak(ch, range.to(), cancel)?));
        let bandwidth = closed
            .as_ref()
            .map_err(of_closed)
            .and_then(|ch| Ok(freq::bandwidth(ch, range.to(), cancel)?));
        if cancel.is_cancelled() {
            return Err(Error::Cancelled.into());
        }
        Ok(FrequencyQuality { margins, peak, bandwidth })
    }

    /// Все показатели. `step` — уже посчитанный процесс или причина, по которой
    /// его нет. FR-CLI-012.
    ///
    /// # Errors
    /// Только отмена: отказ раздела остаётся в нём.
    pub fn quality(
        &self,
        step: core::result::Result<&Step, TableError>,
        range: Range,
        band: Band,
        cancel: &dyn Cancel,
    ) -> Result<Quality> {
        let frequency = self.frequency_quality(range, cancel)?;
        let step = step.and_then(|s| self.step_quality(s, band, cancel));
        let roots = self.root_quality(cancel);
        for e in [step.as_ref().err(), roots.as_ref().err()].into_iter().flatten() {
            if e.is_cancelled() {
                return Err(e.clone());
            }
        }
        Ok(Quality { frequency, step, roots })
    }
}
