//! Гармоническая линеаризация: коэффициент N(a) и автоколебания замкнутого
//! контура «линейная часть — нелинейность» (М-K-040…М-K-043).
//!
//! О схеме модуль не знает: на входе характеристика [`Nonlinearity`] и канал
//! [`Channel`] — та часть контура, которую видит нелинейность. Обратная связь
//! отрицательная: автоколебание — решение W(jω)·N(a) = −1. Порядок работы:
//! 1. [`Describing::new`] — формулы N(a);
//! 2. [`cycles`] — все решения; что доказать нельзя, возвращается областью;
//! 3. [`stability`] — устойчивость решения по числу правых корней;
//! 4. [`filtering`] — чего стоит само приближение первой гармоникой;
//! 5. [`existence`] — при каких значениях параметра автоколебания есть.
//!
//! [`Nonlinearity`]: crate::nonlin::Nonlinearity

mod corner;
mod curves;
mod describing;
mod family;
mod interval;
mod quadrature;
mod search;
mod stability;

pub use curves::{
    AMPLITUDES, FREQUENCIES, PlanePoint, gain_curve, hodograph, threshold_scale, view_radius,
};
pub use describing::Describing;
pub use family::{State, Stretch, absent_between, existence};
pub use quadrature::{Harmonics, describing_by_quadrature, harmonics};
pub use stability::{
    CycleStability, Doubt, Filtering, StabilityCheck, TRUSTED_DISTORTION, filtering, right_roots,
    stability,
};

use crate::cancel::Cancel;
use crate::complex::Complex;
use crate::error::{Error, Result};
use crate::freq::Channel;

/// Автоколебание по первой гармонике: решение W(jω)·N(a) = −1. М-K-042.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cycle {
    /// Амплитуда a на входе нелинейности.
    pub amplitude: f64,
    /// Граница ошибки амплитуды.
    pub amplitude_error: f64,
    /// Частота ω, рад/с.
    pub omega: f64,
    /// Граница ошибки частоты.
    pub omega_error: f64,
    /// N(a).
    pub gain: Complex,
}

/// Почему область не разобрана.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cause {
    /// Кривые касаются или почти касаются: сколько здесь решений — ни одного,
    /// одно или два, — неотличимо от ошибки счёта.
    Unresolved,
    /// Решение неотличимо от порога срабатывания (ближе 10⁻⁹): N там ещё не
    /// определён. Так ведёт себя интегратор с двухпозиционным реле — процесс
    /// переключается ровно на пороге, a = h.
    Threshold,
    /// Решения заполняют линию: частоту или амплитуду задают начальные условия.
    Continuum,
    /// Исчерпан бюджет поиска или найдено больше тысячи решений: дальше по
    /// частоте не искали.
    Budget,
}

/// Область частот и амплитуд, о которой поиск ничего не утверждает.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    /// Частоты, рад/с.
    pub omega: (f64, f64),
    /// Амплитуды; верхняя граница бывает бесконечной.
    pub amplitude: (f64, f64),
    /// Причина.
    pub cause: Cause,
}

/// Вывод поиска.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    /// Автоколебания есть.
    Present,
    /// Автоколебаний нет ни на какой частоте и ни при какой амплитуде: доказано.
    Absent,
    /// Не найдены, но доказательство неполное: есть неразобранные области или
    /// проверен не весь диапазон частот.
    Undetermined,
}

/// Ответ поиска автоколебаний. М-K-042.
#[derive(Clone, Debug, PartialEq)]
pub struct Cycles {
    /// Решения по возрастанию частоты, затем амплитуды.
    pub found: Vec<Cycle>,
    /// Неразобранные области. Пусто — на `checked` других решений нет.
    pub unresolved: Vec<Region>,
    /// Диапазон частот, на который распространяется ответ, рад/с. Нижний край 0
    /// и верхний ∞ — доказано для всех частот.
    pub checked: (f64, f64),
}

impl Cycles {
    /// Вывод.
    #[must_use]
    pub fn verdict(&self) -> Verdict {
        if !self.found.is_empty() {
            Verdict::Present
        } else if self.is_complete() {
            Verdict::Absent
        } else {
            Verdict::Undetermined
        }
    }

    /// Других решений нет ни на какой частоте.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.unresolved.is_empty() && self.checked == (0.0, f64::INFINITY)
    }
}

/// Верхняя частота поиска для [`cycles`], если своей нет. М-K-042.
///
/// Без запаздывания предел не нужен: поиск сам кончается на частоте, выше
/// которой решений нет доказуемо. С запаздыванием решений бывает бесконечно
/// много, а у канала равных степеней такой частоты нет: предел — не меньше 10³
/// рад/с и в тысячу раз выше самого быстрого корня канала.
#[must_use]
pub fn search_limit(channel: &Channel) -> f64 {
    if channel.longest_delay() == 0.0 && channel.dominated_beyond(channel, 1.0).is_some() {
        return f64::MAX;
    }
    let fastest = channel.root_scale().map_or(0.0, |r| r.1);
    (1e3 * fastest).clamp(1e3, 1e300)
}

/// Все автоколебания контура: решения W(jω)·N(a) = −1 с 0 < ω ≤ `up_to` при
/// любой амплитуде. М-K-042.
///
/// `up_to` нужен только каналам, у которых решений бесконечно много
/// (запаздывание) или предел не доказать; у остальных поиск сам находит
/// частоту, выше которой решений нет, если она не больше `up_to`.
///
/// # Errors
/// [`Error::OutOfDomain`] — `up_to` не положителен; [`Error::Cancelled`].
pub fn cycles(
    channel: &Channel,
    law: &Describing,
    up_to: f64,
    cancel: &dyn Cancel,
) -> Result<Cycles> {
    if !(up_to > 0.0 && up_to.is_finite()) {
        return Err(Error::OutOfDomain);
    }
    let mut search = search::Search::new(search::Plant::One(channel), law, false, cancel);
    let checked = search.run(up_to)?.unwrap_or((0.0, 0.0));
    Ok(search.finish(checked))
}

#[cfg(test)]
mod tests;
