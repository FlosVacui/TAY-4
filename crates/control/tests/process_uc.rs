//! Сценарии UC-04…UC-07 на готовом процессе: таблицы «Сверка временных
//! показателей сценариев» в `docs/math/f_process.md`, раздел 4, и
//! `docs/requirements/use-cases.md`.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use common::*;
use tay4_control::Position::{G, H, InF, N, R, W};
use tay4_control::process::window::DurationSource;
use tay4_control::process::{StepCheck, duration, poles};
use tay4_control::{Halt, LetterValues, LinearModel, Mode, Process, ProcessModel, Settings};
use tay4_core::math::{ln, sin};
use tay4_core::pade::PadeOrder;

/// Кривая с наклонами: между узлами — кубический многочлен Эрмита.
struct Hermite {
    t: Vec<f64>,
    y: Vec<f64>,
    dy: Vec<f64>,
}

impl Hermite {
    fn new(m: &ProcessModel, end: &str, n: usize) -> Self {
        let r = ok(m, &grid("0", end, n), &main_mode());
        let column = |j| r.out.column(j).collect();
        Self { t: r.out.times().to_vec(), y: column(Y), dy: column(DY) }
    }

    fn at(&self, k: usize, x: f64) -> f64 {
        let h = self.t[k + 1] - self.t[k];
        let (a, b, p, q) = (self.y[k], self.y[k + 1], h * self.dy[k], h * self.dy[k + 1]);
        let c = 3.0 * (b - a) - 2.0 * p - q;
        let d = p + q - 2.0 * (b - a);
        a + x * (p + x * (c + x * d))
    }

    /// Нуль `f` на [0; 1]: концы разного знака.
    fn zero(f: impl Fn(f64) -> f64) -> f64 {
        let (mut a, mut b) = (0.0, 1.0);
        let left = f(0.0) > 0.0;
        for _ in 0..60 {
            let m = 0.5 * (a + b);
            if (f(m) > 0.0) == left { a = m } else { b = m }
        }
        a
    }

    /// Максимумы: момент и значение.
    fn tops(&self) -> Vec<(f64, f64)> {
        let mut out = vec![];
        for k in 0..self.t.len() - 1 {
            if self.dy[k] > 0.0 && self.dy[k + 1] <= 0.0 {
                let slope = |x: f64| (self.at(k, x + 1e-4) - self.at(k, x - 1e-4)) / 2e-4;
                let x = Self::zero(slope);
                out.push((self.t[k] + x * (self.t[k + 1] - self.t[k]), self.at(k, x)));
            }
        }
        out
    }

    /// Последний выход из полосы ±5 % вокруг `end`.
    fn settling(&self, end: f64) -> f64 {
        let out = |y: f64| (y / end - 1.0).abs() - 0.05;
        let k = (0..self.t.len() - 1).rev().find(|&k| out(self.y[k]) > 0.0).unwrap();
        let x = Self::zero(|x| out(self.at(k, x)));
        self.t[k] + x * (self.t[k + 1] - self.t[k])
    }

    /// Наибольшее y на [a; b] вместе с концами.
    fn max(&self, a: f64, b: f64, tops: &[(f64, f64)]) -> f64 {
        let inside = |t: f64| t >= a - 1e-9 && t <= b + 1e-9;
        let nodes = self.t.iter().zip(&self.y).filter(|(t, _)| inside(**t)).map(|(_, y)| *y);
        nodes.chain(tops.iter().filter(|p| inside(p.0)).map(|p| p.1)).fold(f64::MIN, f64::max)
    }
}

const PLANT: &str = "1/((1.17p+1)(0.73p+1)(0.37p+1))";

fn critical() -> f64 {
    let t = [1.17, 0.73, 0.37];
    t.iter().sum::<f64>() * t.iter().map(|x| 1.0 / x).sum::<f64>() - 1.0
}

#[test]
fn uc_04_delay_and_the_leading_mode() {
    let k = 0.4 * critical();
    let gain = format!("{k:.12}");
    // y − y∞ после затухания остальных мод: одна пара σ ± jω
    for (tau, re, im) in [
        ("0.1755", -0.167_931_23, 1.822_709_35),
        ("0.3510", -0.008_067_83, 1.680_692_85),
        ("0.5265", 0.094_613_44, 1.539_029_81),
    ] {
        let w = format!("exp(-{tau}p)*{PLANT}");
        let m = model(&[(W, 21, &[&w]), (R, 1, &[&gain]), STEP]);
        let r = ok(&m, &grid("0", "30", 300), &main_mode());
        let end = k / (1.0 + k);
        // d₂ = 2e^(σh)cos(ωh)·d₁ − e^(2σh)·d₀, шаг h = 0,5 с
        let d = |i: usize| r.at(200 + 5 * i, Y) - end;
        let det = d(1) * d(1) - d(0) * d(2);
        let p = (d(1) * d(2) - d(0) * d(3)) / det;
        let q = (d(2) * d(2) - d(1) * d(3)) / det;
        near(ln(q), re, 2e-6); // e^(2σh), 2h = 1 с
        let c = p / (2.0 * q.sqrt());
        near(tay4_core::math::atan2((1.0 - c * c).sqrt(), c) / 0.5, im, 2e-6);
        // Вторая кривая: h = y при H = 1, u = K·e
        near(r.last(U), k * r.last(E), 1e-11);
    }
}

#[test]
fn uc_05_quality_for_seven_gains() {
    for (share, end, top, at, sigma, settled) in [
        (0.10, 0.504_580, 0.555_602, 3.138_037, 10.111_83, 4.115_627),
        (0.15, 0.604_389, 0.709_499, 2.685_352, 17.391_20, 3.788_019),
        (0.20, 0.670_725, 0.833_081, 2.411_375, 24.205_93, 4.997_526),
        (0.25, 0.718_010, 0.936_868, 2.221_289, 30.481_19, 4.870_927),
        (0.30, 0.753_419, 1.026_574, 2.078_738, 36.255_33, 6.035_277),
        (0.35, 0.780_928, 1.105_690, 1.966_305, 41.586_62, 5.951_128),
        (0.40, 0.802_915, 1.176_521, 1.874_435, 46.531_10, 7.138_295),
    ] {
        let k = share * critical();
        let m = model(&[(W, 21, &[PLANT]), (R, 1, &[&format!("{k:.12}")]), STEP]);
        let c = Hermite::new(&m, "40", 8000);
        near(c.y[8000], end, 1e-6);
        let limit = k / (1.0 + k);
        let (t, y) = c.tops()[0];
        near(y, top, 6e-7);
        near(t, at, 2e-6);
        near((y / limit - 1.0) * 100.0, sigma, 2e-5);
        near(c.settling(limit), settled, 2e-6);
    }
}

#[test]
fn uc_06_astatic() {
    // Регулятор 1/p стоит на месте звена 1/(1,17p + 1)
    let m = model(&[(W, 21, &["0.92058/((0.73p+1)(0.37p+1))"]), (R, 6, &["1", "0"]), STEP]);
    let c = Hermite::new(&m, "40", 8000);
    let (t, y) = c.tops()[0];
    near(c.y[8000], 1.0, 1e-6);
    near(y, 1.241_421, 6e-7);
    near(t, 3.687_650, 2e-6);
    near((y - 1.0) * 100.0, 24.142_09, 2e-5);
    near(c.settling(1.0), 7.703_825, 2e-6);
}

fn relay(tau: &str) -> ProcessModel {
    model_nr(&[
        (W, 5, &["15", "0", "2.2", "1.5"]),
        (R, 3, &["1", tau]),
        (G, 1, &["0"]),
        (N, 2, &["2.1", "1.8", "1.8", "0"]),
        (InF, 4, &["10", "9"]),
    ])
}

#[test]
fn uc_07_self_oscillation() {
    for (tau, amplitude, omega, period, window) in [
        ("1.0", 4.014_489, 1.190_537, 5.277_605, 0.038),
        ("1.6", 4.468_265, 0.999_080, 6.288_969, 0.068),
        ("2.15", 4.451_384, 0.905_497, 6.938_937, 0.214),
        ("3.0", 4.150_875, 0.820_612, 7.656_706, 0.061),
        ("4.0", 3.676_958, 0.761_818, 8.247_618, -0.419),
    ] {
        let c = Hermite::new(&relay(tau), "500", 50_000);
        let tops = c.tops();
        let late: Vec<_> = tops.iter().filter(|p| p.0 >= 300.0 && p.1 > 0.0).collect();
        let mean = late.iter().map(|p| p.1).sum::<f64>() / late.len() as f64;
        let step = (late[late.len() - 1].0 - late[0].0) / (late.len() - 1) as f64;
        near(mean, amplitude, 1e-6);
        near(step, period, 2e-6);
        near(2.0 * core::f64::consts::PI / step, omega, 1e-6);
        near((c.max(40.0, 50.0, &tops) / mean - 1.0) * 100.0, window, 6e-4);
    }
}

#[test]
fn uc_07_below_and_above_the_region() {
    for (tau, want) in [("0.35", 0.192_893), ("6.5", 2.839_054)] {
        let r = ok(&relay(tau), &grid("0", "50", 50_000), &main_mode());
        let top = (30_000..=50_000).map(|k| r.at(k, Y).abs()).fold(0.0, f64::max);
        near(top, want, 1e-6);
    }
}

#[test]
fn harmonic_input_against_the_exact_answer() {
    // y′ = −y + sin(20t): (sin 20t − 20cos 20t + 20e⁻ᵗ)/401, редкая сетка
    let m = model(&[(W, 21, &["1/(p+1)"]), (H, 1, &["0"]), (InF, 3, &["1", "20", "0"])]);
    let r = ok(&m, &grid("0", "10", 2), &main_mode());
    // Четверть периода — π/40 с
    assert!(r.process.stats().unwrap().accepted >= 128);
    for k in 0..=2 {
        let t = 5.0 * k as f64;
        let e = tay4_core::math::exp(-t);
        let want = (sin(20.0 * t) - 20.0 * tay4_core::math::cos(20.0 * t) + 20.0 * e) / 401.0;
        near(r.at(k, Y), want, 1e-10);
    }
}

#[test]
fn duration_from_the_real_roots() {
    // Старшая мода m — из независимого счёта (mpmath, 30 знаков); T = 6/|m| при
    // m < −0,6, иначе 10 с
    let gain = |share: f64| format!("{:.12}", share * critical());
    let gains = [gain(0.1), gain(0.15), gain(0.4)];
    let uc_05 = |i: usize| vec![(W, 21, vec![PLANT]), (R, 1, vec![&gains[i][..]])];
    let uc_06 = vec![(W, 21, vec!["0.92058/((0.73p+1)(0.37p+1))"]), (R, 6, vec!["1", "0"])];
    let uc_04 = vec![
        (W, 21, vec!["exp(-0.1755p)/((1.17p+1)(0.73p+1)(0.37p+1))"]),
        (R, 1, vec![&gains[2][..]]),
    ];
    // Все четыре звена динамические, G — местная связь
    let local = vec![
        (W, 21, vec!["1/((1.17p+1)(0.73p+1))"]),
        (R, 21, vec!["2/(0.5p+1)"]),
        (H, 21, vec!["1/(0.2p+1)"]),
        (G, 21, vec!["0.5/(0.3p+1)"]),
    ];
    let fast = vec![(W, 21, vec!["1/((0.1p+1)(0.2p+1))"])];
    let triple = vec![(W, 21, vec!["1/(0.5p+1)^3"]), (H, 1, vec!["0"])];
    for (cells, m, end) in [
        (uc_05(0), -0.787_068_693_176, "7.6"),
        (uc_05(1), -0.695_912_621_662, "8.6"),
        (uc_05(2), -0.398_961_344_990, "10"),
        (uc_06, -0.407_707_432_741, "10"),
        (uc_04, -0.167_931_23, "10"),
        (fast, -7.5, "0.8"),
        (triple, -2.0, "3"),
        (local, -0.891_236_950_107, "6.7"),
    ] {
        let mut cells: Vec<Cell<'_>> = cells.iter().map(|(p, k, t)| (*p, *k, &t[..])).collect();
        cells.push(STEP);
        let v = variant(&cells);
        let model = model_of(&v);
        for mode in [Mode::Main, Mode::Compat11] {
            let found = poles(&model, PadeOrder::P4, mode, &()).unwrap().unwrap();
            let top = found.iter().map(|p| p.value.re).fold(f64::MIN, f64::max);
            near(top, m, if mode == Mode::Main { 1e-7 } else { 1e-3 });
            assert_eq!(duration(&model, Some(&found)), (q(end), DurationSource::Poles), "{m}");
        }
        // Тот же многочлен, что в линейном расчёте
        let linear = LinearModel::build(&v, &LetterValues::from(&v.letters), PadeOrder::P4);
        let roots = tay4_core::roots::find(linear.unwrap().characteristic(), &()).unwrap();
        let found = poles(&model, PadeOrder::P4, Mode::Main, &()).unwrap().unwrap();
        assert_eq!(roots.groups().len(), found.len());
        // Круг корня передан: без него проверка шага РК4 поверила бы центру
        assert!(found.iter().all(|p| p.radius > 0.0 && p.radius < 1e-3), "{m}");
        for (a, b) in roots.groups().iter().zip(&found) {
            assert!((a.center - b.value).abs() <= a.radius + b.radius, "{m}");
        }
        // К концу такого окна процесс затух: от скачка осталось меньше 2 %, у
        // тройного корня — (1 + 6 + 18)·e⁻⁶ = 6,2 %
        if end != "10" {
            let y = |to| ok(&model, &grid("0", to, 100), &main_mode()).last(Y);
            assert!((y(end) / y("40") - 1.0).abs() < if end == "3" { 0.063 } else { 0.02 }, "{m}");
        }
    }
    // Режим 1.1 ищет корни своим методом: тройной корень у него распадается
    let triple = model(&[(W, 21, &["1/(0.5p+1)^3"]), (H, 1, &["0"])]);
    let count = |mode| poles(&triple, PadeOrder::P4, mode, &()).unwrap().unwrap().len();
    assert_eq!((count(Mode::Main), count(Mode::Compat11)), (1, 3));
    // Поиск не сошёлся — корней нет, а не «какие получились»: Паде порядка 10 в
    // трёх звеньях и метод 1.1
    let hard = model(&[
        (W, 21, &["1.0040*exp(-0.05p)/((0.3153p+1)(2.410p+1))"]),
        (R, 21, &["0.99701/(0.04557p+1)"]),
        (H, 21, &["0.2793*exp(-0.1p)/(2.548p+1)"]),
    ]);
    assert_eq!(poles(&hard, PadeOrder::P10, Mode::Compat11, &()), Ok(None));
    assert!(poles(&hard, PadeOrder::P10, Mode::Main, &()).unwrap().is_some());
    // При включённой N корни не нужны; отмена — это отмена, а не «нет корней»
    let relay = relay("1.0");
    assert_eq!(duration(&relay, None), (q("10"), DurationSource::Nonlinear));
    let stop = std::sync::atomic::AtomicBool::new(true);
    let end = poles(&relay, PadeOrder::P4, Mode::Main, &stop);
    assert_eq!(end, Err(tay4_control::ProcessError::Cancelled));
}

#[test]
fn rk4_step_against_the_real_roots() {
    // W = 1/((0,1p + 1)(0,2p + 1)), H = 1: p = −7,5 ± 6,61j. Шаг 0,4 с раскачивает
    // эту моду, шаг 0,2 с — нет
    let m = model(&[(W, 21, &["1/((0.1p+1)(0.2p+1))"]), STEP]);
    let found = poles(&m, PadeOrder::P4, Mode::Compat11, &()).unwrap();
    let s = Settings { poles: found, ..compat() };
    let stable = Process::new(&m, &grid("0", "4", 20), &s).unwrap();
    assert_eq!(stable.step_check(), StepCheck::Passed);
    let e = Process::new(&m, &grid("0", "4", 10), &s).unwrap_err();
    assert_eq!(e.halt(), Some(Halt::Rk4Unstable));
}
