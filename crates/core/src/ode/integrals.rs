//! Интегралы I₁ = ∫|e|dt и I₂ = ∫e²dt (М-F-017, М-G-007).

use super::{Cause, Delay, Delays, Direction, Events, Point, Probe, Surface, System, TimeLaw};
use crate::error::{Error, Result};
use crate::math::ldexp;

/// Система с ошибкой e, по которой считаются интегралы.
pub trait ErrorSignal: System {
    /// Ошибка e в точке.
    fn error(&self, at: &Point<'_, Self::Mode>) -> f64;

    /// Порог шума ε_e: допуск интегратора, перенесённый на e (М-F-017). Правила —
    /// как у [`Events::noise`].
    fn error_noise(&self, probe: &Probe<'_, Self::Mode>) -> f64;

    /// Граница |d⁵e/dt⁵| для части, которая не многочлен: как
    /// [`Events::guard_fifth`].
    fn error_fifth(&self, t0: f64, t1: f64, mode: &Self::Mode) -> f64;
}

/// Двоичный порядок множителя координаты I₂. Квадрат e считается как
/// (e·2⁻³²)², поэтому представимый интеграл не теряется, пока |e| < 2⁵⁴⁴, а
/// сама координата — до 2⁶⁴ раз больше предела f64. Степень двойки битов не
/// меняет.
const SHIFT: i32 = 32;

/// Система с двумя добавленными координатами: I₁′ = |e|, I₂′ = e². М-F-017.
///
/// Нули e выше порога шума делят шаг: излом |e| не снижает порядок I₁. В
/// счётчик дребезга они не входят. Поверхность нулей получает номер
/// [`WithIntegrals::ZERO`], её функция — последняя.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WithIntegrals<S> {
    inner: S,
}

impl<S: ErrorSignal> WithIntegrals<S> {
    /// Номер поверхности e = 0.
    pub const ZERO: usize = usize::MAX;

    /// Добавить интегралы к системе.
    pub fn new(inner: S) -> Self {
        Self { inner }
    }

    /// Исходная система.
    pub fn inner(&self) -> &S {
        &self.inner
    }

    /// Исходная система с правом правки: как у [`super::Dopri5::system_mut`].
    pub fn inner_mut(&mut self) -> &mut S {
        &mut self.inner
    }

    /// Начальное состояние: y исходной системы и нулевые интегралы.
    #[must_use]
    pub fn initial(y: &[f64]) -> Vec<f64> {
        [y, &[0.0, 0.0]].concat()
    }

    /// I₁ и I₂ из состояния.
    ///
    /// # Errors
    /// [`Error::RangeHigh`] — истинный интеграл больше предела f64;
    /// [`Error::LengthMismatch`] — состояние короче двух чисел.
    pub fn integrals(state: &[f64]) -> Result<(f64, f64)> {
        let [.., i1, i2] = *state else {
            return Err(Error::LengthMismatch);
        };
        let i2 = ldexp(i2, 2 * SHIFT);
        if i1.is_finite() && i2.is_finite() { Ok((i1, i2)) } else { Err(Error::RangeHigh) }
    }

    fn inner_point<'a>(&self, at: &Point<'a, S::Mode>) -> Point<'a, S::Mode> {
        Point { y: &at.y[..self.inner.dim()], ..*at }
    }

    /// Число функций событий исходной системы.
    fn own_guard(&self) -> usize {
        self.inner.events().map_or(0, |e| e.guards())
    }
}

impl<S: ErrorSignal> System for WithIntegrals<S> {
    type Mode = S::Mode;

    fn dim(&self) -> usize {
        self.inner.dim() + 2
    }

    fn rhs(&self, at: &Point<'_, S::Mode>, dy: &mut [f64]) {
        let at = self.inner_point(at);
        let (inner, own) = dy.split_at_mut(self.inner.dim());
        self.inner.rhs(&at, inner);
        let e = self.inner.error(&at).abs();
        let small = ldexp(e, -SHIFT);
        own[0] = e;
        own[1] = small * small;
    }

    fn time_law(&self, mode: &S::Mode) -> TimeLaw {
        self.inner.time_law(mode)
    }

    fn sizes(&self, at: &Point<'_, S::Mode>) -> [f64; 2] {
        self.inner.sizes(&self.inner_point(at))
    }

    fn next_known(&self, mode: &S::Mode) -> Option<f64> {
        self.inner.next_known(mode)
    }

    fn switch(
        &self,
        before: &Point<'_, S::Mode>,
        at: &Point<'_, S::Mode>,
        cause: &Cause,
        next: &mut S::Mode,
    ) -> bool {
        self.inner.switch(&self.inner_point(before), &self.inner_point(at), cause, next)
    }

    fn delays(&self) -> Option<&dyn Delays<S::Mode>> {
        self.inner.delays().map(|_| self as &dyn Delays<S::Mode>)
    }

    fn events(&self) -> Option<&dyn Events<S::Mode>> {
        Some(self)
    }

    fn outputs(&self) -> usize {
        self.inner.outputs()
    }

    fn output(&self, at: &Point<'_, S::Mode>, dy: &[f64], out: &mut [f64]) {
        self.inner.output(&self.inner_point(at), &dy[..self.inner.dim()], out);
    }

    fn scale(&self, j: usize) -> f64 {
        let n = self.inner.dim();
        if j < n {
            self.inner.scale(j)
        } else if j == n {
            1.0
        } else {
            ldexp(1.0, -2 * SHIFT)
        }
    }
}

impl<S: ErrorSignal> Delays<S::Mode> for WithIntegrals<S> {
    fn inputs(&self) -> &[Delay] {
        self.inner.delays().map_or(&[], |d| d.inputs())
    }

    fn signals(&self) -> usize {
        self.inner.delays().map_or(0, |d| d.signals())
    }

    fn record(&self, at: &Point<'_, S::Mode>, out: &mut [f64]) {
        if let Some(d) = self.inner.delays() {
            d.record(&self.inner_point(at), out);
        }
    }

    fn terms(&self, at: &Point<'_, S::Mode>, out: &mut [f64]) {
        if let Some(d) = self.inner.delays() {
            d.terms(&self.inner_point(at), out);
        }
    }

    fn constant(&self, signal: usize, mode: &S::Mode) -> bool {
        self.inner.delays().is_some_and(|d| d.constant(signal, mode))
    }

    fn passes(&self, delay: usize, signal: usize) -> bool {
        self.inner.delays().is_some_and(|d| d.passes(delay, signal))
    }
}

impl<S: ErrorSignal> Events<S::Mode> for WithIntegrals<S> {
    fn guards(&self) -> usize {
        self.own_guard() + 1
    }

    fn guard(&self, at: &Point<'_, S::Mode>, out: &mut [f64]) {
        let at = self.inner_point(at);
        let (inner, own) = out.split_at_mut(self.own_guard());
        if let Some(e) = self.inner.events() {
            e.guard(&at, inner);
        }
        own[0] = self.inner.error(&at);
    }

    fn guard_fifth(&self, guard: usize, t0: f64, t1: f64, mode: &S::Mode) -> f64 {
        match self.inner.events().filter(|e| guard < e.guards()) {
            Some(e) => e.guard_fifth(guard, t0, t1, mode),
            None => self.inner.error_fifth(t0, t1, mode),
        }
    }

    fn noise(&self, guard: usize, probe: &Probe<'_, S::Mode>) -> f64 {
        let (start, end) = (self.inner_point(&probe.start), self.inner_point(&probe.end));
        let probe = Probe { start, end, ..*probe };
        match self.inner.events().filter(|e| guard < e.guards()) {
            Some(e) => e.noise(guard, &probe),
            None => self.inner.error_noise(&probe),
        }
    }

    fn surfaces(&self, mode: &S::Mode, out: &mut Vec<Surface>) {
        if let Some(e) = self.inner.events() {
            e.surfaces(mode, out);
        }
        let guard = self.own_guard();
        out.push(Surface { id: Self::ZERO, guard, level: 0.0, direction: Direction::Cut });
    }
}
