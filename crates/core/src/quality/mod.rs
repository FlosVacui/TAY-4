//! Показатели качества: переходный процесс, корни, критическое значение
//! параметра (`k2_analysis.md`, М-K-085, 090…099, 110…114, 122).
//!
//! Модуль общий для программ ТАУ-3: о звеньях, буквах и воздействиях он не
//! знает. На входе — готовые кривая и корни:
//! - [`Curve`] — столбцы t, y и признаки узлов; [`Model`] — та же кривая между
//!   узлами, если модель известна;
//! - [`RootPoint`] — «значение, радиус, кратность, метка»;
//! - [`LocusNode`] — корни при одном значении параметра.
//!
//! **У показателя без значения есть причина** — [`Missing`], закрытый список.
//! NaN, бесконечность и ноль вместо «нет» не выдаются (NFR-ACC-004).
//!
//! Методы 1.1 — правые прямоугольники и линейная интерполяция Kкр — в
//! [`compat`]. Частотные показатели считает частотный модуль.

pub mod compat;
mod critical;
mod curve;
mod integral;
mod roots;
mod step;

pub(crate) use critical::stands_on_axis;
pub use critical::{
    Boundary, Critical, Crossing, Direction, Escape, LocusNode, StepView, critical, survey,
};
pub use curve::{Curve, Exit, Method, Model, ModelFn, Peak, Profile};
pub use integral::{IntegralSource, Integrals, integrals_of_record, integrals_of_state};
pub use roots::{Counts, Estimate, RootPoint, RootQuality, RootSide, damping, root_quality};
pub use step::{Band, Basis, Steady, StepQuality, Tail, steady_error, step_quality};

/// Почему у показателя нет значения. Список закрыт: текст к каждой причине
/// выбирает интерфейс. М-K-085, М-K-095, М-K-097, М-K-114.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Missing {
    /// Меньше 10 узлов («мало точек»); у интегралов — меньше двух точек.
    TooFewPoints,
    /// Есть соседняя пара tᵢ ≤ tᵢ₋₁ («время не возрастает»).
    TimeNotIncreasing,
    /// В данных NaN или бесконечность, либо результат вне диапазона f64.
    NotFinite,
    /// |y∞| < 10⁻⁹ («установившееся значение близко к нулю»).
    NearZero,
    /// Линейная система не асимптотически устойчива: y∞ не существует.
    Unstable,
    /// Счёт процесса прерван: кривая неполна.
    Interrupted,
    /// «Процесс не установился»: последний выход из полосы — в последних 10 %
    /// узлов.
    LateExit,
    /// «Процесс не установился»: среднее предыдущих 5 % узлов отличается от y∞
    /// больше чем на 0,2 полосы.
    Drift,
    /// «Процесс не установился»: в конце окна кривая уходит от точного y∞ и по
    /// своему наклону вышла бы из полосы. М-K-095.
    Departing,
    /// Кривая не дошла до 90 % установившегося значения («время нарастания не
    /// определено»).
    LevelNotReached,
    /// Максимума выше установившегося значения нет.
    NoOvershoot,
    /// Наибольшее значение выше y∞ стоит на краю окна: вершины внутри него нет.
    MaximumAtEdge,
    /// Нелинейность включена: точного предела нет.
    Nonlinear,
    /// Воздействие не стремится к постоянному значению.
    NoInputLimit,
    /// Задание стремится к нулю: ошибку не с чем сравнить.
    ZeroReference,
    /// Корней нет или они не найдены.
    NoRoots,
    /// Слева от мнимой оси корней нет: колебательность не определена.
    NoLeftRoots,
    /// Колебаний нет (μ = 0), и у затухания за период нет периода.
    NoOscillation,
    /// «Корни не пересекают мнимую ось в заданном диапазоне».
    NoCrossing,
    /// Пересечения внутри диапазона нет, но на его краю лежит граница
    /// устойчивости: значение даёт [`Critical::edge`].
    BoundaryAtEdge,
    /// Пересечение или касание оси возможно, но не определено: сетку надо
    /// сгустить. См. [`Critical::unresolved`].
    Unresolved,
    /// Незатухающая пара ±jω не сходит с оси при любом значении параметра:
    /// границы устойчивости нет, и сгущать сетку бесполезно. См.
    /// [`Critical::undamped`].
    UndampedPair,
    /// Точка события не лежит на изображённой кривой.
    NotOnCurve,
    /// Кривая к этому времени уже не гарантирована: второй расчёт с ней разошёлся.
    /// М-F-016.
    Unreliable,
}

impl Missing {
    /// Все причины.
    pub const ALL: [Self; 24] = [
        Self::TooFewPoints,
        Self::TimeNotIncreasing,
        Self::NotFinite,
        Self::NearZero,
        Self::Unstable,
        Self::Interrupted,
        Self::LateExit,
        Self::Drift,
        Self::Departing,
        Self::LevelNotReached,
        Self::NoOvershoot,
        Self::MaximumAtEdge,
        Self::Nonlinear,
        Self::NoInputLimit,
        Self::ZeroReference,
        Self::NoRoots,
        Self::NoLeftRoots,
        Self::NoOscillation,
        Self::NoCrossing,
        Self::BoundaryAtEdge,
        Self::Unresolved,
        Self::UndampedPair,
        Self::NotOnCurve,
        Self::Unreliable,
    ];
}

/// Показатель: значение или причина, по которой его нет.
pub type Indicator<T = f64> = Result<T, Missing>;

/// Конечное число или [`Missing::NotFinite`].
fn finite(x: f64) -> Indicator {
    if x.is_finite() { Ok(x) } else { Err(Missing::NotFinite) }
}

#[cfg(test)]
mod tests;
