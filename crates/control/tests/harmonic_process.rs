//! Устойчивость автоколебаний по гармонической линеаризации против процесса
//! (М-K-043, UC-07): реле и законы 7…12, устойчивые объекты, с запаздыванием и
//! без.
//!
//! Процесс начинается с того состояния W, которое было бы у гармонических
//! колебаний данной амплитуды. К устойчивому циклу амплитуда обязана прийти от
//! 0,93a и от 1,07a. Неустойчивый — граница: снизу колебания затухают или приходят
//! к меньшему устойчивому циклу, сверху уходят к большему или растут без предела.
//! Начало — 0,5a и 1,3a, а если соседний цикл ближе — среднее геометрическое с
//! ним. Ближе к неустойчивому начинать нельзя: у порога реле сама первая
//! гармоника ошибается на несколько процентов.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use common::{Y, main_mode, model_of, variant};
use tay4_control::Position::{InF, N, W};
use tay4_control::process::Grid;
use tay4_control::{HarmonicModel, LetterValues, Mode, Process, Settings};
use tay4_core::Complex;
use tay4_core::harmonic::{CycleStability, Filtering};
use tay4_core::ode::Trajectory;
use tay4_core::pade::PadeOrder;
use tay4_core::poly::RBig;

/// Периодов в прогоне.
const PERIODS: f64 = 60.0;

/// Один объект и закон: знаменатель W в f64 — по нему строится начальное
/// состояние.
struct Case {
    law: (u8, &'static [&'static str]),
    gain: f64,
    lags: &'static [f64],
    integrator: bool,
    delay: f64,
    /// Ожидаемые выводы по возрастанию амплитуды.
    verdicts: &'static [CycleStability],
}

impl Case {
    fn formula(&self) -> String {
        let lags: String = self.lags.iter().map(|t| format!("*({t}p+1)")).collect();
        let first = if self.integrator { "p" } else { "1" };
        let delay =
            if self.delay > 0.0 { format!("exp(-{}p)*", self.delay) } else { String::new() };
        format!("{delay}{}/({first}{lags})", self.gain)
    }

    /// D(jω) без запаздывания.
    fn den(&self, omega: f64) -> Complex {
        let p = Complex::new(0.0, omega);
        let first = if self.integrator { p } else { Complex::ONE };
        self.lags.iter().fold(first, |d, &t| d * (p * t + Complex::ONE))
    }

    /// Наибольшее |y| за последние три периода при старте с амплитуды `a`;
    /// бесконечность — процесс ушёл за предел счёта.
    fn settle(&self, a: f64, omega: f64) -> f64 {
        let v =
            variant(&[(N, self.law.0, self.law.1), (W, 21, &[&self.formula()]), (InF, 1, &["0"])]);
        let model = model_of(&v);
        // старт с наибольшего входа: реле там уже включено, а люфт выбран, и
        // память N та же, что у колебаний. y = K·s₁ = −a·cos ωt, sᵢ — производные s₁ (М-F-004)
        let order = self.lags.len() + usize::from(self.integrator);
        let mut s = Complex::new(-a / self.gain, 0.0);
        let mut start = Vec::new();
        for _ in 0..order {
            start.push(s.re);
            s = s * Complex::new(0.0, omega);
        }
        let end = RBig::try_from(PERIODS * core::f64::consts::TAU / omega).unwrap();
        let nodes = 40 * PERIODS as usize;
        let grid = Grid::new(&RBig::ZERO, &end, nodes).unwrap();
        let settings = Settings { start: Some(start), verify: false, ..main_mode() };
        let mut out = Trajectory::new();
        let mut process = Process::new(&model, &grid, &settings).unwrap();
        if process.run(&(), &mut out).is_err() {
            // только расходящийся процесс, а не отказ на ровном месте
            assert!(out.column(Y).fold(0.0_f64, |m, y| m.max(y.abs())) > 100.0 * a);
            return f64::INFINITY;
        }
        let tail = nodes + 1 - 120;
        (tail..=nodes).map(|k| out.row(k).unwrap()[Y].abs()).fold(0.0, f64::max)
    }
}

use CycleStability::{Stable, Unstable};

const CASES: &[Case] = &[
    // UC-07: реле с зоной, τ = 2,15
    Case {
        law: (2, &["2.1", "1.8", "1.8", "0"]),
        gain: 15.0,
        lags: &[2.2, 1.5, 2.15],
        integrator: false,
        delay: 0.0,
        verdicts: &[Unstable, Stable],
    },
    // двухпозиционное реле, с задержкой и без
    Case {
        law: (3, &["1", "0.1"]),
        gain: 4.0,
        lags: &[1.0, 0.5, 0.2],
        integrator: false,
        delay: 0.0,
        verdicts: &[Stable],
    },
    Case {
        law: (3, &["1.5", "0.3"]),
        gain: 2.0,
        lags: &[1.0, 0.4],
        integrator: true,
        delay: 0.3,
        verdicts: &[Stable],
    },
    // опережающее реле
    Case {
        law: (4, &["1", "0.2"]),
        gain: 6.0,
        lags: &[1.0, 0.8, 0.6, 0.4],
        integrator: false,
        delay: 0.0,
        verdicts: &[Unstable, Stable],
    },
    // зона с гистерезисом, обратная петля
    Case {
        law: (5, &["1", "0.3", "0.4"]),
        gain: 9.0,
        lags: &[1.0, 0.8, 0.6],
        integrator: false,
        delay: 0.0,
        verdicts: &[Stable],
    },
    Case {
        law: (6, &["1", "0.3", "0.4"]),
        gain: 9.0,
        lags: &[1.0, 0.8, 0.6, 0.3],
        integrator: false,
        delay: 0.0,
        verdicts: &[Unstable, Stable],
    },
    // полином: наклон падает с амплитудой и растёт с ней
    Case {
        law: (7, &["3", "0", "-0.5"]),
        gain: 5.0,
        lags: &[1.0, 0.8, 0.6],
        integrator: false,
        delay: 0.0,
        verdicts: &[Stable],
    },
    Case {
        law: (7, &["0.5", "0", "1"]),
        gain: 5.0,
        lags: &[1.0, 0.8, 0.6],
        integrator: false,
        delay: 0.0,
        verdicts: &[Unstable],
    },
    // насыщение, с задержкой и без
    Case {
        law: (8, &["2", "1"]),
        gain: 9.0,
        lags: &[1.0, 0.8, 0.6],
        integrator: false,
        delay: 0.0,
        verdicts: &[Stable],
    },
    Case {
        law: (8, &["1", "0.5"]),
        gain: 6.0,
        lags: &[1.0, 0.5],
        integrator: false,
        delay: 0.5,
        verdicts: &[Stable],
    },
    // зона нечувствительности
    Case {
        law: (9, &["1", "0.5"]),
        gain: 16.0,
        lags: &[1.0, 0.8, 0.6],
        integrator: false,
        delay: 0.0,
        verdicts: &[Unstable],
    },
    // квантователь: нужен N = 1,2 между порогами 0,5 и 1,5
    Case {
        law: (10, &["1"]),
        gain: 7.04,
        lags: &[1.0, 0.8, 0.6],
        integrator: false,
        delay: 0.0,
        verdicts: &[Unstable, Stable],
    },
    // то же с двумя порогами: четыре цикла друг в друге
    Case {
        law: (10, &["1"]),
        gain: 8.0,
        lags: &[1.0, 0.8, 0.6],
        integrator: false,
        delay: 0.0,
        verdicts: &[Unstable, Stable, Unstable, Stable],
    },
    Case {
        law: (10, &["0.2"]),
        gain: 4.0,
        lags: &[1.0, 0.5],
        integrator: false,
        delay: 0.4,
        verdicts: &[Unstable, Stable],
    },
    // люфт
    Case {
        law: (11, &["1", "0.3"]),
        gain: 3.0,
        lags: &[1.0, 0.4],
        integrator: true,
        delay: 0.0,
        verdicts: &[Unstable, Stable],
    },
    // ломаная с насыщением
    Case {
        law: (12, &["-2", "-1.5", "-0.5", "-1", "0.5", "1", "2", "1.5"]),
        gain: 9.0,
        lags: &[1.0, 0.8, 0.6],
        integrator: false,
        delay: 0.0,
        verdicts: &[Stable],
    },
    Case {
        law: (12, &["-2", "-1.5", "-0.5", "-1", "0.5", "1", "2", "1.5"]),
        gain: 5.0,
        lags: &[1.0, 0.5],
        integrator: false,
        delay: 0.4,
        verdicts: &[Stable],
    },
    // ломаная с зоной и насыщением: наклон растёт, потом падает
    Case {
        law: (12, &["-1.5", "-1", "-0.5", "0", "0.5", "0", "1.5", "1"]),
        gain: 17.0,
        lags: &[1.0, 0.8, 0.6],
        integrator: false,
        delay: 0.0,
        verdicts: &[Unstable, Stable],
    },
    // спадающая ветвь
    Case {
        law: (12, &["-2", "0.5", "-1", "-1", "1", "1", "2", "-0.5"]),
        gain: 9.0,
        lags: &[1.0, 0.8, 0.6],
        integrator: false,
        delay: 0.0,
        verdicts: &[Stable],
    },
];

#[test]
fn m_k_043_stability_agrees_with_the_process() {
    let mut checked = 0;
    for case in CASES {
        let v = variant(&[(N, case.law.0, case.law.1), (W, 21, &[&case.formula()])]);
        let letters = LetterValues::from(&v.letters);
        let m = HarmonicModel::build(&v, &letters, Mode::Main, PadeOrder::P4).unwrap();
        let mut found = m.report(&()).unwrap().details;
        // у задержки берётся главная частота: дальние — намного выше
        let main = found.iter().map(|d| d.cycle.omega).fold(f64::INFINITY, f64::min);
        found.retain(|d| case.delay == 0.0 || d.cycle.omega <= 1.5 * main);
        found.sort_by(|a, b| a.cycle.amplitude.total_cmp(&b.cycle.amplitude));
        let name = format!("N {:?}, {}", case.law, case.formula());
        let verdicts: Vec<_> = found.iter().map(|d| d.stability.unwrap().verdict).collect();
        assert_eq!(verdicts, case.verdicts, "{name}: {found:?}");
        for (i, d) in found.iter().enumerate() {
            let (a, omega) = (d.cycle.amplitude, d.cycle.omega);
            assert!(
                (case.den(omega).abs() * d.cycle.gain.abs().recip() - case.gain).abs()
                    < 1e-9 * case.gain
            );
            let verdict = d.stability.unwrap().verdict;
            let ratio = |k: Option<usize>| {
                k.and_then(|k| found.get(k)).map(|d| (d.cycle.amplitude / a, d.filtering.unwrap()))
            };
            let (inner, outer) = (ratio(i.checked_sub(1)), ratio(Some(i + 1)));
            let from = if verdict == Stable {
                [0.93, 1.07]
            } else {
                let half = |x: Option<(f64, _)>, near: f64| x.map_or(near, |x| x.0.sqrt());
                [half(inner, 0.5).max(0.5), half(outer, 1.3).min(1.3)]
            };
            let ends = from.map(|f| case.settle(f * a, omega) / a);
            let measure = d.filtering.unwrap().distortion;
            println!("{name}: a = {a:.4}, ω = {omega:.4}, мера {measure:.4}, концы {ends:.3?}");
            checked += 1;
            if verdict == Stable {
                // оба старта приходят к одному режиму, и он отстоит от расчёта на
                // величину порядка меры фильтра
                assert!((ends[0] - ends[1]).abs() < 2e-3, "{name}: {ends:?}");
                assert!((ends[0] - 1.0).abs() < 2.0 * measure + 0.01, "{name}: {ends:?}");
            } else {
                // снизу колебания не растут: затухают до нуля, а люфт с интегратором
                // останавливается в любой точке зоны. У опережающего реле покоя
                // нет вовсе: и ниже порога процесс уходит к внешнему циклу
                let reached = |x: f64, (r, f): (f64, Filtering)| {
                    (x / r - 1.0).abs() < 2.0 * f.distortion + 0.01
                };
                let below = inner.map_or(ends[0] < 0.5, |to| reached(ends[0], to));
                assert!(below || case.law.0 == 4, "{name}: {ends:?}");
                // при ρ внешнего цикла, а если его нет — без предела
                let above = outer.map_or(ends[1] > 1.4, |to| reached(ends[1], to));
                assert!(above, "{name}: {ends:?} {outer:?}");
            }
        }
    }
    assert_eq!(checked, CASES.iter().map(|c| c.verdicts.len()).sum::<usize>());
    println!("циклов {checked}");
}
