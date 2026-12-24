//! Пересечения с осями, таблица частот, запасы и показатели АЧХ (М-E-009…011,
//! М-K-071, М-K-100…М-K-106).

use core::cell::Cell;

use super::model::Channel;
use super::phase::Phase;
use super::search::{AxisZero, Equation, Event, Search};
use super::{Cause, Found, Gap, Limit, Outcome, PhaseValue, PointCode, merged};
use crate::cancel::Cancel;
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::tf::Trust;
use crate::{EPS_ZERO, ETA};

/// Диапазон частот поиска, рад/с: 0 < from ≤ to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    from: f64,
    to: f64,
}

impl Range {
    /// Таблица частот: lg ω от −2 до 2. М-E-010.
    pub const TABLE: Self = Self { from: 1e-2, to: 1e2 };
    /// Панель «Показатели»: lg ω от −4 до 4. М-E-011, М-K-004.
    pub const PANEL: Self = Self { from: 1e-4, to: 1e4 };

    /// Диапазон с проверкой границ. `e_freq.md`, раздел 3.
    ///
    /// # Errors
    /// [`Error::NotFinite`]; [`Error::OutOfDomain`] — from ≤ 0 или to < from.
    pub fn new(from: f64, to: f64) -> Result<Self> {
        if !from.is_finite() || !to.is_finite() {
            return Err(Error::NotFinite);
        }
        if from <= 0.0 || to < from {
            return Err(Error::OutOfDomain);
        }
        Ok(Self { from, to })
    }

    /// Нижняя граница, рад/с.
    #[must_use]
    pub fn from(&self) -> f64 {
        self.from
    }

    /// Верхняя граница, рад/с.
    #[must_use]
    pub fn to(&self) -> f64 {
        self.to
    }
}

/// Почему события нет. М-K-106.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Absence {
    /// В проверенной части диапазона события нет.
    NotFound,
    /// |M| < 1 во всём диапазоне — доказано.
    BelowUnity,
    /// |M| > 1 во всём диапазоне — доказано.
    AboveUnity,
    /// Уровень проходится только скачком фазы на нуле или полюсе.
    OnlyInJump,
    /// Точки диапазона недостоверны по той величине, по которой идёт поиск.
    Untrusted,
    /// Предел в нуле — ноль: отношения к нему нет.
    ZeroAtOrigin,
    /// Полюс в нуле: предела нет.
    PoleAtOrigin,
    /// Полюс на оси внутри диапазона: максимума нет.
    Unbounded,
}

/// Ось, которую пересекает АФХ. М-E-009.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisLine {
    /// Действительная ось: V = 0.
    Real,
    /// Мнимая ось: U = 0.
    Imaginary,
}

/// Пересечение АФХ с осью. М-E-009.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing {
    /// Частота, рад/с.
    pub omega: f64,
    /// Координата на оси: U на действительной, V на мнимой.
    pub value: f64,
    /// Касание: вторая координата не меняет знак.
    pub touch: bool,
}

/// Все пересечения диапазона.
#[derive(Clone, Debug, PartialEq)]
pub struct Crossings {
    /// Одиночные события по возрастанию частоты. M = 0 лежит на обеих осях.
    pub points: Vec<Crossing>,
    /// АФХ целиком лежит на оси на этом диапазоне, рад/с.
    pub coincidence: Option<(f64, f64)>,
    /// Неразрешённые участки.
    pub gaps: Vec<Gap>,
}

/// Критическая частота: фаза на уровне ±180° + 360°k. М-E-011, М-K-105.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Critical {
    /// Частота, рад/с.
    pub omega: f64,
    /// Уровень развёрнутой фазы, градусы, по опоре [`Phase::start`].
    pub turn: f64,
    /// L(ω₁₈₀), дБ. Запас по модулю — это −L.
    pub level: f64,
    /// Достоверность уровня.
    pub trust: Trust,
}

impl Critical {
    /// Запас по модулю G_m = −L(ω₁₈₀), дБ. М-E-011.
    #[must_use]
    pub fn gain_margin(&self) -> f64 {
        -self.level
    }
}

/// Частота единичного модуля. М-E-011, М-K-104.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    /// Частота, рад/с.
    pub omega: f64,
    /// Развёрнутая фаза, градусы: в таблице — по опоре ЛФЧХ, на панели — по
    /// своей.
    pub phase: PhaseValue,
    /// Модуль только касается единицы.
    pub touch: bool,
}

impl Cut {
    /// Запас по фазе γ = 180° + φ(ω_c). М-E-011.
    ///
    /// # Errors
    /// Причина отсутствия фазы.
    pub fn phase_margin(&self) -> core::result::Result<f64, PointCode> {
        self.phase.degrees.map(|d| 180.0 + d)
    }
}

/// Таблица частот. М-E-011.
#[derive(Clone, Debug, PartialEq)]
pub struct FrequencyTable {
    /// Первая частота уровня +180°.
    pub plus: Outcome<Critical>,
    /// Первая частота уровня −180°.
    pub minus: Outcome<Critical>,
    /// Первая частота единичного модуля, включая касание.
    pub cut: Outcome<Cut>,
}

impl FrequencyTable {
    /// Поиск закончен и не дал ни одной частоты. М-E-011, §8.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        fn none<T>(o: &Outcome<T>) -> bool {
            matches!(o.found, Found::None(_)) && o.is_complete()
        }
        none(&self.plus) && none(&self.minus) && none(&self.cut)
    }
}

/// Запасы панели. М-E-011, М-K-104, М-K-105.
#[derive(Clone, Debug, PartialEq)]
pub struct Margins {
    /// Первый нисходящий срез; фаза — на ветви панели.
    pub cut: Outcome<Cut>,
    /// Первое пересечение любого уровня −180° + 360°k. Уровень — на ветви
    /// панели.
    pub critical: Outcome<Critical>,
}

/// Общая часть поисков: канал, нули и полюсы на оси.
struct Context<'a> {
    ch: &'a Channel,
    zeros: Vec<AxisZero>,
    cancel: &'a dyn Cancel,
}

/// Знак остатка на диапазоне, где корней нет.
fn side_reason(search: &Search<'_>, range: Range) -> Absence {
    match search.value(range.from.into()) {
        v if v < 0.0 => Absence::BelowUnity,
        v if v > 0.0 => Absence::AboveUnity,
        _ => Absence::NotFound,
    }
}

const UNITY: Equation = Equation::Level(Dd::ONE, 0);

impl<'a> Context<'a> {
    fn new(phase: &Phase<'a>, cancel: &'a dyn Cancel) -> Self {
        Self { ch: phase.channel(), zeros: phase.axis_zeros(), cancel }
    }

    fn search(&'a self, eq: Equation) -> Search<'a> {
        Search::new(self.ch, eq, &self.zeros, self.cancel)
    }

    /// Поиск первого события на достоверной части диапазона.
    fn first<T>(
        &'a self,
        search: &Search<'_>,
        range: Range,
        trusted: f64,
        accept: &mut dyn FnMut(Event) -> Option<T>,
    ) -> Result<Outcome<T>> {
        let hi = range.to.min(trusted);
        let mut found = None;
        let mut gaps = search.scan(range.from, hi, None, &mut |e| {
            found = accept(e);
            found.is_some()
        })?;
        let found = match found {
            Some(v) => Found::At(v),
            None => {
                if hi < range.to {
                    gaps.push(untrusted(hi.max(range.from), range.to));
                }
                let all = trusted <= range.from;
                Found::None(if all { Absence::Untrusted } else { Absence::NotFound })
            }
        };
        Ok(Outcome { found, gaps })
    }

    /// Частота единичного модуля: первая или первая нисходящая.
    fn cut(&'a self, phase: &Phase<'_>, range: Range, falling: bool) -> Result<Outcome<Cut>> {
        let search = self.search(UNITY);
        let trusted = self.ch.trusted_modulus();
        if search.is_identity() {
            let to = range.to.min(trusted);
            let found = if to >= range.from && !falling {
                Found::Interval { from: range.from, to }
            } else {
                Found::None(Absence::NotFound)
            };
            return Ok(Outcome { found, gaps: Vec::new() });
        }
        let mut events = false;
        let mut doubts = Vec::new();
        let mut failure = None;
        let mut out = self.first(&search, range, trusted, &mut |e| {
            events = true;
            let touch = e.left == e.right;
            match self.ch.at(e.omega) {
                // срез в зоне самого полюса: ни значения, ни фазы нет
                Ok(p) if p.code() != 0 => {
                    doubts.push(beside(e.omega, e.spread));
                    None
                }
                Ok(_) if falling && !(e.left > 0 && e.right < 0) => None,
                Ok(p) => Some(Cut { omega: e.omega, phase: phase.at(&p), touch }),
                Err(e) => {
                    failure = Some(e);
                    None
                }
            }
        })?;
        if let Some(e) = failure {
            return Err(e);
        }
        out.gaps.append(&mut doubts);
        out.gaps = merged(out.gaps);
        if out.found == Found::None(Absence::NotFound) && !events && out.is_complete() {
            out.found = Found::None(side_reason(&search, range));
        }
        Ok(out)
    }

    /// Все пересечения действительной оси с фазой 180° + 360°k: `wanted`
    /// выбирает уровень по градусам.
    fn critical(
        &'a self,
        phase: &Phase<'_>,
        range: Range,
        wanted: &dyn Fn(f64) -> bool,
        touches: bool,
    ) -> Result<Outcome<Critical>> {
        let search = self.search(Equation::RealAxis);
        let trusted = self.ch.trusted_phase().min(phase.reach());
        if search.is_identity() {
            return Ok(self.level_interval(phase, range, trusted, wanted));
        }
        let hi = range.to.min(trusted);
        let (mut found, mut doubts) = (None, Vec::new());
        let skip = |a: f64, b: f64| phase.misses(a, b, wanted);
        let mut gaps = search.scan(range.from, hi, Some(&skip), &mut |e| {
            let touch = e.left == e.right;
            let Ok(p) = self.ch.at(e.omega) else { return false };
            let (Ok(level), Ok(phi)) = (p.level(), phase.at(&p).degrees) else {
                // В самом нуле или полюсе фазы нет, это не пересечение. Рядом
                // с ним пересечение есть, но точка от него неотличима
                if !self.is_axis_zero(e.omega) {
                    doubts.push(beside(e.omega, e.spread));
                }
                return false;
            };
            if touch && !touches {
                return false;
            }
            let turn = odd_level(phi);
            // положительная полуось даёт чётный уровень
            if (phi - turn).abs() > 1.0 || !wanted(turn) {
                return false;
            }
            found = Some(Critical { omega: e.omega, turn, level, trust: p.modulus_trust() });
            true
        })?;
        let found = match found {
            Some(v) => Found::At(v),
            None => {
                if hi < range.to {
                    gaps.push(tail(phase, hi, range));
                }
                Found::None(if self.ch.trusted_phase() <= range.from {
                    Absence::Untrusted
                } else if self.jumps_over(phase, range, wanted) {
                    Absence::OnlyInJump
                } else {
                    Absence::NotFound
                })
            }
        };
        gaps.append(&mut doubts);
        Ok(Outcome { found, gaps: merged(gaps) })
    }

    /// Частота — сам нуль или полюс на оси, а не точка рядом.
    fn is_axis_zero(&self, omega: f64) -> bool {
        let same =
            |z: &AxisZero| (z.omega - Dd::from(omega)).abs().to_f64() <= f64::EPSILON * omega;
        self.zeros.iter().any(same)
    }

    /// Проходит ли фаза нужный уровень только скачком на нуле или полюсе.
    fn jumps_over(&self, phase: &Phase<'_>, range: Range, wanted: &dyn Fn(f64) -> bool) -> bool {
        self.zeros.iter().any(|z| {
            let x = z.omega.to_f64();
            if x < range.from || x > range.to {
                return false;
            }
            let near = |k: f64| {
                let p = self.ch.at(x * (1.0 + k)).ok()?;
                phase.at(&p).degrees.ok()
            };
            let (Some(a), Some(b)) = (near(-1e-9), near(1e-9)) else { return false };
            let (lo, hi) = (a.min(b), a.max(b));
            let turn = odd_level(0.5 * (lo + hi));
            wanted(turn) && lo <= turn + 1e-3 && hi >= turn - 1e-3
        })
    }

    /// Канал вещественный на всей оси: фаза постоянна между нулями и
    /// полюсами. Уровень держится на участке, а не в точке.
    fn level_interval(
        &self,
        phase: &Phase<'_>,
        range: Range,
        trusted: f64,
        wanted: &dyn Fn(f64) -> bool,
    ) -> Outcome<Critical> {
        let hi = range.to.min(trusted);
        let mut edges = vec![range.from];
        let inner = self.zeros.iter().map(|z| z.omega.to_f64());
        edges.extend(inner.filter(|&x| x > range.from && x < hi));
        edges.push(hi);
        for w in edges.windows(2) {
            let Ok(p) = self.ch.at(0.5 * (w[0] + w[1])) else { continue };
            let Ok(phi) = phase.at(&p).degrees else { continue };
            let turn = odd_level(phi);
            if (phi - turn).abs() < 1.0 && wanted(turn) {
                let found = Found::Interval { from: w[0], to: w[1] };
                return Outcome { found, gaps: Vec::new() };
            }
        }
        let gaps = if hi < range.to { vec![untrusted(hi, range.to)] } else { Vec::new() };
        Outcome { found: Found::None(Absence::NotFound), gaps }
    }
}

/// Непройденный конец диапазона: фаза недостоверна или у пути кончился бюджет.
fn tail(phase: &Phase<'_>, from: f64, range: Range) -> Gap {
    let limit = phase.channel().trusted_phase();
    let cause = if limit <= from { Cause::Untrusted } else { Cause::Unresolved };
    Gap { from: from.max(range.from), to: range.to, cause }
}

/// Окрестность, где точка неотличима от нуля или полюса (2⁻⁴⁹ω), а пара корней
/// вокруг него — от касания (2⁻⁴⁶ω); `spread` — ошибка самой частоты. §8.
fn beside(omega: f64, spread: f64) -> Gap {
    let near = 16.0 * EPS_ZERO * omega + spread;
    Gap { from: omega - near, to: omega + near, cause: Cause::Unresolved }
}

fn untrusted(from: f64, to: f64) -> Gap {
    Gap { from, to, cause: Cause::Untrusted }
}

/// Ближайший к углу уровень 180° + 360°k.
fn odd_level(degrees: f64) -> f64 {
    360.0 * ((degrees - 180.0) / 360.0).round_ties_even() + 180.0
}

/// Все пересечения АФХ с осью на диапазоне. М-E-009.
///
/// `phase` — продолжение не короче диапазона: оно знает нули и полюсы на оси.
///
/// # Errors
/// [`Error::Cancelled`].
pub fn crossings(
    phase: &Phase<'_>,
    range: Range,
    line: AxisLine,
    cancel: &dyn Cancel,
) -> Result<Crossings> {
    let phase = &phase.tracked(range.to, cancel)?;
    let cx = Context::new(phase, cancel);
    let eq = match line {
        AxisLine::Real => Equation::RealAxis,
        AxisLine::Imaginary => Equation::ImaginaryAxis,
    };
    let search = cx.search(eq);
    let hi = range.to.min(cx.ch.trusted_phase()).min(phase.reach());
    let mut r = Crossings { points: Vec::new(), coincidence: None, gaps: Vec::new() };
    let mut doubts = Vec::new();
    if search.is_identity() {
        r.coincidence = (hi >= range.from).then_some((range.from, hi));
    } else {
        r.gaps = search.scan(range.from, hi, None, &mut |e| {
            match cx.ch.at(e.omega).ok().and_then(|p| p.nyquist().ok()) {
                Some(z) => {
                    let value = if line == AxisLine::Real { z.re } else { z.im };
                    r.points.push(Crossing { omega: e.omega, value, touch: e.left == e.right });
                }
                None if cx.is_axis_zero(e.omega) => {}
                None => doubts.push(beside(e.omega, e.spread)),
            }
            false
        })?;
        r.gaps.append(&mut doubts);
    }
    // M = 0 — на обеих осях
    for z in phase.axis_points() {
        let inside = z.omega >= range.from && z.omega <= hi;
        let known = r.points.iter().any(|p| (p.omega - z.omega).abs() <= 1e-14 * z.omega);
        if inside && z.zeros > z.poles && !known {
            r.points.push(Crossing { omega: z.omega, value: 0.0, touch: false });
        }
    }
    r.points.sort_by(|a, b| a.omega.total_cmp(&b.omega));
    if hi < range.to {
        r.gaps.push(tail(phase, hi, range));
    }
    r.gaps = merged(r.gaps);
    Ok(r)
}

/// Таблица частот: первые частоты уровней +180°, −180° и единичного модуля.
/// М-E-011.
///
/// Ветвь фазы — опора ЛФЧХ. Касания входят.
///
/// # Errors
/// [`Error::Cancelled`] — таблица не публикуется.
pub fn frequency_table(
    phase: &Phase<'_>,
    range: Range,
    cancel: &dyn Cancel,
) -> Result<FrequencyTable> {
    let phase = &phase.tracked(range.to, cancel)?;
    let cx = Context::new(phase, cancel);
    let level = |target: f64| cx.critical(phase, range, &move |t| t == target, true);
    Ok(FrequencyTable {
        plus: level(180.0)?,
        minus: level(-180.0)?,
        cut: cx.cut(phase, range, false)?,
    })
}

/// Запасы панели: первый нисходящий срез и первое пересечение −180° + 360°k.
/// М-E-011, М-K-104, М-K-105.
///
/// # Errors
/// [`Error::Cancelled`].
pub fn margins(phase: &Phase<'_>, range: Range, cancel: &dyn Cancel) -> Result<Margins> {
    let phase = &phase.tracked(range.to, cancel)?;
    let cx = Context::new(phase, cancel);
    let shift = phase.panel_shift();
    let mut cut = cx.cut(phase, range, true)?;
    if let Found::At(c) = &mut cut.found {
        c.phase.degrees = c.phase.degrees.map(|d| d + shift);
    }
    let mut critical = cx.critical(phase, range, &|_| true, false)?;
    if let Found::At(c) = &mut critical.found {
        c.turn += shift;
    }
    Ok(Margins { cut, critical })
}

/// Где лежит наибольший модуль. М-K-101, М-K-102.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeakPlace {
    /// В нуле: резонанса нет.
    Origin,
    /// Внутри диапазона: частота — резонансная.
    Inside,
    /// На правом краю: резонанса нет.
    Edge,
}

/// Наибольший модуль канала на [0; ω₁]. М-K-071, М-K-101.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peak {
    /// Частота, рад/с; в нуле — ноль.
    pub omega: f64,
    /// max|Φ|.
    pub value: f64,
    /// Место максимума.
    pub place: PeakPlace,
    /// M = max|Φ|/A₀; `None` — A₀ < 10⁻⁹. М-K-101.
    pub ratio: Option<f64>,
    /// Достоверность значения.
    pub trust: Trust,
}

/// Наибольший модуль на [0; ω₁]: все стационарные точки изолированы, предел в
/// нуле и правый край входят в сравнение. М-K-071, М-K-100…М-K-102.
///
/// Непустой список участков — максимум не доказан.
///
/// # Errors
/// [`Error::Cancelled`]; [`Error::OutOfDomain`] — ω₁ ≤ 0;
/// [`Error::RangeHigh`] — A₀ не помещается в f64.
pub fn peak(ch: &Channel, to: f64, cancel: &dyn Cancel) -> Result<Outcome<Peak>> {
    let range = Range::new(to, to)?;
    let done = |found| Ok(Outcome { found, gaps: Vec::new() });
    let a0 = match ch.limit_at_zero()? {
        Limit::Finite(v) => v.abs(),
        Limit::Zero => 0.0,
        Limit::Infinite => return done(Found::None(Absence::PoleAtOrigin)),
    };
    let ratio = |v: f64| (a0 >= 1e-9).then(|| v / a0);
    let origin = Peak {
        omega: 0.0,
        value: a0,
        place: PeakPlace::Origin,
        ratio: ratio(a0),
        trust: Trust::Reliable,
    };
    let trusted = ch.trusted_modulus();
    let hi = range.to.min(trusted);
    let (mut gaps, mut doubts) = (Vec::new(), Vec::new());
    let mut best = origin;
    let level = Search::new(ch, level_of(ch, Dd::ONE)?, &[], cancel);
    // постоянный модуль: стационарна каждая точка, максимум — в нуле
    if a0 > 0.0 && level.is_identity() {
        return done(Found::At(origin));
    }
    let search = Search::new(ch, Equation::Slope, &[], cancel);
    let mut unbounded = false;
    let highest = Cell::new(a0);
    // участок, где |Φ| заведомо ниже уже найденного, разбирать незачем: иначе
    // рябь от задержки в хвосте кривой тратила бы бюджет
    let low = |a: f64, b: f64| search.modulus_bound(a, b).is_some_and(|m| m < highest.get());
    let mut consider = |omega: f64, spread: f64, place: PeakPlace| -> Result<()> {
        let p = ch.at(omega)?;
        let inside = place == PeakPlace::Inside;
        let top = if inside { search.top_near(omega) } else { None };
        match p.modulus().map(|a| top.map_or(a, |t| t.max(a))) {
            Ok(value) if value > best.value => {
                let trust = p.modulus_trust();
                best = Peak { omega, value, place, ratio: ratio(value), trust };
                highest.set(value);
            }
            Ok(_) => {}
            Err(PointCode::Pole) => unbounded = true,
            // значение ниже ошибки счёта: пик здесь может быть любым
            Err(_) => doubts.push(beside(omega, spread)),
        }
        Ok(())
    };
    let mut failure = Ok(());
    let from = search.quiet_origin();
    if from < hi {
        if from == 0.0 {
            gaps.push(Gap { from: 0.0, to: hi, cause: Cause::Unresolved });
        } else {
            gaps = search.scan(from, hi, Some(&low), &mut |e| {
                if e.left > 0 && e.right < 0 {
                    failure = consider(e.omega, e.spread, PeakPlace::Inside);
                }
                failure.is_err()
            })?;
        }
    }
    failure?;
    consider(hi, 0.0, PeakPlace::Edge)?;
    if hi < range.to {
        gaps.push(untrusted(hi, range.to));
    }
    gaps.append(&mut doubts);
    let found = if unbounded { Found::None(Absence::Unbounded) } else { Found::At(best) };
    Ok(Outcome { found, gaps: merged(gaps) })
}

/// Уровень k·|F(0)|² как уравнение |N|² = λ²|D|².
fn level_of(ch: &Channel, k: Dd) -> Result<Equation> {
    let c = ch.lead()?;
    let m = c.mantissa().re;
    Ok(Equation::Level(m * m * k, 2 * c.exponent()))
}

/// Полоса пропускания: первое падение |Φ| ниже A₀/√2. М-K-103.
///
/// # Errors
/// [`Error::Cancelled`]; [`Error::OutOfDomain`] — ω₁ ≤ 0.
pub fn bandwidth(ch: &Channel, to: f64, cancel: &dyn Cancel) -> Result<Outcome<f64>> {
    let range = Range::new(to, to)?;
    let none = |a| Ok(Outcome { found: Found::None(a), gaps: Vec::new() });
    match ch.limit_at_zero()? {
        Limit::Zero => return none(Absence::ZeroAtOrigin),
        Limit::Infinite => return none(Absence::PoleAtOrigin),
        Limit::Finite(v) if v.abs() < ETA => return none(Absence::ZeroAtOrigin),
        Limit::Finite(_) => {}
    }
    // нули и полюсы на оси нужны только общие, а они сокращены по структуре
    let search = Search::new(ch, level_of(ch, Dd::from(0.5))?, &[], cancel);
    let from = search.quiet_origin();
    if from == 0.0 {
        let gap = Gap { from: 0.0, to: range.to, cause: Cause::Unresolved };
        return Ok(Outcome { found: Found::None(Absence::NotFound), gaps: vec![gap] });
    }
    if from >= range.to {
        return none(Absence::NotFound);
    }
    let zeros = Vec::new();
    let cx = Context { ch, zeros, cancel };
    let range = Range { from, to: range.to };
    cx.first(&search, range, ch.trusted_modulus(), &mut |e| {
        (e.left > 0 && e.right < 0).then_some(e.omega)
    })
}
