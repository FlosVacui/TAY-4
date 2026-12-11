//! Набросок оболочки Tauri 2 (2.4). Интерфейс — spikes/ui (собранный),
//! ядро — команды Tauri (IPC) над `ui_bridge`.
//!
//! Переменные окружения для замеров (как у Electron):
//!   TAY4_FLAGS    — строка запроса для интерфейса (bench=1&autoquit=1, keytest=1, keys=default, print=preview)
//!   TAY4_OUT      — папка отчётов (по умолчанию <temp>/tay4-spike/tauri)
//!   TAY4_DISPLAY2 — 1: окно на втором мониторе без активации; второго монитора нет — выход
//!   TAY4_HIDDEN   — 1: окно не показывать вовсе (проверки без экрана)
//!   TAY4_BENCH    — 1: служебные команды замеров (report, send_key, send_wheel, quit);
//!                   без него они отвечают ошибкой (R-2.4-7)

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI8, Ordering};
use std::time::Instant;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use ui_bridge::{Block, System, svg};

#[derive(Deserialize)]
struct BlockIn {
    num: Vec<f64>,
    den: Vec<f64>,
}

#[derive(Deserialize)]
struct Spec {
    blocks: Vec<BlockIn>,
}

fn system(spec: &Spec) -> Result<System, String> {
    let b: Vec<Block> = spec.blocks.iter().map(|b| Block { num: b.num.clone(), den: b.den.clone() }).collect();
    System::new(&b).map_err(|e| e.0)
}

fn out_dir() -> PathBuf {
    std::env::var_os("TAY4_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("tay4-spike").join("tauri"))
}

fn flags() -> String {
    std::env::var("TAY4_FLAGS").unwrap_or_default()
}

fn epoch_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

/// Точки в двоичном виде: [время ядра, мкс; 5n чисел f64], ArrayBuffer в JS.
#[tauri::command]
fn freq_bin(spec: Spec, n: usize, wmin: f64, wmax: f64) -> Result<tauri::ipc::Response, String> {
    let t = Instant::now();
    let s = system(&spec)?;
    let v = s.freq(n, wmin, wmax);
    let us = t.elapsed().as_secs_f64() * 1e6;
    let mut bytes = Vec::with_capacity(8 * (v.len() + 1));
    bytes.extend_from_slice(&us.to_le_bytes());
    for x in &v {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    Ok(tauri::ipc::Response::new(bytes))
}

#[derive(Serialize)]
struct FreqJson {
    core_us: f64,
    data: Vec<f64>,
}

/// Те же точки через JSON (serde) — для сравнения цены передачи.
#[tauri::command]
fn freq_json(spec: Spec, n: usize, wmin: f64, wmax: f64) -> Result<FreqJson, String> {
    let t = Instant::now();
    let s = system(&spec)?;
    let data = s.freq(n, wmin, wmax);
    Ok(FreqJson { core_us: t.elapsed().as_secs_f64() * 1e6, data })
}

#[tauri::command]
fn margins(spec: Spec, n: usize, wmin: f64, wmax: f64) -> Result<Vec<f64>, String> {
    Ok(system(&spec)?.margins(n, wmin, wmax).to_vec())
}

fn bench() -> bool {
    std::env::var("TAY4_BENCH").as_deref() == Ok("1")
}

fn need_bench() -> Result<(), String> {
    if bench() { Ok(()) } else { Err("служебная команда доступна только в режиме замеров".into()) }
}

/// Есть ли служебные команды (интерфейс не показывает их без режима замеров).
#[tauri::command]
fn bench_enabled() -> bool {
    bench()
}

fn make_svg(spec: &Spec, kind: &str) -> Result<String, String> {
    let s = system(spec)?;
    Ok(if kind == "bode" { svg::bode(&s, 2000, 0.01, 100.0) } else { svg::nyquist(&s, 2000, 0.01, 100.0) })
}

#[tauri::command]
fn diagram_svg(spec: Spec, kind: String) -> Result<String, String> {
    make_svg(&spec, &kind)
}

/// Рисунок: SVG и PDF из ядра (svg2pdf) в папку вывода.
#[tauri::command]
fn export_diagram(spec: Spec, kind: String) -> Result<String, String> {
    let kind = if kind == "nyquist" { "nyquist" } else { "bode" };
    let text = make_svg(&spec, kind)?;
    let pdf = ui_bridge::pdf::from_svg(&text)?;
    let dir = out_dir().join("export");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{kind}.svg")), &text).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{kind}.pdf")), &pdf).map_err(|e| e.to_string())?;
    Ok(format!("{}: {kind}.svg, {kind}.pdf ({} байт)", dir.display(), pdf.len()))
}

#[tauri::command]
fn report(name: String, json: String) -> Result<(), String> {
    need_bench()?;
    write_report(&name, &json)
}

/// Запись отчёта: имя — только [a-z0-9-], без пути со страницы.
fn write_report(name: &str, json: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 40 || !name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-') {
        return Err("недопустимое имя отчёта".into());
    }
    let dir = out_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{name}.json")), json).map_err(|e| e.to_string())
}

#[tauri::command]
fn quit(app: tauri::AppHandle) -> Result<(), String> {
    need_bench()?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn info() -> std::collections::HashMap<String, String> {
    let mut m = std::collections::HashMap::new();
    m.insert("shell".into(), "tauri".into());
    m.insert("tauri".into(), tauri::VERSION.into());
    m.insert("webview".into(), tauri::webview_version().unwrap_or_else(|e| format!("? {e}")));
    m.insert("platform".into(), format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH));
    let a = ACCEL.load(Ordering::Relaxed);
    m.insert("browser_accelerator_keys".into(), (if a < 0 { "?" } else if a == 1 { "TRUE" } else { "FALSE" }).into());
    m
}

/// AreBrowserAcceleratorKeysEnabled, прочитанное из WebView2: −1 — не читали.
static ACCEL: AtomicI8 = AtomicI8::new(-1);

#[derive(Deserialize)]
#[allow(dead_code)]
struct WheelSpec {
    x: f64,
    y: f64,
    #[serde(rename = "deltaY")]
    delta_y: f64,
    modifiers: u32,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct KeySpec {
    key: String,
    code: String,
    #[serde(rename = "keyCode")]
    key_code: u32,
    modifiers: u32,
}

// ---------------------------------------------------------------- Windows: WebView2

#[cfg(windows)]
mod wv2 {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows::core::{HSTRING, Interface};

    pub fn core(wv: &tauri::webview::PlatformWebview) -> windows::core::Result<ICoreWebView2> {
        unsafe { wv.controller().CoreWebView2() }
    }

    /// Штатный предпросмотр печати WebView2 (ICoreWebView2_16::ShowPrintUI).
    pub fn show_print_ui(wv: &tauri::webview::PlatformWebview, system: bool) -> windows::core::Result<()> {
        let c16: ICoreWebView2_16 = core(wv)?.cast()?;
        let kind = if system { COREWEBVIEW2_PRINT_DIALOG_KIND_SYSTEM } else { COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER };
        unsafe { c16.ShowPrintUI(kind) }
    }

    /// Клавиши браузера (F5, Ctrl+R, Ctrl+P, Ctrl+F, F3, Ctrl+±, F12…) выкл.
    /// Возвращает значение, прочитанное обратно из настроек.
    pub fn disable_browser_keys(wv: &tauri::webview::PlatformWebview) -> windows::core::Result<bool> {
        let s: ICoreWebView2Settings3 = unsafe { core(wv)?.Settings()? }.cast()?;
        unsafe { s.SetAreBrowserAcceleratorKeysEnabled(false)? };
        let mut v = windows::core::BOOL(1);
        unsafe { s.AreBrowserAcceleratorKeysEnabled(&mut v)? };
        Ok(v.as_bool())
    }

    /// Текущее значение AreBrowserAcceleratorKeysEnabled.
    pub fn browser_keys(wv: &tauri::webview::PlatformWebview) -> windows::core::Result<bool> {
        let s: ICoreWebView2Settings3 = unsafe { core(wv)?.Settings()? }.cast()?;
        let mut v = windows::core::BOOL(1);
        unsafe { s.AreBrowserAcceleratorKeysEnabled(&mut v)? };
        Ok(v.as_bool())
    }

    fn cdp(c: &ICoreWebView2, method: &str, params: String) -> windows::core::Result<()> {
        let h = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_hr, _json| Ok(())));
        unsafe { c.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params), &h) }
    }

    /// CDP Input.dispatchMouseEvent: колесо (с Ctrl — масштаб страницы).
    pub fn send_wheel(wv: &tauri::webview::PlatformWebview, w: &super::WheelSpec) -> windows::core::Result<()> {
        let p = serde_json::json!({
            "type": "mouseWheel", "x": w.x, "y": w.y, "deltaX": 0, "deltaY": w.delta_y, "modifiers": w.modifiers,
        });
        cdp(&core(wv)?, "Input.dispatchMouseEvent", p.to_string())
    }

    /// Масштаб страницы Ctrl+колесом, Ctrl+± и жестом — выкл. (R-2.4-9).
    pub fn disable_page_zoom(wv: &tauri::webview::PlatformWebview) -> windows::core::Result<()> {
        let s = unsafe { core(wv)?.Settings()? };
        unsafe { s.SetIsZoomControlEnabled(false)? };
        let s5: ICoreWebView2Settings5 = s.cast()?;
        unsafe { s5.SetIsPinchZoomEnabled(false) }
    }

    /// CDP Input.dispatchKeyEvent: нажатие и отпускание без активации окна.
    pub fn send_key(wv: &tauri::webview::PlatformWebview, k: &super::KeySpec) -> windows::core::Result<()> {
        let c = core(wv)?;
        for ty in ["rawKeyDown", "keyUp"] {
            let p = serde_json::json!({
                "type": ty, "key": k.key, "code": k.code,
                "windowsVirtualKeyCode": k.key_code, "nativeVirtualKeyCode": k.key_code,
                "modifiers": k.modifiers,
            })
            .to_string();
            cdp(&c, "Input.dispatchKeyEvent", p)?;
        }
        Ok(())
    }
}

#[tauri::command]
fn print_ui(window: tauri::WebviewWindow, how: String) -> Result<String, String> {
    #[cfg(windows)]
    {
        let system = how == "system";
        window
            .with_webview(move |wv| {
                if let Err(e) = wv2::show_print_ui(&wv, system) {
                    eprintln!("ShowPrintUI: {e}");
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(format!("WebView2 ShowPrintUI({})", if system { "SYSTEM" } else { "BROWSER" }))
    }
    #[cfg(not(windows))]
    {
        // macOS: печать WKWebView; Linux: window.print() из страницы
        let _ = how;
        window.print().map_err(|e| e.to_string())?;
        Ok("Webview::print".into())
    }
}

#[tauri::command]
fn send_wheel(window: tauri::WebviewWindow, wheel: WheelSpec) -> Result<(), String> {
    need_bench()?;
    #[cfg(windows)]
    {
        window
            .with_webview(move |wv| {
                if let Err(e) = wv2::send_wheel(&wv, &wheel) {
                    eprintln!("CDP: {e}");
                }
            })
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = (window, wheel);
        Err("синтетическое колесо через CDP есть только в WebView2".into())
    }
}

#[tauri::command]
fn send_key(window: tauri::WebviewWindow, key: KeySpec) -> Result<(), String> {
    need_bench()?;
    #[cfg(windows)]
    {
        window
            .with_webview(move |wv| {
                if let Err(e) = wv2::send_key(&wv, &key) {
                    eprintln!("CDP: {e}");
                }
            })
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = (window, key);
        Err("синтетические клавиши через CDP есть только в WebView2".into())
    }
}

/// Окно на втором мониторе (TAY4_DISPLAY2=1) без активации.
fn place(app: &tauri::App, w: &tauri::WebviewWindow) -> Result<bool, String> {
    if std::env::var("TAY4_DISPLAY2").as_deref() != Ok("1") {
        return Ok(false);
    }
    let e = |x: tauri::Error| x.to_string();
    let prim = app.primary_monitor().map_err(e)?.map(|m| *m.position());
    let mons = app.available_monitors().map_err(e)?;
    // второй монитор: не основной; если основной не известен — не в (0; 0)
    let m = mons
        .iter()
        .find(|m| match prim {
            Some(p) => *m.position() != p,
            None => m.position().x != 0 || m.position().y != 0,
        })
        .ok_or("второго монитора нет: окно не показываю, чтобы не мешать на основном")?;
    // 1600×900 логических точек целевого монитора (R-2.4-5). Сначала размер,
    // потом положение: иначе размер пересчитывается по масштабу основного монитора
    let sf = m.scale_factor();
    w.set_size(tauri::PhysicalSize::new((1600.0 * sf).round() as u32, (900.0 * sf).round() as u32)).map_err(e)?;
    let p = m.position();
    w.set_position(tauri::PhysicalPosition::new(p.x + 40, p.y + 40)).map_err(e)?;
    // проверка: окно действительно на втором мониторе
    let pos = w.outer_position().map_err(e)?;
    let sz = m.size();
    if pos.x < p.x || pos.x >= p.x + sz.width as i32 || pos.y < p.y || pos.y >= p.y + sz.height as i32 {
        return Err(format!("окно не встало на второй монитор ({}, {})", pos.x, pos.y));
    }
    Ok(true)
}

fn show_inactive(w: &tauri::WebviewWindow) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
        if let Ok(h) = w.hwnd() {
            unsafe {
                let _ = ShowWindow(windows::Win32::Foundation::HWND(h.0), SW_SHOWNOACTIVATE);
            }
            return;
        }
    }
    let _ = w.show();
}

fn main() {
    let t0 = epoch_ms();
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            freq_bin, freq_json, margins, diagram_svg, export_diagram, report, quit, info, print_ui, send_key,
            send_wheel, bench_enabled
        ])
        .setup(move |app| {
            let q = flags();
            let url = if q.is_empty() { "index.html".to_string() } else { format!("index.html?{q}") };
            let w = WebviewWindowBuilder::new(app, "main", WebviewUrl::App(url.into()))
                .title("ТАУ-4 — набросок 2.4 (Tauri)")
                .inner_size(1280.0, 720.0)
                .visible(false)
                .focused(false)
                // только свои страницы: http(s)://tauri.localhost (Windows) или tauri:// (R-2.4-7)
                .on_navigation(|u| u.scheme() == "tauri" || u.host_str() == Some("tauri.localhost"))
                .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
                .build()
                .map_err(|e| format!("окно: {e}"))?;
            let hidden = std::env::var("TAY4_HIDDEN").as_deref() == Ok("1");
            let d2 = if hidden { false } else { place(app, &w).map_err(|e| format!("второй монитор: {e}"))? };
            let keys_default = q.split('&').any(|kv| kv == "keys=default");
            #[cfg(windows)]
            if !keys_default {
                w.with_webview(|wv| {
                    match wv2::disable_browser_keys(&wv) {
                        Ok(v) => ACCEL.store(v as i8, Ordering::Relaxed),
                        Err(e) => eprintln!("клавиши браузера: {e}"),
                    }
                    if let Err(e) = wv2::disable_page_zoom(&wv) {
                        eprintln!("масштаб страницы: {e}");
                    }
                })
                .map_err(|e| format!("with_webview: {e}"))?;
            }
            #[cfg(windows)]
            if keys_default {
                w.with_webview(|wv| {
                    if let Ok(v) = wv2::browser_keys(&wv) {
                        ACCEL.store(v as i8, Ordering::Relaxed)
                    }
                })
                .map_err(|e| format!("with_webview: {e}"))?;
            }
            #[cfg(not(windows))]
            let _ = keys_default;
            if hidden {
                // окно не показывается
            } else if d2 {
                show_inactive(&w)
            } else {
                w.show().map_err(|e| format!("show: {e}"))?
            }
            let shown = epoch_ms();
            if bench() {
                let _ = write_report(
                    "window-shown",
                    &format!("{{\"epoch_ms\": {shown}, \"since_main_ms\": {}}}", shown - t0),
                );
            }
            let _ = app.handle().get_webview_window("main");
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("ошибка запуска Tauri");
}
