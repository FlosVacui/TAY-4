//! Частотные характеристики: точка, развёрнутая фаза, пересечения, запасы
//! (М-E-001…М-E-011).
//!
//! Схемы системы модуль не знает. Вход — [`Channel`]: отношение двух сумм
//! слагаемых P(p)·e^(−τp); одиночная передаточная функция [`crate::Tf`] —
//! частный случай. Порядок работы:
//! 1. [`Channel::at`] — значение в точке: модуль, уровень, координаты
//!    Найквиста и Попова, причина, если значения нет;
//! 2. [`Phase`] — развёрнутая фаза: по корням или продолжением;
//! 3. [`bode`], [`magnitude`], [`nyquist`] — кривые на сетках;
//! 4. [`crossings`], [`frequency_table`], [`margins`], [`peak`],
//!    [`bandwidth`] — частоты.
//!
//! # Как ищутся частоты
//! На каждом участке функция раскладывается в ряд Тейлора вместе с границей
//! ошибки. По ряду доказывается, что корня нет, или что функция монотонна, или
//! что монотонна её производная порядка m; иначе участок делится. Поэтому пара
//! близких корней и касание не теряются, а сетка на ответ не влияет. Место,
//! где доказать ничего нельзя, возвращается участком [`Gap`].

mod arc;
mod cancel;
mod curve;
mod events;
mod isolate;
mod model;
mod phase;
mod search;
mod series;

pub(crate) use arc::{Arc, Arcs, ORIGIN_TERMS, OriginSide, RealPlaces};
pub use curve::{
    BodePoint, Curve, Field, MARK_LIMIT, MIN_MARK, MagnitudePoint, Nyquist, NyquistPoint, bode,
    bode_cursor, bode_grid, magnitude, magnitude_grid, mark_series, nyquist, semicircle_tick,
};
pub use events::{
    Absence, AxisLine, Critical, Crossing, Crossings, Cut, FrequencyTable, Margins, Peak,
    PeakPlace, Range, bandwidth, crossings, frequency_table, margins, peak,
};
pub use model::{Channel, MAX_ORDER, Term};
pub use phase::{MAX_STEPS, Phase};

use crate::complex::{Complex, ComplexDd};
use crate::math::{LN_10, log1p};
use crate::poly::Scaled;
use crate::tf::Trust;

/// Почему у точки нет величины. Закрытый список для ADR-0004.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PointCode {
    /// Неустранимый полюс: нет ни значения, ни уровня, ни фазы. §8, код 1.
    Pole,
    /// |M| = 0: координаты и модуль — нули, но уровень −∞, а фазы нет. §8,
    /// код 2.
    ZeroModulus,
    /// Числитель или знаменатель меньше ошибки счёта, а кратность нуля не
    /// подтверждена: значение неизвестно. §8.
    Undetermined,
    /// ωτ больше предела f64. М-B-050.
    DelayOverflow,
    /// Величина больше предела f64. Уровень и фаза при этом могут быть.
    Overflow,
}

/// Причина, по которой участок частот не разрешён.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cause {
    /// Не хватило бюджета подшагов или точности: события внутри возможны.
    Unresolved,
    /// Точки участка недостоверны (|ωτ| > 2⁵⁰) и в поиск не входят. О-15.
    Untrusted,
}

/// Участок частот, рад/с, на котором поиск ничего не утверждает. ОМ-E-6.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    /// Начало.
    pub from: f64,
    /// Конец.
    pub to: f64,
    /// Причина.
    pub cause: Cause,
}

/// Что найдено. ОМ-E-6.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Found<T> {
    /// Одиночное событие.
    At(T),
    /// Условие выполнено на всём участке: одной частоты нет.
    Interval {
        /// Начало, рад/с.
        from: f64,
        /// Конец, рад/с.
        to: f64,
    },
    /// Событий нет.
    None(Absence),
}

/// Ответ поиска. М-E-010, ОМ-E-6.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome<T> {
    /// Первое подходящее событие.
    pub found: Found<T>,
    /// Неразрешённые участки **до** найденного события; если события нет — на
    /// всём диапазоне. Непустой список — поиск неполный.
    pub gaps: Vec<Gap>,
}

/// Собирает участки по возрастанию; перекрытые и соседние сливаются.
fn merged(mut gaps: Vec<Gap>) -> Vec<Gap> {
    gaps.sort_by(|a, b| a.from.total_cmp(&b.from));
    let mut out: Vec<Gap> = Vec::new();
    for g in gaps {
        match out.last_mut().filter(|last| last.to >= g.from && last.cause == g.cause) {
            Some(last) => last.to = last.to.max(g.to),
            None => out.push(g),
        }
    }
    out
}

impl<T> Outcome<T> {
    /// Все частоты до ответа проверены. М-E-011.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.gaps.is_empty()
    }

    /// Одиночное событие, если оно найдено.
    #[must_use]
    pub fn value(&self) -> Option<&T> {
        match &self.found {
            Found::At(v) => Some(v),
            _ => None,
        }
    }
}

/// Предел канала при ω → 0⁺. М-K-003.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit {
    /// Конечный ненулевой, со знаком.
    Finite(f64),
    /// Ноль: у числителя остался множитель p.
    Zero,
    /// Полюс в нуле.
    Infinite,
}

/// Нуль или полюс канала на мнимой оси: оставшиеся кратности. §8.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisPoint {
    /// Частота, рад/с.
    pub omega: f64,
    /// Кратность нуля.
    pub zeros: usize,
    /// Кратность полюса.
    pub poles: usize,
}

/// Направления сторон в точке: по ним фаза находит номер оборота.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sides {
    num: Complex,
    den: Complex,
    /// Направление F без вынесенной задержки.
    value: ComplexDd,
    /// В точке общий нуль числителя и знаменателя: взяты пределы слева.
    common_zero: bool,
}

const NO_SIDES: Sides =
    Sides { num: Complex::ZERO, den: Complex::ZERO, value: ComplexDd::ZERO, common_zero: false };

/// Значение канала в точке jω. М-E-002…М-E-004.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    omega: f64,
    value: Result<Scaled, PointCode>,
    phase: Trust,
    modulus: Trust,
    /// Относительная ошибка значения: c_n·u_d·(B_N/|N| + B_D/|D|).
    error: f64,
    /// |F|² − 1, если модули числителя и знаменателя близки.
    excess: Option<f64>,
    sides: Sides,
}

impl Point {
    /// Частота, рад/с.
    #[must_use]
    pub fn omega(&self) -> f64 {
        self.omega
    }

    /// Значение с двоичным порядком; у изолированного нуля — ноль. М-E-002.
    ///
    /// # Errors
    /// Причина отсутствия значения.
    pub fn value(&self) -> Result<Scaled, PointCode> {
        self.value
    }

    /// Код точки: 0 — регулярная, 1 — значения нет, 2 — |M| = 0. М-E-004.
    #[must_use]
    pub fn code(&self) -> u8 {
        match self.value {
            Ok(v) if v.is_zero() => 2,
            Ok(_) => 0,
            Err(_) => 1,
        }
    }

    /// Достоверность модуля, уровня и координат. М-E-003.
    #[must_use]
    pub fn modulus_trust(&self) -> Trust {
        self.modulus
    }

    /// Достоверность фазы и координат. М-B-050.
    #[must_use]
    pub fn phase_trust(&self) -> Trust {
        self.phase
    }

    /// Граница относительной ошибки счёта: c_n·u_d·κ_c, κ_c = B_N/|N| + B_D/|D|
    /// по мажоранте B_P(ω) = Σ|a_k|ω^(m−k). М-E-002, ПД-1. Если она больше
    /// 10⁻⁹, точка получает пометку [`Trust::Unreliable`].
    #[must_use]
    pub fn error(&self) -> f64 {
        self.error
    }

    /// Координаты Найквиста (U; V). М-E-004.
    ///
    /// # Errors
    /// Причина отсутствия; [`PointCode::Overflow`] — вне f64.
    pub fn nyquist(&self) -> Result<Complex, PointCode> {
        self.value?.to_complex().map_err(PointCode::from)
    }

    /// Координаты Попова (U; ωV). М-E-004.
    ///
    /// # Errors
    /// Как у [`Point::nyquist`].
    pub fn popov(&self) -> Result<Complex, PointCode> {
        let z = self.nyquist()?;
        let v = self.omega * z.im;
        if v.is_finite() { Ok(Complex::new(z.re, v)) } else { Err(PointCode::Overflow) }
    }

    /// Модуль |M|. М-E-004.
    ///
    /// # Errors
    /// Как у [`Point::nyquist`].
    pub fn modulus(&self) -> Result<f64, PointCode> {
        let z = self.value?;
        let a = crate::math::ldexp(z.mantissa().abs(), z.exponent());
        if a.is_finite() { Ok(a) } else { Err(PointCode::Overflow) }
    }

    /// Уровень L = 20·lg|M|, дБ. М-E-004.
    ///
    /// Около единицы — через log1p(|F|² − 1), иначе — разность логарифмов с
    /// порядком: уровень есть и там, где модуль не помещается в f64.
    ///
    /// # Errors
    /// Причина отсутствия; [`PointCode::ZeroModulus`] — уровень −∞.
    pub fn level(&self) -> Result<f64, PointCode> {
        let z = self.value?;
        if z.is_zero() {
            return Err(PointCode::ZeroModulus);
        }
        if let Some(x) = self.excess.filter(|x| x.abs() < 0.5) {
            return Ok(10.0 / LN_10 * log1p(x));
        }
        Ok(20.0 * z.log10_abs())
    }

    /// Почему в точке нет фазы.
    fn no_phase(&self) -> Option<PointCode> {
        match self.value {
            Err(code) => Some(code),
            Ok(z) if z.is_zero() => Some(PointCode::ZeroModulus),
            Ok(_) => None,
        }
    }
}

/// Развёрнутая фаза в точке. М-E-005, М-E-006.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhaseValue {
    /// Фаза, градусы, или причина её отсутствия.
    pub degrees: Result<f64, PointCode>,
    /// Недостоверна — если |ωτ| > 2⁵⁰ или номер оборота не подтверждён.
    pub trust: Trust,
}

#[cfg(test)]
mod tests;
