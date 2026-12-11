// Свои команды объявлены в AppManifest: capabilities разрешают их по одной
// (allow-*), всё прочее окну не доступно (R-2.4-8).
fn main() {
    let cmds = &[
        "freq_bin", "freq_json", "margins", "diagram_svg", "export_diagram", "report", "quit", "info", "print_ui",
        "send_key", "send_wheel", "bench_enabled",
    ];
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(cmds)))
        .expect("tauri-build");
}
