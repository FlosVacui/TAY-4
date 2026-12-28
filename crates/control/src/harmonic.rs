//! Гармоническая линеаризация схемы CONTROL: какой канал и какой закон берутся,
//! сводка по автоколебаниям, области по букве (М-K-040…М-K-043; FR-ANL-005,
//! FR-ANL-006).
//!
//! Сам счёт — в `tay4_core::harmonic`, оно о схеме не знает. Линейная часть,
//! которую видит N, — разомкнутая система в точке x: W_x = R(HW + G).

use core::fmt;

use tay4_core::cancel::Cancel;
use tay4_core::freq::{Channel as FreqChannel, Limit};
use tay4_core::harmonic::{
    self, Cycle, Cycles, Describing, Doubt, Filtering, PlanePoint, StabilityCheck, State, Stretch,
    Verdict,
};
use tay4_core::nonlin::Nonlinearity;
use tay4_core::pade::PadeOrder;
use tay4_core::poly::{Bounded, Poly};
use tay4_core::{Complex, Dd, Tf};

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
    /// MSG-034: закон N несимметричен (чётные степени полинома, несимметричная
    /// ломаная), среднее на входе сдвигается, и ни «есть», ни «нет» для области по
    /// параметру метод не даёт. М-K-043.
    ShiftedMean,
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
            Self::LetterInNonlinearity | Self::ShiftedMean | Self::Calc(_) => "MSG-034",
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
    /// Закон несимметричен, и среднее на входе N сдвигается. Метод ищет колебания
    /// вокруг нуля, поэтому «нет» по нему не вывод. М-K-043.
    pub shifted_mean: bool,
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

/// Участок параметра для показа: соседние участки одного смысла слиты.
/// FR-ANL-006.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    /// Начало.
    pub from: f64,
    /// Конец.
    pub to: f64,
    /// Что на нём.
    pub kind: ZoneKind,
    /// Из чего он слит: где отсутствие доказано, а где проверено в точках.
    pub parts: Vec<Stretch>,
}

/// Смысл участка параметра. Тексты — FR-ANL-006.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZoneKind {
    /// Автоколебания есть: проверено в точках, шаг 1/64 отрезка.
    Present,
    /// Автоколебаний нет: доказано на всём участке.
    Absent,
    /// Автоколебаний нет, но на части участка проверено только в точках.
    AbsentPartly,
    /// Автоколебаний нет в проверенных точках; доказательства нет нигде.
    AbsentAtNodes,
    /// Граница области: не шире 10⁻⁶ отрезка, по одну сторону автоколебания есть,
    /// по другую — нет. Показывается одним числом.
    Border,
    /// Не определено.
    Unknown,
}

/// Наибольшая доля отрезка, которую занимает граница, показанная числом.
const BORDER: f64 = 1e-6;

/// Участки для показа. Доказанное отсутствие и отсутствие, проверенное в точках,
/// чередуются мелко и для читателя не различаются, поэтому сливаются; что
/// доказано, остаётся в [`Zone::parts`]. FR-ANL-006.
#[must_use]
pub fn zones(stretches: &[Stretch]) -> Vec<Zone> {
    let absent = |s: State| matches!(s, State::Absent | State::AbsentAtNodes);
    let width = stretches.first().zip(stretches.last()).map_or(0.0, |(a, b)| b.to - a.from);
    let mut out: Vec<Zone> = Vec::new();
    for (i, s) in stretches.iter().enumerate() {
        if let Some(last) = out.last_mut()
            && last.parts.last().is_some_and(|p| absent(p.state) && absent(s.state))
        {
            last.to = s.to;
            last.parts.push(*s);
            if last.parts.iter().any(|p| p.state != last.parts[0].state) {
                last.kind = ZoneKind::AbsentPartly;
            }
            continue;
        }
        // граница — только между «есть» и «нет»
        let side = |k: Option<usize>| k.and_then(|k| stretches.get(k)).map(|s| s.state);
        let sides = side(i.checked_sub(1)).zip(side(i.checked_add(1)));
        let between = sides.is_some_and(|(a, b)| {
            (a == State::Present && absent(b)) || (absent(a) && b == State::Present)
        });
        let kind = match s.state {
            State::Present => ZoneKind::Present,
            State::Absent => ZoneKind::Absent,
            State::AbsentAtNodes => ZoneKind::AbsentAtNodes,
            State::Unknown if between && s.to - s.from <= BORDER * width => ZoneKind::Border,
            State::Unknown => ZoneKind::Unknown,
        };
        out.push(Zone { from: s.from, to: s.to, kind, parts: vec![*s] });
    }
    out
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

/// N(a) закона схемы: линейная часть не нужна и может не собираться. FR-ANL-005.
///
/// # Errors
/// MSG-007 с параметром N; MSG-035 — N не включена или N(a) не определён.
pub fn describing(variant: &Variant, letters: &LetterValues) -> Result<Describing> {
    let law = law(variant, letters)?;
    if law.is_linear() {
        return Err(HarmonicError::NotIncluded);
    }
    Describing::new(&law).ok_or(HarmonicError::Undefined)
}

/// Потерь в контуре нет: W_x = R(HW + G) — чётная функция p, запаздываний нет, а
/// закон N без памяти. Уравнения такой схемы не меняются при обращении времени,
/// поэтому колебания образуют непрерывное семейство: размах задают начальные условия
/// и воздействия, а не сама схема. Это не автоколебания, какой бы ровной ни была
/// кривая. Пример — 1/p² с насыщением. `links` — W, R, H, G. М-K-124.
#[must_use]
pub fn is_lossless(links: &[Tf; 4], law: &Nonlinearity) -> bool {
    let memoryless = || Describing::new(law).is_some_and(|n| n.is_real());
    if law.is_linear() || links.iter().any(|l| l.delay() != 0.0) || !memoryless() {
        return false;
    }
    let part = |p: &Poly<Dd>| Bounded::from(p.clone());
    let [w, r, h, g] = links.each_ref().map(|l| (part(l.num()), part(l.den())));
    // N·D(−p) чётен тогда и только тогда, когда чётна дробь N/D: сокращать не нужно
    let even = || -> tay4_core::Result<bool> {
        let main = Bounded::product(&[&r.0, &h.0, &w.0, &g.1])?;
        let own = Bounded::product(&[&r.0, &g.0, &h.1, &w.1])?;
        let den = Bounded::product(&[&r.1, &h.1, &w.1, &g.1])?;
        let all = main.add(&own)?.mul(&mirrored(&den)?)?;
        let c = all.flush_noise();
        let top = c.degree();
        Ok(!all.is_zero()
            && c.poly()
                .coeffs()
                .iter()
                .enumerate()
                .all(|(i, x)| (top - i).is_multiple_of(2) || x.is_zero()))
    };
    even().unwrap_or(false)
}

/// D(−p).
fn mirrored(p: &Bounded) -> tay4_core::Result<Bounded> {
    let top = p.degree();
    let sign = |(i, x): (usize, &Dd)| if (top - i).is_multiple_of(2) { *x } else { -*x };
    let c = p.poly().coeffs().iter().enumerate().map(sign).collect();
    Bounded::new(Poly::new(c)?, Poly::new(p.majorant().to_vec())?)
}

/// Значения букв, у которых одна заменена числом `x`.
fn with_letter(letters: &LetterValues, letter: Letter, x: f64) -> Result<LetterValues> {
    let mut l = *letters;
    let slot = match letter {
        Letter::A => &mut l.a,
        Letter::B => &mut l.b,
        Letter::C => &mut l.c,
        Letter::D => &mut l.d,
    };
    *slot = Scalar::try_from(x)?;
    Ok(l)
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
        let describing = describing(variant, letters)?;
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

    /// Закон несимметричен, а линейная часть пропускает постоянную составляющую.
    #[must_use]
    pub fn shifts_mean(&self) -> bool {
        !self.describing.is_odd() && self.channel.limit_at_zero() != Ok(Limit::Zero)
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
        Ok(HarmonicReport { cycles, details, shifted_mean: self.shifts_mean() })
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

    /// Та же схема с усилением линейной части в `k` раз больше: точка области по K,
    /// чтобы спросить об устойчивости или о причине «не определено».
    ///
    /// # Errors
    /// [`HarmonicError::Calc`] — усиление вне диапазона.
    pub fn at_gain(&self, k: f64) -> Result<Self> {
        Ok(Self { channel: self.channel.scaled(k)?, describing: self.describing.clone(), ..*self })
    }

    /// То же для области по букве: схема, где буква равна `x`.
    ///
    /// # Errors
    /// Как у [`HarmonicModel::build`].
    pub fn at_letter(
        variant: &Variant,
        letters: &LetterValues,
        (letter, x): (Letter, f64),
        (mode, pade): (Mode, PadeOrder),
    ) -> Result<Self> {
        Self::build(variant, &with_letter(letters, letter, x)?, mode, pade)
    }

    /// При каких усилениях линейной части автоколебания есть: K меняется в
    /// `from`…`to` раз против схемы. Начало первого участка с автоколебаниями —
    /// наименьшее усиление (ДЗ-2). Ответ относится только к этому отрезку.
    /// Для показа участки сливает [`zones`].
    ///
    /// # Errors
    /// [`HarmonicError::Calc`] — диапазон не положителен или пуст; отмена;
    /// [`HarmonicError::ShiftedMean`].
    pub fn over_gain(&self, from: f64, to: f64, cancel: &dyn Cancel) -> Result<Vec<Stretch>> {
        if self.shifts_mean() {
            return Err(HarmonicError::ShiftedMean);
        }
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
    /// [`HarmonicError::LetterInNonlinearity`]; [`HarmonicError::ShiftedMean`];
    /// [`HarmonicError::Calc`].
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
        let at = |x: f64| with_letter(letters, letter, x);
        let first = Self::build(variant, &at(from)?, mode, pade)?;
        if first.shifts_mean() {
            return Err(HarmonicError::ShiftedMean);
        }
        let first = if classical { first.classical() } else { first };
        let last = channel(variant, &at(to)?, mode, pade)?;
        let limit = harmonic::search_limit(&first.channel).max(harmonic::search_limit(&last));
        let make = |x: f64| channel(variant, &at(x)?, mode, pade);
        harmonic::existence(from, to, make, &first.describing, limit, cancel)
    }
}

impl HarmonicReport {
    /// Вывод: автоколебания есть, доказано, что их нет, или не определено. При
    /// сдвиге среднего «нет» не бывает: [`HarmonicReport::shifted_mean`].
    #[must_use]
    pub fn verdict(&self) -> Verdict {
        match self.cycles.verdict() {
            Verdict::Absent if self.shifted_mean => Verdict::Undetermined,
            v => v,
        }
    }
}

#[cfg(test)]
mod tests;
