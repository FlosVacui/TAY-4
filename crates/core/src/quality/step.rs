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

/// Хвост кривой — диагностика. Она есть и тогда, когда показателей нет.
/// М-K-090, М-K-095.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tail {
    /// Среднее последних 5 % узлов.
    pub mean: f64,
    /// Дрейф: |среднее предыдущих 5 % узлов / y∞ − 1|; если точного y∞ нет —
    /// относительно `mean`.
    pub drift: Indicator,
    /// Среднее отличается от точного предела больше чем на 0,1 полосы:
    /// расхождение надо показать.
    pub deviates: bool,
}

/// Показатели переходного процесса. М-K-090…096.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepQuality {
    /// Опора y∞; `None` — до выбора опоры дело не дошло. При [`Basis::Tail`]
    /// все числа — «по хвосту»: установившееся значение угадано, и на коротком
    /// окне они могут быть неверны, даже если процесс «установился».
    pub basis: Option<Basis>,
    /// По узлам или по модели.
    pub method: Method,
    /// Установившееся значение y∞.
    pub y_inf: Indicator,
    /// σ и yмакс — «по окну»: процесс не установился, и дальше кривая может
    /// подняться выше.
    pub by_window: bool,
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
    /// Хвост кривой; `None`, если кривая не годится.
    pub tail: Option<Tail>,
}

impl StepQuality {
    /// Кривая гарантирована не до конца окна: убрать всё, что взято с неё. Остаётся
    /// только точный предел — он считается по схеме. Наибольшее значение и время
    /// регулирования зависят от всей кривой, даже если стоят до сомнительного места.
    /// М-F-016.
    pub fn distrust(&mut self) {
        let exact = self.basis == Some(Basis::Exact);
        let y_inf = if exact { self.y_inf } else { Err(Missing::Unreliable) };
        *self = Self { y_inf, ..Self::absent(self.basis, Missing::Unreliable) };
    }

    /// Ни одного показателя, у всех одна причина.
    fn absent(basis: Option<Basis>, reason: Missing) -> Self {
        Self {
            basis,
            method: Method::Nodes,
            by_window: false,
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

/// Установившаяся ошибка ε = 100·(f∞ − y∞)/|f∞|, %, при любой опоре y∞. Для
/// линейной системы без потери разрядов её даёт точный предел канала. М-K-090.
///
/// # Errors
/// [`Missing::ZeroReference`] — f∞ = 0; [`Missing::NotFinite`].
pub fn steady_error(reference: f64, y_inf: f64) -> Indicator {
    if reference == 0.0 {
        return Err(Missing::ZeroReference);
    }
    finite(100.0 * ((reference - y_inf) / reference.abs()))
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
///   которые уже произошли, они верны; σ и yмакс — «по окну»
///   ([`StepQuality::by_window`]) и только если вершина выше y∞ уже пройдена.
///
/// Если наибольшее значение выше y∞ и стоит в последней точке, вершина ещё
/// впереди: σ и yмакс нет при любом статусе.
#[must_use]
pub fn step_quality(
    curve: &Curve,
    steady: Steady,
    band: Band,
    model: Option<&dyn Model>,
) -> StepQuality {
    let mean = curve.tail_mean();
    let exact = if let Steady::Exact(y) = steady { Some(y) } else { None };
    let tail = mean.ok().map(|mean| Tail {
        mean,
        drift: curve.drift(exact.unwrap_or(mean)),
        deviates: exact.is_some_and(|y| ((mean - y) / y).abs() > 0.1 * band.0),
    });
    let (basis, y_inf) = match steady {
        Steady::Exact(y) => (Basis::Exact, Ok(y)),
        Steady::Tail => (Basis::Tail, mean),
        Steady::Absent(reason) => return StepQuality { tail, ..StepQuality::absent(None, reason) },
    };
    let measured = |model| {
        let profile = y_inf.and_then(|y| Ok((y, Profile::new(curve, y, model)?)));
        match profile {
            Ok((y, p)) => measure(basis, y, &p, band),
            // точный ноль известен, хотя нормировать на него нельзя
            Err(Missing::NearZero) if exact.is_some() => {
                StepQuality { y_inf, ..StepQuality::absent(Some(basis), Missing::NearZero) }
            }
            Err(reason) => StepQuality::absent(Some(basis), reason),
        }
    };
    let first = measured(model);
    // отказ модели посреди счёта: все числа — одним методом
    let q = if model.is_some() && first.method == Method::Nodes { measured(None) } else { first };
    StepQuality { tail, ..q }
}

/// Наибольшее значение в последней точке при хвостовой опоре: превышение до 1 %
/// — ошибка самой опоры (допустимый дрейф), а не будущая вершина.
const TAIL_ERROR: f64 = 0.01;

/// Вершина: превышение над y∞ и наибольшее значение. М-K-091, М-K-095.
fn top(basis: Basis, trust: Indicator<()>, p: &Profile<'_>) -> Indicator<(f64, f64)> {
    let (top, at_end) = p.maximum();
    let passed = p.highest_peak(MIN_OVERSHOOT);
    if at_end && top.excess > MIN_OVERSHOOT {
        // шум опоры — не вершина: в σ идут только пройденные максимумы
        return if basis == Basis::Tail && top.excess <= TAIL_ERROR {
            Ok((passed.map_or(0.0, |x| x.excess), top.value))
        } else {
            Err(Missing::MaximumAtEdge)
        };
    }
    // Без установления вершина должна быть уже пройдена: у кривой, которая ещё не
    // дошла до y∞, σ = 0 было бы неверно.
    if passed.is_none() {
        trust?;
    }
    Ok((if top.excess > MIN_OVERSHOOT { top.excess } else { 0.0 }, top.value))
}

fn measure(basis: Basis, y_inf: f64, p: &Profile<'_>, band: Band) -> StepQuality {
    let trust = p.settled(Band::FIVE.0, basis);
    if let (Basis::Tail, Err(reason)) = (basis, trust) {
        return StepQuality { method: p.method(), ..StepQuality::absent(Some(basis), reason) };
    }
    let first = p.first_peak(MIN_OVERSHOOT);
    let top = top(basis, trust, p);
    // σ есть, а вершины внутри окна нет: наибольшее — на его краю
    let no_peak = match top {
        Ok((0.0, _)) => Missing::NoOvershoot,
        Ok(_) => Missing::MaximumAtEdge,
        Err(reason) => reason,
    };
    let settled = p.settled(band.0, basis);
    let settling_time = settled.map(|()| p.last_exit(band.0).time);
    let rise = p.first_rise(0.9).zip(p.first_rise(0.1)).map(|(t90, t10)| t90 - t10);
    StepQuality {
        basis: Some(basis),
        y_inf: Ok(y_inf),
        by_window: trust.is_err() && top.is_ok(),
        y_max: top.map(|x| x.1),
        overshoot: top.and_then(|x| finite(100.0 * x.0)),
        peak_time: first.map(|x| x.time).ok_or(no_peak),
        rise_time: rise.ok_or(Missing::LevelNotReached),
        settling_time,
        oscillations: settling_time.map(|t| p.oscillations(band.0, t)),
        settled,
        tail: None,
        // последним: метод мог смениться при уточнении пересечений
        method: p.method(),
    }
}
