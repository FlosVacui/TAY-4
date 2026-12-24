//! Чтение старых форматов: `.vrt` (М-V-008, М-V-009) и JSON CONTROL 2
//! (М-V-009, М-V-011). Оба приводятся к модели сразу; полей, которых в них нет
//! (название, порядок, буквы, зерно), нет и в варианте.

use super::json::Fields;
use super::reason::{FieldList, FileError, Place, Reason, RecordReason, Warning, quote};
use super::record::{self, Draft, Item, is_blank, keep_last_selected};
use super::{Format, Loaded, VERSION_CONTROL2};
use crate::scheme::FORMULA_TYPE;
use crate::variant::{MAX_PARAMS, MAX_RECORDS};

type Result<T> = core::result::Result<T, FileError>;

/// Знаки `.vrt` на параметр. М-V-008.
pub(super) const VRT_FIELD: usize = 8;
/// Первый параметр начинается с этой позиции, с нуля.
const VRT_PARAMS: usize = 4;
/// Длина записи `.vrt`: дальше знаки не читаются.
const VRT_LINE: usize = VRT_PARAMS + MAX_PARAMS * VRT_FIELD;
/// До скольких знаков обрезается строка. М-V-009, шаг 1.
const VRT_MAX_LINE: usize = 255;

/// cp1251 Windows, байты 0x80…0xBF: 0x98 — U+0098, остальное как в стандарте.
/// Дальше идут А…я подряд. М-V-009, шаг 1.
const CP1251_HIGH: [char; 64] = [
    'Ђ', 'Ѓ', '‚', 'ѓ', '„', '…', '†', '‡', '€', '‰', 'Љ', '‹', 'Њ', 'Ќ', 'Ћ', 'Џ', //
    'ђ', '‘', '’', '“', '”', '•', '–', '—', '\u{98}', '™', 'љ', '›', 'њ', 'ќ', 'ћ', 'џ', //
    '\u{A0}', 'Ў', 'ў', 'Ј', '¤', 'Ґ', '¦', '§', 'Ё', '©', 'Є', '«', '¬', '\u{AD}', '®',
    'Ї', //
    '°', '±', 'І', 'і', 'ґ', 'µ', '¶', '·', 'ё', '№', 'є', '»', 'ј', 'Ѕ', 'ѕ', 'ї',
];

/// Знак Windows cp1251. Перевод не отказывает никогда.
fn cp1251(byte: u8) -> char {
    match byte {
        0..0x80 => byte.into(),
        0x80..0xC0 => CP1251_HIGH[usize::from(byte - 0x80)],
        0xC0.. => char::from_u32(0x410 + u32::from(byte - 0xC0)).unwrap_or('я'),
    }
}

/// Байт Windows-1251; `None` — такого знака в ней нет.
pub(crate) fn to_cp1251(c: char) -> Option<u8> {
    match c {
        '\0'..='\x7F' => u8::try_from(c).ok(),
        // А…я идут подряд с 0xC0
        'А'..='я' => u8::try_from(u32::from(c) - 0x410 + 0xC0).ok(),
        _ => CP1251_HIGH.iter().position(|&h| h == c).map(|i| 0x80 + i as u8),
    }
}

/// Строка файла.
struct Line<'a> {
    /// Номер с единицы.
    number: usize,
    text: &'a [u8],
    /// Есть ли в файле её конец; нет его может не быть только у последней.
    is_ended: bool,
}

/// Строки файла. CRLF, LF и CR равноправны.
fn lines(data: &[u8]) -> impl Iterator<Item = Line<'_>> {
    let (mut rest, mut number) = (Some(data), 0);
    let next = move || {
        let text = rest?;
        number += 1;
        let Some(end) = text.iter().position(|b| matches!(b, b'\r' | b'\n')) else {
            rest = None;
            return Some(Line { number, text, is_ended: false });
        };
        let skip = if text[end..].starts_with(b"\r\n") { 2 } else { 1 };
        rest = Some(&text[end + skip..]);
        Some(Line { number, text: &text[..end], is_ended: true })
    };
    core::iter::from_fn(next)
}

fn is_blank_line(line: &[u8]) -> bool {
    line.iter().all(|&b| b <= b' ')
}

/// Строка `.vrt` → запись. Отказ — причина и позиция в строке с единицы.
/// М-V-009, алгоритм `.vrt`, шаг 3.
fn vrt_record(number: usize, line: &[u8]) -> core::result::Result<Draft, (RecordReason, usize)> {
    if number > MAX_RECORDS {
        return Err((RecordReason::TooMany, 1));
    }
    let &[sel, letter, tens, ones, ref params @ ..] = line else {
        return Err((RecordReason::Short, line.len() + 1));
    };
    let position = record::position(cp1251(letter).encode_utf8(&mut [0; 4])).map_err(|r| (r, 2))?;
    let kind = match (tens, ones) {
        (b' ' | b'0'..=b'9', b'0'..=b'9') => (tens & 0x0F) * 10 + (ones - b'0'),
        _ => return Err((RecordReason::TypeNotNumber, 3)),
    };
    let kind = record::kind(kind.into(), &kind.to_string(), position).map_err(|r| (r, 3))?;
    let selected = match sel {
        b'*' => true,
        b' ' => false,
        _ => return Err((RecordReason::BadSel, 1)),
    };
    let param = |(i, field): (usize, &[u8])| {
        let text: String = field.iter().map(|&b| cp1251(b)).collect();
        record::param(i + 1, text.trim_matches(is_blank), true)
            .map_err(|r| (r, VRT_PARAMS + i * VRT_FIELD + 1))
    };
    let params = params.chunks(VRT_FIELD).take(MAX_PARAMS).enumerate().map(param);
    Ok(Draft {
        position,
        kind,
        selected,
        params: params.collect::<core::result::Result<_, _>>()?,
        formula: String::new(),
        unknown: Vec::new(),
    })
}

/// Есть ли хоть одна запись `.vrt`.
pub(super) fn has_vrt_record(data: &[u8]) -> bool {
    lines(data).any(|l| vrt_record(1, &l.text[..l.text.len().min(VRT_MAX_LINE)]).is_ok())
}

/// Чтение `.vrt`: `data` — без метки UTF-8, `had_bom` — была ли она. Всё, чего
/// программа не прочла, названо в предупреждениях. М-V-009.
pub(super) fn read_vrt(data: &[u8], had_bom: bool) -> Result<Loaded> {
    let (mut drafts, mut warnings) = (Vec::new(), Vec::new());
    if had_bom {
        warnings.push(Warning::Utf8Bom);
    }
    let (mut ignored, mut truncated) = (None, None);
    for Line { number: line_number, text: full, is_ended } in lines(data) {
        let line = &full[..full.len().min(VRT_MAX_LINE)];
        if is_blank_line(line) {
            if !is_blank_line(full) {
                let (_, total) = ignored.get_or_insert((line_number, 0));
                *total += 1;
            }
            continue;
        }
        let number = drafts.len() + 1;
        let draft = vrt_record(number, line).map_err(|(reason, column)| {
            let place = Place { line: line_number, column, path: String::new() };
            FileError { reason: reason.of(number), place: Some(place) }
        })?;
        drafts.push(draft);
        if full.get(VRT_LINE..).is_some_and(|tail| !is_blank_line(tail)) {
            warnings.push(Warning::TailIgnored { record: number });
        }
        if !is_ended && full.len() < VRT_LINE {
            truncated = Some(Warning::Truncated { record: number });
        }
    }
    if drafts.is_empty() {
        return Err(FileError { reason: Reason::NoRecords, place: None });
    }
    warnings.extend(ignored.map(|(first, total)| Warning::LinesIgnored { first, total }));
    warnings.extend(truncated);
    keep_last_selected(&mut drafts, &mut warnings);
    let variant =
        record::build(drafts, &mut warnings).map_err(|reason| FileError { reason, place: None })?;
    Ok(Loaded { variant, format: Format::Vrt, warnings })
}

/// Чтение объекта, у которого `format` — «CONTROL 2 variant». М-V-009.
pub(super) fn read_control2(fields: &Fields<'_>) -> Result<Loaded> {
    let fail = |key, reason| fields.fail(key, reason);
    let version = fields.get("version");
    match version.and_then(|v| Some((v.integer()?, v.raw()))) {
        None => return Err(fail("version", Reason::VersionNotInteger)),
        Some((v, shown)) if v > VERSION_CONTROL2 => {
            return Err(fail("version", Reason::VersionNewer { version: quote(shown) }));
        }
        Some(_) => {}
    }
    let no_records = || fail("elements", Reason::NoRecords);
    let elements = fields.get("elements").ok_or_else(no_records)?;
    let mut ignored = FieldList::default();
    let mut ignore = |fields: &Fields<'_>, known: &[&str], record| {
        fields.unknown(known).for_each(|m| ignored.push(record, &m.key));
    };
    ignore(fields, &["format", "version", "elements"], None);
    let mut drafts = Vec::new();
    for (i, node) in elements.array().ok_or_else(no_records)?.enumerate() {
        let item = Item::open(i + 1, node)?;
        let position = item.position("name")?;
        let kind = item.kind(position)?;
        let sel = item.fields.get("sel").map(|v| v.string());
        let selected = match sel.as_ref().map(Option::as_deref) {
            Some(Some("*")) => true,
            None | Some(Some(" ")) => false,
            Some(_) => return Err(item.fail("sel", RecordReason::BadSel)),
        };
        let params = item.params(true)?;
        // Формула читается только у типа 21: у прочих CONTROL 2 её не писал
        let has_formula = kind == FORMULA_TYPE;
        let formula = if has_formula { item.formula()? } else { String::new() };
        let known = ["sel", "name", "type", "params", "formula"];
        let known = if has_formula { &known[..] } else { &known[..4] };
        ignore(&item.fields, known, Some(item.number));
        drafts.push(Draft { position, kind, selected, params, formula, unknown: Vec::new() });
    }
    if drafts.is_empty() {
        return Err(no_records());
    }
    let mut warnings = Vec::new();
    if ignored.total > 0 {
        warnings.push(Warning::FieldsIgnored(ignored));
    }
    keep_last_selected(&mut drafts, &mut warnings);
    let variant = record::build(drafts, &mut warnings).map_err(|r| elements.fail(r))?;
    Ok(Loaded { variant, format: Format::Control2, warnings })
}
