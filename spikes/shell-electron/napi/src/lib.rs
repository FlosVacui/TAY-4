//! Ядро для Electron через N-API: те же функции, что у WASM, но нативно
//! в главном процессе (окно остаётся в песочнице). Для сравнения цены
//! передачи (2.4) и для PDF из ядра (R-2.4-1).

use napi::bindgen_prelude::{Buffer, Error, Float64Array, Result};
use napi_derive::napi;
use ui_bridge::{System, blocks_from_flat};

/// Частотные точки: 5n чисел (ω, L, φ, U, V) по плоской схеме.
#[napi]
pub fn freq(spec: Float64Array, n: u32, wmin: f64, wmax: f64) -> Result<Float64Array> {
    let b = blocks_from_flat(&spec).map_err(|e| Error::from_reason(e.0))?;
    let s = System::new(&b).map_err(|e| Error::from_reason(e.0))?;
    Ok(Float64Array::new(s.freq(n as usize, wmin, wmax)))
}

/// PDF рисунка из SVG ядра (svg2pdf, текст контурами, детерминированно).
#[napi]
pub fn diagram_pdf(svg: String) -> Result<Buffer> {
    ui_bridge::pdf::from_svg(&svg).map(Buffer::from).map_err(Error::from_reason)
}
