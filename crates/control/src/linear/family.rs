//! Заготовка для сеток по буквам A и B: годограф, Раус, минимум.
//!
//! Сборка [`LinearModel::build`] в каждом узле строит все четыре звена и заново
//! разбирает формулы. Здесь постоянные звенья, дроби Паде и начала произведений
//! готовятся один раз, в узле считается только изменившееся.

use tay4_core::Bounded;
use tay4_core::pade::PadeOrder;

use super::{LinearModel, add, assemble};
use crate::error::Result;
use crate::formula::Formula;
use crate::link::{Substitution, direct_loop, is_degenerate, linear_link, system_order};
use crate::scheme::Position;
use crate::value::Letter;
use crate::variant::{LetterValues, Record, Variant};
use tay4_core::Tf;

/// Номера звеньев в порядке [`Position::LINKS`]: W, R, H, G.
const W: usize = 0;
const R: usize = 1;
const H: usize = 2;
const G: usize = 3;

/// Множитель произведения: числитель или знаменатель звена.
#[derive(Clone, Copy)]
enum Factor {
    Num(usize),
    Den(usize),
}

impl Factor {
    const fn link(self) -> usize {
        match self {
            Self::Num(i) | Self::Den(i) => i,
        }
    }
}

/// P₀, P_G и P_H: порядок множителей задаёт биты (М-B-035).
const PRODUCTS: [[Factor; 4]; 3] = [
    [Factor::Den(R), Factor::Den(W), Factor::Den(H), Factor::Den(G)],
    [Factor::Num(R), Factor::Num(G), Factor::Den(H), Factor::Den(W)],
    [Factor::Num(R), Factor::Num(W), Factor::Num(H), Factor::Den(G)],
];

/// Звено без Паде и его числитель со знаменателем вместе с Паде.
#[derive(Clone)]
struct Ready {
    tf: Tf,
    parts: (Bounded, Bounded),
}

/// Что известно о звене до узла.
enum Link {
    /// Букв A и B нет: звено готово.
    Constant(Ready),
    /// Звено строится в узле; у типа 21 формула уже разобрана.
    Variable(Option<Formula>),
}

/// Характеристический многочлен D как функция букв A и B. М-B-036.
///
/// Коэффициенты и мажоранта те же до бита, что у [`LinearModel::build`].
pub struct CharacteristicFamily<'a> {
    variant: &'a Variant,
    pade: PadeOrder,
    links: [Link; 4],
    /// Начало каждого произведения из постоянных звеньев и число множителей в
    /// нём.
    prefixes: [Option<(Bounded, usize)>; 3],
}

/// Есть ли в записи буквы A или B.
fn depends(record: &Record) -> bool {
    let ab = |l: Letter| matches!(l, Letter::A | Letter::B);
    record.params().iter().filter_map(crate::value::Value::letter).any(ab)
        || Formula::letters_in(record.formula()).any(ab)
}

impl<'a> CharacteristicFamily<'a> {
    /// Подготовка постоянной части. Отказов нет: негодное звено останется
    /// переменным, и причину назовёт узел.
    #[must_use]
    pub fn new(variant: &'a Variant, pade: PadeOrder) -> Self {
        let links = Position::LINKS.map(|p| {
            let record = variant.selected(p);
            let formula = Formula::parse(record.formula()).ok();
            let ready = (!depends(record))
                .then(|| build(record, &LetterValues::default(), pade, formula.as_ref()))
                .flatten();
            ready.map_or(Link::Variable(formula), Link::Constant)
        });
        let prefixes = PRODUCTS.map(|factors| {
            let known: Vec<&Bounded> = factors
                .iter()
                .map_while(|f| match &links[f.link()] {
                    Link::Constant(r) => Some(part(*f, r)),
                    Link::Variable(_) => None,
                })
                .collect();
            // одного множителя нет смысла хранить отдельно
            let product = (known.len() > 1).then(|| assemble(&known).ok()).flatten();
            product.map(|p| (p.into_owned(), known.len()))
        });
        Self { variant, pade, links, prefixes }
    }

    /// D при данных A и B. М-B-034, М-B-036, М-B-060.
    ///
    /// Числитель P_f не строится, поэтому узел, где из диапазона выходит только
    /// он, здесь не отказ.
    ///
    /// # Errors
    /// Как у [`LinearModel::build`], причина та же.
    pub fn at(&self, letters: &LetterValues) -> Result<Bounded> {
        match self.fast(letters, false) {
            Some(d) => Ok(d),
            // отказ называет полная сборка: порядок проверок у неё
            None => LinearModel::build(self.variant, letters, self.pade).map(|m| m.d),
        }
    }

    /// То же и там, где прямая петля вырождена: 1 + K = 0, старший коэффициент — ноль, и
    /// корень ушёл через бесконечность. Системы при этом нет, а многочлен есть, и по
    /// нему видно, что делают остальные корни. М-B-034, М-K-114.
    ///
    /// # Errors
    /// Как у [`LinearModel::build`].
    pub fn beyond(&self, letters: &LetterValues) -> Result<Bounded> {
        self.fast(letters, true).map_or_else(|| self.at(letters), Ok)
    }

    fn fast(&self, letters: &LetterValues, any_loop: bool) -> Option<Bounded> {
        let mut own: [Option<Ready>; 4] = [const { None }; 4];
        for ((slot, link), p) in own.iter_mut().zip(&self.links).zip(Position::LINKS) {
            if let Link::Variable(formula) = link {
                let record = self.variant.selected(p);
                *slot = Some(build(record, letters, self.pade, formula.as_ref())?);
            }
        }
        let ready = |i: usize| match &self.links[i] {
            Link::Constant(r) => Some(r),
            Link::Variable(_) => own[i].as_ref(),
        };
        let all = [ready(W)?, ready(R)?, ready(H)?, ready(G)?];
        system_order(all.map(|r| r.parts.1.degree())).ok()?;
        let (_, k) = direct_loop(self.variant, all.map(|r| &r.tf)).ok()?;
        if is_degenerate(k) && !any_loop {
            return None;
        }
        let product = |i: usize| {
            let (start, skip) = match &self.prefixes[i] {
                Some((p, n)) => (Some(p), *n),
                None => (None, 0),
            };
            let rest = PRODUCTS[i][skip..].iter().map(|f| part(*f, all[f.link()]));
            assemble(&start.into_iter().chain(rest).collect::<Vec<_>>()).ok()
        };
        let d = add(&add(&*product(0)?, &*product(1)?).ok()?, &*product(2)?).ok()?;
        (!d.is_zero()).then_some(d)
    }
}

fn part(f: Factor, r: &Ready) -> &Bounded {
    match f {
        Factor::Num(_) => &r.parts.0,
        Factor::Den(_) => &r.parts.1,
    }
}

fn build(
    record: &Record,
    letters: &LetterValues,
    pade: PadeOrder,
    formula: Option<&Formula>,
) -> Option<Ready> {
    let tf = linear_link(record, letters, Substitution::Linear, pade, formula)?;
    let parts = tf.with_pade(pade).ok()?;
    Some(Ready { tf, parts })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{letters, variant};
    use crate::{BuildError, Value};
    use tay4_core::Poly;

    /// Те же биты и те же отказы, что у полной сборки.
    #[track_caller]
    fn same(v: &Variant, pade: PadeOrder, l: &LetterValues) -> bool {
        let family = CharacteristicFamily::new(v, pade).at(l);
        let full = LinearModel::build(v, l, pade).map(|m| m.d);
        let bits = |b: &Bounded| {
            let words = b.poly().coeffs().iter().flat_map(|x| [x.hi(), x.lo()]);
            words.chain(b.majorant().iter().copied()).map(f64::to_bits).collect::<Vec<_>>()
        };
        // P_f семейство не строит: его выход за диапазон — единственная разница
        if family.is_ok() && matches!(full, Err(BuildError::Range { link: None, .. })) {
            return false;
        }
        assert_eq!(family.as_ref().map(bits), full.as_ref().map(bits), "{v:?} {l:?}");
        family.is_ok()
    }

    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % n
        }
    }

    #[test]
    fn m_b_035_bits_match_the_full_assembly() {
        let mut r = Rng(5);
        let formulas = ["A/(p+1)", "exp(-B*p)/(A*p+1)^2", "(p+2)/(p+B)", "2", "1/A", "p^"];
        let (mut good, mut bad) = (0, 0);
        for _ in 0..3000 {
            let mut v = Variant::default();
            for p in Position::LINKS {
                let kind = 1 + r.below(21) as u8;
                v.select(p, kind).unwrap();
                if kind == 21 {
                    v.set_formula(p, formulas[r.below(6) as usize]).unwrap();
                    continue;
                }
                for i in 0..p.param_count(kind).unwrap() {
                    let text = match r.below(12) {
                        0 => "A".to_owned(),
                        1 => "B".to_owned(),
                        2 => "C".to_owned(),
                        3 => "0".to_owned(),
                        _ => format!("0.{}", 1 + r.below(999)),
                    };
                    v.set_param(p, kind, i, Value::parse(&text).unwrap()).unwrap();
                }
            }
            let pade = PadeOrder::ALL[r.below(5) as usize];
            for l in
                [["0.7", "1.3", "2", "0"], ["-1", "0", "0", "0"], ["1e-200", "1e200", "0", "0"]]
            {
                if same(&v, pade, &letters(l)) { good += 1 } else { bad += 1 }
            }
        }
        assert!(good > 1500 && bad > 1500, "{good} {bad}");
    }

    #[test]
    fn constant_links_and_products_are_prepared_once() {
        use Position::{G, H, R, W};
        let v = variant(&[
            (W, 3, &["A", "1"]),
            (R, 6, &["2", "0.5"]),
            (H, 21, &["1/(p+1)"]),
            (G, 21, &["B/(p+3)"]),
        ]);
        let f = CharacteristicFamily::new(&v, PadeOrder::P4);
        let constant = f.links.each_ref().map(|l| matches!(l, Link::Constant(_)));
        assert_eq!(constant, [false, true, true, false]);
        assert!(matches!(&f.links[super::G], Link::Variable(Some(_))));
        // начинается с постоянных R, W — переменное W обрывает начало
        assert!(f.prefixes.iter().all(Option::is_none));
        let v = variant(&[(W, 3, &["2", "1"]), (R, 6, &["2", "0.5"]), (G, 3, &["1", "A"])]);
        let f = CharacteristicFamily::new(&v, PadeOrder::P4);
        let lengths = f.prefixes.each_ref().map(|p| p.as_ref().map(|p| p.1));
        assert_eq!(lengths, [Some(3), None, Some(3)]);
        assert!(same(&v, PadeOrder::P4, &letters(["0.3", "0", "0", "0"])));
    }

    /// Предел порядка L = 60 проверяется и в узле, и у постоянных звеньев.
    #[test]
    fn m_b_032_order_limit() {
        use Position::{H, R, W};
        let refusal = |cells: &[crate::testing::Cell<'_>]| {
            let v = variant(cells);
            let l = letters(["2", "0", "0", "0"]);
            let full = LinearModel::build(&v, &l, PadeOrder::P4).map(|m| m.d);
            let family = CharacteristicFamily::new(&v, PadeOrder::P4).at(&l);
            assert_eq!(family, full);
            family.err()
        };
        let w = (W, 21, &["1/(p+A)^30"][..]);
        let order = |r| refusal(&[w, (R, 21, &[r]), (H, 21, &["1/(p+2)^20"])]);
        assert_eq!(order("1/(p+1)^10"), None);
        assert_eq!(order("1/(p+1)^11"), Some(BuildError::OrderTooHigh { order: 61 }));
        let fixed = [(W, 21, &["1/(p+1)^40"][..]), (H, 21, &["1/(p+2)^21"][..])];
        assert_eq!(refusal(&fixed), Some(BuildError::OrderTooHigh { order: 61 }));
    }

    #[test]
    fn refusals_keep_their_reason() {
        use Position::{G, R, W};
        // 1 + K = 0 при A = −1
        let v = variant(&[(W, 3, &["1", "1"]), (R, 1, &["1"]), (G, 1, &["A"])]);
        let f = CharacteristicFamily::new(&v, PadeOrder::P4);
        let at = |a| f.at(&letters([a, "0", "0", "0"]));
        assert!(matches!(at("-1"), Err(BuildError::DirectLoop(_))));
        let d = at("1").unwrap();
        assert_eq!(d.poly(), &Poly::new(vec![2.0.into(), 3.0.into()]).unwrap());
    }
}
