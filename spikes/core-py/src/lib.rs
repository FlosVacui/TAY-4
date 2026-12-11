//! Модуль Python `tay4_core`: функции наброска ядра для тестов с mpmath.

use core_spike::dd::DD;
use core_spike::{roots as r, routh};
use pyo3::prelude::*;

/// Корни многочлена (коэффициенты по убыванию степеней): список (Re, Im)
/// и номер стадии Аберта–Эрлиха.
#[pyfunction]
fn roots(coef: Vec<f64>) -> (Vec<(f64, f64)>, u8) {
    let a: Vec<DD> = coef.iter().map(|&x| DD::new(x)).collect();
    let res = r::roots(&a, 0.0);
    (res.z.iter().map(|z| (z.re, z.im)).collect(), res.stage)
}

/// Точный Раус: (правые, на оси).
#[pyfunction]
fn routh_pair(coef: Vec<f64>) -> (usize, usize) {
    let x = routh::routh_exact::<routh::dz::Q>(&coef);
    (x.right, x.axis)
}

#[pymodule]
fn tay4_core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(roots, m)?)?;
    m.add_function(wrap_pyfunction!(routh_pair, m)?)?;
    Ok(())
}
