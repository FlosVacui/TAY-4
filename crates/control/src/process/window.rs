//! Окно процесса и сетка выдачи (М-F-001, М-F-002).

use std::sync::Arc;

use tay4_core::axis::nice_axis;
use tay4_core::cancel::Cancel;
use tay4_core::ode::{resolution, round_ratio};
use tay4_core::pade::PadeOrder;
use tay4_core::poly::RBig;
use tay4_core::roots::{self, Group, Status};
use tay4_core::{Bounded, Complex, Dd, Error};

use crate::calc::Mode;
use crate::process::ProcessModel;
use crate::process::error::{Halt, ProcessError, Result};

/// Наибольшая правая граница окна, с. М-F-001.
const MAX_TIME: f64 = 50.0;

/// Корень характеристического многочлена и радиус круга, в котором лежит точный.
/// М-C-017.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pole {
    /// Значение.
    pub value: Complex,
    /// Радиус круга; ноль — значение точное.
    pub radius: f64,
}

impl From<&Group> for Pole {
    /// Группа корней: центр и круг, в котором лежат все её корни. М-C-018.
    fn from(group: &Group) -> Self {
        Self { value: group.center, radius: group.radius }
    }
}

/// Корни характеристического многочлена системы, по которой идёт процесс.
/// Запаздывание заменено дробью Паде; без запаздываний это в точности собственные
/// значения для проверки шага РК4 ([`crate::Settings::poles`]). Режим 1.1 ищет
/// корни своим методом. М-F-001, М-F-011.
///
/// Многочлен строится по звеньям процесса: в них подставлены и буквы C, D.
/// `None` — корни не разделены или коэффициенты вне диапазона: длительность тогда
/// берётся запасная, и на графике это надо отметить.
///
/// # Errors
/// [`ProcessError::Cancelled`].
pub fn poles(
    model: &ProcessModel,
    pade: PadeOrder,
    mode: Mode,
    cancel: &dyn Cancel,
) -> Result<Option<Vec<Pole>>> {
    let found = characteristic(model, pade).and_then(|d| match mode {
        Mode::Main => roots::find(&d, cancel),
        Mode::Compat11 => roots::compat::find(&d, cancel),
    });
    match found {
        Err(Error::Cancelled) => Err(ProcessError::Cancelled),
        Ok(r) if r.status() == Status::Ready => {
            Ok(Some(r.groups().iter().map(Pole::from).collect()))
        }
        _ => Ok(None),
    }
}

/// D = d_R·d_W·d_H·d_G + n_R·n_G·d_H·d_W + n_R·n_W·n_H·d_G. М-B-035, М-B-036.
fn characteristic(model: &ProcessModel, pade: PadeOrder) -> tay4_core::Result<Bounded> {
    let part = |i: usize| model.links()[i].with_pade(pade);
    let [(nw, dw), (nr, dr), (nh, dh), (ng, dg)] = [part(0)?, part(1)?, part(2)?, part(3)?];
    let open = dr.mul(&dw)?.mul(&dh)?.mul(&dg)?;
    let local = nr.mul(&ng)?.mul(&dh)?.mul(&dw)?;
    let main = nr.mul(&nw)?.mul(&nh)?.mul(&dg)?;
    open.add(&local)?.add(&main)
}

impl From<Complex> for Pole {
    fn from(value: Complex) -> Self {
        Self { value, radius: 0.0 }
    }
}

/// Откуда взялась длительность. М-F-001.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DurationSource {
    /// По корням: 6/|m| при m < −0,6, иначе 10 с.
    Poles,
    /// N включена: 10 с.
    Nonlinear,
    /// Корни не найдены: 10 с, это надо отметить на графике.
    NoPoles,
}

/// Длительность нового окна [0; T], с, и её источник. М-F-001, М-K-050.
///
/// `poles` — корни характеристического многочлена с дробями Паде: ответ
/// [`poles()`]; `None` — поиск не сошёлся. При включённой N корни не нужны.
///
/// T = max(0,1; RoundEven(60/|m|)/10) при m = max Re p < −0,6, иначе 10 с.
#[must_use]
pub fn duration(model: &ProcessModel, poles: Option<&[Pole]>) -> (RBig, DurationSource) {
    let ten = RBig::from(10);
    if !model.nonlinearity().is_linear() {
        return (ten, DurationSource::Nonlinear);
    }
    let known = poles.filter(|p| !p.is_empty() && p.iter().all(|p| p.value.is_finite()));
    let Some(poles) = known else {
        return (ten, DurationSource::NoPoles);
    };
    let m = poles.iter().fold(f64::NEG_INFINITY, |a, p| a.max(p.value.re));
    let limit = RBig::from(-3) / RBig::from(5);
    let tenths = RBig::try_from(m).ok().filter(|m| *m < limit).map(|m| {
        // Частное меньше 100: отказать деление не может.
        round_ratio(&RBig::from(60), &-m).unwrap_or(0).max(1)
    });
    (tenths.map_or(ten.clone(), |n| RBig::from(n) / ten), DurationSource::Poles)
}

/// Границы, введённые человеком: упорядочить, отрицательную левую заменить нулём
/// без сдвига правой, правую ограничить 50 с. `None` — выбор отменяется: правая
/// граница не больше нуля или отрезок пуст. М-F-001; О-2.
#[must_use]
pub fn clamp_range(from: &RBig, to: &RBig) -> Option<(RBig, RBig)> {
    let (from, to) = if from > to { (to, from) } else { (from, to) };
    if *to <= RBig::ZERO {
        return None;
    }
    let from = from.max(&RBig::ZERO).clone();
    let to = to.min(&RBig::from(MAX_TIME as u32)).clone();
    // Наименьший размах оси: max(10⁻⁹; 2⁻⁴⁰·|b|), b — правая граница (М-H-011).
    let least = (RBig::ONE / RBig::from(1_000_000_000)).max(&to / RBig::from(2).pow(40));
    (&to - &from >= least).then_some((from, to))
}

/// Пять клеток оси времени, покрывающих отрезок: начало и цена клетки кратны
/// 0,01 с. Это и есть окно счёта. М-F-001, М-H-001.
///
/// # Errors
/// [`ProcessError::Interval`] — границы не числа или отрезок начинается до нуля.
pub fn cells(from: &RBig, to: &RBig) -> Result<(RBig, RBig)> {
    let f = |x: &RBig| x.to_f64().value();
    let axis = nice_axis(f(from), f(to)).map_err(|_| ProcessError::Interval)?;
    // Начало и цена — целые числа сотых: точная дробь, а не её f64.
    let cents = |x: f64| -> Result<RBig> {
        let x = RBig::try_from(x).map_err(|_| ProcessError::Interval)?;
        let n =
            round_ratio(&(x * RBig::from(100)), &RBig::ONE).map_err(|_| ProcessError::Interval)?;
        Ok(RBig::from(n) / RBig::from(100))
    };
    let (org, step) = (cents(axis.org)?, cents(axis.step)?);
    let to = &org + step * RBig::from(5);
    Ok((org, to))
}

/// Равномерная сетка выдачи: точные границы, число интервалов и готовые узлы.
/// М-F-002.
///
/// Копия дешёвая: узлы общие. Одну сетку можно отдать многим расчётам.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    from: RBig,
    to: RBig,
    nodes: Arc<[f64]>,
}

impl Grid {
    /// `n` интервалов на [`from`; `to`]: t_k = a + k(b − a)/N, каждый узел
    /// округлён один раз. М-F-002.
    ///
    /// # Errors
    /// [`ProcessError::Interval`] — n = 0, пустой отрезок или начало раньше нуля;
    /// «ресурс шагов» — интервалов больше миллиона; «точность шага» — соседние узлы
    /// в f64 не различаются.
    pub fn new(from: &RBig, to: &RBig, n: usize) -> Result<Self> {
        if n == 0 || from >= to || *from < RBig::ZERO {
            return Err(ProcessError::Interval);
        }
        if n > MAX_NODES {
            return Err(ProcessError::Halted { halt: Halt::StepBudget, at: 0.0 });
        }
        let nodes = lattice(from, &((to - from) / RBig::from(n)), 0, n)?;
        Ok(Self { from: from.clone(), to: to.clone(), nodes })
    }

    /// Сетка окна: шаг h* = S·dx/4, dx — пятая часть окна, S — «Шаг счёта кривых».
    /// Получается ровно 20/S интервалов. М-F-002, FR-PRC-006.
    ///
    /// # Errors
    /// Как у [`Grid::with_step`].
    pub fn window(from: &RBig, to: &RBig, s: &RBig) -> Result<Self> {
        Self::with_step(from, to, &((to - from) * s / RBig::from(20)))
    }

    /// Сетка с шагом, ближайшим к `step`: N = RoundEven((b − a)/h*), не меньше 1.
    /// М-F-002.
    ///
    /// # Errors
    /// Как у [`Grid::new`]; [`ProcessError::Interval`] — шаг не больше нуля.
    pub fn with_step(from: &RBig, to: &RBig, step: &RBig) -> Result<Self> {
        if *step <= RBig::ZERO || from >= to {
            return Err(ProcessError::Interval);
        }
        let n = round_ratio(&(to - from), step).unwrap_or(u64::MAX).max(1);
        Self::new(from, to, usize::try_from(n).unwrap_or(usize::MAX))
    }

    /// Начало.
    #[must_use]
    pub fn from(&self) -> &RBig {
        &self.from
    }

    /// Конец.
    #[must_use]
    pub fn to(&self) -> &RBig {
        &self.to
    }

    /// Число интервалов N.
    #[must_use]
    pub fn intervals(&self) -> usize {
        self.nodes.len() - 1
    }

    /// Узлы t₀…t_N.
    #[must_use]
    pub fn nodes(&self) -> &[f64] {
        &self.nodes
    }

    /// Шаг выдачи h_в, точно.
    #[must_use]
    pub fn step(&self) -> RBig {
        (&self.to - &self.from) / RBig::from(self.intervals())
    }

    /// Следующее окно той же ширины: «Продолжить» после конца окна. М-F-019.
    ///
    /// # Errors
    /// «Точность шага», если узлы в f64 перестали различаться.
    pub fn next(&self) -> Result<Self> {
        let width = &self.to - &self.from;
        Self::new(&self.to, &(&self.to + width), self.intervals())
    }

    /// Окно, возвращённое к началу опыта: «Повторить» после сдвига. Не сдвинутое
    /// остаётся как есть. М-F-019, FR-PRC-017.
    ///
    /// # Errors
    /// Не возникают: ширина прежняя.
    pub fn rewound(&self) -> Result<Self> {
        if self.from <= self.step() {
            return Ok(self.clone());
        }
        Self::new(&RBig::ZERO, &(&self.to - &self.from), self.intervals())
    }
}

/// Наибольшее число интервалов сетки: дальше выдача не помещается в разумную
/// память.
const MAX_NODES: usize = 1_000_000;

/// Узлы start + k·step, k = first…last, каждый — точная дробь, округлённая один
/// раз. Соседние обязаны различаться и для интегратора: иначе «точность шага».
/// М-F-002.
pub(crate) fn lattice(start: &RBig, step: &RBig, first: usize, last: usize) -> Result<Arc<[f64]>> {
    // Общий знаменатель: t_k = (A + kB)/Q.
    let q = start.denominator() * step.denominator();
    let a = start.numerator() * step.denominator();
    let b = step.numerator() * start.denominator();
    let top = &a + &b * last;
    let small = i128::try_from(&a).ok().zip(i128::try_from(&b).ok()).zip(i128::try_from(&q).ok());
    let small = small.filter(|(_, q)| i128::try_from(&top).is_ok_and(|t| t.max(*q) < LIMIT));
    let exact = |k: usize| (start + step * RBig::from(k)).to_f64().value();
    let nodes: Arc<[f64]> = (first..=last)
        .map(|k| {
            let quick = small.and_then(|((a, b), q)| nearest_ratio(a + b * k as i128, q));
            quick.unwrap_or_else(|| exact(k))
        })
        .collect();
    let apart = |w: &[f64]| w[1] - w[0] > resolution(w[0]);
    if nodes.iter().all(|t| t.is_finite()) && nodes.windows(2).all(apart) {
        Ok(nodes)
    } else {
        Err(ProcessError::Halted { halt: Halt::StepAccuracy, at: 0.0 })
    }
}

/// Числа до 2¹⁰⁴ раскладываются на два f64 без остатка.
const LIMIT: i128 = 1 << 104;

/// Ближайшее f64 к n/d, 0 ≤ n, 0 < d < 2¹⁰⁴; `None` — частное почти посередине
/// между соседними f64, и решает точная дробь.
fn nearest_ratio(n: i128, d: i128) -> Option<f64> {
    if n.max(d) <= 1 << 53 {
        // Оба числа точны, а одно деление округляется верно.
        return Some(n as f64 / d as f64);
    }
    let split = |x: i128| {
        let high = x as f64;
        Dd::from_sum(high, (x - high as i128) as f64)
    };
    let ratio = split(n).checked_div(split(d)).ok()?;
    let (near, rest) = (ratio.hi(), ratio.lo().abs());
    // Ошибка частного — около 2⁻¹⁰⁰: от середины отступаем на 10⁻⁹ шага f64.
    let gap = near.next_up() - near;
    let half = if is_power(near) { 0.25 * gap } else { 0.5 * gap };
    (rest < half * (1.0 - 1e-9)).then_some(near)
}

/// Степень двойки: снизу от неё шаг f64 вдвое меньше.
fn is_power(x: f64) -> bool {
    x.to_bits() & ((1 << 52) - 1) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m_f_002_quick_nodes_equal_exact_ones() {
        let exact = |n: i128, d: i128| (RBig::from(n) / RBig::from(d)).to_f64().value();
        let mut x: u128 = 1;
        let mut found = 0;
        for i in 0..20_000_u32 {
            // Числа разной длины, до 2¹⁰³
            x = x.wrapping_mul(0x2360_ED05_1FC6_5DA4_4385_DF64_9FCC_F645).wrapping_add(1);
            let x = (x >> 25).cast_signed();
            let (n, d) = (x >> (i % 90), (x >> (i % 47)) % (1 << (20 + i % 80)) + 1);
            if let Some(q) = nearest_ratio(n, d) {
                assert_eq!(q, exact(n, d), "{n}/{d}");
                found += 1;
            }
        }
        assert!(found > 19_990, "{found}");
        // Ровно посередине решает точная дробь: к чётному
        let base = 3 << 59;
        assert_eq!(nearest_ratio(base + 128, 1), None);
        assert_eq!(nearest_ratio(base + 127, 1), Some(exact(base, 1)));
        assert_eq!(nearest_ratio(base + 129, 1), Some(exact(base + 256, 1)));
        // Снизу от степени двойки шаг вдвое меньше
        assert_eq!(nearest_ratio((1 << 60) - 64, 1), None);
        assert_eq!(nearest_ratio((1 << 60) - 63, 1), Some(exact(1 << 60, 1)));
        assert_eq!(nearest_ratio(3, 8), Some(0.375));
        assert_eq!((is_power(0.25), is_power(0.75)), (true, false));
    }
}
