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

    fn exact_channel(&self, channel: Channel) -> tay4_core::Result<FreqChannel> {
        let [w, r, h, g] = self.links();
        let n = |x: &Tf| x.num().clone();
        let d = |x: &Tf| x.den().clone();
        let delay = |x: &Tf| Dd::from(x.delay());
        let term = |factors: [Poly<Dd>; 4], tau: Dd| {
            Term::new(factors.into_iter().map(Bounded::from).collect(), tau)
        };
        // М-B-051; сумма двух f64 в double-double точна
        let t0 = term([d(h), d(w), d(r), d(g)], Dd::ZERO)?;
        let tg = term([d(h), d(w), n(r), n(g)], delay(g))?;
        let th = term([d(g), n(r), n(w), n(h)], delay(w) + delay(h))?;
        match channel {
            Channel::Open(Opening::H) => FreqChannel::new(&[th], &[t0, tg]),
            Channel::Open(Opening::X) => FreqChannel::new(&[th, tg], &[t0]),
            Channel::Closed => {
                let tf = term([d(g), n(r), n(w), d(h)], delay(w))?;
                FreqChannel::new(&[tf], &[t0, tg, th])
            }
        }
    }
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
