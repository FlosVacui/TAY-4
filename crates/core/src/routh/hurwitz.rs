//! Определители Гурвица и их связь с Раусом (М-D-012, М-D-013).

use dashu_base::BitTest;
use dashu_int::IBig;

use super::exact::{first_rows, integers, magnitude, next_row};
use super::{Routh, Stability, poll, routh_exact, strip};
use crate::cancel::Cancel;
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::math::{LOG10_2, exponent, log10};
use crate::poly::{Bounded, Poly, RBig, exact, nearest, round_dd};

/// Определитель: знак, мантисса и двоичный порядок. М-D-012, «Хранение».
///
/// Значения доходят до 10⁸⁴³ уже при порядке 60 и в f64 не помещаются.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Minor {
    /// Ноль или 1 ≤ |mantissa| < 2.
    mantissa: Dd,
    exponent: i64,
}

impl Minor {
    const ZERO: Self = Self { mantissa: Dd::ZERO, exponent: 0 };

    /// `x·2^k`; порядок x переносится в показатель.
    fn new(x: Dd, k: i64) -> Self {
        match exponent(x.hi()) {
            Some(e) => Self { mantissa: x.ldexp(-e), exponent: k + i64::from(e) },
            None => Self::ZERO,
        }
    }

    /// Точное число, округлённое до double-double.
    fn from_exact(x: &RBig) -> Result<Self> {
        let k = x.numerator().bit_len() as i64 - x.denominator().bit_len() as i64;
        Ok(Self::new(round_dd(&(x * power(2, -k)))?, k))
    }

    /// Знак: −1, 0 или 1.
    #[must_use]
    pub fn signum(&self) -> i32 {
        i32::from(self.mantissa > Dd::ZERO) - i32::from(self.mantissa < Dd::ZERO)
    }

    /// Мантисса со знаком (0 или 1 ≤ |m| < 2) и двоичный порядок.
    #[must_use]
    pub fn parts(&self) -> (Dd, i64) {
        (self.mantissa, self.exponent)
    }

    /// Десятичный логарифм модуля; у нуля −∞.
    #[must_use]
    pub fn log10_abs(&self) -> f64 {
        if self.mantissa.is_zero() {
            return f64::NEG_INFINITY;
        }
        log10(self.mantissa.abs().to_f64()) + self.exponent as f64 * LOG10_2
    }

    /// Хранимое значение точной дробью.
    #[must_use]
    pub fn to_exact(&self) -> RBig {
        (exact(self.mantissa.hi()) + exact(self.mantissa.lo())) * power(2, self.exponent)
    }

    /// Мантисса m и десятичный порядок x для показа: Δ = m·10ˣ, 1 ≤ |m| < 10;
    /// у нуля (0, 0). Мантисса — ближайшее f64. М-D-012, раздел 3.
    #[must_use]
    pub fn decimal(&self) -> (f64, i64) {
        if self.mantissa.is_zero() {
            return (0.0, 0);
        }
        let x = self.to_exact();
        // Логарифм может ошибиться у целого порядка: поправка по мантиссе.
        let k = self.log10_abs().floor() as i64;
        let at = |k: i64| (nearest(&(&x * power(10, -k))), k);
        match at(k) {
            (m, _) if m.abs() >= 10.0 => at(k + 1),
            (m, _) if m.abs() < 1.0 => at(k - 1),
            found => found,
        }
    }
}

/// baseᵏ точной дробью.
fn power(base: u8, k: i64) -> RBig {
    RBig::from(base).pow(k as isize)
}

/// Определители Δ₁…Δₘ; m — действительная степень. М-D-012.
#[derive(Clone, Debug, PartialEq)]
pub struct Hurwitz {
    minors: Vec<Minor>,
}

impl Hurwitz {
    /// Δ₁…Δₘ по порядку; у константы список пуст.
    #[must_use]
    pub fn minors(&self) -> &[Minor] {
        &self.minors
    }

    /// Устойчива по Гурвицу: все Δₖ > 0. У константы (m = 0) — да. М-D-013.
    #[must_use]
    pub fn is_stable(&self) -> bool {
        self.minors.iter().all(|m| m.signum() > 0)
    }
}

/// Индекс коэффициента в клетке (i, j) матрицы Гурвица, i и j с единицы:
/// H_ij = a_{2j−i}. М-D-012.
fn index(i: usize, j: usize, degree: usize) -> Option<usize> {
    (2 * j).checked_sub(i).filter(|&k| k <= degree)
}

/// Многочлен для определителей: без шума, точно, с младшими нулями. М-D-012.
fn exact_input(d: &Bounded) -> Poly<RBig> {
    d.flush_noise().poly().to_exact()
}

/// Определители Гурвица характеристического многочлена. М-D-012.
///
/// Счёт точный, вход не округляется до f64; каждый определитель один раз
/// округляется до double-double. Знак и ноль верны для заданных
/// коэффициентов: порогов нет.
///
/// # Errors
/// Как у [`hurwitz_exact`].
pub fn hurwitz(d: &Bounded, cancel: &dyn Cancel) -> Result<Hurwitz> {
    let minors = hurwitz_exact(&exact_input(d), cancel)?
        .iter()
        .map(Minor::from_exact)
        .collect::<Result<_>>()?;
    Ok(Hurwitz { minors })
}

/// Точные определители Δ₁…Δₘ. М-D-012.
///
/// Старшие нули снимаются, отрицательный старший коэффициент меняет знак всех.
/// Счёт идёт по таблице Рауса, O(m²) действий: при m = 60 — десятки
/// миллисекунд. После нулевого минора остальные считаются по одному, O(m⁴):
/// при m = 60 это секунды. Отмена опрашивается у каждого элемента.
///
/// # Errors
/// [`Error::ZeroPolynomial`] — все коэффициенты нули; [`Error::Cancelled`].
pub fn hurwitz_exact(p: &Poly<RBig>, cancel: &dyn Cancel) -> Result<Vec<RBig>> {
    let p = p.trim();
    if p.is_zero() {
        return Err(Error::ZeroPolynomial);
    }
    // Целые c = a/scale, scale > 0: Δₖ(a) = scaleᵏ·Δₖ(c). Затем знак c₀ > 0.
    let c = integers(&p, cancel)?;
    let scale = &p.coeffs()[0] / RBig::from(c[0].clone());
    let c: Vec<IBig> = if c[0] < IBig::ZERO { c.iter().map(|x| -x).collect() } else { c };
    let mut minors = leading_minors(&c, cancel)?;
    for (d, k) in minors.iter_mut().zip(1..) {
        poll(cancel)?;
        *d *= scale.pow(k);
    }
    Ok(minors)
}

/// Главные миноры: Δₖ — произведение первых элементов строк 1…k таблицы Рауса
/// по учебнику. М-D-012.
///
/// Строка учебника хранится как целая строка таблицы М-D-008 и положительный
/// множитель: Tᵢ = fᵢ·Rᵢ, fᵢ₊₁ = fᵢ₋₁·НОД/|опора Rᵢ|. После нулевой опоры таблицы
/// нет, остальные миноры считает [`bareiss`].
fn leading_minors(c: &[IBig], cancel: &dyn Cancel) -> Result<Vec<RBig>> {
    let m = c.len() - 1;
    let mut minors: Vec<RBig> = Vec::with_capacity(m);
    let [mut above, mut last] = first_rows(c);
    let (mut factor_above, mut factor) = (RBig::ONE, RBig::ONE);
    let mut product = RBig::ONE;
    for k in 1..=m {
        poll(cancel)?;
        product *= &factor * RBig::from(last[0].clone());
        minors.push(product.clone());
        if last[0].is_zero() {
            for size in k + 1..=m {
                minors.push(bareiss(matrix(c, size), cancel)?.into());
            }
            break;
        }
        if k < m {
            let (next, g) = next_row(&above, &last, cancel)?;
            let next_factor = factor_above * RBig::from(g) / RBig::from(magnitude(&last[0]));
            factor_above = core::mem::replace(&mut factor, next_factor);
            above = core::mem::replace(&mut last, next);
        }
    }
    Ok(minors)
}

fn matrix(c: &[IBig], k: usize) -> Vec<Vec<IBig>> {
    let cell = |i, j| index(i, j, c.len() - 1).map_or(IBig::ZERO, |x| c[x].clone());
    (1..=k).map(|i| (1..=k).map(|j| cell(i, j)).collect()).collect()
}

/// Шаг Барейса: деление на прошлую опору точное.
fn eliminate(w: &mut [Vec<IBig>], k: usize, cancel: &dyn Cancel) -> Result<()> {
    let previous = if k == 0 { IBig::ONE } else { w[k - 1][k - 1].clone() };
    let (done, rest) = w.split_at_mut(k + 1);
    let above = &done[k];
    for row in rest {
        for j in k + 1..above.len() {
            poll(cancel)?;
            row[j] = (&row[j] * &above[k] - &row[k] * &above[j]) / &previous;
        }
    }
    Ok(())
}

/// Определитель методом Барейса с перестановкой строк.
fn bareiss(mut w: Vec<Vec<IBig>>, cancel: &dyn Cancel) -> Result<IBig> {
    let n = w.len();
    let mut negative = false;
    for k in 0..n {
        let Some(row) = (k..n).find(|&r| !w[r][k].is_zero()) else { return Ok(IBig::ZERO) };
        if row != k {
            w.swap(k, row);
            negative = !negative;
        }
        eliminate(&mut w, k, cancel)?;
    }
    let det = w[n - 1][n - 1].clone();
    Ok(if negative { -det } else { det })
}

/// Согласие Рауса и Гурвица. М-D-013.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Agreement {
    /// Вывод об устойчивости один.
    Same,
    /// Выводы разные, и оба верны для своего входа: Раус считает по f64, а
    /// определители — по double-double. Система на границе в пределах
    /// округления данных; в программе вывод берётся у Рауса.
    InputRounding,
}

/// Перекрёстная проверка Рауса и Гурвица. М-D-013.
///
/// При расхождении оба вывода повторяются точно, каждый по своему входу.
///
/// # Errors
/// [`Error::RootCountInvariant`] — точные Раус и Гурвиц одного массива не
/// согласны либо `routh` или `hurwitz` получен не из этого многочлена;
/// [`Error::Cancelled`].
pub fn cross_check(
    d: &Bounded,
    routh: &Routh,
    hurwitz: &Hurwitz,
    cancel: &dyn Cancel,
) -> Result<Agreement> {
    let stable = routh.stability() == Stability::Stable;
    if stable == hurwitz.is_stable() {
        return Ok(Agreement::Same);
    }
    let positive =
        |p: &Poly<RBig>| hurwitz_exact(p, cancel).map(|v| v.iter().all(|x| *x > RBig::ZERO));
    // Нулевых корней здесь нет: с ними Δₘ = 0, и оба вывода — «не устойчива».
    let a = Poly::<RBig>::from_f64(&strip(d)?.a)?;
    let consistent = routh_exact(&a, cancel)? == routh.count
        && positive(&a)? == stable
        && positive(&exact_input(d))? == hurwitz.is_stable();
    if consistent { Ok(Agreement::InputRounding) } else { Err(Error::RootCountInvariant) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::ldexp;

    #[test]
    fn m_d_012_stored_value_is_exact() {
        let tail = ldexp(1.0, -70);
        let m = Minor::new(Dd::from_sum(1.5, tail), 200);
        assert_eq!(m.to_exact(), (exact(1.5) + exact(tail)) * power(2, 200));
    }

    /// Таблица и Барейс — два независимых счёта одних определителей.
    #[test]
    fn m_d_012_table_and_bareiss_agree() {
        let (mut state, mut zeros) = (11_u64, 0);
        for i in 0..400 {
            let mut c: Vec<IBig> = (0..2 + i % 9)
                .map(|_| {
                    state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695);
                    ((state >> 33) as i64 % 19 - 6).into()
                })
                .collect();
            c[0] = (1 + i as i64 % 4).into();
            let minors = leading_minors(&c, &()).unwrap();
            assert_eq!(minors.len(), c.len() - 1);
            for (k, d) in minors.iter().enumerate() {
                assert_eq!(*d, RBig::from(bareiss(matrix(&c, k + 1), &()).unwrap()), "{c:?}");
            }
            zeros += usize::from(minors.contains(&RBig::ZERO));
        }
        // Нулевая опора в середине встретилась не раз.
        assert!(zeros > 40, "{zeros}");
    }
}
