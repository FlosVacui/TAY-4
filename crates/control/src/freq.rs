//! Каналы системы для частотных расчётов `tay4_core::freq` (М-E-001).
//!
//! Только состав слагаемых: сами кривые, фаза и частоты — в ядре, оно о схеме
//! не знает.

use tay4_core::freq::{Channel as FreqChannel, Term};
use tay4_core::poly::Poly;
use tay4_core::{Bounded, Dd, Error, Tf};

use crate::error::{BuildError, LoopReason, Result};
use crate::linear::{Channel, LinearModel, Opening};

impl LinearModel {
    /// Канал с точными запаздываниями — основной режим: слагаемые T₀, T_G,
    /// T_H, T_f из звеньев. График, фаза и таблица получают одну и ту же
    /// модель. М-E-001, М-E-003, М-B-051.
    ///
    /// # Errors
    /// MSG-013 — числитель канала тождественно нулевой; MSG-011 — нулевой
    /// знаменатель; MSG-042.
    pub fn frequency(&self, channel: Channel) -> Result<FreqChannel> {
        self.exact_channel(channel).map_err(|e| refusal(channel, e))
    }

    /// Канал по многочленам сборки с дробью Паде — совместимость 1.1.
    /// М-E-003, М-B-052.
    ///
    /// # Errors
    /// Как у [`LinearModel::frequency`].
    pub fn frequency_pade(&self, channel: Channel) -> Result<FreqChannel> {
        let f = self.reduced(channel)?;
        FreqChannel::from_ratio(&f.num, &f.den).map_err(|e| refusal(channel, e))
    }

    /// Функции чувствительности S = 1/(1 + W) и T = W/(1 + W) разомкнутой
    /// системы W в точке `open`, с точными запаздываниями. Знаменатель у обеих —
    /// характеристический, T₀ + T_G + T_H. М-K-072.
    ///
    /// # Errors
    /// Как у [`LinearModel::frequency`].
    pub fn sensitivity(&self, open: Opening) -> Result<[FreqChannel; 2]> {
        let refused = |e| refusal(Channel::Open(open), e);
        let [t0, tg, th] = self.loop_terms().map_err(refused)?;
        let all = [t0.clone(), tg.clone(), th.clone()];
        let (s, t) = match open {
            Opening::H => (vec![t0, tg], vec![th]),
            Opening::X => (vec![t0], vec![th, tg]),
        };
        let of = |num: &[Term]| FreqChannel::new(num, &all).map_err(refused);
        Ok([of(&s)?, of(&t)?])
    }

    /// То же по многочленам с дробью Паде — совместимость 1.1. М-K-072, М-B-052.
    ///
    /// # Errors
    /// Как у [`LinearModel::frequency_pade`].
    pub fn sensitivity_pade(&self, open: Opening) -> Result<[FreqChannel; 2]> {
        let channel = Channel::Open(open);
        let (num, den) = self.channel(channel)?;
        let d = self.characteristic();
        let of = |p: &Bounded| FreqChannel::from_ratio(p, d).map_err(|e| refusal(channel, e));
        Ok([of(&den)?, of(&num)?])
    }

    /// Слагаемые T₀, T_G и T_H. М-B-051; сумма двух f64 в double-double точна.
    fn loop_terms(&self) -> tay4_core::Result<[Term; 3]> {
        let [w, r, h, g] = self.links();
        let n = |x: &Tf| x.num().clone();
        let d = |x: &Tf| x.den().clone();
        let delay = |x: &Tf| Dd::from(x.delay());
        Ok([
            term([d(h), d(w), d(r), d(g)], Dd::ZERO)?,
            term([d(h), d(w), n(r), n(g)], delay(g))?,
            term([d(g), n(r), n(w), n(h)], delay(w) + delay(h))?,
        ])
    }

    fn exact_channel(&self, channel: Channel) -> tay4_core::Result<FreqChannel> {
        let [t0, tg, th] = self.loop_terms()?;
        match channel {
            Channel::Open(Opening::H) => FreqChannel::new(&[th], &[t0, tg]),
            Channel::Open(Opening::X) => FreqChannel::new(&[th, tg], &[t0]),
            Channel::Closed => {
                let [w, r, h, g] = self.links();
                let factors = [g.den(), r.num(), w.num(), h.den()].map(Clone::clone);
                let tf = term(factors, Dd::from(w.delay()))?;
                FreqChannel::new(&[tf], &[t0, tg, th])
            }
        }
    }
}

fn term(factors: [Poly<Dd>; 4], tau: Dd) -> tay4_core::Result<Term> {
    Term::new(factors.into_iter().map(Bounded::from).collect(), tau)
}

fn refusal(channel: Channel, e: Error) -> BuildError {
    match e {
        Error::ZeroChannel => BuildError::ZeroNumerator(channel),
        Error::DivisionByZero => BuildError::DirectLoop(LoopReason::DegenerateLoop),
        e => BuildError::assembly(e),
    }
}

#[cfg(test)]
mod tests;
