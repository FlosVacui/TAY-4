//! Печатает SHA-256 результатов ЭС-1…ЭС-3 и контрольных наборов.
//! Формат строки: `<группа> <sha256> <байт>`; последняя строка — `ALL`.
//! Ключ `--threads N` задаёт число потоков ЭС-3 (по умолчанию — все ядра,
//! в WASM — 1).

use core_spike::{es, sha256_hex, suite};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut threads = es::default_threads();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--threads" {
            threads = args[i + 1].parse().expect("--threads N");
            i += 1;
        }
        i += 1;
    }
    let groups = suite::all_groups(threads);
    let mut all = Vec::new();
    for (name, bytes) in &groups {
        let h = sha256_hex(bytes);
        println!("{name} {h} {}", bytes.len());
        all.extend_from_slice(h.as_bytes());
    }
    println!("ALL {} {}", sha256_hex(&all), groups.len());
}
