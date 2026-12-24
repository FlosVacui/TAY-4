//! Диск, консоль и часы — единственное место с правом на них (ADR-0002,
//! правило 5).
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use tay4_control::files::MAX_FILE_SIZE;

/// Вариант: не дальше предела и ещё одного байта.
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

/// Записать файл. Недостающие папки создаются (FR-CLI-017). Не удалось —
/// прежний файл цел, а начатый новый удаляется.
pub(crate) fn write(path: &Path, data: &[u8], rule: Rule) -> io::Result<()> {
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(folder)?;
    }
    match (rule, fs::metadata(path)) {
        // Канал или устройство, например /dev/stdout: заменять его файлом нельзя
        (_, Ok(m)) if !m.is_file() && !m.is_dir() => {
            OpenOptions::new().write(true).open(path)?.write_all(data)
        }
        (Rule::Append, Ok(m)) => append(path, data, m.len()),
        (Rule::Replace, Ok(m)) => {
            if m.permissions().readonly() {
                return Err(ErrorKind::PermissionDenied.into());
            }
            // Ссылка остаётся ссылкой, меняется её файл
            let target = fs::canonicalize(path)?;
            let temporary = beside(&target);
            create(&temporary, data)?;
            fs::rename(&temporary, &target).inspect_err(|_| _ = fs::remove_file(&temporary))
        }
        _ => create(path, data),
    }
}

fn beside(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    name.into()
}

/// Новый файл; чужой с таким именем не затирается.
fn create(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let done = file.write_all(data).and_then(|()| file.sync_all());
    if done.is_err() {
        drop(file);
        _ = fs::remove_file(path);
    }
    done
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
