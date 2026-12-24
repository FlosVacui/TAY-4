//! Разбор ключей. FR-CLI-002…006, FR-CLI-010, FR-CLI-012, FR-CLI-019.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use tay4_api::translate;
use tay4_control::minimum::Range;
use tay4_control::tables::{FieldError, Fields, Setup};
use tay4_control::{BlockOrder, Letter, Mode, NumberText, Opening, value::MAX_VALUE_LEN};
use tay4_core::freq;
use tay4_core::pade::PadeOrder;
use tay4_core::poly::RBig;

/// Файл результата, в порядке записи.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Output {
    Bode,
    Nyquist,
    Magnitude,
    Step,
    Roots,
    Quality,
    Functions,
    Sheet,
    Minimum,
    MinimumReport,
    MinimumCurve,
}

impl Output {
    pub(crate) const ALL: [Self; 11] = [
        Self::Bode,
        Self::Nyquist,
        Self::Magnitude,
        Self::Step,
        Self::Roots,
        Self::Quality,
        Self::Functions,
        Self::Sheet,
        Self::Minimum,
        Self::MinimumReport,
        Self::MinimumCurve,
    ];

    /// Файл поиска минимума: все три — из одного перебора.
    pub(crate) const fn is_search(self) -> bool {
        matches!(self, Self::Minimum | Self::MinimumReport | Self::MinimumCurve)
    }

    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Bode => "bode",
            Self::Nyquist => "nyquist",
            Self::Magnitude => "ach",
            Self::Step => "step",
            Self::Roots => "roots",
            Self::Quality => "quality",
            Self::Functions => "tf",
            Self::Sheet => "tab",
            Self::Minimum => "min",
            Self::MinimumReport => "minreport",
            Self::MinimumCurve => "mincurve",
        }
    }

    pub(crate) const fn title(self) -> &'static str {
        match self {
            Self::Bode => "ЛАЧХ и ЛФЧХ",
            Self::Nyquist => "АФХ",
            Self::Magnitude => "АЧХ замкнутой системы",
            Self::Step => "Переходная характеристика",
            Self::Roots => "Корни",
            Self::Quality => "Показатели качества",
            Self::Functions => "Передаточные функции",
            Self::Sheet => "Таблицы Control.tab",
            Self::Minimum => "Поиск минимума",
            Self::MinimumReport => "Итог поиска минимума",
            Self::MinimumCurve => "Кривые лучших вариантов",
        }
    }
}

/// Разобранные ключи.
#[derive(Clone, Debug)]
pub(crate) struct Options {
    pub(crate) help: bool,
    pub(crate) calc: Option<PathBuf>,
    /// Файлы результатов в порядке [`Output::ALL`].
    pub(crate) outputs: Vec<(Output, PathBuf)>,
    pub(crate) log: Option<PathBuf>,
    pub(crate) letters: Vec<(Letter, NumberText)>,
    pub(crate) order: Option<BlockOrder>,
    pub(crate) setup: Setup,
    /// Границы частот; `None` — ключа нет, у `/quality` свои.
    pub(crate) from: Option<f64>,
    pub(crate) to: Option<f64>,
    pub(crate) points: usize,
    pub(crate) duration: Option<RBig>,
    pub(crate) intervals: usize,
    /// Полоса, проценты.
    pub(crate) band: f64,
    pub(crate) force: bool,
    pub(crate) append: bool,
    pub(crate) dos: bool,
    pub(crate) date: Option<String>,
    /// Диапазоны и tрег поиска минимума.
    pub(crate) search: Fields,
    /// Потоков счёта; `None` — по числу ядер.
    pub(crate) threads: Option<usize>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            help: false,
            calc: None,
            outputs: Vec::new(),
            log: None,
            letters: Vec::new(),
            order: None,
            setup: Setup::default(),
            from: None,
            to: None,
            points: 400,
            duration: None,
            intervals: 2000,
            band: 5.0,
            force: false,
            append: false,
            dos: false,
            date: None,
            search: Fields::default(),
            threads: None,
        }
    }
}

impl Options {
    /// Диапазон частотных файлов: 0,01…100. FR-CLI-006.
    pub(crate) fn range(&self) -> (f64, f64) {
        (self.from.unwrap_or(0.01), self.to.unwrap_or(100.0))
    }

    /// Диапазон `/quality`: 10⁻⁴…10⁴, если границы не заданы. FR-CLI-006.
    pub(crate) fn quality_range(&self) -> freq::Range {
        let (from, to) = self.range();
        let given = self.from.is_some() || self.to.is_some();
        if given {
            freq::Range::new(from, to).unwrap_or(freq::Range::PANEL)
        } else {
            freq::Range::PANEL
        }
    }
}

/// Аргумент — ключ? «/» — только на Windows: в других ОС это начало пути.
/// FR-CLI-002.
fn is_key(arg: &str, windows: bool) -> bool {
    arg.starts_with('-') || (windows && arg.starts_with('/'))
}

/// Ключи без значения.
const FLAGS: [&str; 6] = ["help", "?", "h", "force", "append", "dos"];
/// Ключи со значением, кроме файлов результатов.
const VALUES: [&str; 21] = [
    "calc", "log", "a", "b", "c", "d", "openpt", "order", "pade", "wmin", "wmax", "points", "tmax",
    "tpoints", "band", "mode", "date", "arange", "brange", "treg", "threads",
];

type Result<T> = core::result::Result<T, String>;

/// Число ключа: та же запись, что в поле ввода (М-V-003), но пустое значение и
/// лишние знаки — отказ. Поле режет строку до 16 знаков, здесь это дало бы
/// другое число.
fn number(key: &str, value: &str) -> Result<NumberText> {
    let bad = || format!("Неверное число у ключа /{key}: {value}");
    let text = value.trim();
    if text.is_empty() || text.chars().count() > MAX_VALUE_LEN {
        return Err(bad());
    }
    NumberText::entry(text).map_err(|_| bad())
}

fn positive(key: &str, value: &str) -> Result<NumberText> {
    let x = number(key, value)?;
    if x.number().value() > 0.0 {
        Ok(x)
    } else {
        Err(format!("Ключ /{key}: нужно положительное число, получено {value}"))
    }
}

/// Диапазон буквы `ОТ:ДО:ШАГ`. FR-CLI-019.
fn range(key: &str, value: &str) -> Result<Range> {
    let parts: Vec<_> = value.split(':').collect();
    let &[from, to, step] = parts.as_slice() else {
        return Err(format!("Ключ /{key}: нужно ОТ:ДО:ШАГ, например 0:10:0.5, получено {value}"));
    };
    Ok(Range { from: number(key, from)?, to: number(key, to)?, step: number(key, step)? })
}

fn count(key: &str, value: &str, limits: core::ops::RangeInclusive<usize>) -> Result<usize> {
    let n: usize = value
        .trim()
        .parse()
        .map_err(|_| format!("Ключ /{key}: нужно целое число, получено {value}"))?;
    if limits.contains(&n) {
        Ok(n)
    } else {
        Err(format!("Ключ /{key}: от {} до {}", limits.start(), limits.end()))
    }
}

/// Дата блока таблицы: `YYYY-MM-DD HH:MM:SS`.
fn date(value: &str) -> Result<String> {
    let mask = |(i, b): (usize, u8)| match i {
        4 | 7 => b == b'-',
        10 => b == b' ',
        13 | 16 => b == b':',
        _ => b.is_ascii_digit(),
    };
    let shaped = value.len() == 19 && value.bytes().enumerate().all(mask);
    // chrono допускает и 60-ю секунду
    let exists = || {
        chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S").is_ok()
            && !value.ends_with(":60")
    };
    if shaped && exists() {
        Ok(value.to_owned())
    } else {
        Err(format!("Ключ /date: нужна дата вида 2026-12-31 23:59:59, получено {value}"))
    }
}

/// Разобрать аргументы. При отказе [`Options`] всё равно нужны: в них может быть
/// файл журнала.
pub(crate) fn parse(args: &[OsString], windows: bool) -> (Options, Result<()>) {
    let mut options = Options::default();
    let done = fill(args, windows, &mut options);
    options.search.curves = options.outputs.iter().any(|(o, _)| *o == Output::MinimumCurve);
    options.outputs.sort_by_key(|(o, _)| Output::ALL.iter().position(|x| x == o));
    let done = done.and_then(|()| check(&options)).map_err(|why| {
        if rescue(args, windows, &mut options) {
            why
        } else {
            why + ". Журнал не записан: /log и /calc указывают на один файл"
        }
    });
    (options, done)
}

/// Ключ без «-» и строчными буквами и его значение после «=». `None` — это не
/// ключ.
fn split(arg: &OsStr, windows: bool) -> Option<(String, Option<&str>)> {
    let text = arg.to_str().filter(|a| is_key(a, windows))?;
    let body = text.strip_prefix("--").unwrap_or(&text[1..]);
    let (name, value) = match body.split_once('=') {
        Some((name, value)) => (name, Some(value)),
        None => (body, None),
    };
    Some((name.to_lowercase(), value))
}

fn is_known(name: &str) -> bool {
    FLAGS.contains(&name) || VALUES.contains(&name) || Output::ALL.iter().any(|o| o.key() == name)
}

/// Значение ключа отдельным аргументом. Известный ключ — это пропущенное
/// значение, а не имя файла `-force`; такое имя задают через «=» или `./-force`.
fn next_value(next: Option<&OsString>, windows: bool) -> Option<&OsStr> {
    let next = next?.as_os_str();
    let key = split(next, windows).is_some_and(|(name, _)| is_known(&name));
    (!key).then_some(next)
}

/// Разбор не удался, но журнал нужен и сейчас (FR-CLI-014): `/log` и `/force`
/// ищутся во всей строке. `false` — файл назван ещё и в `/calc`: журнала не будет,
/// ведь файл может быть испорчен так, что вариант в нём не узнать.
fn rescue(args: &[OsString], windows: bool, o: &mut Options) -> bool {
    let find = |key: &str| {
        args.iter().enumerate().find_map(|(i, arg)| {
            let (_, joined) = split(arg, windows).filter(|(name, _)| name == key)?;
            let value = joined.map(OsStr::new).or_else(|| next_value(args.get(i + 1), windows))?;
            Some(PathBuf::from(value)).filter(|p| !p.to_string_lossy().trim().is_empty())
        })
    };
    o.log = o.log.take().or_else(|| find("log"));
    let calc = o.calc.take().or_else(|| find("calc"));
    o.force = args.iter().any(|a| split(a, windows).is_some_and(|(name, _)| name == "force"));
    let same = |log: &mut PathBuf| calc.as_ref().is_some_and(|c| crate::disk::is_same(c, log));
    o.log.take_if(same).is_none()
}

fn fill(args: &[OsString], windows: bool, o: &mut Options) -> Result<()> {
    let mut seen: Vec<String> = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let shown = arg.to_string_lossy();
        let Some((name, joined)) = split(arg, windows) else {
            return Err(format!("Лишний аргумент: {shown}"));
        };
        let output = Output::ALL.into_iter().find(|x| x.key() == name);
        let is_flag = FLAGS.contains(&name.as_str());
        if !is_known(&name) {
            return Err(format!("Неизвестный ключ: {shown}"));
        }
        if seen.contains(&name) {
            return Err(format!("Ключ /{name} задан дважды"));
        }
        seen.push(name.clone());
        if is_flag {
            if joined.is_some() {
                return Err(format!("У ключа /{name} значения не бывает"));
            }
            match name.as_str() {
                "force" => o.force = true,
                "append" => o.append = true,
                "dos" => o.dos = true,
                _ => o.help = true,
            }
            continue;
        }
        let value: &OsStr = match joined {
            Some(v) => v.as_ref(),
            None => next_value(args.next(), windows)
                .ok_or_else(|| format!("У ключа {shown} нет значения"))?,
        };
        let file = || {
            // Пробелы вокруг имени — часть имени, но имя из одних пробелов — нет
            if value.to_str().is_some_and(|v| v.trim().is_empty()) {
                Err(format!("У ключа /{name} пустое имя файла"))
            } else {
                Ok(PathBuf::from(value))
            }
        };
        if let Some(output) = output {
            o.outputs.push((output, file()?));
            continue;
        }
        match name.as_str() {
            "calc" => o.calc = Some(file()?),
            "log" => o.log = Some(file()?),
            _ => {
                let text =
                    value.to_str().ok_or_else(|| format!("Неверное значение у ключа /{name}"))?;
                set(o, &name, text)?;
            }
        }
    }
    Ok(())
}

fn set(o: &mut Options, name: &str, value: &str) -> Result<()> {
    let choice = value.trim().to_lowercase();
    match name {
        "a" | "b" | "c" | "d" => {
            if let Some(letter) = Letter::from_text(&name.to_uppercase()) {
                o.letters.push((letter, number(name, value)?));
            }
        }
        "openpt" => {
            o.setup.opening = match choice.as_str() {
                "h" | "1" => Opening::H,
                "x" | "2" => Opening::X,
                _ => return Err(format!("Ключ /openpt: h или x, получено {value}")),
            }
        }
        "order" => {
            o.order = Some(match choice.as_str() {
                "r" => BlockOrder::RN,
                "n" => BlockOrder::NR,
                _ => return Err(format!("Ключ /order: R или N, получено {value}")),
            });
        }
        "mode" => {
            o.setup.mode = match choice.as_str() {
                "main" => Mode::Main,
                "1.1" => Mode::Compat11,
                _ => return Err(format!("Ключ /mode: main или 1.1, получено {value}")),
            }
        }
        "pade" => {
            let order = choice.parse::<u32>().ok().and_then(|n| PadeOrder::try_from(n).ok());
            o.setup.pade =
                order.ok_or(format!("Ключ /pade: 2, 4, 6, 8 или 10, получено {value}"))?;
        }
        "wmin" => o.from = Some(positive(name, value)?.number().value()),
        "wmax" => o.to = Some(positive(name, value)?.number().value()),
        "tmax" => o.duration = Some(positive(name, value)?.number().exact()),
        "band" => {
            o.band = positive(name, value)?.number().value();
            if o.band >= 100.0 {
                return Err(format!("Ключ /band: процент от 0 до 100, получено {value}"));
            }
        }
        "points" => o.points = count(name, value, 2..=1_000_000)?,
        "tpoints" => o.intervals = count(name, value, 10..=2_000_000)?,
        "arange" => o.search.a = Some(range(name, value)?),
        "brange" => o.search.b = Some(range(name, value)?),
        "treg" => o.search.settling = positive(name, value)?,
        "threads" => o.threads = Some(count(name, value, 1..=256)?),
        "date" => o.date = Some(date(value)?),
        // Список ключей и разбор обязаны совпадать: см. тест
        _ => return Err(format!("Ключ /{name} не разобран")),
    }
    Ok(())
}

/// Сочетания ключей.
fn check(o: &Options) -> Result<()> {
    if o.help {
        return Ok(());
    }
    let (from, to) = o.range();
    if to <= from {
        return Err("Диапазон частот: /wmax должно быть больше /wmin".into());
    }
    if !o.setup.mode.pade_orders().contains(&o.setup.pade) {
        return Err("Ключ /pade: в режиме 1.1 — 2 или 4".into());
    }
    let has_sheet = o.outputs.iter().any(|(x, _)| *x == Output::Sheet);
    for (given, key) in [(o.append, "append"), (o.dos, "dos"), (o.date.is_some(), "date")] {
        if given && !has_sheet {
            return Err(format!("Ключ /{key} действует только вместе с /tab"));
        }
    }
    let is_search = o.outputs.iter().any(|(x, _)| x.is_search());
    let settling = !o.search.settling.text().is_empty();
    let given = [(o.search.a.is_some(), "arange"), (o.search.b.is_some(), "brange")];
    for (given, key) in given.into_iter().chain([(settling, "treg")]) {
        if given && !is_search {
            let with = "вместе с /min, /minreport или /mincurve";
            return Err(format!("Ключ /{key} действует только {with}"));
        }
    }
    if is_search {
        o.search.check().map_err(|e| match e {
            FieldError::NoRange => "Поиску минимума нужен ключ /arange или /brange".into(),
            e => translate::field_error(&e, &o.search).1,
        })?;
    }
    if o.calc.is_none() {
        return Err("Не задан обязательный ключ /calc ФАЙЛ".into());
    }
    // Один файл у двух ключей: один результат затёр бы другой, а то и вариант
    let mut files: Vec<(&str, &Path)> = Vec::new();
    files.extend(o.calc.as_deref().map(|p| ("calc", p)));
    files.extend(o.outputs.iter().map(|(x, p)| (x.key(), p.as_path())));
    files.extend(o.log.as_deref().map(|p| ("log", p)));
    for (i, (key, path)) in files.iter().enumerate() {
        if let Some((other, _)) = files[..i].iter().find(|(_, p)| crate::disk::is_same(p, path)) {
            return Err(format!("Ключи /{other} и /{key} указывают на один файл"));
        }
    }
    Ok(())
}
