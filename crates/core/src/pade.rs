//! Запаздывание и дробь Паде порядков 2…10 (М-B-020, М-B-021, М-B-023).

use crate::ETA;
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::poly::Poly;

/// Класс запаздывания τ. М-B-020.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Delay {
    /// |τ| < η: запаздывания нет, τ = 0.
    None,
    /// τ ≥ η: запаздывание есть. Допустимо ли оно у данного звена, решает
    /// модель системы (у регулятора R — нет, MSG-008).
    Present(f64),
    /// τ ≤ −η: звено неверно.
    Negative,
}

/// Классификация запаздывания с порогом η = 10⁻¹⁰. М-B-020.
///
/// # Errors
/// [`Error::NotFinite`], если τ — NaN или бесконечность.
pub fn classify_delay(tau: f64) -> Result<Delay> {
    if !tau.is_finite() {
        Err(Error::NotFinite)
    } else if tau >= ETA {
        Ok(Delay::Present(tau))
    } else if tau <= -ETA {
        Ok(Delay::Negative)
    } else {
        Ok(Delay::None)
    }
}

/// Порядок дроби Паде. Только чётный: при нечётном дробь стремится к −1, а не
/// к +1 при p → ∞. М-B-021.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadeOrder {
    /// ν = 2.
    P2,
    /// ν = 4.
    P4,
    /// ν = 6.
    P6,
    /// ν = 8.
    P8,
    /// ν = 10.
    P10,
}

impl TryFrom<u32> for PadeOrder {
    type Error = Error;

    fn try_from(nu: u32) -> Result<Self> {
        Self::ALL.into_iter().find(|o| o.order() == nu).ok_or(Error::PadeOrder)
    }
}

impl PadeOrder {
    /// Все порядки по возрастанию. М-B-021.
    pub const ALL: [Self; 5] = [Self::P2, Self::P4, Self::P6, Self::P8, Self::P10];

    /// Порядок ν. М-B-021.
    #[must_use]
    pub const fn order(self) -> u32 {
        match self {
            Self::P2 => 2,
            Self::P4 => 4,
            Self::P6 => 6,
            Self::P8 => 8,
            Self::P10 => 10,
        }
    }

    /// Коэффициенты Q_ν(x) по **возрастанию** степеней: a₀, a₁, …, a_ν = 1.
    /// Целые меньше 2⁵³, в f64 точные. М-B-021.
    #[must_use]
    pub const fn coeffs(self) -> &'static [f64] {
        match self {
            Self::P2 => &[12.0, 6.0, 1.0],
            Self::P4 => &[1680.0, 840.0, 180.0, 20.0, 1.0],
            Self::P6 => &[665_280.0, 332_640.0, 75_600.0, 10_080.0, 840.0, 42.0, 1.0],
            Self::P8 => &[
                518_918_400.0,
                259_459_200.0,
                60_540_480.0,
                8_648_640.0,
                831_600.0,
                55_440.0,
                2520.0,
                72.0,
                1.0,
            ],
            Self::P10 => &[
                670_442_572_800.0,
                335_221_286_400.0,
                79_394_515_200.0,
                11_762_150_400.0,
                1_210_809_600.0,
                90_810_720.0,
                5_045_040.0,
                205_920.0,
                5940.0,
                110.0,
                1.0,
            ],
        }
    }
}

/// Дробь Паде e^(−τp) ≈ num/den. М-B-021, М-B-022.
#[derive(Clone, Debug, PartialEq)]
pub struct PadeFraction {
    /// Числитель Q_ν(−τp).
    pub num: Poly<Dd>,
    /// Знаменатель Q_ν(τp).
    pub den: Poly<Dd>,
}

/// Дробь Паде порядка ν для e^(−τp). Коэффициенты aₖτᵏ — в double-double, без
/// нормировки: свободный член равен a₀, старший — τ^ν. М-B-021, М-B-022.
///
/// # Errors
/// [`Error::Delay`] — τ не положительно; [`Error::NotFinite`];
/// [`Error::RangeLow`], [`Error::RangeHigh`] — aₖτᵏ вне диапазона М-B-040.
pub fn pade_fraction(order: PadeOrder, tau: f64) -> Result<PadeFraction> {
    if !tau.is_finite() {
        return Err(Error::NotFinite);
    }
    if tau <= 0.0 {
        return Err(Error::Delay);
    }
    let (mut num, mut den) = (Vec::new(), Vec::new());
    let mut power = Dd::ONE;
    for (k, &a) in order.coeffs().iter().enumerate() {
        if k > 0 {
            power = power.checked_mul(tau.into())?;
        }
        let c = power.checked_mul(a.into())?;
        num.push(if k % 2 == 0 { c } else { -c });
        den.push(c);
    }
    num.reverse();
    den.reverse();
    Ok(PadeFraction { num: Poly::new(num)?, den: Poly::new(den)? })
}

/// |Q_ν(jx)|².
fn mag2(a: &[f64], x: f64) -> f64 {
    // чётная и нечётная части от −x²: чередование знаков
    let s = -x * x;
    let part =
        |start: usize| a.iter().skip(start).step_by(2).rev().fold(0.0, |acc: f64, &c| acc * s + c);
    let (re, im) = (part(0), x * part(1));
    re * re + im * im
}

/// Узлы и веса Гаусса–Лежандра порядка 16 на [−1; 1], положительная половина.
const GAUSS: [(f64, f64); 8] = [
    (0.095_012_509_837_637_44, 0.189_450_610_455_068_5),
    (0.281_603_550_779_258_9, 0.182_603_415_044_923_58),
    (0.458_016_777_657_227_37, 0.169_156_519_395_002_54),
    (0.617_876_244_402_643_8, 0.149_595_988_816_576_74),
    (0.755_404_408_355_003, 0.124_628_971_255_533_88),
    (0.865_631_202_387_831_8, 0.095_158_511_682_492_79),
    (0.944_575_023_073_232_6, 0.062_253_523_938_647_894),
    (0.989_400_934_991_649_9, 0.027_152_459_411_754_096),
];

/// Шаг квадратуры 1 до этого x, дальше отрезки удваиваются.
const UNIT_PANELS: f64 = 64.0;

/// Ошибка фазы дроби Паде на мнимой оси, рад:
/// δφ(x) = arg(Q_ν(−jx)/Q_ν(jx)) + x, x = ωτ, фаза развёрнутая. М-B-023.
///
/// Прямая разность теряет все цифры при малом x. Берётся тождество
/// δφ′(x) = x^(2ν)/|Q_ν(jx)|² (проверено точными дробями в тестах): подынтегральная
/// функция положительна и гладкая. По замеру против mpmath (ревью 5.1, x от 10⁻⁸
/// до 10⁸) относительная ошибка не больше 25u при допуске 8(ν + 1)·u; это не
/// доказанная граница.
///
/// # Errors
/// [`Error::OutOfDomain`] — x отрицателен; [`Error::NotFinite`].
pub fn phase_error(order: PadeOrder, x: f64) -> Result<f64> {
    if !x.is_finite() {
        return Err(Error::NotFinite);
    }
    if x < 0.0 {
        return Err(Error::OutOfDomain);
    }
    let a = order.coeffs();
    let integrand = |t: f64| {
        if t <= 1.0 {
            let p = a.iter().skip(1).fold(1.0, |acc, _| acc * t);
            p * p / mag2(a, t)
        } else {
            // |Q(jt)|²/t^(2ν) — без степеней t, которые переполнились бы
            let s = 1.0 / t;
            let tail = a.iter().rev().enumerate().skip(1);
            let (mut re, mut im, mut p) = (1.0, 0.0, 1.0);
            for (k, &c) in tail {
                p *= s;
                // j^(ν−k)/j^ν = (−j)^k
                match k % 4 {
                    0 => re += c * p,
                    1 => im -= c * p,
                    2 => re -= c * p,
                    _ => im += c * p,
                }
            }
            1.0 / (re * re + im * im)
        }
    };
    let (mut lo, mut sum) = (0.0, 0.0);
    while lo < x {
        let step = if lo < UNIT_PANELS { 1.0 } else { lo };
        let half = (x - lo).min(step) / 2.0;
        let mid = lo + half;
        let panel: f64 = GAUSS
            .iter()
            .map(|&(z, w)| w * (integrand(mid - half * z) + integrand(mid + half * z)))
            .sum();
        sum += half * panel;
        lo += step;
    }
    Ok(sum)
}

/// Главный член ошибки фазы при малых x:
/// (ν!)²/((2ν)!·(2ν+1)!)·x^(2ν+1), рад. М-B-023.
#[must_use]
pub fn phase_error_leading(order: PadeOrder, x: f64) -> f64 {
    let a = order.coeffs();
    // a₀ = (2ν)!/ν!, поэтому коэффициент равен 1/((2ν+1)·a₀²)
    let p = a.iter().skip(1).fold(1.0, |acc, _| acc * x) / a[0];
    p * p * x / f64::from(2 * order.order() + 1)
}

#[cfg(test)]
mod tests;
