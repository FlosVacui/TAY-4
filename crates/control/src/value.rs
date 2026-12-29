//! Значение параметра: пусто, буква A–D или число (М-V-001, М-V-003, М-V-004,
//! М-V-014).
//!
//! Число хранится парой «текст и разбор». Текст нужен файлу и сеткам: узлы и
//! границы интервалов считаются по точной десятичной записи (М-F-002, О-16), а
//! в f64 она уже потеряна.

use tay4_core::poly::RBig;

/// Наибольшая длина значения, знаков. М-V-001.
pub const MAX_VALUE_LEN: usize = 16;

/// Буква вместо числа. FR-INP-012.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Letter {
    /// A.
    A,
    /// B.
    B,
    /// C.
    C,
    /// D (в спецификациях — D_б, чтобы не путать с многочленом).
    D,
}

impl Letter {
    /// Все буквы по порядку.
    pub const ALL: [Self; 4] = [Self::A, Self::B, Self::C, Self::D];

    /// Буква одним знаком.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
        }
    }

    /// Буква по тексту; регистр значим. М-V-001.
    #[must_use]
    pub fn from_text(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.text() == text)
    }
}

/// Десятичная запись ±digits·10^exp10.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Decimal {
    negative: bool,
    digits: u64,
    exp10: i32,
}

/// Число для расчёта: конечное f64 и, если оно пришло из текста, точная
/// десятичная запись. М-F-002, М-V-014.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scalar {
    value: f64,
    decimal: Option<Decimal>,
}

impl Scalar {
    /// Ноль.
    pub const ZERO: Self = Self::finite(0.0);

    /// Заведомо конечное число без текста.
    pub(crate) const fn finite(value: f64) -> Self {
        Self { value, decimal: None }
    }

    /// Число так, как его печатают: 0.1 — это 1/10, а не двоичное отношение.
    /// Кратчайшая запись (М-I-015) бывает и длиннее поля в 16 знаков. Для модуля
    /// Python: там 0.1 и '0.1' — одно и то же.
    ///
    /// # Errors
    /// [`tay4_core::Error::NotFinite`].
    pub fn printed(x: f64) -> tay4_core::Result<Self> {
        let number = Self::try_from(x)?;
        // Цифр не больше 17, порядок обязателен: запись разбирается всегда
        Ok(parse_number(&crate::tables::number::exponential(number.value)).unwrap_or(number))
    }

    /// Ближайшее f64. Минус-ноль хранится как ноль.
    #[must_use]
    pub const fn value(&self) -> f64 {
        self.value
    }

    /// Точное значение: десятичная дробь текста, а без текста — двоичное
    /// отношение f64. М-F-002.
    ///
    /// Число, которое в f64 стало нулём ('1e-324'), — ноль и здесь (М-V-004,
    /// шаг 5). Поэтому показатель степени ограничен и счёт всегда короткий.
    #[must_use]
    pub fn exact(&self) -> RBig {
        match self.decimal {
            Some(d) if self.value != 0.0 => {
                let m = RBig::from(d.digits) * RBig::from(10).pow(d.exp10 as isize);
                if d.negative { -m } else { m }
            }
            // отказ возможен только у NaN и ∞, а их здесь нет
            _ => RBig::try_from(self.value).unwrap_or(RBig::ZERO),
        }
    }
}

impl TryFrom<f64> for Scalar {
    type Error = tay4_core::Error;

    /// Число без текста: узел сетки, положение ползунка.
    fn try_from(x: f64) -> tay4_core::Result<Self> {
        // −0 + 0 = +0
        if x.is_finite() { Ok(Self::finite(x + 0.0)) } else { Err(tay4_core::Error::NotFinite) }
    }
}

/// Отказ разбора значения из файла. `variant-v3.md`, разделы 3 и 7.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueError {
    /// Длиннее [`MAX_VALUE_LEN`] знаков.
    TooLong,
    /// Не число и не буква, пробел с краю или число вне диапазона f64.
    NotNumber,
}

/// Почему поле не принято. М-V-004, шаги 4 и 5.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EntryReason {
    /// На этом месте такой знак недопустим: `1x`, `+5`; буква там, где нужно
    /// число.
    UnexpectedChar,
    /// Запись оборвана: `1e`, `-`, `.`.
    Incomplete,
    /// Число больше предела f64.
    Overflow,
}

/// Отказ фиксации поля ввода: место ошибки с единицы и причина. М-V-004.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryError {
    /// Позиция знака, на который встаёт курсор; за концом строки — длина + 1.
    pub position: usize,
    /// Причина.
    pub reason: EntryReason,
}

/// Состояние автомата грамматики М-V-001.
#[derive(Clone, Copy, PartialEq)]
enum State {
    Start,
    Sign,
    Int,
    Dot,
    Frac,
    Exp,
    ExpSign,
    ExpDigits,
}

impl State {
    fn next(self, c: char) -> Option<Self> {
        use State::{Dot, Exp, ExpDigits, ExpSign, Frac, Int, Sign, Start};
        let digit = c.is_ascii_digit();
        match self {
            Start if c == '-' => Some(Sign),
            Start | Sign | Int if digit => Some(Int),
            Start | Sign if c == '.' => Some(Dot),
            Int if c == '.' => Some(Frac),
            Dot | Frac if digit => Some(Frac),
            Int | Frac if c == 'e' || c == 'E' => Some(Exp),
            Exp if c == '+' || c == '-' => Some(ExpSign),
            Exp | ExpSign | ExpDigits if digit => Some(ExpDigits),
            _ => None,
        }
    }

    fn accepts(self) -> bool {
        matches!(self, Self::Int | Self::Frac | Self::ExpDigits)
    }
}

/// Разбор числа по М-V-001; отказ — по М-V-004, шаги 4 и 5.
fn parse_number(t: &str) -> Result<Scalar, EntryError> {
    let fail = |position, reason| EntryError { position, reason };
    let mut state = State::Start;
    let mut d = Decimal { negative: false, digits: 0, exp10: 0 };
    let (mut exp, mut exp_negative) = (0_i32, false);
    for (i, c) in t.chars().enumerate() {
        let next = state.next(c).ok_or(fail(i + 1, EntryReason::UnexpectedChar))?;
        match (next, c.to_digit(10)) {
            // не больше 17 цифр: в u64 помещаются
            (State::Int | State::Frac, Some(x)) => {
                d.digits = d.digits.saturating_mul(10).saturating_add(x.into());
                d.exp10 -= i32::from(next == State::Frac);
            }
            (State::ExpDigits, Some(x)) => {
                exp = exp.saturating_mul(10).saturating_add(x.cast_signed());
            }
            (State::Sign, _) => d.negative = true,
            (State::ExpSign, _) => exp_negative = c == '-',
            _ => {}
        }
        state = next;
    }
    let len = t.chars().count();
    if !state.accepts() {
        return Err(fail(len + 1, EntryReason::Incomplete));
    }
    d.exp10 = d.exp10.saturating_add(if exp_negative { -exp } else { exp });
    // Разбор Rust округляет верно и не зависит от ОС; грамматика шире нашей.
    match t.parse::<f64>() {
        Ok(x) if x.is_finite() => Ok(Scalar { value: x + 0.0, decimal: Some(d) }),
        _ => Err(fail(len, EntryReason::Overflow)),
    }
}

/// Число вместе с текстом. Пустой текст — ноль. М-V-001, М-V-014.
#[derive(Clone, Debug, PartialEq)]
pub struct NumberText {
    text: String,
    number: Scalar,
}

impl Default for NumberText {
    fn default() -> Self {
        Self { text: String::new(), number: Scalar::ZERO }
    }
}

impl From<Scalar> for NumberText {
    /// Число, у которого текста не было, — для расчёта. Текст — кратчайшая запись с
    /// порядком; он бывает длиннее [`MAX_VALUE_LEN`], поэтому в файл не годится.
    fn from(number: Scalar) -> Self {
        Self { text: crate::tables::number::exponential(number.value), number }
    }
}

impl NumberText {
    /// Число из файла: текст хранится как есть, без нормализации. М-V-001;
    /// `variant-v3.md`, раздел 5.
    ///
    /// # Errors
    /// [`ValueError`]; буква здесь — тоже не число.
    pub fn parse(text: &str) -> Result<Self, ValueError> {
        if text.chars().count() > MAX_VALUE_LEN {
            return Err(ValueError::TooLong);
        }
        if text.is_empty() {
            return Ok(Self::default());
        }
        let number = parse_number(text).map_err(|_| ValueError::NotNumber)?;
        Ok(Self { text: text.to_owned(), number })
    }

    /// Фиксация поля, где буквы не допускаются («Значения»). М-V-004, М-V-014.
    ///
    /// # Errors
    /// [`EntryError`] с позицией знака.
    pub fn entry(field: &str) -> Result<Self, EntryError> {
        let t = field_text(field);
        if t.is_empty() {
            return Ok(Self::default());
        }
        let number = parse_number(&t)?;
        Ok(Self { text: normalize(&t), number })
    }

    /// Текст, как он пойдёт в файл.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Число для расчёта.
    #[must_use]
    pub fn number(&self) -> Scalar {
        self.number
    }
}

/// Строка фиксации: первые 16 знаков, запятая → точка, без пробелов по краям.
/// М-V-004, шаг 1.
fn field_text(field: &str) -> String {
    let t: String =
        field.chars().take(MAX_VALUE_LEN).map(|c| if c == ',' { '.' } else { c }).collect();
    t.trim_matches(|c| c <= ' ').to_owned()
}

/// Нормализация принятого числа. М-V-003, шаги 3–9.
fn normalize(t: &str) -> String {
    let (mantissa, exp) = match t.find(['e', 'E']) {
        Some(i) => (&t[..i], format!("e{}", &t[i + 1..])),
        None => (t, String::new()),
    };
    let (sign, mantissa) = mantissa.strip_prefix('-').map_or(("", mantissa), |m| ("-", m));
    let mut m = mantissa.trim_start_matches('0');
    if m.contains('.') {
        m = m.trim_end_matches('0');
    }
    m = m.strip_suffix('.').unwrap_or(m);
    let nonzero = m.contains(|c: char| ('1'..='9').contains(&c));
    let zero = if m.is_empty()
        || (m.starts_with('.') && sign.len() + m.len() + exp.len() < MAX_VALUE_LEN)
    {
        "0"
    } else {
        ""
    };
    format!("{}{zero}{m}{exp}", if nonzero { sign } else { "" })
}

/// Значение параметра звена. М-V-001, М-V-005.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Число; пустое поле — ноль с пустым текстом.
    Number(NumberText),
    /// Буква: значение подставит сборка (М-B-014).
    Letter(Letter),
}

impl Default for Value {
    fn default() -> Self {
        Self::Number(NumberText::default())
    }
}

impl From<Letter> for Value {
    fn from(letter: Letter) -> Self {
        Self::Letter(letter)
    }
}

impl Value {
    /// Значение из файла: текст хранится как есть. Пробелы по краям не
    /// допускаются: их снимает чтение старых форматов. М-V-001.
    ///
    /// # Errors
    /// [`ValueError`].
    pub fn parse(text: &str) -> Result<Self, ValueError> {
        Letter::from_text(text)
            .map_or_else(|| NumberText::parse(text).map(Self::Number), |l| Ok(Self::Letter(l)))
    }

    /// Фиксация поля ввода: разбор и нормализация. М-V-003, М-V-004.
    ///
    /// Строчная буква принимается как прописная (FR-INP-008). Какие буквы
    /// допустимы у позиции, решает фильтр поля (FR-INP-012).
    ///
    /// # Errors
    /// [`EntryError`] с позицией знака.
    pub fn entry(field: &str) -> Result<Self, EntryError> {
        Letter::from_text(&field_text(field).to_ascii_uppercase())
            .map_or_else(|| NumberText::entry(field).map(Self::Number), |l| Ok(Self::Letter(l)))
    }

    /// Текст, как он пойдёт в файл.
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            Self::Number(n) => n.text(),
            Self::Letter(l) => l.text(),
        }
    }

    /// Поле пусто?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text().is_empty()
    }

    /// Буква, если она задана.
    #[must_use]
    pub fn letter(&self) -> Option<Letter> {
        match self {
            Self::Number(_) => None,
            Self::Letter(l) => Some(*l),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Таблица М-V-003: ввод, хранимый текст, значение.
    const ACCEPTED: [(&str, &str, f64); 38] = [
        ("", "", 0.0),
        ("0", "0", 0.0),
        ("00", "0", 0.0),
        ("0.0", "0", 0.0),
        ("000", "0", 0.0),
        (".0", "0", 0.0),
        ("00.50", "0.5", 0.5),
        ("1.0", "1", 1.0),
        ("2.", "2", 2.0),
        (".5", "0.5", 0.5),
        (" 1.5 ", "1.5", 1.5),
        ("100", "100", 100.0),
        (".1234567", "0.1234567", 0.123_456_7),
        ("-0.5", "-0.5", -0.5),
        ("-00.5", "-0.5", -0.5),
        ("-.5", "-0.5", -0.5),
        ("-.123456", "-0.123456", -0.123_456),
        ("-.12345678901234", "-.12345678901234", -0.123_456_789_012_34),
        (".123456789012345", ".123456789012345", 0.123_456_789_012_345),
        ("-0", "0", 0.0),
        ("-0.0", "0", 0.0),
        ("-0e5", "0e5", 0.0),
        ("1e-3", "1e-3", 0.001),
        ("1E+3", "1e+3", 1000.0),
        (".5e2", "0.5e2", 50.0),
        ("0e-5", "0e-5", 0.0),
        ("00.5e-3", "0.5e-3", 0.0005),
        ("1e-005", "1e-005", 1e-5),
        ("1.23456789e-5", "1.23456789e-5", 1.234_567_89e-5),
        ("1e-324", "1e-324", 0.0),
        ("1,5", "1.5", 1.5),
        // М-V-014
        ("1e20", "1e20", 1e20),
        ("1e-9", "1e-9", 1e-9),
        ("-0.000000004", "-0.000000004", -4e-9),
        ("123456789012.5", "123456789012.5", 123_456_789_012.5),
        // обрезка до 16 знаков идёт до разбора
        ("1234567890123456789", "1234567890123456", 1_234_567_890_123_456.0),
        // ведущий нуль ставится, пока итог не длиннее 16 знаков
        (".12345678901234", "0.12345678901234", 0.123_456_789_012_34),
        ("10.0100", "10.01", 10.01),
    ];

    #[test]
    fn m_v_003_normalization() {
        for (field, text, x) in ACCEPTED {
            let v = NumberText::entry(field).unwrap();
            assert_eq!((v.text(), v.number().value()), (text, x), "{field:?}");
            assert!(v.number().value().is_sign_positive() || x < 0.0, "{field:?}: −0");
            // Повторный показ и OK ничего не меняют (М-V-014).
            let again = NumberText::entry(text).unwrap();
            assert_eq!((again.text(), again.number().value()), (text, x), "{field:?}");
            assert_eq!(Value::entry(field).unwrap(), Value::Number(v), "{field:?}");
        }
    }

    #[test]
    fn m_v_004_error_position() {
        let cases = [
            ("12ABC", 3),
            ("1.2.3", 4),
            ("1e2e3", 4),
            ("1e", 3),
            ("-", 2),
            ("e3", 1),
            (".", 2),
            ("-.", 3),
            (".e5", 2),
            ("-e5", 2),
            ("+5", 1),
            ("1e400", 5),
            ("-1e400", 6),
            ("1.8e308", 7),
            ("inf", 1),
            ("nan", 1),
            ("１", 1),
            ("1_0", 2),
            ("1e+", 4),
            ("1e+-5", 4),
            ("--1", 2),
            ("1 2", 2),
        ];
        for (field, position) in cases {
            let at = |e: EntryError| e.position;
            assert_eq!(NumberText::entry(field).map_err(at), Err(position), "{field:?}");
            assert_eq!(Value::entry(field).map_err(at), Err(position), "{field:?}");
            assert_eq!(Value::parse(field), Err(ValueError::NotNumber), "{field:?}");
        }
    }

    #[test]
    fn m_v_004_error_reason() {
        use EntryReason::{Incomplete, Overflow, UnexpectedChar};
        // По одной позиции причину не узнать: у `1x` и `1e400` это последний знак
        for (field, position, reason) in [
            ("1x", 2, UnexpectedChar),
            ("1e400", 5, Overflow),
            ("-1.8e308", 8, Overflow),
            ("1e", 3, Incomplete),
            ("-", 2, Incomplete),
            (".", 2, Incomplete),
            ("+5", 1, UnexpectedChar),
            ("1.2.3", 4, UnexpectedChar),
        ] {
            let want = Err(EntryError { position, reason });
            assert_eq!(NumberText::entry(field), want, "{field:?}");
            assert_eq!(Value::entry(field).map(|_| ()), want.map(|_| ()), "{field:?}");
        }
    }

    #[test]
    fn m_v_001_file_text_is_kept() {
        for text in ["00.50", "-0", "1E+3", "2.", ".5", "", "-1e-5"] {
            let v = Value::parse(text).unwrap();
            assert_eq!(v.text(), text);
            assert_eq!(v.is_empty(), text.is_empty());
            assert_eq!(v.letter(), None);
        }
        for bad in [" 1", "1 ", "1,5", "a", "E", "AB"] {
            assert_eq!(Value::parse(bad), Err(ValueError::NotNumber), "{bad:?}");
        }
        assert_eq!(Value::parse("12345678901234567"), Err(ValueError::TooLong));
        assert!(Value::parse("1234567890123456").is_ok());
        assert_eq!(NumberText::parse("A"), Err(ValueError::NotNumber));
        assert_eq!(Value::default().text(), "");
    }

    #[test]
    fn letters() {
        for (text, l) in ["A", "B", "C", "D"].into_iter().zip(Letter::ALL) {
            assert_eq!(Value::parse(text), Ok(l.into()));
            assert_eq!(Value::entry(&format!(" {} ", text.to_lowercase())), Ok(l.into()));
            assert_eq!(Value::from(l).text(), text);
            assert_eq!(Value::from(l).letter(), Some(l));
            assert!(!Value::from(l).is_empty());
        }
        // в поле «Значения» буква — не число
        let e = NumberText::entry("A").unwrap_err();
        assert_eq!((e.position, e.reason), (1, EntryReason::UnexpectedChar));
    }

    #[test]
    fn exact_value_is_the_decimal_text() {
        let exact = |t: &str| NumberText::parse(t).unwrap().number().exact();
        let ratio = |a: i64, b: u32| RBig::from(a) / RBig::from(b);
        assert_eq!(exact("0.1"), ratio(1, 10));
        assert_eq!(exact("-12.50e1"), ratio(-125, 1));
        assert_eq!(exact("3e-2"), ratio(3, 100));
        assert_eq!(exact("2.E+1"), ratio(20, 1));
        assert_eq!(exact(""), RBig::ZERO);
        // Показатель, который в f64 даёт ноль, памяти не занимает.
        for t in ["1e-324", "1e-99999999999", "0e99999999999", "0e-999999999999"] {
            assert_eq!(exact(t), RBig::ZERO, "{t}");
        }
        assert_eq!(exact("1e-323").to_f64().value(), 1e-323);
        // Без текста — двоичное отношение.
        let x = Scalar::try_from(0.1).unwrap();
        assert_eq!(x.exact(), RBig::try_from(0.1).unwrap());
        assert_ne!(x.exact(), ratio(1, 10));
        assert!(Scalar::try_from(-0.0).unwrap().value().is_sign_positive());
        assert_eq!(Scalar::try_from(f64::NAN), Err(tay4_core::Error::NotFinite));
        assert_eq!(Scalar::try_from(f64::INFINITY), Err(tay4_core::Error::NotFinite));
    }
}
