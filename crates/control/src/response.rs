//! Значения каналов в jω (М-B-050, М-B-051, М-B-052).
//!
//! Основной режим считает по звеньям: у каждого слагаемого свой точный
//! множитель e^(−jωτ). Совместимость 1.1 считает по многочленам с дробью Паде.
//! Конечный код точки (ноль, полюс, предел) ставит частотный расчёт
//! (`e_freq.md`, раздел 8): здесь — только предварительные признаки.

use tay4_core::poly::{JwPoly, Scaled, ScaledSum};
use tay4_core::tf::{Trust, delay_factor};
use tay4_core::{Bounded, Complex, Dd, Error, Result, Tf};

use crate::linear::{Channel, Opening};
use crate::scheme::{BlockOrder, Position};

/// Запаздывание слагаемого: точное τ, множитель e^(−jωτ) и его достоверность.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Factor {
    /// Точная сумма τ слагаемого.
    tau: Dd,
    e: Scaled,
    trust: Trust,
}

impl Factor {
    const NONE: Self = Self { tau: Dd::ZERO, e: Scaled::ZERO, trust: Trust::Reliable };

    fn delay(omega: f64, tau: f64) -> Result<Self> {
        if tau == 0.0 {
            return Ok(Self::NONE);
        }
        let (e, trust) = delay_factor(omega, tau)?;
        Ok(Self { tau: tau.into(), e: Scaled::new(e.into(), 0)?, trust })
    }

    fn and(self, b: Self) -> Result<Self> {
        if self.tau.is_zero() {
            return Ok(b);
        }
        if b.tau.is_zero() {
            return Ok(self);
        }
        Ok(Self {
            // два f64 складываются точно
            tau: self.tau + b.tau,
            e: self.e.mul(&b.e)?,
            trust: self.trust.max(b.trust),
        })
    }

    fn apply(self, z: Scaled) -> Result<Scaled> {
        if self.tau.is_zero() { Ok(z) } else { z.mul(&self.e) }
    }
}

/// Слагаемое канала без множителя запаздывания.
type Term = (Scaled, Factor);

/// Сумма слагаемых без общего запаздывания и её достоверность.
struct Sum {
    sum: ScaledSum,
    /// Запаздывание, общее для всех ненулевых слагаемых.
    common: Factor,
    phase: Trust,
    modulus: Trust,
}

/// Сумма нескольких слагаемых. Общее для всех ненулевых запаздывание выносится
/// множителем: тогда модуль от фазы не зависит. М-B-051, «Достоверность модуля».
fn sum(terms: &[Term]) -> Result<Sum> {
    let present = || terms.iter().filter(|(z, _)| !z.is_zero());
    let trust = present().map(|(_, f)| f.trust).max().unwrap_or(Trust::Reliable);
    let common = present().next().map_or(Factor::NONE, |t| t.1);
    let mut acc = ScaledSum::from(Scaled::ZERO);
    if present().all(|(_, f)| f.tau == common.tau) {
        for (z, _) in present() {
            acc = acc.add(&(*z).into())?;
        }
        let modulus = if trust == Trust::Undefined { trust } else { Trust::Reliable };
        return Ok(Sum { sum: acc, common, phase: trust, modulus });
    }
    for (z, f) in present() {
        acc = acc.add(&f.apply(*z)?.into())?;
    }
    Ok(Sum { sum: acc, common: Factor::NONE, phase: trust, modulus: trust })
}

/// Значение канала в одной точке jω:
/// `num`·e^(−jω·`num_delay`) / (`den`·e^(−jω·`den_delay`)). М-B-051.
///
/// Общее запаздывание вынесено: `num` и `den` его не содержат. Частотный расчёт
/// ведёт фазу дроби отдельно и вычитает ωτ точно (М-E-006). Запаздывания,
/// разные у слагаемых, вынести нельзя: они остаются внутри `num` и `den`, а
/// общее τ тогда — ноль.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelPoint {
    /// Числитель без общего запаздывания.
    pub num: Scaled,
    /// Знаменатель без общего запаздывания.
    pub den: Scaled,
    /// Общее запаздывание слагаемых числителя, с. Точная сумма τ звеньев; ноль,
    /// если общего нет.
    pub num_delay: Dd,
    /// То же у знаменателя.
    pub den_delay: Dd,
    /// Числитель неотличим от нуля: ноль в этой точке, а не тождество.
    pub num_is_zero: bool,
    /// Знаменатель неотличим от нуля — предварительный код 1. Конечный код
    /// ставит частотный расчёт после сокращения кратностей (М-E-001).
    pub den_is_zero: bool,
    /// Достоверность фазы значения вместе с общими запаздываниями.
    pub phase: Trust,
    /// Достоверность модуля. Она же — достоверность фазы дроби `num`/`den` без
    /// общих запаздываний.
    pub modulus: Trust,
    num_factor: Factor,
    den_factor: Factor,
}

impl ChannelPoint {
    fn new(num: &[Term], den: &[Term]) -> Result<Self> {
        let (n, d) = (sum(num)?, sum(den)?);
        Ok(Self {
            num: *n.sum.value(),
            den: *d.sum.value(),
            num_delay: n.common.tau,
            den_delay: d.common.tau,
            num_is_zero: n.sum.is_negligible(),
            den_is_zero: d.sum.is_negligible(),
            phase: n.phase.max(d.phase),
            modulus: n.modulus.max(d.modulus),
            num_factor: n.common,
            den_factor: d.common,
        })
    }

    /// Значение дроби вместе с общими запаздываниями. `None` — знаменатель
    /// неотличим от нуля или значение не определено (переполнение ωτ). Нулевой
    /// числитель даёт точный ноль.
    ///
    /// # Errors
    /// [`Error::RangeHigh`], [`Error::RangeLow`] — порядок вне предела
    /// [`Scaled`].
    pub fn value(&self) -> Result<Option<Scaled>> {
        if self.den_is_zero || self.modulus == Trust::Undefined {
            return Ok(None);
        }
        if self.num_is_zero {
            return Ok(Some(Scaled::ZERO));
        }
        self.num_factor.apply(self.num)?.div(&self.den_factor.apply(self.den)?).map(Some)
    }
}

/// Слагаемые T₀, T_G, T_H, T_f в одной точке jω: по ним без повторного счёта
/// получается любой канал. М-B-051.
#[derive(Clone, Copy, Debug)]
pub struct JwTerms {
    t0: Scaled,
    tg: Term,
    th: Term,
    tf: Term,
    /// n_W·d_R·d_G·d_H·e_W — числитель y/v в схеме «R» (М-B-041).
    tv: Term,
}

impl JwTerms {
    fn closed_loop(&self) -> [Term; 3] {
        [(self.t0, Factor::NONE), self.tg, self.th]
    }

    /// Значение канала. М-B-051.
    ///
    /// # Errors
    /// [`Error::RangeHigh`], [`Error::RangeLow`] — порядок вне предела.
    pub fn channel(&self, channel: Channel) -> Result<ChannelPoint> {
        let t0 = (self.t0, Factor::NONE);
        match channel {
            Channel::Open(Opening::H) => ChannelPoint::new(&[self.th], &[t0, self.tg]),
            Channel::Open(Opening::X) => ChannelPoint::new(&[self.th, self.tg], &[t0]),
            Channel::Closed => ChannelPoint::new(&[self.tf], &self.closed_loop()),
        }
    }

    /// Передаточная функция от входа к y; `None` — позиция не вход. М-B-041.
    ///
    /// # Errors
    /// Как у [`JwTerms::channel`].
    pub fn from_input(&self, input: Position, order: BlockOrder) -> Result<Option<ChannelPoint>> {
        let den = self.closed_loop();
        let minus = Scaled::new(Complex::new(-1.0, 0.0).into(), 0)?;
        match (input, order) {
            (Position::InF, _) | (Position::InV, BlockOrder::NR) => {
                ChannelPoint::new(&[self.tf], &den)
            }
            (Position::InG, _) => ChannelPoint::new(&[(self.t0, Factor::NONE), self.tg], &den),
            (Position::InZ, _) => ChannelPoint::new(&[(self.th.0.mul(&minus)?, self.th.1)], &den),
            (Position::InV, BlockOrder::RN) => ChannelPoint::new(&[self.tv], &den),
            _ => return Ok(None),
        }
        .map(Some)
    }
}

/// Многочлены, подготовленные для счёта на многих частотах.
#[derive(Clone, Debug)]
enum Source {
    /// n и d звеньев W, R, H, G и запаздывания W, H, G.
    Links { polys: Box<[(JwPoly, JwPoly); 4]>, taus: [f64; 3] },
    /// P₀, P_G, P_H, P_f и четыре множителя числителя y/v схемы «R».
    Pade { parts: Box<[JwPoly; 4]>, from_v: Box<[JwPoly; 4]> },
}

/// Частотная характеристика системы. М-B-050…М-B-052.
#[derive(Clone, Debug)]
pub struct Response {
    source: Source,
}

fn product(factors: [&Scaled; 4]) -> Result<Scaled> {
    let [a, b, c, d] = factors;
    a.mul(b)?.mul(c)?.mul(d)
}

impl Response {
    pub(crate) fn exact(links: &[Tf; 4]) -> Self {
        let pair = |l: &Tf| (JwPoly::from(l.num()), JwPoly::from(l.den()));
        let [w, r, h, g] = links;
        Self {
            source: Source::Links {
                polys: Box::new([pair(w), pair(r), pair(h), pair(g)]),
                taus: [w.delay(), h.delay(), g.delay()],
            },
        }
    }

    pub(crate) fn pade(parts: [&Bounded; 4], from_v: [&Bounded; 4]) -> Self {
        let jw = |p: &Bounded| JwPoly::from(p.poly());
        Self {
            source: Source::Pade {
                parts: Box::new(parts.map(jw)),
                from_v: Box::new(from_v.map(jw)),
            },
        }
    }

    /// Слагаемые каналов в точке jω, ω > 0. М-B-050, М-B-051.
    ///
    /// # Errors
    /// [`Error::NotFinite`]; [`Error::OutOfDomain`] — ω ≤ 0;
    /// [`Error::RangeHigh`], [`Error::RangeLow`] — порядок вне предела.
    pub fn at(&self, omega: f64) -> Result<JwTerms> {
        if !omega.is_finite() {
            return Err(Error::NotFinite);
        }
        if omega <= 0.0 {
            return Err(Error::OutOfDomain);
        }
        match &self.source {
            Source::Links { polys, taus } => {
                let [w, r, h, g] = &**polys;
                let at = |(n, d): &(JwPoly, JwPoly)| Ok::<_, Error>((n.at(omega)?, d.at(omega)?));
                let ((nw, dw), (nr, dr)) = (at(w)?, at(r)?);
                let ((nh, dh), (ng, dg)) = (at(h)?, at(g)?);
                let [ew, eh, eg] = [
                    Factor::delay(omega, taus[0])?,
                    Factor::delay(omega, taus[1])?,
                    Factor::delay(omega, taus[2])?,
                ];
                Ok(JwTerms {
                    t0: product([&dh, &dw, &dr, &dg])?,
                    tg: (product([&dh, &dw, &nr, &ng])?, eg),
                    th: (product([&dg, &nr, &nw, &nh])?, ew.and(eh)?),
                    tf: (product([&dg, &nr, &nw, &dh])?, ew),
                    tv: (product([&nw, &dr, &dg, &dh])?, ew),
                })
            }
            Source::Pade { parts, from_v } => {
                let [p0, pg, ph, pf] = &**parts;
                let [a, b, c, d] = &**from_v;
                let term = |p: &JwPoly| Ok::<_, Error>((p.at(omega)?, Factor::NONE));
                let tv = product([&a.at(omega)?, &b.at(omega)?, &c.at(omega)?, &d.at(omega)?])?;
                Ok(JwTerms {
                    t0: p0.at(omega)?,
                    tg: term(pg)?,
                    th: term(ph)?,
                    tf: term(pf)?,
                    tv: (tv, Factor::NONE),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests;
