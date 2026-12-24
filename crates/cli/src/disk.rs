//! Диск, консоль и часы — единственное место с правом на них (ADR-0002,
//! правило 5).
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use tay4_control::files::{self, MAX_FILE_SIZE};
use tay4_control::tables::is_sheet;

/// Файл не дальше предела варианта и ещё одного байта.
pub(crate) fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    File::open(path)?.take(MAX_FILE_SIZE as u64 + 1).read_to_end(&mut data)?;
    Ok(data)
}

/// Как записать файл.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rule {
    /// Только новый: занятое имя — отказ.
    New,
    /// Можно заменить прежний.
    Replace,
    /// Дописать в конец; файла нет — создать.
    Append,
}

/// Почему файл не записан.
#[derive(Debug)]
pub(crate) enum Refusal {
    /// Имя занято, а заменять не велено.
    Occupied,
    /// Под этим именем лежит вариант: его не заменяют и в него не дописывают.
    Variant,
    /// Дописать можно только в файл таблиц.
    NotSheet,
    /// На месте папки из пути стоит файл.
    NotFolder(PathBuf),
    /// Отказ системы.
    System(io::Error),
}

impl From<io::Error> for Refusal {
    fn from(e: io::Error) -> Self {
        Self::System(e)
    }
}

type Result<T> = core::result::Result<T, Refusal>;

/// Записать файл. Недостающие папки создаются (FR-CLI-017). Не удалось —
/// прежний файл цел, а начатый новый удаляется. Вариант не портится ни при каком
/// правиле: у одного файла бывает несколько имён, поэтому смотрят в сам файл
/// (FR-CLI-016).
pub(crate) fn write(path: &Path, data: &[u8], rule: Rule) -> Result<()> {
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(folder).map_err(|e| {
            let file = folder.ancestors().find(|p| p.is_file());
            file.map_or(Refusal::System(e), |p| Refusal::NotFolder(p.to_owned()))
        })?;
    }
    let Ok(m) = fs::metadata(path) else { return create(path, data) };
    if m.is_dir() {
        return Err(io::Error::from(ErrorKind::IsADirectory).into());
    }
    if !m.is_file() {
        // Канал или устройство, например /dev/stdout: заменять его файлом нельзя
        return Ok(OpenOptions::new().write(true).open(path)?.write_all(data)?);
    }
    if rule == Rule::New {
        return Err(Refusal::Occupied);
    }
    let old = read(path)?;
    if files::is_variant(&old) {
        return Err(Refusal::Variant);
    }
    if rule == Rule::Append {
        if !old.is_empty() && !is_sheet(&old) {
            return Err(Refusal::NotSheet);
        }
        return Ok(append(path, data, m.len())?);
    }
    if m.permissions().readonly() {
        return Err(io::Error::from(ErrorKind::PermissionDenied).into());
    }
    // Ссылка остаётся ссылкой, меняется её файл
    let target = fs::canonicalize(path)?;
    let temporary = beside(&target, data)?;
    Ok(fs::rename(&temporary, &target).inspect_err(|_| _ = fs::remove_file(&temporary))?)
}

/// Новый файл: сначала целиком под временным именем. Появившийся за это время
/// чужой файл не затирается: имя занимают до переноса, и занять его может только
/// один.
fn create(path: &Path, data: &[u8]) -> Result<()> {
    let temporary = beside(path, data)?;
    let done = match OpenOptions::new().write(true).create_new(true).open(path) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Err(Refusal::Occupied),
        Err(e) => Err(e.into()),
        Ok(empty) => {
            drop(empty);
            fs::rename(&temporary, path).map_err(|e| {
                _ = fs::remove_file(path);
                e.into()
            })
        }
    };
    if done.is_err() {
        _ = fs::remove_file(&temporary);
    }
    done
}

/// Записать данные рядом, под именем `<файл>.<номер процесса>.tmp`.
fn beside(path: &Path, data: &[u8]) -> io::Result<PathBuf> {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    let name = PathBuf::from(name);
    let mut file = OpenOptions::new().write(true).create_new(true).open(&name)?;
    let done = file.write_all(data).and_then(|()| file.sync_all());
    if done.is_err() {
        drop(file);
        _ = fs::remove_file(&name);
    }
    done.map(|()| name)
}

/// Неполный блок убирается: длина возвращается к прежней.
fn append(path: &Path, data: &[u8], length: u64) -> io::Result<()> {
    let mut file = OpenOptions::new().append(true).open(path)?;
    let done = file.write_all(data).and_then(|()| file.sync_all());
    if done.is_err() {
        _ = file.set_len(length);
    }
    done
}

/// Это один и тот же файл? Ещё не созданные сравниваются по полному пути.
pub(crate) fn is_same(a: &Path, b: &Path) -> bool {
    let full = |p: &Path| {
        fs::canonicalize(p).or_else(|_| {
            let p = std::path::absolute(p)?;
            // Папка может быть ссылкой, хотя файла ещё нет
            match (p.parent().map(fs::canonicalize), p.file_name()) {
                (Some(Ok(folder)), Some(name)) => Ok(folder.join(name)),
                _ => Ok::<_, io::Error>(p),
            }
        })
    };
    let (Ok(a), Ok(b)) = (full(a), full(b)) else { return a == b };
    // У Windows и macOS регистр имени обычно не важен. Лишний отказ безопасен
    a == b || a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Местное время `YYYY-MM-DD HH:MM:SS` для строки даты. М-I-007.
pub(crate) fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Строка в стандартный вывод. Закрытый канал — не повод падать: код возврата
/// всё равно нужен (FR-CLI-014).
pub(crate) fn say(line: &str) {
    _ = writeln!(io::stdout().lock(), "{line}");
}

/// Строка в вывод ошибок.
pub(crate) fn complain(line: &str) {
    _ = writeln!(io::stderr().lock(), "{line}");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Новый файл пишется под временным именем: занятое временное имя — отказ, а
    /// под настоящим ничего не появляется.
    #[test]
    fn new_file_goes_through_a_temporary_one() {
        let path = std::env::temp_dir().join(format!("tay4-cli-{}.csv", std::process::id()));
        let temporary = beside(&path, b"").unwrap();
        for rule in [Rule::New, Rule::Replace, Rule::Append] {
            assert!(matches!(write(&path, b"1", rule), Err(Refusal::System(_))), "{rule:?}");
            assert!(!path.exists());
        }
        fs::remove_file(&temporary).unwrap();
        write(&path, b"1", Rule::New).unwrap();
        assert!(!temporary.exists());
        assert!(matches!(create(&path, b"2"), Err(Refusal::Occupied)));
        assert!(!temporary.exists());
        assert_eq!(fs::read(&path).unwrap(), b"1");
        fs::remove_file(&path).unwrap();
    }
}
