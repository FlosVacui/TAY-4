//! Рисунок диаграммы в файл (ADR-0004, раздел 6). Поле приходит готовым — той
//! же моделью, которую рисует окно: прорежённые ломаные, деления, отметки,
//! места подписей. Второго расчёта того же самого в ядре нет.
//!
//! Сначала `figureLayout` размечает лист: сколько места числам и легенде и какой
//! размер остаётся полю. Окно строит модель этого размера, и задача `figure`
//! возвращает файлы. Координаты — логические точки, 96 на дюйм: поле рисунка —
//! от своего левого верхнего угла, разметка — от угла листа.

use serde::{Deserialize, Serialize};
use tay4_core::cancel::Cancel;
use tay4_figure as figure;

use crate::Envelope;
use crate::diagram::{Col, MarkKind};
use crate::labels::{FieldPoint, FieldRect, LabelPart, part};
use crate::problem::{MsgCode, Problem};
use crate::reply::StudyResult;
use crate::run::Outcome;

/// Формат файла рисунка.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum FigureFormat {
    /// SVG.
    Svg,
    /// PDF.
    Pdf,
    /// PNG, 300 точек на дюйм.
    Png,
}

/// Стиль кривой: штрих, толщину и маркер даёт печать (3.4, разделы 4 и 10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FigureStyle {
    /// 0…8: ноль — у текущей серии. У кривых семейства номера свои, не те, что у
    /// снимков: цвета, который отличает семейство в окне, на бумаге нет.
    pub index: u32,
    /// Закреплённая: тоньше.
    pub held: bool,
    /// Вторая кривая той же серии: φ на ЛАЧХ.
    pub second: bool,
}

/// Деление оси.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FigureTick {
    /// Место на поле, точек.
    pub at: f64,
    /// Готовое число; у промежуточного деления — пусто.
    pub label: String,
}

/// Кривая поля.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FigureCurve {
    /// Стиль.
    pub style: FigureStyle,
    /// Фон: один из сотен вариантов перебора.
    pub quiet: bool,
    /// Столбец x₀, y₀, x₁, y₁…; разрыв — пара NaN.
    pub line: Col,
    /// Столбец мест маркеров.
    pub markers: Col,
}

/// Вид опорной линии.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum FigureGuideKind {
    /// Критическая точка.
    CriticalPoint,
    /// Единичная окружность.
    UnitCircle,
    /// Дуга запаса по фазе.
    MarginArc,
    /// Горизонталь.
    Level,
    /// Полоса.
    Band,
    /// Вертикаль.
    Vertical,
    /// Выноска подписи.
    Leader,
    /// Ось через ноль; у фазы — −180°.
    Axis,
}

/// Опорная линия.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FigureGuide {
    /// Вид.
    pub kind: FigureGuideKind,
    /// Столбец точек; у критической точки — одна.
    pub line: Col,
    /// Замкнута.
    pub closed: bool,
}

/// Отметка поля.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FigureMark {
    /// Что это.
    pub kind: MarkKind,
    /// Номер стиля серии.
    pub index: u32,
    /// Место.
    pub at: FieldPoint,
}

/// Подпись поля: место нашёл `placeLabels`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FigureLabel {
    /// Начало строки на линии шрифта.
    pub at: FieldPoint,
    /// Готовый текст.
    pub text: Vec<LabelPart>,
}

/// Строка легенды.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FigureLegendRow {
    /// Номер подписи в запросе.
    pub item: u32,
    /// Первая строка подписи: перед ней образец линии.
    pub first: bool,
    /// Начало строки.
    pub at: FieldPoint,
    /// Текст строки: длинная подпись перенесена по словам.
    pub text: Vec<LabelPart>,
}

/// Разметка листа, точки от его левого верхнего угла.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FigureLayout {
    /// Кегль чисел и подписей: с ним расставляются и подписи поля.
    pub font: f64,
    /// Место поля.
    pub field: FieldRect,
    /// Легенда под полем.
    pub legend: Vec<FigureLegendRow>,
}

/// Образец в легенде.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FigureSample {
    /// Стиль кривой.
    pub style: FigureStyle,
    /// Есть ли у кривой линия: узлы и полюсы — только точки.
    pub line: bool,
    /// Точки кривой нарисованы отметками этого вида: полюсы — крестами.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub mark: Option<MarkKind>,
}

/// Рисунок: готовое поле, лист и стили.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FigureRequest {
    /// Форматы: по файлу на каждый, в порядке списка.
    pub formats: Vec<FigureFormat>,
    /// Ширина листа, мм.
    pub width_mm: f64,
    /// Высота листа, мм.
    pub height_mm: f64,
    /// Ответ `figureLayout` для этих размеров.
    pub layout: FigureLayout,
    /// Рисовать сетку.
    pub grid: bool,
    /// Деления оси x.
    pub x_ticks: Vec<FigureTick>,
    /// Деления каждой оси y: слева, затем справа.
    pub y_ticks: Vec<Vec<FigureTick>>,
    /// Названия осей x, y и второй y.
    pub axis_names: Vec<Vec<LabelPart>>,
    /// Кривые: первая — поверх остальных.
    pub curves: Vec<FigureCurve>,
    /// Опорные линии.
    pub guides: Vec<FigureGuide>,
    /// Отметки.
    pub marks: Vec<FigureMark>,
    /// Подписи поля.
    pub labels: Vec<FigureLabel>,
    /// Образцы к подписям легенды, в порядке `figureLayout`.
    pub legend: Vec<FigureSample>,
}

/// Координаты не дальше этого, точек. Окно обрезает их до ±16 000.
const FAR: f64 = 32_768.0;
/// Знаков в одной подписи и во всех вместе.
const TEXT: usize = 500;
const TEXTS: usize = 50_000;

fn near(v: f64) -> bool {
    v.abs() <= FAR
}

/// Подписи разумной длины.
fn readable(lengths: impl Iterator<Item = usize>) -> bool {
    let mut all = 0;
    for length in lengths {
        all += length;
        if length > TEXT || all > TEXTS {
            return false;
        }
    }
    true
}

/// Знаков в подписи.
fn length(text: &[LabelPart]) -> usize {
    text.iter().map(|part| part.text.chars().count()).sum()
}

/// Всё, кроме столбцов: числа конечные и на листе, подписи не бесконечные.
fn sound(request: &FigureRequest) -> bool {
    let FigureLayout { font, field, legend } = &request.layout;
    let at = |p: &FieldPoint| near(p.x) && near(p.y);
    let ticks = || request.x_ticks.iter().chain(request.y_ticks.iter().flatten());
    let texts = legend.iter().map(|row| &row.text);
    let texts = texts.chain(&request.axis_names).chain(request.labels.iter().map(|l| &l.text));
    // Форматов три, каждый — раз
    request.formats.len() <= 3
        && (1.0..=100.0).contains(font)
        && [field.x, field.y, field.width, field.height].iter().all(|v| (0.0..=FAR).contains(v))
        && legend.iter().all(|row| at(&row.at))
        && request.marks.iter().all(|m| at(&m.at) && m.index < STYLES)
        && request.labels.iter().all(|l| at(&l.at))
        && ticks().all(|t| near(t.at))
        && readable(texts.map(|t| length(t)).chain(ticks().map(|t| t.label.chars().count())))
}

fn parts(text: &[LabelPart]) -> Vec<figure::Part> {
    text.iter().map(part).collect()
}

/// Разметить лист.
pub(crate) fn layout(
    width: f64,
    height: f64,
    y_labels: &[Vec<String>],
    legend: &[Vec<LabelPart>],
) -> Result<FigureLayout, Problem> {
    let numbers = y_labels.iter().flatten().map(|label| label.chars().count());
    if !readable(numbers.chain(legend.iter().map(|text| length(text)))) {
        return Err(Problem::bad_request());
    }
    let texts: Vec<_> = legend.iter().map(|text| parts(text)).collect();
    let done = figure::layout(width, height, y_labels, &texts)
        .map_err(|figure::WrongSize| Problem::new(MsgCode::M023))?;
    let row = |figure::Row { item, first, at, text }: figure::Row| FigureLegendRow {
        item: item as u32,
        first,
        at: at.into(),
        text: text.into_iter().map(Into::into).collect(),
    };
    Ok(FigureLayout {
        font: done.font,
        field: done.field.into(),
        legend: done.legend.into_iter().map(row).collect(),
    })
}

/// Стилей кривых.
const STYLES: u32 = 9;

fn look(style: FigureStyle) -> Option<figure::Look> {
    let FigureStyle { index, held, second } = style;
    let index = usize::try_from(index).ok().filter(|_| index < STYLES)?;
    Some(figure::Look { index, held, second })
}

const fn guide(kind: FigureGuideKind) -> figure::GuideLook {
    use figure::GuideLook;
    match kind {
        FigureGuideKind::CriticalPoint => GuideLook::Critical,
        FigureGuideKind::UnitCircle | FigureGuideKind::Level | FigureGuideKind::Vertical => {
            GuideLook::Dashed
        }
        FigureGuideKind::MarginArc => GuideLook::Arc,
        FigureGuideKind::Band => GuideLook::Band,
        FigureGuideKind::Leader => GuideLook::Leader,
        FigureGuideKind::Axis => GuideLook::Axis,
    }
}

const fn mark(kind: MarkKind) -> figure::MarkLook {
    use figure::MarkLook;
    match kind {
        MarkKind::Frequency => MarkLook::Series,
        MarkKind::Pole => MarkLook::Cross,
        MarkKind::Root => MarkLook::Dot,
        MarkKind::Critical | MarkKind::StableCycle | MarkKind::Current => MarkLook::Disk,
        MarkKind::Zero
        | MarkKind::GainCrossover
        | MarkKind::PhaseCrossover
        | MarkKind::Resonance
        | MarkKind::Bandwidth
        | MarkKind::Peak
        | MarkKind::Settling
        | MarkKind::UnstableCycle
        | MarkKind::DoubtfulCycle
        | MarkKind::Start => MarkLook::Ring,
    }
}

/// Готовое поле — рисунку. `None` — запрос негоден.
fn picture<'a>(
    request: &FigureRequest,
    layout: &'a figure::Layout,
    columns: &'a [Vec<f64>],
) -> Option<figure::Picture<'a>> {
    if !sound(request) {
        return None;
    }
    let column = |i: u32, fits: fn(f64) -> bool| {
        let points = columns.get(i as usize)?.as_slice();
        let ok = points.len().is_multiple_of(2) && points.iter().all(|v| fits(*v));
        ok.then_some(points)
    };
    // Пары чисел; у линии NaN — разрыв, у места его быть не может
    let line = |i| column(i, |v| v.is_nan() || near(v));
    let spots = |i| column(i, near);
    let ticks = |list: &[FigureTick]| list.iter().map(|t| (t.at, t.label.clone())).collect();
    let curves = request.curves.iter().map(|curve| {
        Some(figure::Curve {
            look: look(curve.style)?,
            quiet: curve.quiet,
            line: line(curve.line)?,
            markers: spots(curve.markers)?,
        })
    });
    let guides = request.guides.iter().map(|g| {
        let line =
            if g.kind == FigureGuideKind::CriticalPoint { spots(g.line) } else { line(g.line) };
        Some(figure::Guide { look: guide(g.kind), line: line?, closed: g.closed })
    });
    let marks = request.marks.iter().map(|m| figure::Spot {
        look: mark(m.kind),
        index: m.index as usize,
        at: m.at.into(),
    });
    let samples = request.legend.iter().map(|FigureSample { style, line, mark: kind }| {
        Some(figure::Sample { look: look(*style)?, line: *line, mark: kind.map(mark) })
    });
    Some(figure::Picture {
        width: request.width_mm,
        height: request.height_mm,
        layout,
        grid: request.grid,
        x_ticks: ticks(&request.x_ticks),
        y_ticks: request.y_ticks.iter().map(|list| ticks(list)).collect(),
        names: request.axis_names.iter().map(|name| parts(name)).collect(),
        curves: curves.collect::<Option<_>>()?,
        guides: guides.collect::<Option<_>>()?,
        marks: marks.collect(),
        labels: request.labels.iter().map(|l| (l.at.into(), parts(&l.text))).collect(),
        legend: samples.collect::<Option<_>>()?,
    })
}

/// Нарисовать.
pub(crate) fn run(request: &FigureRequest, columns: &[Vec<f64>], cancel: &dyn Cancel) -> Outcome {
    // Размеры проверяет разметка: запрос мог прийти и без неё
    if let Err(problem) = layout(request.width_mm, request.height_mm, &[], &[]) {
        return Outcome::Failed(problem, None);
    }
    let FigureLayout { font, field, legend } = &request.layout;
    let rows = legend.iter().map(|row| figure::Row {
        item: row.item as usize,
        first: row.first,
        at: row.at.into(),
        text: parts(&row.text),
    });
    let layout = figure::Layout { font: *font, field: (*field).into(), legend: rows.collect() };
    let Some(picture) = picture(request, &layout, columns) else {
        return Outcome::Failed(Problem::bad_request(), None);
    };
    let formats: Vec<_> = request
        .formats
        .iter()
        .map(|format| match format {
            FigureFormat::Svg => figure::Format::Svg,
            FigureFormat::Pdf => figure::Format::Pdf,
            FigureFormat::Png => figure::Format::Png,
        })
        .collect();
    match picture.files(&formats, cancel) {
        Some(blobs) => {
            let meta = StudyResult { complete: true, ..StudyResult::default() };
            Outcome::Done(Envelope { meta, columns: Vec::new(), blobs })
        }
        None => Outcome::Cancelled(None),
    }
}
