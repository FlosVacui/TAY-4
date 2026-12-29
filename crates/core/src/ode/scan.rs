//! Поиск первого пересечения поверхности внутри пробы (М-F-015, М-F-016).
//!
//! На куске пробы функция события — многочлен 4-й степени от θ плюс часть с
//! известной границей пятой производной. Многочлен восстанавливается по пяти
//! значениям и переводится в форму Бернштейна: его коэффициенты ограничивают
//! значения, их разности — производную. Кусок без нуля и монотонный кусок решены,
//! остальные делятся пополам. Поэтому два пересечения при одинаковых знаках на
//! концах не теряются.

use crate::error::{Error, Result};
use crate::ode::not_finite;

/// Границы ошибки интерполяции по пяти равноотстоящим узлам единичного отрезка,
/// делённые на max |f⁽⁵⁾|: max|ω|/5! и max|ω′|/5!, ω = ∏(x − i/4).
pub(super) const VALUE_REST: f64 = 2.96e-5;
const SLOPE_REST: f64 = 7.82e-4;
/// Предел делений на одну поверхность и пробу: дальше порядок переходов
/// неразличим.
const MAX_CELLS: u32 = 10_000;

/// Коэффициенты Бернштейна многочлена, заданного в узлах 0, ¼, ½, ¾, 1.
pub(super) fn bernstein(v: &[f64; 5]) -> [f64; 5] {
    let inner = |a: f64, b: f64, c: f64, d: f64, e: f64| {
        (-13.0 * a + 48.0 * b - 36.0 * c + 16.0 * d - 3.0 * e) / 12.0
    };
    [
        v[0],
        inner(v[0], v[1], v[2], v[3], v[4]),
        (13.0 * (v[0] + v[4]) - 64.0 * (v[1] + v[3]) + 120.0 * v[2]) / 18.0,
        inner(v[4], v[3], v[2], v[1], v[0]),
        v[4],
    ]
}

/// x⁵: масштаб пятой производной при смене единицы длины.
pub(super) fn fifth_power(x: f64) -> f64 {
    let square = x * x;
    square * square * x
}

/// Наименьшее и наибольшее из чисел.
fn range(v: impl IntoIterator<Item = f64>) -> (f64, f64) {
    v.into_iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)))
}

/// Отрезок пробы с пятью значениями функции: положительное — за уровнем.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cell {
    pub(super) a: f64,
    pub(super) b: f64,
    pub(super) v: [f64; 5],
}

/// Какое пересечение ищется и что уже встретилось по пути слева направо.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tracker {
    /// Нуль любого направления, значимый с обеих сторон.
    cut: bool,
    /// Уровень шума.
    noise: f64,
    /// Наибольший модуль слева.
    left: f64,
    /// Последнее пересечение, ещё не подтверждённое выходом за шум.
    pub(super) pending: Option<(f64, f64)>,
    /// Скобка первого подтверждённого пересечения.
    pub(super) found: Option<(f64, f64)>,
}

impl Tracker {
    pub(super) fn new(cut: bool, noise: f64) -> Self {
        Self { cut, noise, left: 0.0, pending: None, found: None }
    }

    fn sample(&mut self, v: f64) {
        let size = if self.cut { v.abs() } else { v };
        if self.found.is_none() && size > self.noise {
            self.found = self.pending;
        }
        self.left = self.left.max(v.abs());
    }

    fn zero(&mut self, lo: f64, hi: f64, up: bool) {
        if self.found.is_none() {
            let counts = if self.cut { self.left > self.noise } else { up };
            self.pending = counts.then_some((lo, hi));
        }
    }

    /// Обойти отрезок; `fifth` — граница |d⁵/dθ⁵|, `width` — предельная ширина
    /// скобки, `eval` — функция в точке θ.
    pub(super) fn walk(
        &mut self,
        cell: Cell,
        fifth: f64,
        width: f64,
        eval: &mut impl FnMut(f64) -> Result<f64>,
    ) -> Result<()> {
        let mut stack = vec![cell];
        let mut cells = 0;
        while let Some(Cell { a, b, v }) = stack.pop() {
            if let Some(e) = not_finite(&v) {
                return Err(e);
            }
            cells += 1;
            if cells > MAX_CELLS {
                return Err(Error::EventFailure);
            }
            let w = b - a;
            let c = bernstein(&v);
            let (low, high) = range(c);
            let scale = fifth * fifth_power(w);
            let rest = scale * VALUE_REST;
            let one_sided = low - rest > 0.0 || high + rest <= 0.0;
            if !one_sided && w > width && low.abs().max(high.abs()) + rest > self.noise {
                let (fall, rise) = range(c.windows(2).map(|p| 4.0 * (p[1] - p[0])));
                let rest = scale * SLOPE_REST;
                if fall - rest < 0.0 && rise + rest > 0.0 {
                    let m = 0.5 * (a + b);
                    let q = 0.25 * w;
                    let mut at = |i: f64| eval(a + 0.5 * i * q);
                    let [p, r, s, t] = [at(1.0)?, at(3.0)?, at(5.0)?, at(7.0)?];
                    stack.push(Cell { a: m, b, v: [v[2], s, v[3], t, v[4]] });
                    stack.push(Cell { a, b: m, v: [v[0], p, v[1], r, v[2]] });
                    continue;
                }
            }
            let (up, down) = (v[0] <= 0.0 && v[4] > 0.0, v[0] > 0.0 && v[4] <= 0.0);
            if one_sided || !(up || down) {
                v.into_iter().for_each(|x| self.sample(x));
            } else {
                let (lo, hi) = bisect(a, b, up, width, eval)?;
                let node = |i: usize| a + 0.25 * w * i as f64;
                let split = (0..5).take_while(|&i| node(i) <= lo).count();
                v[..split].iter().for_each(|&x| self.sample(x));
                self.zero(lo, hi, up);
                v[split..].iter().for_each(|&x| self.sample(x));
            }
            if self.found.is_some() {
                return Ok(());
            }
        }
        Ok(())
    }
}

/// Сузить скобку смены знака до `width`: слева прежний знак, справа новый.
fn bisect(
    mut lo: f64,
    mut hi: f64,
    up: bool,
    width: f64,
    eval: &mut impl FnMut(f64) -> Result<f64>,
) -> Result<(f64, f64)> {
    while hi - lo > width {
        let m = 0.5 * (lo + hi);
        if m <= lo || m >= hi {
            break;
        }
        if (eval(m)? > 0.0) == up {
            hi = m;
        } else {
            lo = m;
        }
    }
    Ok((lo, hi))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math;

    fn scan(f: impl Fn(f64) -> f64, cut: bool, noise: f64, fifth: f64) -> Result<Tracker> {
        let v = [0.0, 0.25, 0.5, 0.75, 1.0].map(&f);
        let mut t = Tracker::new(cut, noise);
        t.walk(Cell { a: 0.0, b: 1.0, v }, fifth, 1e-13, &mut |x| Ok(f(x)))?;
        Ok(t)
    }

    fn found(f: impl Fn(f64) -> f64) -> Option<f64> {
        scan(f, false, 0.0, 0.0).unwrap().found.map(|(lo, hi)| {
            assert!(lo < hi && hi - lo <= 1e-13);
            hi
        })
    }

    #[test]
    fn fifth_power_of_small_numbers() {
        assert_eq!([2.0, 3.0, 0.5, -1.0].map(fifth_power), [32.0, 243.0, 0.03125, -1.0]);
    }

    #[test]
    fn bernstein_matches_known_polynomials() {
        // xᵏ = Σ C(i,k)/C(4,k)·Bᵢ⁴.
        let want = [
            [1.0, 1.0, 1.0, 1.0, 1.0],
            [0.0, 0.25, 0.5, 0.75, 1.0],
            [0.0, 0.0, 1.0 / 6.0, 0.5, 1.0],
            [0.0, 0.0, 0.0, 0.25, 1.0],
            [0.0, 0.0, 0.0, 0.0, 1.0],
        ];
        for (k, w) in want.iter().enumerate() {
            let v = [0.0, 0.25, 0.5, 0.75, 1.0].map(|x: f64| (0..k).fold(1.0, |p, _| p * x));
            for (a, b) in bernstein(&v).iter().zip(w) {
                assert!((a - b).abs() < 1e-14, "{k}: {a} {b}");
            }
        }
    }

    #[test]
    fn interpolation_rests_are_upper_bounds() {
        let w = |x: f64| (0..5).fold(1.0, |p, i| p * (x - f64::from(i) / 4.0));
        let (mut top, mut slope) = (0.0_f64, 0.0_f64);
        for i in 0..=10_000 {
            let x = f64::from(i) / 10_000.0;
            top = top.max(w(x).abs());
            slope = slope.max((w(x + 1e-6) - w(x - 1e-6)).abs() / 2e-6);
        }
        assert!(top / 120.0 < VALUE_REST && top / 120.0 > 0.99 * VALUE_REST);
        assert!(slope / 120.0 < SLOPE_REST && slope / 120.0 > 0.99 * SLOPE_REST);
    }

    #[test]
    fn m_f_015_two_crossings_with_equal_end_signs() {
        // ψ = (t − ¼)(t − ¾): положительна на концах, первый переход вверх — ¾.
        let psi = |t: f64| (t - 0.25) * (t - 0.75);
        assert!((found(psi).unwrap() - 0.75).abs() < 1e-12);
        // Обратный знак: вверх в ¼, хотя на концах знак один.
        assert!((found(|t| -psi(t)).unwrap() - 0.25).abs() < 1e-12);
        // Узкий всплеск между узлами.
        let top = |t: f64| 1e-6 - (t - 0.61) * (t - 0.61);
        assert!((found(top).unwrap() - 0.609).abs() < 1e-12);
    }

    #[test]
    fn m_f_015_touching_is_not_a_crossing() {
        assert_eq!(found(|t| -(t - 0.5) * (t - 0.5)), None);
        assert_eq!(found(|_| 0.0), None);
        assert_eq!(found(|_| -1.0), None);
        assert_eq!(found(|t| 0.5 - t), None);
        // Касание в точке, которая не попадает на границу деления.
        let t = scan(|t| -(t - 0.3) * (t - 0.3), false, 1e-9, 0.0).unwrap();
        assert_eq!(t.found, None);
    }

    #[test]
    fn m_f_015_harmonic_needs_the_fifth_derivative() {
        // На узлах 0, ¼, …, 1 функция sin(8πt) − ½ равна −½: выборки слепы.
        let w = 8.0 * core::f64::consts::PI;
        let f = |t: f64| math::sin(w * t) - 0.5;
        assert_eq!(scan(f, false, 0.0, 0.0).unwrap().found, None);
        let hit = scan(f, false, 0.0, w * w * w * w * w).unwrap().found.unwrap().1;
        assert!((hit - core::f64::consts::PI / 6.0 / w).abs() < 1e-12, "{hit}");
        // То же для нулей: на узлах функция равна +½.
        let up = scan(|t| -f(t), true, 0.1, w * w * w * w * w).unwrap().found.unwrap().1;
        assert!((up - hit).abs() < 1e-12, "{up}");
        // Без границы порядок переходов установить нельзя.
        assert_eq!(scan(f, false, 0.0, f64::INFINITY).unwrap_err(), Error::EventFailure);
        assert_eq!(scan(|_| f64::NAN, false, 0.0, 0.0).unwrap_err(), Error::NotFinite);
    }

    #[test]
    fn m_f_016_crossing_is_confirmed_beyond_noise() {
        let f = |t: f64| 1e-3 * (t - 0.4);
        assert!(scan(f, false, 1e-4, 0.0).unwrap().found.is_some());
        let t = scan(f, false, 1e-3, 0.0).unwrap();
        assert!(t.found.is_none() && (t.pending.unwrap().1 - 0.4).abs() < 1e-12);
        // Возврат вниз снимает неподтверждённое пересечение.
        let t = scan(|t| 1e-3 * (t - 0.4) * (0.8 - t), false, 1e-3, 0.0).unwrap();
        assert!(t.found.is_none() && t.pending.is_none());
    }

    #[test]
    fn m_f_017_cut_needs_both_sides() {
        let line = |z: f64| move |t: f64| t - z;
        let hit = |z, noise| scan(line(z), true, noise, 0.0).unwrap().found.map(|p| p.1);
        assert!((hit(0.5, 0.1).unwrap() - 0.5).abs() < 1e-12);
        assert_eq!(hit(0.05, 0.1), None);
        assert_eq!(hit(0.95, 0.1), None);
        // Сверху вниз — тоже нуль.
        let down = scan(|t| 0.5 - t, true, 0.1, 0.0).unwrap();
        assert!((down.found.unwrap().1 - 0.5).abs() < 1e-12);
        // Два нуля: всплеск между ними больше шума — засчитан первый, меньше —
        // пара не делит шаг: вклад такого излома порядка шума.
        let two = |noise| scan(|t| (t - 0.4) * (t - 0.45), true, noise, 0.0).unwrap().found;
        assert!((two(1e-4).unwrap().1 - 0.4).abs() < 1e-12);
        assert_eq!(two(0.01), None);
    }
}
