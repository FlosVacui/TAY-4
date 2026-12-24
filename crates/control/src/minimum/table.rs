//! Подпись варианта и числа таблицы результатов (М-G-010, М-G-011). Тексты строк
//! на языке программы пишет интерфейс; здесь — только запись чисел (М-I-013,
//! М-I-014): точка, без обрезки, ноль — «0».

use crate::minimum::tally::Report;
use crate::slider::rounded;
use crate::value::Letter;

/// Наименьшая ширина столбца. М-I-014, шаг 3.
const WIDTH: usize = 12;

/// Число с `places` знаками после точки: половина — от нуля по точному значению
/// f64; от 10¹⁵ — с порядком. Численный ноль — «0». М-I-013, М-I-003, М-I-002.
#[must_use]
pub fn number(x: f64, places: usize) -> String {
    let sign = if x < 0.0 { "-" } else { "" };
    let (whole, part) = fixed(x, places);
    let zero = |s: &String| s.bytes().all(|b| b == b'0');
    if zero(&whole) && zero(&part) {
        return "0".to_owned();
    }
    if whole.len() > 15 {
        let (digits, exponent) = rounded(x, 6);
        let digits: String = digits.iter().map(|&b| char::from(b)).collect();
        let (first, rest) = digits.split_at(1);
        return format!("{sign}{first}.{rest:0<5}E+{exponent:02}");
    }
    let point = if part.is_empty() { "" } else { "." };
    format!("{sign}{whole}{point}{part}")
}

/// Целая и дробная части |x|, округлённого до `places` знаков.
fn fixed(x: f64, places: usize) -> (String, String) {
    // Ниже 2⁻¹⁰⁷⁴ у f64 разрядов нет: запись точна
    let text = format!("{:.1074}", x.abs());
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let mut digits: Vec<u8> = whole.bytes().chain(part.bytes().take(places)).collect();
    let up = part.as_bytes().get(places).is_some_and(|d| *d >= b'5');
    if up {
        for d in digits.iter_mut().rev() {
            if *d < b'9' {
                *d += 1;
                break;
            }
            *d = b'0';
        }
        if digits.iter().all(|d| *d == b'0') {
            digits.insert(0, b'1');
        }
    }
    let part = digits.split_off(digits.len() - places);
    let text = |d: Vec<u8>| d.iter().map(|&b| char::from(b)).collect();
    (text(digits), text(part))
}

/// Подпись варианта: «(3) A = 9.500». Двух знаков хватает от |x| = 10, меньшим —
/// три. М-G-010.
#[must_use]
pub fn caption(index: usize, letter: Letter, x: f64) -> String {
    let places = if x.abs() < 10.0 { 3 } else { 2 };
    format!("({index}) {letter:?} = {}", number(x, places))
}

/// Строки «номер, I₁, I₂, tрег, A, B» — по одной на критерий. Столбец — по самой
/// длинной клетке, не уже 12 знаков, соседние разделяет хотя бы пробел. М-G-011,
/// М-I-014.
#[must_use]
pub fn rows(report: &Report) -> Vec<String> {
    let best = report.best.iter().take(report.criteria).flatten();
    let cells: Vec<[String; 5]> = best
        .map(|b| {
            let [first, second, settling] = b.scores.values;
            [first, second, settling, b.letters[0], b.letters[1]].map(|x| number(x, 2))
        })
        .collect();
    let width = |j: usize| {
        let longest = cells.iter().map(|row| row[j].len()).max().unwrap_or(0);
        WIDTH.max(longest + 1)
    };
    let line = |(k, row): (usize, &[String; 5])| {
        let mut out = format!("{}.", k + 1);
        for (j, cell) in row.iter().enumerate() {
            out.push_str(&format!("{cell:>w$}", w = width(j)));
        }
        out
    };
    cells.iter().enumerate().map(line).collect()
}
