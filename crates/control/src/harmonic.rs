//! Гармоническая линеаризация схемы CONTROL: какой канал и какой закон берутся,
//! сводка по автоколебаниям, области по букве (М-K-040…М-K-043; FR-ANL-005,
//! FR-ANL-006).
//!
//! Сам счёт — в `tay4_core::harmonic`, оно о схеме не знает. Линейная часть,
//! которую видит N, — разомкнутая система в точке x: W_x = R(HW + G).

use core::fmt;

use tay4_core::Complex;
use tay4_core::cancel::Cancel;
use tay4_core::freq::Channel as FreqChannel;
use tay4_core::harmonic::{
    self, Cycle, Cycles, Describing, Doubt, Filtering, PlanePoint, StabilityCheck, Stretch, Verdict,
};
use tay4_core::nonlin::Nonlinearity;
use tay4_core::pade::PadeOrder;

use crate::calc::Mode;
use crate::error::{BadElement, BuildError};
use crate::linear::{Channel, LinearModel, Opening};
use crate::link::{Substitution, params};
use crate::scheme::Position;
use crate::value::{Letter, Scalar, Value};
use crate::variant::{LetterValues, Variant};

/// У стольких первых по частоте решений считаются устойчивость и фильтрация: у
/// канала с запаздыванием решений бывают сотни.
pub const DETAILED: usize = 40;

/// Почему гармонической линеаризации нет.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum HarmonicError {
    /// Схема не собралась.
    Build(BuildError),
    /// MSG-035: нелинейность N не включена (тип 1).
    NotIncluded,
    /// MSG-035: N(a) не определён ни при какой амплитуде.
    Undefined,
    /// MSG-034: область по букве не строится: буква входит в параметры N.
    LetterInNonlinearity,
    /// MSG-034: отказ счёта, в том числе отмена.
    Calc(tay4_core::Error),
}

impl HarmonicError {
    /// Номер сообщения каталога.
    #[must_use]
    pub const fn message(&self) -> &'static str {
        match self {
            Self::Build(e) => e.message(),
            Self::NotIncluded | Self::Undefined => "MSG-035",
            Self::LetterInNonlinearity | Self::Calc(_) => "MSG-034",
        }
    }
}

impl fmt::Display for HarmonicError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl core::error::Error for HarmonicError {}

impl From<BuildError> for HarmonicError {
    fn from(e: BuildError) -> Self {
        Self::Build(e)
    }
}

impl From<tay4_core::Error> for HarmonicError {
    fn from(e: tay4_core::Error) -> Self {
        Self::Calc(e)
    }
}

/// Результат.
pub type Result<T> = core::result::Result<T, HarmonicError>;

/// Автоколебание с оценками. FR-ANL-006.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CycleDetails {
    /// Амплитуда на входе N и частота.
    pub cycle: Cycle,
    /// W(jω) — место на плоскости.
    pub place: Option<Complex>,
    /// Устойчивость; `None` — решение дальше [`DETAILED`] первых.
    pub stability: Option<StabilityCheck>,
    /// Чего стоит приближение первой гармоникой.
    pub filtering: Option<Filtering>,
}

impl CycleDetails {
    /// Мере фильтра можно верить: она не больше порога и линейная часть
    /// устойчива. У объекта с правыми полюсами мера мала и у режима, от которого
    /// процесс уходит, поэтому подтверждением она там не служит. М-K-043.
    #[must_use]
    pub fn is_trusted(&self) -> bool {
        let unstable = |s: &StabilityCheck| s.doubt == Some(Doubt::UnstablePlant);
        self.filtering.is_some_and(|f| f.is_trusted())
            && self.stability.as_ref().is_some_and(|s| !unstable(s))
    }
}

/// Ответ окна «Гармоническая линеаризация». FR-ANL-006.
#[derive(Clone, Debug, PartialEq)]
pub struct HarmonicReport {
    /// Решения, неразобранные области, проверенный диапазон частот.
    pub cycles: Cycles,
    /// Подробности решений `cycles.found` в том же порядке.
    pub details: Vec<CycleDetails>,
}

/// Кривые окна «Гармоническая линеаризация». FR-ANL-006, М-K-042.
#[derive(Clone, Debug, PartialEq)]
pub struct HarmonicCurves {
    /// −1/N(a), параметр — амплитуда.
    pub gain: Vec<PlanePoint>,
    /// W(jω), параметр — частота.
    pub hodograph: Vec<PlanePoint>,
    /// Радиус круга показа: точки за ним не рисуются.
    pub radius: f64,
}

/// Линейная часть и нелинейность схемы для гармонической линеаризации.
#[derive(Clone, Debug)]
pub struct HarmonicModel {
    channel: FreqChannel,
    describing: Describing,
    other_scheme: bool,
}

/// Закон N выбранного варианта. Буквы подставляются все четыре, как в процессе:
/// в линейной сборке N не участвует. М-B-014, М-B-031.
fn law(variant: &Variant, letters: &LetterValues) -> Result<Nonlinearity> {
    let record = variant.selected(Position::N);
    let values = params(record, letters, Substitution::Process).map(|p| p.number.value());
    Nonlinearity::new(record.kind(), values).map_err(|e| {
        let bad = BadElement { position: Position::N, kind: record.kind(), param: e.param };
        BuildError::BadElements(vec![bad]).into()
    })
}

/// Канал точки x: в основном режиме запаздывания точные.
fn channel(
    variant: &Variant,
    letters: &LetterValues,
    mode: Mode,
    pade: PadeOrder,
) -> Result<FreqChannel> {
    let model = LinearModel::build(variant, letters, pade)?;
    let x = Channel::Open(Opening::X);
    Ok(match mode {
        Mode::Main => model.frequency(x),
        Mode::Compat11 => model.frequency_pade(x),
    }?)
}

impl HarmonicModel {
    /// Снимок схемы. М-K-001, FR-ANL-005, FR-ANL-006.
    ///
    /// # Errors
    /// Отказы сборки, в том числе MSG-007 с параметром N и MSG-013 —
    /// линейной части нет; MSG-035 — N не включена или N(a) не определён.
    pub fn build(
        variant: &Variant,
        letters: &LetterValues,
        mode: Mode,
        pade: PadeOrder,
    ) -> Result<Self> {
        let law = law(variant, letters)?;
        if law.is_linear() {
            return Err(HarmonicError::NotIncluded);
        }
        let describing = Describing::new(&law).ok_or(HarmonicError::Undefined)?;
        // C и D в звене линейная сборка заменяет нулём, а процесс — значением
        let letter = |v: &Value| matches!(v.letter(), Some(Letter::C | Letter::D));
        let other_scheme =
            Position::LINKS.iter().any(|&p| variant.selected(p).params().iter().any(letter));
        Ok(Self { channel: channel(variant, letters, mode, pade)?, describing, other_scheme })
    }

    /// То же по классическим формулам, без полосы реле δ: числа ручного расчёта
    /// (ДЗ-2). С процессом сравнивать надо [`HarmonicModel::build`].
    #[must_use]
    pub fn classical(&self) -> Self {
        let same = || self.describing.clone();
        let describing = Describing::classical(self.describing.law()).unwrap_or_else(same);
        Self { channel: self.channel.clone(), describing, ..*self }
    }

    /// Буквы C или D стоят в звене W, R, H или G: здесь они — нули (ОВ-А-8), а в
    /// процессе — свои значения. Панель обязана предупредить: процесс считает
    /// другую схему.
    #[must_use]
    pub fn differs_from_process(&self) -> bool {
        self.other_scheme
    }

    /// Линейная часть W_x.
    #[must_use]
    pub fn channel(&self) -> &FreqChannel {
        &self.channel
    }

    /// N(a). FR-ANL-005.
    #[must_use]
    pub fn describing(&self) -> &Describing {
        &self.describing
    }

    /// Все автоколебания, их устойчивость и точность метода. М-K-042, М-K-043.
    ///
    /// # Errors
    /// [`HarmonicError::Calc`] — отмена.
    pub fn report(&self, cancel: &dyn Cancel) -> Result<HarmonicReport> {
        let (ch, law) = (&self.channel, &self.describing);
        let cycles = harmonic::cycles(ch, law, harmonic::search_limit(ch), cancel)?;
        let detail = |(i, &cycle): (usize, &Cycle)| -> Result<CycleDetails> {
            let near = i < DETAILED;
            let stability =
                if near { Some(harmonic::stability(ch, law, &cycles, i, cancel)?) } else { None };
            Ok(CycleDetails {
                cycle,
                place: ch.at(cycle.omega).ok().and_then(|p| p.nyquist().ok()),
                stability,
                filtering: near.then(|| harmonic::filtering(ch, law, &cycle)).flatten(),
            })
        };
        let details = cycles.found.iter().enumerate().map(detail).collect::<Result<Vec<_>>>()?;
        Ok(HarmonicReport { cycles, details })
    }

    /// Кривые −1/N(a) и W(jω) и круг показа. М-K-042.
    #[must_use]
    pub fn curves(&self, report: &HarmonicReport) -> HarmonicCurves {
        let gain = harmonic::gain_curve(&self.describing);
        let hodograph = harmonic::hodograph(&self.channel);
        let found: Vec<Complex> = report.details.iter().filter_map(|d| d.place).collect();
        let radius = harmonic::view_radius(&gain, &hodograph, &found);
        HarmonicCurves { gain, hodograph, radius }
    }

    /// При каких усилениях линейной части автоколебания есть: K меняется в
    /// `from`…`to` раз против схемы. Начало первого участка с автоколебаниями —
    /// наименьшее усиление (ДЗ-2). Ответ относится только к этому отрезку.
    ///
    /// # Errors
    /// [`HarmonicError::Calc`] — диапазон не положителен или пуст; отмена.
    pub fn over_gain(&self, from: f64, to: f64, cancel: &dyn Cancel) -> Result<Vec<Stretch>> {
        if from <= 0.0 {
            return Err(tay4_core::Error::OutOfDomain.into());
        }
        let scaled = |k: f64| Ok(self.channel.scaled(k)?);
        let limit = harmonic::search_limit(&self.channel);
        harmonic::existence(from, to, scaled, &self.describing, limit, cancel)
    }

    /// При каких значениях буквы автоколебания есть: область существования по τ
    /// (ДЗ-2). `classical` — «по формуле», без полосы δ; иначе — «по закону
    /// процесса». Ответ относится только к отрезку: «ни при каком τ» без его
    /// границ не пишется. М-K-042.
    ///
    /// Если буква входит в коэффициенты линейно (постоянная времени или
    /// усиление), отсутствие доказано для всего участка, а не только в узлах.
    ///
    /// # Errors
    /// Как у [`HarmonicModel::build`];
    /// [`HarmonicError::LetterInNonlinearity`]; [`HarmonicError::Calc`].
    pub fn over_letter(
        variant: &Variant,
        letters: &LetterValues,
        (letter, from, to): (Letter, f64, f64),
        (mode, pade): (Mode, PadeOrder),
        classical: bool,
        cancel: &dyn Cancel,
    ) -> Result<Vec<Stretch>> {
        if variant.selected(Position::N).params().iter().any(|v| v.letter() == Some(letter)) {
            return Err(HarmonicError::LetterInNonlinearity);
        }
        let at = |x: f64| {
            let mut l = *letters;
            let slot = match letter {
                Letter::A => &mut l.a,
                Letter::B => &mut l.b,
                Letter::C => &mut l.c,
                Letter::D => &mut l.d,
            };
            *slot = Scalar::try_from(x)?;
            Ok::<_, HarmonicError>(l)
        };
        let first = Self::build(variant, &at(from)?, mode, pade)?;
        let first = if classical { first.classical() } else { first };
        let last = channel(variant, &at(to)?, mode, pade)?;
        let limit = harmonic::search_limit(&first.channel).max(harmonic::search_limit(&last));
        let make = |x: f64| channel(variant, &at(x)?, mode, pade);
        harmonic::existence(from, to, make, &first.describing, limit, cancel)
    }
}

impl HarmonicReport {
    /// Вывод: автоколебания есть, доказано, что их нет, или не определено.
    #[must_use]
    pub fn verdict(&self) -> Verdict {
        self.cycles.verdict()
    }
}

#[cfg(test)]
mod tests;
