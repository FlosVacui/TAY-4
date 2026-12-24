//! Чтение v3. `variant-v3.md`, разделы 3, 7 и 8. Порядок проверок — раздел 7:
//! первая сработавшая даёт причину.

use super::json::{Fields, Member, Node};
use super::reason::{FieldName, FileError, Reason, RecordReason, Warning, quote};
use super::record::{Draft, Item, build, shown_name};
use super::write::unknown_size;
use super::{Format, Loaded, MAX_UNKNOWN_SIZE, RECORD_KEYS, ROOT_KEYS, VERSION_V3};
use crate::scheme::{BlockOrder, FORMULA_TYPE};
use crate::value::{Letter, NumberText};
use crate::variant::{Letters, UnknownField, Variant};

type Result<T> = core::result::Result<T, FileError>;

/// Счёт неизвестных полей: имена для предупреждения и общий объём.
#[derive(Default)]
struct Unknown {
    names: Vec<FieldName>,
    size: usize,
    /// Поле, на котором объём превысил предел.
    excess: Option<FileError>,
}

impl Unknown {
    /// Неизвестные поля объекта; `record` — номер записи.
    fn take(&mut self, fields: &Fields<'_>, record: Option<usize>) -> Vec<UnknownField> {
        let known: &[&str] = if record.is_some() { &RECORD_KEYS } else { &ROOT_KEYS };
        let mut keep = |m: &Member<'_>| {
            let field = UnknownField { name: m.key.to_string(), raw: m.value.raw().to_owned() };
            self.names.push(FieldName { record, name: shown_name(&m.key) });
            self.size += unknown_size(&field, record.is_some());
            if self.size > MAX_UNKNOWN_SIZE && self.excess.is_none() {
                self.excess = Some(m.value.fail(Reason::UnknownTooLarge));
            }
            field
        };
        fields.unknown(known).map(&mut keep).collect()
    }
}

fn letters(node: Node<'_>) -> Result<Letters> {
    let fields = node.object().ok_or_else(|| node.fail(Reason::BadLetters))?;
    let mut letters = Letters::default();
    for Member { key, value } in fields.iter() {
        let letter = Letter::from_text(key)
            .ok_or_else(|| value.fail(Reason::UnknownLetter { name: quote(key) }))?;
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

    let no_records = || fail("elements", Reason::NoRecords);
    let elements = get("elements").ok_or_else(no_records)?;
    let mut unknown = Unknown::default();
    let root_unknown = unknown.take(fields, None);
    let mut drafts = Vec::new();
    for (i, node) in elements.array().ok_or_else(no_records)?.enumerate() {
        drafts.push(record(&Item::open(i + 1, node)?, &mut unknown)?);
    }
    if drafts.is_empty() {
        return Err(no_records());
    }
    let mut warnings = Vec::new();
    let mut variant = build(drafts, &mut warnings).map_err(|r| elements.fail(r))?;
    if let Some(excess) = unknown.excess {
        return Err(excess);
    }
    if !unknown.names.is_empty() {
        warnings.push(Warning::UnknownKept(unknown.names));
    }
    variant.set_title(head.title()).map_err(|_| fail("title", Reason::BadTitle))?;
    variant.set_order(head.order());
    variant.random_seed = head.random_seed;
    variant.letters = head.letters;
    variant.unknown = root_unknown;
    Ok(Loaded { variant, format: Format::V3, warnings })
}
