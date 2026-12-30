//! Показатели качества системы CONTROL: опора y∞, Kкр по букве A, отметки на
//! частотных графиках (`k2_analysis.md`, М-K-090, М-K-113, М-K-123).
//!
//! Сами показатели считает [`tay4_core::quality`]: там нет ни звеньев, ни
//! воздействий. Здесь — то, что без схемы не узнать.

use core::f64::consts::PI;

use tay4_core::cancel::Cancel;
use tay4_core::pade::PadeOrder;
use tay4_core::poly::{Reduced, reduce_ratio};
use tay4_core::quality::{self, Critical, Indicator, LocusNode, Missing, Steady, StepQuality};
use tay4_core::routh::{Degeneracy, NodePoly, routh};
use tay4_core::{Bounded, Dd, EPS_ZERO, ETA, Error};

use crate::error::BuildError;
use crate::linear::{Channel, CharacteristicFamily, Opening};
use crate::process::ProcessModel;
use crate::response::Response;
use crate::scheme::{BlockOrder, Position};
use crate::signal::Signal;
use crate::value::Scalar;
use crate::variant::{LetterValues, Variant};

/// Отказ расчёта: сборка системы или ядро (отмена, корни в узлах негодны).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QualityError {
    /// Система не собралась.
    Build(BuildError),
    /// Отказ ядра; [`Error::Cancelled`] — отмена.
    Core(Error),
}

impl From<BuildError> for QualityError {
    fn from(e: BuildError) -> Self {
        Self::Build(e)
    }
}

impl From<Error> for QualityError {
    fn from(e: Error) -> Self {
        Self::Core(e)
    }
}

/// Установившийся режим линейной системы. М-K-090.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteadyState {
    /// y∞ — точный предел выхода при всех четырёх воздействиях.
    pub output: Indicator,
    /// f∞ — предел задания.
    pub reference: Indicator,
    /// Установившаяся ошибка ε = 100·(f∞ − y∞)/|f∞|, %.
    pub error: Indicator,
}

impl SteadyState {
    /// Опора для [`quality::step_quality`]: точный предел; хвост, если предела
    /// нет из-за нелинейности или воздействия; отказ у неустойчивой системы.
    /// М-K-090, М-K-095.
    #[must_use]
    pub fn basis(&self) -> Steady {
        match self.output {
            Ok(y) => Steady::Exact(y),
            Err(Missing::Nonlinear | Missing::NoInputLimit) => Steady::Tail,
            Err(reason) => Steady::Absent(reason),
        }
    }

    /// Установившаяся ошибка ε, %, для панели: по точному пределу, а если его
    /// нет — по y∞ из показателей кривой (опора — хвост). М-K-090, FR-QLT-001.
    ///
    /// # Errors
    /// Причина, по которой нет задания или y∞.
    pub fn error_for(&self, quality: &StepQuality) -> Indicator {
        match self.output {
            Ok(_) => self.error,
            Err(_) => quality::steady_error(self.reference?, quality.y_inf?),
        }
    }
}

/// Постоянное значение, к которому воздействие приходит на окне [0; `end`].
/// М-F-006.
///
/// Граница позже конца окна не считается: ступенька типа 4 до 100 с на окне
/// 10 с — постоянный сигнал, а не ноль.
fn limit(s: &Signal, end: f64) -> Indicator {
    let p = s.params().map(|x| x.value());
    let none = Err(Missing::NoInputLimit);
    // уровень после фронта `at`
    let on = |at: f64, level: f64| if at <= end { level } else { 0.0 };
    match s.kind() {
        1 => {
            let [a0, a1, a2, bound, ..] = p;
            let bounded = bound.abs() > ETA;
            let clip = |x: f64| if bounded { x.clamp(-bound.abs(), bound.abs()) } else { x };
            match if a2 == 0.0 { a1 } else { a2 } {
                0.0 => Ok(clip(a0)),
                lead if bounded => Ok(if lead > 0.0 { bound.abs() } else { -bound.abs() }),
                _ => none,
            }
        }
        2 if p[0] == 0.0 || p[1] == 0.0 => Ok(0.0),
        2 if p[1] > 0.0 => Ok(p[0]),
        3 => {
            let wave = |i: usize| match (p[i], p[i + 1]) {
                (0.0, _) => Ok(0.0),
                (a, 0.0) => Ok(a * tay4_core::math::sin(p[i + 2])),
                _ => none,
            };
            Ok(wave(0)? + wave(3)? + wave(6)?)
        }
        4 => Ok(if p[0] >= end { p[1] } else { 0.0 }),
        5 if p[1] == 0.0 => Ok(0.0),
        6 => Ok(on(p[1], p[0])),
        7 if p[0] == 0.0 || p[1] >= end => Ok(0.0),
        8 if p[0] == 0.0 || p[1] / 2.0 >= end => Ok(p[0]),
        9 => Ok(if p[2] <= end && p[2] + p[1] > end { p[0] / p[1] } else { 0.0 }),
        10 if p[0] == 0.0 => Ok(0.0),
        _ => none,
    }
}

/// С какого момента воздействие постоянно на окне [0; `end`]; причина — оно меняется
/// и в конце окна. У экспоненты (тип 2) — когда до предела осталось e⁻¹⁰.
fn constant_from(s: &Signal, end: f64) -> Indicator {
    limit(s, end)?;
    let p = s.params().map(|x| x.value());
    let passed = |at: f64| if at <= end { at.max(0.0) } else { 0.0 };
    match s.kind() {
        1 => Ok(s.limit_edges().into_iter().filter(|t| *t <= end).fold(0.0, f64::max)),
        2 if p[0] != 0.0 && p[1] > 0.0 && 10.0 / p[1] > end => Err(Missing::NoInputLimit),
        2 if p[0] != 0.0 && p[1] > 0.0 => Ok(10.0 / p[1]),
        4 => Ok(passed(p[0])),
        6 => Ok(passed(p[1])),
        9 => Ok(passed(p[2]).max(passed(p[2] + p[1]))),
        _ => Ok(0.0),
    }
}

/// С какого момента все четыре воздействия постоянны до конца окна [0; `end`].
/// Только с него колебания выхода — свои, а не вынужденные. М-F-006, R-4.3c-31.
///
/// # Errors
/// [`Missing::NoInputLimit`] — воздействие меняется и в конце окна.
pub fn inputs_constant_from(process: &ProcessModel, end: f64) -> Indicator {
    let signals = Position::SIGNALS.into_iter().filter_map(|p| process.signal(p));
    signals
        .filter(|s| !silent(s, end))
        .try_fold(0.0, |all: f64, s| Ok(all.max(constant_from(s, end)?)))
}

/// Система на границе устойчивости: правых корней нет, но есть корни на оси.
/// Установившегося значения у неё нет, как и у неустойчивой, но выход не растёт сам
/// собой. По дроби Паде порядка `pade`. М-K-090, R-4.3c-33.
///
/// # Errors
/// Как у [`steady_state`].
pub fn is_on_boundary(
    process: &ProcessModel,
    pade: PadeOrder,
    cancel: &dyn Cancel,
) -> Result<bool, Error> {
    let r = routh(&Loop::new(process, pade)?.d, cancel)?;
    Ok(r.count.right == 0 && r.count.axis > 0)
}

/// Обратная связь единичная: H(0) = 1. Только тогда f∞ − y∞ — ошибка регулирования,
/// а не просто отличие выхода от задания. R-4.3c-32.
#[must_use]
pub fn has_unit_feedback(process: &ProcessModel) -> bool {
    let [_, _, h, _] = process.links();
    let last = |p: &tay4_core::Poly<Dd>| p.coeffs().last().copied().unwrap_or(Dd::ZERO);
    let (num, den) = (last(h.num()), last(h.den()));
    !den.is_zero() && num == den
}

/// Воздействие тождественно нулевое на окне: в переходный процесс не входит.
fn silent(s: &Signal, end: f64) -> bool {
    let p = s.params().map(|x| x.value());
    match s.kind() {
        1 => p[..3] == [0.0; 3],
        2 => p[0] == 0.0 || p[1] == 0.0,
        3 => p[0] == 0.0 && p[3] == 0.0 && p[6] == 0.0,
        4 | 5 => p[1] == 0.0,
        6 | 7 => p[0] == 0.0 || p[1] > end,
        9 => p[0] == 0.0 || p[2] > end,
        _ => p[0] == 0.0,
    }
}

/// Многочлены четырёх звеньев с дробью Паде и характеристический.
struct Loop {
    /// P₀, P_G, P_H, P_f (М-B-035) и числитель y/v схемы «R» (М-B-041).
    parts: [Bounded; 5],
    d: Bounded,
}

impl Loop {
    /// По звеньям процесса: буквы C и D подставлены (М-B-014), в линейной
    /// сборке они — нули.
    fn new(process: &ProcessModel, pade: PadeOrder) -> Result<Self, Error> {
        let [w, r, h, g] = process.links();
        let ((nw, dw), (nr, dr)) = (w.with_pade(pade)?, r.with_pade(pade)?);
        let ((nh, dh), (ng, dg)) = (h.with_pade(pade)?, g.with_pade(pade)?);
        let parts = [
            Bounded::product(&[&dr, &dw, &dh, &dg])?,
            Bounded::product(&[&nr, &ng, &dh, &dw])?,
            Bounded::product(&[&nr, &nw, &nh, &dg])?,
            Bounded::product(&[&nr, &nw, &dg, &dh])?,
            Bounded::product(&[&nw, &dr, &dg, &dh])?,
        ];
        let d = parts[0].add(&parts[1])?.add(&parts[2])?;
        Ok(Self { parts, d })
    }

    /// Числитель канала от входа к y; знаменатель — D. М-B-041.
    fn numerator(&self, input: Position, order: BlockOrder) -> Result<Bounded, Error> {
        let [p0, pg, ph, pf, pv] = &self.parts;
        Ok(match (input, order) {
            (Position::InG, _) => p0.add(pg)?,
            (Position::InZ, _) => ph.neg(),
            (Position::InV, BlockOrder::RN) => pv.clone(),
            _ => pf.clone(),
        })
    }
}

/// Предел канала в нуле и его дополнение до единицы: (n₀/d₀, (d₀ − n₀)/d₀).
/// М-K-003.
///
/// Дополнение, неотличимое от нуля (М-B-003), — точный ноль: у астатической
/// системы ошибки нет, а не 10⁻³⁰.
fn channel_limit(num: &Bounded, d: &Bounded) -> Result<Indicator<(Dd, Dd)>, Error> {
    let (num, den) = match reduce_ratio(&num.reduce_degree(), &d.reduce_degree()) {
        Reduced::Ratio { num, den, .. } => (num, den),
        Reduced::ZeroNumerator => return Ok(Ok((Dd::ZERO, Dd::ONE))),
        Reduced::ZeroDenominator => return Err(Error::ZeroPolynomial),
    };
    let last = |b: &Bounded| {
        let i = b.degree();
        (b.poly().coeffs()[i], b.majorant()[i])
    };
    let ((n, mn), (d, md)) = (last(&num), last(&den));
    if d.abs() <= Dd::from(EPS_ZERO * md) {
        // интегратор, который в канале не сокращается
        return Ok(Err(Missing::Unstable));
    }
    let rest = d - n;
    let rest = if rest.abs() <= Dd::from(EPS_ZERO * (md + mn)) { Dd::ZERO } else { rest };
    Ok(Ok((n.checked_div(d)?, rest.checked_div(d)?)))
}

/// Установившееся значение и ошибка: точный предел каналов f, g, v, z → y при
/// фактических воздействиях на окне [0; `end`]. М-K-003, М-K-090, М-F-019.
///
/// Предел есть только у линейной асимптотически устойчивой системы.
/// Устойчивость проверяется Раусом по дроби Паде порядка `pade`. Корни D в нуле
/// допустимы, если во всех действующих каналах они сокращаются: на выходе их
/// не видно.
///
/// # Errors
/// [`Error::Cancelled`]; [`Error::RangeLow`], [`Error::RangeHigh`] —
/// коэффициенты вне диапазона; [`Error::ZeroPolynomial`] — D ≡ 0 (М-B-034).
pub fn steady_state(
    process: &ProcessModel,
    pade: PadeOrder,
    end: f64,
    cancel: &dyn Cancel,
) -> Result<SteadyState, Error> {
    let signal = |p: Position| process.signal(p).filter(|s| !silent(s, end));
    let reference = signal(Position::InF).map_or(Ok(0.0), |s| limit(s, end));
    let absent = |reason| SteadyState { output: Err(reason), reference, error: Err(reason) };
    if !process.nonlinearity().is_linear() {
        return Ok(absent(Missing::Nonlinear));
    }
    let system = Loop::new(process, pade)?;
    let r = routh(&system.d, cancel)?;
    if r.count.right > 0 || r.count.axis > r.zero_roots {
        return Ok(absent(Missing::Unstable));
    }
    // y∞ и f∞ − y∞ складываются отдельно: разность близких чисел теряла бы
    // разряды
    let (mut output, mut error) = (Dd::ZERO, Dd::ZERO);
    let mut reason = None;
    for input in Position::SIGNALS {
        let Some(s) = signal(input) else { continue };
        let num = system.numerator(input, process.block_order())?;
        match (channel_limit(&num, &system.d)?, limit(s, end)) {
            // неустойчивость важнее: без неё нет и опоры по хвосту
            (Err(e), _) => return Ok(absent(e)),
            (_, Err(e)) => reason = Some(e),
            (Ok((gain, rest)), Ok(level)) => {
                output = output + gain * level;
                error = if input == Position::InF {
                    error + rest * level
                } else {
                    error - gain * level
                };
            }
        }
    }
    if let Some(reason) = reason {
        return Ok(absent(reason));
    }
    let finite = |x: Dd| if x.is_finite() { Ok(x.to_f64()) } else { Err(Missing::NotFinite) };
    let error = reference.and_then(|f| {
        if f == 0.0 { Err(Missing::ZeroReference) } else { finite(error / f.abs().into() * 100.0) }
    });
    Ok(SteadyState { output: finite(output), reference, error })
}

/// Kкр по букве A в основном режиме: пересечения уточняются по собранной
/// системе. М-K-113, М-K-114.
///
/// `nodes` — корни характеристического многочлена в узлах сетки A, посчитанные
/// при тех же `letters` и `pade`. В режиме совместимости 1.1 —
/// [`quality::compat::critical`]: ему система не нужна.
///
/// # Errors
/// [`QualityError::Build`] — система не собралась при значении A между узлами
/// (кроме MSG-011: при 1 + K = 0 корень уходит через бесконечность, это
/// [`Critical::escapes`]);
/// остальное — [`quality::critical`].
pub fn critical_gain(
    variant: &Variant,
    letters: &LetterValues,
    pade: PadeOrder,
    nodes: &[LocusNode],
    cancel: &dyn Cancel,
) -> Result<Critical, QualityError> {
    let family = CharacteristicFamily::new(variant, pade);
    let system = |a: f64| {
        let letters = LetterValues { a: Scalar::try_from(a)?, ..*letters };
        match family.beyond(&letters) {
            Ok(d) => Ok(NodePoly::Poly(d)),
            // D ≡ 0 при этом A: корней нет ни у него, ни рядом в пределе
            Err(BuildError::DirectLoop(_)) => Ok(NodePoly::Degenerate(Degeneracy::Declared)),
            Err(e) => Err(e.into()),
        }
    };
    quality::critical(nodes, system, cancel)
}

/// Частотный график, на котором ставится отметка. М-K-123.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FrequencyPlot {
    /// ЛАЧХ канала: x — ω, y — 20·lg|W|, дБ.
    Bode(Channel),
    /// Годограф Найквиста разомкнутой системы: x — Re W, y — Im W.
    Nyquist(Opening),
    /// АЧХ замкнутой системы: x — ω, y — |Φ|.
    Magnitude,
}

/// Событие, у которого есть отметка. М-K-123.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FrequencyMark {
    /// Частота среза ωс: |W| = 1.
    Cutoff,
    /// Критическая частота ω180.
    Critical,
    /// Резонансная частота ωр замкнутой системы.
    Resonance,
    /// Полоса пропускания ωп замкнутой системы.
    Bandwidth,
}

/// Координаты отметки в единицах графика. М-K-123.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkPoint {
    /// Абсцисса.
    pub x: f64,
    /// Ордината.
    pub y: f64,
}

/// Наибольшее отклонение события от своего условия, рад: дальше отметка
/// принадлежит другой кривой. Это доля пикселя (Д-Г); для среза — 10⁻³ дБ.
const ON_CURVE: f64 = 1e-4;

/// Координаты отметки события частоты `omega`. М-K-123.
///
/// Ордината всегда берётся из изображённого канала, поэтому резонанс Φ на
/// разомкнутой ЛАЧХ стоит на кривой W. Срез и ω180 проверяются: если на этой
/// кривой |W| ≠ 1 или W не на отрицательной полуоси (частоту нашли для другой
/// точки размыкания), отметки нет — [`Missing::NotOnCurve`]. Та же причина у
/// событий, которым на графике не место: резонанс на годографе, полоса
/// пропускания вне АЧХ, срез на замкнутой характеристике.
///
/// # Errors
/// Как у [`Response::at`].
pub fn frequency_mark(
    response: &Response,
    plot: FrequencyPlot,
    mark: FrequencyMark,
    omega: f64,
) -> Result<Indicator<MarkPoint>, Error> {
    use FrequencyMark::{Bandwidth, Critical, Cutoff, Resonance};
    let channel = match plot {
        FrequencyPlot::Bode(channel) => channel,
        FrequencyPlot::Nyquist(opening) => Channel::Open(opening),
        FrequencyPlot::Magnitude => Channel::Closed,
    };
    let shown = match plot {
        FrequencyPlot::Bode(Channel::Open(_)) => matches!(mark, Cutoff | Critical | Resonance),
        FrequencyPlot::Bode(_) => mark == Resonance,
        FrequencyPlot::Nyquist(_) => matches!(mark, Cutoff | Critical),
        FrequencyPlot::Magnitude => matches!(mark, Resonance | Bandwidth),
    };
    let value = response.at(omega)?.channel(channel)?.value()?;
    let Some(value) = value.filter(|v| shown && !v.is_zero()) else {
        return Ok(Err(Missing::NotOnCurve));
    };
    // уровень и угол — без перевода в f64: модуль может в него не поместиться
    let level = 20.0 * value.log10_abs();
    let belongs = match mark {
        Cutoff => level.abs() <= 10.0 * ON_CURVE,
        Critical => PI - value.arg().abs() <= ON_CURVE,
        Resonance | Bandwidth => true,
    };
    if !belongs {
        return Ok(Err(Missing::NotOnCurve));
    }
    Ok(Ok(match plot {
        FrequencyPlot::Bode(_) => MarkPoint { x: omega, y: level },
        FrequencyPlot::Nyquist(_) => {
            let z = value.to_complex()?;
            MarkPoint { x: z.re, y: z.im }
        }
        FrequencyPlot::Magnitude => MarkPoint { x: omega, y: value.to_complex()?.abs() },
    }))
}

#[cfg(test)]
mod tests;
