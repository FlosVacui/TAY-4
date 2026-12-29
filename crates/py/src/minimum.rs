//! Поиск минимума: `System.minimum`. FR-CLI-019, FR-MIN-003…012.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyString};
use tay4_api::problem::Problem;
use tay4_api::{text, translate};
use tay4_control::NumberText;
use tay4_control::minimum::table::{Remark, remarks};
use tay4_control::minimum::{Best, End, Range};
use tay4_control::tables::minimum::{FieldError, Fields, NOT_COUNTED};
use tay4_control::tables::{Minimum, Session};

use crate::{array, count, raise, raise_text, scalar, warn};

/// Имена критериев — как в столбцах.
const CRITERIA: [&str; 3] = ["I1", "I2", "treg"];
/// Как часто главный поток смотрит, не нажат ли Ctrl+C.
const ASK: Duration = Duration::from_millis(50);

/// Поле поиска: строка — точная дробь, число — то, что печатает Python.
fn field(name: &str, x: &Bound<'_, PyAny>) -> PyResult<NumberText> {
    match x.extract::<String>() {
        Ok(s) if !s.is_empty() => NumberText::parse(&s)
            .map_err(|_| PyValueError::new_err(format!("{name} = {s:?}: нужно число"))),
        Ok(_) => Err(PyValueError::new_err(format!("{name}: пустая строка, нужно число"))),
        Err(_) => scalar(name, x).map(NumberText::from),
    }
}

/// Диапазон — три числа: от, до, шаг.
fn range(name: &str, x: &Bound<'_, PyAny>) -> PyResult<Range> {
    // У строки "131" тоже три части, но это не диапазон
    let is_text = x.is_instance_of::<PyString>() || x.is_instance_of::<PyBytes>();
    if is_text || x.len()? != 3 {
        return Err(PyValueError::new_err(format!("{name}: нужно три числа — от, до, шаг")));
    }
    let part = |i: usize| field(name, &x.get_item(i)?);
    Ok(Range { from: part(0)?, to: part(1)?, step: part(2)? })
}

pub(crate) fn fields(
    a: Option<&Bound<'_, PyAny>>,
    b: Option<&Bound<'_, PyAny>>,
    settling: Option<&Bound<'_, PyAny>>,
    curves: bool,
) -> PyResult<Fields> {
    let settling = settling.map(|x| field("settling", x)).transpose()?;
    if settling.as_ref().is_some_and(|t| t.number().value() <= 0.0) {
        return Err(PyValueError::new_err("settling: нужно число больше нуля"));
    }
    Ok(Fields {
        a: a.map(|x| range("a", x)).transpose()?,
        b: b.map(|x| range("b", x)).transpose()?,
        settling: settling.unwrap_or_default(),
        curves,
    })
}

fn refuse(py: Python<'_>, e: &FieldError, fields: &Fields) -> PyErr {
    match translate::field_error(e, fields) {
        (Some(msg), words) => {
            let problem = Problem::new(msg);
            let line = text::line(&problem);
            raise_text(py, &problem, format!("{line} {words}."))
        }
        (None, words) => PyValueError::new_err(words),
    }
}

/// Перебор. Счёт идёт в чужих потоках, а сигналы Python отдаёт только главному,
/// поэтому вызвавший поток ждёт и спрашивает о них сам.
pub(crate) fn run(
    py: Python<'_>,
    session: &Session,
    fields: &Fields,
    threads: Option<i128>,
) -> PyResult<Minimum> {
    let mut found = session.minimum(fields).map_err(|e| refuse(py, &e, fields))?;
    let threads = threads.map(|n| count("threads", n, 1..=256)).transpose()?;
    let pool = threads.map(|n| rayon::ThreadPoolBuilder::new().num_threads(n).build());
    let pool = pool.transpose().map_err(|e| PyValueError::new_err(format!("threads: {e}")))?;
    // Запрет заводить потоки — для ядра (ADR-0002, правило 4); здесь оболочка
    #[allow(clippy::disallowed_methods)]
    let raised = py.detach(|| {
        let stop = AtomicBool::new(false);
        let mut raised = None;
        std::thread::scope(|scope| {
            let (done, wait) = channel::<()>();
            let (found, stop, pool) = (&mut found, &stop, &pool);
            scope.spawn(move || {
                // Канал закроется и тогда, когда поток упадёт
                let _done = done;
                match pool {
                    Some(pool) => pool.install(|| found.run(stop, &())),
                    None => found.run(stop, &()),
                }
            });
            while wait.recv_timeout(ASK) == Err(RecvTimeoutError::Timeout) {
                if raised.is_none() {
                    raised = Python::attach(|py| py.check_signals().err());
                    stop.store(raised.is_some(), Ordering::Relaxed);
                }
            }
        });
        raised
    });
    raised.map_or(Ok(found), Err)
}

fn best<'py>(py: Python<'py>, b: &Best) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("n", b.number)?;
    for (name, x) in ["A", "B"].into_iter().zip(b.letters) {
        d.set_item(name, x)?;
    }
    for (name, x) in CRITERIA.into_iter().zip(b.scores.values) {
        d.set_item(name, x)?;
    }
    d.set_item("T", b.scores.horizon)?;
    let edge = PyDict::new(py);
    for (name, end) in ["A", "B"].into_iter().zip(b.edge) {
        edge.set_item(name, end.map(|e| if e == End::First { "first" } else { "last" }))?;
    }
    d.set_item("edge", edge)?;
    d.set_item("close", b.rival.filter(|r| r.close).map(|r| r.number))?;
    d.set_item("doubt", b.sensitivity.map(|s| crate::doubt(s.from, s.error)))?;
    Ok(d)
}

pub(crate) fn dict<'py>(
    py: Python<'py>,
    m: &Minimum,
    fields: &Fields,
) -> PyResult<Bound<'py, PyDict>> {
    let r = m.report();
    let d = PyDict::new(py);
    d.set_item("total", r.total)?;
    d.set_item("count", r.count)?;
    d.set_item("A", array(py, m.rows().map(|x| x.letters[0]))?)?;
    d.set_item("B", array(py, m.rows().map(|x| x.letters[1]))?)?;
    for (k, name) in CRITERIA.into_iter().enumerate() {
        d.set_item(name, array(py, m.rows().map(|x| x.scores().map(|s| s.values[k])))?)?;
    }
    d.set_item("T", array(py, m.rows().map(|x| x.scores().map(|s| s.horizon)))?)?;
    let code = |c: &'static str| (!c.is_empty()).then_some(c);
    d.set_item("code", m.rows().map(|x| code(x.code())).collect::<Vec<_>>())?;
    let top = PyDict::new(py);
    for (name, b) in CRITERIA.into_iter().zip(&r.best) {
        if let Some(b) = b {
            top.set_item(name, best(py, b)?)?;
        }
    }
    d.set_item("best", top)?;
    let skipped = PyDict::new(py);
    // По кодам, а не по причинам: у трёх причин вырождения петли код один
    for code in m.rows().map(|x| x.code()).filter(|c| !c.is_empty() && *c != NOT_COUNTED) {
        let before = skipped.get_item(code)?.map_or(Ok(0), |x| x.extract::<u64>())?;
        skipped.set_item(code, before + 1)?;
    }
    d.set_item("skipped", skipped)?;
    d.set_item("only_among_counted", r.only_among_counted())?;
    let slowest = r.slowest.map(|s| {
        let d = PyDict::new(py);
        d.set_item("n", s.number)?;
        d.set_item("A", s.letters[0])?;
        d.set_item("B", s.letters[1])?;
        d.set_item("T", s.horizon)?;
        Ok::<_, PyErr>(d)
    });
    d.set_item("slowest", slowest.transpose()?)?;
    let curves = PyDict::new(py);
    for (name, curve) in CRITERIA.into_iter().zip(m.best_curves()) {
        if let Some(curve) = curve {
            let one = PyDict::new(py);
            one.set_item("t", array(py, curve.t.iter().copied().map(Some))?)?;
            one.set_item("e", array(py, curve.column(0).iter().copied().map(Some))?)?;
            curves.set_item(name, one)?;
        }
    }
    d.set_item("curves", curves)?;
    let notes = PyDict::new(py);
    notes.set_item("stepUnchecked", r.notes.step_unchecked)?;
    notes.set_item("shortPulses", r.notes.short_pulses)?;
    notes.set_item("rounding", r.notes.rounding)?;
    d.set_item("notes", notes)?;
    let failure = r.failure.as_ref().map(|(_, e)| translate::search(e));
    let stop = failure.or_else(|| translate::nothing_counted(&r));
    d.set_item("stop", stop.map(|p| raise(py, &p).into_value(py)))?;
    translate::field_warnings(m, fields).iter().try_for_each(|words| warn(py, words))?;
    if remarks(&r).contains(&Remark::OwnHorizons) {
        let why = "режим 1.1: I1 и I2 каждого варианта посчитаны на своём отрезке [0; T], и \
                   сравнивать их нельзя. Чтобы отрезок был один, задайте settling";
        warn(py, why)?;
    }
    Ok(d)
}
