//! Узлы сеток по буквам: одно правило для сетки Рауса (М-D-001, М-D-002),
//! годографа (М-C-030), поиска минимума (М-G-001, М-G-002), D-разбиения
//! (М-K-060) и семейства кривых (М-H-019). Решение О-16.
//!
//! «От», «до» и «шаг» — точные числа: десятичная дробь из текста поля, а у
//! величины без текста — двоичное значение f64. Узел `от + i·шаг` считается
//! точной дробью и один раз округляется до f64. Накопления нет.

use core::str::FromStr;

use dashu_int::{IBig, UBig};
use dashu_ratio::RBig;

use crate::error::{Error, Result};
use crate::poly::nearest;

/// Последний индекс узла по букве в сетке Рауса: не больше 20 значений.
/// М-D-001, шаг 4.
pub const ROUTH_LAST: usize = 19;
/// Последний индекс узла годографа и поиска минимума. М-C-030, М-G-001.
pub const LOCUS_LAST: usize = 10_000;

/// Предел длины текста и модуля десятичного порядка: защита от записи вроде
/// `1e-999999999`, точная дробь которой не поместится в памяти.
const MAX_DIGITS: usize = 5000;

/// Точное число для сетки; исходное значение — ноль. М-D-001, шаг 2.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GridNumber(RBig);

impl GridNumber {
    /// Ближайшее f64.
    #[must_use]
    pub fn to_f64(&self) -> f64 {
        nearest(&self.0)
    }

    /// Точная дробь: вход [`mark_series`](crate::freq::mark_series).
    #[must_use]
    pub fn exact(&self) -> &RBig {
        &self.0
    }
}

impl TryFrom<f64> for GridNumber {
    type Error = Error;
    /// Точное двоичное значение: для величины без текста.
    fn try_from(x: f64) -> Result<Self> {
        RBig::try_from(x).map(Self).map_err(|_| Error::NotFinite)
    }
}

impl FromStr for GridNumber {
    type Err = Error;

    /// Десятичная запись по грамматике М-V-001: `-12`, `.5`, `2.`, `1e-3`.
    ///
    /// Пробелы, запятую и пустое поле разбирает вызывающая сторона.
    ///
    /// # Errors
    /// [`Error::DecimalSyntax`] — не число; [`Error::RangeHigh`] — больше
    /// наибольшего f64; [`Error::RangeLow`] — порядок ненулевого числа ниже
    /// −5000; [`Error::OutOfDomain`] — запись длиннее 5000 знаков.
    fn from_str(text: &str) -> Result<Self> {
        if text.len() > MAX_DIGITS {
            return Err(Error::OutOfDomain);
        }
        let (negative, rest) = text.strip_prefix('-').map_or((false, text), |t| (true, t));
        let (mantissa, exponent) = match rest.find(['e', 'E']) {
            Some(i) => (&rest[..i], parse_exponent(&rest[i + 1..])?),
            None => (rest, 0),
        };
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let digits = [whole, fraction].concat();
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Error::DecimalSyntax);
        }
        let value = UBig::from_str_radix(&digits, 10).map_err(|_| Error::DecimalSyntax)?;
        if value.is_zero() {
            return Ok(Self(RBig::ZERO));
        }
        // Порядок старшей цифры: |x| в [10^top; 10^(top+1)).
        let zeros = digits.bytes().take_while(|&b| b == b'0').count();
        let scale = exponent.saturating_sub(fraction.len() as i64);
        let top = scale.saturating_add((digits.len() - zeros) as i64 - 1);
        if top > 308 {
            return Err(Error::RangeHigh);
        }
        if top < -(MAX_DIGITS as i64) {
            return Err(Error::RangeLow);
        }
        // |scale| не больше суммы длины записи и границ для top
        let power = UBig::from(10_u8).pow(scale.unsigned_abs() as usize);
        let x = if scale < 0 {
            RBig::from_parts(value.into(), power)
        } else {
            RBig::from(value * power)
        };
        let x = Self(if negative { -x } else { x });
        if x.to_f64().is_finite() { Ok(x) } else { Err(Error::RangeHigh) }
    }
}

/// Порядок после `e`: знак и цифры. Слишком длинный — насыщение, его отсечёт
/// проверка диапазона.
fn parse_exponent(text: &str) -> Result<i64> {
    let (negative, digits) = match text.as_bytes() {
        [b'-', ..] => (true, &text[1..]),
        [b'+', ..] => (false, &text[1..]),
        _ => (false, text),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::DecimalSyntax);
    }
    // Ошибка здесь — только переполнение: цифры уже проверены.
    let e = digits.parse::<i64>().unwrap_or(i64::MAX);
    Ok(if negative { -e } else { e })
}

/// Узлы по одной букве: `от + i·шаг`, i = 0…последний. М-D-001, М-D-002.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    from: RBig,
    step: RBig,
    last: usize,
}

impl Grid {
    /// Сетка по полям «от», «до», «шаг»; `last` — наибольший индекс
    /// ([`ROUTH_LAST`], [`LOCUS_LAST`]). М-D-001.
    ///
    /// При |шаг| ≤ 10⁻¹⁰ (сравнение точное) или шаге не в сторону «до» узел
    /// один — «от».
    #[must_use]
    pub fn by_step(from: &GridNumber, to: &GridNumber, step: &GridNumber, last: usize) -> Self {
        let threshold = RBig::from_parts(IBig::ONE, UBig::from(10_u8).pow(10));
        let small = step.0 <= threshold && step.0 >= -threshold;
        let last = if small { 0 } else { round_clamped(&((&to.0 - &from.0) / &step.0), last) };
        Self { from: from.0.clone(), step: step.0.clone(), last }
    }

    /// Сетка из `nodes` узлов, концы — ровно «от» и «до». М-K-060, М-K-061.
    ///
    /// # Errors
    /// [`Error::OutOfDomain`], если «до» не больше «от», узлов меньше двух или
    /// больше [`LOCUS_LAST`] + 1.
    pub fn by_count(from: &GridNumber, to: &GridNumber, nodes: usize) -> Result<Self> {
        if to.0 <= from.0 || !(2..=LOCUS_LAST + 1).contains(&nodes) {
            return Err(Error::OutOfDomain);
        }
        let step = (&to.0 - &from.0) / RBig::from(nodes - 1);
        Ok(Self { from: from.0.clone(), step, last: nodes - 1 })
    }

    /// Один узел: буквы нет в сетке. М-D-001, М-D-002.
    #[must_use]
    pub fn single(x: &GridNumber) -> Self {
        Self { from: x.0.clone(), step: RBig::ZERO, last: 0 }
    }

    /// Последний индекс узла. М-D-001.
    #[must_use]
    pub fn last(&self) -> usize {
        self.last
    }

    /// Узел i — точная дробь `от + i·шаг`, один раз округлённая. М-D-002.
    ///
    /// # Errors
    /// [`Error::OutOfDomain`] — индекс больше последнего; [`Error::RangeHigh`]
    /// — узел не представим в f64: последний узел может выйти за «до».
    pub fn node(&self, i: usize) -> Result<f64> {
        if i > self.last {
            return Err(Error::OutOfDomain);
        }
        let x = nearest(&(&self.from + &self.step * RBig::from(i)));
        // + 0,0 снимает знак у нуля, до которого округлилось малое отрицательное
        if x.is_finite() { Ok(x + 0.0) } else { Err(Error::RangeHigh) }
    }

    /// Все узлы по порядку. М-D-002.
    ///
    /// # Errors
    /// Как у [`Grid::node`].
    pub fn nodes(&self) -> Result<Vec<f64>> {
        (0..=self.last).map(|i| self.node(i)).collect()
    }
}

/// Ближайшее целое, половина к чётному, в пределах 0…`last`. М-D-001, шаги 2–4.
///
/// Сначала границы, потом округление: они целые, и ответ тот же, а частное
/// любого размера в целый тип не переводится.
fn round_clamped(q: &RBig, last: usize) -> usize {
    if *q <= RBig::ZERO {
        return 0;
    }
    if *q >= RBig::from(last) {
        return last;
    }
    let below = q.floor();
    let rest = (q - RBig::from(below.clone())) * RBig::from(2);
    // 0 ≤ below < last: перевод всегда удаётся
    let below = usize::try_from(below).unwrap_or(last);
    let up = rest > RBig::ONE || (rest == RBig::ONE && below % 2 == 1);
    below + usize::from(up)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(text: &str) -> GridNumber {
        text.parse().unwrap()
    }

    fn by_step(from: &str, to: &str, step: &str, last: usize) -> Grid {
        Grid::by_step(&n(from), &n(to), &n(step), last)
    }

    #[test]
    fn m_d_001_last_index() {
        for (from, to, step, last) in [
            ("0", "12", "1", 12),
            ("0", "1", "0.3", 3),
            ("0", "1", "0.4", 2),
            ("0", "3", "0.4", 8),
            ("0", "100", "1", 19),
            ("0", "0.35", "0.1", 4),
            ("0.3", "0.65", "0.1", 4),
            ("0.1", "0.35", "0.1", 2),
            ("1", "0", "0.1", 0),
            ("1", "0", "-0.1", 10),
            ("0", "1e4", "1e-6", 19),
            ("0", "1", "5e-11", 0),
            ("0", "-1", "-5e-11", 0),
            ("-1e308", "1e308", "1", 19),
            ("1e308", "-1e308", "1", 0),
            // Перенос диапазона ответ не меняет.
            ("1e4", "10000.349999999999", "0.1", 3),
            ("1e15", "1000000000000007", "2.75", 3),
            // Половина к чётному и порог шага ровно 10⁻¹⁰.
            ("0", "0.15", "0.1", 2),
            ("0", "0.25", "0.1", 2),
            ("0", "0.45", "0.1", 4),
            ("0", "0.05", "0.1", 0),
            ("0", "0.34999999999999999", "0.1", 3),
            ("0", "1", "1e-10", 0),
            ("0", "-1", "-1e-10", 0),
            ("0", "1", "1.00000000000000000001e-10", 19),
            ("0", "-1", "-1.00000000000000000001e-10", 19),
            // 18,5 → 18; 19,5 ограничено.
            ("0", "18.5", "1", 18),
            ("0", "18.51", "1", 19),
            ("0", "19.5", "1", 19),
        ] {
            assert_eq!(by_step(from, to, step, ROUTH_LAST).last(), last, "{from} {to} {step}");
        }
        assert_eq!(by_step("0", "20000", "1", LOCUS_LAST).last(), 10_000);
        assert_eq!(by_step("1", "12", "1", LOCUS_LAST).last(), 11);
    }

    #[test]
    fn m_d_001_without_text_takes_the_binary_value() {
        // 0,35/0,1 в двоичных значениях: 0,35 < 7/20, а 0,1 > 1/10.
        let g = |a: f64, b: f64, h: f64| {
            let f = |x: f64| GridNumber::try_from(x).unwrap();
            Grid::by_step(&f(a), &f(b), &f(h), ROUTH_LAST).last()
        };
        assert_eq!(g(0.0, 0.35, 0.1), 3);
        assert_eq!(g(0.0, 3.5, 1.0), 4);
        assert_eq!(GridNumber::try_from(f64::NAN), Err(Error::NotFinite));
        assert_eq!(GridNumber::try_from(f64::INFINITY), Err(Error::NotFinite));
    }

    #[test]
    fn m_d_002_nodes_are_rounded_once() {
        assert_eq!(by_step("0.1", "2", "0.1", 19).node(19), Ok(2.0));
        assert_eq!(by_step("0", "8", "0.8", 19).node(10), Ok(8.0));
        assert_eq!(by_step("0", "1", "0.1", 19).node(3), Ok(0.3));
        assert_eq!(by_step("0.3", "1", "0.1", 19).node(3), Ok(0.6));
        assert_eq!(by_step("0", "1", "0.1", 19).node(10), Ok(1.0));
        assert_eq!(by_step("0", "3", "0.4", 19).nodes().unwrap().last(), Some(&3.2));
        assert_eq!(by_step("1", "0", "-0.5", 19).nodes(), Ok(vec![1.0, 0.5, 0.0]));
        // Точная сумма, а не сумма округлённых: −0,3 + 3·0,1 = 0 без знака.
        let zero = by_step("-0.3", "1", "0.1", 19).node(3).unwrap();
        assert_eq!(zero.to_bits(), 0);
        let tiny = Grid::single(&n("-1e-400")).node(0).unwrap();
        assert_eq!(tiny.to_bits(), 0);
    }

    #[test]
    fn m_d_002_node_out_of_range() {
        let g = by_step("0", "1.7e308", "1.2e308", 19);
        assert_eq!(g.last(), 1);
        let g = by_step("0", "1.79e308", "1.1e308", 19);
        assert_eq!((g.last(), g.node(1), g.node(2)), (2, Ok(1.1e308), Err(Error::RangeHigh)));
        assert_eq!(g.nodes(), Err(Error::RangeHigh));
        assert_eq!(g.node(3), Err(Error::OutOfDomain));
    }

    #[test]
    fn m_k_060_nodes_by_count() {
        let g = Grid::by_count(&n("0"), &n("0.9"), 10).unwrap();
        assert_eq!((g.node(3), g.node(9)), (Ok(0.3), Ok(0.9)));
        assert_eq!(Grid::by_count(&n("0.3"), &n("1.2"), 10).unwrap().node(3), Ok(0.6));
        assert_eq!(Grid::by_count(&n("0.55"), &n("2.05"), 31).unwrap().node(7), Ok(0.9));
        assert_eq!(Grid::by_count(&n("-3"), &n("-1"), 3).unwrap().nodes(), Ok(vec![-3., -2., -1.]));
        for (from, to, nodes) in [("1", "1", 5), ("2", "1", 5), ("0", "1", 1), ("0", "1", 10_002)] {
            assert_eq!(Grid::by_count(&n(from), &n(to), nodes), Err(Error::OutOfDomain));
        }
        assert_eq!(Grid::by_count(&n("0"), &n("1"), 10_001).unwrap().last(), 10_000);
    }

    #[test]
    fn single_node() {
        let g = Grid::single(&n("0.7"));
        assert_eq!((g.last(), g.nodes()), (0, Ok(vec![0.7])));
    }

    #[test]
    fn decimal_grammar() {
        for (text, x) in [
            ("2.", 2.0),
            (".5", 0.5),
            ("-0.35", -0.35),
            ("1e-3", 0.001),
            ("1E+3", 1000.0),
            ("-0", 0.0),
            ("0e999999999999999999999", 0.0),
            ("0.0001e4", 1.0),
            ("0.0001e312", 1e308),
            ("0001e308", 1e308),
            ("1.7976931348623157e308", f64::MAX),
            ("1e-400", 0.0),
        ] {
            assert_eq!(n(text).to_f64(), x, "{text}");
        }
        for text in [
            "", "-", ".", "-.", ".e5", "+5", "inf", "nan", "1_0", "１", "1e", "1e+", "1e-",
            "1e1.5", "1.2.3", "--1", " 1", "1 ", "0,5", "1e5e5", "0x10", "1e--5", "1e1_0",
        ] {
            assert_eq!(text.parse::<GridNumber>(), Err(Error::DecimalSyntax), "{text}");
        }
        for text in ["1e309", "-1e309", "1.8e308", "1e99999999999999999999"] {
            assert_eq!(text.parse::<GridNumber>(), Err(Error::RangeHigh), "{text}");
        }
        for text in ["1e-5001", "1e-99999999999999999999"] {
            assert_eq!(text.parse::<GridNumber>(), Err(Error::RangeLow), "{text}");
        }
        assert!("1e-5000".parse::<GridNumber>().is_ok());
        assert_eq!("1".repeat(5001).parse::<GridNumber>(), Err(Error::OutOfDomain));
        let long = format!("{}e-4999", "1".repeat(4994));
        assert_eq!(long.len(), 5000);
        assert!(long.parse::<GridNumber>().is_ok());
    }
}
