//! Скорость процесса: ЭС-1 (NFR-PRF-001, не больше 20 мс), её варианты и сборка.
//!
//!     cargo run --release --example process_bench
//!
//! Печатает наименьшее, медиану и наибольшее время 20 прогонов, мс.
#![allow(
    clippy::unwrap_used,
    clippy::print_stdout,
    clippy::disallowed_types,
    clippy::disallowed_methods
)]

#[path = "support/case.rs"]
mod case;

use std::hint::black_box;
use std::sync::Mutex;
use std::time::Instant;

use case::{exact, variant};
use serde_json::json;
use tay4_control::process::Grid;
use tay4_control::{BlockOrder, LetterValues, Mode, Process, ProcessModel, Quantity, Settings};
use tay4_core::cancel::Cancel;
use tay4_core::ode::Trajectory;

const PLANT: &str = "2/((p+1)(0.5p+1)(0.25p+1)(0.125p+1)(2p+1)(0.75p+1))";

fn model(delay: &str, relay: bool) -> ProcessModel {
    let w = format!("{PLANT}*exp(-{delay}p)");
    let mut elements = json!({
        "W": {"type": 21, "params": [], "formula": w},
        "f": {"type": 1, "params": ["1"]},
    });
    if relay {
        elements["N"] = json!({"type": 5, "params": ["1", "0.05", "0.1"]});
    }
    let v = variant(&json!({"elements": elements}));
    ProcessModel::build(&v, &LetterValues::default(), BlockOrder::RN).unwrap()
}

fn time(name: &str, mut f: impl FnMut() -> String) {
    let mut note = f();
    let mut ms: Vec<f64> = (0..20)
        .map(|_| {
            let start = Instant::now();
            note = black_box(f());
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    println!("{name:<48} {:8.2} {:8.2} {:8.2}   {note}", ms[0], 0.5 * (ms[9] + ms[10]), ms[19]);
}

/// Наибольший промежуток между опросами отмены.
struct Gap(Mutex<(Instant, f64)>);

impl Gap {
    fn note(&self) -> f64 {
        let mut last = self.0.lock().unwrap();
        last.1 = last.1.max(last.0.elapsed().as_secs_f64() * 1e3);
        last.0 = Instant::now();
        last.1
    }
}

impl Cancel for Gap {
    fn is_cancelled(&self) -> bool {
        self.note();
        false
    }
}

fn gap(name: &str, m: &ProcessModel, grid: &Grid, s: &Settings) {
    let start = Instant::now();
    let gap = Gap(Mutex::new((start, 0.0)));
    let end = Process::new(m, grid, s).and_then(|mut p| p.run(&gap, &mut ()));
    let (gap, all) = (gap.note(), start.elapsed().as_secs_f64() * 1e3);
    let end = end.map_or_else(|e| format!("{e:?}"), |()| "до конца".into());
    println!("{name:<48} {gap:8.2} {all:8.0}   {end}");
}

fn main() {
    println!("{:<48} {:>8} {:>8} {:>8}", "случай", "мин", "медиана", "макс");
    let full = Grid::new(&exact("0"), &exact("50"), 10_000).unwrap();
    let window = Grid::new(&exact("0"), &exact("50"), 2000).unwrap();
    let both = vec![Quantity::Y, Quantity::U];
    let case = |name: &str, m: &ProcessModel, grid: &Grid, s: Settings, keep: bool| {
        time(name, || {
            let mut p = Process::new(m, grid, &s).unwrap();
            let mut out = Trajectory::new();
            if keep { p.run(&(), &mut out) } else { p.run(&(), &mut ()) }.unwrap();
            match p.stats() {
                Some(s) => format!("{} событий, {} шагов", out.events.len(), s.accepted),
                None => format!("{} событий", out.events.len()),
            }
        });
    };
    let main = Settings { outputs: both.clone(), ..Settings::default() };
    let compat = Settings { mode: Mode::Compat11, ..main.clone() };
    let (relay, lag) = (model("0.5", true), model("0.5", false));
    case("ЭС-1: основной режим, 10 001 узел", &relay, &full, main.clone(), true);
    case("ЭС-1: основной режим, окно 2001 узел", &relay, &window, main.clone(), true);
    case("ЭС-1: режим 1.1, 10 001 узел", &relay, &full, compat.clone(), true);
    let search = Settings { integrals: true, outputs: vec![], ..Settings::default() };
    case("Поиск: I₁, I₂, запаздывание, 2001 узел", &lag, &window, search.clone(), false);
    let search = Settings { mode: Mode::Compat11, ..search };
    case("Поиск, режим 1.1, 2001 узел", &lag, &window, search, false);
    let grid = |n| Grid::new(&exact("0"), &exact("50"), n).unwrap().nodes().len();
    time("Сетка: 10 001 узел", || format!("{} узлов", grid(10_000)));
    time("Подготовка расчёта", || {
        format!("{}", Process::new(&relay, &full, &main).unwrap().snapshot_bytes())
    });

    println!("\n{:<48} {:>8} {:>8}", "отмена: наибольший промежуток опроса", "мс", "весь счёт");
    let noisy = |p: &[&str], kind: u32| {
        let w = json!({"type": 21, "params": [], "formula": "exp(-0.001p)/(p+1)"});
        let v = json!({"elements": {"W": w, "f": {"type": kind, "params": p}}});
        ProcessModel::build(&variant(&v), &LetterValues::default(), BlockOrder::RN).unwrap()
    };
    gap("ЭС-1: основной режим", &relay, &full, &main);
    gap("ЭС-1: режим 1.1", &relay, &full, &compat);
    gap("Тип 5, миллион ступеней", &noisy(&["1e-6", "1"], 5), &window, &main);
    gap("Тип 5, миллион ступеней, режим 1.1", &noisy(&["1e-6", "1"], 5), &window, &compat);
    gap("Меандр, миллион фронтов, режим 1.1", &noisy(&["1", "1e-6"], 8), &window, &compat);
    gap("Гармоника 1000 рад/с и запаздывание", &noisy(&["1", "1000"], 3), &window, &main);
    let late = Grid::new(&exact("49"), &exact("50"), 2000).unwrap();
    gap("Окно 49…50 с, режим 1.1", &lag, &late, &compat);
}
