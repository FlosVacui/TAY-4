//! Сетки, кривые, ряд отметок и курсор (М-E-007, М-E-008).
//!
//! Цвета, подписи и масштаб рисунка — у рисующего кода. Шаг Найквиста зависит
//! от поля, поэтому поле приходит числами ([`Field`]).

use dashu_ratio::RBig;

use super::model::Channel;
use super::phase::Phase;
use super::{AxisPoint, PhaseValue, PointCode};
use crate::cancel::Cancel;
use crate::complex::Complex;
use crate::error::{Error, Result};
use crate::math::{cos, exp10, pow10i, sin};
use crate::tf::Trust;

/// Наибольшее число интервалов ряда отметок. FR-INP-018, ОМ-E-1.
pub const MARK_LIMIT: usize = 10_000;
/// Наименьшая частота отметки, рад/с: меньшая первая заменяется ею.
/// FR-INP-018, ОМ-E-7.
pub const MIN_MARK: f64 = 1e-6;
/// Предел числа точек Найквиста: столько рисует окно (NFR-PRF-002).
const NYQUIST_LIMIT: usize = 100_000;
/// Точек между опросами отмены.
const CHUNK: usize = 64;

/// 10^(k/n): узел логарифмической сетки. При целом показателе — точная степень.
fn node(k: i32, n: i32) -> f64 {
    if k % n == 0 { pow10i(k / n) } else { exp10(f64::from(k) / f64::from(n)) }
}

/// Сетка ЛАЧХ и ЛФЧХ: x = s − 4 + 0,005i, i = 0…800, s = 1, 2, 3. М-E-007.
///
/// # Errors
/// [`Error::OutOfDomain`] — s не из ряда 1, 2, 3.
pub fn bode_grid(shift: i32) -> Result<Vec<f64>> {
    if !(1..=3).contains(&shift) {
        return Err(Error::OutOfDomain);
    }
    Ok((0..=800).map(|i| node(200 * (shift - 4) + i, 200)).collect())
}

/// Сетка АЧХ: x = −2 + 0,01i до правого края `to` и соседний узел за ним.
/// М-E-007.
///
/// # Errors
/// [`Error::NotFinite`]; [`Error::OutOfDomain`] — край не больше нуля или
/// больше 10⁶.
pub fn magnitude_grid(to: f64) -> Result<Vec<f64>> {
    if !to.is_finite() {
        return Err(Error::NotFinite);
    }
    if to <= 0.0 || to > 1e6 {
        return Err(Error::OutOfDomain);
    }
    let mut grid = Vec::new();
    for i in 0.. {
        let omega = node(i - 200, 100);
        grid.push(omega);
        if omega > to {
            break;
        }
    }
    Ok(grid)
}

/// Кривая. Прерванная хранит готовое начало. FR-FRQ-023.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve<T> {
    /// Точки по порядку сетки.
    pub points: Vec<T>,
    /// Построена до конца; `false` — счёт отменён.
    pub complete: bool,
}

/// Считает точки кусками. С признаком `parallel` куски идут в потоки, но
/// каждая точка — функция только своей частоты: числа от потоков не зависят.
fn run<T: Send>(
    grid: &[f64],
    cancel: &dyn Cancel,
    point: &(dyn Fn(f64) -> Result<T> + Sync),
) -> Result<Curve<T>> {
    let chunk = |omegas: &[f64]| {
        (!cancel.is_cancelled())
            .then(|| omegas.iter().map(|&w| point(w)).collect::<Result<Vec<T>>>())
    };
    #[cfg(feature = "parallel")]
    let parts: Vec<_> = {
        use rayon::prelude::*;
        grid.par_chunks(CHUNK).map(chunk).collect()
    };
    #[cfg(not(feature = "parallel"))]
    let parts = grid.chunks(CHUNK).map(chunk);
    let mut points = Vec::with_capacity(grid.len());
    for part in parts {
        let Some(part) = part else { return Ok(Curve { points, complete: false }) };
        points.extend(part?);
    }
    Ok(Curve { points, complete: true })
}

/// Точка ЛАЧХ и ЛФЧХ. М-E-007.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodePoint {
    /// Частота, рад/с.
    pub omega: f64,
    /// Уровень, дБ, или причина его отсутствия.
    pub level: core::result::Result<f64, PointCode>,
    /// Достоверность уровня.
    pub trust: Trust,
    /// Развёрнутая фаза и её достоверность.
    pub phase: PhaseValue,
}

/// ЛАЧХ и ЛФЧХ на сетке частот. М-E-004, М-E-006, М-E-007.
///
/// Уровень и фаза независимы: у каждой величины своя причина и пометка. Нули и
/// полюсы на оси, где линию надо разорвать, — [`Phase::axis_points`].
///
/// # Errors
/// [`Error::NotFinite`]; [`Error::OutOfDomain`] — отрицательная частота.
pub fn bode(phase: &Phase<'_>, grid: &[f64], cancel: &dyn Cancel) -> Result<Curve<BodePoint>> {
    run(grid, cancel, &|omega| {
        let p = phase.channel().at(omega)?;
        Ok(BodePoint { omega, level: p.level(), trust: p.modulus_trust(), phase: phase.at(&p) })
    })
}

/// Точка АЧХ. М-E-007.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MagnitudePoint {
    /// Частота, рад/с.
    pub omega: f64,
    /// Модуль или причина его отсутствия.
    pub value: core::result::Result<f64, PointCode>,
    /// Достоверность модуля.
    pub trust: Trust,
}

/// АЧХ канала на сетке частот. М-E-007.
///
/// # Errors
/// Как у [`bode`].
pub fn magnitude(ch: &Channel, grid: &[f64], cancel: &dyn Cancel) -> Result<Curve<MagnitudePoint>> {
    run(grid, cancel, &|omega| {
        let p = ch.at(omega)?;
        Ok(MagnitudePoint { omega, value: p.modulus(), trust: p.modulus_trust() })
    })
}

/// Поле рисунка: границы и размер пикселя в единицах осей. М-E-007, п. 3.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    /// Левая и правая границы.
    pub x: (f64, f64),
    /// Нижняя и верхняя границы.
    pub y: (f64, f64),
    /// Ширина и высота пикселя.
    pub pixel: (f64, f64),
}

impl Field {
    fn is_valid(&self) -> bool {
        let span = |(a, b): (f64, f64)| (b - a).is_finite() && b > a;
        let size = |p: f64| p.is_finite() && p > 0.0;
        span(self.x) && span(self.y) && size(self.pixel.0) && size(self.pixel.1)
    }

    fn pixel_of(&self, z: Complex) -> (f64, f64) {
        (((z.re - self.x.0) / self.pixel.0).floor(), ((z.im - self.y.0) / self.pixel.1).floor())
    }

    /// Скачок не меньше половины поля хотя бы по одной оси.
    fn jumps(&self, a: Complex, b: Complex) -> bool {
        (a.re - b.re).abs() >= 0.5 * (self.x.1 - self.x.0)
            || (a.im - b.im).abs() >= 0.5 * (self.y.1 - self.y.0)
    }
}

/// Точка годографа Найквиста или Попова.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NyquistPoint {
    /// Частота, рад/с.
    pub omega: f64,
    /// Координаты или причина их отсутствия.
    pub at: core::result::Result<Complex, PointCode>,
    /// Достоверность координат: худшая из модуля и фазы.
    pub trust: Trust,
    /// Соединять ли с предыдущей точкой.
    pub joined: bool,
    /// Номер отметки в ряду, если точка — отметка.
    pub mark: Option<usize>,
}

/// Кривая Найквиста и её полнота.
#[derive(Clone, Debug, PartialEq)]
pub struct Nyquist {
    /// Точки по возрастанию частоты.
    pub points: Vec<NyquistPoint>,
    /// Построена до конца; `false` — счёт отменён.
    pub complete: bool,
    /// Кривая не показана с этой частоты: оборотов задержки больше, чем
    /// вмещает предел в 100 000 точек. Отметки правее — отдельные точки.
    pub truncated: Option<f64>,
}

/// АФХ Найквиста (`popov = false`) или кривая Попова для lg ω от −4 до 4 с
/// шагом, который подстраивается под пиксель. М-E-007, п. 3; М-E-008.
///
/// `step` — «Шаг счёта кривых», `marks` — ряд отметок по возрастанию,
/// `axis` — нули и полюсы на оси ([`Phase::axis_points`]): они становятся
/// узлами, и линия через полюс не проводится.
///
/// # Errors
/// [`Error::OutOfDomain`] — поле или шаг неверны, отметки не возрастают или не
/// положительны; [`Error::NotFinite`].
pub fn nyquist(
    ch: &Channel,
    popov: bool,
    step: f64,
    field: &Field,
    marks: &[f64],
    axis: &[AxisPoint],
    cancel: &dyn Cancel,
) -> Result<Nyquist> {
    let ordered = marks.windows(2).all(|w| w[0] < w[1]) && marks.first().is_none_or(|&m| m > 0.0);
    if !field.is_valid() || !(step > 0.0 && step <= 1.0) || !ordered {
        return Err(Error::OutOfDomain);
    }
    let mut curve = Tracer { ch, popov, field, points: Vec::new() };
    // узлы, которые вставляются отдельно
    let mut extra: Vec<(f64, Option<usize>)> =
        marks.iter().enumerate().map(|(i, &m)| (m, Some(i))).collect();
    extra.extend(axis.iter().map(|p| (p.omega, None)));
    extra.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut extra = extra.into_iter().peekable();
    let result = |points, complete, truncated| Ok(Nyquist { points, complete, truncated });

    while let Some((omega, mark)) = extra.next_if(|e| e.0 < 1e-4) {
        curve.node(omega, mark)?;
    }
    let (mut x, mut h) = (-4.0, 2.0 * step);
    let mut last = 1e-4;
    let mut previous = curve.base(last, &mut extra)?;
    while x < 4.0 {
        if cancel.is_cancelled() {
            return result(curve.points, false, None);
        }
        let next = if x + h >= 4.0 { 4.0 } else { x + h };
        let omega = exp10(next);
        // оборот вынесенной или внутренней задержки не заменяется хордой
        let pieces = curve.pieces(last, omega);
        if curve.points.len() as f64 + pieces > NYQUIST_LIMIT as f64 {
            // отметка правее показанной кривой считается отдельно. М-E-008
            for (omega, mark) in extra.filter(|e| e.1.is_some()) {
                curve.node(omega, mark)?;
                if let Some(point) = curve.points.last_mut() {
                    point.joined = false;
                }
            }
            return result(curve.points, true, Some(last));
        }
        let from = last;
        for i in 1..pieces as usize {
            let w = from + (omega - from) * (i as f64 / pieces);
            curve.inserted(w, &mut extra)?;
            curve.node(w, None)?;
        }
        curve.inserted(omega, &mut extra)?;
        let here = curve.base(omega, &mut extra)?;
        if let (Some(a), Some(b)) = (previous, here) {
            let (a, b) = (field.pixel_of(a), field.pixel_of(b));
            if a == b {
                h *= 2.0;
            } else if (a.0 - b.0).abs() > 1.0 || (a.1 - b.1).abs() > 1.0 {
                h *= 0.5;
            }
            h = h.clamp(step / 16.0, 2.0 * step);
        }
        (previous, last, x) = (here, omega, next);
    }
    for (omega, mark) in extra {
        curve.node(omega, mark)?;
    }
    result(curve.points, true, None)
}

type Extra = core::iter::Peekable<std::vec::IntoIter<(f64, Option<usize>)>>;

struct Tracer<'a> {
    ch: &'a Channel,
    popov: bool,
    field: &'a Field,
    points: Vec<NyquistPoint>,
}

impl Tracer<'_> {
    /// Вставные узлы строго левее `omega`.
    fn inserted(&mut self, omega: f64, extra: &mut Extra) -> Result<()> {
        while let Some((w, mark)) = extra.next_if(|e| e.0 < omega) {
            self.node(w, mark)?;
        }
        Ok(())
    }

    /// Узел шага; отметка на той же частоте занимает его место.
    fn base(&mut self, omega: f64, extra: &mut Extra) -> Result<Option<Complex>> {
        let mut mark = None;
        while let Some((_, m)) = extra.next_if(|e| e.0 == omega) {
            mark = mark.or(m);
        }
        self.node(omega, mark)
    }

    fn node(&mut self, omega: f64, mark: Option<usize>) -> Result<Option<Complex>> {
        let p = self.ch.at(omega)?;
        let at = if self.popov { p.popov() } else { p.nyquist() };
        // полюс на оси — сам узел без координат, поэтому линия через него не
        // проводится
        let joined = match (self.points.last().map(|q| q.at), at) {
            (Some(Ok(a)), Ok(b)) => !self.field.jumps(a, b),
            _ => false,
        };
        let trust = p.phase_trust().max(p.modulus_trust());
        self.points.push(NyquistPoint { omega, at, trust, joined, mark });
        Ok(at.ok())
    }

    /// На сколько частей делить шаг, чтобы задержки повернули вектор не больше
    /// чем на 0,2 рад. Вектор меньше половины пикселя не делится: оборота на
    /// рисунке не видно.
    fn pieces(&self, a: f64, b: f64) -> f64 {
        let turn = self.ch.total_delay() * (b - a);
        // размах рисунка за оборот — сам модуль, у Попова по вертикали ω|M|
        let small = |omega: f64| {
            let height = if self.popov { omega } else { 1.0 };
            self.ch.at(omega).ok().and_then(|p| p.modulus().ok()).is_some_and(|m| {
                m < 0.5 * self.field.pixel.0 && m * height < 0.5 * self.field.pixel.1
            })
        };
        let invisible = small(a) && small(b);
        if turn <= 0.2 || invisible { 1.0 } else { (turn / 0.2).ceil() }
    }
}

/// Ряд отметок частоты: частоты a + kh, k = 0…N. М-E-008, FR-INP-018.
///
/// Границы и шаг — точные дроби текста ввода; величина без текста — точное
/// значение своего f64. Убывающий ряд разворачивается, отрицательное начало —
/// ноль. N — ближайшее целое к (b − a)/h, половина — к чётному, от 0 до
/// [`MARK_LIMIT`]; при |h| ≤ 10⁻¹⁰ N = 0. Первая частота меньше 10⁻⁶ заменяется
/// на f64(10⁻⁶), остальные остаются a + kh; если и они не больше 10⁻⁶, их нет.
///
/// # Errors
/// [`Error::RangeHigh`] — частота не помещается в f64.
pub fn mark_series(from: &RBig, to: &RBig, step: &RBig) -> Result<Vec<f64>> {
    let abs = |x: &RBig| if *x < RBig::ZERO { -x.clone() } else { x.clone() };
    let h = abs(step);
    let (mut a, b) = if to < from { (to.clone(), from) } else { (from.clone(), to) };
    if a < RBig::ZERO {
        a = RBig::ZERO;
    }
    let tiny = RBig::ONE / RBig::from(10_u8).pow(10);
    let n = if h <= tiny { 0 } else { round_count(&((b - &a) / &h)) };
    let mut marks: Vec<f64> = Vec::with_capacity(n + 1);
    for k in 0..=n {
        let omega = (&a + &h * RBig::from(k)).to_f64().value();
        if !omega.is_finite() {
            return Err(Error::RangeHigh);
        }
        let omega = omega.max(MIN_MARK);
        if marks.last().is_none_or(|&last| omega > last) {
            marks.push(omega);
        }
    }
    Ok(marks)
}

/// Ближайшее целое, половина — к чётному, в пределах 0…[`MARK_LIMIT`].
fn round_count(q: &RBig) -> usize {
    if *q <= RBig::ZERO {
        return 0;
    }
    if *q >= RBig::from(MARK_LIMIT) {
        return MARK_LIMIT;
    }
    let up = q + RBig::ONE / RBig::from(2_u8);
    let floor = usize::try_from(up.floor()).unwrap_or(MARK_LIMIT);
    // ровно половина: из двух соседних — чётное
    if up.is_int() && floor % 2 == 1 { floor - 1 } else { floor }
}

/// Свободный курсор ЛАЧХ: частота, уровень и фаза по долям поля. М-E-008.
///
/// `across` — доля ширины от левого края, `up` — доля высоты от нижнего;
/// `shift` — сдвиг s, `scale` — множитель k шкалы дБ, `zero` — клетка m нулевой
/// линии фазы. Ответ: (ω, рад/с; L, дБ; φ, °). Амплитуда — 10^(L/20).
#[must_use]
pub fn bode_cursor(across: f64, up: f64, shift: i32, scale: i32, zero: i32) -> (f64, f64, f64) {
    let omega = exp10(f64::from(shift) - 4.0 + 4.0 * across);
    let k = f64::from(scale);
    (omega, -20.0 * k + 50.0 * k * up, 90.0 * (5.0 * (1.0 - up) - f64::from(zero)))
}

/// Риска полукруга запаса по фазе при угле t, градусы: внешний конец на
/// единичной окружности и внутренний на радиусе 0,9. М-E-008, FR-FRQ-010.
#[must_use]
pub fn semicircle_tick(degrees: f64) -> (Complex, Complex) {
    let t = degrees * core::f64::consts::PI / 180.0;
    let outer = Complex::new(-cos(t), sin(t));
    (outer, outer * 0.9)
}
