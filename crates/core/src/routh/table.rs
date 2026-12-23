//! Быстрая таблица Рауса в double-double с бегущей оценкой ошибки
//! (М-D-004…007). Любое сомнение — отказ с просьбой о точном пересчёте.

use super::{Cause, Recheck, scale_exponent};
use crate::U_DD;
use crate::dd::Dd;
use crate::math::{exponent, ldexp};

/// Относительный порог нуля τ_R (М-D-005).
const TAU: f64 = 1e-12;
/// Относительная неопределённость коэффициента на входе ε_вх = 2⁻⁵² (М-D-005).
const INPUT_ERROR: f64 = f64::EPSILON;
/// Запас оценки ошибки κ (М-D-005).
const KAPPA: f64 = 4.0;
/// 2⁻⁹⁶⁹: ниже младшее слово double-double теряет разряды (М-B-040, п. 4).
const LOW: f64 = f64::from_bits((1023 - 969) << 52);

type Outcome<T> = Result<T, Recheck>;

/// Произведение; `low` взводится, если оно ушло под границу [`LOW`].
///
/// Множители после нормировки не больше порядка единицы, поэтому здесь
/// достаточно быстрых операторов: сверху диапазон не нарушается.
fn mul(a: Dd, b: Dd, low: &mut bool) -> Dd {
    let p = a * b;
    *low |= p.abs().hi() < LOW && !a.is_zero() && !b.is_zero();
    p
}

/// Строка таблицы и оценка ошибки её элементов.
struct Row {
    r: Vec<Dd>,
    delta: Vec<Dd>,
    /// Среди элементов есть пробный ноль.
    doubtful: bool,
    /// Произведение или частное ушло под границу диапазона.
    low: bool,
}

impl Row {
    /// Строка из коэффициентов через один, дополненная нулями. М-D-005, начало.
    fn initial(b: &[f64], start: usize, width: usize) -> Self {
        let mut low = false;
        let mut r: Vec<Dd> = b[start..].iter().step_by(2).map(|&x| x.into()).collect();
        r.resize(width, Dd::ZERO);
        let delta = r.iter().map(|x| mul(x.abs(), INPUT_ERROR.into(), &mut low)).collect();
        Self { r, delta, doubtful: false, low }
    }

    /// Строка i по двум предыдущим. М-D-005, шаги 1–3.
    fn next(above: &Self, last: &Self) -> Self {
        let width = last.r.len();
        let mut row = Self {
            r: vec![Dd::ZERO; width],
            delta: vec![Dd::ZERO; width],
            doubtful: false,
            low: false,
        };
        let pivots = [(last.r[0], last.delta[0]), (above.r[0], above.delta[0])];
        for j in 0..width - 1 {
            let pair = [(above.r[j + 1], above.delta[j + 1]), (last.r[j + 1], last.delta[j + 1])];
            let (x, delta) = element(pivots, pair, &mut row.low);
            row.delta[j] = delta;
            match x {
                Some(x) => row.r[j] = if last.r[0] < Dd::ZERO { -x } else { x },
                None => row.doubtful = true,
            }
        }
        row
    }

    /// Проверки М-D-005…007 и деление на наибольший модуль (М-D-005, шаг 4).
    fn finish(mut self, i: usize) -> Outcome<Self> {
        let request = |cause| Err(Recheck { row: i, cause });
        // Особые строки проверяются раньше диапазона.
        let max = self.r.iter().fold(Dd::ZERO, |m, x| if x.abs() > m { x.abs() } else { m });
        if max.is_zero() {
            return request(Cause::ZeroRow);
        }
        if self.r[0].is_zero() {
            return request(Cause::ZeroPivot);
        }
        if self.doubtful {
            return request(Cause::SmallElement);
        }
        for x in self.r.iter_mut().chain(&mut self.delta) {
            if !x.is_zero() {
                *x = *x / max;
                self.low |= x.abs().hi() < LOW;
            }
        }
        if self.low { request(Cause::Range) } else { Ok(self) }
    }
}

/// Разность произведений d = p₁·x₁ − p₂·x₂ и её оценка ошибки δ_d. М-D-005,
/// шаги 1–3. `None` — пробный ноль. Каждая величина — пара (значение, ошибка).
fn element(
    [(p1, dp1), (p2, dp2)]: [(Dd, Dd); 2],
    [(x1, dx1), (x2, dx2)]: [(Dd, Dd); 2],
    low: &mut bool,
) -> (Option<Dd>, Dd) {
    let (t1, t2) = (mul(p1, x1, low), mul(p2, x2, low));
    let d = t1 - t2;
    let size = t1.abs() + t2.abs();
    let delta = mul(p1.abs(), dx1, low)
        + mul(x1.abs(), dp1, low)
        + mul(p2.abs(), dx2, low)
        + mul(x2.abs(), dp2, low)
        + mul(size, U_DD.into(), low);
    let structural = |p: Dd, x: Dd| p.is_zero() || x.is_zero();
    let x = if structural(p1, x1) && structural(p2, x2) && delta.is_zero() {
        Some(Dd::ZERO)
    } else if d.abs() <= size * TAU || d.abs() <= delta * KAPPA {
        None
    } else {
        Some(d)
    };
    (x, delta)
}

/// Коэффициенты после подстановки p = 2^e·q, 1 ≤ max|b| < 2. М-D-004.
/// `None` — сдвиг увёл ненулевой коэффициент ниже нормальных чисел.
fn scaled(a: &[f64]) -> Option<Vec<f64>> {
    let n = a.len() - 1;
    let e = scale_exponent(a[0], a[n], n);
    // Показатели складываются до применения к мантиссе: |e|·n ≤ 2099 + n/2
    let shift = |k: usize| e * (n - k) as i32;
    let order = |k: usize| exponent(a[k]).map(|x| x + shift(k));
    let top = (0..=n).filter_map(order).max()?;
    let fits = (0..=n).filter_map(order).all(|x| x - top >= -1022);
    fits.then(|| (0..=n).map(|k| ldexp(a[k], shift(k) - top)).collect())
}

/// Число смен знака первого столбца; a₀ ≠ 0, aₙ ≠ 0. М-D-004…007.
///
/// `Err` — таблица не уверена в каком-то знаке: нужен точный пересчёт.
pub(super) fn sign_changes(a: &[f64]) -> Outcome<usize> {
    let n = a.len() - 1;
    if n == 0 {
        return Ok(0);
    }
    let b = scaled(a).ok_or(Recheck { row: 0, cause: Cause::Range })?;
    let width = n / 2 + 2;
    let mut above = Row::initial(&b, 0, width).finish(0)?;
    let mut last = Row::initial(&b, 1, width).finish(1)?;
    let negative = |row: &Row| row.r[0] < Dd::ZERO;
    let mut changes = usize::from(negative(&above) != negative(&last));
    for i in 2..=n {
        let row = Row::next(&above, &last).finish(i)?;
        changes += usize::from(negative(&row) != negative(&last));
        above = core::mem::replace(&mut last, row);
    }
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNIT: (Dd, Dd) = (Dd::ONE, Dd::ZERO);

    fn with_error(x: f64) -> (Dd, Dd) {
        (x.into(), (x.abs() * INPUT_ERROR).into())
    }

    /// d = 1 − t₂ при относительных ошибках 2⁻⁵² у всех множителей (раздел 7,
    /// п. 3).
    fn one_minus(t2: f64) -> (Option<Dd>, Dd) {
        let one = with_error(1.0);
        element([one, one], [one, with_error(t2)], &mut false)
    }

    #[test]
    fn m_d_005_running_error() {
        for (gap, relative_only) in [(ldexp(1.0, -40), true), (ldexp(1.0, -52), false)] {
            let (x, delta) = one_minus(1.0 - gap);
            // δ_d записывается и у занулённого элемента.
            assert_eq!(x, None);
            assert!((delta.to_f64() / 8.881_784_2e-16 - 1.0).abs() < 1e-6, "{delta:?}");
            assert_eq!(gap > KAPPA * delta.to_f64(), relative_only);
        }
        // Разница больше обоих порогов — настоящий элемент.
        assert_eq!(one_minus(1.0 - ldexp(1.0, -38)).0, Some(ldexp(1.0, -38).into()));
    }

    #[test]
    fn m_d_005_error_threshold_is_four_deltas() {
        // Ошибка больше относительного порога: решает κ·δ.
        let x = |e: f64| (Dd::ONE, Dd::from(e));
        let d = ldexp(1.0, -10);
        let near = (Dd::from(1.0 - d), Dd::ZERO);
        let at = |e: f64| element([UNIT, UNIT], [x(e), near], &mut false).0;
        assert_eq!(at(d / 4.0), None);
        assert_eq!(at(d / 4.0 * (1.0 - 1e-9)), Some(d.into()));
        // Все четыре ошибки входят в δ_d со своими множителями.
        let v = [2.0, 3.0, 5.0, 7.0].map(Dd::from);
        let e = [0.5, 0.25, 0.125, 0.0625].map(Dd::from);
        let (_, delta) =
            element([(v[0], e[0]), (v[1], e[1])], [(v[2], e[2]), (v[3], e[3])], &mut false);
        let sum = 2.0 * 0.125 + 5.0 * 0.5 + 3.0 * 0.0625 + 7.0 * 0.25;
        assert_eq!(delta, Dd::from(sum) + Dd::from(31.0) * U_DD);
    }

    #[test]
    fn m_d_005_structural_zero() {
        let zero = (Dd::ZERO, Dd::ZERO);
        let mut low = false;
        assert_eq!(element([UNIT, UNIT], [zero, zero], &mut low), (Some(Dd::ZERO), Dd::ZERO));
        // Ноль с ошибкой — уже не структурный.
        let noisy = (Dd::ZERO, Dd::from(1e-20));
        assert_eq!(element([UNIT, UNIT], [noisy, zero], &mut low).0, None);
        assert!(!low);
    }

    #[test]
    fn m_d_005_range_limit() {
        let edge = Dd::from(LOW);
        assert_eq!(LOW, ldexp(1.0, -969));
        let mut low = false;
        mul(edge, Dd::ONE, &mut low);
        mul(Dd::ZERO, edge, &mut low);
        mul(edge, Dd::ZERO, &mut low);
        assert!(!low);
        mul(edge, Dd::from(-0.5), &mut low);
        assert!(low);
    }

    /// Частное при нормировке строки — тоже операция с границей 2⁻⁹⁶⁹.
    #[test]
    fn m_d_005_range_limit_of_the_quotient() {
        let row = |delta: f64| {
            let (r, delta) = (vec![2.0.into(), 1.0.into()], vec![delta.into(), Dd::ZERO]);
            Row { r, delta, doubtful: false, low: false }.finish(3)
        };
        assert!(row(2.0 * LOW).is_ok());
        assert_eq!(row(LOW).err(), Some(Recheck { row: 3, cause: Cause::Range }));
    }

    #[test]
    fn m_d_004_scale() {
        let e = |a: &[f64]| scale_exponent(a[0], a[a.len() - 1], a.len() - 1);
        assert_eq!(e(&[1e-6, 2e-3, 1.0]), 10);
        assert_eq!(e(&[1.0, 3.0]), 2);
        assert_eq!(e(&[1.0; 4]), 0);
        assert_eq!(e(&[-3.0, 1.0, 6.0]), 0); // ½ → 0
        assert_eq!(e(&[1.0, 1.0, 8.0]), 2); // 3/2 → 2
        assert_eq!(e(&[f64::from_bits(1), f64::MAX]), 2098);
        assert_eq!(scaled(&[1.0, 2.0, 3.0, 4.0]).unwrap(), [1.0, 1.0, 0.75, 0.5]);
        assert_eq!(scaled(&[0.5, 0.125, 0.0625]).unwrap(), [0.5, 0.5, 1.0]);
        // e = 500, σ = 2⁻¹⁰⁰⁰: средний коэффициент субнормален.
        let wide = [1.0, ldexp(1.0 + f64::EPSILON, -560), ldexp(1.0, 1000)];
        assert_eq!(e(&wide), 500);
        assert_eq!(scaled(&wide), None);
        // Порядок ровно −1022 ещё точен.
        let edge = |k| scaled(&[1.0, ldexp(1.0 + f64::EPSILON, k), 1.0]);
        assert_eq!(edge(-1022).unwrap()[1], ldexp(1.0 + f64::EPSILON, -1022));
        assert_eq!(edge(-1023), None);
        // Нули порядка не имеют и диапазону не мешают.
        assert_eq!(scaled(&[1.0, 0.0, 1.0]).unwrap(), [1.0, 0.0, 1.0]);
    }
}
