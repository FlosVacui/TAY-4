//! `control-cli` — расчёты CONTROL без окна: вариант из файла, результаты в
//! файлы, код возврата для скриптов. FR-CLI-001…019.
//!
//! Счёт и числа — в `tay4_control::tables`, слова сообщений — в общем словаре
//! (`tay4_api::text`). Здесь ключи, файлы и порядок работы.

mod args;
mod disk;
mod minimum;
mod progress;
mod report;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use args::{Options, Output};
use disk::{Refusal, Rule};
use minimum::Word;
use tay4_api::problem::{MsgCode, Problem, ReasonCode};
use tay4_api::{text, translate};
use tay4_control::files;
use tay4_control::tables::{
    self, Csv, CsvFormat, Encoding, Minimum, Nodes, PointNote, RootsOf, Session, Step, StepPlan,
    TableError,
};
use tay4_control::{BuildError, Letter, LetterValues, Variant};
use tay4_core::quality::Band;

/// Коды возврата. FR-CLI-016.
const BAD_ARGUMENTS: u8 = 1;
const BAD_VARIANT: u8 = 2;
const BAD_SYSTEM: u8 = 3;
const NOT_WRITTEN: u8 = 4;

/// Журнал: строки по порядку и первый ненулевой код. FR-CLI-014.
struct Journal {
    lines: Vec<String>,
    /// Строки, которых на консоли ещё не было.
    unseen: Vec<String>,
    to_file: bool,
    code: u8,
}

impl Journal {
    /// Ход работы: в журнал, а без него — на консоль.
    fn say(&mut self, line: impl Into<String>) {
        let line = line.into();
        if self.to_file {
            self.unseen.push(line.clone());
        } else {
            disk::say(&line);
        }
        self.lines.push(line);
    }

    /// Предупреждение: ещё и в вывод ошибок.
    fn warn(&mut self, line: &str) {
        let line = format!("Предупреждение: {line}");
        disk::complain(&line);
        self.lines.push(line);
    }

    /// Отказ с кодом возврата.
    fn fail(&mut self, code: u8, line: String) {
        disk::complain(&line);
        self.lines.push(line);
        if self.code == 0 {
            self.code = code;
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (options, parsed) = args::parse(&args, cfg!(windows));
    let mut journal =
        Journal { lines: Vec::new(), unseen: Vec::new(), to_file: options.log.is_some(), code: 0 };
    if options.help {
        // Справка — ответ на вопрос, а не сообщение журнала
        disk::say(report::HELP);
        return ExitCode::SUCCESS;
    }
    match parsed {
        Err(why) => {
            let problem = Problem::new(MsgCode::M044).text("text", why);
            journal.fail(BAD_ARGUMENTS, text::line(&problem));
            journal.say("Справка: control-cli -help");
        }
        Ok(()) => {
            let stop = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&stop);
            // Второе нажатие не ждёт, пока счёт спросит об отмене
            let handler = move || {
                if flag.swap(true, Ordering::Relaxed) {
                    std::process::exit(BAD_SYSTEM.into());
                }
            };
            if ctrlc::set_handler(handler).is_err() {
                journal.warn("Ctrl+C прервёт программу без записи журнала");
            }
            if let Some(n) = options.threads {
                let pool = rayon::ThreadPoolBuilder::new().num_threads(n).build_global();
                if let Err(e) = pool {
                    journal.warn(&format!("Ключ /threads не подействовал: {e}"));
                }
                journal.say(format!("Потоков счёта: {}", rayon::current_num_threads()));
            }
            calculate(&options, &mut journal, &stop);
        }
    }
    finish(&options, &mut journal)
}

/// Записать журнал и вернуть код.
fn finish(options: &Options, journal: &mut Journal) -> ExitCode {
    if let Some(path) = &options.log {
        let mut text = journal.lines.join("\n");
        text += &format!("\nКод возврата: {}\n", journal.code);
        if let Err(e) = write(path, &with_bom(&text), options, Rule::New) {
            journal.fail(NOT_WRITTEN, format!("Журнал: {e}"));
            // Журнала нет: ход работы не должен пропасть
            journal.unseen.iter().for_each(|line| disk::say(line));
        }
    }
    ExitCode::from(journal.code)
}

/// Текстовые файлы — UTF-8 с BOM. FR-CLI-017.
fn with_bom(text: &str) -> Vec<u8> {
    [b"\xEF\xBB\xBF", text.as_bytes()].concat()
}

/// Причина отказа диска словами каталога.
fn disk_reason(e: &std::io::Error) -> String {
    use std::io::ErrorKind as K;
    if e.kind() == K::InvalidFilename {
        // Windows отвечает так на запретный знак, другие ОС — на длину
        return "Недопустимое имя файла.".to_owned();
    }
    let reason = match e.kind() {
        _ if disk::is_busy(e) => ReasonCode::FileBusy,
        K::NotFound => ReasonCode::FileNotFound,
        K::PermissionDenied => ReasonCode::FileNoAccess,
        K::StorageFull | K::QuotaExceeded => ReasonCode::FileNoSpace,
        K::IsADirectory | K::NotADirectory => ReasonCode::FileNotRegular,
        K::ReadOnlyFilesystem => ReasonCode::FileReadOnly,
        _ => ReasonCode::IoError,
    };
    // Имя причины, а не текст системы: он на языке ОС и содержит пути
    text::line(&Problem::field(reason).text("code", format!("{:?}", e.kind())))
}

/// Записать файл результата. Существующий без `/force` не заменяется, вариант —
/// никогда.
fn write(path: &Path, data: &[u8], options: &Options, rule: Rule) -> Result<(), String> {
    let rule = if options.force && rule == Rule::New { Rule::Replace } else { rule };
    disk::write(path, data, rule).map_err(|e| {
        let why = match e {
            Refusal::Occupied => "Файл уже есть; для замены нужен ключ -force.".to_owned(),
            Refusal::Variant => "Это файл варианта, результаты в него не пишутся.".to_owned(),
            Refusal::NotSheet => "Это не файл таблиц, дописать в него нельзя.".to_owned(),
            Refusal::NotFolder(p) => format!("На месте папки {} стоит файл.", p.display()),
            Refusal::Held => "Нет доступа, или файл открыт в другой программе.".to_owned(),
            Refusal::System(e) => disk_reason(&e),
        };
        format!("не удалось записать файл {}: {why}", path.display())
    })
}

fn calculate(options: &Options, journal: &mut Journal, stop: &AtomicBool) {
    let Some((variant, session)) = prepare(options, journal, stop) else { return };
    // Процесс нужен двум файлам, перебор — трём, а считаются они один раз
    let mut step = None;
    let mut search = None;
    for (output, path) in &options.outputs {
        // Прерванный перебор записывается: в нём названо, что не посчитано
        let is_ready = output.is_search() && search.is_some();
        if stop.load(Ordering::Relaxed) && !is_ready {
            break;
        }
        let title = output.title();
        let mut notes = Vec::new();
        let made = if output.is_search() {
            let found = search.get_or_insert_with(|| find(&variant, options, journal, stop));
            let Some(found) = found else { continue };
            Ok(match output {
                Output::MinimumReport => with_bom(&minimum::report(found, &options.search)),
                Output::MinimumCurve => minimum::curves(found),
                _ => minimum::variants(found),
            })
        } else {
            let Some(session) = &session else { continue };
            make(*output, session, options, &mut step, &mut notes, stop)
        };
        for note in notes {
            match note {
                Note::Warning(s) => journal.warn(&format!("{title}: {s}")),
                Note::Failure(s) => journal.fail(BAD_SYSTEM, format!("{title}: {s}")),
            }
        }
        let data = match made {
            Ok(data) => data,
            // О прерывании говорится один раз, после цикла
            Err(_) if stop.load(Ordering::Relaxed) => break,
            Err(problem) => {
                journal.fail(BAD_SYSTEM, format!("{title}: {}", text::line(&problem)));
                continue;
            }
        };
        let rule = match output {
            Output::Sheet if options.append => Rule::Append,
            _ => Rule::New,
        };
        match write(path, &data, options, rule) {
            Ok(()) => journal.say(format!("{title}: {}", path.display())),
            Err(why) => journal.fail(NOT_WRITTEN, format!("{title}: {why}")),
        }
    }
    if stop.load(Ordering::Relaxed) {
        journal.fail(BAD_SYSTEM, text::line(&translate::interrupted()));
    }
}

/// Поиск минимума; `None` — не начался, и об этом уже сказано. FR-CLI-019.
fn find(
    variant: &Variant,
    options: &Options,
    journal: &mut Journal,
    stop: &AtomicBool,
) -> Option<Minimum> {
    let title = Output::Minimum.title();
    let letters = LetterValues::from(&variant.letters);
    let mut found = match Minimum::new(variant, &letters, options.setup, &options.search) {
        Ok(found) => found,
        Err(e) => {
            journal.fail(BAD_SYSTEM, format!("{title}: {}", minimum::refusal(&e, &options.search)));
            return None;
        }
    };
    match progress::console(found.total()) {
        Some(line) => {
            found.run(stop, &line);
            line.clear();
        }
        None => _ = found.run(stop, &()),
    }
    for word in minimum::words(&found, &options.search, stop.load(Ordering::Relaxed)) {
        match word {
            Word::Say(s) => journal.say(s),
            Word::Warn(s) => journal.warn(&format!("{title}: {s}")),
            Word::Fail(s) => journal.fail(BAD_SYSTEM, format!("{title}: {s}")),
        }
    }
    Some(found)
}

/// Прочитать вариант и собрать систему. FR-CLI-003.
///
/// Система нужна не всегда: поиск минимума собирает свои, и значения A и B, при
/// которых не собирается эта, ему не мешают.
fn prepare(
    options: &Options,
    journal: &mut Journal,
    stop: &AtomicBool,
) -> Option<(Variant, Option<Session>)> {
    let path = options.calc.as_deref()?;
    let refuse = |journal: &mut Journal, why: String| {
        let title = text::line(&Problem::new(MsgCode::M027));
        journal.fail(BAD_VARIANT, format!("{title} {}: {why}", path.display()));
    };
    let data = match disk::read(path) {
        Ok(data) => data,
        Err(e) => {
            refuse(journal, disk_reason(&e));
            return None;
        }
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let loaded = match files::read(&data, &name) {
        Ok(loaded) => loaded,
        Err(e) => {
            refuse(journal, text::line(&translate::file(&e)));
            return None;
        }
    };
    for w in &loaded.warnings {
        journal.warn(&text::line(&translate::file_warning(w)));
    }
    let mut variant = loaded.variant;
    for (letter, value) in &options.letters {
        variant.letters.set(*letter, value.clone());
    }
    if options.order.is_some() {
        variant.set_order(options.order);
    }
    journal.say(format!("Вариант: {}", path.display()));
    journal.say(letters(&variant));
    let is_search = |o: &(Output, PathBuf)| o.0.is_search();
    if !options.outputs.is_empty() && options.outputs.iter().all(is_search) {
        return Some((variant, None));
    }
    let session = match Session::build(&variant, options.setup) {
        Ok(session) => Some(session),
        Err(e) => {
            journal.fail(BAD_SYSTEM, text::line(&translate::build(&e)));
            None
        }
    };
    let session = session.inspect(|session| match session.roots(stop) {
        Ok(roots) => report::roots(session, &roots).into_iter().for_each(|l| journal.say(l)),
        // О прерванном счёте скажет сам цикл результатов
        Err(e) if e.is_cancelled() => {}
        Err(e) => {
            journal.say(format!("Порядок системы {}", session.linear().order()));
            journal.warn(&text::line(&translate::table(&e)));
        }
    });
    Some((variant, session))
}

fn letters(v: &Variant) -> String {
    let one = |l: Letter| {
        let text = v.letters.get(l).text();
        format!("{} = {}", l.text(), if text.is_empty() { "0" } else { text })
    };
    Letter::ALL.map(one).join(", ")
}

/// Оговорка к результату: файл всё равно пишется.
enum Note {
    Warning(String),
    /// Посчитано не всё: код возврата 3.
    Failure(String),
}

/// Части результата нет. Нет числителя — свойство схемы (H = 0), а не сбой:
/// предупреждение и код 0. FR-CLI-012.
fn lost(e: &TableError, words: impl FnOnce(String) -> String) -> Note {
    let line = words(text::line(&translate::table(e)));
    match e {
        TableError::Build(BuildError::ZeroNumerator(_)) => Note::Warning(line),
        _ => Note::Failure(line),
    }
}

/// Процесс для `/step` и `/quality`: считается один раз.
fn step<'s>(
    session: &Session,
    options: &Options,
    done: &'s mut Option<Result<Step, TableError>>,
    stop: &AtomicBool,
) -> &'s Result<Step, TableError> {
    done.get_or_insert_with(|| {
        let plan = StepPlan { to: options.duration.clone(), intervals: options.intervals };
        session.step(&plan, stop)
    })
}

fn make(
    output: Output,
    session: &Session,
    options: &Options,
    process: &mut Option<Result<Step, TableError>>,
    notes: &mut Vec<Note>,
    stop: &AtomicBool,
) -> Result<Vec<u8>, Problem> {
    let refuse = |e: TableError| translate::table(&e);
    let nodes = || {
        let (from, to) = options.range();
        Nodes::new(from, to, options.points).map_err(|e| refuse(e.into()))
    };
    Ok(match output {
        Output::Bode => {
            let rows = session.bode(&nodes()?, stop).map_err(refuse)?;
            point_notes(rows.iter().map(|r| (r.omega, r.note)), notes);
            csv(&["lg_w", "w", "L_dB", "phi_deg", "code"], &rows, stop, |csv, r| {
                csv.numbers([Some(r.lg), Some(r.omega), r.level, r.phase]);
                csv.text(code(r.note));
            })?
        }
        Output::Nyquist => {
            let rows = session.nyquist(&nodes()?, stop).map_err(refuse)?;
            point_notes(rows.iter().map(|r| (r.omega, r.note)), notes);
            csv(&["w", "re", "im", "code"], &rows, stop, |csv, r| {
                csv.numbers([Some(r.omega), r.at.map(|z| z.0), r.at.map(|z| z.1)]);
                csv.text(code(r.note));
            })?
        }
        Output::Magnitude => {
            let rows = session.magnitude(&nodes()?, stop).map_err(refuse)?;
            point_notes(rows.iter().map(|r| (r.omega, r.note)), notes);
            csv(&["w", "A", "code"], &rows, stop, |csv, r| {
                csv.numbers([Some(r.omega), r.value]);
                csv.text(code(r.note));
            })?
        }
        Output::Step => {
            let s =
                step(session, options, process, stop).as_ref().map_err(|e| refuse(e.clone()))?;
            step_notes(s, notes);
            let rows: Vec<_> = (0..s.t.len()).collect();
            csv(&["t", "y", "dy_dt"], &rows, stop, |csv, &i| {
                csv.numbers([s.t[i], s.y[i], s.rate[i]].map(Some));
            })?
        }
        Output::Roots => {
            let r = session.roots(stop).map_err(refuse)?;
            let groups = [("closed", &r.closed), ("open_pole", &r.poles), ("open_zero", &r.zeros)];
            let rows: Vec<_> = groups
                .iter()
                .flat_map(|(kind, roots)| roots.as_slice().iter().zip(1..).map(move |x| (kind, x)))
                .collect();
            csv(&["type", "n", "re", "im"], &rows, stop, |csv, (kind, (root, n))| {
                csv.text(kind);
                csv.text(&u32::to_string(n));
                csv.numbers([root.z.re, root.z.im].map(Some));
            })?
        }
        Output::Quality => {
            let is_new = process.is_none();
            let s = step(session, options, process, stop).as_ref();
            // О том же процессе говорится один раз
            if let (Ok(s), true) = (s, is_new) {
                step_notes(s, notes);
            }
            let range = options.quality_range();
            let band = Band::new(options.band / 100.0);
            let q = session.quality(s.map_err(Clone::clone), range, band, stop).map_err(refuse)?;
            let (text, refused) = report::quality(session, &q, range, options.band);
            notes.extend(refused.iter().map(|(name, e)| lost(e, |why| format!("{name}: {why}"))));
            with_bom(&text)
        }
        // Их пишет `calculate` из общего перебора
        Output::Minimum | Output::MinimumReport | Output::MinimumCurve => {
            return Err(Problem::internal());
        }
        Output::Functions => with_bom(&report::functions(session, stop)?),
        Output::Sheet => sheet(session, options, notes, stop)?,
    })
}

fn code(note: Option<PointNote>) -> &'static str {
    note.map_or("", PointNote::code)
}

/// Файл CSV. Миллион строк пишется секунды, поэтому и здесь спрашивают об
/// отмене.
fn csv<R>(
    header: &[&str],
    rows: &[R],
    stop: &AtomicBool,
    put: impl Fn(&mut Csv, &R),
) -> Result<Vec<u8>, Problem> {
    let mut csv = Csv::new(CsvFormat::COMMAND_LINE, header);
    for part in rows.chunks(4096) {
        if stop.load(Ordering::Relaxed) {
            return Err(translate::interrupted());
        }
        for row in part {
            put(&mut csv, row);
            csv.end_row();
        }
    }
    Ok(csv.finish().into_bytes())
}

/// Сколько точек с каждым кодом и где первая.
fn point_notes(points: impl Iterator<Item = (f64, Option<PointNote>)>, notes: &mut Vec<Note>) {
    let mut found: Vec<(PointNote, usize, f64)> = Vec::new();
    for (omega, note) in points {
        let Some(note) = note else { continue };
        match found.iter_mut().find(|f| f.0 == note) {
            Some(f) => f.1 += 1,
            None => found.push((note, 1, omega)),
        }
    }
    for (note, count, first) in found {
        let first = tables::number::shortest(first).unwrap_or_default();
        notes.push(Note::Warning(format!(
            "точек с кодом {}: {count}, первая при w = {first}",
            note.code()
        )));
    }
}

fn step_notes(s: &Step, notes: &mut Vec<Note>) {
    if let Some(e) = &s.stop {
        let at = s.t.last().copied().unwrap_or(0.0);
        let at = tables::number::shortest(at).unwrap_or_default();
        let why = text::line(&translate::process(e));
        notes.push(Note::Failure(format!("{why} Записано до t = {at}.")));
    }
    notes.extend(s.notes.iter().map(|n| Note::Warning(report::step_note(n))));
}

/// Блоки `Control.tab`: корни замкнутой и разомкнутой систем, частоты.
fn sheet(
    session: &Session,
    options: &Options,
    notes: &mut Vec<Note>,
    stop: &AtomicBool,
) -> Result<Vec<u8>, Problem> {
    let refuse = |e: TableError| translate::table(&e);
    let digits = tay4_control::CalcParams::default().digits().into();
    let roots = |of| tables::layout::roots(session, of, digits, stop).map(Some);
    let tables = [
        ("корни замкнутой системы", roots(RootsOf::Closed)),
        ("корни разомкнутой системы", roots(RootsOf::Open)),
        ("частоты", tables::layout::frequencies(session, stop)),
    ];
    let (mut blocks, mut refused) = (Vec::new(), None);
    for (name, table) in tables {
        match table {
            Ok(Some(lines)) => blocks.push(lines),
            Ok(None) => notes.push(Note::Warning(text::line(&Problem::new(MsgCode::M017)))),
            Err(e) if e.is_cancelled() => return Err(refuse(e)),
            Err(e) => {
                notes.push(lost(&e, |why| format!("нет таблицы «{name}»: {why}")));
                refused = Some(e);
            }
        }
    }
    // Писать нечего: файла нет
    if let (true, Some(e)) = (blocks.is_empty(), refused) {
        return Err(refuse(e));
    }
    let date = options.date.clone().unwrap_or_else(disk::now);
    let encoding = if options.dos { Encoding::Dos } else { Encoding::Windows1251 };
    let encode = |lines: &Vec<String>| {
        tables::block(&date, lines, encoding).map_err(|e| {
            let what = format!("знака «{}» нет в кодировке Windows-1251", e.symbol);
            Problem::new(MsgCode::M044).text("text", what)
        })
    };
    Ok(blocks.iter().map(encode).collect::<Result<Vec<_>, _>>()?.concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Перебор прерван: файлы поиска есть, в них названо, до чего счёт не дошёл.
    /// Настоящее Ctrl+C проверяет `scripts/cli_check.py`.
    #[test]
    #[allow(clippy::disallowed_methods, reason = "тест: свой поток и своя папка")]
    fn stopped_search_is_written() {
        let dir = std::env::temp_dir().join(format!("tay4-cli-stop-{}", std::process::id()));
        let example = concat!(env!("CARGO_MANIFEST_DIR"), "/../../schemas/examples/uc-04.json");
        let (table, report) = (dir.join("m.csv"), dir.join("r.txt"));
        let args: Vec<std::ffi::OsString> = vec![
            "-calc".into(),
            example.into(),
            "-treg=50".into(),
            "-arange=0:1:0.0001".into(),
            "-min".into(),
            table.clone().into(),
            "-minreport".into(),
            report.clone().into(),
        ];
        let (options, parsed) = args::parse(&args, true);
        parsed.unwrap();
        // Прерван до первого варианта: так и сказано
        let variant = files::read(&disk::read(Path::new(example)).unwrap(), "x.json");
        let variant = variant.unwrap().variant;
        let letters = LetterValues::from(&variant.letters);
        let mut none = Minimum::new(&variant, &letters, options.setup, &options.search).unwrap();
        none.run(&AtomicBool::new(true), &());
        let empty = minimum::report(&none, &options.search);
        assert!(empty.contains("\nСчёт прерван до первого посчитанного варианта\n"), "{empty}");
        assert!(!empty.contains("MSG-015"), "{empty}");
        let stop = Arc::new(AtomicBool::new(false));
        let mut journal = Journal { lines: Vec::new(), unseen: Vec::new(), to_file: true, code: 0 };
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(300));
                stop.store(true, Ordering::Relaxed);
            });
            calculate(&options, &mut journal, &stop);
        });
        let read = |path| String::from_utf8(disk::read(path).unwrap()).unwrap();
        let (table, report) = (read(&table), read(&report));
        _ = std::fs::remove_dir_all(&dir);
        assert_eq!((journal.code, table.lines().count()), (BAD_SYSTEM, 10_002));
        assert!(table.ends_with(";;;;notCounted\n"));
        assert!(report.contains("\nСчёт прерван") && !report.contains("MSG-015"), "{report}");
        let last = journal.lines.last().unwrap();
        assert!(last.starts_with("MSG-034.") && last.contains("Счёт прерван"), "{last}");
    }

    /// Причина диска — словами каталога, без текста системы и без пути.
    #[test]
    fn disk_reasons() {
        use std::io::ErrorKind as K;
        for (kind, want) in [
            (K::NotFound, "Файл или папка не найдены."),
            (K::PermissionDenied, "Нет доступа к файлу или папке."),
            (K::StorageFull, "На диске нет места."),
            (K::ResourceBusy, "Файл занят другой программой."),
            (K::IsADirectory, "Это не файл."),
            (K::InvalidFilename, "Недопустимое имя файла."),
            (K::ReadOnlyFilesystem, "Файл только для чтения."),
            (K::BrokenPipe, "Ошибка системы BrokenPipe."),
        ] {
            assert_eq!(disk_reason(&std::io::Error::new(kind, "C:/путь")), want);
        }
    }
}
