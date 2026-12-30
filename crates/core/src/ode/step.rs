//! Принятый шаг глазами приёмника: момент и плотный вывод (М-F-014).

use super::tableau::Dense;

/// Принятый шаг интегратора. Соседние шаги стыкуются, каждое событие стоит на
/// границе шага: внутри него траектория гладкая. М-F-013, М-F-014.
pub struct Step<'a> {
    dense: Dense<'a>,
    sizes: [f64; 2],
}

/// Многочлен четвёртой степени на шаге [`start`; `end`]: линейная комбинация
/// состояний между принятыми точками. М-F-014.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quartic {
    /// Начало шага.
    pub start: f64,
    /// Конец шага.
    pub end: f64,
    /// Значение в начале и коэффициенты r₂…r₅.
    r: [f64; 5],
}

impl<'a> Step<'a> {
    pub(super) fn new(dense: Dense<'a>, sizes: [f64; 2]) -> Self {
        Self { dense, sizes }
    }

    /// Наибольшие [`super::System::sizes`] от начала расчёта до начала этого шага.
    #[must_use]
    pub fn sizes(&self) -> [f64; 2] {
        self.sizes
    }

    /// Начало шага.
    #[must_use]
    pub fn start(&self) -> f64 {
        self.dense.t
    }

    /// Конец шага.
    #[must_use]
    pub fn end(&self) -> f64 {
        self.dense.t1
    }

    /// Σ wⱼ·Y_{first + j} как функция времени на шаге. Координаты за концом
    /// состояния в сумму не входят. М-F-014.
    #[must_use]
    pub fn combine(&self, first: usize, weights: &[f64]) -> Quartic {
        let n = self.dense.y0.len();
        let sum = |row: &[f64]| weighted(row, first, weights);
        let part = |i: usize| sum(&self.dense.r[i * n..(i + 1) * n]);
        let r = [sum(self.dense.y0), part(0), part(1), part(2), part(3)];
        Quartic { start: self.dense.t, end: self.dense.t1, r }
    }

    /// Та же сумма в конце шага: многочлен для неё не нужен.
    #[must_use]
    pub fn combine_end(&self, first: usize, weights: &[f64]) -> f64 {
        weighted(self.dense.y1, first, weights)
    }
}

/// Σ wⱼ·row_{first + j}; координат за концом строки в сумме нет.
fn weighted(row: &[f64], first: usize, weights: &[f64]) -> f64 {
    let own = row.get(first..).unwrap_or(&[]);
    weights.iter().zip(own).fold(0.0, |a, (w, x)| a + w * x)
}

impl Quartic {
    /// Доля шага; за его краями — край.
    fn share(&self, t: f64) -> f64 {
        ((t - self.start) / (self.end - self.start)).clamp(0.0, 1.0)
    }

    /// Значение в момент `t`; за краями шага — на краю: продолжение запрещено.
    /// М-F-014.
    #[must_use]
    pub fn value(&self, t: f64) -> f64 {
        let x = self.share(t);
        let [y, a, b, c, d] = self.r;
        let q = 1.0 - x;
        y + x * (a + q * (b + x * (c + q * d)))
    }

    /// Производная того же многочлена, 1/с. На краях шага равна правой части, а
    /// её нуль внутри — вершина [`Quartic::value`]. М-F-014.
    #[must_use]
    pub fn rate(&self, t: f64) -> f64 {
        let x = self.share(t);
        let [_, a, b, c, d] = self.r;
        let q = 1.0 - x;
        // P = y + x·A, A = a + q·B, B = b + x·C, C = c + q·d
        let inner = c + q * d;
        let middle = b + x * inner;
        let slope = inner - x * d;
        (a + q * middle + x * (q * slope - middle)) / (self.end - self.start)
    }
}
