//! Точный счёт корней в целых числах (М-D-008): таблица Рауса, а для особых
//! строк — цепочка Штурма для b(jx).

use dashu_base::{Gcd, Signed};
use dashu_int::{IBig, UBig};

use super::{RootCount, poll};
use crate::cancel::Cancel;
use crate::error::{Error, Result};
use crate::poly::{Coeff, Poly, RBig};

/// Делит на положительный НОД коэффициентов и возвращает его; нули
/// допускаются, у нулевого списка НОД — 0. НОД — самая долгая часть точного
/// счёта.
fn primitive(c: &mut [IBig], cancel: &dyn Cancel) -> Result<IBig> {
    let mut g = IBig::ZERO;
    for x in c.iter().filter(|x| !x.is_zero()) {
        poll(cancel)?;
        g = (&g).gcd(x).into();
        if g.is_one() {
            return Ok(g);
        }
    }
    if !g.is_zero() {
        for x in c.iter_mut() {
            poll(cancel)?;
            *x = &*x / &g;
        }
    }
    Ok(g)
}

/// Целый многочлен, положительно кратный данному. М-D-008, шаг 1.
pub(super) fn integers(p: &Poly<RBig>, cancel: &dyn Cancel) -> Result<Vec<IBig>> {
    let common = p.coeffs().iter().fold(UBig::ONE, |m, x| {
        let d = x.denominator();
        &m / (&m).gcd(d) * d
    });
    let mut c: Vec<IBig> =
        p.coeffs().iter().map(|x| x.numerator() * (&common / x.denominator())).collect();
    primitive(&mut c, cancel)?;
    Ok(c)
}

/// Точное число корней справа и на границе. М-D-008; нулевые корни — М-D-009.
///
/// Без порогов: ответ верен для заданных точных коэффициентов.
///
/// # Errors
/// [`Error::ZeroPolynomial`] — все коэффициенты нули; [`Error::Cancelled`];
/// [`Error::RootCountInvariant`] — ошибка реализации.
pub fn routh_exact(p: &Poly<RBig>, cancel: &dyn Cancel) -> Result<RootCount> {
    let nonzero = |x: &RBig| !Coeff::is_zero(x);
    let c = p.coeffs();
    let ends = c.iter().position(nonzero).zip(c.iter().rposition(nonzero));
    let (first, last) = ends.ok_or(Error::ZeroPolynomial)?;
    let b = integers(&Poly::new(c[first..=last].to_vec())?, cancel)?;
    let mut count = match table(&b, cancel)? {
        Some(right) => RootCount { right, axis: 0 },
        None => chain_count(&b, cancel)?,
    };
    count.axis += c.len() - 1 - last;
    Ok(count)
}

/// Строки 0 и 1 таблицы Рауса: коэффициенты через один, с нулями в конце.
pub(super) fn first_rows(b: &[IBig]) -> [Vec<IBig>; 2] {
    [0, 1].map(|start| {
        let mut r: Vec<IBig> = b.iter().skip(start).step_by(2).cloned().collect();
        r.resize(b.len().div_ceil(2) + 1, IBig::ZERO);
        r
    })
}

/// Следующая строка таблицы и снятый с неё НОД. М-D-008, шаг 2.
///
/// До сокращения элемент — разность произведений со знаком опоры `last[0]`:
/// это строка учебника, умноженная на |опору|.
pub(super) fn next_row(
    above: &[IBig],
    last: &[IBig],
    cancel: &dyn Cancel,
) -> Result<(Vec<IBig>, IBig)> {
    let mut next = Vec::with_capacity(last.len());
    for (x, y) in above[1..].iter().zip(&last[1..]) {
        poll(cancel)?;
        let d = &last[0] * x - &above[0] * y;
        next.push(if last[0].is_negative() { -d } else { d });
    }
    next.push(IBig::ZERO);
    let g = primitive(&mut next, cancel)?;
    Ok((next, g))
}

/// Таблица Рауса в целых: число смен знака первого столбца или `None` при
/// нулевой строке или опоре. М-D-008, шаг 2.
fn table(b: &[IBig], cancel: &dyn Cancel) -> Result<Option<usize>> {
    let n = b.len() - 1;
    let [mut above, mut last] = first_rows(b);
    let mut changes = 0;
    for i in 1..=n {
        if last[0].is_zero() {
            return Ok(None);
        }
        changes += usize::from(last[0].is_negative() != above[0].is_negative());
        if i < n {
            let (next, _) = next_row(&above, &last, cancel)?;
            above = core::mem::replace(&mut last, next);
        }
    }
    Ok(Some(changes))
}

pub(super) fn magnitude(x: &IBig) -> IBig {
    if x.is_negative() { -x } else { x.clone() }
}

/// Без старших нулей; у нулевого многочлена — пустой список.
fn trimmed(c: &[IBig]) -> &[IBig] {
    &c[c.iter().position(|x| !x.is_zero()).unwrap_or(c.len())..]
}

/// −остаток от деления a на b с точностью до положительного множителя; пустой
/// список — остаток нулевой. М-D-008, шаг 4.
fn negative_remainder(a: &[IBig], b: &[IBig], cancel: &dyn Cancel) -> Result<Vec<IBig>> {
    let mut r = a.to_vec();
    let size = magnitude(&b[0]);
    for k in 0..(a.len() + 1).saturating_sub(b.len()) {
        // r ← |b₀|·r − sgn(b₀)·r_k·b·xᵐ: старший член уходит, знак цел
        let lead = if b[0].is_negative() { -&r[k] } else { r[k].clone() };
        if lead.is_zero() {
            continue;
        }
        for (i, x) in r[k..].iter_mut().enumerate() {
            poll(cancel)?;
            *x *= &size;
            if let Some(y) = b.get(i) {
                *x -= &lead * y;
            }
        }
    }
    let mut r = trimmed(&r).to_vec();
    primitive(&mut r, cancel)?;
    r.iter_mut().for_each(|x| *x = -&*x);
    Ok(r)
}

/// Цепочка Штурма от (f, g): V(−∞) − V(+∞) и последний ненулевой член.
/// М-D-008, шаг 4. Старшие коэффициенты ненулевые.
fn sturm(f: Vec<IBig>, g: Vec<IBig>, cancel: &dyn Cancel) -> Result<(isize, Vec<IBig>)> {
    let (mut a, mut b) = (f, g);
    let mut index = 0;
    while !b.is_empty() {
        // Смена знака на −∞ отличается от смены на +∞ чётностью разности
        // степеней: если она нечётна, меняется ровно на одном из концов.
        if (a.len() - b.len()) % 2 == 1 {
            index += if a[0].is_negative() == b[0].is_negative() { 1 } else { -1 };
        }
        let r = negative_remainder(&a, &b, cancel)?;
        a = core::mem::replace(&mut b, r);
    }
    Ok((index, a))
}

/// Производная; у константы — пустой список.
fn derivative(c: &[IBig], cancel: &dyn Cancel) -> Result<Vec<IBig>> {
    let n = c.len() - 1;
    let mut d: Vec<IBig> = c[..n].iter().zip(0..).map(|(x, k)| x * IBig::from(n - k)).collect();
    primitive(&mut d, cancel)?;
    Ok(d)
}

/// Счёт по цепочке для b(jx). М-D-008, шаги 3–6.
fn chain_count(b: &[IBig], cancel: &dyn Cancel) -> Result<RootCount> {
    let n = b.len() - 1;
    // Общий знак на V не влияет: цепочка от (−F₀, −F₁) — та же с минусом.
    let part = |odd: usize| {
        let c = b.iter().enumerate().map(|(k, x)| match (k % 2 == odd, (k / 2) % 2) {
            (false, _) => IBig::ZERO,
            (true, 0) => x.clone(),
            (true, _) => -x,
        });
        trimmed(&c.collect::<Vec<_>>()).to_vec()
    };
    let (index, common) = sturm(part(0), part(1), cancel)?;
    let g = common.len() - 1;
    let mut on_axis = 0;
    let mut layer = common;
    while layer.len() > 1 {
        let d = derivative(&layer, cancel)?;
        let (roots, rest) = sturm(layer, d, cancel)?;
        on_axis += roots;
        layer = rest;
    }
    // Обе половины целые и неотрицательные, иначе ошибка в коде.
    let half = |x: isize| usize::try_from(x).ok().filter(|x| x % 2 == 0).map(|x| x / 2);
    let (n, g) = (n.cast_signed(), g.cast_signed());
    let axis = usize::try_from(on_axis).ok();
    match (half(n - g - index), half(g - on_axis), axis) {
        (Some(x), Some(y), Some(axis)) => Ok(RootCount { right: x + y, axis }),
        _ => Err(Error::RootCountInvariant),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ints(c: &[i64]) -> Vec<IBig> {
        c.iter().map(|&x| x.into()).collect()
    }

    fn count(c: &[i64]) -> (usize, usize) {
        let p = Poly::new(c.iter().map(|&x| RBig::from(x)).collect()).unwrap();
        let r = routh_exact(&p, &()).unwrap();
        (r.right, r.axis)
    }

    #[test]
    fn m_d_008_control_pairs() {
        assert_eq!(count(&[1, 0, 0, 0, 1]), (2, 0));
        assert_eq!(count(&[1, 0, 0, 0, -1]), (1, 2));
        assert_eq!(count(&[1, 0, 0, 0, 0, 0, -1]), (3, 0));
        assert_eq!(count(&[1, 0, 1, 0, 1, 0, 1]), (2, 2));
        assert_eq!(count(&[1, 0, 6, 20, -256, 0, -1536, -5120]), (3, 2));
        assert_eq!(count(&[-2, -16, -30, 0, 24, 192, 392, 256, 480]), (1, 4));
    }

    /// Обычная таблица и цепочка — два независимых счёта одной пары.
    #[test]
    fn m_d_008_table_and_chain_agree() {
        assert_eq!(table(&ints(&[1, 3, 3, 1]), &()), Ok(Some(0)));
        assert_eq!(table(&ints(&[-1, 3]), &()), Ok(Some(1)));
        assert_eq!(table(&ints(&[1, 1, 1, 1]), &()), Ok(None));
        assert_eq!(table(&ints(&[1, 0, 1]), &()), Ok(None));
        let (mut state, mut regular) = (7_u64, 0);
        for i in 0..600 {
            let mut c: Vec<i64> = (0..3 + i % 9)
                .map(|_| {
                    state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695);
                    (state >> 33) as i64 % 41 - 12
                })
                .collect();
            let n = c.len() - 1;
            (c[0], c[n]) = (c[0] | 1, c[n] | 1);
            let b = ints(&c);
            let chain = chain_count(&b, &()).unwrap();
            if let Some(right) = table(&b, &()).unwrap() {
                assert_eq!(chain, RootCount { right, axis: 0 }, "{c:?}");
                regular += 1;
            }
        }
        assert!(regular > 500, "{regular}");
    }

    #[test]
    fn m_d_008_intermediate_values_of_the_counterexample() {
        // F₀ и F₁ многочлена (3, 2): G = 256 − x⁴, I = −1.
        let f0 = ints(&[1, 0, -6, 0, -256, 0, 1536, 0]);
        let f1 = ints(&[-20, 0, 0, 0, 5120]);
        let (index, mut g) = sturm(f0, f1, &()).unwrap();
        primitive(&mut g, &()).unwrap();
        assert_eq!((index, g), (-1, ints(&[-1, 0, 0, 0, 256])));
    }

    #[test]
    fn m_d_008_exact_input() {
        // 0,1 → 3602879701896397/2⁵⁵: общий знаменатель снимается точно.
        let p = Poly::<RBig>::from_f64(&[0.1, 1.0]).unwrap();
        assert_eq!(integers(&p, &()).unwrap(), ints(&[3_602_879_701_896_397, 1 << 55]));
        let p = Poly::<RBig>::from_f64(&[6.0, -4.0, 0.0, 2.0]).unwrap();
        assert_eq!(integers(&p, &()).unwrap(), ints(&[3, -2, 0, 1]));
        // Общие и разные знаменатели, не степени двойки.
        let q = |a: i64, b: u64| RBig::from_parts(a.into(), b.into());
        let p = Poly::new(vec![q(1, 6), q(-3, 4), q(5, 1)]).unwrap();
        assert_eq!(integers(&p, &()).unwrap(), ints(&[2, -9, 60]));
        assert_eq!(routh_exact(&Poly::zero(), &()), Err(Error::ZeroPolynomial));
        assert_eq!(count(&[0, 0, 5]), (0, 0));
        assert_eq!(count(&[0, 1, -1, 0, 0]), (1, 2));
    }

    #[test]
    fn remainder_keeps_the_sign() {
        let negative_remainder = |a: &[IBig], b: &[IBig]| negative_remainder(a, b, &()).unwrap();
        // x² − 1 по (−2x + 3): остаток 5/4, с минусом и сокращением −1.
        assert_eq!(negative_remainder(&ints(&[1, 0, -1]), &ints(&[-2, 3])), ints(&[-1]));
        assert_eq!(negative_remainder(&ints(&[1, 0, -1]), &ints(&[1, 1])), ints(&[]));
        // x³ + x по x² + 2: остаток −x.
        assert_eq!(negative_remainder(&ints(&[1, 0, 1, 0]), &ints(&[1, 0, 2])), ints(&[1, 0]));
        // x³ + x + 5 по x: на среднем шаге старший член уже ноль.
        assert_eq!(negative_remainder(&ints(&[1, 0, 1, 5]), &ints(&[1, 0])), ints(&[-1]));
        // Степень делимого меньше: остаток — само делимое.
        assert_eq!(negative_remainder(&ints(&[2, 4]), &ints(&[1, 0, 0])), ints(&[-1, -2]));
    }

    #[test]
    fn real_roots_with_multiplicity() {
        // (x − 1)²(x + 2)(x² + 1): два слоя, 2 + 1 корня.
        let p = ints(&[1, 0, -2, 2, -3, 2]);
        let (first, rest) = sturm(p.clone(), derivative(&p, &()).unwrap(), &()).unwrap();
        assert_eq!((first, rest), (2, ints(&[-1, 1])));
        assert_eq!(derivative(&ints(&[7]), &()).unwrap(), ints(&[]));
    }
}
