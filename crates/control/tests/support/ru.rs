//! Русские тексты причин и предупреждений — слово в слово таблица раздела 7
//! `variant-v3.md`. Нужны для сверки с эталоном `tools/variant_v3.py`: ядро слов
//! не знает (ADR-0002, правило 3), словарь программы — 6.8.

use tay4_control::Variant;
use tay4_control::files::{
    FieldList, FieldName, Loss, Misfit, Note, Reason, RecordReason, Warning,
};

/// Имена полей через запятую и сколько осталось.
fn list(fields: &FieldList, name: impl Fn(&FieldName) -> String) -> String {
    let names: Vec<_> = fields.names.iter().map(name).collect();
    let more = match fields.total - names.len() {
        0 => String::new(),
        n => format!(" и ещё {n}"),
    };
    names.join(", ") + &more
}

/// Подсказка о русской букве.
fn hint(russian: Option<char>) -> String {
    russian.map_or_else(String::new, |c| format!("; похоже на русскую «{c}», нужна латинская"))
}

pub(crate) fn reason(r: &Reason) -> String {
    match r {
        Reason::TooLarge => "файл больше 4 МиБ".into(),
        Reason::NotJson => "не JSON".into(),
        Reason::TooDeep => "вложенность больше 32".into(),
        Reason::DuplicateKey { key } => format!("повтор ключа «{key}»"),
        Reason::NotVariant => "не вариант CONTROL 2 и не вариант ТАУ-4".into(),
        Reason::VersionNotInteger => "version не целое".into(),
        Reason::VersionNewer { version } => format!("версия {version} новее программы"),
        Reason::VersionUnsupported { version } => format!("версия {version} не поддерживается"),
        Reason::BadTitle => "title не строка до 200 знаков".into(),
        Reason::BadOrder => "order не \"R\" и не \"N\"".into(),
        Reason::BadRandomSeed => "randomSeed не целое 0..4294967295".into(),
        Reason::BadLetters => "letters не объект".into(),
        Reason::UnknownLetter { name, russian } => {
            format!("буква '{name}' не из ABCD{}", hint(*russian))
        }
        Reason::BadLetterValue { letter } => {
            format!("значение {} не число до 16 знаков", letter.text())
        }
        Reason::NoRecords => "нет записей".into(),
        Reason::Record { number, reason } => format!("запись {number}: {}", record(reason)),
        Reason::NotSelected(p) => format!("не выбрано звено {p}"),
        Reason::ManySelected(p) => format!("выбрано несколько звеньев {p}"),
        Reason::UnknownTooLarge => "неизвестные поля больше 256 КиБ".into(),
        other => format!("НЕТ ТЕКСТА: {}", other.code()),
    }
}

fn record(r: &RecordReason) -> String {
    match r {
        RecordReason::TooMany => "больше 500 записей".into(),
        RecordReason::NotObject => "не объект".into(),
        RecordReason::Short => "короче 4 знаков".into(),
        RecordReason::BadName { name } => format!("имя '{name}'"),
        RecordReason::BadLetter { letter, russian } => {
            format!("буква '{letter}' не из WRHGNfgvz{}", hint(*russian))
        }
        RecordReason::TypeNotNumber => "тип не число".into(),
        RecordReason::TypeNotInteger => "тип не целое".into(),
        RecordReason::TypeRange { kind, position } => {
            format!("тип {kind} вне 1..{} для {position}", position.max_type())
        }
        RecordReason::BadSel => "Sel не \"*\" и не \" \"".into(),
        RecordReason::BadSelected => "selected не true и не false".into(),
        RecordReason::ParamsNotStrings => "params не массив строк".into(),
        RecordReason::TooManyParams => "больше 20 параметров".into(),
        RecordReason::ParamLong { param } => format!("параметр {param} длиннее 16 знаков"),
        RecordReason::ParamNotNumber { param, russian } => {
            format!("параметр {param} не число{}", hint(*russian))
        }
        RecordReason::FormulaNotString => "формула не строка".into(),
        RecordReason::FormulaLong => "формула длиннее 400 знаков".into(),
        RecordReason::FormulaExtra { kind } => format!("формула у типа {kind}"),
        other => format!("НЕТ ТЕКСТА: {}", other.code()),
    }
}

pub(crate) fn warning(w: &Warning) -> String {
    let named = |f: &FieldName| match f.record {
        Some(n) => format!("запись {n}: {}", f.name),
        None => f.name.clone(),
    };
    match w {
        Warning::SeveralSelected { position, count } => {
            format!("{position}: выбрано записей {count}; оставлена последняя")
        }
        Warning::RepeatedType { position, kind, count } => format!(
            "{position}: тип {kind} записан {count} раза; действует выбранная запись, а если её \
             нет — первая"
        ),
        Warning::TailIgnored { record } => {
            format!("запись {record}: знаки после позиции 164 не читаются")
        }
        Warning::LinesIgnored { first, total } => {
            format!("строка {first}: знаки после позиции 255 не читаются; таких строк {total}")
        }
        Warning::Truncated { record } => format!(
            "запись {record}: последняя строка обрывается; файл, возможно, оборван, проверьте \
             параметры"
        ),
        Warning::Utf8Bom => "снята метка UTF-8 в начале файла".into(),
        Warning::FieldsIgnored(fields) => format!("поля не читаются: {}", list(fields, named)),
        Warning::SnapshotSkipped { number, .. } => {
            format!("снимок {number} не прочитан: данные неверны")
        }
        Warning::SnapshotsSkipped { .. } => {
            "снимки прочитаны не все: snapshots не список до 19 снимков".into()
        }
        Warning::UnknownKept(fields) => {
            format!("неизвестные поля сохранены без изменений: {}", list(fields, named))
        }
        other => format!("НЕТ ТЕКСТА: {other:?}"),
    }
}

pub(crate) fn loss(l: &Loss, v: &Variant) -> String {
    match l {
        Loss::Title => "название варианта".into(),
        Loss::Order(tay4_control::BlockOrder::RN) => "порядок блоков R → N".into(),
        Loss::Order(tay4_control::BlockOrder::NR) => "порядок блоков N → R".into(),
        Loss::Letters(all) => {
            let one: Vec<_> = all.iter().map(|(l, t)| format!("{} = {t}", l.text())).collect();
            format!("значения букв: {}", one.join(", "))
        }
        Loss::RandomSeed(s) => format!("зерно случайного воздействия {s}"),
        Loss::Snapshots(count) => format!("снимки: {count}"),
        Loss::Unknown(fields) => {
            let named = |f: &FieldName| match f.record {
                Some(n) => {
                    let r = &v.records()[n - 1];
                    format!("{}, тип {}: {}", r.position(), r.kind(), f.name)
                }
                None => f.name.clone(),
            };
            format!("неизвестные поля: {}", list(fields, named))
        }
        other => format!("НЕТ ТЕКСТА: {other:?}"),
    }
}

pub(crate) fn note(n: &Note) -> String {
    match n {
        Note::NewType { position, kind } => format!("{position}: типа {kind} нет в CONTROL 1.1"),
        Note::ManyRecords { count } => {
            format!("записей {count}, CONTROL 1.1 читает не больше 75")
        }
        other => format!("НЕТ ТЕКСТА: {other:?}"),
    }
}

pub(crate) fn misfit(m: &Misfit) -> String {
    match m {
        Misfit::Formula { position, kind } => format!("{position}, тип {kind}: формула"),
        Misfit::LongValue { position, kind, param, text } => {
            format!("{position}, тип {kind}: параметр {param} «{text}» длиннее 8 знаков")
        }
        other => format!("НЕТ ТЕКСТА: {other:?}"),
    }
}
