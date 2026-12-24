//! На macOS модуль расширения линкуется с `-undefined dynamic_lookup`.

fn main() {
    pyo3_build_config::add_extension_module_link_args();
}
