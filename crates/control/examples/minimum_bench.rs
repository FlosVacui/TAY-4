//! Скорость поиска минимума: 400 вариантов ЭС-1 на 50 с, 2000 интервалов, и ответ
//! на отмену.
//!
//!     cargo run --release --features tay4-control/parallel --example minimum_bench -- 1 4 8
#![allow(
    clippy::unwrap_used,
    clippy::print_stdout,
    clippy::disallowed_types,
    clippy::disallowed_methods
)]

#[path = "support/case.rs"]
mod case;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::json;
use tay4_control::minimum::{Limits, Range, Report, Request, Search};
use tay4_control::{BlockOrder, CalcParams, Mode, NumberText};

const PLANT: &str = "A/((p+1)(0.5p+1)(0.25p+1)(0.125p+1)(2p+1)(0.75p+1))*exp(-p)";

/// Перебор и время, через которое он вернулся после просьбы об отмене.
fn run(relay: bool, mode: Mode, settling: &str, stop: Option<Duration>) -> (Report, f64, f64) {
    let mut elements = json!({
        "W": {"type": 21, "params": [], "formula": PLANT},
        "f": {"type": 1, "params": ["1"]},
        "R": {"type": 1, "params": ["B"]},
    });
    if relay {
        elements["N"] = json!({"type": 5, "params": ["B", "0.05", "0.1"]});
        elements["R"] = json!({"type": 1, "params": ["1"]});
    }
    let text = |t: &str| NumberText::parse(t).unwrap();
    let range = |from, to, step| Range { from: text(from), to: text(to), step: text(step) };
    let mut params = CalcParams::default();
    params.set_mode(mode);
    let mut search = Search::new(&Request {
        variant: &case::variant(&json!({"elements": elements})),
        params: &params,
        order: BlockOrder::RN,
        a: &range("0.1", "2", "0.1"),
        b: &range("0.1", "2", "0.1"),
        settling: &text(settling),
        curves: false,
        limits: Limits::default(),
    })
    .unwrap();
    assert_eq!(search.total(), 400);
    let (flag, asked) = (&AtomicBool::new(false), &Mutex::new(None));
    let start = Instant::now();
    std::thread::scope(|s| {
        if let Some(after) = stop {
            s.spawn(move || {
                std::thread::sleep(after);
                *asked.lock().unwrap() = Some(Instant::now());
                flag.store(true, Ordering::Relaxed);
            });
        }
        search.run(flag, &());
        let late = asked.lock().unwrap().map_or(0.0, |t| t.elapsed().as_secs_f64() * 1e3);
        (search.report(), start.elapsed().as_secs_f64(), late)
    })
}

/// Выполнить в пуле из `n` потоков; без признака `parallel` поток всегда один.
fn pool<T: Send>(n: usize, work: impl FnOnce() -> T + Send) -> T {
    rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap().install(work)
}

fn main() {
    let threads: Vec<usize> = std::env::args().skip(1).map(|t| t.parse().unwrap()).collect();
    let threads = if threads.is_empty() { vec![1, 4, 8] } else { threads };
    println!("{:<34} {:>7} {:>9} {:>12}", "400 вариантов", "потоков", "с", "мс/вариант");
    for (name, relay, mode, settling) in [
        ("ЭС-1 с реле, основной режим", true, Mode::Main, "50"),
        ("ЭС-1 с реле, режим 1.1", true, Mode::Compat11, "50"),
        ("ЭС-1 линейная, основной режим", false, Mode::Main, "50"),
        ("ЭС-1 линейная, tрег по корням", false, Mode::Main, ""),
    ] {
        let mut first = None;
        for &n in &threads {
            let all: Vec<_> =
                (0..3).map(|_| pool(n, || run(relay, mode, settling, None))).collect();
            let best = all.iter().map(|r| r.1).fold(f64::INFINITY, f64::min);
            println!("{name:<34} {n:>7} {best:>9.3} {:>12.3}", best * 1e3 / 400.0);
            let report = all.into_iter().next().unwrap().0;
            assert_eq!(*first.get_or_insert(report.clone()), report, "ответ зависит от потоков");
        }
        let r = first.unwrap();
        println!("    посчитано {}, пропуски {:?}", r.count, r.skipped);
    }
    for &n in &threads {
        let late = (0..20).map(|k| {
            pool(n, || run(true, Mode::Main, "50", Some(Duration::from_millis(40 + 7 * k)))).2
        });
        println!("отмена, потоков {n}: ответ не позже {:.2} мс", late.fold(0.0, f64::max));
    }
}
