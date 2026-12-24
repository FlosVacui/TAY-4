//! Подпись варианта и числа таблицы результатов (М-G-010, М-G-011). Тексты строк
//! на языке программы пишет интерфейс; здесь — только запись чисел (М-I-013,
//! М-I-014): точка, без обрезки, ноль — «0».

use crate::minimum::tally::{Report, Slowest};
use crate::minimum::variant::Skip;
use crate::process::error::Halt;
use crate::slider::rounded;
use crate::value::Letter;

/// Строка рядом с таблицей; тексты — М-G-011.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Remark {
    /// «Пропущено …»: сколько неустойчивых, с вырождением петли и не посчитанных.
    /// Причины по отдельности — [`Report::skipped`].
    Skipped {
        /// Неустойчивы: [`Skip::is_unstable`].
        unstable: u64,
        /// Вырождение петли: [`Skip::is_degenerate`].
        degenerate: u64,
        /// Не посчитаны: [`Skip::is_uncounted`].
        uncounted: u64,
    },
    /// «Лучшие — среди посчитанных».
    OnlyAmongCounted,
    /// «Скользящий режим»: такие варианты считает режим совместимости 1.1.
    TryCompat,
    /// I₁ и I₂ всех вариантов посчитаны на одном отрезке [0; T]; его задал самый
    /// медленный вариант.
    CommonHorizon(Slowest),
    /// Режим 1.1: у каждого варианта свой отрезок, сравнивать I₁ и I₂ строго нельзя.
    OwnHorizons,
}

/// Строки рядом с таблицей — в порядке вывода. Если не посчитан ни один вариант, те
/// же строки объясняют MSG-015. М-G-011.
#[must_use]
pub fn remarks(report: &Report) -> Vec<Remark> {
    let mut out = Vec::new();
    let count = |f: fn(&Skip) -> bool| {
        report.skipped.iter().filter(|s| f(&s.reason)).map(|s| s.count).sum::<u64>()
    };
    if !report.skipped.is_empty() {
        out.push(Remark::Skipped {
            unstable: count(|r| r.is_unstable()),
            degenerate: count(|r| r.is_degenerate()),
            uncounted: report.uncounted(),
        });
    }
    if report.count > 0 && report.only_among_counted() {
        out.push(Remark::OnlyAmongCounted);
    }
    if count(|r| *r == Skip::Process(Halt::Sliding)) > 0 {
        out.push(Remark::TryCompat);
    }
    // При заданном tрег отрезок один, и говорить о нём незачем
    match (report.horizons, report.slowest) {
        (Some(_), Some(slowest)) => out.push(Remark::CommonHorizon(slowest)),
        (Some([a, b]), None) if a != b => out.push(Remark::OwnHorizons),
        _ => {}
    }
    out
}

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
