//! WASM-вход ядра для интерфейса (Electron, браузер). Без wasm-bindgen:
//! JS пишет плоскую схему в буфер `input`, зовёт `freq`, читает результат
//! прямо из памяти модуля (`Float64Array` над `memory.buffer`).
//!
//! Буферы живут в `thread_local!` (в WASM поток один), поэтому `unsafe`
//! не нужен; наружу отдаются адреса как `usize`.

use std::cell::RefCell;
use ui_bridge::{System, blocks_from_flat};

thread_local! {
    static INPUT: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
    static SYS: RefCell<Option<System>> = const { RefCell::new(None) };
    static ERR: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Буфер для плоской схемы из `len` чисел; возвращает его адрес.
#[unsafe(no_mangle)]
pub extern "C" fn input_ptr(len: usize) -> usize {
    INPUT.with(|b| {
        let mut b = b.borrow_mut();
        b.clear();
        b.resize(len, 0.0);
        b.as_ptr() as usize
    })
}

/// Собрать систему из буфера. 0 — успех, 1 — ошибка (текст — `error_ptr`).
#[unsafe(no_mangle)]
pub extern "C" fn build() -> u32 {
    let r = INPUT.with(|b| blocks_from_flat(&b.borrow()).and_then(|bl| System::new(&bl)));
    match r {
        Ok(s) => {
            SYS.with(|x| *x.borrow_mut() = Some(s));
            0
        }
        Err(e) => {
            ERR.with(|x| *x.borrow_mut() = e.0);
            SYS.with(|x| *x.borrow_mut() = None);
            1
        }
    }
}

/// Порядок собранной системы.
#[unsafe(no_mangle)]
pub extern "C" fn order() -> usize {
    SYS.with(|s| s.borrow().as_ref().map_or(0, |s| s.order))
}

/// Частотные точки собранной системы: адрес массива 5n чисел (ω, L, φ, U, V).
#[unsafe(no_mangle)]
pub extern "C" fn freq(n: usize, wmin: f64, wmax: f64) -> usize {
    let v = SYS.with(|s| s.borrow().as_ref().map(|s| s.freq(n, wmin, wmax)).unwrap_or_default());
    OUTPUT.with(|o| {
        *o.borrow_mut() = v;
        o.borrow().as_ptr() as usize
    })
}

/// Запасы [ωс, γ, ω180, Gm] собранной системы: адрес 4 чисел.
#[unsafe(no_mangle)]
pub extern "C" fn margins(n: usize, wmin: f64, wmax: f64) -> usize {
    let v = SYS.with(|s| s.borrow().as_ref().map(|s| s.margins(n, wmin, wmax).to_vec()).unwrap_or_default());
    OUTPUT.with(|o| {
        *o.borrow_mut() = v;
        o.borrow().as_ptr() as usize
    })
}

/// SVG диаграммы (0 — ЛАЧХ, 1 — Найквист) в UTF-8: адрес; длина — `text_len`.
#[unsafe(no_mangle)]
pub extern "C" fn diagram_svg(kind: u32, n: usize, wmin: f64, wmax: f64) -> usize {
    let s = SYS.with(|s| {
        s.borrow().as_ref().map(|s| {
            if kind == 0 { ui_bridge::svg::bode(s, n, wmin, wmax) } else { ui_bridge::svg::nyquist(s, n, wmin, wmax) }
        })
    });
    ERR.with(|x| {
        *x.borrow_mut() = s.unwrap_or_default();
        x.borrow().as_ptr() as usize
    })
}

/// Адрес текста ошибки или SVG (UTF-8).
#[unsafe(no_mangle)]
pub extern "C" fn text_ptr() -> usize {
    ERR.with(|x| x.borrow().as_ptr() as usize)
}

/// Длина текста ошибки или SVG в байтах.
#[unsafe(no_mangle)]
pub extern "C" fn text_len() -> usize {
    ERR.with(|x| x.borrow().len())
}
