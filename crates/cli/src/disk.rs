//! Диск, консоль и часы — единственное место с правом на них (ADR-0002,
//! правило 5).
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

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
    /// Заменить не дали: нет прав, или файл открыт в другой программе.
    Held,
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
    let old = foreign(path)?;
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
    replace(&beside(&target, data)?, &target)
}

/// Прежнее содержимое, если это не вариант.
fn foreign(path: &Path) -> Result<Vec<u8>> {
    let old = read(path)?;
    if files::is_variant(&old) { Err(Refusal::Variant) } else { Ok(old) }
}

/// Перенести временный файл на место прежнего. Пока он писался, туда могли
/// положить вариант, поэтому прежний файл проверяется ещё раз, прямо перед
/// переносом. При отказе временный удаляется.
fn replace(temporary: &Path, target: &Path) -> Result<()> {
    let done = foreign(target).and_then(|_| {
        fs::rename(temporary, target).map_err(|e| {
            if !cfg!(windows) || e.kind() != ErrorKind::PermissionDenied {
                return e.into();
            }
            // Файл, открытый в другой программе, Windows тоже называет
            // недоступным. Точнее скажет попытка открыть его на запись
            match OpenOptions::new().write(true).open(target) {
                Err(e) if is_busy(&e) => e.into(),
                _ => Refusal::Held,
            }
        })
    });
    if done.is_err() {
        _ = fs::remove_file(temporary);
    }
    done
}

/// Файл занят другой программой: у Windows это отказ общего доступа (32) и
/// блокировка части файла (33).
pub(crate) fn is_busy(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::ResourceBusy | ErrorKind::ExecutableFileBusy)
        || (cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)))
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

/// Вывод ошибок — консоль, а не файл и не канал?
pub(crate) fn is_console() -> bool {
    io::stderr().is_terminal()
}

/// Переписать текущую строку консоли.
pub(crate) fn overwrite(line: &str) {
    let mut out = io::stderr().lock();
    _ = write!(out, "\r{line}").and_then(|()| out.flush());
}

/// Не чаще десяти раз в секунду.
#[derive(Default)]
pub(crate) struct Pace(Mutex<Option<Instant>>);

impl Pace {
    pub(crate) fn is_due(&self) -> bool {
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let due = last.is_none_or(|t| t.elapsed() >= Duration::from_millis(100));
        if due {
            *last = Some(Instant::now());
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Вариант, положенный на место прежнего файла, пока писался временный, цел.
    #[test]
    fn target_is_checked_right_before_the_move() {
        let path = std::env::temp_dir().join(format!("tay4-race-{}.csv", std::process::id()));
        let temporary = beside(&path, b"1").unwrap();
        fs::write(&path, b"*W 1\r\n").unwrap();
        assert!(matches!(replace(&temporary, &path), Err(Refusal::Variant)));
        assert_eq!((fs::read(&path).unwrap(), temporary.exists()), (b"*W 1\r\n".to_vec(), false));
        fs::write(&path, b"w;A\n").unwrap();
        replace(&beside(&path, b"1").unwrap(), &path).unwrap();
        assert_eq!((fs::read(&path).unwrap(), temporary.exists()), (b"1".to_vec(), false));
        fs::remove_file(&path).unwrap();
    }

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
