//! Запись варианта: v3 (`variant-v3.md`, раздел 6), `.vrt` (М-V-008, М-V-010) и
//! JSON CONTROL 2 (М-V-011). Один вариант — одни и те же байты на всех ОС.

use core::fmt::Write;
use std::collections::BTreeSet;

use super::json::check_value;
use super::old::VRT_FIELD;
use super::reason::{FieldList, FieldName, Reason, quote};
use super::{
    FORMAT_CONTROL2, FORMAT_V3, MAX_DEPTH, MAX_UNKNOWN_SIZE, RECORD_KEYS, VERSION_CONTROL2,
    VERSION_V3,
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
    /// Снимки: сколько их.
    Snapshots(usize),
    /// Неизвестные поля; номер записи — в варианте, с единицы.
    Unknown(FieldList),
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
pub(super) struct ObjectWriter<'o> {
    out: &'o mut String,
    indent: &'static str,
    empty: bool,
}

impl<'o> ObjectWriter<'o> {
    /// `indent` — перевод строки и отступ членов.
    pub(super) fn open(out: &'o mut String, indent: &'static str) -> Self {
        out.push('{');
        Self { out, indent, empty: true }
    }

    pub(super) fn key(&mut self, name: &str) -> &mut String {
        if !self.empty {
            self.out.push(',');
        }
        self.empty = false;
        self.out.push_str(self.indent);
        put_string(self.out, name);
        self.out.push_str(": ");
        self.out
    }

    pub(super) fn string(&mut self, name: &str, text: &str) {
        put_string(self.key(name), text);
    }

    pub(super) fn raw(&mut self, name: &str, text: impl core::fmt::Display) {
        _ = write!(self.key(name), "{text}");
    }

    pub(super) fn close(self) {
        self.out.push_str(&self.indent[..self.indent.len() - 2]);
        self.out.push('}');
    }
}

/// Перевод строки и отступ глубины `level`: у корня — 1.
pub(super) fn pad(level: usize) -> &'static str {
    // Глубже параметров записи снимка — шестой уровень — ничего нет
    const DEEPEST: &str = "\n            ";
    &DEEPEST[..=2 * level]
}

/// Список `items`, который стоит в объекте глубины `level`.
pub(super) fn put_list<T>(
    out: &mut String,
    level: usize,
    items: impl Iterator<Item = T>,
    mut put: impl FnMut(&mut String, T),
) {
    let mut empty = true;
    for item in items {
        out.push_str(if empty { "[" } else { "," });
        out.push_str(pad(level + 1));
        put(out, item);
        empty = false;
    }
    if empty {
        out.push_str("[]");
    } else {
        out.push_str(pad(level));
        out.push(']');
    }
}

fn put_params(record: &mut ObjectWriter<'_>, level: usize, params: &[Value]) {
    put_list(record.key("params"), level, params.iter(), |out, v| put_string(out, v.text()));
}

fn put_records<'r>(
    owner: &mut ObjectWriter<'_>,
    level: usize,
    records: impl Iterator<Item = &'r Record>,
    put: impl Fn(&mut ObjectWriter<'_>, &Record),
) {
    put_list(owner.key("elements"), level, records, |out, r| {
        let mut record = ObjectWriter::open(out, pad(level + 2));
        put(&mut record, r);
        record.close();
    });
}

pub(super) fn put_unknown(object: &mut ObjectWriter<'_>, fields: &[UnknownField]) {
    fields.iter().for_each(|f| object.raw(&f.name, &f.raw));
}

/// Сколько байт поле добавляет к файлу v3: запятая, отступ, имя, «: », значение.
pub(super) fn unknown_size(name: &str, raw: &str, in_record: bool) -> usize {
    let mut key = String::new();
    put_string(&mut key, name);
    let indent = pad(if in_record { 3 } else { 1 });
    1 + indent.len() + key.len() + 2 + raw.len()
}

/// Незнакомые поля варианта прочтутся обратно теми же? Возвращает их объём.
/// `keys` — имена полей самого объекта, `outer` — скобок вокруг его значений.
pub(super) fn check_unknown(
    variant: &Variant,
    keys: &[&str],
    outer: usize,
) -> Result<usize, UnknownFieldError> {
    let records = variant.records().iter().enumerate().map(|(i, r)| (Some(i + 1), &r.unknown));
    let mut size = 0;
    for (record, fields) in core::iter::once((None, &variant.unknown)).chain(records) {
        // У записи ещё список и она сама
        let (known, depth): (&[&str], _) =
            if record.is_some() { (&RECORD_KEYS, outer + 2) } else { (keys, outer) };
        let mut seen: BTreeSet<&str> = known.iter().copied().collect();
        for f in fields {
            size += unknown_size(&f.name, &f.raw, record.is_some());
            let name = quote(&f.name);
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
    Ok(size)
}

/// Запись попадает в старый формат: выбрана, есть параметр или формула.
/// М-V-008.
fn is_used(r: &Record) -> bool {
    r.is_selected() || !r.params().is_empty() || !r.formula().is_empty()
}

/// Байты файла v3. `variant-v3.md`, раздел 6.
///
/// Прочитанный вариант записывается всегда, и прочитать его снова можно всегда:
/// все пределы держит модель. Снимки, которым не хватило места, не пишутся:
/// сколько их, говорит [`super::left_out`].
///
/// # Errors
/// [`UnknownFieldError`] — в вариант добавлено негодное незнакомое поле.
pub fn to_v3(variant: &Variant) -> Result<Vec<u8>, UnknownFieldError> {
    let snapshots = super::snapshots::fitting(variant)?;
    let mut out = String::new();
    let mut root = ObjectWriter::open(&mut out, pad(1));
    root.string("format", FORMAT_V3);
    root.raw("version", VERSION_V3);
    if !variant.title().is_empty() {
        root.string("title", variant.title());
    }
    put_head(&mut root, 1, variant);
    put_elements(&mut root, 1, variant);
    if !snapshots.is_empty() {
        super::snapshots::put(&mut root, &snapshots);
    }
    put_unknown(&mut root, &variant.unknown);
    root.close();
    out.push('\n');
    Ok(out.into_bytes())
}

/// Порядок, зерно и буквы. `level` — глубина объекта: у корня — 1.
pub(super) fn put_head(owner: &mut ObjectWriter<'_>, level: usize, variant: &Variant) {
    if let Some(order) = variant.order() {
        owner.string("order", if order == BlockOrder::RN { "R" } else { "N" });
    }
    if let Some(seed) = variant.random_seed {
        owner.raw("randomSeed", seed);
    }
    let letters = letters(variant);
    if !letters.is_empty() {
        let mut object = ObjectWriter::open(owner.key("letters"), pad(level + 1));
        letters.iter().for_each(|(l, t)| object.string(l.text(), t));
        object.close();
    }
}

/// Записи звеньев v3.
pub(super) fn put_elements(owner: &mut ObjectWriter<'_>, level: usize, variant: &Variant) {
    let kept = variant.records().iter().filter(|r| is_used(r) || !r.unknown.is_empty());
    put_records(owner, level, kept, |object, r| {
        object.string("position", r.position().letter().encode_utf8(&mut [0; 4]));
        object.raw("type", r.kind());
        object.raw("selected", r.is_selected());
        put_params(object, level + 2, r.params());
        if !r.formula().is_empty() {
            object.string("formula", r.formula());
        }
        put_unknown(object, &r.unknown);
    });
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
    let mut unknown = FieldList::default();
    root.chain(inner).for_each(|(record, f)| unknown.push(record, &f.name));
    [
        (!variant.title().is_empty()).then_some(Loss::Title),
        variant.order().map(Loss::Order),
        (!letters.is_empty()).then_some(Loss::Letters(letters)),
        variant.random_seed.filter(|&s| s != 0).map(Loss::RandomSeed),
        (!variant.snapshots.is_empty()).then_some(Loss::Snapshots(variant.snapshots.len())),
        (unknown.total > 0).then_some(Loss::Unknown(unknown)),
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
    let mut root = ObjectWriter::open(&mut out, pad(1));
    root.string("format", FORMAT_CONTROL2);
    root.raw("version", VERSION_CONTROL2);
    let used = variant.records().iter().filter(|r| is_used(r));
    put_records(&mut root, 1, used, |object, r| {
        object.string("sel", if r.is_selected() { "*" } else { " " });
        object.string("name", r.position().letter().encode_utf8(&mut [0; 4]));
        object.raw("type", r.kind());
        put_params(object, 3, r.params());
        if !r.formula().is_empty() {
            object.string("formula", r.formula());
        }
    });
    root.close();
    out.push('\n');
    Export { data: out.into_bytes(), losses: losses(variant), notes: Vec::new() }
}
