//! Запись варианта: v3 (`variant-v3.md`, раздел 6), `.vrt` (М-V-008, М-V-010) и
//! JSON CONTROL 2 (М-V-011). Один вариант — одни и те же байты на всех ОС.

use core::fmt::Write;
use std::collections::BTreeSet;

use super::json::check_value;
use super::old::VRT_FIELD;
use super::reason::{FieldName, Reason};
use super::record::shown_name;
use super::{
    FORMAT_CONTROL2, FORMAT_V3, MAX_DEPTH, MAX_UNKNOWN_SIZE, RECORD_KEYS, ROOT_KEYS,
    VERSION_CONTROL2, VERSION_V3,
};
use crate::scheme::{BlockOrder, Position};
use crate::value::{Letter, Value};
use crate::variant::{MAX_PARAMS, Record, UnknownField, Variant};

/// Записей в файле CONTROL 1.1 и ТАУ-3, не больше.
const MAX_RECORDS_11: usize = 75;

/// Незнакомое поле, которое нельзя записать: файл с ним не прочитался бы.
///
/// У прочитанного варианта такого не бывает. Отказ возможен, только если поле
/// добавила сама программа.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownFieldError {
    /// Поле; номер записи — в варианте, с единицы.
    pub field: FieldName,
    /// [`Reason::DuplicateKey`] — имя повторяется или занято форматом,
    /// [`Reason::NotJson`] — текст не ровно одно значение JSON,
    /// [`Reason::TooDeep`], [`Reason::UnknownTooLarge`].
    pub reason: Reason,
}

/// Что не хранится в старом формате. `variant-v3.md`, раздел 10.2; MSG-059.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Loss {
    /// Название.
    Title,
    /// Порядок блоков.
    Order(BlockOrder),
    /// Значения букв: какие заданы и чему равны.
    Letters(Vec<(Letter, String)>),
    /// Зерно, не равное нулю.
    RandomSeed(u32),
    /// Неизвестные поля; номер записи — в варианте, с единицы.
    Unknown(Vec<FieldName>),
}

/// Чего не прочтёт CONTROL 1.1. `variant-v3.md`, раздел 10.2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Note {
    /// Такого типа в 1.1 нет.
    NewType {
        /// Позиция.
        position: Position,
        /// Тип.
        kind: u8,
    },
    /// Записей больше 75.
    ManyRecords {
        /// Сколько записей в файле.
        count: usize,
    },
}

/// Почему вариант не помещается в `.vrt`. М-V-010, шаг 3; MSG-029.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Misfit {
    /// Формула.
    Formula {
        /// Позиция.
        position: Position,
        /// Тип.
        kind: u8,
    },
    /// Значение длиннее 8 знаков.
    LongValue {
        /// Позиция.
        position: Position,
        /// Тип.
        kind: u8,
        /// Номер параметра, с единицы.
        param: usize,
        /// Значение.
        text: String,
    },
}

/// Файл старого формата и то, что в него не вошло.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Export {
    /// Байты файла.
    pub data: Vec<u8>,
    /// Что потеряется; об этом программа говорит до записи.
    pub losses: Vec<Loss>,
    /// Чего не прочтёт CONTROL 1.1; бывает только у `.vrt`.
    pub notes: Vec<Note>,
}

/// Строка JSON: экранируется только обязательное.
fn put_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{C}' => out.push_str("\\f"),
            // Запись в строку не отказывает
            '\0'..' ' => _ = write!(out, "\\u{:04x}", u32::from(c)),
            _ => out.push(c),
        }
    }
    out.push('"');
}

/// Объект JSON с отступами: следующий член и конец.
struct ObjectWriter<'o> {
    out: &'o mut String,
    indent: &'static str,
    empty: bool,
}

impl<'o> ObjectWriter<'o> {
    /// `indent` — перевод строки и отступ членов.
    fn open(out: &'o mut String, indent: &'static str) -> Self {
        out.push('{');
        Self { out, indent, empty: true }
    }

    fn key(&mut self, name: &str) -> &mut String {
        if !self.empty {
            self.out.push(',');
        }
        self.empty = false;
        self.out.push_str(self.indent);
        put_string(self.out, name);
        self.out.push_str(": ");
        self.out
    }

    fn string(&mut self, name: &str, text: &str) {
        put_string(self.key(name), text);
    }

    fn raw(&mut self, name: &str, text: impl core::fmt::Display) {
        _ = write!(self.key(name), "{text}");
    }

    fn close(self) {
        self.out.push_str(&self.indent[..self.indent.len() - 2]);
        self.out.push('}');
    }
}

const ROOT: &str = "\n  ";
const LETTERS: &str = "\n    ";
const RECORD: &str = "\n      ";

fn put_params(record: &mut ObjectWriter<'_>, params: &[Value]) {
    let out = record.key("params");
    for (i, value) in params.iter().enumerate() {
        out.push_str(if i == 0 { "[" } else { "," });
        out.push_str("\n        ");
        put_string(out, value.text());
    }
    out.push_str(if params.is_empty() { "[]" } else { "\n      ]" });
}

fn put_records<'r>(
    root: &mut ObjectWriter<'_>,
    records: impl Iterator<Item = &'r Record>,
    put: impl Fn(&mut ObjectWriter<'_>, &Record),
) {
    let out = root.key("elements");
    // Выбранных записей девять: список не пуст
    for (i, r) in records.enumerate() {
        out.push_str(if i == 0 { "[\n    " } else { ",\n    " });
        let mut record = ObjectWriter::open(out, RECORD);
        put(&mut record, r);
        record.close();
    }
    out.push_str("\n  ]");
}

fn put_unknown(object: &mut ObjectWriter<'_>, fields: &[UnknownField]) {
    fields.iter().for_each(|f| object.raw(&f.name, &f.raw));
}

/// Сколько байт поле добавляет к файлу v3: запятая, отступ, имя, «: », значение.
pub(super) fn unknown_size(field: &UnknownField, in_record: bool) -> usize {
    let mut name = String::new();
    put_string(&mut name, &field.name);
    let indent = if in_record { RECORD } else { ROOT };
    1 + indent.len() + name.len() + 2 + field.raw.len()
}

/// Незнакомые поля варианта прочтутся обратно теми же?
fn check_unknown(variant: &Variant) -> Result<(), UnknownFieldError> {
    let records = variant.records().iter().enumerate().map(|(i, r)| (Some(i + 1), &r.unknown));
    let mut size = 0;
    for (record, fields) in core::iter::once((None, &variant.unknown)).chain(records) {
        // Скобки вокруг значения: корень, а у записи ещё список и она сама
        let (known, depth): (&[&str], _) =
            if record.is_some() { (&RECORD_KEYS, 3) } else { (&ROOT_KEYS, 1) };
        let mut seen: BTreeSet<&str> = known.iter().copied().collect();
        for f in fields {
            size += unknown_size(f, record.is_some());
            let name = shown_name(&f.name);
            let checked = if !seen.insert(&f.name) {
                Err(Reason::DuplicateKey { key: name.clone() })
            } else if size > MAX_UNKNOWN_SIZE {
                Err(Reason::UnknownTooLarge)
            } else {
                check_value(&f.raw, MAX_DEPTH - depth)
            };
            checked.map_err(|reason| UnknownFieldError {
                field: FieldName { record, name },
                reason,
            })?;
        }
    }
    Ok(())
}

/// Запись попадает в старый формат: выбрана, есть параметр или формула.
/// М-V-008.
fn is_used(r: &Record) -> bool {
    r.is_selected() || !r.params().is_empty() || !r.formula().is_empty()
}

/// Байты файла v3. `variant-v3.md`, раздел 6.
///
/// Прочитанный вариант записывается всегда, и прочитать его снова можно всегда:
/// все пределы держит модель.
///
/// # Errors
/// [`UnknownFieldError`] — в вариант добавлено негодное незнакомое поле.
pub fn to_v3(variant: &Variant) -> Result<Vec<u8>, UnknownFieldError> {
    check_unknown(variant)?;
    let mut out = String::new();
    let mut root = ObjectWriter::open(&mut out, ROOT);
    root.string("format", FORMAT_V3);
    root.raw("version", VERSION_V3);
    if !variant.title().is_empty() {
        root.string("title", variant.title());
    }
    if let Some(order) = variant.order() {
        root.string("order", if order == BlockOrder::RN { "R" } else { "N" });
    }
    if let Some(seed) = variant.random_seed {
        root.raw("randomSeed", seed);
    }
    let letters = letters(variant);
    if !letters.is_empty() {
        let mut object = ObjectWriter::open(root.key("letters"), LETTERS);
        letters.iter().for_each(|(l, t)| object.string(l.text(), t));
        object.close();
    }
    let kept = variant.records().iter().filter(|r| is_used(r) || !r.unknown.is_empty());
    put_records(&mut root, kept, |object, r| {
        object.string("position", r.position().letter().encode_utf8(&mut [0; 4]));
        object.raw("type", r.kind());
        object.raw("selected", r.is_selected());
        put_params(object, r.params());
        if !r.formula().is_empty() {
            object.string("formula", r.formula());
        }
        put_unknown(object, &r.unknown);
    });
    put_unknown(&mut root, &variant.unknown);
    root.close();
    out.push('\n');
    Ok(out.into_bytes())
}

/// Заданные буквы по порядку A–D.
fn letters(variant: &Variant) -> Vec<(Letter, String)> {
    let text = |l| (l, variant.letters.get(l).text().to_owned());
    Letter::ALL.into_iter().map(text).filter(|(_, t)| !t.is_empty()).collect()
}

/// Поля, которым нет места ни в `.vrt`, ни в JSON CONTROL 2.
fn losses(variant: &Variant) -> Vec<Loss> {
    let letters = letters(variant);
    let root = variant.unknown.iter().map(|f| (None, f));
    let records = variant.records().iter().enumerate();
    let inner = records.flat_map(|(i, r)| r.unknown.iter().map(move |f| (Some(i + 1), f)));
    let unknown: Vec<_> = root
        .chain(inner)
        .map(|(record, f)| FieldName { record, name: shown_name(&f.name) })
        .collect();
    [
        (!variant.title().is_empty()).then_some(Loss::Title),
        variant.order().map(Loss::Order),
        (!letters.is_empty()).then_some(Loss::Letters(letters)),
        variant.random_seed.filter(|&s| s != 0).map(Loss::RandomSeed),
        (!unknown.is_empty()).then_some(Loss::Unknown(unknown)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Почему вариант не помещается в `.vrt`: все причины сразу. М-V-010, шаг 3.
pub(super) fn misfits(variant: &Variant) -> Vec<Misfit> {
    let mut out = Vec::new();
    for r in variant.records() {
        let (position, kind) = (r.position(), r.kind());
        if !r.formula().is_empty() {
            out.push(Misfit::Formula { position, kind });
        }
        let long = |(i, v): (usize, &Value)| {
            (v.text().len() > VRT_FIELD).then(|| Misfit::LongValue {
                position,
                kind,
                param: i + 1,
                text: v.text().to_owned(),
            })
        };
        out.extend(r.params().iter().enumerate().filter_map(long));
    }
    out
}

/// Последний тип позиции в CONTROL 1.1 и ТАУ-3.
fn max_type_11(position: Position) -> u8 {
    match position {
        Position::W | Position::R | Position::H | Position::G => 12,
        Position::N => 7,
        Position::InF | Position::InG | Position::InV | Position::InZ => 5,
    }
}

/// Байты файла `.vrt`: 164 знака на запись и CRLF. М-V-008, М-V-010.
///
/// # Errors
/// Причины, по которым вариант не помещается: все сразу.
pub fn to_vrt(variant: &Variant) -> Result<Export, Vec<Misfit>> {
    let misfits = misfits(variant);
    if !misfits.is_empty() {
        return Err(misfits);
    }
    let records: Vec<_> = variant.records().iter().filter(|r| is_used(r)).collect();
    let mut out = String::new();
    for r in &records {
        let sel = if r.is_selected() { '*' } else { ' ' };
        _ = write!(out, "{sel}{}{:2}", r.position(), r.kind());
        for i in 0..MAX_PARAMS {
            _ = write!(out, "{:<VRT_FIELD$}", r.params().get(i).map_or("", Value::text));
        }
        out.push_str("\r\n");
    }
    let new_type = |r: &&Record| {
        let (position, kind) = (r.position(), r.kind());
        (kind > max_type_11(position)).then_some(Note::NewType { position, kind })
    };
    let mut notes: Vec<_> = records.iter().filter_map(new_type).collect();
    if records.len() > MAX_RECORDS_11 {
        notes.push(Note::ManyRecords { count: records.len() });
    }
    Ok(Export { data: out.into_bytes(), losses: losses(variant), notes })
}

/// Байты файла JSON «CONTROL 2 variant». М-V-011. Помещается любой вариант.
#[must_use]
pub fn to_control2(variant: &Variant) -> Export {
    let mut out = String::new();
    let mut root = ObjectWriter::open(&mut out, ROOT);
    root.string("format", FORMAT_CONTROL2);
    root.raw("version", VERSION_CONTROL2);
    let used = variant.records().iter().filter(|r| is_used(r));
    put_records(&mut root, used, |object, r| {
        object.string("sel", if r.is_selected() { "*" } else { " " });
        object.string("name", r.position().letter().encode_utf8(&mut [0; 4]));
        object.raw("type", r.kind());
        put_params(object, r.params());
        if !r.formula().is_empty() {
            object.string("formula", r.formula());
        }
    });
    root.close();
    out.push('\n');
    Export { data: out.into_bytes(), losses: losses(variant), notes: Vec::new() }
}
