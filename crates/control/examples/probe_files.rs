//! Время и память чтения файлов варианта: обычный, наибольший и враждебные.
//! Цель ADR-0005 — файл в 4 МиБ не дольше 100 мс.
//!
//! `cargo run --release -p tay4-control --example probe_files`; память видна
//! только в WASM: `cargo build … --target wasm32-wasip1`, затем
//! `node crates/core/scripts/run_wasi.mjs <файл.wasm>`.
#![allow(
    clippy::unwrap_used,
    clippy::print_stdout,
    clippy::disallowed_types,
    clippy::disallowed_methods
)]

use std::hint::black_box;
use std::time::Instant;

use tay4_control::{Variant, files};

/// Занято памяти, МиБ: в WASM она не возвращается, поэтому это наибольшее.
fn memory() -> String {
    #[cfg(target_arch = "wasm32")]
    return format!(", память {} МиБ", core::arch::wasm32::memory_size(0) / 16);
    #[cfg(not(target_arch = "wasm32"))]
    String::new()
}

/// Файл без последней скобки: к нему дописываются поля.
fn open(data: Vec<u8>) -> String {
    String::from_utf8(data).unwrap().trim_end().strip_suffix('}').unwrap().to_owned()
}

fn main() {
    let v3 = open(files::to_v3(&Variant::default()).unwrap());
    let c2 = open(files::to_control2(&Variant::default()).data);
    let record = format!(
        "{{\"position\":\"W\",\"type\":21,\"params\":[{}\"1\"],\"formula\":\"{}\"}},\n",
        "\"-1.2345678901234\",".repeat(19),
        "\\u0001".repeat(400)
    );
    let largest = v3.replacen('[', &format!("[{}", record.repeat(491)), 1);
    let keys: String = (0..350_000).map(|i| format!("\"{i:x}\":1,")).collect();
    let deep = |s: String| format!("{v3}, \"x\": {}{s}1{}}}", "[".repeat(29), "]".repeat(29));
    // По возрастанию памяти
    let files = [
        ("по умолчанию", format!("{v3}}}")),
        ("наибольший вариант", format!("{largest}}}")),
        ("одна длинная строка", deep(format!("\"{}\",", "x".repeat(4_100_000)))),
        ("числа на глубине 32", deep("1,".repeat(2_050_000))),
        ("скобки на глубине 32", deep("[],[[1]],".repeat(455_000))),
        ("350 000 полей, v3", format!("{v3}, {keys}\"\":1}}")),
        ("350 000 полей, CONTROL 2", format!("{c2}, {keys}\"\":1}}")),
        ("840 000 ключей «\"\"»", deep(format!("{{{}\"\":1}},", "\"\":1,".repeat(810_000)))),
    ];
    for (name, text) in files {
        let mut best = f64::INFINITY;
        for _ in 0..9 {
            let start = Instant::now();
            _ = black_box(files::read(text.as_bytes(), "x.json"));
            best = best.min(start.elapsed().as_secs_f64() * 1e3);
        }
        println!("{name}: {} КиБ, {best:.3} мс{}", text.len() / 1024, memory());
    }
}
