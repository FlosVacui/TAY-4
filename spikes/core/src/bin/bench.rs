//! Скорость ЭС-1…ЭС-3 (медиана 20 прогонов) и повторяемость ЭС-3 в
//! нескольких потоках (п. 5–7). Вывод — строки `ключ значение`, удобные
//! для сбора в CI. Ключи: `--runs N` — число прогонов, `--threads N` —
//! потоки ЭС-3 (по умолчанию все ядра, в WASM — 1).

use core_spike::dd::DD;
use core_spike::horner::{PreparedPoly, horner_jw_dd, horner_jw_f64};
use core_spike::{es, poly, sha256_hex, suite};
use std::time::Instant;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { 0.5 * (v[n / 2 - 1] + v[n / 2]) }
}

fn time_ms<F: FnMut() -> R, R>(runs: usize, mut f: F) -> (f64, f64, f64, R) {
    let mut last = f(); // прогрев
    let mut t = Vec::with_capacity(runs);
    for _ in 0..runs {
        let s = Instant::now();
        last = f();
        t.push(s.elapsed().as_secs_f64() * 1e3);
    }
    let mn = t.iter().cloned().fold(f64::INFINITY, f64::min);
    let mx = t.iter().cloned().fold(0.0, f64::max);
    (median(t), mn, mx, last)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut runs = 20;
    let mut threads = es::default_threads();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--runs" {
            runs = args[i + 1].parse().unwrap();
            i += 1;
        } else if args[i] == "--threads" {
            threads = args[i + 1].parse().unwrap();
            i += 1;
        }
        i += 1;
    }
    println!("target {}", if cfg!(target_family = "wasm") { "wasm32-wasip1" } else { std::env::consts::ARCH });
    println!("os {}", std::env::consts::OS);
    println!("runs {runs}");
    println!("threads {threads}");

    // ЭС-1: сборка объекта + 10 000 шагов РК4 с реле
    let (m, lo, hi, tr) = time_ms(runs, || {
        let link = es::es1_link();
        es::es1(&link)
    });
    let switches = tr.u.windows(2).filter(|w| w[0] != w[1]).count();
    println!("ES-1_ms {m:.3} min {lo:.3} max {hi:.3} (переключений реле {switches})");

    // ЭС-2: подготовка (корни для фазы) + 1000 частот
    let (m, lo, hi, _) = time_ms(runs, || {
        let r = es::es2_prepare();
        es::es2(&r)
    });
    println!("ES-2_ms {m:.3} min {lo:.3} max {hi:.3}");

    // ЭС-3: 10 000 точек годографа
    let (d, n) = es::es3_polys();
    let (m, lo, hi, _) = time_ms(runs, || es::es3(&d, &n, threads));
    println!("ES-3_ms {m:.3} min {lo:.3} max {hi:.3} (потоков {threads})");
    if threads > 1 {
        let (m, lo, hi, _) = time_ms(runs, || es::es3(&d, &n, 1));
        println!("ES-3_1thread_ms {m:.3} min {lo:.3} max {hi:.3}");
    }
    let (_, cnt) = suite::bytes_es3(threads);
    println!("ES-3_stages stage2 {} stage3 {} fail {} roots {}", cnt[0], cnt[1], cnt[2], cnt[3]);

    // п. 7: 20 прогонов ЭС-3 в нескольких потоках — один хеш
    let mut hashes = std::collections::BTreeSet::new();
    let counts: &[usize] = if cfg!(target_family = "wasm") { &[1] } else { &[threads, 1, 2, 3, 7] };
    for &t in counts {
        for _ in 0..if t == threads { runs } else { 1 } {
            hashes.insert(sha256_hex(&suite::bytes_es3(t).0));
        }
    }
    println!("ES-3_distinct_hashes {} {:?}", hashes.len(), hashes.iter().next().unwrap());

    // М-B-006: Горнер порядка 60 на 800 частотах, double-double и f64
    let f60: Vec<Vec<DD>> = (0..60).map(|_| vec![DD::ONE, DD::ONE]).collect();
    let a60 = poly::product(&f60).unwrap();
    let pp = PreparedPoly::new(&a60);
    let a60f = poly::to_f64(&a60);
    let om: Vec<f64> = (0..=800).map(|i| libm::pow(10.0, -2.0 + 0.005 * i as f64)).collect();
    let (m, lo, hi, s) = time_ms(runs, || om.iter().map(|&w| horner_jw_dd(&pp, w).lg_abs()).sum::<f64>());
    println!("horner60x801_dd_ms {m:.4} min {lo:.4} max {hi:.4} (контроль {s:.6})");
    let (m, lo, hi, s) = time_ms(runs, || {
        om.iter().map(|&w| { let (r, i, e) = horner_jw_f64(&a60f, w); libm::log10(libm::hypot(r, i)) + e as f64 * core::f64::consts::LOG10_2 }).sum::<f64>()
    });
    println!("horner60x801_f64_ms {m:.4} min {lo:.4} max {hi:.4} (контроль {s:.6})");
}
