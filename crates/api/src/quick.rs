//! Быстрые функции: отвечают сразу, без задачи (ADR-0004, «Быстрые функции»).

use serde::{Deserialize, Serialize};
use tay4_control::formula::Formula;
use tay4_control::link::view_record;
use tay4_control::slider;
use tay4_control::{LetterValues, NumberText};
use tay4_core::axis::{nice_ticks, tick_label};
use tay4_core::grid::ROUTH_LAST;
use tay4_core::math::exp10;

use crate::Envelope;
use crate::area::{self, ViewAction};
use crate::diagram::{Quantity, Range, Scale, TickRule, Viewport, Zoom};
use crate::field::{FieldRule, FieldValue, check_field};
use crate::figure::{self, FigureLayout};
use crate::formula::{FormulaStyle, MathNode, write};
use crate::labels::{self, LabelPart, LabelPlacement, LabelRequest};
use crate::number::{Lang, Unit, Value, format_value, localize};
use crate::problem::{MsgCode, Position, Problem, ReasonCode, from_core};
use crate::request::{ElementInput, JobRequest, Lane, Letters, OpenAt, StepGrid, SystemInput};
use crate::study;
use crate::system;
use crate::variant::{self, FileFormat, SaveRule, VariantData};

/// Деление оси.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TickText {
    /// Место на оси, в её единицах.
    pub at: f64,
    /// Готовая подпись; у промежуточного деления — пусто.
    pub label: String,
}

/// Направление оси: от него зависит, сколько места нужно подписи (М-H-002).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    /// Ось x: подпись через 80 точек.
    X,
    /// Ось y: через 50.
    Y,
}

/// Величина под курсором.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CursorPart {
    /// Какая.
    pub quantity: Quantity,
    /// Единица.
    pub unit: Unit,
    /// Значение из столбца.
    pub n: f64,
}

/// То же готовой строкой.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CursorText {
    /// Какая.
    pub quantity: Quantity,
    /// Единица.
    pub unit: Unit,
    /// Шесть значащих цифр (М-H-017).
    pub text: String,
}

/// Кривая для вписывания: столбцы обёртки и ось.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FitCurve {
    /// Столбец x.
    pub x: u32,
    /// Столбец y.
    pub y: u32,
    /// Номер оси y.
    pub axis: u32,
}

/// Что известно о ползунке: положение или значение.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "by", rename_all = "camelCase", deny_unknown_fields)]
pub enum SliderAt {
    /// Положение 0…200 → значение.
    Position {
        /// Деление ползунка.
        position: u32,
    },
    /// Значение → положение.
    Value {
        /// Текст поля.
        text: String,
    },
}

/// Запрос быстрой функции.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SyncRequest {
    /// Деления оси с подписями.
    Ticks {
        /// Видимый отрезок.
        range: Range,
        /// Масштаб оси.
        scale: Scale,
        /// Правило.
        rule: TickRule,
        /// Направление.
        direction: Direction,
        /// Длина оси в логических точках.
        size: f64,
        /// Язык.
        lang: Lang,
    },
    /// Числа строками.
    FormatNumber {
        /// Величины.
        values: Vec<Value>,
        /// Язык.
        lang: Lang,
    },
    /// Строка курсора.
    CursorText {
        /// Величины точки по порядку показа.
        parts: Vec<CursorPart>,
        /// Язык.
        lang: Lang,
    },
    /// Новая видимая область.
    ApplyView {
        /// Нынешняя область.
        view: Viewport,
        /// Что сделать.
        action: ViewAction,
        /// Правило диаграммы.
        zoom: Zoom,
        /// Масштаб оси x.
        x_scale: Scale,
        /// До какой абсциссы посчитано: процесс за ней досчитывается.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        horizon: Option<f64>,
    },
    /// Вписать кривые; их столбцы — в обёртке.
    Fit {
        /// Кривые.
        curves: Vec<FitCurve>,
        /// Осей y.
        axes: u32,
        /// Масштаб оси x.
        x_scale: Scale,
        /// Показать единичную окружность.
        unit_circle: bool,
        /// Ширина поля к высоте при равном масштабе.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        ratio: Option<f64>,
    },
    /// Места подписей на поле диаграммы; ломаные и отметки — в столбцах обёртки.
    PlaceLabels {
        /// Поле, подписи и отступы.
        request: Box<LabelRequest>,
    },
    /// Разметить лист рисунка: сколько места остаётся полю диаграммы.
    FigureLayout {
        /// Ширина листа, мм.
        width_mm: f64,
        /// Высота листа, мм.
        height_mm: f64,
        /// Числа каждой оси y: под самое длинное отводится место.
        y_labels: Vec<Vec<String>>,
        /// Подписи легенды.
        legend: Vec<Vec<LabelPart>>,
    },
    /// Проверить поле ввода.
    CheckField {
        /// Что набрано.
        draft: String,
        /// Что допустимо.
        rule: FieldRule,
    },
    /// Принять ли формулу типа 21 (FR-SCH-017): неверная только при текущих A и
    /// B принимается.
    CheckFormula {
        /// Текст.
        text: String,
        /// Буквы.
        letters: Letters,
    },
    /// Положение и значение ползунка (М-K-130, М-K-132, М-K-133).
    Slider {
        /// «От» текстом.
        from: String,
        /// «До» текстом.
        to: String,
        /// Что известно.
        at: SliderAt,
    },
    /// Отрезок ползунка по умолчанию (М-K-131).
    SliderRange {
        /// Значение параметра текстом.
        value: String,
    },
    /// Значения A семейства (М-H-019).
    FamilyValues {
        /// Диапазон.
        a: StepGrid,
    },
    /// Приведённый вид звена (FR-INP-026).
    ReducedForm {
        /// Звено W, R, H или G.
        element: ElementInput,
        /// Буквы.
        letters: Letters,
    },
    /// Собирается ли система для корней и частотных расчётов (М-K-137).
    TrialBuild {
        /// Система.
        system: SystemInput,
        /// Порядок Паде: от него зависит предел порядка системы.
        pade: u32,
        /// Точка размыкания, у которой нужен ненулевой числитель; нет — не важен.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        open: Option<OpenAt>,
        /// N и воздействия, значения которых меняет ползунок: их проверяет
        /// сборка для процесса.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<Position>>"))]
        blocks: Vec<Position>,
    },
    /// Прочитать файл варианта: байты — первый файл обёртки.
    ParseVariant {
        /// Имя файла: важно только расширение.
        name: String,
    },
    /// Байты файла варианта. Первый файл обёртки — нынешнее содержимое файла,
    /// который заменяется; нет — файла ещё нет.
    WriteVariant {
        /// Вариант.
        variant: Box<VariantData>,
        /// Формат.
        format: FileFormat,
        /// Имя файла: важно только расширение.
        name: String,
        /// Правило выбора формата.
        rule: SaveRule,
    },
    /// Формула строкой.
    FormulaText {
        /// Дерево.
        node: MathNode,
        /// Вид записи.
        style: FormulaStyle,
        /// Язык чисел.
        lang: Lang,
    },
    /// В какую очередь идёт задача.
    Lane {
        /// Запрос.
        request: Box<JobRequest>,
    },
}

/// Ответ быстрой функции: метка та же, что у запроса, или `refused`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SyncReply {
    /// Деления по возрастанию.
    Ticks {
        /// Деления.
        ticks: Vec<TickText>,
    },
    /// Строки в порядке запроса.
    FormatNumber {
        /// Строки без единиц.
        texts: Vec<String>,
    },
    /// Величины строкой; после L добавлен модуль.
    CursorText {
        /// Части.
        parts: Vec<CursorText>,
    },
    /// Область после действия.
    ApplyView {
        /// Нет — область не меняется.
        view: Option<Viewport>,
        /// Нужно ли досчитать процесс (М-H-011, п. 9).
        recalc: bool,
    },
    /// Вписанная область.
    Fit {
        /// Область.
        view: Viewport,
    },
    /// Места подписей.
    PlaceLabels {
        /// Кто где и кто не вошёл.
        placement: LabelPlacement,
    },
    /// Разметка листа. Негодные размеры — отказ MSG-023.
    FigureLayout {
        /// Поле, кегль и легенда.
        layout: FigureLayout,
    },
    /// Поле принято.
    CheckField {
        /// Что хранить и чему равно.
        value: FieldValue,
    },
    /// Формула принята.
    CheckFormula {},
    /// Ползунок.
    Slider {
        /// Положение.
        position: u32,
        /// Значение текстом для файла.
        text: String,
        /// Значение вне отрезка: первое движение перенесёт его на край (MSG-055).
        outside: bool,
    },
    /// Отрезок по умолчанию.
    SliderRange {
        /// «От».
        from: String,
        /// «До».
        to: String,
    },
    /// Семейство.
    FamilyValues {
        /// Значения A точным текстом.
        texts: Vec<String>,
    },
    /// Приведённый вид.
    ReducedForm {
        /// Формула.
        node: MathNode,
        /// Степень числителя.
        num: u32,
        /// Степень знаменателя.
        den: u32,
        /// Запаздывание.
        delay: Option<Value>,
        /// Почему звено не годится своей позиции: показать его можно, а система с
        /// ним не соберётся.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        refusal: Option<Problem>,
    },
    /// Собирается ли.
    TrialBuild {
        /// Причина отказа.
        problem: Option<Problem>,
    },
    /// Формула.
    FormulaText {
        /// Строка.
        text: String,
    },
    /// Очередь.
    Lane {
        /// Какая.
        lane: Lane,
    },
    /// Прочитанный файл.
    ParseVariant {
        /// Вариант.
        variant: Box<VariantData>,
        /// Формат — по содержимому, а не по имени.
        format: FileFormat,
        /// Предупреждения: не больше двадцати, дальше — их число.
        warnings: Vec<Problem>,
    },
    /// Что записать.
    WriteVariant {
        /// Содержимое файла, UTF-8.
        text: String,
        /// В каком формате.
        format: FileFormat,
        /// Писать не в тот же файл, а в новый `<имя>.json` рядом.
        new_json: bool,
        /// Прежний файл сначала скопировать в `.bak`.
        backup: bool,
        /// Чего формат не хранит.
        losses: Vec<Problem>,
        /// Чего не прочтёт CONTROL 1.1.
        notes: Vec<Problem>,
    },
    /// Отказ.
    Refused {
        /// Причина.
        problem: Problem,
    },
}

/// Раус до этого числа клеток — быстрая задача.
const FAST_CELLS: usize = 100;

/// Ответить на быстрый запрос.
#[must_use]
pub fn sync(request: &Envelope<SyncRequest>) -> SyncReply {
    match answer(request) {
        Ok(reply) => reply,
        Err(problem) => SyncReply::Refused { problem },
    }
}

fn answer(request: &Envelope<SyncRequest>) -> Result<SyncReply, Problem> {
    Ok(match &request.meta {
        SyncRequest::Ticks { range, scale, rule, direction, size, lang } => {
            let gap = match direction {
                Direction::X => 80.0,
                Direction::Y => 50.0,
            };
            if !size.is_finite() || *size < 0.0 {
                return Err(bad_request());
            }
            // больше сотни подписей экрану не нужно, приведение точно
            let most = (size / gap).floor().clamp(2.0, 100.0) as u32;
            let ticks = ticks(*range, *scale, *rule, most, *size)?;
            let local =
                |(at, label): (f64, String)| TickText { at, label: localize(&label, *lang) };
            SyncReply::Ticks { ticks: ticks.into_iter().map(local).collect() }
        }
        SyncRequest::FormatNumber { values, lang } => {
            let texts = values.iter().map(|v| format_value(v, *lang)).collect::<Option<_>>();
            SyncReply::FormatNumber { texts: texts.ok_or_else(not_finite)? }
        }
        SyncRequest::CursorText { parts, lang } => {
            SyncReply::CursorText { parts: cursor(parts, *lang).ok_or_else(not_finite)? }
        }
        SyncRequest::ApplyView { view, action, zoom, x_scale, horizon } => {
            let next = area::apply(view, action, *zoom, *x_scale);
            let right = next.as_ref().map(|v| v.x.to);
            let recalc = horizon.zip(right).is_some_and(|(h, right)| right > h);
            SyncReply::ApplyView { view: next, recalc }
        }
        SyncRequest::Fit { curves, axes, x_scale, unit_circle, ratio } => {
            let col = |i: u32| request.columns.get(i as usize).map(Vec::as_slice);
            let points = curves.iter().map(|c| Some((col(c.x)?, col(c.y)?, c.axis as usize)));
            let points = points.collect::<Option<Vec<_>>>().ok_or_else(bad_request)?;
            if !(1..=2).contains(axes) {
                return Err(bad_request());
            }
            let view = area::fit(&points, *axes as usize, *x_scale, *unit_circle, *ratio);
            SyncReply::Fit { view }
        }
        SyncRequest::PlaceLabels { request: field } => {
            SyncReply::PlaceLabels { placement: labels::place(field, &request.columns)? }
        }
        SyncRequest::FigureLayout { width_mm, height_mm, y_labels, legend } => {
            let layout = figure::layout(*width_mm, *height_mm, y_labels, legend)?;
            SyncReply::FigureLayout { layout }
        }
        SyncRequest::CheckField { draft, rule } => {
            SyncReply::CheckField { value: check_field(draft, rule)? }
        }
        SyncRequest::FormulaText { node, style, lang } => {
            let text = write(node, *style, *lang).ok_or_else(Problem::not_ready)?;
            SyncReply::FormulaText { text }
        }
        SyncRequest::Lane { request } => SyncReply::Lane { lane: lane(request) },
        SyncRequest::CheckFormula { text, letters } => {
            let v: LetterValues = (&system::letters(letters)?).into();
            let checked = Formula::parse(text).and_then(|f| f.check(v.a, v.b));
            checked.map_err(|e| system::formula_field(&e))?;
            SyncReply::CheckFormula {}
        }
        SyncRequest::Slider { from, to, at } => slide(from, to, at)?,
        SyncRequest::SliderRange { value } => {
            let [from, to] = slider::default_range(&number(value)?.number());
            SyncReply::SliderRange { from, to }
        }
        SyncRequest::FamilyValues { a } => SyncReply::FamilyValues { texts: family(a)? },
        SyncRequest::ReducedForm { element, letters } => reduced(element, letters)?,
        SyncRequest::TrialBuild { system, pade, open, blocks } => {
            let pade = (*pade).try_into().map_err(from_core)?;
            let task = (system::variant(system)?, pade);
            let blocks: Vec<_> = blocks.iter().copied().map(Into::into).collect();
            SyncReply::TrialBuild { problem: study::trial(&task, open.map(Into::into), &blocks) }
        }
        SyncRequest::ParseVariant { name } => {
            let data = request.blobs.first().ok_or_else(bad_request)?;
            let variant::Parsed { variant, format, warnings } = variant::parse(data, name)?;
            SyncReply::ParseVariant { variant: Box::new(variant), format, warnings }
        }
        SyncRequest::WriteVariant { variant, format, name, rule } => {
            let existing = request.blobs.first().map(Vec::as_slice);
            let done = variant::write(variant, *format, name, *rule, existing)?;
            let variant::Written { text, format, new_json, backup, losses, notes } = done;
            SyncReply::WriteVariant { text, format, new_json, backup, losses, notes }
        }
    })
}

/// Число, которое уже прошло проверку поля.
fn number(text: &str) -> Result<NumberText, Problem> {
    NumberText::parse(text).map_err(|_| bad_request())
}

fn slide(from: &str, to: &str, at: &SliderAt) -> Result<SyncReply, Problem> {
    let range = slider::Range::new(&number(from)?, &number(to)?).map_err(from_core)?;
    let range = range.ok_or_else(|| Problem::new(MsgCode::M040))?;
    Ok(match at {
        SliderAt::Position { position } => {
            let position = (*position).min(slider::STEPS);
            let text = range.text(position).map_err(from_core)?;
            SyncReply::Slider { position, text, outside: false }
        }
        SliderAt::Value { text } => {
            let value = number(text)?.number();
            let position = range.position(&value);
            SyncReply::Slider { position, text: text.clone(), outside: !range.contains(&value) }
        }
    })
}

/// Кривых в семействе, не больше (FR-GRF-029).
const FAMILY: usize = 12;

fn family(a: &StepGrid) -> Result<Vec<String>, Problem> {
    let wrong = || Problem::new(MsgCode::M031);
    // Одного лишнего узла достаточно, чтобы увидеть превышение
    let grid = study::steps(a, FAMILY).map_err(|_| wrong())?;
    if grid.last() >= FAMILY {
        return Err(Problem::new(MsgCode::M032).count("limit", FAMILY));
    }
    let nodes = grid.nodes().map_err(|_| wrong())?;
    Ok(nodes.into_iter().map(slider::shortest_text).collect())
}

fn reduced(element: &ElementInput, letters: &Letters) -> Result<SyncReply, Problem> {
    let values = (&system::letters(letters)?).into();
    let view = view_record(&system::record(element)?, &values);
    let view = view.map_err(|e| system::from_build(&e))?.ok_or_else(bad_request)?;
    let tf = &view.tf;
    let delay = (tf.delay() > 0.0).then(|| Value::significant(tf.delay(), Unit::S, 6));
    Ok(SyncReply::ReducedForm {
        node: study::link_formula(tf),
        // степени не больше 240
        num: tf.num().degree() as u32,
        den: tf.den().degree() as u32,
        delay,
        refusal: view.refusal.as_ref().map(system::from_build),
    })
}

fn bad_request() -> Problem {
    Problem::bad_request()
}

fn not_finite() -> Problem {
    Problem::new(MsgCode::M067).because(ReasonCode::NotANumber)
}

/// Узлов в диапазоне буквы: столько же посчитает Раус. Негодный диапазон
/// отклонит сам расчёт.
fn nodes(g: Option<&StepGrid>) -> usize {
    g.and_then(|g| study::steps(g, ROUTH_LAST).ok()).map_or(1, |grid| grid.last() + 1)
}

/// Очередь задачи (ADR-0003, раздел 3, п. 8).
#[must_use]
pub fn lane(request: &JobRequest) -> Lane {
    use crate::request::Study;
    match &request.study {
        Study::Minimum { .. }
        | Study::DPartition2 { .. }
        | Study::DPartition1 { .. }
        | Study::CycleRegion { .. } => Lane::Long,
        Study::RouthGrid { a, b } if nodes(a.as_ref()) * nodes(b.as_ref()) > FAST_CELLS => {
            Lane::Long
        }
        // Дешёвый годограф не ждёт поиска минимума, тяжёлый не держит остальных
        Study::RootLocus { a } if study::heavy_locus(request, a) => Lane::Long,
        _ => Lane::Fast,
    }
}

fn ticks(
    range: Range,
    scale: Scale,
    rule: TickRule,
    most: u32,
    size: f64,
) -> Result<Vec<(f64, String)>, Problem> {
    match (rule, scale) {
        (TickRule::Decades, Scale::Log10) => decades(range, most, size),
        (TickRule::Phase, _) => phase(range, most),
        _ => {
            let t = nice_ticks(range.from, range.to, most).map_err(from_core)?;
            Ok(t.values().zip(t.labels()).collect())
        }
    }
}

/// Точек на декаду, с которых помещаются подписи 2 и 5.
const ROOMY_DECADE: f64 = 180.0;

fn decades(range: Range, most: u32, size: f64) -> Result<Vec<(f64, String)>, Problem> {
    use tay4_core::math::log10;
    if range.from <= 0.0 || !range.to.is_finite() || range.to <= range.from {
        return Err(from_core(tay4_core::Error::OutOfDomain));
    }
    let (lo, hi) = (log10(range.from), log10(range.to));
    // порядки f64 лежат в ±324
    let (first, last) = ((lo - 1e-9).ceil() as i32, (hi + 1e-9).floor() as i32);
    let skip = (last - first + 1).unsigned_abs().div_ceil(most).max(1).cast_signed();
    let digits: &[u8] = if size / (hi - lo) >= ROOMY_DECADE { &[1, 2, 5] } else { &[1] };
    let mut out = Vec::new();
    for e in first - 1..=last {
        for &d in digits {
            let at = f64::from(d) * exp10(f64::from(e));
            if at < range.from * (1.0 - 1e-9) || at > range.to * (1.0 + 1e-9) {
                continue;
            }
            let label = if d == 1 && (e - first) % skip != 0 {
                String::new()
            } else {
                tick_label(at, at).map_err(from_core)?
            };
            out.push((at, label));
        }
    }
    Ok(out)
}

fn phase(range: Range, most: u32) -> Result<Vec<(f64, String)>, Problem> {
    let span = range.to - range.from;
    if !span.is_finite() || span <= 0.0 {
        return Err(from_core(tay4_core::Error::OutOfDomain));
    }
    let most = f64::from(most);
    let step = [15.0, 30.0, 45.0, 90.0, 180.0, 360.0].into_iter().find(|s| span <= most * s);
    // вид фазы: сотня оборотов на экране — это уже не деления по 90°
    let Some(step) = step else {
        let t = nice_ticks(range.from, range.to, most as u32).map_err(from_core)?;
        return Ok(t.values().zip(t.labels()).collect());
    };
    let (first, last) = ((range.from / step - 1e-9).ceil(), (range.to / step + 1e-9).floor());
    let count = (last - first + 1.0).max(0.0) as u32;
    (0..count)
        .map(|i| {
            let at = (first + f64::from(i)) * step + 0.0;
            tick_label(at, step).map(|label| (at, label)).map_err(from_core)
        })
        .collect()
}

/// Цифр у значения под курсором (М-H-017).
const CURSOR_DIGITS: u32 = 6;

fn cursor(parts: &[CursorPart], lang: Lang) -> Option<Vec<CursorText>> {
    let mut out = Vec::with_capacity(parts.len() + 1);
    for part in parts {
        let mut push = |quantity, unit, n| {
            let text = format_value(&Value::significant(n, unit, CURSOR_DIGITS), lang)?;
            out.push(CursorText { quantity, unit, text });
            Some(())
        };
        push(part.quantity, part.unit, part.n)?;
        if part.quantity == Quantity::Decibel {
            // |M| = 10^(L/20) (М-H-009, п. 6)
            push(Quantity::Modulus, Unit::None, exp10(part.n / 20.0))?;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::{BlockOrder, CalcMode, CalcParams, Study};

    fn ask(meta: SyncRequest) -> SyncReply {
        sync(&Envelope { meta, columns: Vec::new(), blobs: Vec::new() })
    }

    fn labels(range: (f64, f64), scale: Scale, rule: TickRule, size: f64) -> Vec<String> {
        let range = Range { from: range.0, to: range.1 };
        let reply = ask(SyncRequest::Ticks {
            range,
            scale,
            rule,
            direction: Direction::X,
            size,
            lang: Lang::Ru,
        });
        let SyncReply::Ticks { ticks } = reply else { panic!("{reply:?}") };
        ticks.into_iter().map(|t| t.label).collect()
    }

    /// Контрольные числа М-H-002 через запрос окна: 400 точек — пять мест.
    #[test]
    fn axis_labels_come_from_the_core() {
        let nice = |a, b| labels((a, b), Scale::Linear, TickRule::Nice125, 400.0);
        assert_eq!(nice(0.0, 7.0), ["0", "2", "4", "6"]);
        assert_eq!(
            nice(0.0, 1.0),
            ["0,0", "0,2", "0,4", "0,6", "0,8", "1,0"]
                .map(|s| { if s == "0,0" { "0" } else { s } })
        );
        assert_eq!(nice(-3.0, 2.0)[0], "\u{2212}3");
    }

    #[test]
    fn decades_and_phase() {
        let log = |a, b, size| labels((a, b), Scale::Log10, TickRule::Decades, size);
        assert_eq!(log(0.01, 100.0, 400.0), ["0,01", "0,1", "1", "10", "100"]);
        assert_eq!(log(0.5, 20.0, 400.0), ["0,5", "1", "2", "5", "10", "20"]);
        let dense = log(1e-12, 1e12, 400.0);
        assert_eq!(dense.len(), 25);
        assert!(dense.iter().filter(|s| !s.is_empty()).count() <= 5);
        let phase = labels((-270.0, 0.0), Scale::Linear, TickRule::Phase, 400.0);
        assert_eq!(phase, ["\u{2212}270", "\u{2212}180", "\u{2212}90", "0"]);
        let bad = ask(SyncRequest::Ticks {
            range: Range { from: -1.0, to: 1.0 },
            scale: Scale::Log10,
            rule: TickRule::Decades,
            direction: Direction::X,
            size: 400.0,
            lang: Lang::Ru,
        });
        assert!(matches!(bad, SyncReply::Refused { .. }));
    }

    #[test]
    fn cursor_adds_the_modulus() {
        let part = |quantity, unit, n| CursorPart { quantity, unit, n };
        let parts = vec![
            part(Quantity::Omega, Unit::RadPerS, 1.671_395_3),
            part(Quantity::Decibel, Unit::DB, 20.0),
        ];
        let SyncReply::CursorText { parts } =
            ask(SyncRequest::CursorText { parts, lang: Lang::Ru })
        else {
            panic!()
        };
        let texts: Vec<_> = parts.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(texts, ["1,6714", "20", "10"]);
    }

    /// NaN не становится строкой ни в одной функции.
    #[test]
    fn nan_is_refused() {
        let v = Value::significant(f64::NAN, Unit::None, 5);
        let reply = ask(SyncRequest::FormatNumber { values: vec![v], lang: Lang::Ru });
        assert!(matches!(reply, SyncReply::Refused { .. }));
        let part = CursorPart { quantity: Quantity::Re, unit: Unit::None, n: f64::INFINITY };
        let reply = ask(SyncRequest::CursorText { parts: vec![part], lang: Lang::Ru });
        assert!(matches!(reply, SyncReply::Refused { .. }));
    }

    fn grid(from: &str, to: &str, step: &str) -> StepGrid {
        StepGrid { from: from.into(), to: to.into(), step: step.into() }
    }

    fn job(study: Study) -> JobRequest {
        JobRequest {
            system: SystemInput {
                order: BlockOrder::R,
                elements: Vec::new(),
                letters: Letters::default(),
                random_seed: 0,
            },
            calc: CalcParams {
                mode: CalcMode::Main,
                pade: 4,
                step: "0.01".into(),
                digits: 5,
                history_mb: 192,
            },
            study,
            draft: false,
        }
    }

    /// М-H-011, п. 9: правый край ушёл за посчитанное — процесс досчитывается.
    #[test]
    fn view_past_the_horizon_asks_for_more() {
        let asks = |to, horizon| {
            let view =
                Viewport { x: Range { from: 0.0, to: 1.0 }, y: vec![Range { from: 0.0, to: 1.0 }] };
            let wanted = Viewport { x: Range { from: 0.0, to }, ..view.clone() };
            let reply = ask(SyncRequest::ApplyView {
                view,
                action: ViewAction::Set { view: wanted },
                zoom: Zoom::Process,
                x_scale: Scale::Linear,
                horizon,
            });
            let SyncReply::ApplyView { view: Some(_), recalc } = reply else { panic!("{reply:?}") };
            recalc
        };
        assert!(asks(12.0, Some(10.0)));
        assert!(!asks(8.0, Some(10.0)));
        assert!(!asks(10.0, Some(10.0)));
        assert!(!asks(12.0, None), "не процесс: досчитывать нечего");
    }

    #[test]
    fn lanes() {
        let routh = |n: &str| {
            let b = Some(grid("0", "9", "1"));
            lane(&job(Study::RouthGrid { a: Some(grid("0", n, "1")), b }))
        };
        assert_eq!(routh("9"), Lane::Fast);
        assert_eq!(routh("10"), Lane::Long);
        // Точное правило сетки: 0,95/0,1 = 9,5 → 10 узлов сверх первого
        let a = Some(grid("0", "0.95", "0.1"));
        let b = Some(grid("0", "9", "1"));
        assert_eq!(lane(&job(Study::RouthGrid { a, b })), Lane::Long);
        assert_eq!(lane(&job(Study::RouthGrid { a: None, b: None })), Lane::Fast);
        assert_eq!(lane(&job(Study::Summary {})), Lane::Fast);
        let minimum =
            Study::Minimum { a: grid("0", "1", "1"), b: None, settling: String::new(), show: None };
        assert_eq!(lane(&job(minimum)), Lane::Long);
    }

    /// Неизвестное поле запроса — отказ, а не молчание (ADR-0004, раздел 2).
    #[test]
    fn unknown_fields_are_refused() {
        let good = serde_json::to_value(job(Study::Summary {})).unwrap();
        assert!(serde_json::from_value::<JobRequest>(good.clone()).is_ok());
        let mut inner = good.clone();
        inner["study"]["extra"] = 1.into();
        assert!(serde_json::from_value::<JobRequest>(inner).is_err(), "лишнее поле в study");
        let mut outer = good;
        outer["extra"] = 1.into();
        assert!(serde_json::from_value::<JobRequest>(outer).is_err(), "лишнее поле в запросе");
    }
}
