//! Файл варианта: байты ↔ описание для сеанса (`variant-v3.md`; FR-FIL-001…006).
//!
//! Правила чтения и записи — в `tay4_control::files`, диск — у оболочки. Здесь
//! перевод типов, причин и предупреждений в сообщения.

use serde::{Deserialize, Serialize};
use tay4_control::files::{
    self, FieldList, FileError, Format, Loss, Note, Reason, RecordReason, SaveTarget, Warning,
};
use tay4_control::snapshot::{Family, Range, Resume, Snapshot};
use tay4_control::variant::UnknownField;
use tay4_control::{Letter, Mode, Opening, Record, Value, Variant, snapshot};

use crate::problem::{Place, Position, Problem, ReasonCode, Severity};
use crate::reply::ProcessPath;
use crate::request::{BlockOrder, CalcMode, ElementInput, Letters, OpenAt, StepGrid};
use crate::system;

/// Формат файла варианта.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum FileFormat {
    /// JSON «TAU-4 CONTROL variant», версия 3.
    V3,
    /// JSON «CONTROL 2 variant».
    Control2,
    /// Строки `.vrt` CONTROL 1.1 и ТАУ-3.
    Vrt,
}

impl From<Format> for FileFormat {
    fn from(f: Format) -> Self {
        match f {
            Format::V3 => Self::V3,
            Format::Control2 => Self::Control2,
            Format::Vrt => Self::Vrt,
        }
    }
}

impl From<FileFormat> for Format {
    fn from(f: FileFormat) -> Self {
        match f {
            FileFormat::V3 => Self::V3,
            FileFormat::Control2 => Self::Control2,
            FileFormat::Vrt => Self::Vrt,
        }
    }
}

/// Незнакомое поле файла: программа его не толкует, но возвращает дословно.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExtraField {
    /// Имя.
    pub name: String,
    /// Текст значения JSON, как в файле.
    pub raw: String,
}

/// Запись звена: одна на пару «позиция, тип».
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ElementData {
    /// Позиция.
    pub position: Position,
    /// Номер типа.
    #[serde(rename = "type")]
    pub kind: u32,
    /// Работает в расчёте.
    pub selected: bool,
    /// Параметры текстом до последнего непустого.
    pub params: Vec<String>,
    /// Формула типа 21.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub formula: Option<String>,
    /// Незнакомые поля.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<ExtraField>>"))]
    pub unknown: Vec<ExtraField>,
}

/// Параметры счёта, от которых зависит кривая: у снимка они свои.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SnapshotParams {
    /// Режим.
    pub mode: CalcMode,
    /// Порядок дроби Паде.
    pub pade: u32,
    /// Шаг счёта кривых.
    pub step: String,
    /// Точка размыкания Найквиста.
    pub open_nyquist: OpenAt,
    /// Точка размыкания ЛАЧХ.
    pub open_bode: OpenAt,
    /// Точка размыкания исследования «Система».
    pub open_system: OpenAt,
    /// Длительность процесса; пусто — подбирает ядро.
    pub time_to: String,
    /// Диапазон A годографа.
    pub locus_a: StepGrid,
}

/// Семейство, к которому относится снимок.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SnapshotFamily {
    /// Что ввели: «от, до, шаг».
    pub range: StepGrid,
    /// Значение A последней кривой.
    pub last: String,
}

/// Снимок: система и её параметры счёта.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SnapshotData {
    /// Номер стиля кривой, с единицы.
    pub slot: u32,
    /// Семейство; нет — закреплён вручную.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub family: Option<SnapshotFamily>,
    /// Порядок R и N.
    pub order: Option<BlockOrder>,
    /// Зерно.
    pub random_seed: Option<u32>,
    /// Значения букв.
    pub letters: Letters,
    /// Параметры счёта.
    pub params: SnapshotParams,
    /// Окно процесса, сдвинутое «Продолжить».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub resume: Option<ProcessPath>,
    /// Записи звеньев.
    pub elements: Vec<ElementData>,
    /// Незнакомые поля снимка.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<ExtraField>>"))]
    pub unknown: Vec<ExtraField>,
}

/// Вариант целиком: то, что лежит в файле.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VariantData {
    /// Название; пусто — не задано.
    pub title: String,
    /// Порядок R и N; `null` — в файле его нет, действует настройка программы.
    pub order: Option<BlockOrder>,
    /// Зерно; `null` — не задано, считается нулём.
    pub random_seed: Option<u32>,
    /// Значения букв.
    pub letters: Letters,
    /// Записи в порядке файла.
    pub elements: Vec<ElementData>,
    /// Снимки: закреплённые варианты в порядке закрепления.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<SnapshotData>>"))]
    pub snapshots: Vec<SnapshotData>,
    /// Незнакомые поля корня.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<ExtraField>>"))]
    pub unknown: Vec<ExtraField>,
}

/// Как выбирается формат записи.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SaveRule {
    /// Автозапись и «Сохранить»: `format` — формат открытого файла, правило
    /// выбирает, чем его заменить (FR-FIL-005).
    Keep,
    /// «Сохранить как»: `format` выбрал пользователь.
    Exact,
}

/// Прочитанный файл.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Parsed {
    pub(crate) variant: VariantData,
    pub(crate) format: FileFormat,
    pub(crate) warnings: Vec<Problem>,
}

/// Байты для записи и что о них надо знать оболочке.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Written {
    pub(crate) text: String,
    pub(crate) format: FileFormat,
    pub(crate) new_json: bool,
    pub(crate) backup: bool,
    pub(crate) losses: Vec<Problem>,
    pub(crate) notes: Vec<Problem>,
}

/// Сколько предупреждений отдаётся: в `.vrt` их бывает по одному на запись.
const MAX_WARNINGS: usize = 20;

/// Прочитать файл любого из трёх форматов.
pub(crate) fn parse(data: &[u8], name: &str) -> Result<Parsed, Problem> {
    let loaded = files::read(data, name).map_err(|e| from_file(&e))?;
    let mut warnings: Vec<_> = loaded.warnings.iter().take(MAX_WARNINGS).map(warning).collect();
    if let Some(more) = loaded.warnings.len().checked_sub(MAX_WARNINGS).filter(|n| *n > 0) {
        warnings.push(warn(ReasonCode::MoreWarnings).count("count", more));
    }
    Ok(Parsed { variant: describe(&loaded.variant), format: loaded.format.into(), warnings })
}

/// Байты файла. `existing` — нынешнее содержимое того же файла: по нему видно,
/// нужна ли копия `.bak`.
pub(crate) fn write(
    data: &VariantData,
    format: FileFormat,
    name: &str,
    rule: SaveRule,
    existing: Option<&[u8]>,
) -> Result<Written, Problem> {
    let (mut variant, bad) = build(data)?;
    let mut target = Format::from(format);
    let mut new_json = false;
    if rule == SaveRule::Keep {
        match files::autosave_target(target, name, &variant) {
            SaveTarget::Same(f) => target = f,
            SaveTarget::NewJson => new_json = true,
        }
    }
    let (mut losses, mut notes) = (Vec::new(), Vec::new());
    let mut old = |e: files::Export| {
        losses = e.losses.iter().map(loss).collect();
        notes = e.notes.iter().map(note).collect();
        e.data
    };
    let bytes = match target {
        _ if new_json => None,
        Format::V3 => None,
        Format::Control2 => Some(old(files::to_control2(&variant))),
        // Не помещается — v3 рядом (FR-FIL-005)
        Format::Vrt => files::to_vrt(&variant).ok().map(&mut old),
    };
    let bytes = match bytes {
        Some(bytes) => bytes,
        None => {
            new_json |= target == Format::Vrt;
            target = Format::V3;
            // Порядок блоков v3 пишет всегда (раздел 6, п. 3)
            variant.set_order(Some(variant.order().unwrap_or_default()));
            let left = files::left_out(&variant);
            if left > 0 {
                losses = vec![warn(ReasonCode::LossSnapshotsLarge).count("count", left)];
            }
            files::to_v3(&variant).map_err(|_| Problem::bad_request())?
        }
    };
    if bad > 0 {
        losses.push(warn(ReasonCode::LossSnapshotsBad).count("count", bad));
    }
    // Все три формата — ASCII или UTF-8
    let text = String::from_utf8(bytes).map_err(|_| Problem::internal())?;
    // Новый файл рядом чужого содержимого не заменяет
    let existing = existing.filter(|_| !new_json);
    let backup = existing.is_some_and(|old| files::needs_backup(old, name, target));
    Ok(Written { text, format: target.into(), new_json, backup, losses, notes })
}

// ------------------------------------------------------------------ вариант

fn extra(fields: &[UnknownField]) -> Vec<ExtraField> {
    fields.iter().map(|f| ExtraField { name: f.name.clone(), raw: f.raw.clone() }).collect()
}

fn unknown(fields: &[ExtraField]) -> Vec<UnknownField> {
    fields.iter().map(|f| UnknownField { name: f.name.clone(), raw: f.raw.clone() }).collect()
}

fn letters(v: &Variant) -> Letters {
    let letter = |l| {
        let text = v.letters.get(l).text();
        (!text.is_empty()).then(|| text.to_owned())
    };
    Letters {
        a: letter(Letter::A),
        b: letter(Letter::B),
        c: letter(Letter::C),
        d: letter(Letter::D),
    }
}

fn elements(v: &Variant) -> Vec<ElementData> {
    let element = |r: &Record| ElementData {
        position: r.position().into(),
        kind: r.kind().into(),
        selected: r.is_selected(),
        params: r.params().iter().map(|p| p.text().to_owned()).collect(),
        formula: (r.kind() == tay4_control::scheme::FORMULA_TYPE).then(|| r.formula().to_owned()),
        unknown: extra(&r.unknown),
    };
    v.records().iter().map(element).collect()
}

fn describe(v: &Variant) -> VariantData {
    VariantData {
        title: v.title().to_owned(),
        order: v.order().map(Into::into),
        random_seed: v.random_seed,
        letters: letters(v),
        elements: elements(v),
        snapshots: v.snapshots.iter().map(describe_snapshot).collect(),
        unknown: extra(&v.unknown),
    }
}

impl From<Mode> for CalcMode {
    fn from(m: Mode) -> Self {
        match m {
            Mode::Main => Self::Main,
            Mode::Compat11 => Self::Compat11,
        }
    }
}

impl From<Opening> for OpenAt {
    fn from(o: Opening) -> Self {
        match o {
            Opening::H => Self::H,
            Opening::X => Self::X,
        }
    }
}

fn grid(r: &Range) -> StepGrid {
    StepGrid { from: r.from.clone(), to: r.to.clone(), step: r.step.clone() }
}

fn range(g: &StepGrid) -> Range {
    Range { from: g.from.clone(), to: g.to.clone(), step: g.step.clone() }
}

fn describe_snapshot(s: &Snapshot) -> SnapshotData {
    let p = &s.params;
    SnapshotData {
        slot: s.slot.into(),
        family: s
            .family
            .as_ref()
            .map(|f| SnapshotFamily { range: grid(&f.range), last: f.last.clone() }),
        order: s.variant.order().map(Into::into),
        random_seed: s.variant.random_seed,
        letters: letters(&s.variant),
        params: SnapshotParams {
            mode: p.mode.into(),
            pade: p.pade.order(),
            step: p.step.clone(),
            open_nyquist: p.open_nyquist.into(),
            open_bode: p.open_bode.into(),
            open_system: p.open_system.into(),
            time_to: p.time_to.clone(),
            locus_a: grid(&p.locus_a),
        },
        resume: s.resume.as_ref().map(|r| ProcessPath {
            from: r.from.clone(),
            to: r.to.clone(),
            shifts: r.shifts,
            nodes: r.nodes,
        }),
        elements: elements(&s.variant),
        unknown: extra(&s.variant.unknown),
    }
}

fn build_snapshot(s: &SnapshotData) -> Result<Snapshot, Problem> {
    let bad = |_| Problem::bad_request();
    let p = &s.params;
    let mut variant = system_of(&s.elements, s.order, s.random_seed, &s.letters)?;
    variant.unknown = unknown(&s.unknown);
    let made = Snapshot {
        variant,
        slot: u8::try_from(s.slot).map_err(|_| Problem::bad_request())?,
        family: s.family.as_ref().map(|f| Family { range: range(&f.range), last: f.last.clone() }),
        params: snapshot::SnapshotParams {
            mode: p.mode.into(),
            pade: p.pade.try_into().map_err(bad)?,
            step: p.step.clone(),
            open_nyquist: p.open_nyquist.into(),
            open_bode: p.open_bode.into(),
            open_system: p.open_system.into(),
            time_to: p.time_to.clone(),
            locus_a: range(&p.locus_a),
        },
        resume: s.resume.as_ref().map(|r| Resume {
            from: r.from.clone(),
            to: r.to.clone(),
            shifts: r.shifts,
            nodes: r.nodes,
        }),
    };
    if made.bad_field().is_some() { Err(Problem::bad_request()) } else { Ok(made) }
}

/// Вариант и сколько его снимков негодны. Они — ошибка программы, но записать из-за них
/// меньше, чем систему, нельзя: снимок — приложение к ней.
fn build(data: &VariantData) -> Result<(Variant, usize), Problem> {
    let mut v = system_of(&data.elements, data.order, data.random_seed, &data.letters)?;
    v.set_title(&data.title).map_err(|_| Problem::bad_request())?;
    let sound = data.snapshots.iter().filter_map(|s| build_snapshot(s).ok());
    v.snapshots = sound.take(snapshot::MAX_SNAPSHOTS).collect();
    v.unknown = unknown(&data.unknown);
    let bad = data.snapshots.len() - v.snapshots.len();
    Ok((v, bad))
}

fn system_of(
    elements: &[ElementData],
    order: Option<BlockOrder>,
    random_seed: Option<u32>,
    letters: &Letters,
) -> Result<Variant, Problem> {
    let record = |e: &ElementData| -> Result<Record, Problem> {
        let input = ElementInput {
            position: e.position,
            kind: e.kind,
            params: e.params.clone(),
            formula: e.formula.clone(),
        };
        let done = system::record(&input)?;
        let params: Vec<Value> = done.params().to_vec();
        let mut r =
            Record::new(done.position(), done.kind(), e.selected, params, done.formula().into())
                .map_err(|_| Problem::bad_request())?;
        r.unknown = unknown(&e.unknown);
        Ok(r)
    };
    let records = elements.iter().map(record).collect::<Result<_, _>>()?;
    let mut v = Variant::new(records).map_err(|_| Problem::bad_request())?;
    v.set_order(order.map(Into::into));
    v.random_seed = random_seed;
    v.letters = system::letters(letters)?;
    Ok(v)
}

// ------------------------------------------------------------------ сообщения

pub(crate) fn from_file(error: &FileError) -> Problem {
    placed(reason(&error.reason), error.place.as_ref())
}

fn placed(problem: Problem, place: Option<&files::Place>) -> Problem {
    let Some(place) = place else { return problem };
    // Файл не больше 4 МиБ
    problem.at(Place {
        line: Some(place.line as u32),
        column: Some(place.column as u32),
        path: (!place.path.is_empty()).then(|| place.path.clone()),
        ..Place::default()
    })
}

/// Русская буква на месте латинской: `none`, если её нет.
fn russian(p: Problem, c: Option<char>) -> Problem {
    p.text("russian", c.map_or_else(|| "none".to_owned(), String::from))
}

fn reason(reason: &Reason) -> Problem {
    use ReasonCode as R;
    let of = Problem::field;
    match reason {
        Reason::TooLarge => of(R::TooLarge),
        Reason::NotJson => of(R::NotJson),
        Reason::TooDeep => of(R::TooDeep),
        Reason::DuplicateKey { key } => of(R::DuplicateKey).text("key", key),
        Reason::NotVariant => of(R::NotVariant),
        Reason::VersionNotInteger => of(R::VersionNotInteger),
        Reason::VersionNewer { version } => of(R::VersionNewer).text("version", version),
        Reason::VersionUnsupported { version } => {
            of(R::VersionUnsupported).text("version", version)
        }
        Reason::BadTitle => of(R::BadTitle),
        Reason::BadOrder => of(R::BadOrder),
        Reason::BadRandomSeed => of(R::BadRandomSeed),
        Reason::BadLetters => of(R::BadLetters),
        Reason::UnknownLetter { name, russian: r } => {
            russian(of(R::UnknownLetter).text("letter", name), *r)
        }
        Reason::BadLetterValue { letter } => of(R::BadLetterValue).text("letter", letter.text()),
        Reason::NoRecords => of(R::NoRecords),
        Reason::Record { number, reason } => record_reason(reason).count("record", *number),
        Reason::NotSelected(p) => of(R::NotSelected).text("position", p.to_string()),
        Reason::ManySelected(p) => of(R::ManySelected).text("position", p.to_string()),
        Reason::UnknownTooLarge => of(R::UnknownTooLarge),
        // Новая причина обязана получить текст: см. тест полноты
        _ => of(R::FileError),
    }
}

fn record_reason(reason: &RecordReason) -> Problem {
    use ReasonCode as R;
    let of = Problem::field;
    match reason {
        RecordReason::TooMany => of(R::TooManyRecords),
        RecordReason::NotObject => of(R::RecordNotObject),
        RecordReason::Short => of(R::RecordShort),
        RecordReason::BadName { name } => of(R::RecordBadName).text("value", name),
        RecordReason::BadLetter { letter, russian: r } => {
            russian(of(R::RecordBadLetter).text("letter", letter), *r)
        }
        RecordReason::TypeNotNumber => of(R::RecordTypeNotNumber),
        RecordReason::TypeNotInteger => of(R::RecordTypeNotInteger),
        RecordReason::TypeRange { kind, position } => of(R::RecordTypeRange)
            .text("type", kind)
            .count("limit", position.max_type().into())
            .text("position", position.to_string()),
        RecordReason::BadSel => of(R::RecordBadSel),
        RecordReason::BadSelected => of(R::RecordBadSelected),
        RecordReason::ParamsNotStrings => of(R::RecordParamsNotStrings),
        RecordReason::TooManyParams => of(R::RecordTooManyParams),
        RecordReason::ParamLong { param } => of(R::RecordParamLong).count("param", *param),
        RecordReason::ParamNotNumber { param, russian: r } => {
            russian(of(R::RecordParamNotNumber).count("param", *param), *r)
        }
        RecordReason::FormulaNotString => of(R::RecordFormulaNotString),
        RecordReason::FormulaLong => of(R::RecordFormulaLong),
        RecordReason::FormulaExtra { kind } => {
            of(R::RecordFormulaExtra).count("type", (*kind).into())
        }
        _ => of(R::FileError),
    }
}

fn warn(reason: ReasonCode) -> Problem {
    Problem::field(reason).severity(Severity::Warning)
}

/// Имена полей: «note, color (3)» — в скобках номер записи.
fn fields(problem: Problem, list: &FieldList) -> Problem {
    let name = |f: &files::FieldName| match f.record {
        Some(n) => format!("{} ({n})", f.name),
        None => f.name.clone(),
    };
    let names: Vec<_> = list.names.iter().map(name).collect();
    problem.text("names", names.join(", ")).count("more", list.total - names.len())
}

pub(crate) fn warning(w: &Warning) -> Problem {
    use ReasonCode as R;
    match w {
        Warning::SeveralSelected { position, count } => {
            warn(R::SeveralSelected).text("position", position.to_string()).count("count", *count)
        }
        Warning::RepeatedType { position, kind, count } => warn(R::RepeatedType)
            .text("position", position.to_string())
            .count("type", (*kind).into())
            .count("count", *count),
        Warning::TailIgnored { record } => warn(R::TailIgnored).count("record", *record),
        Warning::LinesIgnored { first, total } => {
            warn(R::LinesIgnored).count("line", *first).count("count", *total)
        }
        Warning::Truncated { record } => warn(R::Truncated).count("record", *record),
        Warning::Utf8Bom => warn(R::Utf8Bom),
        Warning::SnapshotSkipped { number, place } => {
            placed(warn(R::BadSnapshot).count("snapshot", *number), place.as_ref())
        }
        Warning::SnapshotsSkipped { place } => placed(warn(R::BadSnapshots), place.as_ref()),
        Warning::FieldsIgnored(list) => fields(warn(R::FieldsIgnored), list),
        Warning::UnknownKept(list) => fields(warn(R::UnknownKept), list).severity(Severity::Info),
        _ => warn(R::FileError),
    }
}

pub(crate) fn loss(l: &Loss) -> Problem {
    use ReasonCode as R;
    match l {
        Loss::Title => warn(R::LossTitle),
        Loss::Order(_) => warn(R::LossOrder),
        Loss::Letters(all) => {
            let one: Vec<_> = all.iter().map(|(l, t)| format!("{} = {t}", l.text())).collect();
            warn(R::LossLetters).text("values", one.join(", "))
        }
        Loss::RandomSeed(seed) => warn(R::LossSeed).count("seed", *seed as usize),
        Loss::Snapshots(count) => warn(R::LossSnapshots).count("count", *count),
        Loss::Unknown(list) => fields(warn(R::LossUnknown), list),
        _ => warn(R::FileError),
    }
}

fn note(n: &Note) -> Problem {
    use ReasonCode as R;
    match n {
        Note::NewType { position, kind } => warn(R::NoteNewType)
            .text("position", position.to_string())
            .count("type", (*kind).into()),
        Note::ManyRecords { count } => warn(R::NoteManyRecords).count("count", *count),
        _ => warn(R::FileError),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(name: &str) -> Vec<u8> {
        let path = format!("{}/../../schemas/examples/{name}.json", env!("CARGO_MANIFEST_DIR"));
        #[allow(clippy::disallowed_methods, reason = "тест читает пример")]
        std::fs::read(path).unwrap()
    }

    fn save(data: &VariantData, format: FileFormat, name: &str, rule: SaveRule) -> Written {
        write(data, format, name, rule, None).unwrap()
    }

    /// Описание для сеанса ничего не теряет: файл возвращается байт в байт.
    #[test]
    fn examples_survive_the_session() {
        for name in
            ["default", "link-12", "link-21", "nonlinear-12", "signal-05", "uc-03a", "snapshots"]
        {
            let data = example(name);
            let got = parse(&data, "x.json").unwrap();
            assert_eq!((got.format, got.warnings.len()), (FileFormat::V3, 0), "{name}");
            let mut wanted = String::from_utf8(data.clone()).unwrap();
            if got.variant.order.is_none() {
                // Порядок программа пишет всегда
                let head = "  \"version\": 3,\n";
                wanted = wanted.replace(head, &format!("{head}  \"order\": \"R\",\n"));
            }
            let back = save(&got.variant, FileFormat::V3, "x.json", SaveRule::Keep);
            assert_eq!(back.text, wanted, "{name}");
            let json = serde_json::to_string(&got.variant).unwrap();
            assert_eq!(serde_json::from_str::<VariantData>(&json).unwrap(), got.variant);
        }
    }

    /// Лишние снимки названы, а негодный не пишется: такой файл не прочитать.
    #[test]
    fn snapshots_left_out_are_named() {
        let mut v = parse(&example("snapshots"), "x.json").unwrap().variant;
        let spare = ElementData { selected: false, ..v.elements[0].clone() };
        let mut big = v.snapshots[0].clone();
        big.elements.extend(vec![spare; 400]);
        v.snapshots = vec![big; 8];
        let got = save(&v, FileFormat::V3, "x.json", SaveRule::Keep);
        assert_eq!(got.losses[0].reason, Some(ReasonCode::LossSnapshotsLarge));
        assert!(parse(got.text.as_bytes(), "x.json").unwrap().variant.snapshots.len() < 8);
        // Негодный записать систему не мешает: он назван, остальные на месте
        v.snapshots.truncate(2);
        v.snapshots[1].params.step = "0".into();
        for (format, kept) in [(FileFormat::V3, 1), (FileFormat::Vrt, 0)] {
            let got = save(&v, format, "x", SaveRule::Exact);
            let bad = got.losses.iter().find(|p| p.reason == Some(ReasonCode::LossSnapshotsBad));
            assert!(bad.is_some(), "{:?}", got.losses);
            let back = parse(got.text.as_bytes(), "x").unwrap();
            assert_eq!((back.variant.snapshots.len(), back.warnings.len()), (kept, 0));
        }
    }

    #[test]
    fn unknown_fields_come_back() {
        let text = String::from_utf8(example("default")).unwrap();
        let text = text.replace("\"version\": 3,", "\"version\": 3,\n  \"note\": 1.50E+400,");
        let got = parse(text.as_bytes(), "x.json").unwrap();
        assert_eq!(
            got.variant.unknown,
            [ExtraField { name: "note".into(), raw: "1.50E+400".into() }]
        );
        assert_eq!(got.warnings[0].reason, Some(ReasonCode::UnknownKept));
        let back = save(&got.variant, FileFormat::V3, "x.json", SaveRule::Keep);
        assert!(back.text.contains("\"note\": 1.50E+400"), "{}", back.text);
    }

    /// Таблица «Имя и формат» раздела 6.
    #[test]
    fn formats_of_autosave_and_save_as() {
        use FileFormat as F;
        let plain = parse(&example("uc-05"), "x.json").unwrap().variant;
        let mut long = plain.clone();
        long.elements[0].params[0] = "1.23456789".into();
        let table = [
            (&plain, F::V3, "a.json", SaveRule::Keep, F::V3, false),
            (&plain, F::Control2, "a.json", SaveRule::Keep, F::V3, false),
            (&plain, F::Vrt, "a.vrt", SaveRule::Keep, F::Vrt, false),
            (&long, F::Vrt, "a.vrt", SaveRule::Keep, F::V3, true),
            (&plain, F::V3, "a.vrt", SaveRule::Keep, F::V3, true),
            (&plain, F::Control2, "a.json", SaveRule::Exact, F::Control2, false),
            (&long, F::Vrt, "a.vrt", SaveRule::Exact, F::V3, true),
        ];
        for (v, from, name, rule, to, new_json) in table {
            let got = save(v, from, name, rule);
            assert_eq!((got.format, got.new_json), (to, new_json), "{from:?} {name} {rule:?}");
        }
        let old = save(&plain, F::Vrt, "a.vrt", SaveRule::Exact);
        let reasons: Vec<_> = old.losses.iter().map(|p| p.reason).collect();
        assert!(reasons.contains(&Some(ReasonCode::LossLetters)), "{reasons:?}");
    }

    #[test]
    fn backup_is_asked_by_content() {
        let plain = parse(&example("uc-05"), "x.json").unwrap().variant;
        let ask = |old: &[u8], name: &str| {
            write(&plain, FileFormat::V3, name, SaveRule::Exact, Some(old)).unwrap().backup
        };
        assert!(!ask(&example("default"), "a.json"), "тот же формат");
        assert!(ask(b"garbage", "a.json"), "не читается");
        assert!(!ask(b"", "a.json"), "пустой");
        let c2 = save(&plain, FileFormat::Control2, "a.json", SaveRule::Exact).text;
        assert!(ask(c2.as_bytes(), "a.json"), "другой формат");
    }

    /// Каждый код таблицы раздела 7 назван своей причиной, место — рядом.
    #[test]
    fn every_bad_file_has_its_reason() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../../../schemas/invalid-cases.json")).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for case in cases.as_array().unwrap() {
            // Байты вне UTF-8 записаны знаками latin-1
            let bytes: Vec<u8> = match case["text"].as_str() {
                Some(text) => text.into(),
                None => case["latin1"].as_str().unwrap().chars().map(|c| c as u8).collect(),
            };
            let problem = parse(&bytes, case["file"].as_str().unwrap()).unwrap_err();
            let code = case["code"].as_str().unwrap();
            assert_eq!(problem.reason.map(ReasonCode::text), Some(code), "{}", case["name"]);
            seen.insert(code);
        }
        assert!(seen.len() > 25, "{seen:?}");
    }

    #[test]
    fn warnings_are_limited() {
        let line = |tail: &str| format!("*W 1{:160}{tail}\r\n", "1");
        let mut text: String = (0..60).map(|_| line("x")).collect();
        for p in "RHGNfgvz".chars() {
            text += &format!("*{p} 1{:160}\r\n", "1");
        }
        let got = parse(text.as_bytes(), "x.vrt").unwrap();
        assert_eq!(got.warnings.len(), MAX_WARNINGS + 1);
        assert_eq!(got.warnings[MAX_WARNINGS].reason, Some(ReasonCode::MoreWarnings));
    }
}
