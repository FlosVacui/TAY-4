//! Файл таблиц `Control.tab`: чистка кодов оформления, блок с датой и линиями,
//! кодировки Windows-1251 и CP866. М-I-006, М-I-007, М-I-009; FR-OUT-003…006.
//!
//! Дату даёт вызывающий: ядро времени не читает. Файл и его место — тоже его
//! дело (М-I-008).

use crate::files::to_cp1251;

/// Линия из 72 знаков «-».
const RULE: &str = "------------------------------------------------------------------------";

/// Знаков в дате `YYYY-MM-DD HH:MM:SS`.
const DATE_LEN: usize = 19;

/// Кодировка строк таблицы. FR-OUT-004.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Encoding {
    /// Windows-1251.
    #[default]
    Windows1251,
    /// CP866 по признаку `code.dos`: перекодируются только буквы А…я, остальные
    /// знаки остаются байтами 1251, как в CONTROL 1.1. М-I-006.
    Dos,
}

/// Знака нет в Windows-1251: файл не пишется, знак назван.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unencodable {
    /// Строка таблицы, с единицы.
    pub line: usize,
    /// Знак.
    pub symbol: char,
}

/// Строка без кодов оформления `\_`, `\g`, `\l`, `\n`, `\s`; от `\^` остаётся
/// `^`. Один проход, как велит М-I-006.
#[must_use]
pub fn clean(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        if let Some(next) = chars.next().filter(|c| !matches!(c, '_' | 'g' | 'l' | 'n' | 's')) {
            out.push(next);
        }
    }
    out
}

/// Блок файла: дата, линия, непустые строки, линия; каждая кончается CRLF.
/// М-I-007. `date` — `YYYY-MM-DD HH:MM:SS`, местное время.
///
/// Блок дописывается к файлу сразу за его последним байтом.
///
/// # Errors
/// [`Unencodable`] — знака нет в Windows-1251. Замены «?» нет: файл с ней выдал
/// бы чужие данные за настоящие.
pub fn block(date: &str, lines: &[String], encoding: Encoding) -> Result<Vec<u8>, Unencodable> {
    let mut out = Vec::new();
    // Дата и линии — ASCII, их перекодировка не меняет
    let mut put = |number: usize, line: &str| -> Result<(), Unencodable> {
        out.extend(encode(line, encoding).map_err(|e| Unencodable { line: number, ..e })?);
        out.extend(b"\r\n");
        Ok(())
    };
    put(0, date)?;
    put(0, RULE)?;
    for (i, line) in lines.iter().enumerate() {
        let line = clean(line);
        if !line.is_empty() {
            put(i + 1, &line)?;
        }
    }
    put(0, RULE)?;
    Ok(out)
}

/// Это файл таблиц: он начинается так, как пишет [`block`], — дата и линия из 72
/// «-». Дописывать блок можно только в такой файл и в пустой. FR-CLI-016.
#[must_use]
pub fn is_sheet(data: &[u8]) -> bool {
    let digits = |(i, b): (usize, &u8)| match i {
        4 | 7 => *b == b'-',
        10 => *b == b' ',
        13 | 16 => *b == b':',
        _ => b.is_ascii_digit(),
    };
    let Some((date, rest)) = data.split_at_checked(DATE_LEN) else { return false };
    let rest = rest.strip_prefix(b"\r\n").and_then(|r| r.strip_prefix(RULE.as_bytes()));
    date.iter().enumerate().all(digits) && rest.is_some_and(|r| r.starts_with(b"\r\n"))
}

/// Байты строки. М-I-006, М-I-009.
///
/// # Errors
/// [`Unencodable`]; номер строки здесь — ноль.
pub fn encode(text: &str, encoding: Encoding) -> Result<Vec<u8>, Unencodable> {
    let byte = |symbol: char| {
        let b = to_cp1251(symbol).ok_or(Unencodable { line: 0, symbol })?;
        Ok(match (encoding, b) {
            (Encoding::Dos, 0xC0..=0xEF) => b - 0x40,
            (Encoding::Dos, 0xF0..) => b - 0x10,
            _ => b,
        })
    };
    text.chars().map(byte).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m_i_006_codes() {
        for (line, want) in [
            ("a\\_1", "a1"),
            ("p\\^2", "p^2"),
            ("x\\_\\n", "x"),
            ("v\\x", "vx"),
            ("конец\\", "конец"),
            ("щ\\g", "щ"),
            ("\\_\\g\\n", ""),
            ("\\_g\\n", "g"),
        ] {
            assert_eq!(clean(line), want, "{line}");
        }
        for n in 0..=6 {
            assert_eq!(clean(&"\\".repeat(n)), "\\".repeat(n / 2));
        }
    }

    #[test]
    fn m_i_006_encodings() {
        let win = [0xD2, 0xE0, 0xE1, 0xEB, 0xE8, 0xF6, 0xE0];
        let dos = [0x92, 0xA0, 0xA1, 0xAB, 0xA8, 0xE6, 0xA0];
        assert_eq!(encode("Таблица", Encoding::Windows1251), Ok(win.into()));
        assert_eq!(encode("Таблица", Encoding::Dos), Ok(dos.into()));
        // края диапазонов; Ё, ё, № и кавычки не меняются
        let edges = "АпряЁё№«»";
        let same = [0xA8, 0xB8, 0xB9, 0xAB, 0xBB];
        let win = encode(edges, Encoding::Windows1251).unwrap();
        assert_eq!(win, [&[0xC0, 0xEF, 0xF0, 0xFF][..], &same].concat());
        let dos = encode(edges, Encoding::Dos).unwrap();
        assert_eq!(dos, [&[0x80, 0xAF, 0xE0, 0xEF][..], &same].concat());
        assert_eq!(encode("aω", Encoding::Dos), Err(Unencodable { line: 0, symbol: 'ω' }));
    }

    #[test]
    fn m_i_007_block() {
        let lines = ["", " 1.0 ", "\\_\\g", "-", ""].map(String::from);
        let got = block("2026-12-24 01:02:03", &lines, Encoding::Windows1251).unwrap();
        let text = String::from_utf8(got).unwrap();
        assert_eq!(text, format!("2026-12-24 01:02:03\r\n{RULE}\r\n 1.0 \r\n-\r\n{RULE}\r\n"));
        assert_eq!(RULE.len(), 72);
        assert!(is_sheet(text.as_bytes()));
        for bad in [
            "",
            "w;A;code\n0.01;1;\n",
            "2026-12-24 01:02:03\r\n",
            &text.replace("2026", "202x"),
            &text.replace(' ', "T"),
            &text.replacen("-\r\n", "\r\n", 1),
            &text.replacen("-\r\n", "--\r\n", 1),
            &text[1..],
        ] {
            assert!(!is_sheet(bad.as_bytes()), "{bad}");
        }
        let empty = block("d", &["".into(), "".into()], Encoding::Dos).unwrap();
        assert_eq!(empty.iter().filter(|&&b| b == b'\n').count(), 3);
        let bad = block("d", &["a".into(), "λ".into()], Encoding::Dos);
        assert_eq!(bad, Err(Unencodable { line: 2, symbol: 'λ' }));
    }
}
