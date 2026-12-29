//! Файлы варианта: чтение трёх форматов и запись (`variant-v3.md`; М-V-008…
//! М-V-012; FR-FIL-001…FR-FIL-006).
//!
//! Здесь только байты: диск, временный файл, копия `.bak` и имена — дело
//! оболочки (ADR-0002, правило 4). Что ей для этого надо знать о содержимом,
//! говорят [`needs_backup`] и [`autosave_target`].
//!
//! Отказ чтения — [`FileError`]: код причины с подстановками и место в файле.
//! Текст выбирает интерфейс.

mod json;
mod old;
mod reason;
mod record;
mod snapshots;
mod v3;
mod write;

pub(crate) use old::to_cp1251;
pub use reason::{FieldList, FieldName, FileError, Place, Reason, RecordReason, Warning};
pub use snapshots::left_out;
pub use write::{Export, Loss, Misfit, Note, UnknownFieldError, to_control2, to_v3, to_vrt};

use crate::variant::Variant;

/// Наибольший размер файла любого формата, байт. `variant-v3.md`, раздел 11.
///
/// Оболочка читает файл не дальше `MAX_FILE_SIZE + 1` байт: этого хватает для
/// отказа [`Reason::TooLarge`], а огромный файл в память не попадает.
pub const MAX_FILE_SIZE: usize = 4 * 1024 * 1024;
/// Сколько байт неизвестные поля и снимки вместе могут добавить к записанному
/// файлу; при чтении предел действует только на неизвестные поля. Для программы, которая снимков не знает, они — тоже неизвестное поле.
/// `variant-v3.md`, раздел 8.
pub const MAX_UNKNOWN_SIZE: usize = 256 * 1024;
/// Наибольшая вложенность скобок JSON. `variant-v3.md`, раздел 11.
pub const MAX_DEPTH: usize = 32;

const FORMAT_V3: &str = "TAU-4 CONTROL variant";
const VERSION_V3: i64 = 3;
const FORMAT_CONTROL2: &str = "CONTROL 2 variant";
const VERSION_CONTROL2: i64 = 1;
const ROOT_KEYS: [&str; 8] =
    ["format", "version", "title", "order", "randomSeed", "letters", "elements", "snapshots"];
const RECORD_KEYS: [&str; 5] = ["position", "type", "selected", "params", "formula"];

/// Формат файла варианта. `variant-v3.md`, раздел 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// JSON «TAU-4 CONTROL variant», версия 3.
    V3,
    /// JSON «CONTROL 2 variant», версия 1.
    Control2,
    /// Строки `.vrt` CONTROL 1.1 и ТАУ-3.
    Vrt,
}

/// Прочитанный файл. `variant-v3.md`, раздел 7.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    /// Вариант.
    pub variant: Variant,
    /// Формат файла — по содержимому, а не по имени.
    pub format: Format,
    /// О чём сказать пользователю; открытию не мешает.
    pub warnings: Vec<Warning>,
}

impl Loaded {
    /// Прочитано не всё, что есть или было в файле. Запись поверх него потеряет
    /// остальное, поэтому сначала нужна копия. `variant-v3.md`, раздел 6.
    #[must_use]
    pub fn is_partial(&self) -> bool {
        self.warnings.iter().any(Warning::is_partial)
    }
}

fn has_extension(name: &str, extension: &[u8]) -> bool {
    let name = name.as_bytes();
    let start = name.len().saturating_sub(extension.len());
    name[start..].eq_ignore_ascii_case(extension)
}

/// Чтение файла любого из трёх форматов. М-V-009; `variant-v3.md`, раздел 7.
///
/// Формат — JSON, если имя кончается на `.json` или первый непробельный знак —
/// `{`; иначе `.vrt`. От `name` нужно только расширение.
///
/// # Errors
/// [`FileError`]: первая причина по порядку проверок раздела 7.
pub fn read(data: &[u8], name: &str) -> Result<Loaded, FileError> {
    if data.len() > MAX_FILE_SIZE {
        return Err(FileError { reason: Reason::TooLarge, place: None });
    }
    let body = json::without_bom(data);
    let first = body.iter().find(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'));
    if !has_extension(name, b".json") && first != Some(&b'{') {
        return old::read_vrt(body, body.len() < data.len());
    }
    let root = json::parse(body)?;
    let fields = root.object().ok_or_else(|| root.fail(Reason::NotJson))?;
    match fields.get("format").and_then(|f| f.string()).as_deref() {
        Some(FORMAT_V3) => v3::read(&fields),
        Some(FORMAT_CONTROL2) => old::read_control2(&fields),
        _ => Err(fields.fail("format", Reason::NotVariant)),
    }
}

/// Похоже ли содержимое на вариант любого формата, в том числе испорченный или
/// от более новой программы. Нужна тем, кто пишет в файл не вариант: такой файл
/// они не трогают. FR-CLI-016.
///
/// Имени нет намеренно: вариант остаётся вариантом под любым именем. JSON узнаётся
/// по названию формата, `.vrt` — по любой читаемой записи, и то и другое — в
/// UTF-16 тоже. Огромному файлу хватает начала.
#[must_use]
pub fn is_variant(data: &[u8]) -> bool {
    if data.contains(&0) {
        // UTF-16: без нулей от латиницы и цифр остаётся обычный текст
        let data =
            data.strip_prefix(b"\xFF\xFE").or(data.strip_prefix(b"\xFE\xFF")).unwrap_or(data);
        return is_variant(&data.iter().copied().filter(|b| *b != 0).collect::<Vec<_>>());
    }
    let body = json::without_bom(data);
    let has = |name: &str| body.windows(name.len()).any(|w| w == name.as_bytes());
    let first = body.iter().find(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'));
    if first == Some(&b'{') {
        // Название может быть записано через \u: тогда его узнает только разбор
        return has(FORMAT_V3) || has(FORMAT_CONTROL2) || read(data, "").is_ok();
    }
    // Начало испорчено. Название — с кавычками: без них оно бывает и именем файла
    // в журнале
    let quoted = |name: &str| has(&format!("\"{name}\""));
    quoted(FORMAT_V3) || quoted(FORMAT_CONTROL2) || old::has_vrt_record(body)
}

/// Нужна ли копия `.bak`, прежде чем записать формат `target` поверх файла с
/// содержимым `existing`: да, если там другой формат, файл не читается или
/// прочитано не всё ([`Loaded::is_partial`]), или всего прочитанного обратно не записать
/// ([`left_out`]). `variant-v3.md`, раздел 6.
///
/// Файл более новой программы не читается, поэтому и он будет скопирован. В
/// пустом файле терять нечего: копия не нужна.
#[must_use]
pub fn needs_backup(existing: &[u8], name: &str, target: Format) -> bool {
    // Снимки сверх предела читаются, а запись их выбросит
    let whole = |l: &Loaded| !l.is_partial() && left_out(&l.variant) == 0;
    !existing.is_empty() && read(existing, name).map_or(true, |l| l.format != target || !whole(&l))
}

/// Куда пишут автозапись и «Сохранить». `variant-v3.md`, раздел 6; FR-FIL-005.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SaveTarget {
    /// В тот же файл в этом формате.
    Same(Format),
    /// В новый файл v3 рядом, `<имя>.json`; прежний файл остаётся как был.
    NewJson,
}

/// Что делает автозапись с файлом, открытым в формате `format` под именем
/// `name`. `variant-v3.md`, раздел 6; М-V-010, шаг 3; FR-FIL-005.
#[must_use]
pub fn autosave_target(format: Format, name: &str, variant: &Variant) -> SaveTarget {
    match format {
        Format::Vrt if write::misfits(variant).is_empty() => SaveTarget::Same(Format::Vrt),
        Format::Vrt => SaveTarget::NewJson,
        // JSON внутри файла `.vrt`: JSON в такой файл не пишется.
        _ if has_extension(name, b".vrt") => SaveTarget::NewJson,
        _ => SaveTarget::Same(Format::V3),
    }
}
