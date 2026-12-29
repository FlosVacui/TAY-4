//! Чтение v3. `variant-v3.md`, разделы 3, 7 и 8. Порядок проверок — раздел 7:
//! первая сработавшая даёт причину.

use super::json::{Fields, Member, Node};
use super::reason::{FieldList, FileError, Reason, RecordReason, Warning, quote, russian};
use super::record::{Draft, Item, build};
use super::snapshots;
use super::write::unknown_size;
use super::{Format, Loaded, MAX_UNKNOWN_SIZE, RECORD_KEYS, ROOT_KEYS, VERSION_V3};
use crate::scheme::{BlockOrder, FORMULA_TYPE};
use crate::value::{Letter, NumberText};
use crate::variant::{Letters, UnknownField, Variant};

type Result<T> = core::result::Result<T, FileError>;

/// Счёт неизвестных полей: имена для предупреждения и общий объём.
#[derive(Default)]
pub(super) struct Unknown {
    pub(super) names: FieldList,
    size: usize,
    /// Поле, на котором объём превысил предел. Файл уже отвергнут, осталось
    /// найти причины важнее; поля дальше не копируются.
    pub(super) excess: Option<FileError>,
}

impl Unknown {
    /// Неизвестные поля объекта; `record` — номер записи.
    fn take(&mut self, fields: &Fields<'_>, record: Option<usize>) -> Vec<UnknownField> {
        self.keep(fields, if record.is_some() { &RECORD_KEYS } else { &ROOT_KEYS }, record)
    }

    pub(super) fn keep(
        &mut self,
        fields: &Fields<'_>,
        known: &[&str],
        record: Option<usize>,
    ) -> Vec<UnknownField> {
        let mut keep = |m: &Member<'_>| {
            if self.excess.is_some() {
                return None;
            }
            self.names.push(record, &m.key);
            self.size += unknown_size(&m.key, m.value.raw(), record.is_some());
            if self.size > MAX_UNKNOWN_SIZE {
                self.excess = Some(m.value.fail(Reason::UnknownTooLarge));
                return None;
            }
            Some(UnknownField { name: m.key.to_string(), raw: m.value.raw().to_owned() })
        };
        fields.unknown(known).map_while(&mut keep).collect()
    }
}

fn letters(node: Node<'_>) -> Result<Letters> {
    let fields = node.object().ok_or_else(|| node.fail(Reason::BadLetters))?;
    let mut letters = Letters::default();
    for Member { key, value } in fields.iter() {
        let letter = Letter::from_text(key)
            .ok_or_else(|| Reason::UnknownLetter { name: quote(key), russian: russian(key) })
            .map_err(|r| value.fail(r))?;
        let number = value.string().and_then(|t| NumberText::parse(&t).ok());
        letters.set(letter, number.ok_or_else(|| value.fail(Reason::BadLetterValue { letter }))?);
    }
    Ok(letters)
}

fn record(item: &Item<'_>, unknown: &mut Unknown) -> Result<Draft> {
    let position = item.position("position")?;
    let kind = item.kind(position)?;
    let selected = match item.fields.get("selected") {
        None => false,
        Some(v) => v.boolean().ok_or_else(|| item.fail("selected", RecordReason::BadSelected))?,
    };
    let params = item.params(false)?;
    if kind != FORMULA_TYPE && item.fields.get("formula").is_some() {
        return Err(item.fail("formula", RecordReason::FormulaExtra { kind }));
    }
    let formula = item.formula()?;
    let unknown = unknown.take(&item.fields, Some(item.number));
    Ok(Draft { position, kind, selected, params, formula, unknown })
}

/// Чтение объекта, у которого `format` — «TAU-4 CONTROL variant».
pub(super) fn read(fields: &Fields<'_>) -> Result<Loaded> {
    let fail = |key, reason| fields.fail(key, reason);
    let get = |key| fields.get(key);

    let version = get("version");
    let shown = || quote(version.map_or("", |v| v.raw()));
    match version.and_then(|v| v.integer()) {
        None => return Err(fail("version", Reason::VersionNotInteger)),
        Some(v) if v > VERSION_V3 => {
            return Err(fail("version", Reason::VersionNewer { version: shown() }));
        }
        Some(v) if v < VERSION_V3 => {
            return Err(fail("version", Reason::VersionUnsupported { version: shown() }));
        }
        Some(_) => {}
    }
    // Название проверяет сама модель: правило у файла и у программы одно.
    let mut head = Variant::default();
    if let Some(node) = get("title") {
        let title = node.string().ok_or_else(|| node.fail(Reason::BadTitle))?;
        head.set_title(&title).map_err(|_| node.fail(Reason::BadTitle))?;
    }
    let mut unknown = Unknown::default();
    let mut warnings = Vec::new();
    let root_unknown = unknown.take(fields, None);
    let mut variant = system(fields, &mut unknown, &mut warnings)?;
    if let Some(node) = get("snapshots") {
        variant.snapshots = snapshots::read(node, &mut unknown)?;
        unknown.size += snapshots::size(&variant.snapshots);
        if unknown.excess.is_none() && unknown.size > MAX_UNKNOWN_SIZE {
            unknown.excess = Some(node.fail(Reason::UnknownTooLarge));
        }
    }
    if let Some(excess) = unknown.excess {
        return Err(excess);
    }
    if unknown.names.total > 0 {
        warnings.push(Warning::UnknownKept(unknown.names));
    }
    variant.set_title(head.title()).map_err(|_| fail("title", Reason::BadTitle))?;
    variant.unknown = root_unknown;
    Ok(Loaded { variant, format: Format::V3, warnings })
}

/// Система: порядок, зерно, буквы и записи. Такие поля есть у корня и у снимка.
pub(super) fn system(
    fields: &Fields<'_>,
    unknown: &mut Unknown,
    warnings: &mut Vec<Warning>,
) -> Result<Variant> {
    let get = |key| fields.get(key);
    let mut head = Variant::default();
    if let Some(node) = get("order") {
        head.set_order(Some(match node.string().as_deref() {
            Some("R") => BlockOrder::RN,
            Some("N") => BlockOrder::NR,
            _ => return Err(node.fail(Reason::BadOrder)),
        }));
    }
    if let Some(node) = get("randomSeed") {
        let seed = node.integer().and_then(|s| u32::try_from(s).ok());
        head.random_seed = Some(seed.ok_or_else(|| node.fail(Reason::BadRandomSeed))?);
    }
    if let Some(node) = get("letters") {
        head.letters = letters(node)?;
    }

    let no_records = || fields.fail("elements", Reason::NoRecords);
    let elements = get("elements").ok_or_else(no_records)?;
    let mut drafts = Vec::new();
    for (i, node) in elements.array().ok_or_else(no_records)?.enumerate() {
        drafts.push(record(&Item::open(i + 1, node)?, unknown)?);
    }
    if drafts.is_empty() {
        return Err(no_records());
    }
    let mut variant = build(drafts, warnings).map_err(|r| elements.fail(r))?;
    variant.set_order(head.order());
    variant.random_seed = head.random_seed;
    variant.letters = head.letters;
    Ok(variant)
}

#[cfg(test)]
mod tests {
    use super::super::json::parse;
    use super::*;

    /// После превышения объёма поля не копируются: во враждебном файле их сотни
    /// тысяч, а ответ уже известен. RV-5.9a-1, R-5.9a-3.
    #[test]
    fn unknown_fields_are_not_copied_after_the_limit() {
        let big = "y".repeat(MAX_UNKNOWN_SIZE);
        let text = format!("{{\"a\": 1, \"b\": \"{big}\", \"c\": 2, \"d\": 3}}");
        let fields = parse(text.as_bytes()).unwrap().object().unwrap();
        let mut unknown = Unknown::default();
        let kept = unknown.take(&fields, None);
        assert_eq!(kept.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["a"]);
        let (total, size) = (unknown.names.total, unknown.size);
        assert_eq!(total, 2);
        assert!(unknown.take(&fields, Some(1)).is_empty());
        assert_eq!((unknown.names.total, unknown.size), (total, size));
        let place = unknown.excess.unwrap().place.unwrap();
        assert_eq!((place.column, place.path.as_str()), (15, "/b"));
    }
}
