//! Линейная система по многочленам эталона: точки между узлами `fixtures`.
//!
//! Это не расчёт программы, а заполнение промежутков для вида. Верность держит
//! сверка: кривая обязана пройти через каждый узел эталона.

use tay4_core::Complex;
use tay4_core::math::{cos, exp, exp10, sin};

use super::fixture::Fixture;

/// Многочлены; старшая степень — первой.
pub(crate) struct Linear {
    pub(crate) open: [Vec<f64>; 2],
    pub(crate) closed: [Vec<f64>; 2],
    /// Полюсы замкнутой системы.
    poles: Vec<Complex>,
    /// Запаздывание прямой цепи, с. Тогда `open` — часть без него, обратная связь
    /// единичная, и Φ = W/(1 + W).
    pub(crate) delay: f64,
}

fn complex(re: f64, im: f64) -> Complex {
    Complex { re, im }
}

fn horner(p: &[f64], s: Complex) -> Complex {
    p.iter().fold(complex(0.0, 0.0), |acc, &c| acc * s + complex(c, 0.0))
}

fn derivative(p: &[f64]) -> Vec<f64> {
    let n = p.len() - 1;
    p[..n].iter().enumerate().map(|(i, c)| c * (n - i) as f64).collect()
}

fn trim(p: Vec<f64>) -> Vec<f64> {
    let first = p.iter().position(|&c| c != 0.0).unwrap_or(p.len());
    p[first..].to_vec()
}

impl Linear {
    pub(crate) fn read(fx: &Fixture) -> Self {
        let poly = |name| trim(fx.num("scheme", name));
        let (re, im) = (fx.num("roottab", "cden.re"), fx.num("roottab", "cden.im"));
        Self {
            open: [poly("P13DC"), poly("P14B0")],
            closed: [poly("P1658"), poly("P1584")],
            poles: re.into_iter().zip(im).map(|(re, im)| complex(re, im)).collect(),
            delay: 0.0,
        }
    }

    /// UC-04 с запаздыванием. Многочлены эталона содержат дробь Паде, а нужно
    /// точное запаздывание, поэтому рациональная часть берётся у τ = 0.
    pub(crate) fn delayed(fx: &Fixture, base: &Fixture) -> Self {
        assert!(["TauH", "TauG"].iter().all(|t| fx.one("cls", t) == 0.0), "{}", fx.id);
        Self { delay: fx.one("cls", "TauW"), ..Self::read(base) }
    }

    /// Числитель разомкнутой системы не нулевой.
    pub(crate) fn has_open(&self) -> bool {
        !self.open[0].is_empty()
    }

    pub(crate) fn open_at(&self, omega: f64) -> Complex {
        let shift = complex(cos(omega * self.delay), -sin(omega * self.delay));
        ratio(&self.open, omega) * shift
    }

    pub(crate) fn closed_at(&self, omega: f64) -> Complex {
        if self.delay == 0.0 {
            return ratio(&self.closed, omega);
        }
        let w = self.open_at(omega);
        w / (complex(1.0, 0.0) + w)
    }

    /// Реакция на единичную ступеньку и её производная: сумма по корням.
    pub(crate) fn step(&self, t: f64) -> (f64, f64) {
        let [num, den] = &self.closed;
        let slope = derivative(den);
        let start = num.last().unwrap() / den.last().unwrap();
        self.poles.iter().fold((start, 0.0), |(y, v), &p| {
            let e = exp(p.re * t);
            let growth = complex(e * cos(p.im * t), e * sin(p.im * t));
            let residue = horner(num, p) / horner(&slope, p) * growth;
            (y + (residue / p).re, v + residue.re)
        })
    }

    /// Ступенька у контура с запаздыванием: РК4, шаг — доля τ. Здесь y —
    /// выход звена до запаздывания; его вход u = 1 − y(t − τ), между узлами —
    /// кубика Эрмита по y и y'.
    pub(crate) fn delayed_step(&self, to: f64) -> (Vec<f64>, Vec<f64>) {
        const PER_DELAY: usize = 64;
        let [num, den] = &self.open;
        let n = den.len() - 1;
        assert!(num.len() <= n, "нужна строго правильная дробь");
        let h = self.delay / PER_DELAY as f64;
        // x — выход звена 1/den и его производные, по возрастанию порядка
        let slope = |x: &[f64], u: f64| -> Vec<f64> {
            let own: f64 = x.iter().enumerate().map(|(k, v)| den[n - k] * v).sum();
            x[1..].iter().copied().chain([(u - own) / den[0]]).collect()
        };
        let output = |x: &[f64]| -> f64 { num.iter().rev().zip(x).map(|(b, v)| b * v).sum() };
        let shift = |x: &[f64], k: &[f64], h: f64| -> Vec<f64> {
            x.iter().zip(k).map(|(x, k)| x + h * k).collect()
        };
        let (mut x, mut y, mut v) = (vec![0.0; n], vec![0.0], vec![0.0]);
        let steps = (to / h).ceil() as usize;
        for i in 0..steps {
            // Вход в начале, середине и конце шага
            let u = match i.checked_sub(PER_DELAY) {
                None => [1.0; 3],
                Some(j) => {
                    let middle = (y[j] + y[j + 1]) / 2.0 + h * (v[j] - v[j + 1]) / 8.0;
                    [1.0 - y[j], 1.0 - middle, 1.0 - y[j + 1]]
                }
            };
            let a = slope(&x, u[0]);
            let b = slope(&shift(&x, &a, h / 2.0), u[1]);
            let c = slope(&shift(&x, &b, h / 2.0), u[1]);
            let d = slope(&shift(&x, &c, h), u[2]);
            for k in 0..n {
                x[k] += h / 6.0 * (a[k] + 2.0 * b[k] + 2.0 * c[k] + d[k]);
            }
            y.push(output(&x));
            // Разрыв входа только у t = τ, y' там непрерывна при порядке ≥ 2
            let next = match (i + 1).checked_sub(PER_DELAY) {
                None => 1.0,
                Some(j) => 1.0 - y[j],
            };
            v.push(output(&slope(&x, next)));
        }
        // Запаздывание — в самом звене: выход контура сдвинут на τ
        let shown = vec![0.0; PER_DELAY].into_iter().chain(y).take(steps + 1).collect();
        ((0..=steps).map(|i| i as f64 * h).collect(), shown)
    }

    /// Узлы `nyq` — у |W| между 10⁻³ и 10³: дальше их допуск определяет не
    /// рисунок.
    pub(crate) fn check_open(&self, fx: &Fixture) {
        let (x, re, im) = (fx.num("nyq", "x"), fx.num("nyq", "re"), fx.num("nyq", "im"));
        let code = fx.int("nyq", "code");
        let mut seen = 0;
        for k in 0..x.len() {
            let size = complex(re[k], im[k]).abs();
            if code[k] != 0 || !(1e-3..1e3).contains(&size) {
                continue;
            }
            let w = self.open_at(exp10(x[k]));
            let miss = complex(w.re - re[k], w.im - im[k]).abs();
            assert!(miss <= 1e-9 * size, "{}: W(10^{}) = {w:?}", fx.id, x[k]);
            seen += 1;
        }
        assert!(seen >= 5, "{}: сверено узлов {seen}", fx.id);
    }

    pub(crate) fn check_closed(&self, fx: &Fixture) {
        let (x, a, code) = (fx.num("ach", "x"), fx.num("ach", "A"), fx.int("ach", "code"));
        let mut seen = 0;
        for k in 0..x.len() {
            if code[k] != 0 || a[k] < 1e-3 {
                continue;
            }
            let mine = self.closed_at(exp10(x[k])).abs();
            assert!(
                (mine - a[k]).abs() <= 1e-9 * a[k].max(1.0),
                "{}: A(10^{}) = {mine}",
                fx.id,
                x[k]
            );
            seen += 1;
        }
        assert!(seen >= 5, "{}: сверено узлов {seen}", fx.id);
    }

    pub(crate) fn check_step(&self, fx: &Fixture) {
        for (t, y) in fx.num("cls", "t").into_iter().zip(fx.num("cls", "y")) {
            let mine = self.step(t).0;
            // ошибка РК4 с шагом 0,005 на этих системах — меньше 10⁻⁷
            assert!((mine - y).abs() < 1e-7, "{}: y({t}) = {mine}, эталон {y}", fx.id);
        }
    }
}

fn ratio([num, den]: &[Vec<f64>; 2], omega: f64) -> Complex {
    horner(num, complex(0.0, omega)) / horner(den, complex(0.0, omega))
}
