//! Число → строка: CSV командной строки (М-I-015), клетка таблицы (М-I-003,
//! М-I-013, М-I-014) и число с заданным количеством значащих цифр.

/// Кратчайшие цифры конечного числа, всегда с порядком: `1.5e-7`, `3e0`.
/// М-I-015.
pub(crate) fn exponential(x: f64) -> String {
    // Цифр у записи Rust наименьшее число, но из двух записей, одинаково близких
    // к точному значению, она берёт не чётную. Округление до того же числа цифр
    // даёт ближайшую, а при равенстве — чётную; у степеней двойки оно может
    // выйти за границу, и тогда верна первая.
    let short = format!("{:e}", x + 0.0);
    let count = short.bytes().take_while(|b| *b != b'e').filter(u8::is_ascii_digit).count();
    let nearest = format!("{:.*e}", count.saturating_sub(1), x + 0.0);
    if nearest.parse() == Ok(x) { nearest } else { short }
}

/// Кратчайшая запись, которая читается обратно в те же биты. М-I-015.
///
/// Запись с порядком — только если она строго короче. −0 — это «0». `None` — NaN
/// или бесконечность: поле остаётся пустым.
#[must_use]
pub fn shortest(x: f64) -> Option<String> {
    if !x.is_finite() {
        return None;
    }
    let scientific = exponential(x);
    let Some((mantissa, exponent)) = scientific.split_once('e') else { return Some(scientific) };
    let sign = if x < 0.0 { "-" } else { "" };
    let digits: String = mantissa.bytes().filter(u8::is_ascii_digit).map(char::from).collect();
    let e: i32 = exponent.parse().unwrap_or(0);
    let count = digits.len() as i32;
    // Длина записи без порядка: целое с нулями, дробь или «0.00…»
    let plain = match e {
        e if e < 0 => count - e + 1,
        e if e + 1 >= count => e + 1,
        _ => count + 1,
    };
    if scientific.len() < plain as usize + sign.len() {
        return Some(scientific);
    }
    Some(match usize::try_from(e) {
        Err(_) => format!("{sign}0.{}{digits}", "0".repeat(e.unsigned_abs() as usize - 1)),
        Ok(e) if e + 1 >= digits.len() => format!("{sign}{digits:0<w$}", w = e + 1),
        Ok(e) => format!("{sign}{}.{}", &digits[..=e], &digits[e + 1..]),
    })
}

/// Модуль числа точной десятичной дробью: цифры и сколько из них до точки.
fn exact(x: f64) -> (Vec<u8>, usize) {
    // У f64 не больше 1074 знаков после точки: запись точна
    let text = format!("{:.1074}", x.abs());
    let point = text.find('.').unwrap_or(text.len());
    let digits = text.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    (digits, point)
}

/// Оставить `keep` цифр; половина — от нуля. М-I-003. Ответ — `true`, если
/// появилась новая старшая цифра.
fn round(digits: &mut Vec<u8>, keep: usize) -> bool {
    let up = digits.get(keep).is_some_and(|&d| d >= 5);
    digits.truncate(keep);
    if !up {
        return false;
    }
    for d in digits.iter_mut().rev() {
        if *d < 9 {
            *d += 1;
            return false;
        }
        *d = 0;
    }
    digits.insert(0, 1);
    true
}

fn text(digits: &[u8]) -> String {
    digits.iter().map(|&d| char::from(b'0' + d)).collect()
}

/// Мантисса и порядок: `count` значащих цифр, половина от нуля.
fn scientific(x: f64, count: usize) -> (String, i32) {
    let (digits, point) = exact(x);
    let zeros = digits.iter().take_while(|&&d| d == 0).count();
    let mut digits = digits[zeros..].to_vec();
    // порядок f64 — от −324 до 308
    let mut exponent = point as i32 - zeros as i32 - 1;
    if round(&mut digits, count) {
        digits.pop();
        exponent += 1;
    }
    (text(&digits), exponent)
}

/// Запись с `decimals` знаками после точки; от 10¹⁵ — с порядком. М-I-013.
fn fixed(x: f64, decimals: usize) -> String {
    let (mut digits, mut point) = exact(x);
    point += usize::from(round(&mut digits, point + decimals));
    let integer = text(&digits[..point]);
    let integer = integer.trim_start_matches('0');
    if integer.len() > 15 {
        let (m, e) = scientific(x, 6);
        let sign = if x < 0.0 { "-" } else { "" };
        return format!("{sign}{}.{}E+{e:02}", &m[..1], &m[1..]);
    }
    let sign = if x < 0.0 && digits.iter().any(|&d| d != 0) { "-" } else { "" };
    let integer = if integer.is_empty() { "0" } else { integer };
    let fraction = text(&digits[point..]);
    let dot = if decimals > 0 { "." } else { "" };
    format!("{sign}{integer}{dot}{fraction}")
}

/// Клетка таблицы без дополнения: `decimals` знаков, хвостовые нули на месте,
/// численный ноль — «0». М-I-002, М-I-014, шаги 1 и 2.
///
/// `None` — NaN или бесконечность: клетку не пишут, вызывающий отвечает отказом
/// (М-I-005).
#[must_use]
pub fn cell(x: f64, decimals: usize) -> Option<String> {
    if !x.is_finite() {
        return None;
    }
    let s = fixed(x, decimals);
    let is_zero = s.bytes().all(|b| matches!(b, b'-' | b'0' | b'.'));
    Some(if is_zero { "0".into() } else { s })
}

/// Число с `count` значащими цифрами без хвостовых нулей: показатели качества.
///
/// Порядок пишется, если число меньше 10⁻⁴ или не меньше 10¹⁵.
#[must_use]
pub fn significant(x: f64, count: usize) -> Option<String> {
    if !x.is_finite() {
        return None;
    }
    if x == 0.0 {
        return Some("0".into());
    }
    let (digits, e) = scientific(x, count.max(1));
    let digits = digits.trim_end_matches('0');
    let sign = if x < 0.0 { "-" } else { "" };
    let split = |s: &str, at: usize| match s.split_at_checked(at) {
        Some((a, "")) => a.to_owned(),
        Some((a, b)) => format!("{a}.{b}"),
        None => format!("{s:0<at$}"),
    };
    Some(match usize::try_from(e) {
        Ok(e) if e < 15 => format!("{sign}{}", split(digits, e + 1)),
        Err(_) if e >= -4 => {
            format!("{sign}0.{}{digits}", "0".repeat(e.unsigned_abs() as usize - 1))
        }
        _ => format!("{sign}{}e{e}", split(digits, 1)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m_i_015_shortest_round_trip() {
        for (x, want) in [
            (0.1, "0.1"),
            (1.0 / 3.0, "0.3333333333333333"),
            (100.0, "100"),
            (1000.0, "1e3"),
            (1.5e-7, "1.5e-7"),
            (0.001, "1e-3"),
            (0.01, "0.01"),
            (1e21, "1e21"),
            (-2.5, "-2.5"),
            (-0.25, "-0.25"),
            (-0.0, "0"),
            (f64::from_bits(1), "5e-324"),
            (f64::MAX, "1.7976931348623157e308"),
            (9_007_199_254_740_993.0, "9007199254740992"),
            (120_000.0, "1.2e5"),
            (12_000.0, "12000"),
            // ровно посередине между …7.2 и …7.3
            (-(2_155_921_668_197_217.0 + 0.25), "-2155921668197217.2"),
            // у 2⁻⁴⁴ ближайшее из 16 цифр в другие биты
            (2.0 / 35_184_372_088_832.0, "5.684341886080802e-14"),
        ] {
            assert_eq!(shortest(x).as_deref(), Some(want));
        }
        for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!((shortest(x), cell(x, 2), significant(x, 5)), (None, None, None));
        }
        let mut bits = 1_u64;
        for _ in 0..200_000 {
            bits = bits
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let x = f64::from_bits(bits);
            if let Some(s) = shortest(x) {
                assert_eq!(s.parse::<f64>().unwrap().to_bits(), (x + 0.0).to_bits(), "{s}");
            }
            // Числа обычного размера: из двух записей Rust выбрана короткая
            let x = (bits >> 40) as f64 * [1e-9, 1e-6, 1e-3, 1.0, 1e3][(bits % 5) as usize];
            let (plain, scientific) = (format!("{x}"), format!("{x:e}"));
            let want = if scientific.len() < plain.len() { scientific } else { plain };
            assert_eq!(
                shortest(-x),
                shortest(x).map(|s| if s == "0" { s } else { format!("-{s}") })
            );
            assert_eq!(shortest(x), Some(want));
        }
    }

    #[test]
    fn m_i_013_and_m_i_014_cells() {
        for (x, d, want) in [
            (1.5, 2, "1.50"),
            (0.0, 2, "0"),
            (-0.0, 0, "0"),
            (123_456.789, 2, "123456.79"),
            (-0.001, 2, "0"),
            (-2.25, 3, "-2.250"),
            (1e-300, 2, "0"),
            (1e15, 2, "1.00000E+15"),
            (999_999_999_999_999.9, 0, "1.00000E+15"),
            (-123_456_789_012_345_678.0, 2, "-1.23457E+17"),
            (9.999996e20, 2, "1.00000E+21"),
            (1e300, 2, "1.00000E+300"),
            (-1e-17, 17, "-0.00000000000000001"),
            (-1e-17, 12, "0"),
            (1_234_567_890_123.456, 2, "1234567890123.46"),
            (100_000.0, 6, "100000.000000"),
            (999.995, 2, "1000.00"),
            // М-I-003: половина от нуля по точному значению f64
            (2.5, 0, "3"),
            (-2.5, 0, "-3"),
            (0.5, 0, "1"),
            (2.675, 2, "2.67"),
            (13.1715, 3, "13.171"),
            (0.0195, 3, "0.019"),
            (0.125, 2, "0.13"),
        ] {
            assert_eq!(cell(x, d).as_deref(), Some(want), "{x} {d}");
        }
    }

    #[test]
    fn significant_digits() {
        for (x, want) in [
            (0.0, "0"),
            (1.324_77, "1.3248"),
            (-15.731_399, "-15.731"),
            (100.0, "100"),
            (99_999.6, "100000"),
            (123_456.0, "123460"),
            (0.5, "0.5"),
            (0.000_123_456, "0.00012346"),
            (0.000_012_345_6, "1.2346e-5"),
            (1e15, "1e15"),
            (1_152_921_504_606_846_976.0, "1.1529e18"),
            (7.0, "7"),
        ] {
            assert_eq!(significant(x, 5).as_deref(), Some(want), "{x}");
        }
    }
}
