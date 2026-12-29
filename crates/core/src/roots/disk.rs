//! Круг вокруг точки: сколько в нём корней (теорема Руше, М-C-052), радиус
//! группы (М-C-018, п. 5) и ошибка её центра (М-D-009).

use super::cluster::rescale;
use super::eval::{LIMIT, taylor};
use crate::complex::ComplexDd;
use crate::dd::Dd;
use crate::math::{exp, exponent, ldexp, ln};
use crate::{U, U_DD};

/// Шаг сетки радиусов у ошибки центра: 2^(1/4).
const STEP: f64 = 1.189_207_115_002_721;

/// Многочлен с мажорантой и запасом γ на ошибку сборки (М-C-017).
#[derive(Clone, Copy)]
pub(super) struct Input<'a> {
    pub(super) a: &'a [Dd],
    pub(super) m: &'a [f64],
    pub(super) gamma: f64,
}

/// Модули коэффициентов Тейлора |Tₖ(c)| и их ошибки εₖ(c) в замене p = 2^σ·t.
///
/// Масштаб у всех членов общий, поэтому решения от σ не зависят, а степени
/// радиуса не выходят за диапазон.
pub(super) struct Disk {
    size: Vec<f64>,
    noise: Vec<f64>,
    sigma: i32,
    /// |c| в исходном масштабе.
    center: f64,
}

/// Доли остальных членов против члена `T_μ`: степени ниже μ и выше μ.
type Shares = (f64, f64);

impl Disk {
    /// `reach` — ожидаемый размер круга: по нему и по |c| выбирается масштаб.
    pub(super) fn new(p: Input<'_>, c: ComplexDd, reach: f64) -> Self {
        let center = c.abs();
        let sigma = exponent(center.max(reach)).map_or(0, |e| e + 1);
        let (a, m) = rescale(p.a, p.m, sigma);
        let n = a.len() - 1;
        let t = taylor(&a, &m, ComplexDd::new(c.re.ldexp(-sigma), c.im.ldexp(-sigma)), n);
        let noise = |(b, bm): (&f64, &f64)| U_DD * (4.0 * n as f64 * b + p.gamma * bm);
        Self {
            size: t.t.iter().map(|x| x.abs()).collect(),
            noise: t.b.iter().zip(&t.bm).map(noise).collect(),
            sigma,
            center,
        }
    }

    /// θ₋ и θ₊ на окружности радиуса `r`. Не числа, если |`T_μ`| ≤ `ε_μ`.
    fn shares(&self, mu: usize, r: f64) -> Shares {
        let main = self.size[mu] - self.noise[mu];
        if main <= 0.0 {
            return (f64::NAN, f64::NAN);
        }
        let r = ldexp(r, -self.sigma);
        let term = |k: usize| (self.size[k] + self.noise[k]) / main;
        let (mut below, mut above) = (0.0, 0.0);
        let mut power = 1.0;
        for k in (0..mu).rev() {
            power /= r;
            below += term(k) * power;
        }
        power = 1.0;
        for k in mu + 1..self.size.len() {
            power *= r;
            above += term(k) * power;
        }
        (below, above)
    }

    /// В круге радиуса `r` ровно μ корней: член `T_μ·r^μ` больше суммы
    /// остальных вместе с их ошибками. М-C-052, п. 1.
    pub(super) fn holds(&self, mu: usize, r: f64) -> bool {
        let (below, above) = self.shares(mu, r);
        below + above < 1.0
    }

    /// Наименьший из R₀, 2R₀, 4R₀, … меньше `cover`, при котором в круге ровно
    /// μ корней и он не задевает чужие: `free` — расстояние до ближайшего
    /// чужого круга. М-C-018, п. 5.
    pub(super) fn radius(&self, mu: usize, cover: f64, free: f64) -> Option<f64> {
        let n = self.size.len() as f64 - 1.0;
        let start = n * (self.size[0] + self.noise[0]) / self.size[mu];
        let mut r = ldexp(exp(ln(start) / mu as f64), self.sigma);
        // r = 0 — корень точный, удваивать нечего
        while r > 0.0 && r < cover && r < free {
            if self.holds(mu, r) {
                return Some(r);
            }
            r *= 2.0;
        }
        None
    }

    /// Ошибка центра: |c − среднее корней группы| для круга `start`, в котором
    /// ровно μ корней. Наименьшее значение оценки по непрерывной области, где
    /// верна теорема Руше. М-D-009.
    pub(super) fn center_error(&self, mu: usize, start: f64) -> f64 {
        let main = self.size[mu] - self.noise[mu];
        let step = ldexp((self.size[mu - 1] + self.noise[mu - 1]) / main, self.sigma);
        let bound = |r: f64| -> Option<f64> {
            let (below, above) = self.shares(mu, r);
            let rest = 1.0 - below - above;
            // NaN — вне области
            (rest > 0.0).then(|| {
                let x = below * above / rest;
                // ln(1 + x) ≤ x; при малом x логарифм потерял бы значение
                r * if x < 1e-3 { x } else { ln(1.0 + x) }
            })
        };
        // При μ = n старших членов нет: остаётся линейный член
        if mu + 1 == self.size.len() {
            return (step / mu as f64 + U * self.center).min(LIMIT);
        }
        let scan = |factor: f64| {
            let radii = core::iter::successors(Some(start), move |r| Some(r * factor));
            radii
                .take_while(|r| (1.0 / LIMIT..LIMIT).contains(r))
                .map_while(bound)
                .fold(f64::INFINITY, f64::min)
        };
        let error = (step + scan(STEP).min(scan(1.0 / STEP))) / mu as f64 + U * self.center;
        if error < LIMIT { error } else { LIMIT }
    }
}
