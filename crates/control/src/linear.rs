//! Сборка «многочлены»: характеристический многочлен D, Wраз и Φ
//! (М-B-030…М-B-041, М-B-060, М-B-061).

mod family;

use std::borrow::Cow;

use tay4_core::pade::PadeOrder;
use tay4_core::poly::{Reduced, reduce_ratio};
use tay4_core::{Bounded, Dd, Poly, Tf};

pub use family::CharacteristicFamily;

use crate::error::{BuildError, LoopReason, Result};
use crate::link::{Links, Substitution, direct_loop, is_degenerate, system_order};
use crate::response::Response;
use crate::scheme::{BlockOrder, Position};
use crate::variant::{LetterValues, Variant};

/// Точка размыкания. FR-SCH-003.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Opening {
    /// Выход блока H: W_h = HRW/(1 + RG).
    #[default]
    H,
    /// Выход первого блока прямой цепи: W_x = (HW + G)R.
    X,
}

/// Канал частотных расчётов. М-E-001.
///
/// Перечисление открытое: каналы чувствительности S и T добавит 5.8.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Channel {
    /// Разомкнутая система Wраз.
    Open(Opening),
    /// Замкнутая система Φ от f к y.
    Closed,
}

impl Channel {
    /// Все каналы: h, x, Φ.
    pub const ALL: [Self; 3] = [Self::Open(Opening::H), Self::Open(Opening::X), Self::Closed];
}

/// Числитель и знаменатель канала действительных степеней, без общего
/// множителя p. М-B-060, М-B-061.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelFraction {
    /// Числитель.
    pub num: Bounded,
    /// Знаменатель.
    pub den: Bounded,
    /// Сколько раз сокращён множитель p.
    pub cancelled: usize,
}

/// Линейная система: четыре многочлена сборки и D. `b_scheme.md`, раздел 3.
///
/// Все многочлены — формальной степени N_c, с ведущими нулями, в double-double
/// и с мажорантой (М-B-040). Запаздывание в них заменено дробью Паде.
#[derive(Clone, Debug, PartialEq)]
pub struct LinearModel {
    links: [Tf; 4],
    direct: [Dd; 4],
    with_pade: [(Bounded, Bounded); 4],
    pade: PadeOrder,
    k_loop: Dd,
    p0: Bounded,
    pg: Bounded,
    ph: Bounded,
    pf: Bounded,
    d: Bounded,
}

/// Наименьшее число, которое умножение на 1 пропускает без отказа: 2⁻⁹⁶⁹
/// (М-B-040, п. 4).
const MIN_PRODUCT: f64 = f64::from_bits((1023 - 969) << 52);

/// Многочлен — ровно единица?
fn is_one(b: &Bounded) -> bool {
    b.degree() == 0 && b.poly().coeffs()[0] == Dd::ONE && b.majorant()[0] == 1.0
}

/// Умножение на 1 вернёт те же биты и не даст отказа диапазона? У минус-нуля
/// произведение — плюс ноль, у слишком малого числа — MSG-042.
fn unit_keeps(b: &Bounded) -> bool {
    let plus_zero = |x: f64| x.to_bits() == 0;
    let value = |x: &Dd| {
        let hi = if x.is_zero() { plus_zero(x.hi()) } else { x.hi().abs() >= MIN_PRODUCT };
        hi && (x.lo() != 0.0 || plus_zero(x.lo()))
    };
    let bound = |&m: &f64| plus_zero(m) || m >= MIN_PRODUCT;
    b.poly().coeffs().iter().all(value) && b.majorant().iter().all(bound)
}

/// Произведение; множитель 1 пропускается, если это ничего не меняет.
fn times<'a>(a: Cow<'a, Bounded>, b: &'a Bounded) -> Result<Cow<'a, Bounded>> {
    if is_one(b) && unit_keeps(&a) {
        return Ok(a);
    }
    if is_one(&a) && unit_keeps(b) {
        return Ok(Cow::Borrowed(b));
    }
    a.mul(b).map(Cow::Owned).map_err(BuildError::assembly)
}

/// Произведение множителей слева направо: порядок задаёт биты (М-B-035).
fn assemble<'a>(factors: &[&'a Bounded]) -> Result<Cow<'a, Bounded>> {
    let mut it = factors.iter();
    let first = it.next().map_or_else(|| Cow::Owned(Poly::one().into()), |&f| Cow::Borrowed(f));
    it.try_fold(first, |acc, &f| times(acc, f))
}

fn add(a: &Bounded, b: &Bounded) -> Result<Bounded> {
    a.add(b).map_err(BuildError::assembly)
}

impl LinearModel {
    /// Сборка системы из выбранных звеньев варианта. Порядок проверок и отказов
    /// — `b_scheme.md`, раздел 4; порядок блоков R и N не важен.
    ///
    /// Буквы C и D в линейной сборке — нули (М-B-014, ОВ-А-8).
    ///
    /// # Errors
    /// MSG-007…MSG-012, MSG-042.
    pub fn build(variant: &Variant, letters: &LetterValues, pade: PadeOrder) -> Result<Self> {
        let links = Links::build(variant, letters, Substitution::Linear, Some(pade))?.finish()?;
        let substitute = |i: usize| links[i].with_pade(pade).map_err(BuildError::assembly);
        let with_pade = [substitute(0)?, substitute(1)?, substitute(2)?, substitute(3)?];
        system_order([0, 1, 2, 3].map(|i: usize| with_pade[i].1.degree()))?;
        let (direct, k_loop) = direct_loop(variant, links.each_ref())?;

        let [(nw, dw), (nr, dr), (nh, dh), (ng, dg)] = &with_pade;
        let p0 = assemble(&[dr, dw, dh, dg])?.into_owned();
        let pg = assemble(&[nr, ng, dh, dw])?.into_owned();
        // начало у P_H и P_f общее: n_R·n_W
        let forward = assemble(&[nr, nw])?;
        let ph = assemble(&[&*forward, nh, dg])?.into_owned();
        let pf = assemble(&[&*forward, dg, dh])?.into_owned();
        let d = add(&add(&p0, &pg)?, &ph)?;
        // При 1 + K = 0 D нужен только для причины отказа (М-B-034). Вторая
        // проверка — защита: D₀ = d₀(1 + K).
        if d.is_zero() {
            return Err(BuildError::DirectLoop(LoopReason::ZeroCharacteristic));
        }
        if is_degenerate(k_loop) {
            return Err(BuildError::DirectLoop(LoopReason::DegenerateLoop));
        }
        Ok(Self { links, direct, with_pade, pade, k_loop, p0, pg, ph, pf, d })
    }

    /// Порядок системы N_c вместе с дробями Паде. М-B-032.
    #[must_use]
    pub fn order(&self) -> usize {
        self.d.degree()
    }

    /// Порядок дроби Паде, с которым собрана система.
    #[must_use]
    pub fn pade(&self) -> PadeOrder {
        self.pade
    }

    /// Звенья W, R, H, G без Паде.
    #[must_use]
    pub fn links(&self) -> &[Tf; 4] {
        &self.links
    }

    /// Прямые коэффициенты K∞ звеньев W, R, H, G; у W — ноль. М-B-033.
    #[must_use]
    pub fn direct(&self) -> &[Dd; 4] {
        &self.direct
    }

    /// Прямой коэффициент петли K = K∞_R·K∞_G. М-B-034.
    #[must_use]
    pub fn loop_gain(&self) -> Dd {
        self.k_loop
    }

    /// Характеристический многочлен D = P₀ + P_G + P_H. М-B-036.
    #[must_use]
    pub fn characteristic(&self) -> &Bounded {
        &self.d
    }

    /// Многочлены P₀, P_G, P_H, P_f. М-B-035.
    #[must_use]
    pub fn parts(&self) -> [&Bounded; 4] {
        [&self.p0, &self.pg, &self.ph, &self.pf]
    }

    /// Числитель и знаменатель канала степени N_c, без сокращений.
    /// М-B-037, М-B-038, М-B-039.
    ///
    /// # Errors
    /// MSG-042.
    pub fn channel(&self, channel: Channel) -> Result<(Bounded, Bounded)> {
        Ok(match channel {
            Channel::Open(Opening::H) => (self.ph.clone(), add(&self.p0, &self.pg)?),
            Channel::Open(Opening::X) => (add(&self.ph, &self.pg)?, self.p0.clone()),
            Channel::Closed => (self.pf.clone(), self.d.clone()),
        })
    }

    /// Канал после отбрасывания нулевых старших коэффициентов и общего
    /// множителя p. Исходные многочлены не меняются. М-B-060, М-B-061.
    ///
    /// # Errors
    /// MSG-013 — числитель канала тождественно нулевой; MSG-011 — нулевой
    /// знаменатель; MSG-042.
    pub fn reduced(&self, channel: Channel) -> Result<ChannelFraction> {
        let (num, den) = self.channel(channel)?;
        match reduce_ratio(&num.reduce_degree(), &den.reduce_degree()) {
            Reduced::Ratio { num, den, cancelled } => Ok(ChannelFraction { num, den, cancelled }),
            Reduced::ZeroNumerator => Err(BuildError::ZeroNumerator(channel)),
            // М-B-060, п. 6: D здесь не ноль, это проверила сборка
            Reduced::ZeroDenominator => Err(BuildError::DirectLoop(LoopReason::DegenerateLoop)),
        }
    }

    /// Числитель передаточной функции от входа к y; знаменатель — D. М-B-041.
    ///
    /// `None` — позиция не вход схемы.
    ///
    /// # Errors
    /// MSG-042.
    pub fn from_input(&self, input: Position, order: BlockOrder) -> Result<Option<Bounded>> {
        let [(nw, _), (_, dr), (_, dh), (_, dg)] = &self.with_pade;
        Ok(match (input, order) {
            (Position::InF, _) | (Position::InV, BlockOrder::NR) => Some(self.pf.clone()),
            (Position::InG, _) => Some(add(&self.p0, &self.pg)?),
            (Position::InZ, _) => Some(self.ph.neg()),
            (Position::InV, BlockOrder::RN) => Some(assemble(&[nw, dr, dg, dh])?.into_owned()),
            _ => None,
        })
    }

    /// Значения в jω с точным запаздыванием — основной режим. М-B-050…052.
    #[must_use]
    pub fn response(&self) -> Response {
        Response::exact(&self.links)
    }

    /// Значения в jω по многочленам с Паде — совместимость 1.1. М-B-052.
    #[must_use]
    pub fn response_pade(&self) -> Response {
        let [(nw, _), (_, dr), (_, dh), (_, dg)] = &self.with_pade;
        Response::pade(self.parts(), [nw, dr, dg, dh])
    }
}

#[cfg(test)]
mod tests;
