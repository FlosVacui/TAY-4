//! Места подписей на диаграмме: `placeLabels` (ADR-0004, «Быстрые функции»).
//!
//! Текст, приоритеты и отступы присылает окно или рисунок в файл, правила — в
//! `tay4-figure`. Ломаные лежат в столбцах обёртки: x₀, y₀, x₁, y₁…, разрыв —
//! пара NaN.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use tay4_figure as figure;

use crate::problem::Problem;

/// Начертание части подписи.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum LabelStyle {
    /// Прямой.
    Normal,
    /// Нижний индекс.
    Sub,
    /// Верхний индекс.
    Sup,
    /// Курсив.
    Italic,
}

/// Часть подписи с одним начертанием.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LabelPart {
    /// Готовый текст.
    pub text: String,
    /// Начертание.
    pub style: LabelStyle,
}

/// Кегль и вид индексов — те же, какими подпись рисуют. Шрифт один: Noto Sans.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LabelFont {
    /// Кегль.
    pub size: f64,
    /// Кегль индекса.
    pub script: f64,
    /// На сколько нижний индекс ниже строки.
    pub sub: f64,
    /// На сколько верхний — выше.
    pub sup: f64,
}

/// Отступы, логические точки.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LabelGaps {
    /// От подписи до края поля.
    pub edge: f64,
    /// Между подписями.
    pub text: f64,
    /// До чужой линии и чужого маркера.
    pub data: f64,
    /// До края своей отметки.
    pub own: f64,
    /// Подложка по горизонтали: столько же от текста до выноски.
    pub pad_x: f64,
    /// Подложка по вертикали.
    pub pad_y: f64,
    /// От выноски до своей отметки.
    pub leader: f64,
    /// Горизонтальное плечо выноски.
    pub shoulder: f64,
    /// Наибольшая длина выноски вместе с плечом.
    pub reach: f64,
}

/// Чья линия.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum LabelLineKind {
    /// Кривая с данными и единичная окружность: подпись их не закрывает.
    Data,
    /// Ось и опорная: уровень, полоса. Весит больше сетки.
    Guide,
}

/// Прорежённая ломаная.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LabelLine {
    /// Столбец обёртки: x₀, y₀, x₁, y₁…; пара NaN — разрыв.
    pub col: u32,
    /// Чья.
    pub kind: LabelLineKind,
}

/// Нарисованные отметки одного размера.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LabelMarkers {
    /// Столбец обёртки: x₀, y₀, x₁, y₁…; нечисловая точка пропускается.
    pub col: u32,
    /// Радиус вместе с обводкой.
    pub radius: f64,
}

/// Точка поля.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FieldPoint {
    /// Вправо от левого края.
    pub x: f64,
    /// Вниз от верхнего.
    pub y: f64,
}

/// Прямоугольник поля.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FieldRect {
    /// Левый край.
    pub x: f64,
    /// Верхний край.
    pub y: f64,
    /// Ширина.
    pub width: f64,
    /// Высота.
    pub height: f64,
}

/// Свободная сторона экстремума.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum LabelSide {
    /// Сверху: максимум.
    Above,
    /// Снизу: минимум.
    Below,
}

/// Подпись, которой нужно место.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LabelSpec {
    /// Имя для ответа; у каждой подписи своё.
    pub id: String,
    /// 1 — критическое место, 2 — выбор пользователя, 3 — сравнение, 4 — прочее.
    /// Подписи 1 и 2 обязательны.
    pub priority: u8,
    /// Относится к активному курсору.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub active: bool,
    /// Принадлежит выбранной серии.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub selected: bool,
    /// Номер серии в легенде.
    pub series: u32,
    /// Номер точки вдоль серии.
    pub point: u32,
    /// Общее имя подписей об одном и том же: частота сетки у каждой серии. Из
    /// них на поле встаёт одна.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub event: Option<String>,
    /// Что подписано.
    pub at: FieldPoint,
    /// Радиус своей отметки; отметки нет — 0.
    pub radius: f64,
    /// С какой стороны свободно; нет — не экстремум.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub free: Option<LabelSide>,
    /// Готовый текст.
    pub text: Vec<LabelPart>,
}

/// Полоса нумерованных пояснений под полем.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum LabelStrip {
    /// Показать её негде.
    Off {},
    /// Включить, если обязательная подпись не вошла. Высота — в ответе. Места
    /// посчитаны для поля прежней высоты: они верны, если на высоту полосы
    /// растёт лист. Если общая высота неизменна, взять отсюда только высоту,
    /// уменьшить поле и расставить заново с `fixed`: кто-то может не войти.
    Auto {},
    /// Уже включена, поле уменьшено; больше этой высоты она не станет.
    Fixed {
        /// Высота.
        height: f64,
    },
}

/// Что расставить.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LabelRequest {
    /// Ширина поля.
    pub width: f64,
    /// Высота поля.
    pub height: f64,
    /// Кегль.
    pub font: LabelFont,
    /// Отступы.
    pub gaps: LabelGaps,
    /// Прорежённые ломаные.
    pub lines: Vec<LabelLine>,
    /// Все нарисованные отметки, со своими у подписей.
    pub markers: Vec<LabelMarkers>,
    /// Вертикали сетки.
    pub grid_x: Vec<f64>,
    /// Горизонтали сетки.
    pub grid_y: Vec<f64>,
    /// Занятые места: шкалы, предупреждения, область пользователя.
    pub busy: Vec<FieldRect>,
    /// Подписи.
    pub labels: Vec<LabelSpec>,
    /// Идёт жест: только приоритеты 1 и 2 и только вплотную.
    pub moving: bool,
    /// Полоса пояснений.
    pub strip: LabelStrip,
}

/// Место подписи.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LabelPlace {
    /// Чья.
    pub id: String,
    /// Начало строки на линии шрифта.
    pub at: FieldPoint,
    /// Подложка.
    pub rect: FieldRect,
    /// Выноска: от отметки к подписи, две или три точки. Пусто — не нужна.
    pub leader: Vec<FieldPoint>,
    /// Вместо текста стоит этот номер, текст — в полосе пояснений.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub number: Option<u32>,
}

/// Почему подпись не вошла.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum LabelReason {
    /// Подписанная точка за краем поля.
    Outside,
    /// Место будет после жеста.
    Moving,
    /// Текст шире или выше самого поля.
    TooLong,
    /// Все места заняты.
    NoRoom,
    /// Не поместилась и в полосу пояснений.
    StripFull,
    /// То же событие уже подписано у другой серии. Это не потеря.
    Repeated,
}

/// Подпись, которая не вошла.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LabelMissed {
    /// Чья.
    pub id: String,
    /// Почему.
    pub reason: LabelReason,
    /// Без неё рисунок неполон: приоритет 1 или 2.
    pub required: bool,
}

/// Строка полосы пояснений: номер и текст подписи. Отсчёт — от того же угла поля.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LabelEntry {
    /// Чья.
    pub id: String,
    /// Номер.
    pub number: u32,
    /// Начало номера на линии шрифта.
    pub number_at: FieldPoint,
    /// Начало текста.
    pub at: FieldPoint,
}

/// Полоса пояснений: лежит под полем, вплотную.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LabelStripPlace {
    /// Высота.
    pub height: f64,
    /// Записи по номерам.
    pub entries: Vec<LabelEntry>,
}

/// Расстановка: каждая подпись запроса — в `placed` или в `missed`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LabelPlacement {
    /// Вошли, в порядке очереди.
    pub placed: Vec<LabelPlace>,
    /// Не вошли.
    pub missed: Vec<LabelMissed>,
    /// Полоса пояснений, если включена.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub strip: Option<LabelStripPlace>,
}

impl From<FieldPoint> for figure::Point {
    fn from(FieldPoint { x, y }: FieldPoint) -> Self {
        Self { x, y }
    }
}

impl From<figure::Point> for FieldPoint {
    fn from(figure::Point { x, y }: figure::Point) -> Self {
        Self { x, y }
    }
}

impl From<FieldRect> for figure::Rect {
    fn from(FieldRect { x, y, width, height }: FieldRect) -> Self {
        Self { x, y, width, height }
    }
}

impl From<figure::Rect> for FieldRect {
    fn from(figure::Rect { x, y, width, height }: figure::Rect) -> Self {
        Self { x, y, width, height }
    }
}

impl From<figure::Reason> for LabelReason {
    fn from(reason: figure::Reason) -> Self {
        use figure::Reason;
        match reason {
            Reason::Outside => Self::Outside,
            Reason::Moving => Self::Moving,
            Reason::TooLong => Self::TooLong,
            Reason::NoRoom => Self::NoRoom,
            Reason::StripFull => Self::StripFull,
            Reason::Repeated => Self::Repeated,
        }
    }
}

impl From<figure::Part> for LabelPart {
    fn from(figure::Part { text, style }: figure::Part) -> Self {
        let style = match style {
            figure::Style::Normal => LabelStyle::Normal,
            figure::Style::Sub => LabelStyle::Sub,
            figure::Style::Sup => LabelStyle::Sup,
            figure::Style::Italic => LabelStyle::Italic,
        };
        Self { text, style }
    }
}

pub(crate) fn part(LabelPart { text, style }: &LabelPart) -> figure::Part {
    let style = match style {
        LabelStyle::Normal => figure::Style::Normal,
        LabelStyle::Sub => figure::Style::Sub,
        LabelStyle::Sup => figure::Style::Sup,
        LabelStyle::Italic => figure::Style::Italic,
    };
    figure::Part { text: text.clone(), style }
}

fn label(spec: &LabelSpec) -> figure::Label {
    figure::Label {
        id: spec.id.clone(),
        priority: spec.priority,
        active: spec.active,
        selected: spec.selected,
        series: spec.series,
        point: spec.point,
        event: spec.event.clone(),
        at: spec.at.into(),
        radius: spec.radius,
        free: spec.free.map(|side| match side {
            LabelSide::Above => figure::Side::Above,
            LabelSide::Below => figure::Side::Below,
        }),
        text: spec.text.iter().map(part).collect(),
    }
}

/// Поле шире этого — ошибка вызывающего, а не экран.
const FIELD: f64 = 20_000.0;

/// Все размеры — конечные, неотрицательные и не больше поля.
fn sound(request: &LabelRequest) -> bool {
    let LabelRequest { width, height, font, gaps, .. } = request;
    let size = |v: &f64| (0.0..=FIELD).contains(v);
    let LabelGaps { edge, text, data, own, pad_x, pad_y, leader, shoulder, reach } = gaps;
    let gaps = [edge, text, data, own, pad_x, pad_y, leader, shoulder, reach];
    let strip = match &request.strip {
        LabelStrip::Fixed { height } => size(height),
        LabelStrip::Off {} | LabelStrip::Auto {} => true,
    };
    let mut names = HashSet::new();
    let labels = request.labels.iter().all(|l| {
        names.insert(l.id.as_str())
            && (1..=4).contains(&l.priority)
            && l.at.x.is_finite()
            && l.at.y.is_finite()
            && size(&l.radius)
            && l.text.iter().any(|p| !p.text.is_empty())
    });
    let busy = request
        .busy
        .iter()
        .all(|r| r.x.is_finite() && r.y.is_finite() && size(&r.width) && size(&r.height));
    let grid = request.grid_x.iter().chain(&request.grid_y).all(|v| v.is_finite());
    size(width)
        && size(height)
        && *width > 0.0
        && *height > 0.0
        && font.size > 0.0
        && [font.size, font.script, font.sub, font.sup].iter().all(size)
        && gaps.into_iter().all(size)
        && request.markers.iter().all(|m| size(&m.radius))
        && strip
        && labels
        && busy
        && grid
}

/// Расставить подписи.
pub(crate) fn place(
    request: &LabelRequest,
    columns: &[Vec<f64>],
) -> Result<LabelPlacement, Problem> {
    if !sound(request) {
        return Err(Problem::bad_request());
    }
    let column = |col: u32| {
        let found = columns.get(col as usize).filter(|c| c.len().is_multiple_of(2));
        found.map(Vec::as_slice).ok_or_else(Problem::bad_request)
    };
    let mut lines = Vec::with_capacity(request.lines.len());
    for line in &request.lines {
        let kind = match line.kind {
            LabelLineKind::Data => figure::LineKind::Data,
            LabelLineKind::Guide => figure::LineKind::Guide,
        };
        lines.push(figure::Line { kind, points: column(line.col)? });
    }
    let mut markers = Vec::new();
    for LabelMarkers { col, radius } in &request.markers {
        let points = column(*col)?.as_chunks::<2>().0;
        markers.extend(
            points
                .iter()
                .map(|&[x, y]| figure::Marker { at: figure::Point { x, y }, radius: *radius }),
        );
    }
    let LabelFont { size, script, sub, sup } = request.font;
    let LabelGaps { edge, text, data, own, pad_x, pad_y, leader, shoulder, reach } = request.gaps;
    let labels: Vec<_> = request.labels.iter().map(label).collect();
    let busy: Vec<_> = request.busy.iter().copied().map(Into::into).collect();
    let done = figure::place(&figure::Request {
        width: request.width,
        height: request.height,
        font: figure::Font { size, script, sub, sup },
        gaps: figure::Gaps { edge, text, data, own, pad_x, pad_y, leader, shoulder, reach },
        lines: &lines,
        markers: &markers,
        grid_x: &request.grid_x,
        grid_y: &request.grid_y,
        busy: &busy,
        labels: &labels,
        moving: request.moving,
        strip: match request.strip {
            LabelStrip::Off {} => figure::Strip::Off,
            LabelStrip::Auto {} => figure::Strip::Auto,
            LabelStrip::Fixed { height } => figure::Strip::Fixed { height },
        },
    });
    let points = |list: Vec<figure::Point>| list.into_iter().map(Into::into).collect();
    Ok(LabelPlacement {
        placed: done
            .placed
            .into_iter()
            .map(|figure::Placed { id, at, rect, leader, number }| LabelPlace {
                id,
                at: at.into(),
                rect: rect.into(),
                leader: points(leader),
                number,
            })
            .collect(),
        missed: done
            .missed
            .into_iter()
            .map(|figure::Missed { id, reason, required }| LabelMissed {
                id,
                reason: reason.into(),
                required,
            })
            .collect(),
        strip: done.strip.map(|figure::StripPlace { height, entries }| LabelStripPlace {
            height,
            entries: entries
                .into_iter()
                .map(|figure::Entry { id, number, number_at, at }| LabelEntry {
                    id,
                    number,
                    number_at: number_at.into(),
                    at: at.into(),
                })
                .collect(),
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Envelope, SyncReply, SyncRequest, sync};

    fn spec(id: &str) -> LabelSpec {
        LabelSpec {
            id: id.into(),
            priority: 3,
            active: false,
            selected: true,
            series: 0,
            point: 1,
            event: None,
            at: FieldPoint { x: 200.0, y: 100.0 },
            radius: 4.0,
            free: None,
            text: vec![LabelPart { text: "ω = 1".into(), style: LabelStyle::Normal }],
        }
    }

    fn request() -> LabelRequest {
        LabelRequest {
            width: 400.0,
            height: 300.0,
            font: LabelFont { size: 12.0, script: 9.0, sub: 3.0, sup: 4.2 },
            gaps: LabelGaps {
                edge: 6.0,
                text: 6.0,
                data: 4.0,
                own: 6.0,
                pad_x: 4.0,
                pad_y: 2.0,
                leader: 2.0,
                shoulder: 12.0,
                reach: 96.0,
            },
            lines: vec![LabelLine { col: 0, kind: LabelLineKind::Data }],
            markers: vec![LabelMarkers { col: 1, radius: 4.0 }],
            grid_x: vec![100.0],
            grid_y: vec![],
            busy: vec![],
            labels: vec![spec("a")],
            moving: false,
            strip: LabelStrip::Off {},
        }
    }

    fn ask(request: LabelRequest) -> SyncReply {
        let columns = vec![vec![0.0, 0.0, 200.0, 100.0, f64::NAN, f64::NAN], vec![200.0, 100.0]];
        let meta = SyncRequest::PlaceLabels { request: Box::new(request) };
        sync(&Envelope { meta, columns, blobs: Vec::new() })
    }

    #[test]
    fn a_label_comes_back_by_its_name() {
        let SyncReply::PlaceLabels { placement } = ask(request()) else { panic!() };
        assert_eq!(placement.placed[0].id, "a");
        assert!(placement.missed.is_empty() && placement.strip.is_none());
        let far = LabelSpec { at: FieldPoint { x: -1.0, y: 0.0 }, ..spec("b") };
        let SyncReply::PlaceLabels { placement } =
            ask(LabelRequest { labels: vec![far], ..request() })
        else {
            panic!()
        };
        assert_eq!(placement.missed[0].reason, LabelReason::Outside);
    }

    /// Негодный запрос — отказ: одинаковые имена, NaN, чужой столбец, пустой
    /// текст, приоритет вне правил.
    #[test]
    fn a_broken_request_is_refused() {
        let good = request();
        let label = |change: fn(&mut LabelSpec)| {
            let mut own = spec("a");
            change(&mut own);
            LabelRequest { labels: vec![own], ..request() }
        };
        let bad = [
            LabelRequest { labels: vec![spec("a"), spec("a")], ..good.clone() },
            LabelRequest { width: f64::NAN, ..good.clone() },
            LabelRequest { height: 0.0, ..good.clone() },
            LabelRequest { grid_y: vec![f64::INFINITY], ..good.clone() },
            LabelRequest { gaps: LabelGaps { edge: -1.0, ..good.gaps }, ..good.clone() },
            LabelRequest { strip: LabelStrip::Fixed { height: f64::NAN }, ..good.clone() },
            LabelRequest {
                lines: vec![LabelLine { col: 7, kind: LabelLineKind::Guide }],
                ..good.clone()
            },
            label(|l| l.priority = 0),
            label(|l| l.priority = 5),
            label(|l| l.at.x = f64::NAN),
            label(|l| l.text.clear()),
        ];
        for (i, one) in bad.into_iter().enumerate() {
            assert!(matches!(ask(one), SyncReply::Refused { .. }), "{i}");
        }
        assert!(matches!(ask(good), SyncReply::PlaceLabels { .. }));
    }
}
