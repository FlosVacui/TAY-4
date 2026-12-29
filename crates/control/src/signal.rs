//! Воздействия f, g, v, z, типы 1–10 (М-F-006, М-F-007; FR-SCH-024,
//! FR-SCH-025).

use tay4_core::ETA;
use tay4_core::math::{cos, exp, expm1, sin};
use tay4_core::nonlin::InvalidParams;
use tay4_core::ode::resolution;
use tay4_core::poly::RBig;

use crate::error::BadElement;
use crate::random::{MAX_STEPS, RandomSteps, TooManySteps, prbs_bit};
use crate::scheme::Position;
use crate::value::Scalar;

/// Какое значение нужно в момент скачка. М-F-006.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// Предел слева: конец гладкого участка.
    Left,
    /// Значение функции. Отличается от предела справа только у типа 4.
    At,
    /// Предел справа: начало нового участка.
    Right,
}

/// Момент фронта: скачок или излом воздействия. М-F-006.
///
/// Точная дробь нужна счёту узлов (М-F-002), f64 — сравнению с временем шага.
///
/// Разность моментов в f64 теряет цифры: у импульса с d = 10⁻⁹ на t₁ = 1 ширина
/// выходит 1,0000000827·10⁻⁹. Интегратор шагает именно по ним, поэтому высота
/// импульса берётся по той же разности, и площадь остаётся S. Кому нужна длина
/// участка точно, берёт разность `exact`.
#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    /// Момент точно: по десятичному тексту параметров.
    pub exact: RBig,
    /// Ближайшее f64 к точному моменту.
    pub time: f64,
}

impl Edge {
    pub(crate) fn new(exact: RBig) -> Self {
        let time = exact.to_f64().value();
        Self { exact, time }
    }
}

/// Равномерные моменты k·step: полупериоды типа 8, интервалы типа 10.
#[derive(Clone, Debug, PartialEq)]
struct Lattice {
    /// Точный шаг из текста параметра.
    exact: RBig,
    step: f64,
}

impl Lattice {
    fn new(exact: RBig) -> Self {
        let step = exact.to_f64().value();
        Self { exact, step }
    }

    /// Момент k·step: точное произведение, округлённое один раз.
    fn moment(&self, k: u64) -> Edge {
        Edge::new(RBig::from(k) * &self.exact)
    }

    /// Номер интервала, в котором лежит t ≥ 0. Момент границы относится к
    /// новому интервалу, для предела слева — к прежнему. Допуска нет: граница
    /// сравнивается с t точно. М-F-006.
    fn index(&self, t: f64, before: bool) -> u64 {
        let q = t / self.step;
        let nearest = q.round();
        // Вдали от границы целой части f64 можно верить. За 2⁵³ интервалов шаг
        // f64 у t больше самого интервала — уточнять нечего.
        if q >= 9_007_199_254_740_992.0 || (q - nearest).abs() > q * (8.0 * f64::EPSILON) {
            return q as u64;
        }
        let k = nearest as u64;
        let edge = self.moment(k).time;
        let inside = if before { edge < t } else { edge <= t };
        if inside { k } else { k.saturating_sub(1) }
    }
}

/// Закон воздействия с проверенными параметрами.
#[derive(Clone, Debug, PartialEq)]
enum Law {
    /// Типы 1–3: гладкие функции (у типа 1 — с ограничением).
    Smooth { kind: u8, p: [f64; 9] },
    /// Тип 4: a при t ≤ t₁.
    Until { end: Edge, level: f64 },
    /// Тип 5: случайные ступени — в общем календаре.
    Random { longest: RBig, amplitude: f64 },
    /// Тип 6: a при t ≥ t₁.
    From { start: Edge, level: f64 },
    /// Тип 7: a·(t − t₁) при t ≥ t₁.
    Ramp { start: Edge, slope: f64 },
    /// Тип 8: ±a по полупериодам.
    Square { half: Lattice, level: f64 },
    /// Тип 9: импульс площади S на [t₁; t₁ + d).
    Pulse { start: Edge, end: Edge, level: f64 },
    /// Тип 10: псевдослучайные ±a.
    Prbs { step: Lattice, level: f64, seed: i64 },
}

/// Воздействие одного входа.
#[derive(Clone, Debug, PartialEq)]
pub struct Signal {
    kind: u8,
    params: [Scalar; 9],
    law: Law,
}

/// Зерно типа 10: ближайшее целое; дальше 10¹⁵ — ноль, как в CONTROL 2.
/// М-F-007.
fn prbs_seed(x: f64) -> i64 {
    if x.abs() < 1e15 { x.round_ties_even() as i64 } else { 0 }
}

impl Signal {
    /// Воздействие типа `kind` с параметрами по порядку ввода. У типов 5, 8, 9,
    /// 10 длительность должна быть больше нуля, а высота импульса — конечной.
    /// Импульс не шире разрешения интегратора по времени
    /// ([`resolution`]) недопустим: он пропал бы без следа. М-F-006.
    ///
    /// # Errors
    /// [`InvalidParams`] с номером параметра.
    pub fn new(kind: u8, p: &[Scalar; 9]) -> Result<Self, InvalidParams> {
        let [x1, x2, x3, ..] = p.map(|s| s.value());
        let edge = |i: usize| Edge::new(p[i].exact());
        let law = match kind {
            1..=3 => Law::Smooth { kind, p: p.map(|s| s.value()) },
            4 => Law::Until { end: edge(0), level: x2 },
            5 if x1 > 0.0 => Law::Random { longest: p[0].exact(), amplitude: x2 },
            6 => Law::From { start: edge(1), level: x1 },
            7 => Law::Ramp { start: edge(1), slope: x1 },
            8 if x2 > 0.0 => {
                Law::Square { half: Lattice::new(p[1].exact() / RBig::from(2)), level: x1 }
            }
            9 if x2 > 0.0 => {
                let end = Edge::new(p[2].exact() + p[1].exact());
                let start = edge(2);
                // Площадь — S при той ширине, которую видит счёт
                let width = end.time - start.time;
                let level = x1 / width;
                if width <= resolution(start.time) || !level.is_finite() {
                    return Err(InvalidParams { param: Some(1) });
                }
                Law::Pulse { start, end, level }
            }
            10 if x2 > 0.0 => {
                Law::Prbs { step: Lattice::new(p[1].exact()), level: x1, seed: prbs_seed(x3) }
            }
            5 => return Err(InvalidParams { param: Some(0) }),
            8..=10 => return Err(InvalidParams { param: Some(1) }),
            _ => return Err(InvalidParams { param: None }),
        };
        Ok(Self { kind, params: *p, law })
    }

    /// Воздействия f, g, v, z опыта с единичной ступенькой: f — тип 6 (1; 0),
    /// остальные — тот же тип с нулями. М-K-080.
    pub(crate) fn unit_step() -> [Self; 4] {
        [1.0, 0.0, 0.0, 0.0].map(|level| {
            let mut params = [Scalar::ZERO; 9];
            params[0] = Scalar::finite(level);
            let start = Edge { exact: RBig::ZERO, time: 0.0 };
            Self { kind: 6, params, law: Law::From { start, level } }
        })
    }

    /// Номер типа.
    #[must_use]
    pub fn kind(&self) -> u8 {
        self.kind
    }

    /// Параметры по порядку ввода после подстановки букв; недостающие — нули.
    #[must_use]
    pub fn params(&self) -> &[Scalar; 9] {
        &self.params
    }

    /// Моменты t > 0, в которые ограничение ±|M| типа 1 включается или
    /// отключается, по возрастанию; у остальных типов — пусто. М-F-006.
    ///
    /// Это простые корни a₂t² + a₁t + a₀ = ±|M|. Касание уровня ветви не меняет
    /// и в список не входит. Корни иррациональны, поэтому точной дроби, как у
    /// [`Edge`], у них нет: отдаётся ближайшее f64. Дискриминант считается
    /// точно.
    #[must_use]
    pub fn limit_edges(&self) -> Vec<f64> {
        if self.kind != 1 || self.params[3].value().abs() <= ETA {
            return Vec::new();
        }
        let [a0, a1, a2, m] = [0, 1, 2, 3].map(|i: usize| self.params[i].exact());
        let mut out: Vec<f64> = [&a0 - &m, a0 + m]
            .into_iter()
            .flat_map(|c| simple_roots(&a2, &a1, &c))
            .map(|t| t.to_f64().value())
            .filter(|t| *t > 0.0 && t.is_finite())
            .collect();
        out.sort_by(f64::total_cmp);
        out
    }

    /// Длительность и амплитуда случайных ступеней типа 5.
    fn random(&self) -> Option<(RBig, f64)> {
        match &self.law {
            Law::Random { longest, amplitude } => Some((longest.clone(), *amplitude)),
            _ => None,
        }
    }

    /// Значение в момент t ≥ 0; у типа 5 — `None`. М-F-006.
    fn value(&self, t: f64, side: Side) -> Option<f64> {
        let before = side == Side::Left;
        // «t ≥ t₁» со стороны, которая нужна
        let reached = |edge: &Edge| if before { t > edge.time } else { t >= edge.time };
        let on = |yes: bool, level: f64| if yes { level } else { 0.0 };
        Some(match &self.law {
            Law::Smooth { kind, p } => smooth(*kind, p, t),
            Law::Until { end, level } => {
                on(t < end.time || (t == end.time && side != Side::Right), *level)
            }
            Law::Random { .. } => return None,
            Law::From { start, level } => on(reached(start), *level),
            Law::Ramp { start, slope } => on(t > start.time, slope * (t - start.time)),
            Law::Square { half, level } => {
                if half.index(t, before).is_multiple_of(2) {
                    *level
                } else {
                    -level
                }
            }
            Law::Pulse { start, end, level } => on(reached(start) && !reached(end), *level),
            Law::Prbs { step, level, seed } => {
                if prbs_bit(*seed, step.index(t, before)) {
                    *level
                } else {
                    -level
                }
            }
        })
    }

    /// Производная в момент t ≥ 0 с той стороны, что нужна; в самой точке —
    /// справа. `limits` — [`Signal::limit_edges`]. У ступеней — ноль. М-F-018.
    fn slope(&self, t: f64, side: Side, limits: &[f64]) -> f64 {
        let before = side == Side::Left;
        match &self.law {
            Law::Smooth { kind: 1, p } => {
                let [a0, a1, a2, limit, ..] = *p;
                // Участок между включениями ограничения: у самой границы модуль
                // от округления может оказаться по любую сторону уровня
                let i = limits.partition_point(|&e| if before { e < t } else { e <= t });
                let from = if i > 0 { limits[i - 1] } else { 0.0 };
                let inside = limits.get(i).map_or(2.0 * from + 1.0, |to| 0.5 * (from + to));
                let x = (a2 * inside + a1) * inside + a0;
                if limit.abs() > ETA && x.abs() > limit.abs() { 0.0 } else { 2.0 * a2 * t + a1 }
            }
            Law::Smooth { kind: 2, p } => p[0] * p[1] * exp(-p[1] * t),
            Law::Smooth { p, .. } => {
                let wave = |i: usize| p[i] * p[i + 1] * cos(p[i + 1] * t + p[i + 2]);
                wave(0) + wave(3) + wave(6)
            }
            Law::Ramp { start, slope } if t > start.time || (t == start.time && !before) => *slope,
            _ => 0.0,
        }
    }

    /// Первая граница строго после `t`, заданная параметрами; у типа 5 —
    /// `None`. М-F-006.
    fn next_edge(&self, t: f64) -> Option<Edge> {
        let lattice = |l: &Lattice| Some(l.moment(l.index(t, false).saturating_add(1)));
        match &self.law {
            Law::Smooth { .. } | Law::Random { .. } => None,
            Law::Until { end: edge, .. }
            | Law::From { start: edge, .. }
            | Law::Ramp { start: edge, .. } => Some(edge.clone()),
            Law::Pulse { start, end, .. } => {
                Some(if start.time > t { start.clone() } else { end.clone() })
            }
            Law::Square { half, .. } => lattice(half),
            Law::Prbs { step, .. } => lattice(step),
        }
        .filter(|edge| edge.time > t && edge.time.is_finite())
    }
}

/// Простые действительные корни at² + bt + c. Относительная ошибка — порядка
/// 2⁻¹⁰⁴: вычитания близких чисел нет.
fn simple_roots(a: &RBig, b: &RBig, c: &RBig) -> Vec<RBig> {
    if *a == RBig::ZERO {
        return if *b == RBig::ZERO { Vec::new() } else { vec![-c / b] };
    }
    let d = b * b - RBig::from(4) * a * c;
    if d <= RBig::ZERO {
        return Vec::new();
    }
    let root = square_root(d);
    let sum = if *b < RBig::ZERO { b - root } else { b + root };
    let q = sum / RBig::from(-2);
    vec![&q / a, c / q]
}

/// √d, d > 0: f64 и один шаг Ньютона на точных дробях. Масштаб 4ᵏ удерживает d
/// в диапазоне f64: квадраты параметров из него выходят.
fn square_root(mut d: RBig) -> RBig {
    let step = RBig::from(2).pow(200);
    let square = &step * &step;
    let mut scale = RBig::ONE;
    while d >= square {
        d /= &square;
        scale *= &step;
    }
    while &d * &square <= RBig::ONE {
        d *= &square;
        scale /= &step;
    }
    // d в [2⁻⁴⁰⁰; 2⁴⁰⁰]: корень конечен и не ноль
    let s = RBig::try_from(d.to_f64().value().sqrt()).unwrap_or(RBig::ONE);
    (&s + d / &s) / RBig::from(2) * scale
}

/// Типы 1–3. М-F-006.
fn smooth(kind: u8, p: &[f64; 9], t: f64) -> f64 {
    match kind {
        1 => {
            let [a0, a1, a2, limit, ..] = *p;
            let x = (a2 * t + a1) * t + a0;
            let limit = limit.abs();
            if limit <= ETA || x.abs() <= limit {
                x
            } else if x > 0.0 {
                limit
            } else {
                -limit
            }
        }
        2 => -p[0] * expm1(-p[1] * t),
        _ => {
            let wave = |i: usize| p[i] * sin(p[i + 1] * t + p[i + 2]);
            wave(0) + wave(3) + wave(6)
        }
    }
}

/// Воздействия четырёх входов вместе с календарём случайных ступеней.
///
/// Копия — независимое продолжение: «Продолжить» работает с прежним значением,
/// «Повторить» берёт новое у [`crate::ProcessModel::signals`] (О-8).
#[derive(Clone, Debug)]
pub struct Signals {
    signals: [Signal; 4],
    steps: RandomSteps,
}

impl Signals {
    pub(crate) fn new(signals: &[Signal; 4], seed: u32) -> Self {
        let inputs = [0, 1, 2, 3].map(|i: usize| signals[i].random());
        Self { signals: signals.clone(), steps: RandomSteps::new(seed, inputs) }
    }

    fn index(input: Position) -> Option<usize> {
        Position::SIGNALS.into_iter().position(|p| p == input)
    }

    /// Значение воздействия в момент `t`, с: предел слева, справа или значение
    /// в точке — по одному правилу у всех типов. Время приходит готовым — k·h,
    /// посчитанное вызывающим один раз: здесь оно не накапливается. До нуля и
    /// слева от нуля — ноль: предыстория нулевая (М-F-003). У позиции, которая не вход, — ноль.
    /// М-F-006, М-F-007.
    ///
    /// # Errors
    /// [`TooManySteps`] — у типа 5 слишком короткие ступени.
    pub fn value(&mut self, input: Position, t: f64, side: Side) -> Result<f64, TooManySteps> {
        let Some(i) = Self::index(input).filter(|_| started(t, side)) else { return Ok(0.0) };
        match self.signals[i].value(t, side) {
            Some(x) => Ok(x),
            None => self.steps.level(i, t, side == Side::Left),
        }
    }

    /// Все фронты входа на (0; `until`] по порядку. Начало опыта t = 0 — фронт
    /// у любого входа, в список он не входит: слева от нуля сигнал — ноль.
    /// М-F-006, М-F-007.
    ///
    /// # Errors
    /// [`TooManySteps`] — фронтов больше [`MAX_STEPS`].
    pub fn edges(&mut self, input: Position, until: f64) -> Result<Vec<Edge>, TooManySteps> {
        let (mut out, mut t) = (Vec::new(), 0.0);
        while let Some(edge) = self.next_edge(input, t)?.filter(|e| e.time <= until) {
            if out.len() >= MAX_STEPS {
                // сюда приходят типы 8 и 10: период и длительность — второй параметр
                let kind = Self::index(input).map_or(0, |i| self.signals[i].kind);
                let element = BadElement { position: input, kind, param: Some(1) };
                return Err(TooManySteps { element });
            }
            t = edge.time;
            out.push(edge);
        }
        Ok(out)
    }

    /// Первый фронт строго после `t` ≥ 0: скачок или излом. Для типов 4–10.
    /// Моменты ограничения типа 1 отдаёт [`Signal::limit_edges`]. М-F-006,
    /// М-F-007.
    ///
    /// # Errors
    /// Как у [`Signals::value`].
    pub fn next_edge(&mut self, input: Position, t: f64) -> Result<Option<Edge>, TooManySteps> {
        let Some(i) = Self::index(input) else { return Ok(None) };
        if self.signals[i].random().is_some() {
            self.steps.next_end(i, t)
        } else {
            Ok(self.signals[i].next_edge(t))
        }
    }

    /// Воздействия на окне [0; `until`] с заранее разыгранным календарём: читать их
    /// можно по общей ссылке, в том числе из нескольких потоков. М-F-007.
    ///
    /// # Errors
    /// Как у [`Signals::value`].
    pub fn timeline(mut self, until: f64) -> Result<Timeline, TooManySteps> {
        self.steps.extend(until)?;
        let limits = [0, 1, 2, 3].map(|i: usize| self.signals[i].limit_edges());
        Ok(Timeline { signals: self, limits, until })
    }
}

/// Идёт ли опыт: до нуля и слева от него — покой. При NaN — тоже.
fn started(t: f64, side: Side) -> bool {
    t > 0.0 || (t == 0.0 && side != Side::Left)
}

/// Воздействия на готовом окне: чтение ничего не меняет.
///
/// За концом окна у типа 5 ступеней ещё нет: там чтение даёт нечисло, и счёт
/// отказывает, а не продолжается с нулём.
#[derive(Clone, Debug)]
pub struct Timeline {
    signals: Signals,
    /// Моменты ограничения типа 1 каждого входа.
    limits: [Vec<f64>; 4],
    until: f64,
}

impl Timeline {
    /// Конец окна.
    #[must_use]
    pub fn until(&self) -> f64 {
        self.until
    }

    /// Удлинить окно; что уже разыграно, не меняется («Продолжить», О-8).
    ///
    /// # Errors
    /// Как у [`Signals::value`].
    pub fn extend(&mut self, until: f64) -> Result<(), TooManySteps> {
        self.signals.steps.extend(until)?;
        self.until = self.until.max(until);
        Ok(())
    }

    /// То же, что [`Signals::value`]. М-F-006, М-F-007.
    #[must_use]
    pub fn value(&self, input: Position, t: f64, side: Side) -> f64 {
        let Some(i) = Signals::index(input).filter(|_| started(t, side)) else { return 0.0 };
        let Signals { signals, steps } = &self.signals;
        let random = || steps.drawn_level(i, t, side == Side::Left).unwrap_or(f64::NAN);
        signals[i].value(t, side).unwrap_or_else(random)
    }

    /// Производная воздействия, 1/с: слева или справа от `t`, в самой точке —
    /// справа. Скачки в неё не входят, у ступеней она ноль. Для ẏ (М-F-018) и
    /// разворота люфта.
    #[must_use]
    pub fn slope(&self, input: Position, t: f64, side: Side) -> f64 {
        let index = Signals::index(input).filter(|_| started(t, side));
        index.map_or(0.0, |i| self.signals.signals[i].slope(t, side, &self.limits[i]))
    }

    /// Первый скачок или излом любого из входов строго после `t` ≥ 0, вместе с
    /// моментами ограничения типа 1. `None` — их больше нет.
    ///
    /// Это готовый ответ для `tay4_core::ode::System::next_known`, если `t` —
    /// граница последних применённых событий.
    #[must_use]
    pub fn next_edge(&self, t: f64) -> Option<f64> {
        let Signals { signals, steps } = &self.signals;
        let one = |i: usize| {
            let signal = &signals[i];
            if signal.random().is_some() {
                return Some(steps.drawn_end(i, t).unwrap_or(f64::NAN));
            }
            let limits = &self.limits[i];
            let limit = limits.get(limits.partition_point(|&e| e <= t)).copied();
            signal.next_edge(t).map(|e| e.time).into_iter().chain(limit).reduce(f64::min)
        };
        let all = (0..4).filter_map(one);
        // нечисло не теряется: `f64::min` его пропустил бы
        all.reduce(|a, b| if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::NumberText;

    fn signals(kind: u8, p: &[&str]) -> Option<Signals> {
        let mut all = [Scalar::ZERO; 9];
        for (x, t) in all.iter_mut().zip(p) {
            *x = NumberText::parse(t).unwrap().number();
        }
        let zero = Signal::new(1, &[Scalar::ZERO; 9]).unwrap();
        let s = Signal::new(kind, &all).ok()?;
        assert_eq!(s.kind(), kind);
        Some(Signals::new(&[s, zero.clone(), zero.clone(), zero], 0))
    }

    const F: Position = Position::InF;

    fn at(s: &mut Signals, t: f64) -> f64 {
        s.value(F, t, Side::At).unwrap()
    }

    /// Предел слева, значение, предел справа.
    fn sides(s: &mut Signals, t: f64) -> [f64; 3] {
        [Side::Left, Side::At, Side::Right].map(|side| s.value(F, t, side).unwrap())
    }

    /// Все фронты до `end`: точный момент всегда округляется в свой f64.
    fn edges(s: &mut Signals, end: f64) -> Vec<f64> {
        let all = s.edges(F, end).unwrap();
        assert!(all.iter().all(|e| e.exact.to_f64().value() == e.time));
        all.iter().map(|e| e.time).collect()
    }

    #[test]
    fn m_f_006_smooth_types() {
        let mut s = signals(1, &["1", "2", "0.5"]).unwrap();
        assert_eq!([0.0, 1.0, 2.0].map(|t| at(&mut s, t)), [1.0, 3.5, 7.0]);
        let mut s = signals(1, &["1", "-2", "0", "-3"]).unwrap();
        assert_eq!([0.0, 1.5, 2.0, 9.0].map(|t| at(&mut s, t)), [1.0, -2.0, -3.0, -3.0]);
        let mut s = signals(1, &["1", "2", "0", "3"]).unwrap();
        assert_eq!([1.0, 5.0].map(|t| at(&mut s, t)), [3.0, 3.0]);
        // |M| ≤ η — без ограничения
        assert_eq!(at(&mut signals(1, &["5", "0", "0", "1e-10"]).unwrap(), 1.0), 5.0);
        assert_eq!(at(&mut signals(1, &["5", "0", "0", "2e-10"]).unwrap(), 1.0), 2e-10);

        let mut s = signals(2, &["2", "3"]).unwrap();
        assert_eq!(at(&mut s, 0.0), 0.0);
        assert!((at(&mut s, 0.5) - 1.553_739_679_703_140_4).abs() < 1e-15);
        // Начало процесса (R223, b = 2): вычитание 1 − e^(−bt) теряло бы цифры
        let mut s = signals(2, &["1", "2"]).unwrap();
        for (t, want) in [(0.0001, 1.999_800_013_332_666_7e-4), (0.01, 1.980_132_669_324_47e-2)] {
            assert!((at(&mut s, t) - want).abs() <= f64::EPSILON * want, "t = {t}");
        }
        // При bt = 10⁻¹⁸ значение не теряется (`f_process.md`, раздел 7, п. 2)
        assert_eq!(at(&mut signals(2, &["1", "1"]).unwrap(), 1e-18), 1e-18);

        let mut s = signals(3, &["1", "2", "0.5", "3", "4", "0", "0.5", "6", "1"]).unwrap();
        let want = sin(2.0 * 0.7 + 0.5) + 3.0 * sin(2.8) + 0.5 * sin(6.0 * 0.7 + 1.0);
        assert!((at(&mut s, 0.7) - want).abs() < 1e-15);
        assert!(edges(&mut s, 10.0).is_empty());
    }

    #[test]
    fn m_f_006_single_edges() {
        let mut s = signals(4, &["1.5", "2"]).unwrap();
        assert_eq!(sides(&mut s, 0.0), [0.0, 2.0, 2.0]);
        assert_eq!(sides(&mut s, 1.5), [2.0, 2.0, 0.0]);
        assert_eq!((at(&mut s, 1.4), at(&mut s, 1.6)), (2.0, 0.0));
        assert_eq!(edges(&mut s, 9.0), [1.5]);
        // t₁ = 0: импульс — только в самой точке
        assert_eq!(sides(&mut signals(4, &["0", "2"]).unwrap(), 0.0), [0.0, 2.0, 0.0]);

        let mut s = signals(6, &["2", "0.3"]).unwrap();
        assert_eq!(sides(&mut s, 0.3), [0.0, 2.0, 2.0]);
        assert_eq!((at(&mut s, 0.299), edges(&mut s, 9.0)), (0.0, vec![0.3]));
        assert_eq!(at(&mut signals(6, &["2", "-1"]).unwrap(), 0.0), 2.0);

        let mut s = signals(7, &["2", "1"]).unwrap();
        assert_eq!([0.5, 1.0, 1.5].map(|t| at(&mut s, t)), [0.0, 0.0, 1.0]);
        assert_eq!((sides(&mut s, 1.0), edges(&mut s, 9.0)), ([0.0; 3], vec![1.0]));
    }

    #[test]
    fn m_f_006_pulse() {
        // (S, d, t₁) = (3; 0,02; 0,31): высота 150, в 0,33 ровно 0
        let mut s = signals(9, &["3", "0.02", "0.31"]).unwrap();
        let top: f64 = 3.0 / (0.33 - 0.31);
        assert!((top - 150.0).abs() < 1e-12);
        assert_eq!(sides(&mut s, 0.31), [0.0, top, top]);
        assert_eq!(sides(&mut s, 0.33), [top, 0.0, 0.0]);
        // fl(0,31) + fl(0,02) в f64 и точная граница — одно число не всегда
        assert_eq!(edges(&mut s, 9.0), [0.31, 0.33]);
        assert_eq!((at(&mut s, 0.32), at(&mut s, 0.3)), (top, 0.0));
        let mut s = signals(9, &["1", "0.2", "0.1"]).unwrap();
        assert_ne!(0.1 + 0.2, 0.3);
        assert_eq!(edges(&mut s, 9.0), [0.1, 0.3]);
    }

    fn number(t: &str) -> Scalar {
        NumberText::parse(t).unwrap().number()
    }

    fn signal(kind: u8, p: &[&str]) -> Result<Signal, InvalidParams> {
        let mut all = [Scalar::ZERO; 9];
        all.iter_mut().zip(p).for_each(|(x, t)| *x = number(t));
        Signal::new(kind, &all)
    }

    #[test]
    fn m_f_006_pulse_narrower_than_f64() {
        // Оба фронта в f64 — единица: импульс пропал бы молча (R-5.2-9)
        assert_eq!(signal(9, &["1", "1e-17", "1"]), Err(InvalidParams { param: Some(1) }));
        // Уже разрешения интегратора оба фронта применились бы сразу (R-5.6a-17)
        for (width, start, good) in [
            ("1e-17", "0", false),
            ("1.7e-15", "0", false),
            ("1.9e-15", "0", true),
            ("1.5e-15", "1", false),
            ("2e-15", "1", true),
            ("1e-13", "100", false),
            ("2e-13", "100", true),
        ] {
            assert_eq!(signal(9, &["1", width, start]).is_ok(), good, "{width} {start}");
        }
        // Узкий импульс: точная длина — d, у f64 она другая
        let edges = signals(9, &["1", "1e-9", "1"]).unwrap().edges(F, 9.0).unwrap();
        let [a, b] = &edges[..] else { panic!("{edges:?}") };
        assert_eq!(&b.exact - &a.exact, number("1e-9").exact());
        assert!(((b.time - a.time) / 1e-9 - 1.0).abs() > 8e-8);
        // Высота — по ширине в f64: площадь точна
        for width in ["1e-9", "1e-12", "2e-15"] {
            let mut s = signals(9, &["3", width, "1"]).unwrap();
            let edges = s.edges(F, 9.0).unwrap();
            let area = at(&mut s, 1.0) * (edges[1].time - edges[0].time);
            assert!((area - 3.0).abs() < 1e-15, "{width}: {area}");
        }
    }

    #[test]
    fn m_f_006_limit_of_type_1() {
        let limits = |p: &[&str]| signal(1, p).unwrap().limit_edges();
        // −2t + 1 = ±3: корни −1 и 2
        assert_eq!(limits(&["1", "-2", "0", "-3"]), [2.0]);
        // t² − 4t + 1 = ±2: 2 ± √5 и 2 ± 1 (mpmath)
        assert_eq!(limits(&["1", "-4", "1", "2"]), [1.0, 3.0, 4.236_067_977_499_79]);
        // Корни 8·10⁻¹² и 1,2·10¹¹: вычитанием меньший потерял бы цифры при любом
        // знаке b (число — mpmath)
        for p in [["0", "123456789012.7", "-1", "1"], ["0", "-123456789012.7", "1", "1"]] {
            assert_eq!(limits(&p)[0], 8.100000072876754e-12);
        }
        // Касание уровня ветви не меняет: 2t − t² = 1
        assert_eq!(limits(&["0", "2", "-1", "1"]), [2.414_213_562_373_095]);
        // Края диапазона: дискриминант вне f64
        assert_eq!(limits(&["0", "0", "1e300", "4e300"]), [2.0]);
        assert_eq!(limits(&["0", "0", "1e-300", "4e-9"]), [2.0 * 1e291_f64.sqrt()]);
        // Нет ограничения, постоянная, другой тип
        assert!(limits(&["1", "1", "1", "1e-10"]).is_empty());
        assert!(limits(&["1", "0", "0", "3"]).is_empty());
        assert!(signal(2, &["1", "1", "1", "1"]).unwrap().limit_edges().is_empty());
        // В найденный момент значение переходит через уровень
        let s = signal(1, &["0.3", "-1.7", "0.45", "1"]).unwrap();
        for t in s.limit_edges() {
            let free = |t: f64| ((0.45 * t - 1.7) * t + 0.3).abs() > 1.0;
            assert_ne!(free(t * (1.0 - 1e-12)), free(t * (1.0 + 1e-12)), "t = {t}");
        }
        assert_eq!(s.limit_edges().len(), 3);
        assert_eq!(s.params()[..4], ["0.3", "-1.7", "0.45", "1"].map(number));
    }

    #[test]
    fn m_f_006_edges_are_exact() {
        let ratio = |a: u32, b: u32| RBig::from(a) / RBig::from(b);
        let exact = |kind, p: &[&str], end| {
            let mut s = signals(kind, p).unwrap();
            s.edges(F, end).unwrap().into_iter().map(|e| e.exact).collect::<Vec<_>>()
        };
        // Одно правило у всех типов, и у типа 4 тоже
        assert_eq!(exact(4, &["0.3", "1"], 9.0), [ratio(3, 10)]);
        assert_eq!(exact(6, &["1", "0.3"], 9.0), [ratio(3, 10)]);
        assert_eq!(exact(7, &["1", "0.3"], 9.0), [ratio(3, 10)]);
        assert_eq!(exact(9, &["1", "0.2", "0.1"], 9.0), [ratio(1, 10), ratio(3, 10)]);
        assert_eq!(exact(8, &["1", "0.2"], 0.3), [1, 2, 3].map(|k| ratio(k, 10)));
        assert_eq!(exact(10, &["1", "0.1"], 0.3), [1, 2, 3].map(|k| ratio(k, 10)));
        assert_eq!(exact(5, &["1", "2"], 0.3), [ratio(3, 100), ratio(23, 100)]);
        // Фронт в самом нуле — это начало опыта
        assert!(exact(4, &["0", "1"], 9.0).is_empty());
        assert!(exact(1, &["1", "1", "0", "2"], 9.0).is_empty());
        // Предел числа фронтов
        let element = BadElement { position: F, kind: 8, param: Some(1) };
        let mut s = signals(8, &["1", "1e-9"]).unwrap();
        assert_eq!(s.edges(F, 50.0), Err(TooManySteps { element }));
    }

    #[test]
    fn m_f_006_square_wave() {
        let mut s = signals(8, &["2", "0.2"]).unwrap();
        // Границы k·P/2 — ближайшие f64 к точным десятичным моментам
        let want: Vec<f64> = (1..=100).map(|k| format!("{k}e-1").parse().unwrap()).collect();
        assert_eq!(edges(&mut s, 10.0), want);
        for (i, &t) in want.iter().enumerate() {
            let (old, new) = if i % 2 == 0 { (2.0, -2.0) } else { (-2.0, 2.0) };
            assert_eq!(sides(&mut s, t), [old, new, new], "t = {t}");
            // Соседние f64: каждая сторона — в своём полупериоде
            assert_eq!(sides(&mut s, t.next_down()), [old; 3]);
            assert_eq!(sides(&mut s, t.next_up()), [new; 3]);
        }
        assert_eq!((at(&mut s, 0.0), at(&mut s, 0.05), at(&mut s, 0.15)), (2.0, 2.0, -2.0));
    }

    #[test]
    fn m_f_007_prbs_signal() {
        let mut s = signals(10, &["2", "0.1", "7"]).unwrap();
        for k in 0..200_u64 {
            let level = if prbs_bit(7, k) { 2.0 } else { -2.0 };
            let t: f64 = format!("{k}e-1").parse().unwrap();
            assert_eq!(at(&mut s, t), level, "t = {t}");
            assert_eq!(at(&mut s, t + 0.05), level);
        }
        // Повтор с тем же зерном — тот же сигнал; половина зерна — к чётному
        let probe = |seed: &str| {
            let mut s = signals(10, &["2", "0.1", seed]).unwrap();
            (0..100).map(|k| at(&mut s, f64::from(k) * 0.1 + 0.05)).collect::<Vec<_>>()
        };
        assert_eq!(probe("2.5"), probe("2"));
        assert_ne!(probe("2.5"), probe("3"));
        assert_eq!(probe("1e15"), probe("0"));
        assert_eq!(probe("-1e15"), probe("0"));
        assert_ne!(probe("999999999999999"), probe("0"));
        assert_ne!(probe("-3"), probe("3"));
        // Огромный номер интервала не портит счёт
        assert_eq!(at(&mut signals(10, &["2", "1e-300", "1"]).unwrap(), 1e9).abs(), 2.0);
        assert_eq!(signals(8, &["2", "1e-300"]).unwrap().next_edge(F, 1e9), Ok(None));
    }

    #[test]
    fn m_f_007_random_signal() {
        let mut s = signals(5, &["1", "2"]).unwrap();
        assert_eq!(sides(&mut s, 0.0), [0.0, 2.0, 2.0]);
        assert_eq!(sides(&mut s, 0.03), [2.0, -1.44, -1.44]);
        assert_eq!(edges(&mut s, 0.3), [0.03, 0.23]);
        let mut tiny = signals(5, &["1e-9", "2"]).unwrap();
        let element = BadElement { position: F, kind: 5, param: Some(0) };
        assert_eq!(tiny.value(F, 50.0, Side::At), Err(TooManySteps { element }));
        assert_eq!(tiny.next_edge(F, 50.0), Err(TooManySteps { element }));
    }

    #[test]
    fn refusals_and_prehistory() {
        for (kind, p) in [
            (5, &["0", "1"][..]),
            (5, &["-1", "1"]),
            (8, &["1", "0"]),
            (8, &["1", "-1"]),
            (9, &["1", "0", "0"]),
            (9, &["1", "-1", "0"]),
            (9, &["1e300", "1e-300", "0"]),
            (10, &["1", "0"]),
            (10, &["1", "-1"]),
            (0, &[]),
            (11, &[]),
        ] {
            assert!(signals(kind, p).is_none(), "тип {kind}, {p:?}");
        }
        let param = |kind| Signal::new(kind, &[Scalar::ZERO; 9]).unwrap_err().param;
        assert_eq!([5, 8, 9, 10, 11].map(param), [Some(0), Some(1), Some(1), Some(1), None]);
        let mut s = signals(1, &["1"]).unwrap();
        assert_eq!(sides(&mut s, -1.0), [0.0; 3]);
        assert_eq!(sides(&mut s, 0.0), [0.0, 1.0, 1.0]);
        assert_eq!(at(&mut s, f64::NAN), 0.0);
        // Не вход схемы
        assert_eq!(s.value(Position::W, 1.0, Side::At), Ok(0.0));
        assert_eq!(s.next_edge(Position::N, 1.0), Ok(None));
    }

    #[test]
    fn m_f_007_timeline_reads_the_same_values() {
        fn shared<T: Send + Sync>(_: &T) {}
        for (kind, p) in [
            (1, &["1", "-4", "1", "2"][..]),
            (2, &["2", "3"]),
            (3, &["1", "2", "0.5"]),
            (4, &["1.5", "2"]),
            (5, &["1", "2"]),
            (6, &["2", "0.3"]),
            (7, &["2", "0.3"]),
            (8, &["2", "0.2"]),
            (9, &["3", "0.02", "0.31"]),
            (10, &["2", "0.1", "7"]),
        ] {
            let mut s = signals(kind, p).unwrap();
            let line = s.clone().timeline(3.0).unwrap();
            shared(&line);
            let own = s.edges(F, 3.0).unwrap().into_iter().map(|e| e.time);
            let mut own: Vec<f64> = own.chain(s.signals[0].limit_edges()).collect();
            own.sort_by(f64::total_cmp);
            // Фронты: каждый по одному разу и по порядку
            let next = |t: &f64| line.next_edge(*t).filter(|t| *t <= 3.0);
            let mut at = next(&0.0);
            let mut seen = Vec::new();
            while let Some(t) = at {
                seen.push(t);
                at = next(&t);
            }
            assert_eq!(seen, own.into_iter().filter(|t| *t <= 3.0).collect::<Vec<_>>());
            for t in seen.iter().copied().chain((0..300).map(|i| f64::from(i) * 0.01)) {
                for side in [Side::Left, Side::At, Side::Right] {
                    assert_eq!(line.value(F, t, side), s.value(F, t, side).unwrap(), "{kind} {t}");
                }
            }
            assert_eq!((line.value(F, -1.0, Side::At), line.slope(F, 0.0, Side::Left)), (0.0, 0.0));
            assert_eq!(line.value(Position::W, 1.0, Side::At), 0.0);
        }
    }

    #[test]
    fn m_f_007_timeline_does_not_read_past_its_end() {
        let mut line = signals(5, &["1", "2"]).unwrap().timeline(0.1).unwrap();
        let far = 50.0;
        assert_eq!(line.until(), 0.1);
        assert!(line.value(F, far, Side::At).is_nan() && line.next_edge(far).unwrap().is_nan());
        line.extend(far).unwrap();
        // Продолжение — тот же поток, что при одном окне
        let mut s = signals(5, &["1", "2"]).unwrap();
        assert_eq!(line.value(F, far, Side::At), s.value(F, far, Side::At).unwrap());
        assert_eq!(line.until(), far);
        line.extend(1.0).unwrap();
        assert_eq!(line.until(), far);
        let tiny = signals(5, &["1e-9", "2"]).unwrap().timeline(far);
        let element = BadElement { position: F, kind: 5, param: Some(0) };
        assert_eq!(tiny.unwrap_err(), TooManySteps { element });
        // Нечисло одного входа фронтом другого не заслоняется
        let zero = Signal::new(1, &[Scalar::ZERO; 9]).unwrap();
        let random = signal(5, &["1", "2"]).unwrap();
        let step = signal(6, &["1", "60"]).unwrap();
        for all in [[&random, &step, &zero, &zero], [&step, &random, &zero, &zero]] {
            let line = Signals::new(&all.map(Clone::clone), 0).timeline(0.1).unwrap();
            assert!(line.next_edge(far).unwrap().is_nan());
            assert!(line.next_edge(0.0).unwrap() < 1.0);
        }
    }

    #[test]
    fn m_f_018_slopes() {
        let slope = |kind, p: &[&str], t| {
            let line = signals(kind, p).unwrap().timeline(9.0).unwrap();
            [Side::Left, Side::At, Side::Right].map(|side| line.slope(F, t, side))
        };
        // Гладкие законы: разность значений
        for (kind, p) in [
            (1, &["1", "2", "0.5"][..]),
            (2, &["2", "3"]),
            (3, &["1", "2", "0.5", "3", "4", "0", "0.5", "6", "1"]),
        ] {
            let line = signals(kind, p).unwrap().timeline(9.0).unwrap();
            for t in [0.1, 0.7, 2.5] {
                let (a, b) = (line.value(F, t - 1e-5, Side::At), line.value(F, t + 1e-5, Side::At));
                let got = slope(kind, p, t);
                assert!((got[0] - (b - a) / 2e-5).abs() < 1e-8, "{kind} {t}");
                assert_eq!(got, [got[0]; 3]);
            }
            assert_eq!(slope(kind, p, 0.0)[0], 0.0);
        }
        assert_eq!(slope(2, &["2", "3"], 0.0), [0.0, 6.0, 6.0]);
        // Ограничение ±2 у t² − 4t + 1 включается в 1, выключается в 3 и снова
        // включается в 2 + √5; наклон у излома — со своей стороны
        let p = ["1", "-4", "1", "2"];
        assert_eq!(slope(1, &p, 1.0), [-2.0, 0.0, 0.0]);
        assert_eq!(slope(1, &p, 2.0), [0.0; 3]);
        assert_eq!(slope(1, &p, 3.0), [0.0, 2.0, 2.0]);
        let last = signal(1, &p).unwrap().limit_edges()[2];
        let [left, at, right] = slope(1, &p, last);
        assert!((left - 2.0 * 5.0_f64.sqrt()).abs() < 1e-14 && at == 0.0 && right == 0.0);
        // Граница, у которой f64 даёт модуль не с той стороны: наклон — по участку
        let p = ["0.3", "-1.7", "0.45", "1"];
        for (i, t) in signal(1, &p).unwrap().limit_edges().into_iter().enumerate() {
            let [left, _, right] = slope(1, &p, t);
            assert_eq!((left == 0.0, right == 0.0), (i % 2 == 1, i % 2 == 0), "{t}");
        }
        // Ограничение не больше η не действует
        assert_eq!(slope(1, &["5", "1", "0", "1e-10"], 1.0), [1.0; 3]);
        // Излом типа 7 и ступени
        assert_eq!(slope(7, &["2", "1"], 1.0), [0.0, 2.0, 2.0]);
        assert_eq!((slope(7, &["2", "1"], 0.9), slope(7, &["2", "1"], 1.1)), ([0.0; 3], [2.0; 3]));
        for (kind, p) in [(4, ["1.5", "2"]), (6, ["2", "1.5"]), (8, ["2", "3"])] {
            assert_eq!(slope(kind, &p, 1.5), [0.0; 3]);
        }
    }
}
