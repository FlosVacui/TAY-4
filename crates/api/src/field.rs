//! Проверка и запись поля ввода: М-V-001, М-V-003, М-V-004. Одно правило для
//! окна и сеанса. Разбирает число и букву `tay4-control`, здесь — пределы поля и
//! коды причин.

use serde::{Deserialize, Serialize};

use tay4_control::{EntryReason, Letter, Value};

use crate::problem::{Place, Problem, ReasonCode};

/// Что допустимо в поле.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FieldRule {
    /// Какие буквы можно ввести вместо числа.
    pub letters: LetterRule,
    /// Требование к числу.
    pub number: NumberRule,
    /// Пустое поле: `true` — допустимо и хранится пустым.
    pub empty: bool,
}

/// Буквы, допустимые в поле.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum LetterRule {
    /// Только число.
    None,
    /// A и B: звенья W, R, H, G и нелинейность.
    Ab,
    /// A, B, C и D: воздействия.
    Abcd,
}

/// Требование к числу в поле.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum NumberRule {
    /// Любое конечное.
    Any,
    /// Больше нуля.
    Positive,
    /// Не меньше нуля (t_рег, М-V-007).
    NonNegative,
    /// Целое от `min` до `max`.
    Integer {
        /// Наименьшее.
        min: i32,
        /// Наибольшее.
        max: i32,
    },
}

/// Принятое поле: строка для файла и число.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FieldValue {
    /// Что хранить: нормализованная запись с точкой, буква или пусто.
    pub stored: String,
    /// Число; у буквы и пустого поля — 0.
    pub number: f64,
}

/// Проверить черновик поля.
///
/// # Errors
/// [`Problem`] с местом `at.char` (с единицы; может указывать за конец строки).
pub fn check_field(draft: &str, rule: &FieldRule) -> Result<FieldValue, Problem> {
    let refuse = |char: usize, reason: ReasonCode| {
        let char = u32::try_from(char).unwrap_or(u32::MAX);
        let place = Place { char: Some(char), ..Place::default() };
        Problem::field(reason).at(place)
    };
    let value = Value::entry(draft).map_err(|e| refuse(e.position, entry_reason(e.reason)))?;
    let stored = value.text().to_owned();
    let number = match &value {
        Value::Letter(letter) => {
            let allowed = match rule.letters {
                LetterRule::None => false,
                LetterRule::Ab => matches!(letter, Letter::A | Letter::B),
                LetterRule::Abcd => true,
            };
            if !allowed {
                return Err(refuse(1, ReasonCode::LetterNotAllowed));
            }
            0.0
        }
        Value::Number(_) if stored.is_empty() => {
            if !rule.empty {
                return Err(refuse(1, ReasonCode::Incomplete));
            }
            0.0
        }
        Value::Number(n) => {
            let x = n.number().value();
            check_number(x, rule.number).map_err(|reason| refuse(1, reason))?;
            x
        }
    };
    Ok(FieldValue { stored, number })
}

fn entry_reason(reason: EntryReason) -> ReasonCode {
    match reason {
        EntryReason::UnexpectedChar => ReasonCode::UnexpectedChar,
        EntryReason::Incomplete => ReasonCode::Incomplete,
        EntryReason::Overflow => ReasonCode::Overflow,
        // Новая причина ядра: см. тест таблицы отказов
        _ => ReasonCode::NotANumber,
    }
}

fn check_number(v: f64, rule: NumberRule) -> Result<(), ReasonCode> {
    match rule {
        NumberRule::Any => Ok(()),
        NumberRule::Positive if v > 0.0 => Ok(()),
        NumberRule::Positive => Err(ReasonCode::NotPositive),
        NumberRule::NonNegative if v >= 0.0 => Ok(()),
        NumberRule::NonNegative => Err(ReasonCode::Negative),
        NumberRule::Integer { .. } if v.fract() != 0.0 => Err(ReasonCode::NotInteger),
        NumberRule::Integer { min, max } if v < f64::from(min) || v > f64::from(max) => {
            Err(ReasonCode::OutOfRange)
        }
        NumberRule::Integer { .. } => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANY: FieldRule =
        FieldRule { letters: LetterRule::Abcd, number: NumberRule::Any, empty: true };

    fn code(p: &Problem) -> u32 {
        p.at.as_ref().and_then(|a| a.char).unwrap()
    }

    /// Таблица М-V-003, все строки.
    #[test]
    fn table_of_normal_forms() {
        let table = [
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
            ("A", "A", 0.0),
            ("b", "B", 0.0),
        ];
        for (draft, stored, number) in table {
            let got = check_field(draft, &ANY).unwrap();
            assert_eq!((got.stored.as_str(), got.number), (stored, number), "{draft:?}");
            assert!(!got.number.is_sign_negative() || got.number != 0.0, "{draft:?}: минус ноль");
        }
    }

    /// Отказы М-V-003 и М-V-004 с местом ошибки.
    #[test]
    fn table_of_refusals() {
        let table = [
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
            ("\u{FF11}", 1),
            ("1_0", 2),
        ];
        for (draft, at) in table {
            assert_eq!(code(&check_field(draft, &ANY).unwrap_err()), at, "{draft:?}");
        }
    }

    #[test]
    fn rules_of_the_field() {
        let rule = |letters, number, empty| FieldRule { letters, number, empty };
        let reason = |draft, r: &FieldRule| check_field(draft, r).unwrap_err().reason.unwrap();
        let ab = rule(LetterRule::Ab, NumberRule::Any, true);
        assert_eq!(check_field("B", &ab).unwrap().stored, "B");
        assert_eq!(reason("C", &ab), ReasonCode::LetterNotAllowed);
        let positive = rule(LetterRule::None, NumberRule::Positive, false);
        assert_eq!(reason("", &positive), ReasonCode::Incomplete);
        assert_eq!(reason("0", &positive), ReasonCode::NotPositive);
        assert_eq!(reason("A", &positive), ReasonCode::LetterNotAllowed);
        let settle = rule(LetterRule::None, NumberRule::NonNegative, true);
        assert_eq!(reason("-1", &settle), ReasonCode::Negative);
        assert_eq!(check_field("0", &settle).unwrap().number, 0.0);
        let whole = rule(LetterRule::None, NumberRule::Integer { min: 2, max: 8 }, false);
        assert_eq!(reason("2.5", &whole), ReasonCode::NotInteger);
        assert_eq!(reason("9", &whole), ReasonCode::OutOfRange);
        assert_eq!(check_field("8", &whole).unwrap().number, 8.0);
    }

    /// Нормальная запись второй раз не меняется, а длинный ввод обрезается.
    #[test]
    fn normal_form_is_stable() {
        for draft in ["-.123456", "1e-005", "00.50", "12345678901234567890"] {
            let once = check_field(draft, &ANY).unwrap();
            assert!(once.stored.len() <= tay4_control::value::MAX_VALUE_LEN);
            assert_eq!(check_field(&once.stored, &ANY).unwrap(), once);
        }
    }
}
