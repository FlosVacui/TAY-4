//! Проверки записи звена, общие для трёх форматов. М-V-009; `variant-v3.md`,
//! раздел 7. Порядок вызова задаёт чтение своего формата.

use super::json::{Fields, Node};
use super::reason::{FileError, Reason, RecordReason, Warning, clip, quote};
use crate::formula::MAX_FORMULA_LEN;
use crate::scheme::Position;
use crate::value::{Value, ValueError};
use crate::variant::{MAX_PARAMS, MAX_RECORDS, Record, UnknownField, Variant, VariantError};

type Result<T> = core::result::Result<T, FileError>;

/// Прочитанная запись, пока не решено, какая из выбранных действует.
pub(super) struct Draft {
    pub(super) position: Position,
    pub(super) kind: u8,
    pub(super) selected: bool,
    pub(super) params: Vec<Value>,
    pub(super) formula: String,
    pub(super) unknown: Vec<UnknownField>,
}

impl Draft {
    fn build(self) -> core::result::Result<Record, VariantError> {
        let mut record =
            Record::new(self.position, self.kind, self.selected, self.params, self.formula)?;
        record.unknown = self.unknown;
        Ok(record)
    }
}

/// Позиция по имени: один знак из `WRHGNfgvz`.
pub(super) fn position(name: &str) -> core::result::Result<Position, RecordReason> {
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => {
            Position::from_letter(c).ok_or_else(|| RecordReason::BadLetter { letter: quote(name) })
        }
        _ => Err(RecordReason::BadName { name: quote(name) }),
    }
}

/// Номер типа в пределах позиции; `shown` — как он записан в файле.
pub(super) fn kind(
    value: i64,
    shown: &str,
    position: Position,
) -> core::result::Result<u8, RecordReason> {
    match u8::try_from(value) {
        Ok(k) if (1..=position.max_type()).contains(&k) => Ok(k),
        _ => Err(RecordReason::TypeRange { kind: quote(shown), position }),
    }
}

/// Объект записи: номер с единицы и поля.
pub(super) struct Item<'a> {
    pub(super) number: usize,
    pub(super) fields: Fields<'a>,
}

impl<'a> Item<'a> {
    /// Начало проверки записи: предел 500, затем объект.
    pub(super) fn open(number: usize, node: Node<'a>) -> Result<Self> {
        if number > MAX_RECORDS {
            return Err(node.fail(RecordReason::TooMany.of(number)));
        }
        let fields = node.object().ok_or_else(|| node.fail(RecordReason::NotObject.of(number)))?;
        Ok(Self { number, fields })
    }

    /// Отказ в поле `key`.
    pub(super) fn fail(&self, key: &str, reason: RecordReason) -> FileError {
        self.fields.fail(key, reason.of(self.number))
    }

    pub(super) fn position(&self, key: &str) -> Result<Position> {
        let name = self.fields.get(key).and_then(|v| v.string());
        position(&name.unwrap_or_default()).map_err(|r| self.fail(key, r))
    }

    pub(super) fn kind(&self, at: Position) -> Result<u8> {
        let node = self.fields.get("type");
        node.and_then(|n| n.integer().map(|value| kind(value, n.raw(), at)))
            .unwrap_or(Err(RecordReason::TypeNotInteger))
            .map_err(|r| self.fail("type", r))
    }

    /// Значения параметров. `old` — старый формат: пробелы по краям значения
    /// снимаются, но в длину входят.
    pub(super) fn params(&self, old: bool) -> Result<Vec<Value>> {
        let Some(node) = self.fields.get("params") else { return Ok(Vec::new()) };
        let not_strings = |n: Node<'_>| n.fail(RecordReason::ParamsNotStrings.of(self.number));
        let items: Vec<_> = node.array().ok_or_else(|| not_strings(node))?.collect();
        let texts = items.iter().map(|i| i.string().ok_or_else(|| not_strings(*i)));
        let texts = texts.collect::<Result<Vec<_>>>()?;
        if let Some(extra) = items.get(MAX_PARAMS) {
            return Err(extra.fail(RecordReason::TooManyParams.of(self.number)));
        }
        let mut out = Vec::new();
        for (i, (item, text)) in items.iter().zip(&texts).enumerate() {
            out.push(param(i + 1, text, old).map_err(|r| item.fail(r.of(self.number)))?);
        }
        Ok(out)
    }

    /// Формула; поля нет — пусто.
    pub(super) fn formula(&self) -> Result<String> {
        let Some(node) = self.fields.get("formula") else { return Ok(String::new()) };
        match node.string() {
            None => Err(self.fail("formula", RecordReason::FormulaNotString)),
            Some(f) if f.chars().count() > MAX_FORMULA_LEN => {
                Err(self.fail("formula", RecordReason::FormulaLong))
            }
            Some(f) => Ok(f.into_owned()),
        }
    }
}

/// Значение параметра `number` (с единицы). М-V-009, шаг 6.7.
pub(super) fn param(
    number: usize,
    text: &str,
    old: bool,
) -> core::result::Result<Value, RecordReason> {
    // Длина проверяется до пробелов: их в файле CONTROL 2 быть не должно
    let refuse = |e| match e {
        ValueError::TooLong => RecordReason::ParamLong { param: number },
        ValueError::NotNumber => RecordReason::ParamNotNumber { param: number },
    };
    match Value::parse(text) {
        Err(ValueError::NotNumber) if old => Value::parse(text.trim_matches(is_blank)),
        value => value,
    }
    .map_err(refuse)
}

/// Пробельный знак старых форматов: код не больше 32. М-V-009.
pub(super) fn is_blank(c: char) -> bool {
    c <= ' '
}

/// В старом файле у позиции может быть выбрано несколько записей: остаётся
/// последняя. М-V-009, общий шаг 2.
pub(super) fn keep_last_selected(drafts: &mut [Draft], warnings: &mut Vec<Warning>) {
    for p in Position::ALL {
        let mut count = 0;
        for d in drafts.iter_mut().rev().filter(|d| d.position == p && d.selected) {
            count += 1;
            d.selected = count == 1;
        }
        if count > 1 {
            warnings.push(Warning::SeveralSelected { position: p, count });
        }
    }
}

/// Вариант из записей: выбор по каждой позиции и предупреждения о повторах.
pub(super) fn build(
    drafts: Vec<Draft>,
    warnings: &mut Vec<Warning>,
) -> core::result::Result<Variant, Reason> {
    let mut pairs: Vec<(Position, u8, usize)> = Vec::new();
    for d in &drafts {
        match pairs.iter_mut().find(|(p, k, _)| (*p, *k) == (d.position, d.kind)) {
            Some((.., count)) => *count += 1,
            None => pairs.push((d.position, d.kind, 1)),
        }
    }
    let records = drafts.into_iter().map(Draft::build).collect::<core::result::Result<_, _>>();
    let variant = records.and_then(Variant::new).map_err(|e| match e {
        VariantError::NotSelected(p) => Reason::NotSelected(p),
        VariantError::ManySelected(p) => Reason::ManySelected(p),
        // Остальное записи уже прошли поштучно
        _ => Reason::NoRecords,
    })?;
    warnings.extend(
        pairs
            .into_iter()
            .filter(|p| p.2 > 1)
            .map(|(position, kind, count)| Warning::RepeatedType { position, kind, count }),
    );
    Ok(variant)
}

/// Имя поля для предупреждения.
pub(super) fn shown_name(name: &str) -> String {
    clip(name, 200)
}
