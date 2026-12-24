//! Устойчивость автоколебания и точность приближения первой гармоникой
//! (М-K-043).

use super::describing::Describing;
use super::quadrature::harmonics;
use super::{Cycle, Cycles};
use crate::cancel::Cancel;
use crate::complex::Complex;
use crate::error::{Error, Result};
use crate::freq::{Channel, Limit, Phase};
use crate::math::ldexp;
use crate::routh::routh;
use crate::tf::Trust;

/// Начальное и наименьшее отступление амплитуды ε_a. М-K-043.
const FIRST_STEP: f64 = 1e-2;
const LAST_STEP: f64 = 1e-6;
/// Высших гармоник, которые входят в оценку [`filtering`].
const HARMONICS: usize = 15;

/// Устойчивость автоколебания. М-K-043.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CycleStability {
    /// При меньшей амплитуде колебания растут, при большей — затухают.
    Stable,
    /// Наоборот.
    Unstable,
    /// Счёт корней ни того ни другого не подтверждает.
    Undetermined,
}

/// Почему устойчивость не определена. М-K-043.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Doubt {
    /// У линейной части есть правые полюсы. Первая гармоника не видит ухода
    /// среднего значения, и счёт корней здесь ничего не доказывает: режим надо
    /// проверить процессом. ОМ-K-13.
    UnstablePlant,
    /// Закон несимметричен, и среднее на входе сдвигается больше чем на 0,1
    /// амплитуды ([`Filtering::bias`]): N(a) взят не там, где идут колебания.
    ShiftedMean,
    /// Правые корни есть по обе стороны решения: у контура есть и другая
    /// растущая составляющая.
    OtherGrowingMode,
    /// Правых корней нет ни с одной стороны: амплитуда устойчивости не меняет.
    NoChange,
    /// Счёт корней невозможен: степень числителя канала не меньше степени
    /// знаменателя, корень на оси или путь фазы не пройден.
    NoCount,
    /// Рядом, ближе 10⁻⁶ амплитуды, другое решение, неразобранная область или
    /// порог, ниже которого N не определён.
    Crowded,
}

/// Счёт правых корней по обе стороны решения. М-K-043.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StabilityCheck {
    /// Вывод.
    pub verdict: CycleStability,
    /// Причина, если вывод — «не определена».
    pub doubt: Option<Doubt>,
    /// Отступление амплитуды ε_a, при котором считались корни.
    pub step: f64,
    /// R₊ при a(1 − ε) и a(1 + ε); `None` — не посчитан.
    pub right: [Option<usize>; 2],
    /// Геометрический признак Гольдфарба t_W × t_Z > 0 — «устойчиво». Только
    /// для сверки: при правых полюсах канала он ничего не доказывает.
    pub geometric: Option<bool>,
}

/// Число правых корней D(p) + (q + q′p/ω)·B(p)·e^(−τp) при N = q + jq′.
///
/// Без запаздываний — точный счёт Рауса. С запаздываниями — принцип аргумента:
/// у квазиполинома запаздывающего типа со старшим членом степени n аргумент
/// F(jω) от 0 до ∞ набегает на (n − 2R₊)·90°. `None` — счёт невозможен: степень
/// числителя канала не меньше степени знаменателя, корень на оси или путь фазы
/// не пройден. М-K-043, М-D-008.
///
/// # Errors
/// [`Error::Cancelled`].
pub fn right_roots(
    channel: &Channel,
    gain: Complex,
    omega: f64,
    cancel: &dyn Cancel,
) -> Result<Option<usize>> {
    // отказ диапазона — тоже «не посчитан», отмена — нет
    let only_cancel = |e: Error| if e == Error::Cancelled { Err(e) } else { Ok(None) };
    let closed = match channel.closed(gain.re, gain.im / omega) {
        Ok(c) => c,
        Err(e) => return only_cancel(e),
    };
    if channel.dominated_beyond(channel, 1.0).is_none() {
        return Ok(None);
    }
    if channel.delay().is_zero()
        && let Ok(Some((f, _))) = closed.ratio()
    {
        return match routh(&f, cancel) {
            Ok(r) => Ok(Some(r.count.right)),
            Err(e) => only_cancel(e),
        };
    }
    let Some((degree, edge)) = closed.settled_beyond() else { return Ok(None) };
    let phase = Phase::track(&closed, edge, cancel)?;
    let point = closed.at(edge)?;
    let end = phase.at(&point);
    let known = phase.gap(edge).is_none()
        && end.trust == Trust::Reliable
        && phase.axis_points().iter().all(|p| p.zeros == 0);
    let (Ok(end), true) = (end.degrees, known) else { return Ok(None) };
    let order = f64::from(closed.order_at_zero());
    let twice = degree as f64 - order - (end - phase.start()) / 90.0;
    let right = (0.5 * twice).round_ties_even();
    // на краю старший член отклонён меньше чем на 30°
    let sure = (0.5 * twice - right).abs() < 0.2 && right >= 0.0;
    Ok(sure.then_some(right as usize))
}

/// Вывод по числу правых полюсов канала и правых корней при меньшей и большей
/// амплитуде. М-K-043.
fn judge(plant: Option<usize>, right: [Option<usize>; 2]) -> (CycleStability, Option<Doubt>) {
    let unknown = |why| (CycleStability::Undetermined, Some(why));
    match (plant, right) {
        (Some(1..), _) => unknown(Doubt::UnstablePlant),
        (Some(0), [Some(1..), Some(0)]) => (CycleStability::Stable, None),
        (Some(0), [Some(0), Some(1..)]) => (CycleStability::Unstable, None),
        (Some(0), [Some(0), Some(0)]) => unknown(Doubt::NoChange),
        (Some(0), [Some(1..), Some(1..)]) => unknown(Doubt::OtherGrowingMode),
        _ => unknown(Doubt::NoCount),
    }
}

/// Устойчивость решения `cycles.found[index]`. М-K-043.
///
/// ε_a = 10⁻² делится пополам, пока между a(1 − ε) и a(1 + ε) лежит амплитуда
/// другого решения или неразобранной области либо N не определён; меньше 10⁻⁶ —
/// «не определена». То же, если у канала есть правые полюсы: счёт корней тогда
/// приводится, но выводом не служит ([`Doubt::UnstablePlant`]). Так же — если
/// несимметричный закон сдвигает среднее ([`Doubt::ShiftedMean`]).
///
/// # Errors
/// [`Error::OutOfDomain`] — нет решения с таким номером; [`Error::Cancelled`].
pub fn stability(
    channel: &Channel,
    law: &Describing,
    cycles: &Cycles,
    index: usize,
    cancel: &dyn Cancel,
) -> Result<StabilityCheck> {
    let cycle = cycles.found.get(index).ok_or(Error::OutOfDomain)?;
    let a = cycle.amplitude;
    let others: Vec<(f64, f64)> = cycles
        .found
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != index)
        .map(|(_, c)| (c.amplitude, c.amplitude))
        .chain(cycles.unresolved.iter().map(|r| r.amplitude))
        .collect();
    let geometric = geometric(channel, law, cycle);
    let shifted = || filtering(channel, law, cycle).is_some_and(|f| f.bias > TRUSTED_DISTORTION);
    // правые полюсы самой линейной части: N = 0
    let plant = right_roots(channel, Complex::ZERO, cycle.omega, cancel)?;
    let mut step = FIRST_STEP;
    while step >= LAST_STEP {
        let (lo, hi) = (a * (1.0 - step), a * (1.0 + step));
        let free = !others.iter().any(|&(x, y)| x <= hi && y >= lo);
        if let (true, Some(below), Some(above)) = (free, law.at(lo), law.at(hi)) {
            let right = [
                right_roots(channel, below, cycle.omega, cancel)?,
                right_roots(channel, above, cycle.omega, cancel)?,
            ];
            let (mut verdict, mut doubt) = judge(plant, right);
            if doubt != Some(Doubt::UnstablePlant) && shifted() {
                (verdict, doubt) = (CycleStability::Undetermined, Some(Doubt::ShiftedMean));
            }
            return Ok(StabilityCheck { verdict, doubt, step, right, geometric });
        }
        step *= 0.5;
    }
    let verdict = CycleStability::Undetermined;
    let doubt =
        Some(if plant.is_some_and(|n| n > 0) { Doubt::UnstablePlant } else { Doubt::Crowded });
    Ok(StabilityCheck { verdict, doubt, step, right: [None; 2], geometric })
}

/// t_W × t_Z > 0: с ростом амплитуды −1/N(a) уходит влево от годографа.
fn geometric(channel: &Channel, law: &Describing, cycle: &Cycle) -> Option<bool> {
    let r = ldexp(cycle.omega, -26);
    let arcs = channel.arcs(cycle.omega - r, cycle.omega + r, true)?;
    let (d, b) = (arcs.den.center, arcs.num.center);
    let (dd, db) = (arcs.den.slope?.0, arcs.num.slope?.0);
    let n = law.at(cycle.amplitude)?;
    let w = (db * d - b * dd) / (d * d);
    let z = law.slope(cycle.amplitude)? / (n * n);
    let cross = w.re * z.im - w.im * z.re;
    // касание и неизменный N признака не дают
    (cross.abs() > 1e-9 * w.abs() * z.abs()).then_some(cross > 0.0)
}

/// Чего стоит приближение первой гармоникой. М-K-043.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filtering {
    /// Высшие гармоники (2…15) на входе нелинейности относительно первой,
    /// корень из суммы квадратов. Гипотеза фильтра верна, если это мало: ошибка
    /// амплитуды и частоты того же порядка или меньше.
    pub distortion: f64,
    /// Постоянная составляющая на входе относительно амплитуды; не ноль у
    /// несимметричных законов: центр колебаний сдвинут, и N(a) взят не там.
    /// Бесконечность — канал с интегратором.
    pub bias: f64,
}

/// Наибольшие искажение и сдвиг, при которых ответ метода — оценка, а не догадка:
/// ошибка амплитуды у таких циклов до 15–20 %, при мере до 0,01 — до 2 %.
///
/// У канала с правыми полюсами мера ничего не подтверждает: см.
/// [`Doubt::UnstablePlant`].
pub const TRUSTED_DISTORTION: f64 = 0.1;

impl Filtering {
    /// Линейная часть подавляет всё, кроме первой гармоники.
    #[must_use]
    pub fn is_trusted(&self) -> bool {
        self.distortion <= TRUSTED_DISTORTION && self.bias <= TRUSTED_DISTORTION
    }
}

/// Доля высших гармоник и постоянной составляющей, вернувшихся на вход
/// нелинейности. `None` — отклик не разобран. М-K-043.
#[must_use]
pub fn filtering(channel: &Channel, law: &Describing, cycle: &Cycle) -> Option<Filtering> {
    let h = harmonics(law.law(), cycle.amplitude, HARMONICS, 1)?;
    let modulus = |k: usize| channel.at(cycle.omega * k as f64).ok()?.modulus().ok();
    let first = modulus(1)? * h.waves[0].abs();
    // меньше ошибки квадратуры — ноль
    let floor = 1e-12 * h.peak;
    let mut sum = 0.0;
    for (i, wave) in h.waves.iter().enumerate().skip(1) {
        if wave.abs() > floor {
            // полюс канала на гармонике — резонанс
            let part = modulus(i + 1).map_or(f64::INFINITY, |m| m * wave.abs() / first);
            sum += part * part;
        }
    }
    let bias = if h.mean.abs() <= floor {
        0.0
    } else {
        match channel.limit_at_zero() {
            Ok(Limit::Finite(k)) => (k * h.mean).abs() / cycle.amplitude,
            Ok(Limit::Zero) => 0.0,
            _ => f64::INFINITY,
        }
    };
    Some(Filtering { distortion: sum.sqrt(), bias })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// «Устойчиво» — только при правых корнях снизу, их отсутствии сверху и
    /// устойчивом канале; у каждого сомнения своя причина.
    #[test]
    fn m_k_043_every_outcome_is_named() {
        use CycleStability::{Stable, Undetermined, Unstable};
        let (no, some) = (Some(0), Some(2));
        for (plant, right, verdict, doubt) in [
            (no, [some, no], Stable, None),
            (no, [no, some], Unstable, None),
            (no, [no, no], Undetermined, Some(Doubt::NoChange)),
            (no, [some, Some(4)], Undetermined, Some(Doubt::OtherGrowingMode)),
            (no, [None, no], Undetermined, Some(Doubt::NoCount)),
            (no, [some, None], Undetermined, Some(Doubt::NoCount)),
            (None, [some, no], Undetermined, Some(Doubt::NoCount)),
            (Some(1), [some, no], Undetermined, Some(Doubt::UnstablePlant)),
            (Some(1), [None, None], Undetermined, Some(Doubt::UnstablePlant)),
        ] {
            assert_eq!(judge(plant, right), (verdict, doubt), "{plant:?} {right:?}");
        }
    }
}
