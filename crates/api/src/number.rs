//! Запись числа для экрана (М-K-121, М-I-003, М-I-013): округление половины —
//! от нуля по точному значению f64, знак минуса U+2212, десятичный знак — по
//! языку. Файлы пишутся с точкой и дефисом другим кодом: здесь только экран.

use serde::{Deserialize, Serialize};

/// Язык интерфейса.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Lang {
    /// Русский: запятая.
    Ru,
    /// Английский: точка.
    En,
}

/// Единица величины. Текст единицы — в словаре.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Unit {
    /// Безразмерная или в единицах сигналов схемы.
    None,
    /// рад/с.
    RadPerS,
    /// 1/с.
    PerS,
    /// дБ.
    #[serde(rename = "dB")]
    DB,
    /// Градусы.
    Deg,
    /// Радианы.
    Rad,
    /// Секунды.
    S,
    /// Проценты.
    Percent,
}

/// Сколько цифр показывать. Выбирает ядро.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum NumberFormat {
    /// Значащие цифры без хвостовых нулей.
    Significant {
        /// Сколько: 1…17.
        digits: u32,
    },
    /// Знаки после точки, нули сохраняются.
    Fixed {
        /// Сколько: 0…17.
        digits: u32,
    },
    /// Кратчайшая запись, которая читается в то же f64.
    Shortest,
}

/// Величина: число, порядок сверх f64, единица и формат. Равна n·10^exp10.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Value {
    /// Конечное число.
    pub n: f64,
    /// Десятичный порядок для чисел вне f64: определители Гурвица доходят до
    /// 10⁸⁴³ (М-D-012).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub exp10: Option<i32>,
    /// Единица.
    pub unit: Unit,
    /// Запись.
    pub format: NumberFormat,
}

impl Value {
    /// Значение с `digits` значащими цифрами.
    #[must_use]
    pub const fn significant(n: f64, unit: Unit, digits: u32) -> Self {
        Self { n, exp10: None, unit, format: NumberFormat::Significant { digits } }
    }

    /// Значение с `digits` знаками после точки.
    #[must_use]
    pub const fn fixed(n: f64, unit: Unit, digits: u32) -> Self {
        Self { n, exp10: None, unit, format: NumberFormat::Fixed { digits } }
    }
}

/// Больше цифр у f64 не бывает нужно ни одному формату.
const MAX_DIGITS: u32 = 17;
/// Показатели, при которых значащие цифры пишутся без порядка.
const PLAIN: core::ops::Range<i32> = -4..15;

/// |n| точно: цифры без ведущих нулей и порядок первой из них; ноль — пусто.
fn exact(n: f64) -> (Vec<u8>, i32) {
    // Ниже 2⁻¹⁰⁷⁴ у f64 разрядов нет, поэтому 1074 знака дают точное значение.
    let text = format!("{:.1074}", n.abs());
    let (whole, frac) = text.split_once('.').unwrap_or((&text, ""));
    let digits: Vec<u8> = whole.bytes().chain(frac.bytes()).map(|b| b - b'0').collect();
    let Some(first) = digits.iter().position(|&d| d != 0) else { return (Vec::new(), 0) };
    let last = digits.iter().rposition(|&d| d != 0).unwrap_or(first);
    // длина не больше 309 + 1074
    let exponent = whole.len() as i32 - 1 - first as i32;
    (digits[first..=last].to_vec(), exponent)
}

/// Округлить до `keep` первых цифр, половина — от нуля. Возвращает ровно
/// `keep` цифр и новый порядок; `keep` ≤ 0 — цифр не остаётся, но перенос
/// возможен.
fn round(digits: &[u8], exponent: i32, keep: i32) -> (Vec<u8>, i32) {
    if keep < 0 {
        return (Vec::new(), exponent);
    }
    let keep = keep.unsigned_abs() as usize;
    let up = digits.get(keep).is_some_and(|&d| d >= 5);
    let mut kept: Vec<u8> =
        digits.iter().copied().chain(core::iter::repeat(0)).take(keep).collect();
    if !up {
        return (kept, exponent);
    }
    for d in kept.iter_mut().rev() {
        if *d < 9 {
            *d += 1;
            return (kept, exponent);
        }
        *d = 0;
    }
    kept.insert(0, 1);
    (kept, exponent + 1)
}

fn push(out: &mut String, digits: &[u8]) {
    out.extend(digits.iter().map(|&d| char::from(b'0' + d)));
}

/// Обычная запись: `digits` начинаются с порядка `exponent`, после точки —
/// `places` знаков.
fn plain(digits: &[u8], exponent: i32, places: usize) -> String {
    let mut out = String::new();
    let whole = usize::try_from(exponent + 1).unwrap_or(0);
    let get = |i: usize| digits.get(i).copied().unwrap_or(0);
    if whole == 0 {
        out.push('0');
    } else {
        push(&mut out, &(0..whole).map(get).collect::<Vec<_>>());
    }
    if places > 0 {
        out.push('.');
        let lead = usize::try_from(-(exponent + 1)).unwrap_or(0);
        let tail: Vec<u8> =
            (0..places).map(|i| if i < lead { 0 } else { get(whole + i - lead) }).collect();
        push(&mut out, &tail);
    }
    out
}

fn trim(digits: &mut Vec<u8>) {
    while digits.len() > 1 && digits.last() == Some(&0) {
        digits.pop();
    }
}

fn significant(n: f64, extra: i32, digits: u32) -> String {
    let (all, exponent) = exact(n);
    if all.is_empty() {
        return "0".to_owned();
    }
    let (mut kept, e) = round(&all, exponent, digits.clamp(1, MAX_DIGITS).cast_signed());
    trim(&mut kept);
    let e = e.saturating_add(extra);
    if PLAIN.contains(&e) {
        // PLAIN ограничивает e, длина не больше 17
        let places = usize::try_from(kept.len() as i32 - 1 - e).unwrap_or(0);
        return plain(&kept, e, places);
    }
    let mut out = String::new();
    push(&mut out, &kept[..1]);
    if kept.len() > 1 {
        out.push('.');
        push(&mut out, &kept[1..]);
    }
    out.push('E');
    out.push_str(&e.to_string());
    out
}

fn fixed(n: f64, digits: u32) -> String {
    let places = digits.min(MAX_DIGITS);
    let (all, exponent) = exact(n);
    // приведение точно: порядок f64 не больше 308, знаков не больше 17
    let (kept, e) = round(&all, exponent, exponent + 1 + places.cast_signed());
    if kept.iter().all(|&d| d == 0) {
        return "0".to_owned();
    }
    plain(&kept, e, places as usize)
}

/// Знаки экрана: минус U+2212 и десятичный знак языка.
#[must_use]
pub fn localize(text: &str, lang: Lang) -> String {
    text.chars()
        .map(|c| match c {
            '-' => '\u{2212}',
            '.' if lang == Lang::Ru => ',',
            other => other,
        })
        .collect()
}

/// Строка величины без единицы. `None` — число не конечно: такое значение
/// обязано остаться причиной, а не строкой (М-I-005).
#[must_use]
pub fn format_value(value: &Value, lang: Lang) -> Option<String> {
    if !value.n.is_finite() {
        return None;
    }
    let extra = value.exp10.unwrap_or(0);
    let body = match value.format {
        NumberFormat::Significant { digits } => significant(value.n, extra, digits),
        // У чисел с порядком сверх f64 знаков после точки не бывает.
        NumberFormat::Fixed { .. } if extra != 0 => significant(value.n, extra, 6),
        NumberFormat::Fixed { digits } => fixed(value.n, digits),
        NumberFormat::Shortest => shortest(value.n, extra),
    };
    let sign = if value.n < 0.0 && body != "0" { "-" } else { "" };
    Some(localize(&format!("{sign}{body}"), lang))
}

fn shortest(n: f64, extra: i32) -> String {
    // `{:e}` печатает кратчайшие цифры, которые читаются в то же f64
    let text = format!("{:e}", n.abs());
    let digits = text.split('e').next().unwrap_or("").bytes().filter(u8::is_ascii_digit).count();
    // не больше 17
    significant(n, extra, digits as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn sig(n: f64, digits: u32) -> String {
        format_value(&Value::significant(n, Unit::None, digits), Lang::En).unwrap()
    }
    fn fix(n: f64, digits: u32) -> String {
        format_value(&Value::fixed(n, Unit::None, digits), Lang::En).unwrap()
    }

    /// Контрольные числа М-K-121.
    #[test]
    fn panel_numbers() {
        assert_eq!(sig(0.504_580_036_590, 5), "0.50458");
        assert_eq!(fix(24.205_928_317_3, 1), "24.2");
        assert_eq!(sig(10.184_895_116_402, 5), "10.185");
        assert_eq!(sig(2.680_141_389_571, 5), "2.6801");
        assert_eq!(sig(2.0_f64.sqrt(), 6), "1.41421");
        assert_eq!(sig(core::f64::consts::FRAC_2_PI, 6), "0.63662");
    }

    /// Контрольные числа М-I-003 и М-I-013: половина — от нуля, но по точному f64.
    #[test]
    fn half_goes_away_from_zero() {
        assert_eq!(fix(2.5, 0), "3");
        assert_eq!(fix(-2.5, 0), "\u{2212}3");
        assert_eq!(fix(0.5, 0), "1");
        assert_eq!(fix(2.675, 2), "2.67");
        assert_eq!(fix(13.1715, 3), "13.171");
        assert_eq!(fix(0.0195, 3), "0.019");
        assert_eq!(fix(0.125, 2), "0.13");
        assert_eq!(fix(9.96, 1), "10.0");
        assert_eq!(fix(123_456.789, 2), "123456.79");
        assert_eq!(sig(0.5, 5), "0.5");
        assert_eq!(sig(999_999.5, 6), "1000000");
    }

    #[test]
    fn zero_has_no_sign_and_no_tail() {
        for n in [0.0, -0.0, -0.001, 1e-300] {
            assert_eq!(fix(n, 2), "0", "{n}");
        }
        assert_eq!(sig(-0.0, 5), "0");
    }

    #[test]
    fn exponent_and_language() {
        assert_eq!(sig(1e-7, 5), "1E\u{2212}7");
        assert_eq!(sig(1.5e15, 5), "1.5E15");
        assert_eq!(sig(1.5e14, 5), "150000000000000");
        assert_eq!(sig(1e-4, 5), "0.0001");
        let v = Value { exp10: Some(843), ..Value::significant(-1.25, Unit::None, 6) };
        assert_eq!(format_value(&v, Lang::Ru).unwrap(), "\u{2212}1,25E843");
        assert_eq!(format_value(&Value::significant(f64::NAN, Unit::None, 5), Lang::Ru), None);
    }

    fn plain_text(s: &str) -> f64 {
        s.replace('\u{2212}', "-").parse().unwrap()
    }

    proptest! {
        #[test]
        fn shortest_round_trips(n in proptest::num::f64::ANY) {
            prop_assume!(n.is_finite());
            let v = Value { n, exp10: None, unit: Unit::None, format: NumberFormat::Shortest };
            let back = plain_text(&format_value(&v, Lang::En).unwrap());
            prop_assert_eq!(back, n);
        }

        /// Семнадцать цифр читаются в то же число, а меньше — не дальше половины
        /// последнего разряда.
        #[test]
        fn significant_is_nearest(n in -1e12..1e12_f64, digits in 1_u32..12) {
            prop_assert_eq!(plain_text(&sig(n, 17)), n);
            let back = plain_text(&sig(n, digits));
            let limit = n.abs() * tay4_core::math::pow10i(1 - digits.cast_signed()) * 0.500_001;
            prop_assert!((back - n).abs() <= limit, "{} {}", back, n);
        }
    }
}
