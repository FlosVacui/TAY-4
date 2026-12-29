//! Рисунок диаграммы для отчёта: чёрно-белый, 3.4, раздел 10. Числа вида — из
//! группы `print` токенов, их сверяет тест.
//!
//! Геометрия поля приходит готовой, та же, что у окна: ломаные после
//! прореживания, маркеры, деления, места подписей. Здесь — только лист вокруг
//! поля, стиль линий и порядок. Размеры на входе — логические точки, 96 на
//! дюйм: кегль 9 pt — это 12 точек, и отступы подписей те же, что на экране.

use tay4_core::cancel::Cancel;

use crate::font::{Font, Part, Style};
use crate::ink::{Gray, Item, Pen, Sheet, Step};
use crate::shape::{Point, Rect};
use crate::{pdf, png, raster, svg};

/// Миллиметров в логической точке.
const MM: f64 = 25.4 / 96.0;
/// Точек PNG в миллиметре: 300 на дюйм.
const DENSITY: f64 = 300.0 / 25.4;

/// Меньше этой ширины кегли уменьшаются, мм.
const LEAST_WIDTH: f64 = 60.0;
/// Меньше этой рисунка нет, мм.
const REFUSED_WIDTH: f64 = 40.0;
/// Больше этого не бывает лист: PNG занял бы сотни мегабайт.
const MOST: f64 = 500.0;
/// Поле меньше этого ничего не покажет, точек.
const LEAST_FIELD: f64 = 60.0;

/// Кегль чисел и подписей, точек: 9 pt.
const FONT: f64 = 12.0;
/// Наименьший: 8 pt.
const LEAST_FONT: f64 = 8.0 * 96.0 / 72.0;
/// Название оси крупнее чисел: 10 pt к 9 pt.
const NAME: f64 = 10.0 / 9.0;

const INK: Gray = 0;
const GRID: Gray = 0x80;
const PAPER: Gray = 255;

/// Толщины, мм.
const CURRENT: f64 = 0.5;
const HELD: f64 = 0.35;
const AXIS: f64 = 0.35;
const FRAME: f64 = 0.25;
const THIN: f64 = 0.18;
const GUIDE: f64 = 0.25;
const MARKER_LINE: f64 = 0.3;
/// Поперечник маркеров, мм: отметка и метка вдоль кривой.
const MARKER: f64 = 1.8;
const SMALL: f64 = 1.3;
/// Штрих опорных линий, мм. Им же — вторая кривая текущей серии.
const GUIDE_DASH: &[f64] = &[2.0, 1.0];

/// Штрихи серий, мм, и маркеры: 3.4, раздел 4. В середине — штрих второй кривой той
/// же серии: вдвое мельче, чтобы L и φ снимка различались и на поле, и в образце.
const STYLES: [(&[f64], &[f64], Shape); 9] = [
    (&[], GUIDE_DASH, Shape::Circle),
    (&[3.0, 1.5], &[1.5, 0.75], Shape::Square),
    (&[0.6, 1.2], &[0.3, 0.6], Shape::Triangle),
    (&[6.0, 1.5, 0.6, 1.5], &[3.0, 0.75, 0.3, 0.75], Shape::Diamond),
    (&[9.0, 2.0], &[4.5, 1.0], Shape::Cross),
    (&[6.0, 1.5, 0.6, 1.5, 0.6, 1.5], &[3.0, 0.75, 0.3, 0.75, 0.3, 0.75], Shape::Plus),
    (&[10.0, 1.5, 3.0, 1.5], &[5.0, 0.75, 1.5, 0.75], Shape::TriangleDown),
    (&[0.5, 3.0], &[0.25, 1.5], Shape::Star),
    (
        &[12.0, 2.0, 0.6, 2.0, 0.6, 2.0, 0.6, 2.0],
        &[6.0, 1.0, 0.3, 1.0, 0.3, 1.0, 0.3, 1.0],
        Shape::Bowtie,
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Circle,
    Square,
    Triangle,
    TriangleDown,
    Diamond,
    Cross,
    Plus,
    Star,
    Bowtie,
}

/// Стиль кривой.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// Номер стиля: ноль — у текущей серии.
    pub index: usize,
    /// Закреплённая: тоньше.
    pub held: bool,
    /// Вторая кривая той же серии.
    pub second: bool,
}

/// Деление оси: место и подпись; у промежуточного подпись пуста.
pub type Tick = (f64, String);

/// Кривая поля.
#[derive(Clone, Copy, Debug)]
pub struct Curve<'a> {
    /// Стиль.
    pub look: Look,
    /// Фон: один из сотен вариантов перебора.
    pub quiet: bool,
    /// x₀, y₀, x₁, y₁…; нечисловая точка — разрыв.
    pub line: &'a [f64],
    /// Места маркеров.
    pub markers: &'a [f64],
}

/// Вид опорной линии.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuideLook {
    /// Критическая точка.
    Critical,
    /// Штриховая: окружность, уровень, вертикаль.
    Dashed,
    /// Дуга запаса по фазе.
    Arc,
    /// Полоса вокруг установившегося значения.
    Band,
    /// Ось через ноль, −180° у фазы.
    Axis,
    /// Выноска подписи.
    Leader,
}

/// Опорная линия.
#[derive(Clone, Copy, Debug)]
pub struct Guide<'a> {
    /// Вид.
    pub look: GuideLook,
    /// Ломаная.
    pub line: &'a [f64],
    /// Замкнута.
    pub closed: bool,
}

/// Вид отметки.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkLook {
    /// Заданная частота: маркер серии.
    Series,
    /// Полюс.
    Cross,
    /// Корень: мелкий залитый круг.
    Dot,
    /// Нуль, срез, экстремум: круг.
    Ring,
    /// Переход через границу, устойчивое автоколебание: залитый круг.
    Disk,
}

/// Отметка.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    /// Вид.
    pub look: MarkLook,
    /// Номер стиля серии.
    pub index: usize,
    /// Место.
    pub at: Point,
}

/// Образец в легенде: линия с маркером или знак отметки.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    /// Стиль кривой.
    pub look: Look,
    /// Есть ли у кривой линия: узлы и полюсы — только точки.
    pub line: bool,
    /// Точки кривой нарисованы отметками этого вида.
    pub mark: Option<MarkLook>,
}

/// Строка легенды.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Какой кривой: номер в легенде запроса.
    pub item: usize,
    /// Первая строка подписи: перед ней образец линии.
    pub first: bool,
    /// Начало текста на линии шрифта, от угла листа.
    pub at: Point,
    /// Текст.
    pub text: Vec<Part>,
}

/// Лист: где поле и легенда. Логические точки от левого верхнего угла листа.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// Кегль чисел и подписей.
    pub font: f64,
    /// Поле.
    pub field: Rect,
    /// Легенда под полем.
    pub legend: Vec<Row>,
}

/// Размеры не годятся: лист мал, велик или легенда не оставила места полю.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrongSize;

/// Формат файла.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// SVG.
    Svg,
    /// PDF.
    Pdf,
    /// PNG.
    Png,
}

/// Готовое поле и всё, что вокруг.
#[derive(Clone, Debug)]
pub struct Picture<'a> {
    /// Ширина листа, мм.
    pub width: f64,
    /// Высота листа, мм.
    pub height: f64,
    /// Место поля и легенды.
    pub layout: &'a Layout,
    /// Рисовать сетку.
    pub grid: bool,
    /// Деления x.
    pub x_ticks: Vec<Tick>,
    /// Деления каждой оси y: слева и справа.
    pub y_ticks: Vec<Vec<Tick>>,
    /// Названия осей: x, y и вторая y.
    pub names: Vec<Vec<Part>>,
    /// Кривые: первая — верхняя.
    pub curves: Vec<Curve<'a>>,
    /// Опорные линии.
    pub guides: Vec<Guide<'a>>,
    /// Отметки.
    pub marks: Vec<Spot>,
    /// Подписи поля: начало строки и текст.
    pub labels: Vec<(Point, Vec<Part>)>,
    /// Образцы легенды.
    pub legend: Vec<Sample>,
}

fn plain(text: &str) -> Vec<Part> {
    vec![Part { text: text.to_owned(), style: Style::Normal }]
}

/// Отступы листа, точек.
const EDGE: f64 = 2.0;
/// От поля до чисел.
const TICK: f64 = 6.0;
/// Образец линии в легенде: 10 мм.
const SAMPLE: f64 = 10.0 / MM;
/// От образца до текста и между столбцами легенды.
const GAP: f64 = 6.0;
const COLUMN: f64 = 18.0;
/// Высота строки легенды, в кеглях.
const ROW: f64 = 1.5;
/// Наименьшее место слева и справа: у крайних чисел оси x половина — за полем.
const SIDE: f64 = 18.0;

/// Разбить подпись по словам на строки не шире `width`.
fn wrapped(text: &[Part], font: &Font, width: f64) -> Vec<Vec<Part>> {
    let mut lines: Vec<Vec<Part>> = vec![Vec::new()];
    // Слово — до пробела включительно; индекс от своего слова не отрывается
    let mut word: Vec<Part> = Vec::new();
    let mut put = |word: &mut Vec<Part>| {
        let Some(line) = lines.last_mut() else { return };
        let whole = [&line[..], word].concat();
        if !line.is_empty() && font.measure(&whole).width > width {
            lines.push(std::mem::take(word));
        } else {
            *line = whole;
            word.clear();
        }
    };
    for part in text {
        for piece in part.text.split_inclusive(' ') {
            word.push(Part { text: piece.to_owned(), style: part.style });
            if piece.ends_with(' ') {
                put(&mut word);
            }
        }
    }
    put(&mut word);
    lines
}

/// Разметить лист: место под числа — по самым длинным подписям осей y, под
/// легенду — по её текстам. Размеры — мм.
///
/// # Errors
/// [`WrongSize`] — рисунок с такими размерами не построить (FR-OUT-009).
pub fn layout(
    width: f64,
    height: f64,
    y_labels: &[Vec<String>],
    legend: &[Vec<Part>],
) -> Result<Layout, WrongSize> {
    if !(REFUSED_WIDTH..=MOST).contains(&width) || !(0.0..=MOST).contains(&height) {
        return Err(WrongSize);
    }
    let size = (FONT * width / LEAST_WIDTH).clamp(LEAST_FONT, FONT);
    let font = Font::of(size);
    let (width, height) = (width / MM, height / MM);
    let widest = |axis: usize| {
        let labels = y_labels.get(axis).map_or(&[][..], Vec::as_slice);
        labels.iter().map(|text| font.measure(&plain(text)).width).fold(0.0, f64::max)
    };
    let left = (EDGE + widest(0) + TICK).max(SIDE);
    let right = (EDGE + widest(1) + TICK).max(SIDE);
    let top = EDGE + 1.6 * size;
    let bottom = TICK + 2.4 * size + EDGE;

    // Столбцы легенды — одной ширины: образцы стоят друг под другом
    let room = width - 2.0 * SIDE;
    let texts = room - SAMPLE - GAP;
    let lines: Vec<_> = legend.iter().map(|text| wrapped(text, &font, texts)).collect();
    let longest =
        lines.iter().flatten().map(|line| font.measure(line).width).fold(0.0, f64::max).min(texts);
    let step = SAMPLE + GAP + longest + COLUMN;
    let columns = (((room + COLUMN) / step) as usize).clamp(1, legend.len().max(1));
    let mut rows = Vec::new();
    let mut y = 0.0;
    for (n, part) in lines.chunks(columns).enumerate() {
        for (i, item) in part.iter().enumerate() {
            for (k, text) in item.iter().enumerate() {
                let x = SIDE + step * i as f64 + SAMPLE + GAP;
                let at = Point { x, y: y + ROW * size * (k as f64 + 0.75) };
                rows.push(Row { item: n * columns + i, first: k == 0, at, text: text.clone() });
            }
        }
        y += ROW * size * part.iter().map(Vec::len).max().unwrap_or(0) as f64;
    }
    let field =
        Rect { x: left, y: top, width: width - left - right, height: height - top - bottom - y };
    if field.width < LEAST_FIELD || field.height < LEAST_FIELD {
        return Err(WrongSize);
    }
    for row in &mut rows {
        row.at.y += height - EDGE - y;
    }
    Ok(Layout { font: size, field, legend: rows })
}

/// Окружность радиуса `r`: восемь дуг.
fn circle(p: Point, r: f64, out: &mut Vec<Step>) {
    // tg 22,5°
    const K: f64 = std::f64::consts::SQRT_2 - 1.0;
    const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
    let at = |x: f64, y: f64| Point { x: p.x + x * r, y: p.y + y * r };
    out.push(Step::Move(at(1.0, 0.0)));
    let mut turn = (1.0, 0.0);
    for _ in 0..4 {
        let (c, s) = turn;
        // Направления 22,5°, 45°, 67,5° и 90° от начала четверти
        let to = |x: f64, y: f64| at(c * x - s * y, s * x + c * y);
        out.push(Step::Quad(to(1.0, K), to(D, D)));
        out.push(Step::Quad(to(K, 1.0), to(0.0, 1.0)));
        turn = (-s, c);
    }
    out.push(Step::Close);
}

/// Вершины звезды: лучи 1,25 и 0,5 радиуса через 36°.
const STAR: [(f64, f64); 10] = [
    (0.0, -1.25),
    (0.293_892_626_146_236_6, -0.404_508_497_187_473_7),
    (1.188_820_645_368_942, -0.386_271_242_968_684_3),
    (0.475_528_258_147_576_8, 0.154_508_497_187_473_7),
    (0.734_731_565_365_591_4, 1.011_271_242_968_684_3),
    (0.0, 0.5),
    (-0.734_731_565_365_591_4, 1.011_271_242_968_684_3),
    (-0.475_528_258_147_576_8, 0.154_508_497_187_473_7),
    (-1.188_820_645_368_942, -0.386_271_242_968_684_3),
    (-0.293_892_626_146_236_6, -0.404_508_497_187_473_7),
];

/// Маркер: доли радиуса — те же, что у окна.
fn marker(shape: Shape, p: Point, r: f64, out: &mut Vec<Step>) {
    let at = |(x, y): (f64, f64)| Point { x: p.x + x * r, y: p.y + y * r };
    let mut stroke = |a, b| out.extend([Step::Move(at(a)), Step::Line(at(b))]);
    let corners: &[(f64, f64)] = match shape {
        Shape::Circle => return circle(p, r, out),
        Shape::Cross => {
            stroke((-0.8, -0.8), (0.8, 0.8));
            return stroke((-0.8, 0.8), (0.8, -0.8));
        }
        Shape::Plus => {
            stroke((-1.1, 0.0), (1.1, 0.0));
            return stroke((0.0, -1.1), (0.0, 1.1));
        }
        Shape::Square => &[(-0.85, -0.85), (0.85, -0.85), (0.85, 0.85), (-0.85, 0.85)],
        Shape::Triangle => &[(0.0, -1.1), (1.0, 0.75), (-1.0, 0.75)],
        Shape::TriangleDown => &[(0.0, 1.1), (1.0, -0.75), (-1.0, -0.75)],
        Shape::Diamond => &[(0.0, -1.2), (1.05, 0.0), (0.0, 1.2), (-1.05, 0.0)],
        Shape::Bowtie => &[(-1.0, -0.9), (1.0, 0.9), (1.0, -0.9), (-1.0, 0.9)],
        Shape::Star => &STAR,
    };
    for (i, corner) in corners.iter().enumerate() {
        out.push(if i == 0 { Step::Move(at(*corner)) } else { Step::Line(at(*corner)) });
    }
    out.push(Step::Close);
}

const fn solid(width: f64, gray: Gray) -> Pen {
    Pen { width, dash: &[], gray }
}

/// Перо кривой.
fn pen(look: Look) -> Pen {
    let (main, second, _) = STYLES[look.index % STYLES.len()];
    let dash = if look.second { second } else { main };
    Pen { width: if look.held { HELD } else { CURRENT }, dash, gray: INK }
}

struct Canvas<'a> {
    picture: &'a Picture<'a>,
    items: Vec<Item>,
}

impl Canvas<'_> {
    /// Точка листа в мм.
    fn on_sheet(p: Point) -> Point {
        Point { x: p.x * MM, y: p.y * MM }
    }

    /// Точка поля — на листе, мм.
    fn on_field(&self, x: f64, y: f64) -> Point {
        let field = &self.picture.layout.field;
        Self::on_sheet(Point { x: field.x + x, y: field.y + y })
    }

    fn push(
        &mut self,
        class: &'static str,
        steps: Vec<Step>,
        fill: Option<Gray>,
        pen: Option<Pen>,
        clip: bool,
    ) {
        if !steps.is_empty() {
            self.items.push(Item { class, text: String::new(), steps, fill, pen, clip });
        }
    }

    /// Текст: `at` — начало на линии шрифта, точки листа.
    fn text(&mut self, class: &'static str, text: &[Part], at: Point, size: f64) {
        let mut steps = Vec::new();
        Font::of(size * MM).outline(text, Self::on_sheet(at), &mut steps);
        let words = text.iter().map(|part| part.text.as_str()).collect();
        self.items.push(Item {
            class,
            text: words,
            steps,
            fill: Some(INK),
            pen: None,
            clip: false,
        });
    }

    fn line(&self, points: &[f64], closed: bool) -> Vec<Step> {
        let mut steps = Vec::with_capacity(points.len() / 2);
        let mut open = false;
        for pair in points.as_chunks::<2>().0 {
            if !(pair[0].is_finite() && pair[1].is_finite()) {
                open = false;
                continue;
            }
            let p = self.on_field(pair[0], pair[1]);
            steps.push(if open { Step::Line(p) } else { Step::Move(p) });
            open = true;
        }
        if closed && open {
            steps.push(Step::Close);
        }
        steps
    }

    fn grid(&mut self) {
        let Rect { width, height, .. } = self.picture.layout.field;
        let rows = self.picture.y_ticks.first().map_or(&[][..], Vec::as_slice);
        let x =
            self.picture.x_ticks.iter().flat_map(|(at, _)| [*at, 0.0, *at, height, f64::NAN, 0.0]);
        let y = rows.iter().flat_map(|(at, _)| [0.0, *at, width, *at, f64::NAN, 0.0]);
        let steps = self.line(&x.chain(y).collect::<Vec<_>>(), false);
        self.push("grid", steps, None, Some(solid(THIN, GRID)), true);
    }

    /// Под подписью сетки и опорных линий нет, иначе они перечёркивают буквы.
    /// Кривых подложка не закрывает: она под ними.
    fn pads(&mut self) {
        let font = Font::of(self.picture.layout.font);
        let mut steps = Vec::new();
        for (at, text) in &self.picture.labels {
            let size = font.measure(text);
            let (left, right) = (at.x - 2.0, at.x + size.width + 2.0);
            let (top, bottom) = (at.y - size.above - 1.0, at.y + size.below + 1.0);
            steps.extend(self.line(&[left, top, right, top, right, bottom, left, bottom], true));
        }
        self.push("pad", steps, Some(PAPER), None, true);
    }

    /// Опорные линии или выноски: выноски — поверх подложек.
    fn guides(&mut self, leaders: bool) {
        let picture = self.picture;
        let own = |guide: &&Guide<'_>| (guide.look == GuideLook::Leader) == leaders;
        for Guide { look, line, closed } in picture.guides.iter().filter(own) {
            let steps = self.line(line, *closed);
            let (class, pen) = match look {
                GuideLook::Critical => continue,
                // Края полосы: заливка спорила бы с сеткой
                GuideLook::Dashed | GuideLook::Band => {
                    ("guide", Pen { width: GUIDE, dash: GUIDE_DASH, gray: INK })
                }
                // Тоньше кривой: иначе её примут за продолжение
                GuideLook::Arc => ("guide", solid(AXIS, INK)),
                GuideLook::Axis => ("axis", solid(AXIS, INK)),
                GuideLook::Leader => ("leader", solid(THIN, INK)),
            };
            self.push(class, steps, None, Some(pen), true);
        }
    }

    fn spots(&self, shape: Shape, points: &[f64], size: f64) -> Vec<Step> {
        let mut steps = Vec::new();
        for pair in points.as_chunks::<2>().0 {
            marker(shape, self.on_field(pair[0], pair[1]), size / 2.0, &mut steps);
        }
        steps
    }

    fn curves(&mut self) {
        let picture = self.picture;
        // Первая — поверх остальных
        for Curve { look, quiet, line, markers } in picture.curves.iter().rev() {
            let steps = self.line(line, false);
            let ink = if *quiet { solid(THIN, GRID) } else { pen(*look) };
            self.push("curve", steps, None, Some(ink), true);
            let (fill, shape) = (filled(look.index), STYLES[look.index % STYLES.len()].2);
            if !quiet {
                let steps = self.spots(shape, markers, SMALL);
                self.push("marker", steps, Some(fill), Some(solid(MARKER_LINE, INK)), true);
            }
        }
    }

    fn marks(&mut self) {
        let picture = self.picture;
        for Spot { look, index, at } in &picture.marks {
            let (shape, fill, size) = sign(*look, *index);
            let steps = self.spots(shape, &[at.x, at.y], size);
            self.push("mark", steps, Some(fill), Some(solid(MARKER_LINE, INK)), true);
        }
        // Критическая точка — поверх всего: закрывать её нельзя
        for guide in picture.guides.iter().filter(|g| g.look == GuideLook::Critical) {
            let steps = self.spots(Shape::Circle, guide.line, MARKER);
            self.push("critical", steps, Some(INK), None, true);
        }
    }

    /// Числа у делений и названия осей.
    fn scales(&mut self) {
        let picture = self.picture;
        let Layout { font: size, field, .. } = *picture.layout;
        let (own, sheet) = (Font::of(size), picture.width / MM);
        let base = field.bottom() + TICK + 0.8 * size;
        // Числа, которые налезли бы на соседа слева, пропускаются
        let mut free = f64::NEG_INFINITY;
        for (at, label) in &picture.x_ticks {
            let text = plain(label);
            let width = own.measure(&text).width;
            let x = (field.x + at - width / 2.0).clamp(EDGE, (sheet - EDGE - width).max(EDGE));
            if label.is_empty() || x < free {
                continue;
            }
            free = x + width + 0.4 * size;
            self.text("tick", &text, Point { x, y: base }, size);
        }
        for (axis, ticks) in picture.y_ticks.iter().enumerate() {
            for (at, label) in ticks.iter().filter(|(_, label)| !label.is_empty()) {
                let text = plain(label);
                let width = own.measure(&text).width;
                let x = if axis == 0 { field.x - TICK - width } else { field.right() + TICK };
                self.text("tick", &text, Point { x, y: field.y + at + 0.36 * size }, size);
            }
        }
        let big = NAME * size;
        let above = field.y - 0.5 * size;
        for (i, name) in picture.names.iter().enumerate() {
            let width = Font::of(big).measure(name).width;
            let end = field.right() - width;
            let at = match i {
                0 => Point { x: end, y: base + 1.3 * size },
                1 => Point { x: field.x, y: above },
                _ => Point { x: end, y: above },
            };
            self.text("name", name, at, big);
        }
    }

    fn legend(&mut self) {
        let picture = self.picture;
        let size = picture.layout.font;
        for Row { item, first, at, text } in &picture.layout.legend {
            if let (true, Some(Sample { look, line, mark })) = (first, picture.legend.get(*item)) {
                let y = at.y - 0.3 * size;
                let from = Self::on_sheet(Point { x: at.x - GAP - SAMPLE, y });
                let to = Self::on_sheet(Point { x: at.x - GAP, y });
                if *line {
                    let steps = vec![Step::Move(from), Step::Line(to)];
                    self.push("sample", steps, None, Some(pen(*look)), false);
                }
                let own = (STYLES[look.index % STYLES.len()].2, filled(look.index), SMALL);
                let (shape, fill, size) = mark.map_or(own, |mark| sign(mark, look.index));
                let mut steps = Vec::new();
                let middle = Point { x: (from.x + to.x) / 2.0, y: from.y };
                marker(shape, middle, size / 2.0, &mut steps);
                self.push("sample", steps, Some(fill), Some(solid(MARKER_LINE, INK)), false);
            }
            self.text("legend", text, *at, size);
        }
    }
}

/// Чем рисуется отметка: форма, заливка и поперечник.
const fn sign(look: MarkLook, index: usize) -> (Shape, Gray, f64) {
    match look {
        MarkLook::Series => (STYLES[index % STYLES.len()].2, filled(index), MARKER),
        MarkLook::Cross => (Shape::Cross, PAPER, 1.3 * MARKER),
        MarkLook::Dot => (Shape::Circle, INK, 0.6 * MARKER),
        MarkLook::Ring => (Shape::Circle, PAPER, MARKER),
        MarkLook::Disk => (Shape::Circle, INK, MARKER),
    }
}

/// У текущей серии маркеры залиты, у остальных внутри бумага.
const fn filled(index: usize) -> Gray {
    if index == 0 { INK } else { PAPER }
}

impl Picture<'_> {
    fn sheet(&self) -> Sheet {
        let mut canvas = Canvas { picture: self, items: Vec::new() };
        if self.grid {
            canvas.grid();
        }
        canvas.guides(false);
        canvas.pads();
        canvas.guides(true);
        canvas.curves();
        canvas.marks();
        let Rect { width, height, .. } = self.layout.field;
        let frame = canvas.line(&[0.0, 0.0, width, 0.0, width, height, 0.0, height], true);
        canvas.push("frame", frame, None, Some(solid(FRAME, INK)), false);
        for (at, text) in &self.labels {
            let field = &self.layout.field;
            let at = Point { x: field.x + at.x, y: field.y + at.y };
            canvas.text("label", text, at, self.layout.font);
        }
        canvas.scales();
        canvas.legend();
        let f = &self.layout.field;
        let field = Rect { x: f.x * MM, y: f.y * MM, width: width * MM, height: height * MM };
        Sheet { width: self.width, height: self.height, field, items: canvas.items }
    }

    /// Файлы рисунка в порядке `formats`. `None` — отменено.
    #[must_use]
    pub fn files(&self, formats: &[Format], cancel: &dyn Cancel) -> Option<Vec<Vec<u8>>> {
        let sheet = self.sheet();
        let mut out = Vec::new();
        for format in formats {
            if cancel.is_cancelled() {
                return None;
            }
            out.push(match format {
                Format::Svg => svg::write(&sheet),
                Format::Pdf => pdf::write(&sheet),
                Format::Png => png::write(&raster::draw(&sheet, DENSITY, cancel)?, DENSITY),
            });
        }
        Some(out)
    }
}
