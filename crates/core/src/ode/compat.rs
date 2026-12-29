//! Совместимость 1.1: РК4 с постоянным шагом (М-F-011), история на сетке
//! (М-F-012), правые прямоугольники (М-F-017).
//!
//! В журнале — узлы, где переключилась нелинейность ([`Kind::Sampled`]) или где
//! фронт дал скачок выхода ([`Kind::Jump`]). Момент переключения известен с
//! точностью до шага, поэтому стороны различаются только у фронта.
//!
//! Отдельно от основного режима (ADR-0002, правило 5): без контроля ошибки,
//! локализации событий и деления шага.

use super::{Event, Kind, Sink, Unfinished, check_nodes, not_finite, round_ratio};
use crate::cancel::Cancel;
use crate::complex::Complex;
use crate::dd::two_sum;
use crate::error::{Error, Result};
use crate::poly::RBig;

/// Размер кольца истории 1.1.
const RING: usize = 1024;
/// Наибольшее запаздывание в шагах. М-F-012.
pub const MAX_DELAY_STEPS: usize = 1022;

/// Запаздывание в шагах d = RoundEven(τ/h), операнды точные. М-F-012.
///
/// При d = 0 вход текущий: такого запаздывания в [`Sampled::delays`] быть не
/// должно.
///
/// # Errors
/// [`Error::DelayTooLong`] при d > 1022; ошибки [`round_ratio`].
pub fn delay_steps(tau: &RBig, h: &RBig) -> Result<usize> {
    match usize::try_from(round_ratio(tau, h)?) {
        Ok(d) if d <= MAX_DELAY_STEPS => Ok(d),
        _ => Err(Error::DelayTooLong),
    }
}

/// С какой стороны читать воздействия. М-F-011.
///
/// Интегратор времён фронтов не сравнивает. Совпал ли фронт с узлом или серединой
/// шага, система решает сама в точных дробях (М-F-002) по номеру
/// [`Node::half`], а сторону берёт отсюда.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Предел слева: стадия k₄ и первая часть узла.
    Left,
    /// Середина шага, стадии k₂ и k₃: значение в ней, а если туда попал фронт —
    /// полусумма пределов.
    Middle,
    /// Предел справа: стадия k₁ и вторая часть узла.
    Right,
}

/// Точка, в которой система вычисляет свои величины.
#[derive(Debug)]
pub struct Node<'a, M> {
    /// Время.
    pub t: f64,
    /// Точное положение в половинах шага от начала расчёта: 2n — узел n,
    /// 2n + 1 — середина шага за ним.
    pub half: usize,
    /// Сторона.
    pub side: Side,
    /// Состояние.
    pub y: &'a [f64],
    /// Запаздывающие входы в порядке [`Sampled::delays`].
    pub delayed: &'a [f64],
    /// Последняя зафиксированная память. Стадии её не меняют.
    pub memory: &'a M,
}

/// Запаздывающий вход на сетке: сигнал `signal`, сдвинутый на `steps` шагов.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepDelay {
    /// Номер сигнала из [`Sampled::record`].
    pub signal: usize,
    /// Сдвиг d, от 1 до 1022.
    pub steps: usize,
}

/// Система, закон которой оценивается прямо на стадиях РК4.
///
/// Исходных ответов нет: забытый фронт или память молча дали бы другие числа.
pub trait Sampled {
    /// Память нелинейности.
    type Memory: Clone;

    /// Число координат.
    fn dim(&self) -> usize;

    /// Правая часть при пробном входе и прежней памяти.
    fn rhs(&self, at: &Node<'_, Self::Memory>, dy: &mut [f64]);

    /// Есть ли фронт воздействия ровно в узле `node`. Тогда узел считается
    /// дважды: по левым пределам и по правым. Фронты истории интегратор видит сам.
    fn front(&self, node: usize) -> bool;

    /// Зафиксировать память в принятом узле; `at.memory` — прежняя. В узле с
    /// фронтом вызывается дважды: слева, затем справа. `true` —
    /// переключилась ветвь (у реле — удерживаемый выход), узел попадает в журнал.
    /// Память непрерывного закона, как у люфта, меняется в каждом узле: это не
    /// переключение, ответ `false`.
    fn commit(&self, at: &Node<'_, Self::Memory>, next: &mut Self::Memory) -> bool;

    /// Запаздывающие входы.
    fn delays(&self) -> &[StepDelay];

    /// Число сигналов истории.
    fn signals(&self) -> usize;

    /// Сигналы истории: закон при памяти `at.memory`, без удержания прошлого
    /// выхода. Вызывается до фиксации памяти той же части узла. М-F-012.
    fn record(&self, at: &Node<'_, Self::Memory>, out: &mut [f64]);

    /// Число выдаваемых величин.
    fn outputs(&self) -> usize;

    /// Выдаваемые величины в принятом узле, тоже до фиксации памяти.
    fn output(&self, at: &Node<'_, Self::Memory>, out: &mut [f64]);
}

/// РК4 с постоянным шагом. М-F-011.
#[derive(Clone, Debug)]
pub struct Rk4<S: Sampled> {
    system: S,
    h: f64,
    t: f64,
    y: Vec<f64>,
    /// Остаток компенсированного суммирования состояния.
    carry: Vec<f64>,
    memory: S::Memory,
    /// Номер текущего узла.
    n: usize,
    started: bool,
    /// Кольцо: на узел — левые, затем правые значения сигналов.
    ring: Vec<f64>,
    unfinished: Unfinished,
    /// Рабочие массивы: стадии, пробное состояние, запаздывания.
    k: Vec<f64>,
    trial: Vec<f64>,
    delayed: Vec<f64>,
}

/// Момент стадии внутри шага.
#[derive(Clone, Copy)]
enum Stage {
    Start,
    Middle,
    End,
}

impl<S: Sampled> Rk4<S> {
    /// Новый расчёт с шагом `h` из состояния `y` и начальной памяти.
    ///
    /// # Errors
    /// [`Error::LengthMismatch`]; [`Error::NotFinite`]; [`Error::TimeGrid`] —
    /// шаг не больше нуля; [`Error::Delay`] — сдвиг 0;
    /// [`Error::DelayTooLong`] — сдвиг больше 1022.
    pub fn new(system: S, t: f64, h: f64, y: &[f64], memory: S::Memory) -> Result<Self> {
        let signals = system.signals();
        if y.len() != system.dim() || system.delays().iter().any(|d| d.signal >= signals) {
            return Err(Error::LengthMismatch);
        }
        if ![t, h].iter().chain(y).all(|v| v.is_finite()) {
            return Err(Error::NotFinite);
        }
        if h <= 0.0 {
            return Err(Error::TimeGrid);
        }
        if system.delays().iter().any(|d| d.steps == 0) {
            return Err(Error::Delay);
        }
        if system.delays().iter().any(|d| d.steps > MAX_DELAY_STEPS) {
            return Err(Error::DelayTooLong);
        }
        let ring = vec![0.0; 2 * signals * RING];
        let n = y.len();
        let delays = system.delays().len();
        Ok(Self {
            system,
            h,
            t,
            y: y.to_vec(),
            carry: vec![0.0; n],
            memory,
            n: 0,
            started: false,
            ring,
            unfinished: Unfinished::default(),
            k: vec![0.0; 4 * n],
            trial: vec![0.0; n],
            delayed: vec![0.0; delays],
        })
    }

    /// Текущее время.
    #[must_use]
    pub fn time(&self) -> f64 {
        self.t
    }

    /// Текущее состояние.
    #[must_use]
    pub fn state(&self) -> &[f64] {
        &self.y
    }

    /// Система с правом правки: как у [`super::Dopri5::system_mut`].
    pub fn system_mut(&mut self) -> &mut S {
        &mut self.system
    }

    /// Зафиксированная память.
    #[must_use]
    pub fn memory(&self) -> &S::Memory {
        &self.memory
    }

    /// Сколько байт занимает снимок для продолжения — копия этого объекта. Память,
    /// которую держат вне себя память нелинейности и система, не входит.
    #[must_use]
    pub fn snapshot_bytes(&self) -> usize {
        let numbers: usize =
            [&self.y, &self.carry, &self.ring, &self.k, &self.trial, &self.delayed]
                .map(|v| size_of_val(&v[..]))
                .into_iter()
                .sum();
        size_of::<Self>() + numbers + self.unfinished.bytes()
    }

    /// Вести расчёт по узлам `nodes`, соседние отстоят на h. М-F-011.
    ///
    /// Свежий расчёт начинают с `nodes[0] = t`, продолжение — со следующего узла.
    ///
    /// # Errors
    /// Готовый префикс остаётся в `out`. [`Error::Cancelled`] — можно
    /// продолжить с оставшимися узлами; [`Error::TimeGrid`] — узлы не согласованы
    /// с шагом или не те, что остались;
    /// [`Error::RangeHigh`], [`Error::NotFinite`] — неконечная стадия.
    pub fn run(&mut self, nodes: &[f64], cancel: &impl Cancel, out: &mut impl Sink) -> Result<()> {
        check_nodes(nodes, self.t)?;
        self.unfinished.check(nodes)?;
        let mut before = self.t;
        for &node in nodes {
            // Узел — точная дробь a + k(b − a)/N, округлённая один раз: шаг
            // между узлами отличается от h на единицы последнего разряда.
            let slack = 1e-6 * self.h + 4.0 * f64::EPSILON * node.abs();
            let fresh = node == self.t && !self.started;
            if !fresh && (node - before - self.h).abs() > slack {
                return Err(Error::TimeGrid);
            }
            before = node;
        }
        out.begin(nodes.len(), self.system.outputs())?;
        let mut done = 0;
        let end = self.walk(nodes, &mut done, cancel, out);
        self.unfinished.0.clear();
        if end.is_err() {
            self.unfinished.0.extend_from_slice(&nodes[done..]);
        }
        end
    }

    /// Узлы по порядку; `done` — сколько выдано.
    fn walk(
        &mut self,
        nodes: &[f64],
        done: &mut usize,
        cancel: &impl Cancel,
        out: &mut impl Sink,
    ) -> Result<()> {
        for &node in nodes {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if self.started || node > self.t {
                if !self.started {
                    // Начало не заказано: выдаётся только его событие.
                    self.node(self.t, out)?;
                }
                self.step(node)?;
            }
            let row = self.node(node, out)?;
            out.node(node, &row)?;
            *done += 1;
        }
        Ok(())
    }

    fn slot(&self, n: usize, side: Side, signal: usize) -> usize {
        let signals = self.system.signals();
        let half = if side == Side::Left { 0 } else { signals };
        2 * signals * (n % RING) + half + signal
    }

    fn past(&self, node: usize, delay: StepDelay, side: Side) -> f64 {
        // До старта значения нулевые.
        node.checked_sub(delay.steps).map_or(0.0, |n| self.ring[self.slot(n, side, delay.signal)])
    }

    /// Запаздывающие входы стадии по её времени. М-F-012.
    fn past_all(&self, stage: Stage, out: &mut [f64]) {
        for (o, &d) in out.iter_mut().zip(self.system.delays()) {
            let start = self.past(self.n, d, Side::Right);
            let end = self.past(self.n + 1, d, Side::Left);
            *o = match stage {
                Stage::Start => start,
                Stage::Middle => 0.5 * (start + end),
                Stage::End => end,
            };
        }
    }

    fn step(&mut self, t1: f64) -> Result<()> {
        let mut k = core::mem::take(&mut self.k);
        let mut trial = core::mem::take(&mut self.trial);
        let mut delayed = core::mem::take(&mut self.delayed);
        let result = self.stages(t1, &mut k, &mut trial, &mut delayed);
        if result.is_ok() {
            // Состояние меняется, только если конечно всё.
            core::mem::swap(&mut self.y, &mut trial);
            for (i, c) in self.carry.iter_mut().enumerate() {
                *c = k[i];
            }
            self.t = t1;
            self.n += 1;
        }
        (self.k, self.trial, self.delayed) = (k, trial, delayed);
        result
    }

    /// Стадии и новое состояние: оно остаётся в `trial`, остаток суммирования —
    /// в начале `k`.
    fn stages(&self, t1: f64, k: &mut [f64], trial: &mut [f64], delayed: &mut [f64]) -> Result<()> {
        let n = self.y.len();
        let h = self.h;
        trial.copy_from_slice(&self.y);
        let stages = [
            (Stage::Start, 0.0),
            (Stage::Middle, 0.5 * h),
            (Stage::Middle, 0.5 * h),
            (Stage::End, h),
        ];
        for (s, (stage, dt)) in stages.into_iter().enumerate() {
            let (done, rest) = k.split_at_mut(s * n);
            if let Some(last) = s.checked_sub(1) {
                for i in 0..n {
                    trial[i] = self.y[i] + dt * done[last * n + i];
                }
            }
            self.past_all(stage, delayed);
            let (t, half, side) = match stage {
                Stage::Start => (self.t, 2 * self.n, Side::Right),
                Stage::Middle => (self.t + 0.5 * h, 2 * self.n + 1, Side::Middle),
                Stage::End => (t1, 2 * self.n + 2, Side::Left),
            };
            let at = Node { t, half, side, y: trial, delayed, memory: &self.memory };
            self.system.rhs(&at, &mut rest[..n]);
            if let Some(e) = not_finite(&rest[..n]) {
                return Err(e);
            }
        }
        for i in 0..n {
            let sum = k[i] + 2.0 * k[n + i] + 2.0 * k[2 * n + i] + k[3 * n + i];
            (trial[i], k[i]) = two_sum(self.y[i], h * sum / 6.0 + self.carry[i]);
        }
        not_finite(trial).map_or(Ok(()), Err)
    }

    /// Пятый вызов, М-F-011. Первая часть — по левым пределам с памятью прошлого
    /// узла, вторая — по правым с памятью после первой; без фронта вторая не
    /// нужна. В начале расчёта первая часть — это начальная память и нулевая
    /// история. Событие уходит в `out`, выдаваемые величины — вызывающему.
    fn node(&mut self, t: f64, out: &mut impl Sink) -> Result<Vec<f64>> {
        let mut left = Values::new(&self.system);
        let mut changed = false;
        if self.started {
            changed = self.part(t, Side::Left, &mut left)?;
        } else {
            left.outputs = self.outputs(t, Side::Left)?;
        }
        let front =
            !self.started
                || self.system.front(self.n)
                || self.system.delays().iter().any(|&d| {
                    self.past(self.n, d, Side::Left) != self.past(self.n, d, Side::Right)
                });
        let mut right = left.clone();
        if front {
            changed |= self.part(t, Side::Right, &mut right)?;
        }
        let (start, middle) = (self.slot(self.n, Side::Left, 0), self.slot(self.n, Side::Right, 0));
        self.ring[start..middle].copy_from_slice(&left.signals);
        self.ring[middle..middle + right.signals.len()].copy_from_slice(&right.signals);
        let start = !core::mem::replace(&mut self.started, true);
        if changed || left.outputs != right.outputs {
            let kind = match (start, front) {
                (true, _) => Kind::Start,
                (false, true) => Kind::Jump,
                (false, false) => Kind::Sampled,
            };
            let (left, right) = (left.outputs, right.outputs.clone());
            out.event(Event { t, kind, counted: changed, left, right })?;
        }
        Ok(right.outputs)
    }

    fn past_node(&self, side: Side) -> Vec<f64> {
        self.system.delays().iter().map(|&d| self.past(self.n, d, side)).collect()
    }

    fn outputs(&self, t: f64, side: Side) -> Result<Vec<f64>> {
        let (half, memory) = (2 * self.n, &self.memory);
        let past = self.past_node(side);
        let mut row = vec![0.0; self.system.outputs()];
        self.system.output(&Node { t, half, side, y: &self.y, delayed: &past, memory }, &mut row);
        not_finite(&row).map_or(Ok(row), Err)
    }

    /// Одна часть узла: величины при прежней памяти, затем фиксация новой.
    fn part(&mut self, t: f64, side: Side, to: &mut Values) -> Result<bool> {
        to.outputs = self.outputs(t, side)?;
        let past = self.past_node(side);
        let (half, memory) = (2 * self.n, &self.memory);
        let at = Node { t, half, side, y: &self.y, delayed: &past, memory };
        self.system.record(&at, &mut to.signals);
        if let Some(e) = not_finite(&to.signals) {
            return Err(e);
        }
        let mut next = self.memory.clone();
        let changed = self.system.commit(&at, &mut next);
        self.memory = next;
        Ok(changed)
    }
}

/// Величины одной стороны узла.
#[derive(Clone)]
struct Values {
    signals: Vec<f64>,
    outputs: Vec<f64>,
}

impl Values {
    fn new<S: Sampled>(system: &S) -> Self {
        Self { signals: vec![0.0; system.signals()], outputs: Vec::new() }
    }
}

/// Множитель моды за шаг РК4: R₄(z) = 1 + z + z²/2 + z³/6 + z⁴/24. М-F-011.
#[must_use]
pub fn rk4_factor(z: Complex) -> Complex {
    let one = Complex::ONE;
    let part = |k: f64, tail: Complex| {
        let p = z * tail;
        one + Complex::new(p.re / k, p.im / k)
    };
    part(1.0, part(2.0, part(3.0, part(4.0, one))))
}

/// Раскачивает ли шаг `h` устойчивую или нейтральную моду λ: Re λ ≤ 0 и
/// |R₄(hλ)| > 1. М-F-011.
///
/// Сравнение точное на битах λ и h. Ошибка самих собственных значений — забота
/// вызывающего: круг корня он проверяет сам.
///
/// # Errors
/// [`Error::NotFinite`].
pub fn rk4_is_unstable(lambda: Complex, h: f64) -> Result<bool> {
    let q = |x: f64| RBig::try_from(x).map_err(|_| Error::NotFinite);
    if !lambda.is_finite() || !h.is_finite() {
        return Err(Error::NotFinite);
    }
    if lambda.re > 0.0 {
        return Ok(false);
    }
    let (x, y) = (q(lambda.re)? * q(h)?, q(lambda.im)? * q(h)?);
    let (mut re, mut im) = (RBig::ONE, RBig::ZERO);
    for k in [4_u8, 3, 2, 1] {
        let d = RBig::from(k);
        let (a, b) = ((&x * &re - &y * &im) / &d, (&x * &im + &y * &re) / &d);
        (re, im) = (a + RBig::ONE, b);
    }
    Ok(&re * &re + &im * &im > RBig::ONE)
}

/// Проверка всех собственных значений перед счётом. М-F-011.
///
/// # Errors
/// [`Error::Rk4Unstable`], если шаг раскачивает хоть одну моду;
/// [`Error::NotFinite`].
pub fn check_rk4_step(modes: &[Complex], h: f64) -> Result<()> {
    for &m in modes {
        if rk4_is_unstable(m, h)? {
            return Err(Error::Rk4Unstable);
        }
    }
    Ok(())
}

/// Правые прямоугольники: I₁ += |e|h, I₂ += (|e|h)|e|. М-F-017, М-G-007.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RightSums {
    /// Сумма |e|h.
    pub i1: f64,
    /// Сумма (|e|h)|e|.
    pub i2: f64,
}

impl RightSums {
    /// Вклад шага h с ошибкой `e` в его правом конце.
    ///
    /// # Errors
    /// [`Error::NotFinite`] — ошибка не число; [`Error::RangeHigh`] —
    /// вклад или сумма больше предела f64.
    pub fn add(&mut self, h: f64, e: f64) -> Result<()> {
        if !e.is_finite() {
            return Err(Error::NotFinite);
        }
        let part = e.abs() * h;
        let next = Self { i1: self.i1 + part, i2: self.i2 + part * e.abs() };
        if !(next.i1.is_finite() && next.i2.is_finite()) {
            return Err(Error::RangeHigh);
        }
        *self = next;
        Ok(())
    }
}
