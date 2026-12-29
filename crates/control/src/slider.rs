//! Ползунок параметра: значение по положению, положение по значению, отрезок по
//! умолчанию и запись значения строкой (М-K-130…133; FR-INP-022).
//!
//! «От», «до» и значение — точные десятичные дроби из текста полей. Значение в
//! положении считается дробью и один раз округляется до f64.

use tay4_core::Error;
use tay4_core::grid::{Grid, GridNumber};
use tay4_core::poly::RBig;

use crate::value::{MAX_VALUE_LEN, NumberText, Scalar};

/// Делений ползунка S. М-K-130.
pub const STEPS: u32 = 200;
/// Наименьшее число, которое ещё не «минус нуль». М-K-133.
const TINY: f64 = 1e-300;

/// Отрезок ползунка: два разных числа в любом порядке. М-K-130.
#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    from: RBig,
    to: RBig,
    /// Узлы по возрастанию.
    nodes: Grid,
    ends: [f64; 2],
}

fn exact(text: &NumberText) -> Result<(GridNumber, RBig), Error> {
    // Пустое поле — ноль; грамматика текста уже проверена
    let digits = if text.text().is_empty() { "0" } else { text.text() };
    Ok((digits.parse()?, text.number().exact()))
}

impl Range {
    /// Отрезок по текстам полей. `None` — границы равны (MSG-040).
    ///
    /// # Errors
    /// [`Error::RangeLow`] — порядок границы ниже −5000.
    pub fn new(from: &NumberText, to: &NumberText) -> Result<Option<Self>, Error> {
        let ((a, from_exact), (b, to_exact)) = (exact(from)?, exact(to)?);
        if from_exact == to_exact {
            return Ok(None);
        }
        let (low, high) = if from_exact < to_exact { (&a, &b) } else { (&b, &a) };
        let nodes = Grid::by_count(low, high, STEPS as usize + 1)?;
        let ends = [from.number().value(), to.number().value()];
        Ok(Some(Self { from: from_exact, to: to_exact, nodes, ends }))
    }

    /// Значение в положении; положение больше [`STEPS`] — край. М-K-130.
    ///
    /// # Errors
    /// [`Error::RangeHigh`] — значение не представимо.
    pub fn value(&self, position: u32) -> Result<f64, Error> {
        let p = position.min(STEPS);
        let i = if self.from < self.to { p } else { STEPS - p };
        self.nodes.node(i as usize)
    }

    /// Ближайшее положение, половина к чётному; за краем — край. М-K-130.
    #[must_use]
    pub fn position(&self, value: &Scalar) -> u32 {
        let q = (value.exact() - &self.from) / (&self.to - &self.from) * RBig::from(STEPS);
        if q <= RBig::ZERO {
            return 0;
        }
        if q >= RBig::from(STEPS) {
            return STEPS;
        }
        let below = q.floor();
        let rest = (q - RBig::from(below.clone())) * RBig::from(2);
        // 0 ≤ below < STEPS: перевод всегда удаётся
        let below = u32::try_from(below).unwrap_or(STEPS);
        let up = rest > RBig::ONE || (rest == RBig::ONE && below % 2 == 1);
        below + u32::from(up)
    }

    /// Лежит ли значение на отрезке: иначе первое движение перенесёт его на край
    /// (MSG-055). FR-INP-028.
    #[must_use]
    pub fn contains(&self, value: &Scalar) -> bool {
        let v = value.exact();
        let (low, high) =
            if self.from < self.to { (&self.from, &self.to) } else { (&self.to, &self.from) };
        *low <= v && v <= *high
    }

    /// Число значащих цифр, при котором соседние положения различимы. М-K-132.
    #[must_use]
    pub fn digits(&self, value: f64) -> u32 {
        let modulus = |x: f64| RBig::try_from(x.abs()).unwrap_or(RBig::ZERO);
        let most = modulus(value).max(modulus(self.ends[0])).max(modulus(self.ends[1]));
        let span = &self.to - &self.from;
        let span = if span < RBig::ZERO { -span } else { span };
        // ⌈lg r⌉ точно: наименьшее k, при котором 10ᵏ ≥ r
        let ratio = most * RBig::from(STEPS) / span;
        let mut power = RBig::ONE;
        let mut k = 0;
        while power < ratio && k < 11 {
            power *= RBig::from(10);
            k += 1;
        }
        (k + 1).clamp(4, 12)
    }

    /// Строка параметра в положении. М-K-133.
    ///
    /// # Errors
    /// Как у [`Range::value`].
    pub fn text(&self, position: u32) -> Result<String, Error> {
        let v = self.value(position)?;
        Ok(value_text(v, self.digits(v)))
    }
}

/// Отрезок по умолчанию: от половины значения до полутора, у нуля — от 0 до 1.
/// М-K-131.
#[must_use]
pub fn default_range(value: &Scalar) -> [String; 2] {
    let v = value.exact();
    if v == RBig::ZERO {
        return ["0".to_owned(), "1".to_owned()];
    }
    let half = v / RBig::from(2);
    let most = &half * RBig::from(3);
    let (low, high) = if half < most { (half, most) } else { (most, half) };
    [low, high].map(|x| {
        // Полтора самых больших f64 не представимы, а округление до 16 знаков не
        // должно выйти за край
        shortest_text(x.to_f64().value().clamp(-1.7e308, 1.7e308))
    })
}

/// Число строкой параметра: не больше `digits` значащих цифр, без «минус нуля»,
/// не длиннее 16 знаков. М-K-133.
#[must_use]
pub fn value_text(x: f64, digits: u32) -> String {
    let x = if x.abs() < TINY { 0.0 } else { x };
    let mut d = digits.clamp(1, 15);
    loop {
        let text = general(x, d);
        if text.len() <= MAX_VALUE_LEN || d == 1 {
            return text;
        }
        d -= 1;
    }
}

/// Кратчайшая запись, которая читается в то же число; длиннее 16 знаков — с
/// меньшим числом цифр. Так значение узла сетки попадает в поле буквы (М-H-019,
/// FR-RTH-007).
#[must_use]
pub fn shortest_text(x: f64) -> String {
    let shortest = format!("{x:e}");
    let digits = shortest.bytes().take_while(|b| *b != b'e').filter(u8::is_ascii_digit);
    // не больше 17 цифр
    let mut d = digits.count() as u32;
    loop {
        let text = plain_or_exponent(x, d, 15);
        if text.len() <= MAX_VALUE_LEN || d == 1 {
            return text;
        }
        d -= 1;
    }
}

/// Общий формат: порядок пишется, если он меньше −4 или не меньше числа цифр.
fn general(x: f64, digits: u32) -> String {
    plain_or_exponent(x, digits, digits.cast_signed())
}

/// Первые `digits` цифр |x| и порядок первой из них: половина — от нуля, по
/// точному значению f64 (М-I-003). Число не ноль.
pub(crate) fn rounded(x: f64, digits: u32) -> (Vec<u8>, i32) {
    // У f64 не больше 767 значащих цифр: запись точна
    let text = format!("{:.780e}", x.abs());
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent = exponent.parse().unwrap_or(0);
    let all: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).collect();
    let keep = digits as usize;
    let mut kept = all[..keep.min(all.len())].to_vec();
    if all.get(keep).is_none_or(|d| *d < b'5') {
        return (kept, exponent);
    }
    for d in kept.iter_mut().rev() {
        if *d < b'9' {
            *d += 1;
            return (kept, exponent);
        }
        *d = b'0';
    }
    kept.insert(0, b'1');
    kept.pop();
    (kept, exponent + 1)
}

/// `digits` значащих цифр без хвостовых нулей; порядок — вне `−4…limit−1`.
fn plain_or_exponent(x: f64, digits: u32, limit: i32) -> String {
    if x == 0.0 {
        return "0".to_owned();
    }
    let (mut kept, exponent) = rounded(x, digits);
    while kept.len() > 1 && kept.last() == Some(&b'0') {
        kept.pop();
    }
    let digits: String = kept.iter().map(|&b| char::from(b)).collect();
    let sign = if x < 0.0 { "-" } else { "" };
    if !(-4..limit).contains(&exponent) {
        let (first, rest) = digits.split_at(1);
        let point = if rest.is_empty() { "" } else { "." };
        return format!("{sign}{first}{point}{rest}e{exponent}");
    }
    // порядок лежит в −4…14
    let whole = usize::try_from(exponent + 1).unwrap_or(0);
    if whole == 0 {
        let zeros = "0".repeat(exponent.unsigned_abs() as usize - 1);
        return format!("{sign}0.{zeros}{digits}");
    }
    if digits.len() <= whole {
        return format!("{sign}{digits:0<whole$}");
    }
    let (left, right) = digits.split_at(whole);
    format!("{sign}{left}.{right}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(text: &str) -> NumberText {
        NumberText::parse(text).unwrap()
    }
    fn range(from: &str, to: &str) -> Range {
        Range::new(&number(from), &number(to)).unwrap().unwrap()
    }
    fn at(r: &Range, value: &str) -> u32 {
        r.position(&number(value).number())
    }

    #[test]
    fn m_k_130_value_and_position() {
        let r = range("10", "20");
        let values = [0, 100, 200, 300].map(|p| r.value(p).unwrap());
        assert_eq!(values, [10.0, 15.0, 20.0, 20.0]);
        let down = range("10", "5");
        assert_eq!(down.value(100).unwrap(), 7.5);
        assert_eq!((at(&down, "15"), at(&down, "7.5"), at(&down, "0")), (0, 100, 200));
        // 0,35/20·200 = 7/2: половина к чётному, в f64 вышло бы 3
        assert_eq!(at(&range("0", "20"), "0.35"), 4);
        assert_eq!(at(&range("10000", "10020"), "10000.35"), 4);
        assert_eq!(at(&range("0", "20"), "0.25"), 2);
        assert_eq!(Range::new(&number("1"), &number("1.0")).unwrap(), None);
        assert_eq!(Range::new(&number(""), &number("0")).unwrap(), None);
    }

    #[test]
    fn m_k_130_every_position_returns() {
        for (from, to) in [("0", "1"), ("-3", "7"), ("5", "-5"), ("1e-9", "3e-9"), ("0.1", "0.3")] {
            let r = range(from, to);
            for p in 0..=STEPS {
                let text = r.text(p).unwrap();
                assert_eq!(at(&r, &text), p, "{from}…{to}: {p} → {text}");
                assert!(r.contains(&number(&text).number()), "{from}…{to}: {text}");
            }
        }
    }

    #[test]
    fn m_k_131_default_range() {
        let of = |t: &str| default_range(&number(t).number());
        assert_eq!(of("4"), ["2", "6"]);
        assert_eq!(of("-4"), ["-6", "-2"]);
        assert_eq!(of(""), ["0", "1"]);
        assert_eq!(of("0.2"), ["0.1", "0.3"]);
        assert_eq!(of("1.7e308"), ["8.5e307", "1.7e308"]);
        for t in ["123456789.123456", "-1.23456789e-77", "0.73"] {
            let ends = of(t);
            assert!(ends.iter().all(|e| NumberText::parse(e).is_ok()), "{ends:?}");
        }
    }

    #[test]
    fn m_k_132_digits() {
        assert_eq!(range("5", "15").digits(10.0), 4);
        assert_eq!(range("500", "1500").digits(1000.0), 4);
        assert_eq!(range("1", "1.00001").digits(1.0), 9);
        assert_eq!(range("10000000000", "10000000001").digits(1e10), 12);
        // r = 1000 ровно: ⌈lg r⌉ = 3
        assert_eq!(range("0", "1").digits(5.0), 4);
        assert_eq!(range("0", "1").digits(5.000_001), 5);
    }

    #[test]
    fn m_k_133_text() {
        let table = [
            (0.5, 6, "0.5"),
            (0.0, 6, "0"),
            (-1e-320, 6, "0"),
            (-0.25, 6, "-0.25"),
            (1234.5678, 6, "1234.57"),
            (100.0, 6, "100"),
            (0.05, 4, "0.05"),
            (1.5e-5, 6, "1.5e-5"),
            (1e20, 6, "1e20"),
            (1e-4, 4, "0.0001"),
            (12345.0, 4, "1.235e4"),
            (-0.125, 2, "-0.13"),
            (2.675, 3, "2.67"),
            (999_999.6, 6, "1e6"),
        ];
        for (x, d, want) in table {
            assert_eq!(value_text(x, d), want, "{x}");
        }
        let long = value_text(-1.234_567_890_123_45e-100, 15);
        assert!(long.len() <= 16 && long.ends_with("e-100"), "{long}");
    }

    #[test]
    fn shortest_text_fits_the_field() {
        let table = [
            (0.3, "0.3"),
            (0.1 + 0.2, "0.30000000000000"),
            (-12.5, "-12.5"),
            (1e15, "1e15"),
            (123_456_789_012_345.0, "123456789012345"),
        ];
        for (x, want) in table {
            let got = shortest_text(x);
            assert!(got.len() <= MAX_VALUE_LEN, "{got}");
            assert_eq!(got.parse::<f64>().unwrap(), want.parse::<f64>().unwrap(), "{got}");
        }
        assert_eq!(shortest_text(0.0), "0");
        assert_eq!(shortest_text(-0.0), "0");
    }
}
