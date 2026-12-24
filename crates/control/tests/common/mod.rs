//! Общее для тестов процесса: схема из формул, запуск, чтение столбцов.
#![allow(dead_code)]

use tay4_control::process::{Grid, Pole};
use tay4_control::{
    BlockOrder, LetterValues, Mode, Position, Process, ProcessError, ProcessModel, Quantity,
    Settings, Value, Variant,
};
use tay4_core::ode::Trajectory;
use tay4_core::poly::RBig;

pub(crate) const STEP: Cell<'static> = (Position::InF, 1, &["1"]);

/// Позиция, тип, параметры; у линейного звена типа 21 единственный текст — формула.
pub(crate) type Cell<'a> = (Position, u8, &'a [&'a str]);

/// Точное число из текста: «0.35» или «7/2».
pub(crate) fn q(text: &str) -> RBig {
    let one = |t: &str| Value::parse(t).unwrap();
    let number = |t: &str| match one(t) {
        Value::Number(n) => n.number().exact(),
        Value::Letter(_) => panic!("{t}"),
    };
    match text.split_once('/') {
        Some((a, b)) => number(a) / number(b),
        None => number(text),
    }
}

/// Схема, где R = H = 1, G = 0, N нет, воздействия — нули; дальше — `cells`.
pub(crate) fn variant(cells: &[Cell<'_>]) -> Variant {
    let mut v = Variant::default();
    v.set_param(Position::R, 1, 0, Value::parse("1").unwrap()).unwrap();
    for &(p, kind, texts) in cells {
        v.select(p, kind).unwrap();
        if kind == 21 && p.is_link() {
            v.set_formula(p, texts[0]).unwrap();
            continue;
        }
        for i in 0..v.selected(p).params().len() {
            v.set_param(p, kind, i, Value::default()).unwrap();
        }
        for (i, t) in texts.iter().enumerate() {
            v.set_param(p, kind, i, Value::parse(t).unwrap()).unwrap();
        }
    }
    v
}

pub(crate) fn model_of(v: &Variant) -> ProcessModel {
    ProcessModel::build(v, &LetterValues::from(&v.letters), BlockOrder::RN).unwrap()
}

pub(crate) fn model(cells: &[Cell<'_>]) -> ProcessModel {
    model_of(&variant(cells))
}

/// Та же схема с порядком блоков N → R.
pub(crate) fn model_nr(cells: &[Cell<'_>]) -> ProcessModel {
    let mut v = variant(cells);
    v.set_order(Some(BlockOrder::NR));
    model_of(&v)
}

pub(crate) fn grid(from: &str, to: &str, n: usize) -> Grid {
    Grid::new(&q(from), &q(to), n).unwrap()
}

/// Все величины: восемь сигналов, e, ẏ.
pub(crate) fn all() -> Vec<Quantity> {
    let mut out = Quantity::SIGNALS.to_vec();
    out.extend([Quantity::Error, Quantity::Rate]);
    out
}

pub(crate) const Y: usize = 0;
pub(crate) const U: usize = 4;
pub(crate) const X: usize = 6;
pub(crate) const E: usize = 8;
pub(crate) const DY: usize = 9;

pub(crate) fn main_mode() -> Settings {
    Settings { outputs: all(), ..Settings::default() }
}

pub(crate) fn compat() -> Settings {
    Settings { mode: Mode::Compat11, ..main_mode() }
}

/// Готовый расчёт и всё, что он выдал.
pub(crate) struct Run {
    pub(crate) process: Process,
    pub(crate) out: Trajectory,
    pub(crate) end: Result<(), ProcessError>,
}

impl Run {
    /// Величина `j` в узле `k`.
    pub(crate) fn at(&self, k: usize, j: usize) -> f64 {
        self.out.row(k).unwrap()[j]
    }

    /// Величина `j` в последнем узле.
    pub(crate) fn last(&self, j: usize) -> f64 {
        self.at(self.out.times().len() - 1, j)
    }
}

pub(crate) fn run(model: &ProcessModel, grid: &Grid, settings: &Settings) -> Run {
    let mut process = Process::new(model, grid, settings).unwrap();
    let mut out = Trajectory::new();
    let end = process.run(&(), &mut out);
    Run { process, out, end }
}

pub(crate) fn ok(model: &ProcessModel, grid: &Grid, settings: &Settings) -> Run {
    let r = run(model, grid, settings);
    assert_eq!(r.end, Ok(()));
    r
}

pub(crate) fn real(values: &[f64]) -> Vec<Pole> {
    values.iter().map(|&x| Pole::from(tay4_core::Complex::new(x, 0.0))).collect()
}

#[track_caller]
pub(crate) fn near(got: f64, want: f64, tolerance: f64) {
    assert!((got - want).abs() <= tolerance, "{got} ≠ {want}: {:e} > {tolerance:e}", got - want);
}
