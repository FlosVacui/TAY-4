//! Диаграммы из ядра в SVG и PDF; печатает SHA-256 каждого файла.
//! `diagram [папка]` — с папкой ещё и пишет файлы (в WASM без папки).
//! Хеши с трёх ОС сравнивает CI (`spike-ui.yml`, задание `diagram-compare`).

use core_spike::sha256_hex;
use ui_bridge::{System, default_blocks, svg};

fn main() {
    let dir = std::env::args().nth(1);
    let sys = System::new(&default_blocks()).expect("система по умолчанию");
    let files = [
        ("bode.svg", svg::bode(&sys, 2000, 0.01, 100.0)),
        ("nyquist.svg", svg::nyquist(&sys, 2000, 0.01, 100.0)),
    ];
    for (name, text) in &files {
        emit(&dir, name, text.as_bytes());
        #[cfg(feature = "pdf")]
        {
            let pdf = ui_bridge::pdf::from_svg(text).expect("PDF");
            emit(&dir, &name.replace(".svg", ".pdf"), &pdf);
        }
    }
    let m = sys.margins(2000, 0.01, 100.0);
    println!("margins wc={:.10} gamma={:.10} w180={:.10} gm={:.10}", m[0], m[1], m[2], m[3]);
}

fn emit(dir: &Option<String>, name: &str, bytes: &[u8]) {
    println!("{:<12} {:>8} {}", name, bytes.len(), sha256_hex(bytes));
    if let Some(d) = dir {
        std::fs::create_dir_all(d).expect("папка");
        std::fs::write(std::path::Path::new(d).join(name), bytes).expect("запись");
    }
}
