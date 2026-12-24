//! Русский текст сообщения для программ без окна. Слова берутся из общего
//! словаря `app/i18n/msg.ru.json`: второго перевода нет.
//!
//! Подстановки записаны в формате ICU. Здесь разбираются только виды, которые
//! в словаре есть: `{имя}`, `select` и `plural` с ветвями `=0` и `other`.
//! Полноту держит тест по всему словарю.

use std::collections::BTreeMap;

use serde_json::Value as Json;

use crate::problem::{ArgValue, MsgCode, Place, Problem};

const DICTIONARY: &str = include_str!("../../../app/i18n/msg.ru.json");

type Args = BTreeMap<String, ArgValue>;

fn dictionary() -> Json {
    serde_json::from_str(DICTIONARY).unwrap_or_default()
}

fn show(value: Option<&ArgValue>) -> Option<String> {
    Some(match value? {
        ArgValue::Number(x) => x.to_string(),
        ArgValue::Text(s) => s.clone(),
    })
}

/// Конец скобки, открытой в начале `s`: кавычки ICU скобок не прячут — в
/// словаре такого нет.
fn closing(s: &str) -> Option<usize> {
    let mut depth = 0_u32;
    for (i, b) in s.bytes().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Ветвь `select` или `plural`: точное совпадение, иначе `other`.
fn branch(mut rest: &str, value: &str) -> Option<String> {
    let mut other = None;
    while let Some(open) = rest.find('{') {
        let name = rest[..open].trim();
        let end = open + closing(&rest[open..])?;
        let body = &rest[open + 1..end];
        if name == value || name.strip_prefix('=') == Some(value) {
            return Some(body.to_owned());
        }
        if name == "other" {
            other = Some(body.to_owned());
        }
        rest = &rest[end + 1..];
    }
    other
}

/// Подстановка. `None` — нет аргумента или вид записи незнаком.
fn format(source: &str, args: &Args) -> Option<String> {
    let mut out = String::new();
    let mut rest = source;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let end = open + closing(&rest[open..])?;
        let mut parts = rest[open + 1..end].splitn(3, ',');
        let value = show(args.get(parts.next()?.trim()))?;
        match (parts.next().map(str::trim), parts.next()) {
            (None, _) => out.push_str(&value),
            (Some("select"), Some(list)) => out.push_str(&format(&branch(list, &value)?, args)?),
            (Some("plural"), Some(list)) => {
                out.push_str(&format(&branch(list, &value)?.replace('#', &value), args)?);
            }
            _ => return None,
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Some(out.replace("''", "'"))
}

fn place(at: &Place) -> String {
    let mut s = String::new();
    if let (Some(line), Some(column)) = (at.line, at.column) {
        s += &format!(" Строка {line}, знак {column}");
        if let Some(path) = &at.path {
            s += &format!(", поле {path}");
        }
        s.push('.');
    }
    if let (Some(position), Some(kind)) = (at.position, at.kind) {
        let position = serde_json::to_value(position).unwrap_or_default();
        s += &format!(" {}, тип {kind}", position.as_str().unwrap_or_default());
        if let Some(param) = at.param {
            s += &format!(", параметр {}", param + 1);
        }
        if let Some(n) = at.char {
            s += &format!(", знак {n}");
        }
        s.push('.');
    }
    s
}

/// Сообщение одной строкой: номер, заголовок, причина, место.
///
/// Советов окна («показана готовая часть», «выберите другой файл») здесь нет:
/// у программы без окна они неверны.
#[must_use]
pub fn line(problem: &Problem) -> String {
    let book = dictionary();
    let known =
        |s: Option<&str>| s.and_then(|s| format(s, &problem.args)).filter(|s| !s.is_empty());
    let mut parts = Vec::new();
    if let Some(msg) = problem.msg {
        let entry = &book["messages"][msg.text()];
        let title = known(entry["title"].as_str()).unwrap_or_default();
        parts.push(format!("{}. {title}.", msg.text()));
        // Текст с подстановками называет звено или значение: он нужен всегда
        let about_window = matches!(msg, MsgCode::M027 | MsgCode::M034 | MsgCode::M065);
        parts.extend(known(entry["text"].as_str().filter(|_| !about_window)));
    }
    if let Some(reason) = problem.reason {
        parts.extend(known(book["reasons"][reason.text()].as_str()));
    }
    let at = problem.at.as_deref().map(place).unwrap_or_default();
    format!("{}{at}", parts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::problem::ReasonCode;

    fn args(list: &[(&str, ArgValue)]) -> Args {
        list.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect()
    }

    #[test]
    fn placeholders() {
        let one = |s: &str, x: ArgValue| format(s, &args(&[("x", x)]));
        let text = |s: &str| ArgValue::Text(s.into());
        assert_eq!(one("a {x} ''б''", text("1")).as_deref(), Some("a 1 'б'"));
        assert_eq!(one("нет {y}", text("1")), None);
        let select = "z{x, select, none {} other {; это «{x}»}}.";
        assert_eq!(one(select, text("none")).as_deref(), Some("z."));
        assert_eq!(one(select, text("Н")).as_deref(), Some("z; это «Н»."));
        let plural = "{x, plural, =0 {} other { и ещё #}}";
        assert_eq!(one(plural, ArgValue::Number(0.0)).as_deref(), Some(""));
        assert_eq!(one(plural, ArgValue::Number(7.0)).as_deref(), Some(" и ещё 7"));
        assert_eq!(one("{x, date, short}", text("1")), None);
        assert_eq!(one("{x", text("1")), None);
    }

    /// Все строки словаря разбираются: незнакомого вида подстановки нет.
    #[test]
    fn whole_dictionary_is_readable() {
        let book = dictionary();
        let mut names = Args::new();
        let mut collect = |s: &str| {
            for (i, _) in s.match_indices('{') {
                let name = s[i + 1..].split([',', '}', ' ', '{']).next().unwrap();
                if !name.is_empty() {
                    names.insert(name.into(), ArgValue::Text("1".into()));
                }
            }
        };
        let strings: Vec<String> = book["messages"]
            .as_object()
            .unwrap()
            .values()
            .flat_map(|m| m.as_object().unwrap().values())
            .chain(book["reasons"].as_object().unwrap().values())
            .map(|s| s.as_str().unwrap().to_owned())
            .collect();
        strings.iter().for_each(|s| collect(s));
        assert!(strings.len() > 300);
        for s in &strings {
            let done = format(s, &names).unwrap_or_else(|| panic!("{s}"));
            assert!(!done.contains(['{', '}']), "{done}");
        }
        for code in MsgCode::ALL {
            assert!(line(&Problem::new(*code)).starts_with(code.text()));
        }
        for reason in ReasonCode::ALL {
            assert!(book["reasons"][reason.text()].is_string(), "{}", reason.text());
        }
    }

    #[test]
    fn whole_line() {
        let e = tay4_control::files::read(b"*W 1\n\xCD\xCD 1", "x.vrt").unwrap_err();
        let p = crate::translate::file(&e);
        let want = "Запись 2: буква 'Н' не из WRHGNfgvz; похоже на русскую «Н», нужна латинская. \
                    Строка 2, знак 2.";
        assert_eq!(line(&Problem { msg: None, ..p.clone() }), want);
        assert_eq!(
            line(&Problem { msg: Some(MsgCode::M027), ..p }),
            format!("MSG-027. Не удалось открыть вариант. {want}")
        );
        let p = Problem::new(MsgCode::M007).text("blocks", "W, R");
        assert_eq!(line(&p), "MSG-007. Неверно задан элемент системы. Звено: W, R.");
        // Номер параметра человек считает с единицы
        let at = Place {
            position: Some(crate::problem::Position::W),
            kind: Some(5),
            param: Some(2),
            ..Place::default()
        };
        assert!(line(&p.at(at)).ends_with("Звено: W, R. W, тип 5, параметр 3."));
        let p = crate::translate::interrupted();
        assert_eq!(line(&p), "MSG-034. Расчёт не удался. Счёт прерван.");
    }
}
