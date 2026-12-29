//! Снимки в файле v3: чтение и запись. `variant-v3.md`, раздел 3.1; IMP-008.
//!
//! Поле необязательное, номер версии с ним прежний: программа, которая снимков не
//! знает, хранит его как незнакомое и показывает те же числа. Поэтому и предел
//! объёма у снимков с незнакомыми полями общий.

use tay4_core::pade::PadeOrder;

use super::json::{Fields, Node};
use super::reason::{FieldList, FieldName, FileError, Reason};
use super::v3::{Unknown, system};
use super::write::{
    ObjectWriter, UnknownFieldError, check_unknown, pad, put_elements, put_head, put_list,
    put_unknown,
};
use super::{MAX_UNKNOWN_SIZE, ROOT_KEYS};
use crate::calc::Mode;
use crate::linear::Opening;
use crate::snapshot::{Family, MAX_SNAPSHOTS, Range, Resume, Snapshot, SnapshotParams};
use crate::variant::Variant;

type Result<T> = core::result::Result<T, FileError>;

const KEYS: [&str; 8] =
    ["slot", "family", "order", "randomSeed", "letters", "params", "resume", "elements"];
const PARAMS: [&str; 8] =
    ["mode", "pade", "step", "openNyquist", "openBode", "openSystem", "timeTo", "locusA"];
const RANGE: [&str; 3] = ["from", "to", "step"];
/// Глубина полей снимка: корень, список, сам снимок.
const LEVEL: usize = 3;

/// Объект одного снимка: поля известны, лишнее — отказ. Новое поле здесь меняло
/// бы кривую, и промолчать о нём нельзя.
struct Part<'a> {
    fields: Fields<'a>,
    number: usize,
}

impl<'a> Part<'a> {
    fn open(node: Node<'a>, number: usize, known: &[&str]) -> Result<Self> {
        let refused = || Reason::BadSnapshot { number };
        let fields = node.object().ok_or_else(|| node.fail(refused()))?;
        if let Some(extra) = fields.unknown(known).next() {
            return Err(extra.value.fail(refused()));
        }
        Ok(Self { fields, number })
    }

    fn fail(&self, key: &str) -> FileError {
        self.fields.fail(key, Reason::BadSnapshot { number: self.number })
    }

    fn get<T>(&self, key: &str, read: impl FnOnce(Node<'a>) -> Option<T>) -> Result<T> {
        self.fields.get(key).and_then(read).ok_or_else(|| self.fail(key))
    }

    fn text(&self, key: &str) -> Result<String> {
        self.get(key, |n| n.string().map(std::borrow::Cow::into_owned))
    }

    fn whole<T: TryFrom<i64>>(&self, key: &str) -> Result<T> {
        self.get(key, |n| n.integer().and_then(|i| T::try_from(i).ok()))
    }

    fn opening(&self, key: &str) -> Result<Opening> {
        self.get(key, |n| match n.string().as_deref() {
            Some("h") => Some(Opening::H),
            Some("x") => Some(Opening::X),
            _ => None,
        })
    }

    fn range(&self) -> Result<Range> {
        Ok(Range { from: self.text("from")?, to: self.text("to")?, step: self.text("step")? })
    }

    fn part(&self, key: &str, known: &[&str]) -> Result<Self> {
        let node = self.fields.get(key).ok_or_else(|| self.fail(key))?;
        Self::open(node, self.number, known)
    }
}

fn params(own: &Part<'_>, locus: &Part<'_>) -> Result<SnapshotParams> {
    Ok(SnapshotParams {
        mode: own.get("mode", |n| match n.string().as_deref() {
            Some("main") => Some(Mode::Main),
            Some("compat11") => Some(Mode::Compat11),
            _ => None,
        })?,
        pade: PadeOrder::try_from(own.whole::<u32>("pade")?).map_err(|_| own.fail("pade"))?,
        step: own.text("step")?,
        open_nyquist: own.opening("openNyquist")?,
        open_bode: own.opening("openBode")?,
        open_system: own.opening("openSystem")?,
        time_to: own.text("timeTo")?,
        locus_a: locus.range()?,
    })
}

fn snapshot(number: usize, node: Node<'_>, all: &mut Unknown) -> Result<Snapshot> {
    let refused = || Reason::BadSnapshot { number };
    let fields = node.object().ok_or_else(|| node.fail(refused()))?;
    let mut unknown = Unknown::default();
    let extra = unknown.keep(&fields, &KEYS, None);
    let mut repeated = Vec::new();
    let mut variant = system(&fields, &mut unknown, &mut repeated)
        .map_err(|e| FileError { reason: refused(), place: e.place })?;
    variant.unknown = extra;
    let own = Part { fields, number };
    let slot = own.whole("slot")?;
    let part = own.part("params", &PARAMS)?;
    let locus = part.part("locusA", &RANGE)?;
    let params = params(&part, &locus)?;
    let has = |key| own.fields.get(key).is_some();
    let family = has("family").then(|| own.part("family", &["from", "to", "step", "last"]));
    let family = family.transpose()?;
    let resume = has("resume").then(|| own.part("resume", &["from", "to", "shifts", "nodes"]));
    let resume = resume.transpose()?;
    let made = Snapshot {
        variant,
        params,
        slot,
        family: match &family {
            Some(f) => Some(Family { range: f.range()?, last: f.text("last")? }),
            None => None,
        },
        resume: match &resume {
            Some(r) => Some(Resume {
                from: r.text("from")?,
                to: r.text("to")?,
                shifts: r.whole("shifts")?,
                nodes: r.whole("nodes")?,
            }),
            None => None,
        },
    };
    if let Some((object, field)) = made.bad_field() {
        let at = match object {
            "params" => Some(&part),
            "locusA" => Some(&locus),
            "family" => family.as_ref(),
            "resume" => resume.as_ref(),
            _ => None,
        };
        return Err(at.unwrap_or(&own).fail(field));
    }
    // Объём остального считается по записи всех снимков разом: см. `v3::read`
    all.excess = all.excess.take().or(unknown.excess);
    let names = &mut all.names;
    names.total += unknown.names.total;
    let room = FieldList::MAX_NAMES.saturating_sub(names.names.len());
    let inner = unknown.names.names.into_iter().take(room);
    names.names.extend(inner.map(|f| FieldName { record: None, name: f.name }));
    Ok(made)
}

/// Поле `snapshots`. Незнакомые поля снимков дописываются к полям файла.
pub(super) fn read(node: Node<'_>, all: &mut Unknown) -> Result<Vec<Snapshot>> {
    let items: Option<Vec<_>> = node.array().map(Iterator::collect);
    let items = items.filter(|i| i.len() <= MAX_SNAPSHOTS);
    let items = items.ok_or_else(|| node.fail(Reason::BadSnapshots))?;
    items.into_iter().enumerate().map(|(i, item)| snapshot(i + 1, item, all)).collect()
}

fn put_range(object: &mut ObjectWriter<'_>, range: &Range) {
    object.string("from", &range.from);
    object.string("to", &range.to);
    object.string("step", &range.step);
}

const fn letter(opening: Opening) -> &'static str {
    match opening {
        Opening::H => "h",
        Opening::X => "x",
    }
}

fn put_snapshot(out: &mut String, s: &Snapshot) {
    let mut object = ObjectWriter::open(out, pad(LEVEL));
    object.raw("slot", s.slot);
    if let Some(f) = &s.family {
        let mut family = ObjectWriter::open(object.key("family"), pad(LEVEL + 1));
        put_range(&mut family, &f.range);
        family.string("last", &f.last);
        family.close();
    }
    put_head(&mut object, LEVEL, &s.variant);
    let p = &s.params;
    let mut params = ObjectWriter::open(object.key("params"), pad(LEVEL + 1));
    params.string("mode", if p.mode == Mode::Main { "main" } else { "compat11" });
    params.raw("pade", p.pade.order());
    params.string("step", &p.step);
    params.string("openNyquist", letter(p.open_nyquist));
    params.string("openBode", letter(p.open_bode));
    params.string("openSystem", letter(p.open_system));
    params.string("timeTo", &p.time_to);
    let mut locus = ObjectWriter::open(params.key("locusA"), pad(LEVEL + 2));
    put_range(&mut locus, &p.locus_a);
    locus.close();
    params.close();
    if let Some(r) = &s.resume {
        let mut resume = ObjectWriter::open(object.key("resume"), pad(LEVEL + 1));
        resume.string("from", &r.from);
        resume.string("to", &r.to);
        resume.raw("shifts", r.shifts);
        resume.raw("nodes", r.nodes);
        resume.close();
    }
    put_elements(&mut object, LEVEL, &s.variant);
    put_unknown(&mut object, &s.variant.unknown);
    object.close();
}

/// Записать поле `snapshots` в корень.
pub(super) fn put(root: &mut ObjectWriter<'_>, snapshots: &[&Snapshot]) {
    put_list(root.key("snapshots"), 1, snapshots.iter(), |out, s| put_snapshot(out, s));
}

fn size_of(snapshots: &[&Snapshot]) -> usize {
    if snapshots.is_empty() {
        return 0;
    }
    let mut out = String::new();
    put(&mut ObjectWriter::open(&mut out, pad(1)), snapshots);
    // Скобка корня — не их, а запятая перед полем — их
    out.len()
}

/// Сколько байт снимки добавляют к файлу.
pub(super) fn size(snapshots: &[Snapshot]) -> usize {
    size_of(&snapshots.iter().collect::<Vec<_>>())
}

/// Снимки, которым хватает места: по порядку, семейство — целиком или никак.
/// Заодно проверяются незнакомые поля варианта и снимков.
pub(super) fn fitting(
    variant: &Variant,
) -> core::result::Result<Vec<&Snapshot>, UnknownFieldError> {
    let used = check_unknown(variant, &ROOT_KEYS, 1)?;
    for s in &variant.snapshots {
        check_unknown(&s.variant, &KEYS, LEVEL)?;
    }
    let mut kept: Vec<&Snapshot> = variant.snapshots.iter().collect();
    // Пределы — у ручных и у семейства свои: сначала уходит последнее из записанного
    while used + size_of(&kept) > MAX_UNKNOWN_SIZE {
        let Some(last) = kept.pop() else { break };
        if last.family.is_some() {
            kept.retain(|s| s.family != last.family);
        }
    }
    Ok(kept)
}

/// Сколько снимков в файл v3 не поместится. `variant-v3.md`, раздел 3.1.
#[must_use]
pub fn left_out(variant: &Variant) -> usize {
    fitting(variant).map_or(0, |kept| variant.snapshots.len() - kept.len())
}
