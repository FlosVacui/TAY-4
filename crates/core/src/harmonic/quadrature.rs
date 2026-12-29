//! Гармоники выхода характеристики при входе a·sin θ — квадратурой по гладким
//! кускам закона (М-K-040, шаги 1–4).
//!
//! Счёт независим от формул [`super::Describing`]: сюда входит только сам
//! закон. По нему проверяются формулы и считаются высшие гармоники.

use core::f64::consts::{FRAC_PI_2, PI};

use crate::ETA;
use crate::complex::Complex;
use crate::math::{atan2, cos, sin};
use crate::nonlin::{Memory, Nonlinearity, RELAY_BAND};

/// Узлы и веса Гаусса–Лежандра, 8 точек на [−1; 1]; вторая половина зеркальна.
const NODES: [(f64, f64); 4] = [
    (0.183_434_642_495_649_8, 0.362_683_783_378_362),
    (0.525_532_409_916_329, 0.313_706_645_877_887_27),
    (0.796_666_477_413_626_7, 0.222_381_034_453_374_48),
    (0.960_289_856_497_536_3, 0.101_228_536_290_376_26),
];
/// Наибольшая длина части: 1440 узлов на период. М-K-040, шаг 2.
const PART: f64 = 16.0 * PI / 1440.0;
/// Больше стольких порогов на период не разбирается.
const MAX_LEVELS: usize = 5000;

/// Гармоники выхода за период: cₙ = (1/π)∫y(θ)(sin nθ + j·cos nθ)dθ.
///
/// При n = 1 это a·N(a). `mean` — постоянная составляющая.
#[derive(Clone, Debug, PartialEq)]
pub struct Harmonics {
    /// (1/2π)∫y dθ.
    pub mean: f64,
    /// c₁, c₂, … по порядку.
    pub waves: Vec<Complex>,
    /// Наибольший |y| в узлах.
    pub peak: f64,
}

/// Уровни |x|, на которых закон при амплитуде a меняет ветвь. М-K-040, шаг 1.
fn levels(law: &Nonlinearity, a: f64) -> Option<Vec<f64>> {
    let p = law.params();
    let mut v = match law.kind() {
        2 if !law.is_relay() => vec![p[1], p[2]],
        2..=6 => {
            let on = if matches!(law.kind(), 5 | 6) { p[2] } else { p[1] } + RELAY_BAND;
            vec![on, p[1] - RELAY_BAND, ETA]
        }
        8 => vec![(p[1] / p[0]).abs()],
        9 => vec![p[1]],
        10 => {
            let count = (a / p[0] + 0.5).floor();
            if count > MAX_LEVELS as f64 {
                return None;
            }
            (0..count as usize).map(|n| (n as f64 + 0.5) * p[0]).collect()
        }
        // касание противоположной границы после разворота
        11 => vec![(a - 2.0 * p[1]).abs()],
        12 => p.chunks(2).map(|c| c[0].abs()).collect(),
        _ => Vec::new(),
    };
    v.retain(|&v| v > 0.0 && v < a);
    Some(v)
}

/// Гармоники 1…`count` выхода при входе a·sin θ после одного прогревочного
/// периода с начальной памятью М-F-003. Память вызывающего не меняется.
/// `parts` — во сколько раз чаще разбить куски (1 — по спецификации).
/// `None` — амплитуда не положительна или порогов слишком много. М-K-040.
#[must_use]
pub fn harmonics(law: &Nonlinearity, a: f64, count: usize, parts: u32) -> Option<Harmonics> {
    if !(a > 0.0 && a.is_finite()) || parts == 0 {
        return None;
    }
    let mut cuts = vec![0.0, FRAC_PI_2, PI, 3.0 * FRAC_PI_2, 2.0 * PI];
    for v in levels(law, a)? {
        let angle = atan2(v, ((a - v) * (a + v)).sqrt());
        cuts.extend([angle, PI - angle, PI + angle, 2.0 * PI - angle]);
    }
    cuts.sort_by(f64::total_cmp);
    let mut memory = law.initial_memory();
    let step = |theta: f64, memory: &mut Memory| {
        let x = a * sin(theta);
        let y = law.output(x, memory);
        *memory = law.remember(x, y, memory);
        y
    };
    let mut out = Harmonics { mean: 0.0, waves: vec![Complex::ZERO; count], peak: 0.0 };
    for measured in [false, true] {
        for cut in cuts.windows(2) {
            let (from, to) = (cut[0], cut[1]);
            step(from, &mut memory);
            let n = ((to - from) / PART).ceil().max(1.0) * f64::from(parts);
            let half = 0.5 * (to - from) / n;
            let mut k = 0.0;
            while k < n && half > 0.0 {
                let middle = from + (2.0 * k + 1.0) * half;
                k += 1.0;
                let left = NODES.iter().rev().map(|&(x, w)| (-x, w));
                for (x, w) in left.chain(NODES) {
                    let theta = middle + half * x;
                    let y = step(theta, &mut memory);
                    if !measured {
                        continue;
                    }
                    out.peak = out.peak.max(y.abs());
                    let part = w * half * y / PI;
                    out.mean += 0.5 * part;
                    for (i, wave) in out.waves.iter_mut().enumerate() {
                        let angle = (i + 1) as f64 * theta;
                        *wave = *wave + Complex::new(sin(angle), cos(angle)) * part;
                    }
                }
            }
        }
    }
    Some(out)
}

/// N(a) квадратурой; `None` — не определён (шаг 5). М-K-040.
#[must_use]
pub fn describing_by_quadrature(law: &Nonlinearity, a: f64, parts: u32) -> Option<Complex> {
    if law.is_linear() {
        return None;
    }
    let h = harmonics(law, a, 1, parts)?;
    let c = h.waves[0];
    (h.peak > 0.0 && c.abs() >= 1e-9 * h.peak).then(|| c * (1.0 / a))
}
