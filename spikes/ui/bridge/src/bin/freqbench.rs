//! Счёт 100 000 частотных точек системы окна наброска (R = 2,
//! W = 1/(0,316017p³ + 1,5571p² + 2,27p + 1), H = 1): медиана и минимум
//! `--runs` прогонов, мс. Та же программа в WASM (wasm32-wasip1) — для
//! сравнения нативного кода и WASM на одном ядре ЦП (R-2.4-3).

use std::time::Instant;
use ui_bridge::{Block, System};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let runs = args.iter().position(|a| a == "--runs").and_then(|i| args.get(i + 1)).and_then(|s| s.parse().ok()).unwrap_or(15usize);
    let n = 100_000;
    let blocks = vec![
        Block { num: vec![2.0], den: vec![1.0] },
        Block { num: vec![1.0], den: vec![0.316017, 1.5571, 2.27, 1.0] },
        Block { num: vec![1.0], den: vec![1.0] },
    ];
    let mut t = Vec::with_capacity(runs);
    let mut check = 0.0;
    for i in 0..runs + 2 {
        let t0 = Instant::now();
        let s = System::new(&blocks).expect("система");
        let v = s.freq(n, 0.01, 100.0);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        check += v[n + 7];
        if i >= 2 {
            t.push(ms);
        }
    }
    t.sort_by(f64::total_cmp);
    println!("freq100k median_ms={:.2} min_ms={:.2} runs={} check={:.6}", t[t.len() / 2], t[0], runs, check);
}
