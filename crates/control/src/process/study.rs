//! Исследования на готовом процессе: переходная и весовая функции (М-F-018,
//! М-K-080, М-K-081), фазовый портрет (М-K-051, М-K-052).

use tay4_core::cancel::Cancel;

use crate::process::error::{ProcessError, Result};
use crate::process::run::{Quantity, Settings, Settled, settle};
use crate::process::twin::Sensitivity;
use crate::process::window::Grid;
use crate::process::{Curve, ProcessModel};

/// Интервалов выдачи у исследований. М-K-051, М-K-080.
pub const INTERVALS: usize = 2000;

/// Переходная h(t) и весовая w(t) = ḣ(t) с итогами. М-K-080, М-K-081.
#[derive(Clone, Debug, PartialEq)]
pub struct StepStudy {
    /// Столбцы h(t) и w(t). Скорость — из правой части, не разностью; на скачке —
    /// обе стороны.
    pub curve: Curve,
    /// h в конце окна.
    pub h_end: f64,
    /// ∫w dt трапециями; на скачке берётся сторона своего отрезка.
    pub area: f64,
    /// Наибольшее |w| и его момент; учитываются обе стороны скачков.
    pub w_max: f64,
    /// Момент наибольшего |w|, с.
    pub w_max_at: f64,
    /// N включена: w — производная этого отклика, а не импульсная
    /// характеристика. Это надо сказать на панели.
    pub nonlinear: bool,
    /// Кривая чувствительна к данным: см. [`crate::Process::sensitivity`].
    pub sensitivity: Option<Sensitivity>,
}

/// Реакция на единичную ступеньку f от нулевого состояния; остальные входы —
/// нули. Модель не меняется. М-K-080, М-K-081.
///
/// Режим, корни и пределы берутся из `settings`; столбцы, начальное состояние и
/// интегралы — свои.
///
/// # Errors
/// Как у [`crate::Process::new`] и [`crate::Process::run`]. Неполный ответ не отдаётся.
/// MSG-049, «не задано воздействие f», возникнуть не может: у варианта в каждой
/// позиции выбрана ровно одна запись.
pub fn step_response(
    model: &ProcessModel,
    grid: &Grid,
    settings: &Settings,
    cancel: &impl Cancel,
) -> Result<StepStudy> {
    let settings = Settings {
        outputs: vec![Quantity::Y, Quantity::Rate],
        start: None,
        integrals: false,
        ..settings.clone()
    };
    let Settled { process, out, end } = settle(&model.with_unit_step(), grid, &settings, cancel)?;
    end?;
    let curve = Curve::new(&out, &[0, 1]);
    let (t, w) = (&curve.t, curve.column(1));
    let (mut w_max, mut w_max_at) = (0.0, 0.0);
    for (&t, w) in t.iter().zip(w) {
        if w.abs() > w_max {
            (w_max, w_max_at) = (w.abs(), t);
        }
    }
    // Две точки скачка стоят в одном времени: их трапеция — ноль.
    let parts = t.windows(2).zip(w.windows(2));
    let area = parts.fold(0.0, |s, (t, w)| s + 0.5 * (w[0] + w[1]) * (t[1] - t[0]));
    Ok(StepStudy {
        h_end: curve.column(0).last().copied().unwrap_or(0.0),
        curve,
        area,
        w_max,
        w_max_at,
        nonlinear: !model.nonlinearity().is_linear(),
        sensitivity: process.sensitivity(),
    })
}

/// Доли s начального состояния x₁(0) = s·u. М-K-052.
pub const PORTRAIT_STARTS: [f64; 4] = [-1.0, -0.5, 0.5, 1.0];

/// Одна траектория портрета: по горизонтали y, по вертикали ẏ.
#[derive(Clone, Debug, PartialEq)]
pub struct PhaseTrack {
    /// Доля s; у траектории из нулевого состояния — ноль.
    pub s: f64,
    /// Столбцы y(t) и ẏ(t).
    pub curve: Curve,
    /// Траектория чувствительна к данным: см. [`crate::Process::sensitivity`].
    pub sensitivity: Option<Sensitivity>,
}

/// Фазовый портрет. М-K-051, М-K-052.
#[derive(Clone, Debug, PartialEq)]
pub struct Portrait {
    /// Масштаб u: |x₁| в конце нулевой траектории или 1.
    pub scale: f64,
    /// Траектории: из нуля, затем по порядку s.
    pub tracks: Vec<PhaseTrack>,
    /// Доли s, у которых счёт не удался, и причины.
    pub failed: Vec<(f64, ProcessError)>,
}

/// Фазовый портрет: процесс варианта из нулевого состояния и из четырёх
/// состояний x₁(0) = s·u, x₁ — первая координата вектора состояний (порядок
/// звеньев G, H, R, W). М-K-051, М-K-052, FR-ANL-007.
///
/// # Errors
/// Отказ нулевой траектории и отмена. Отказ остальных — в
/// [`Portrait::failed`]: частичная кривая не отдаётся.
pub fn portrait(
    model: &ProcessModel,
    grid: &Grid,
    settings: &Settings,
    cancel: &impl Cancel,
) -> Result<Portrait> {
    let track = |s: f64, start: Vec<f64>| -> Result<(PhaseTrack, f64)> {
        let settings = Settings {
            outputs: vec![Quantity::Y, Quantity::Rate],
            start: Some(start),
            integrals: false,
            ..settings.clone()
        };
        let Settled { process, out, end } = settle(model, grid, &settings, cancel)?;
        end?;
        let first = process.state().first().copied().unwrap_or(0.0);
        let sensitivity = process.sensitivity();
        Ok((PhaseTrack { s, curve: Curve::new(&out, &[0, 1]), sensitivity }, first))
    };
    let zero = vec![0.0; model.order()];
    let (first, end) = track(0.0, zero.clone())?;
    let end = end.abs();
    let scale = if (1e-9..=1e6).contains(&end) { end } else { 1.0 };
    let mut out = Portrait { scale, tracks: vec![first], failed: Vec::new() };
    for s in PORTRAIT_STARTS {
        let mut start = zero.clone();
        if let Some(x) = start.first_mut() {
            *x = s * scale;
        }
        match track(s, start) {
            Ok((t, _)) => out.tracks.push(t),
            Err(ProcessError::Cancelled) => return Err(ProcessError::Cancelled),
            Err(e) => out.failed.push((s, e)),
        }
    }
    Ok(out)
}
