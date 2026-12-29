//! Строки таблиц для `Control.tab`: «Таблица корней» и «Таблица частот» в
//! макете 1.1. М-I-014, М-C-040, М-E-011; FR-OUT-016, FR-ROO-010, FR-ROO-014.
//!
//! Столбец не уже 12 знаков и растёт до самой длинной клетки: число не режется
//! никогда, правые столбцы и заголовки сдвигаются.

use tay4_core::Bounded;
use tay4_core::Error;
use tay4_core::cancel::Cancel;
use tay4_core::freq::{Phase, Range, frequency_table};
use tay4_core::roots::Roots;
use tay4_core::tf::Trust;

use super::number::cell;
use super::series::{Session, TableError};
use crate::Channel;
use crate::value::Letter;

type Result<T> = core::result::Result<T, TableError>;

/// Наименьшая ширина столбца. М-I-014, шаг 3.
const WIDTH: usize = 12;
/// Строк в половине таблицы корней по макету 1.1: порядок до 20. М-C-040.
const ROWS: usize = 21;
/// Мнимая часть не больше этой не показывается. FR-ROO-010.
const NO_IMAGINARY: f64 = 1e-10;

/// Чьи корни в таблице. М-C-040.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootsOf {
    /// Замкнутой системы: D и числитель от f.
    Closed,
    /// Разомкнутой в точке размыкания.
    Open,
}

/// Вписать `text` в строку с позиции `at` (с единицы). Короткая строка
/// дополняется до конца `text` и ещё одним пробелом, как `PutAt` в CONTROL 1.1:
/// поэтому строки файла кончаются пробелом. М-I-014, `i_output.md`, раздел 9.
fn put(line: &mut String, text: &str, at: usize) {
    let mut out: Vec<char> = line.chars().collect();
    let end = at - 1 + text.chars().count();
    if out.len() < end {
        out.resize(end + 1, ' ');
    }
    out.splice(at - 1..end, text.chars());
    *line = out.into_iter().collect();
}

fn number(x: f64, decimals: usize) -> Result<String> {
    cell(x, decimals).ok_or(TableError::Core(Error::NotFinite))
}

/// Ширина столбца: по самой длинной клетке, не меньше 12.
fn width<'a>(cells: impl Iterator<Item = &'a String>) -> usize {
    cells.map(String::len).max().unwrap_or(0).max(WIDTH)
}

/// Значения A и B, если они есть в звеньях: `        A = 2  B = 0.5`.
fn letters(session: &Session) -> String {
    let v = session.variant();
    let used = v.letter_use().ab_links;
    let text = |l| match v.letters.get(l).text() {
        "" => "0",
        t => t,
    };
    let mut s = String::new();
    if used & 1 != 0 {
        s += &format!("A = {}", text(Letter::A));
    }
    if used & 2 != 0 {
        s += &format!("  B = {}", text(Letter::B));
    }
    if s.is_empty() { s } else { format!("        {s}") }
}

/// Половина таблицы корней: коэффициенты и корни одного многочлена.
struct Half {
    coefficients: Vec<String>,
    /// Re, Im и метка «?».
    roots: Vec<(String, String, bool)>,
}

impl Half {
    fn new(p: &Bounded, roots: &Roots, decimals: usize) -> Result<Self> {
        // Старшие нули сняты: коэффициентов на один больше, чем корней
        let all = p.poly().coeffs();
        let known = &all[all.len().saturating_sub(roots.as_slice().len() + 1)..];
        let coefficients = known.iter().map(|c| number(c.to_f64(), decimals));
        let root = |r: &tay4_core::roots::Root| {
            let im =
                if r.z.im.abs() > NO_IMAGINARY { number(r.z.im, decimals)? } else { String::new() };
            Ok((number(r.z.re, decimals)?, im, r.doubtful))
        };
        Ok(Self {
            coefficients: coefficients.collect::<Result<_>>()?,
            roots: roots.as_slice().iter().map(root).collect::<Result<_>>()?,
        })
    }

    fn lines(&self, [wide, re, _]: [usize; 3], widths: [usize; 3]) -> Vec<String> {
        let mut head = String::new();
        put(&mut head, "Коэфф.", 9 + wide);
        put(&mut head, "Корни", 32 + wide + re);
        let mut lines = vec![head];
        let [w1, w2, w3] = widths;
        for (i, c) in self.coefficients.iter().enumerate() {
            let mut line = format!("{i:>3}");
            put(&mut line, &format!("{c:>w1$}"), 6);
            if let Some((x, y, doubtful)) = i.checked_sub(1).and_then(|i| self.roots.get(i)) {
                put(&mut line, &format!("{x:>w2$}"), 20 + wide);
                let mark = if *doubtful { "?" } else { "" };
                put(&mut line, &format!("{y:>w3$}{mark}"), 34 + wide + re);
            } else {
                put(&mut line, "     Re", 19 + wide + re);
                put(&mut line, "     Im", 33 + wide + re + widths[2] - WIDTH);
            }
            lines.push(line);
        }
        lines
    }
}

/// «Таблица корней»: знаменатель и числитель, коэффициенты по убыванию степеней
/// и корни. `decimals` — число знаков из «Параметров счёта», 4…8.
///
/// # Errors
/// [`TableError`].
pub fn roots(
    session: &Session,
    of: RootsOf,
    decimals: usize,
    cancel: &dyn Cancel,
) -> Result<Vec<String>> {
    let channel = match of {
        RootsOf::Closed => Channel::Closed,
        RootsOf::Open => Channel::Open(session.setup().opening),
    };
    let (num, den) = session.linear().channel(channel)?;
    let half = |p: &Bounded| Half::new(p, &session.find(p, cancel)?, decimals);
    let (den, num) = (half(&den)?, half(&num)?);
    // Ширина общая: половины выровнены одинаково
    let both = || [&den, &num].into_iter();
    let widths = [
        width(both().flat_map(|h| &h.coefficients)),
        width(both().flat_map(|h| &h.roots).map(|r| &r.0)),
        width(both().flat_map(|h| &h.roots).map(|r| &r.1)),
    ];
    let extra = widths.map(|w| w - WIDTH);
    let system = match of {
        RootsOf::Closed => " замкнутой системы",
        RootsOf::Open => "разомкнутой системы",
    };
    let mut second = letters(session);
    if both().flat_map(|h| &h.roots).any(|r| r.2) {
        // Длинные A и B доходят до 50-й позиции: пометка их не затирает
        let at = 50.max(second.chars().count() + 2);
        put(&mut second, "? - точность корня снижена", at);
    }
    let mut lines = vec!["  Коэффициенты и корни передаточной функции".to_owned(), second];
    for (half, name, at) in [(&den, "Знаменатель", 18), (&num, "Числитель", 19)]
    {
        let (mut title, mut whose) = (String::new(), String::new());
        put(&mut title, name, at);
        put(&mut whose, system, 14);
        lines.extend([title, whose]);
        let rows = half.lines(extra, widths);
        // Пустые строки макета в файл не идут, но место в буфере занимают
        let blank = (ROWS + 1).saturating_sub(rows.len());
        lines.extend(rows);
        lines.extend(core::iter::repeat_n(String::new(), blank));
    }
    Ok(lines)
}

/// «Таблица частот»: критические частоты с уровнем, частота среза с фазой.
/// Диапазон — lg ω от −2 до 2. М-E-011.
///
/// `None` — нет ни одной частоты: MSG-017. Недостоверная фаза помечена «?».
///
/// # Errors
/// [`TableError`].
pub fn frequencies(session: &Session, cancel: &dyn Cancel) -> Result<Option<Vec<String>>> {
    let channel = session.open()?;
    let phase = Phase::track(&channel, Range::TABLE.to(), cancel)?;
    let table = frequency_table(&phase, Range::TABLE, cancel)?;
    let mut left = Vec::new();
    for c in [table.plus.value(), table.minus.value()].into_iter().flatten() {
        left.push((number(c.omega, 2)?, number(c.level, 3)?));
    }
    let mut right = Vec::new();
    if let Some(c) = table.cut.value() {
        let mark = if c.phase.trust == Trust::Reliable { "" } else { "?" };
        let phase = match c.phase.degrees {
            Ok(x) => number(x, 3)? + mark,
            Err(_) => "?".to_owned(),
        };
        right.push((number(c.omega, 2)?, phase));
    }
    let rows = left.len().max(right.len());
    if rows == 0 {
        return Ok(None);
    }
    let widths = [
        width(left.iter().map(|x| &x.0)),
        width(left.iter().map(|x| &x.1)),
        width(right.iter().map(|x| &x.0)),
        width(right.iter().map(|x| &x.1)),
    ];
    // Начала столбцов 2, 16, 30, 44 и сдвиг правого края каждого
    let mut starts = [2; 4];
    let mut shifts = [0; 4];
    for i in 0..4 {
        if i > 0 {
            starts[i] = starts[i - 1] + widths[i - 1] + 2;
        }
        shifts[i] = starts[i] + widths[i] - (2 + 14 * i + WIDTH);
    }
    let rule = "-".repeat(56 + shifts[3]);
    let mut head = String::new();
    let names = [("критич. част.", 1), ("20 ln|M|", 17), ("частота среза", 29), ("фаза", 49)];
    for ((name, at), shift) in names.into_iter().zip(shifts) {
        put(&mut head, name, at + shift);
    }
    let mut lines = vec![
        " Критическая  частота, частота среза".to_owned(),
        letters(session),
        rule.clone(),
        head,
        rule,
    ];
    for i in 0..rows {
        let mut line = String::new();
        let pairs = [(left.get(i), 0), (right.get(i), 2)];
        for (pair, first) in pairs {
            let Some((a, b)) = pair else { continue };
            for (text, k) in [(a, first), (b, first + 1)] {
                put(&mut line, &format!("{text:>w$}", w = widths[k]), starts[k]);
            }
        }
        lines.push(line);
    }
    Ok(Some(lines))
}
