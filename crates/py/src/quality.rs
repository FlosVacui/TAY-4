//! Показатели словарём Python: значение или None и код причины.

use core::fmt::Debug;

use pyo3::prelude::*;
use pyo3::types::PyDict;
use tay4_control::tables::{Quality, TableError};
use tay4_core::freq::{Found, Outcome};
use tay4_core::quality::Estimate;
use tay4_core::routh::Stability;

use crate::raise;
use tay4_api::translate;

/// Код причины — имя из ядра со строчной буквы: `lateExit`.
fn code(reason: impl Debug) -> String {
    let name = format!("{reason:?}");
    let mut chars = name.chars();
    chars.next().map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect())
}

struct Sheet<'py> {
    values: Bound<'py, PyDict>,
    missing: Bound<'py, PyDict>,
}

impl<'py> Sheet<'py> {
    fn put<T: IntoPyObject<'py>>(&self, name: &str, value: Result<T, impl Debug>) -> PyResult<()> {
        match value {
            Ok(x) => self.values.set_item(name, x),
            Err(why) => self.lose(name, code(why)),
        }
    }

    fn lose(&self, name: &str, why: String) -> PyResult<()> {
        self.values.set_item(name, self.values.py().None())?;
        self.missing.set_item(name, why)
    }

    /// Раздел не посчитан: причина у всех — отказ с номером сообщения.
    fn refuse(&self, names: &[&str], e: &TableError) -> PyResult<()> {
        let error = raise(self.values.py(), &translate::table(e));
        let text = error.value(self.values.py()).str()?.to_string();
        names.iter().try_for_each(|name| self.lose(name, text.clone()))
    }

    /// Ответ поиска: пары «имя, значение» найденного.
    fn search<T>(
        &self,
        names: &[&str],
        o: &Outcome<T>,
        values: impl FnOnce(&T) -> Vec<Result<f64, String>>,
    ) -> PyResult<()> {
        match &o.found {
            Found::At(x) => names.iter().zip(values(x)).try_for_each(|(n, v)| match v {
                Ok(x) => self.values.set_item(*n, x),
                Err(why) => self.lose(n, why),
            }),
            Found::Interval { from, to } => {
                names.iter().try_for_each(|n| self.lose(n, format!("interval {from}…{to}")))
            }
            Found::None(why) => names.iter().try_for_each(|n| self.lose(n, code(why))),
        }?;
        // Неполный поиск: значение может быть не первым
        if o.is_complete() {
            return Ok(());
        }
        let gaps: Vec<_> = o.gaps.iter().map(|g| (g.from, g.to)).collect();
        names.iter().try_for_each(|n| self.missing.set_item(format!("{n}: gaps"), gaps.clone()))
    }
}

pub(crate) fn dict<'py>(py: Python<'py>, q: &Quality) -> PyResult<Bound<'py, PyDict>> {
    let s = Sheet { values: PyDict::new(py), missing: PyDict::new(py) };
    match &q.frequency.margins {
        Ok(m) => {
            s.search(&["wc", "phase_margin"], &m.cut, |c| {
                vec![Ok(c.omega), c.phase_margin().map_err(code)]
            })?;
            s.search(&["w180", "gain_margin"], &m.critical, |c| {
                vec![Ok(c.omega), Ok(c.gain_margin())]
            })?;
        }
        Err(e) => s.refuse(&["wc", "phase_margin", "w180", "gain_margin"], e)?,
    }
    match &q.frequency.peak {
        Ok(p) => s.search(&["M", "peak", "wr"], p, |p| {
            let resonance = if p.omega > 0.0 { Ok(p.omega) } else { Err("atOrigin".to_owned()) };
            vec![p.ratio.ok_or_else(|| "zeroAtOrigin".to_owned()), Ok(p.value), resonance]
        })?,
        Err(e) => s.refuse(&["M", "peak", "wr"], e)?,
    }
    match &q.frequency.bandwidth {
        Ok(b) => s.search(&["bandwidth"], b, |&w| vec![Ok(w)])?,
        Err(e) => s.refuse(&["bandwidth"], e)?,
    }
    let steps =
        ["y_inf", "error", "y_max", "sigma", "t_peak", "t_rise", "t_settle", "oscillations"];
    match &q.step {
        Ok(r) => {
            let k = &r.quality;
            let values =
                [k.y_inf, r.error, k.y_max, k.overshoot, k.peak_time, k.rise_time, k.settling_time];
            for (name, value) in steps.into_iter().zip(values) {
                s.put(name, value)?;
            }
            s.put("oscillations", k.oscillations)?;
            s.values.set_item("by_window", k.by_window)?;
        }
        Err(e) => s.refuse(&steps, e)?,
    }
    match &q.roots {
        Ok(r) => {
            let of = |e: Result<Estimate, _>| e.map(|e| e.value);
            s.put("eta", of(r.eta))?;
            s.put("mu", of(r.mu))?;
            s.put("psi", of(r.psi))?;
            s.put(
                "stability",
                r.stability.map(|x| match x {
                    Stability::Stable => "stable",
                    Stability::Boundary => "boundary",
                    Stability::Unstable(_) => "unstable",
                }),
            )?;
        }
        Err(e) => s.refuse(&["eta", "mu", "psi", "stability"], e)?,
    }
    s.values.set_item("missing", &s.missing)?;
    Ok(s.values)
}
