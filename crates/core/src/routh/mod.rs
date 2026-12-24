//! Устойчивость по многочлену: Раус, Гурвиц, сетка, D-разбиение
//! (`d_routh.md`, М-D-001…013; `k2_analysis.md`, М-K-060…063).
//!
//! На входе — многочлен с мажорантой ([`Bounded`]); о звеньях и буквах модуль
//! не знает. Порядок счёта:
//! - нули и степень (М-D-003), один раз округлить до f64;
//! - быстрая таблица в double-double с бегущей оценкой ошибки (М-D-004…007);
//! - если хоть одна величина сомнительна — точный пересчёт тех же f64 в целых
//!   числах (М-D-008). Пробная таблица в ответ не входит.
//!
//! Поэтому пара «правые, осевые» всегда точна для округлённых коэффициентов.

mod cell;
mod exact;
mod hurwitz;
mod partition;
mod sweep;
mod table;

pub use cell::{AxisProximity, Cell, Proximity, RootGroup, axis_proximity};
pub use exact::routh_exact;
pub use hurwitz::{Agreement, Hurwitz, Minor, cross_check, hurwitz, hurwitz_exact};
pub use partition::{
    EtaNode, NodeKind, Partition1, Partition2, Segment, partition_1d, partition_1d_in_portions,
    partition_2d, partition_2d_in_rows,
};
pub(crate) use sweep::map_ordered;
pub use sweep::{Degeneracy, NodePoly, NodeResult, RouthTable, routh_table, routh_table_in_rows};

use crate::cancel::Cancel;
use crate::error::{Error, Result};
use crate::math::{LOG10_2, exponent, ldexp, log10};
use crate::poly::{Bounded, Poly, RBig};

/// Число корней справа и на границе. М-D-009.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RootCount {
    /// R₊ — корни в открытой правой полуплоскости, с кратностями.
    pub right: usize,
    /// R₀ — корни на мнимой оси и в нуле, с кратностями.
    pub axis: usize,
}

/// Почему понадобился точный пересчёт. М-D-004…007.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cause {
    /// Вся строка нулевая (М-D-006).
    ZeroRow,
    /// Нулевой первый элемент ненулевой строки (М-D-007).
    ZeroPivot,
    /// Элемент мал относительно слагаемых или своей ошибки (М-D-005).
    SmallElement,
    /// Потеря младших разрядов внизу диапазона (М-D-004, М-D-005).
    Range,
}

/// Запрос точного пересчёта: первая строка таблицы, где он возник.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Recheck {
    /// Номер строки i, она отвечает степени n − i. У масштаба М-D-004 — 0.
    pub row: usize,
    /// Причина.
    pub cause: Cause,
}

/// Результат Рауса. М-D-009.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Routh {
    /// Пара (R₊, R₀), точная для коэффициентов, округлённых до f64.
    pub count: RootCount,
    /// Действительная степень D.
    pub degree: usize,
    /// Нулевые корни; они уже входят в `count.axis`.
    pub zero_roots: usize,
    /// «Приближённо»: быстрая таблица попросила точный пересчёт. На число и
    /// звёздочку признак сам по себе не влияет.
    pub recheck: Option<Recheck>,
}

/// Состояние устойчивости. М-D-011.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stability {
    /// Правых корней и корней на оси нет.
    Stable,
    /// Правых нет, на оси есть.
    Boundary,
    /// Есть правые корни; поле — их число.
    Unstable(usize),
}

impl RootCount {
    /// Состояние устойчивости. М-D-011.
    #[must_use]
    pub const fn stability(self) -> Stability {
        match (self.right, self.axis) {
            (0, 0) => Stability::Stable,
            (0, _) => Stability::Boundary,
            (n, _) => Stability::Unstable(n),
        }
    }
}

impl Routh {
    /// R₋ — корни в открытой левой полуплоскости. М-D-009.
    #[must_use]
    pub const fn left(&self) -> usize {
        self.degree - self.count.right - self.count.axis
    }

    /// Состояние устойчивости. М-D-011.
    #[must_use]
    pub const fn stability(&self) -> Stability {
        self.count.stability()
    }
}

/// Многочлен без краевых нулей и число снятых нулевых корней. М-D-003.
struct Stripped {
    /// a₀…aₙ, a₀ ≠ 0, aₙ ≠ 0.
    a: Vec<f64>,
    zero_roots: usize,
}

/// М-D-003: нули по мажоранте, степень, нулевые корни, округление до f64.
fn strip(d: &Bounded) -> Result<Stripped> {
    let clean = d.flush_noise();
    // Старшее слово double-double и есть ближайшее f64: ненулевой коэффициент
    // при этом не теряется, а бесконечности Poly не хранит.
    let c: Vec<f64> = clean.poly().coeffs().iter().map(|x| x.to_f64()).collect();
    let (first, last) = ends(&c).ok_or(Error::ZeroPolynomial)?;
    Ok(Stripped { a: c[first..=last].to_vec(), zero_roots: c.len() - 1 - last })
}

/// Индексы первого и последнего ненулевых чисел.
fn ends(c: &[f64]) -> Option<(usize, usize)> {
    let nonzero = |x: &f64| *x != 0.0;
    c.iter().position(nonzero).zip(c.iter().rposition(nonzero))
}

/// log₂|x| ненулевого числа: порядок и логарифм мантиссы отдельно.
fn log2_parts(x: f64) -> (i32, f64) {
    let e = exponent(x).unwrap_or(0);
    // Сдвиг до 1074 двумя шагами точен и для субнормальных чисел.
    (e, log10(ldexp(x.abs(), -e)) / LOG10_2)
}

/// Показатель e подстановки p = 2^e·q по крайним коэффициентам и расстоянию
/// между ними, не меньше 1. М-D-004.
fn scale_exponent(first: f64, last: f64, distance: usize) -> i32 {
    let ((e0, m0), (en, mn)) = (log2_parts(first), log2_parts(last));
    let e = (f64::from(en - e0) + (mn - m0)) / distance as f64;
    // |e| ≤ 2099: крайние порядки f64
    e.round_ties_even() as i32
}

/// Число корней справа и на границе. М-D-003…009.
///
/// Ответ точен для коэффициентов, округлённых до f64 (М-D-003, шаг 5). Точный
/// пересчёт опрашивает отмену у каждого элемента строки или остатка; счёт без
/// отмены — `&()`.
///
/// # Errors
/// [`Error::ZeroPolynomial`] — D ≡ 0; [`Error::Cancelled`] — отмена;
/// [`Error::RootCountInvariant`] — ошибка реализации, на исправном ядре не
/// возникает.
pub fn routh(d: &Bounded, cancel: &dyn Cancel) -> Result<Routh> {
    let Stripped { a, zero_roots } = strip(d)?;
    let (mut count, recheck) = match table::sign_changes(&a) {
        Ok(right) => (RootCount { right, axis: 0 }, None),
        Err(request) => (routh_exact(&Poly::<RBig>::from_f64(&a)?, cancel)?, Some(request)),
    };
    count.axis += zero_roots;
    Ok(Routh { count, degree: a.len() - 1 + zero_roots, zero_roots, recheck })
}

/// Опрос отмены внутри долгого счёта.
fn poll(cancel: &dyn Cancel) -> Result<()> {
    if cancel.is_cancelled() { Err(Error::Cancelled) } else { Ok(()) }
}

#[cfg(test)]
mod tests;
