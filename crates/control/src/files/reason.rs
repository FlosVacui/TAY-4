//! Причины отказа, место в файле и предупреждения. М-V-012; `variant-v3.md`,
//! раздел 7. Имена вариантов — коды таблицы; текстов здесь нет.

use core::fmt;

use crate::scheme::Position;
use crate::value::Letter;

/// Место отказа в файле.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// Строка, с единицы. Концы строк — CRLF, LF и CR.
    pub line: usize,
    /// Знак в строке, с единицы. BOM не считается.
    pub column: usize,
    /// Путь поля JSON — указатель RFC 6901: `/elements/0/params/1`, номера с
    /// нуля. Длинные имена обрезаны. Пусто — у `.vrt`, у всего файла и у ошибок
    /// синтаксиса.
    pub path: String,
}

/// Файл отвергнут: причина и место.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileError {
    /// Причина с подстановками.
    pub reason: Reason,
    /// Место. У недостающего поля — начало его объекта, а путь называет поле.
    /// `None` — отказ относится к файлу целиком.
    pub place: Option<Place>,
}

impl fmt::Display for FileError {
    /// Код и место — для журнала: `record_bad_sel 3:1`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.reason.code())?;
        match &self.place {
            Some(p) if p.path.is_empty() => write!(f, " {}:{}", p.line, p.column),
            Some(p) => write!(f, " {}:{} {}", p.line, p.column, p.path),
            None => Ok(()),
        }
    }
}

impl core::error::Error for FileError {}

/// Причина отказа. Куски файла в подстановках уже обрезаны до 32 знаков, а
/// управляющие знаки в них заменены. `variant-v3.md`, раздел 7.
///
/// Причины `io_error` здесь нет: файл читает оболочка.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reason {
    /// Больше 4 МиБ.
    TooLarge,
    /// Не JSON: синтаксис, кодировка, одиночный суррогат, корень не объект.
    NotJson,
    /// Вложенность больше 32.
    TooDeep,
    /// Повтор ключа; назван первый по тексту.
    DuplicateKey {
        /// Ключ.
        key: String,
    },
    /// Поле `format` не наше.
    NotVariant,
    /// Поле `version` не целое.
    VersionNotInteger,
    /// Файл более новой программы: сообщение MSG-061, а не «Испорчен».
    VersionNewer {
        /// Версия, как в файле.
        version: String,
    },
    /// v3 с номером меньше 3.
    VersionUnsupported {
        /// Версия, как в файле.
        version: String,
    },
    /// Название не строка, длиннее 200 знаков или с управляющим знаком.
    BadTitle,
    /// Порядок не "R" и не "N".
    BadOrder,
    /// Зерно не целое 0…4294967295.
    BadRandomSeed,
    /// `letters` не объект.
    BadLetters,
    /// Имя буквы не из ABCD.
    UnknownLetter {
        /// Имя.
        name: String,
        /// Русская буква в имени: на вид её не отличить от латинской.
        russian: Option<char>,
    },
    /// Значение буквы не число до 16 знаков.
    BadLetterValue {
        /// Буква.
        letter: Letter,
    },
    /// Нет записей.
    NoRecords,
    /// Отказ в записи звена.
    Record {
        /// Номер записи, с единицы.
        number: usize,
        /// Причина.
        reason: RecordReason,
    },
    /// У позиции нет выбранной записи.
    NotSelected(Position),
    /// У позиции выбрано несколько записей (v3).
    ManySelected(Position),
    /// Неизвестные поля больше 256 КиБ.
    UnknownTooLarge,
}

/// Причина отказа в записи звена.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RecordReason {
    /// Больше 500 записей.
    TooMany,
    /// Не объект JSON.
    NotObject,
    /// Строка `.vrt` короче 4 знаков.
    Short,
    /// Имя позиции — не один знак.
    BadName {
        /// Имя; пусто, если его нет или оно не строка.
        name: String,
    },
    /// Нет такой позиции.
    BadLetter {
        /// Буква.
        letter: String,
        /// Она же, если это русская буква: на вид «Н» и «H» не различить.
        russian: Option<char>,
    },
    /// Поле типа в `.vrt` — не число.
    TypeNotNumber,
    /// Тип в JSON — не целое.
    TypeNotInteger,
    /// Нет такого типа у позиции; предел — [`Position::max_type`].
    TypeRange {
        /// Тип, как в файле.
        kind: String,
        /// Позиция.
        position: Position,
    },
    /// Sel не «*» и не пробел (старые форматы).
    BadSel,
    /// `selected` не логическое.
    BadSelected,
    /// `params` не массив строк.
    ParamsNotStrings,
    /// Больше 20 параметров.
    TooManyParams,
    /// Параметр длиннее 16 знаков.
    ParamLong {
        /// Номер параметра, с единицы.
        param: usize,
    },
    /// Параметр не число, не буква и не пуст.
    ParamNotNumber {
        /// Номер параметра, с единицы.
        param: usize,
        /// Русская буква в значении: на вид её не отличить от A, B, C.
        russian: Option<char>,
    },
    /// Формула не строка.
    FormulaNotString,
    /// Формула длиннее 400 знаков.
    FormulaLong,
    /// Формула не у типа 21.
    FormulaExtra {
        /// Тип записи.
        kind: u8,
    },
}

impl Reason {
    /// Постоянный код причины. `variant-v3.md`, раздел 7.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::NotJson => "not_json",
            Self::TooDeep => "too_deep",
            Self::DuplicateKey { .. } => "duplicate_key",
            Self::NotVariant => "not_variant",
            Self::VersionNotInteger => "version_not_integer",
            Self::VersionNewer { .. } => "version_newer",
            Self::VersionUnsupported { .. } => "version_unsupported",
            Self::BadTitle => "bad_title",
            Self::BadOrder => "bad_order",
            Self::BadRandomSeed => "bad_random_seed",
            Self::BadLetters => "bad_letters",
            Self::UnknownLetter { .. } => "unknown_letter",
            Self::BadLetterValue { .. } => "bad_letter_value",
            Self::NoRecords => "no_records",
            Self::Record { reason, .. } => reason.code(),
            Self::NotSelected(_) => "not_selected",
            Self::ManySelected(_) => "many_selected",
            Self::UnknownTooLarge => "unknown_too_large",
        }
    }
}

impl RecordReason {
    /// Постоянный код причины.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::TooMany => "too_many_records",
            Self::NotObject => "record_not_object",
            Self::Short => "record_short",
            Self::BadName { .. } => "record_bad_name",
            Self::BadLetter { .. } => "record_bad_letter",
            Self::TypeNotNumber => "record_type_not_number",
            Self::TypeNotInteger => "record_type_not_integer",
            Self::TypeRange { .. } => "record_type_range",
            Self::BadSel => "record_bad_sel",
            Self::BadSelected => "record_bad_selected",
            Self::ParamsNotStrings => "record_params_not_strings",
            Self::TooManyParams => "record_too_many_params",
            Self::ParamLong { .. } => "record_param_long",
            Self::ParamNotNumber { .. } => "record_param_not_number",
            Self::FormulaNotString => "record_formula_not_string",
            Self::FormulaLong => "record_formula_long",
            Self::FormulaExtra { .. } => "record_formula_extra",
        }
    }

    /// Причина у записи `number` (с единицы).
    pub(super) fn of(self, number: usize) -> Reason {
        Reason::Record { number, reason: self }
    }
}

/// Имя поля, которого программа не знает.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldName {
    /// Номер записи с единицы; `None` — поле корня.
    pub record: Option<usize>,
    /// Имя; обрезано до 32 знаков, управляющие знаки заменены.
    pub name: String,
}

/// Имена полей для сообщения: первые 20 и общее число. Полей в файле могут быть
/// сотни тысяч, а показать надо одну строку.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldList {
    /// Первые поля в порядке файла.
    pub names: Vec<FieldName>,
    /// Сколько полей всего.
    pub total: usize,
}

impl FieldList {
    /// Сколько имён хранится.
    pub const MAX_NAMES: usize = 20;

    pub(super) fn push(&mut self, record: Option<usize>, name: &str) {
        self.total += 1;
        if self.names.len() < Self::MAX_NAMES {
            self.names.push(FieldName { record, name: quote(name) });
        }
    }
}

/// Предупреждение чтения: открытию не мешает. `variant-v3.md`, раздел 7.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Warning {
    /// В старом файле у позиции выбрано несколько записей; оставлена последняя.
    SeveralSelected {
        /// Позиция.
        position: Position,
        /// Сколько записей было выбрано.
        count: usize,
    },
    /// Пара «позиция, тип» записана несколько раз. Действует выбранная запись, а
    /// если её нет — первая.
    RepeatedType {
        /// Позиция.
        position: Position,
        /// Тип.
        kind: u8,
        /// Сколько раз.
        count: usize,
    },
    /// Знаки `.vrt` после позиции 164 не читаются.
    TailIgnored {
        /// Номер записи, с единицы.
        record: usize,
    },
    /// Строки `.vrt`, где текст есть только после позиции 255: они пропущены
    /// целиком.
    LinesIgnored {
        /// Номер первой такой строки файла, с единицы.
        first: usize,
        /// Сколько их.
        total: usize,
    },
    /// Последняя строка `.vrt` короче 164 знаков и без конца строки: файл,
    /// возможно, оборван, а последнее число — обрезано.
    Truncated {
        /// Номер записи, с единицы.
        record: usize,
    },
    /// Файл `.vrt` начинался с метки UTF-8: так его сохраняет Блокнот. Метка
    /// снята, данные те же.
    Utf8Bom,
    /// Поля JSON CONTROL 2 не читаются: CONTROL 2 таких не писал.
    FieldsIgnored(FieldList),
    /// Снимок v3 негоден и не прочитан: вариант открывается без него.
    SnapshotSkipped {
        /// Номер снимка, с единицы.
        number: usize,
        /// Какое поле неверно.
        place: Option<Place>,
    },
    /// `snapshots` не список или снимков больше 19: лишние не прочитаны.
    SnapshotsSkipped {
        /// Поле или первый лишний снимок.
        place: Option<Place>,
    },
    /// Неизвестные поля v3 сохранены и вернутся в файл без изменений.
    UnknownKept(FieldList),
}

impl Warning {
    /// В файле есть или было то, чего нет в прочитанном варианте: запись поверх
    /// него без копии это потеряет. `variant-v3.md`, раздел 6.
    #[must_use]
    pub const fn is_partial(&self) -> bool {
        match self {
            Self::TailIgnored { .. }
            | Self::LinesIgnored { .. }
            | Self::Truncated { .. }
            | Self::SnapshotSkipped { .. }
            | Self::SnapshotsSkipped { .. }
            | Self::FieldsIgnored(_) => true,
            Self::SeveralSelected { .. }
            | Self::RepeatedType { .. }
            | Self::Utf8Bom
            | Self::UnknownKept(_) => false,
        }
    }
}

/// Первая русская буква текста. Ею часто набирают латинскую: А, В, С, Н.
pub(super) fn russian(text: &str) -> Option<char> {
    text.chars().find(|c| matches!(c, 'А'..='я' | 'Ё' | 'ё'))
}

/// Кусок файла для сообщения: не длиннее 32 знаков, управляющие знаки заменены.
/// `variant-v3.md`, раздел 7.
pub(super) fn quote(text: &str) -> String {
    let limit = 32;
    let mut out: String = text
        .chars()
        .take(limit)
        .map(|c| if c.is_ascii_control() { char::REPLACEMENT_CHARACTER } else { c })
        .collect();
    if text.chars().nth(limit).is_some() {
        out.push('…');
    }
    out
}
