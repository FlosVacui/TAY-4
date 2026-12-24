//! Показатели переходного процесса (М-K-085, М-K-090…097, М-K-122).

use super::curve::MIN_OVERSHOOT;
use super::{Curve, Indicator, Method, Missing, Model, Profile, finite};

/// Полоса установления: доля y∞ в интервале (0; 1). М-K-122.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band(f64);

impl Band {
    /// ±5 % — по умолчанию.
    pub const FIVE: Self = Self(0.05);
    /// ±2 %.
    pub const TWO: Self = Self(0.02);

    /// Полоса; значение вне (0; 1) заменяется на 5 %. М-K-122.
    #[must_use]
    pub fn new(band: f64) -> Self {
        if band > 0.0 && band < 1.0 { Self(band) } else { Self::FIVE }
    }

    /// Доля y∞.
    #[must_use]
    pub fn value(self) -> f64 {
        self.0
    }
}

impl Default for Band {
    fn default() -> Self {
        Self::FIVE
    }
}

/// Что известно об установившемся значении до расчёта. М-K-090.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Steady {
    /// Точный предел канала при фактическом воздействии.
    Exact(f64),
    /// Предела нет или модель неизвестна: опора — среднее хвоста.
    Tail,
    /// Показателей нет вовсе: система неустойчива ([`Missing::Unstable`]),
    /// счёт прерван ([`Missing::Interrupted`]) и подобное.
    Absent(Missing),
}

/// Опора y∞. М-K-090, М-K-095.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Basis {
    /// Точный предел.
    Exact,
    /// Среднее последних 5 % узлов.
    Tail,
}

/// Среднее последних 5 % узлов рядом с точным пределом — диагностика.
/// М-K-090.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tail {
    /// Среднее.
    pub mean: f64,
    /// Оно отличается от точного предела больше чем на 0,1 полосы: расхождение
    /// надо показать.
    pub deviates: bool,
}

/// Показатели переходного процесса. М-K-090…096.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepQuality {
    /// Опора y∞; `None` — до выбора опоры дело не дошло.
    pub basis: Option<Basis>,
    /// По узлам или по модели.
    pub method: Method,
    /// Установившееся значение y∞.
    pub y_inf: Indicator,
    /// Наибольшее значение в сторону y∞.
    pub y_max: Indicator,
    /// Перерегулирование σ, %.
    pub overshoot: Indicator,
    /// Время первого максимума tм, с.
    pub peak_time: Indicator,
    /// Время нарастания tн от 10 до 90 %, с.
    pub rise_time: Indicator,
    /// Время регулирования tр, с.
    pub settling_time: Indicator,
    /// Число колебаний N.
    pub oscillations: Indicator<usize>,
    /// Статус «установился» в выбранной полосе или причина.
    pub settled: Indicator<()>,
    /// Среднее хвоста; `None`, если опора и есть хвост или кривая не годится.
    pub tail: Option<Tail>,
}

impl StepQuality {
    /// Ни одного показателя, у всех одна причина.
    fn absent(basis: Option<Basis>, reason: Missing) -> Self {
        Self {
            basis,
            method: Method::Nodes,
            y_inf: Err(reason),
            y_max: Err(reason),
            overshoot: Err(reason),
            peak_time: Err(reason),
            rise_time: Err(reason),
            settling_time: Err(reason),
            oscillations: Err(reason),
            settled: Err(reason),
            tail: None,
        }
    }
}

/// Показатели переходного процесса по кривой. М-K-090…097, М-K-122.
///
/// `model` — та же кривая между узлами. С ней tм, σ, tн и tр уточняются решением
/// уравнений, без неё берутся по узлам (М-K-094). Время отсчитывается от начала
/// оси t.
///
/// Полоса меняет только tр, N, статус и пометку хвоста. Можно ли верить
/// остальным числам, решает полоса 5 %, какой бы ни была выбранная:
/// - **опора — хвост, процесс не установился:** среднее хвоста — не
///   установившееся значение, показателей нет;
/// - **опора — точный предел, процесс не установился:** tм и tн — события,
///   которые уже произошли, они верны. σ и yмакс верны, только если вершина уже
///   пройдена; иначе окно кончилось раньше неё, и числа нет.
#[must_use]
pub fn step_quality(
    curve: &Curve,
    steady: Steady,
    band: Band,
    model: Option<&dyn Model>,
) -> StepQuality {
    let (basis, y_inf) = match steady {
        Steady::Exact(y) => (Basis::Exact, Ok(y)),
        Steady::Tail => (Basis::Tail, curve.tail_mean()),
        Steady::Absent(reason) => return StepQuality::absent(None, reason),
    };
    let measured = |model| {
        let profile = y_inf.and_then(|y| Ok((y, Profile::new(curve, y, model)?)));
        match profile {
            Ok((y, p)) => measure(curve, basis, y, &p, band),
            Err(reason) => StepQuality::absent(Some(basis), reason),
        }
    };
    let first = measured(model);
    // отказ модели посреди счёта: все числа — одним методом
    if model.is_some() && first.method == Method::Nodes { measured(None) } else { first }
}

fn measure(curve: &Curve, basis: Basis, y_inf: f64, p: &Profile<'_>, band: Band) -> StepQuality {
    let trust = p.settled(Band::FIVE.0);
    if let (Basis::Tail, Err(reason)) = (basis, trust) {
        return StepQuality { method: p.method(), ..StepQuality::absent(Some(basis), reason) };
    }
    let first = p.first_peak(MIN_OVERSHOOT);
    let (top, at_end) = p.maximum();
    // вершина пройдена: превышение есть, и кривая после него пошла вниз
    let passed = match trust {
        Err(reason) if first.is_none() || at_end => Err(reason),
        _ => Ok(()),
    };
    let sigma = if top.excess < MIN_OVERSHOOT { 0.0 } else { 100.0 * top.excess };
    let settled = p.settled(band.0);
    let settling_time = settled.map(|()| p.last_exit(band.0).time);
    let rise = p.first_rise(0.9).zip(p.first_rise(0.1)).map(|(t90, t10)| t90 - t10);
    let mean = curve.tail_mean().ok().filter(|_| basis == Basis::Exact);
    StepQuality {
        basis: Some(basis),
        y_inf: Ok(y_inf),
        y_max: passed.map(|()| top.value),
        overshoot: passed.and_then(|()| finite(sigma)),
        peak_time: first.map(|x| x.time).ok_or(trust.err().unwrap_or(Missing::NoOvershoot)),
        rise_time: rise.ok_or(Missing::LevelNotReached),
        settling_time,
        oscillations: settling_time.map(|t| p.oscillations(band.0, t)),
        settled,
        tail: mean.map(|mean| {
            let deviates = ((mean - y_inf) / y_inf).abs() > 0.1 * band.0;
            Tail { mean, deviates }
        }),
        // последним: метод мог смениться при уточнении пересечений
        method: p.method(),
    }
}
