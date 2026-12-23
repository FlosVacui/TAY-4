//! Сокращение общих нулей на мнимой оси (М-E-001, `e_freq.md`, §7 п. 3 и §8).
//!
//! Общий множитель p² + ω₀² выносится, только если он виден по структуре: его
//! содержит сомножитель каждого слагаемого числителя и знаменателя. Близкие,
//! но разные полюс и ноль остаются.

use super::model::{Channel, Group, Side, multiplicity};
use super::phase::axis_zeros;
use crate::EPS_ZERO;
use crate::dd::Dd;
use crate::error::{Error, Result};
use crate::math::{exponent, ldexp};
use crate::poly::{Bounded, Poly};

/// Сокращает общие множители p² + ω₀² у числителя и знаменателя.
pub(super) fn common_axis_zeros(ch: &mut Channel) -> Result<()> {
    while let Some(omega) = find(ch)? {
        for side in [&mut ch.num, &mut ch.den] {
            let groups = side.groups.iter().map(|g| divide(g, omega)).collect::<Result<_>>()?;
            side.groups = groups;
            side.settle()?;
        }
    }
    Ok(())
}

fn groups(ch: &Channel) -> impl Iterator<Item = &Group> {
    ch.num.groups.iter().chain(&ch.den.groups)
}

/// Общий нуль всех слагаемых. Кандидаты даёт слагаемое с наименьшей степенью.
fn find(ch: &Channel) -> Result<Option<Dd>> {
    let heavy =
        |g: &Group| -> usize { g.factors.iter().map(Bounded::degree).filter(|&d| d >= 2).sum() };
    let Some(g) = groups(ch).min_by_key(|g| heavy(g)) else { return Ok(None) };
    if heavy(g) == 0 {
        return Ok(None);
    }
    for f in &g.factors {
        for omega in factor_zeros(f)? {
            if groups(ch).all(|g| g.factors.iter().any(|f| vanishes(f, omega))) {
                return Ok(Some(omega));
            }
        }
    }
    Ok(None)
}

/// √a в double-double: шаг Ньютона от корня f64.
fn sqrt(a: Dd) -> Dd {
    let x = Dd::from(a.to_f64().sqrt());
    x + (a - x * x) / (x + x)
}

/// Нули многочлена на положительной мнимой полуоси.
fn factor_zeros(f: &Bounded) -> Result<Vec<Dd>> {
    let a = f.poly().coeffs();
    let square = match *a {
        // a₀p² + a₁p + a₂; нуль на оси — только при a₁ = 0
        [a0, a1, a2] if a1.is_zero() => a2.checked_div(a0),
        [_, _, _] => return Ok(Vec::new()),
        // a₁ − a₃ω² = 0 и a₀ − a₂ω² = 0 вместе
        [a0, _, a2, _] => a2.checked_div(a0),
        _ if a.len() < 3 => return Ok(Vec::new()),
        _ => return axis_zeros(f),
    };
    // частное вне диапазона: такой частоты всё равно нет
    let Ok(square) = square else { return Ok(Vec::new()) };
    if square.to_f64() <= 0.0 {
        return Ok(Vec::new());
    }
    let omega = sqrt(square);
    Ok(if vanishes(f, omega) { vec![omega] } else { Vec::new() })
}

/// У многочлена есть нуль в точке jω с точностью до округления параметров.
fn vanishes(f: &Bounded, omega: Dd) -> bool {
    if f.degree() < 2 {
        return false;
    }
    let side = Side::single(f);
    let s = exponent(omega.to_f64()).unwrap_or(0);
    let r = side.local(omega, s, f.degree() + 1);
    let w = ldexp(omega.to_f64(), -s);
    multiplicity(&r, w * EPS_ZERO, ldexp(w, -20)).is_some()
}

/// Слагаемое без множителя p² + ω²; один сомножитель делится.
fn divide(g: &Group, omega: Dd) -> Result<Group> {
    let square = omega.checked_mul(omega)?;
    let i = g.factors.iter().position(|f| vanishes(f, omega)).ok_or(Error::OutOfDomain)?;
    let mut factors = g.factors.clone();
    // остаток деления мал: это проверил `vanishes`
    let a = factors[i].poly().coeffs();
    let m = factors[i].majorant();
    let n = a.len() - 2;
    let (mut q, mut mq) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for k in 0..n {
        let back = if k >= 2 { square.checked_mul(q[k - 2])? } else { Dd::ZERO };
        let v: Dd = a[k] - back;
        q.push(v);
        // мажоранта частного: шум исходного коэффициента в той же доле
        let ratio = if a[k].is_zero() { 1.0 } else { m[k] / a[k].abs().to_f64() };
        mq.push(v.abs().to_f64() * ratio.max(1.0));
    }
    // нуль исходного коэффициента при делении становится шумом
    for (k, v) in q.iter_mut().enumerate() {
        let size =
            a[k].abs().to_f64() + if k >= 2 { square.to_f64() * mq[k - 2].abs() } else { 0.0 };
        if v.abs().to_f64() <= EPS_ZERO * size {
            *v = Dd::ZERO;
            mq[k] = 0.0;
        }
    }
    factors[i] = Bounded::new(Poly::new(q)?, Poly::new(mq)?)?;
    Ok(g.with_factors(factors))
}
