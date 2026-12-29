//! Места подписей на поле диаграммы: одни для окна и файла.
//!
//! Правила — `docs/design/mockups/3.5-a/labels.md`, «Геометрия» и ответы на семь
//! вопросов. Подписи ставятся по очереди: приоритет, активный курсор, выбранная
//! серия, порядок серии, порядок точки, идентификатор. Поэтому второстепенная
//! подпись никогда не занимает место обязательной, а порядок на входе ничего не
//! меняет.
//!
//! 1. Не место: за рамкой, на тексте, маркере или выноске.
//! 2. Восемь мест вплотную к отметке. Среди тех, где подложка не закрывает линий
//!    данных, — где меньше осей, затем сетки, затем первое по порядку.
//! 3. Таких нет — место с выноской, тоже не на линиях данных. Лучше та выноска, что
//!    их не пересекает; затем короче, без излома, меньше осей, затем сетки.
//! 4. Нет и такого — обязательной подписи остаётся полоса пояснений. Где полосы нет,
//!    запреты снимаются по одному: выноска вкось и рядом с отметками, место вплотную
//!    поверх линии, то же с выноской. Потерять подпись хуже. Второстепенная не
//!    входит.
//!
//! Поставленную подпись следующая не двигает.
//!
//! Одно событие у нескольких серий подписывается один раз: у первой по порядку,
//! где нашлось место.

use std::cmp::Reverse;
use std::collections::HashSet;

use crate::font::{Font, Part, Size, Style};
use crate::scene::{Clear, Crossed, Line, Marker, Scene};
use crate::shape::{Point, Rect, Segment};

/// Сторона, свободная у экстремума: над максимумом, под минимумом.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Сверху.
    Above,
    /// Снизу.
    Below,
}

/// Подпись, которой нужно место.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    /// Имя для ответа; у каждой подписи своё.
    pub id: String,
    /// 1 — критическое место, 2 — выбор пользователя, 3 — сравнение, 4 — прочее.
    /// Подписи 1 и 2 обязательны.
    pub priority: u8,
    /// Относится к активному курсору.
    pub active: bool,
    /// Принадлежит выбранной серии.
    pub selected: bool,
    /// Номер серии в легенде.
    pub series: u32,
    /// Номер точки вдоль серии.
    pub point: u32,
    /// Общее имя подписей об одном и том же: частота сетки у каждой серии. Из
    /// них на поле встаёт одна.
    pub event: Option<String>,
    /// Что подписано.
    pub at: Point,
    /// Радиус своей отметки; отметки нет — 0.
    pub radius: f64,
    /// С какой стороны свободно.
    pub free: Option<Side>,
    /// Готовый текст.
    pub text: Vec<Part>,
}

/// Отступы, логические точки (`labels.md`, «Геометрия»).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gaps {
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

/// Полоса нумерованных пояснений под полем.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Strip {
    /// Показать её негде.
    Off,
    /// Включить, если обязательная подпись не вошла. Высота — в ответе. Места
    /// посчитаны для поля прежней высоты: они верны, если на высоту полосы
    /// растёт лист. Если общая высота неизменна, взять отсюда только высоту,
    /// уменьшить поле и расставить заново с `Fixed`: кто-то может не войти.
    Auto,
    /// Уже включена, поле уменьшено; больше этой высоты она не станет.
    Fixed {
        /// Высота.
        height: f64,
    },
}

/// Что расставить.
#[derive(Clone, Debug)]
pub struct Request<'a> {
    /// Ширина поля.
    pub width: f64,
    /// Высота поля.
    pub height: f64,
    /// Кегль.
    pub font: Font,
    /// Отступы.
    pub gaps: Gaps,
    /// Прорежённые ломаные.
    pub lines: &'a [Line<'a>],
    /// Все нарисованные отметки, со своими у подписей.
    pub markers: &'a [Marker],
    /// Вертикали сетки.
    pub grid_x: &'a [f64],
    /// Горизонтали сетки.
    pub grid_y: &'a [f64],
    /// Занятые места: шкалы, предупреждения, область пользователя.
    pub busy: &'a [Rect],
    /// Подписи.
    pub labels: &'a [Label],
    /// Идёт жест: только приоритеты 1 и 2 и только вплотную.
    pub moving: bool,
    /// Полоса пояснений.
    pub strip: Strip,
}

/// Место подписи.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// Чья.
    pub id: String,
    /// Начало строки на линии шрифта.
    pub at: Point,
    /// Подложка.
    pub rect: Rect,
    /// Выноска: от отметки к подписи, две или три точки. Пусто — не нужна.
    pub leader: Vec<Point>,
    /// Вместо текста стоит этот номер, текст — в полосе пояснений.
    pub number: Option<u32>,
}

/// Почему подпись не вошла.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Подписанная точка за краем поля.
    Outside,
    /// Места будут после жеста.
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missed {
    /// Чья.
    pub id: String,
    /// Почему.
    pub reason: Reason,
    /// Без неё рисунок неполон: приоритет 1 или 2.
    pub required: bool,
}

/// Строка полосы пояснений: номер и текст подписи. Отсчёт — от того же угла поля.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Чья.
    pub id: String,
    /// Номер.
    pub number: u32,
    /// Начало номера на линии шрифта.
    pub number_at: Point,
    /// Начало текста.
    pub at: Point,
}

/// Полоса пояснений. Лежит под полем, вплотную.
#[derive(Clone, Debug, PartialEq)]
pub struct StripPlace {
    /// Высота.
    pub height: f64,
    /// Записи по номерам.
    pub entries: Vec<Entry>,
}

/// Расстановка. Подписи — в том порядке, в каком получали место.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    /// Вошли.
    pub placed: Vec<Placed>,
    /// Не вошли. Вместе с `placed` здесь каждая подпись запроса.
    pub missed: Vec<Missed>,
    /// Полоса пояснений, если включена.
    pub strip: Option<StripPlace>,
}

/// Меньше этой высоты полоса пояснений поле не оставляет.
const LEAST_FIELD: f64 = 200.0;
/// Высота строки полосы, в кеглях.
const ROW: f64 = 1.5;
/// Шаг длины выноски.
const STEP: f64 = 16.0;
/// Ближе этого выноска идёт вдоль линии.
const ALONG: f64 = 3.0;
/// Ближе этого к чужой отметке выноска линию не пересекает.
const NODE: f64 = 12.0;
/// Косинус и синус 45° и 22,5°.
const DIAGONAL: f64 = std::f64::consts::FRAC_1_SQRT_2;
const WIDE: f64 = 0.923_879_532_511_286_7;
const NARROW: f64 = 0.382_683_432_365_089_8;
/// Косинусы и синусы промежуточных направлений: 11,25° и 33,75°.
const C1: f64 = 0.980_785_280_403_230_4;
const S1: f64 = 0.195_090_322_016_128_25;
const C3: f64 = 0.831_469_612_302_545_2;
const S3: f64 = 0.555_570_233_019_602_2;

/// Направления вплотную: доля отступа и доля своего размера от якоря.
const CLOSE: [([f64; 2], [f64; 2]); 8] = [
    ([DIAGONAL, -DIAGONAL], [0.0, -1.0]),
    ([-DIAGONAL, -DIAGONAL], [-1.0, -1.0]),
    ([DIAGONAL, DIAGONAL], [0.0, 0.0]),
    ([-DIAGONAL, DIAGONAL], [-1.0, 0.0]),
    ([1.0, 0.0], [0.0, -0.5]),
    ([-1.0, 0.0], [-1.0, -0.5]),
    ([0.0, -1.0], [-0.5, -1.0]),
    ([0.0, 1.0], [-0.5, 0.0]),
];

/// Направления выноски: куда идёт первое плечо и вправо ли текст. Первые два —
/// без излома; дальше порядок тот же: справа сверху, слева сверху, справа
/// снизу, слева снизу, по бокам, по вертикали.
const LEADERS: [([f64; 2], bool); 18] = [
    ([1.0, 0.0], true),
    ([-1.0, 0.0], false),
    ([DIAGONAL, -DIAGONAL], true),
    ([-DIAGONAL, -DIAGONAL], false),
    ([DIAGONAL, DIAGONAL], true),
    ([-DIAGONAL, DIAGONAL], false),
    ([WIDE, -NARROW], true),
    ([-WIDE, -NARROW], false),
    ([WIDE, NARROW], true),
    ([-WIDE, NARROW], false),
    ([NARROW, -WIDE], true),
    ([-NARROW, -WIDE], false),
    ([NARROW, WIDE], true),
    ([-NARROW, WIDE], false),
    ([0.0, -1.0], true),
    ([0.0, -1.0], false),
    ([0.0, 1.0], true),
    ([0.0, 1.0], false),
];
/// Сколько из них без излома.
const STRAIGHT: usize = 2;
/// Направления между ними: когда иначе места нет.
const BETWEEN: [([f64; 2], bool); 16] = [
    ([C1, -S1], true),
    ([-C1, -S1], false),
    ([C1, S1], true),
    ([-C1, S1], false),
    ([C3, -S3], true),
    ([-C3, -S3], false),
    ([C3, S3], true),
    ([-C3, S3], false),
    ([S3, -C3], true),
    ([-S3, -C3], false),
    ([S3, C3], true),
    ([-S3, C3], false),
    ([S1, -C1], true),
    ([-S1, -C1], false),
    ([S1, C1], true),
    ([-S1, C1], false),
];

/// Порядок направлений: у экстремума сначала те, что на свободной стороне.
fn turned<T: Copy>(list: &[T], up: impl Fn(&T) -> f64, free: Option<Side>) -> Vec<T> {
    let mut list = list.to_vec();
    // Сортировка устойчивая: внутри стороны порядок прежний
    list.sort_by_key(|one| {
        let up = match free {
            None => 0.0,
            Some(Side::Above) => up(one),
            Some(Side::Below) => -up(one),
        };
        // свободная сторона, бока, занятая
        u8::from(up >= 0.0) + u8::from(up > 0.0)
    });
    list
}

/// Как искать место с выноской.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Search {
    /// 16 направлений, длина через 16.
    Quick,
    /// Вдвое чаще: и направления, и длины.
    Fine,
    /// То же, и выноска пересекает линии как придётся.
    Loose,
    /// То же, и подложка может закрыть линию данных.
    Over,
}

/// Найденное место.
struct Spot {
    rect: Rect,
    leader: Vec<Point>,
}

/// Поле с уже поставленными подписями.
struct Board<'a> {
    request: &'a Request<'a>,
    scene: Scene,
    frame: Rect,
    texts: Vec<Rect>,
    leaders: Vec<Segment>,
    /// Какие события уже подписаны.
    events: HashSet<&'a str>,
}

impl<'a> Board<'a> {
    fn new(request: &'a Request<'a>) -> Self {
        let field = Rect { x: 0.0, y: 0.0, width: request.width, height: request.height };
        let clear = Clear { data: request.gaps.data, along: ALONG, node: NODE };
        let grid = (request.grid_x, request.grid_y);
        Self {
            request,
            scene: Scene::new(field, request.lines, request.markers, grid, clear),
            frame: field.grow(-request.gaps.edge),
            texts: request.busy.to_vec(),
            leaders: Vec::new(),
            events: HashSet::new(),
        }
    }

    /// Убрать подписи: линии и маркеры остаются разложенными.
    fn clear(&mut self) {
        self.texts.truncate(self.request.busy.len());
        self.leaders.clear();
        self.events.clear();
    }

    /// Подписано ли событие этой подписи.
    fn named(&self, label: &Label) -> bool {
        label.event.as_deref().is_some_and(|e| self.events.contains(e))
    }

    /// Можно ли здесь стоять: рамка, текст, маркеры, чужие выноски.
    fn free(&mut self, rect: &Rect, own: Point) -> bool {
        let gaps = &self.request.gaps;
        let (wide, near) = (rect.grow(gaps.text), rect.grow(gaps.data));
        rect.inside(&self.frame)
            && !self.texts.iter().any(|t| wide.overlaps(t))
            && !self.leaders.iter().any(|l| near.cut_by(l))
            && !self.scene.hides(rect, own)
    }

    /// Лучшее место вплотную к отметке.
    fn close(&mut self, label: &Label, size: (f64, f64)) -> Option<(Crossed, Spot)> {
        let away = label.radius + self.request.gaps.own;
        let mut best: Option<(Crossed, Spot)> = None;
        for ([dx, dy], [sx, sy]) in turned(&CLOSE, |one| one.0[1], label.free) {
            let rect = Rect {
                x: label.at.x + dx * away + sx * size.0,
                y: label.at.y + dy * away + sy * size.1,
                width: size.0,
                height: size.1,
            };
            if !self.free(&rect, label.at) {
                continue;
            }
            let crossed = self.scene.under(&rect);
            if best.as_ref().is_none_or(|(b, _)| crossed < *b) {
                best = Some((crossed, Spot { rect, leader: Vec::new() }));
            }
        }
        best
    }

    /// Лучшее место с выноской.
    fn far(&mut self, label: &Label, size: (f64, f64), search: Search) -> Option<Spot> {
        let gaps = self.request.gaps;
        let from = label.radius + gaps.leader;
        let up = |one: &([f64; 2], bool)| one.0[1];
        let (straight, bent) = LEADERS.split_at(STRAIGHT);
        let straight = turned(straight, up, label.free);
        let (between, unit) =
            if search == Search::Quick { (&[][..], STEP) } else { (&BETWEEN[..], 0.5 * STEP) };
        let bent = turned(&[bent, between].concat(), up, label.free);
        let last = matches!(search, Search::Loose | Search::Over);
        // поле не шире нескольких тысяч точек, приведение точно
        let steps = ((gaps.reach - gaps.shoulder) / unit).clamp(0.0, 1e3) as u32;
        let mut best: Option<(Crossed, Spot)> = None;
        for step in 1..=steps {
            // Короче — раньше; при равной длине сначала без излома
            for (bend, turns) in [(false, &straight[..]), (true, &bent[..])] {
                // Равные по длине и изломам: дальше решают оси, сетка и порядок
                let mut own: Option<(Crossed, Spot)> = None;
                for &([dx, dy], right) in turns {
                    let on = |k: f64| Point { x: label.at.x + dx * k, y: label.at.y + dy * k };
                    let (start, elbow) = (on(from), on(from + unit * f64::from(step)));
                    let side = if right { 1.0 } else { -1.0 };
                    let end = Point { x: elbow.x + side * gaps.shoulder, y: elbow.y };
                    // У края поля подпись сдвинута внутрь: выноска упирается в неё не посередине
                    let lowest = (self.frame.bottom() - size.1).max(self.frame.y);
                    let rect = Rect {
                        x: if right { end.x } else { end.x - size.0 },
                        y: (end.y - 0.5 * size.1).clamp(self.frame.y, lowest),
                        width: size.0,
                        height: size.1,
                    };
                    let met = rect.y + gaps.pad_y <= end.y && end.y <= rect.bottom() - gaps.pad_y;
                    let path = [Segment { a: start, b: elbow }, Segment { a: elbow, b: end }];
                    // Дешёвые проверки — раньше: до линий доходит малая часть мест.
                    // Якорь и подложка на поле — значит, и выноска между ними тоже
                    if !met
                        || !rect.inside(&self.frame)
                        || path.iter().any(|leg| self.blocked(leg))
                        || (search != Search::Over && self.scene.covers(&rect))
                        || !self.free(&rect, label.at)
                    {
                        continue;
                    }
                    let mut crossed = self.scene.under(&rect);
                    let zone = from + gaps.shoulder;
                    let Some(lines) = self.scene.across(&path, label.at, zone, last) else {
                        continue;
                    };
                    crossed.data += lines.data;
                    crossed.axes += lines.axes;
                    crossed.grid += lines.grid;
                    if own.as_ref().is_none_or(|(b, _)| crossed < *b) {
                        let leader = if bend { vec![start, elbow, end] } else { vec![start, end] };
                        own = Some((crossed, Spot { rect, leader }));
                    }
                }
                let Some((crossed, spot)) = own else { continue };
                if crossed.data == 0 {
                    return Some(spot);
                }
                // Длиннее — только если линий меньше
                if best.as_ref().is_none_or(|(b, _)| crossed.data < b.data) {
                    best = Some((crossed, spot));
                }
            }
        }
        best.map(|(_, spot)| spot)
    }

    /// Выноске мешает чужой текст или чужая выноска.
    fn blocked(&self, leg: &Segment) -> bool {
        let gap = self.request.gaps.data;
        self.texts.iter().any(|t| t.grow(gap).cut_by(leg))
            || self.leaders.iter().any(|l| leg.meet(l).is_some())
    }

    /// Поставить подпись размером `size` или сказать, почему нельзя. `last` — другого
    /// способа показать её нет.
    fn put(&mut self, label: &Label, size: (f64, f64), last: bool) -> Result<Spot, Reason> {
        let request = self.request;
        let (Point { x, y }, required) = (label.at, required(label));
        if !((0.0..=request.width).contains(&x) && (0.0..=request.height).contains(&y)) {
            return Err(Reason::Outside);
        }
        if request.moving && !required {
            return Err(Reason::Moving);
        }
        if size.0 > self.frame.width || size.1 > self.frame.height {
            return Err(Reason::TooLong);
        }
        let close = self.close(label, size);
        let clean = close.as_ref().is_some_and(|(crossed, _)| crossed.data == 0);
        let close = close.map(|(_, spot)| spot);
        let found = if clean {
            close
        } else {
            // Частоту сетки подпишет и другая серия: долго её места не ищут
            let kinds: &[Search] = match (request.moving, &label.event) {
                (true, _) => &[],
                (false, None) => &[Search::Quick, Search::Fine],
                (false, Some(_)) => &[Search::Quick],
            };
            let far = kinds.iter().find_map(|kind| self.far(label, size, *kind));
            if far.is_some() || !(required && last) {
                far
            } else if request.moving {
                close
            } else {
                let loose = self.far(label, size, Search::Loose);
                loose.or(close).or_else(|| self.far(label, size, Search::Over))
            }
        };
        let missing = if request.moving { Reason::Moving } else { Reason::NoRoom };
        let spot = found.ok_or(missing)?;
        self.texts.push(spot.rect);
        let legs = spot.leader.windows(2).map(|p| Segment { a: p[0], b: p[1] });
        self.leaders.extend(legs);
        Ok(spot)
    }

    /// Поставить одну: текст или номер в полосе пояснений.
    fn one(&mut self, label: &'a Label, size: Size, number: Option<u32>) -> Result<Placed, Reason> {
        if self.named(label) {
            return Err(Reason::Repeated);
        }
        let gaps = self.request.gaps;
        let wide = size.width + 2.0 * gaps.pad_x;
        let high = size.above + size.below + 2.0 * gaps.pad_y;
        // Номер ставится, когда текст уже ушёл в полосу
        let last = number.is_some() || self.request.moving || self.request.strip == Strip::Off;
        let Spot { rect, leader } = self.put(label, (wide, high), last)?;
        let at = Point { x: rect.x + gaps.pad_x, y: rect.y + gaps.pad_y + size.above };
        self.events.extend(label.event.as_deref());
        Ok(Placed { id: label.id.clone(), at, rect, leader, number })
    }
}

fn required(label: &Label) -> bool {
    label.priority <= 2
}

/// Номер строкой: единственный текст, который пишет ядро.
fn digits(number: u32) -> Vec<Part> {
    vec![Part { text: number.to_string(), style: Style::Normal }]
}

/// Полоса пояснений, которая заполняется.
struct Book<'a> {
    request: &'a Request<'a>,
    /// Строк, не больше.
    rows: f64,
    /// Где кончилась последняя запись.
    x: f64,
    line: f64,
    entries: Vec<Entry>,
}

impl<'a> Book<'a> {
    /// `None` — полосы нет или в неё не войдёт ни строки.
    fn new(request: &'a Request<'a>) -> Option<Self> {
        let room = match request.strip {
            Strip::Off => return None,
            Strip::Auto => request.height - LEAST_FIELD,
            Strip::Fixed { height } => height,
        };
        let rows = ((room - 2.0 * request.gaps.edge) / Self::row(request)).floor();
        let book = Self { request, rows, x: request.gaps.edge, line: 0.0, entries: Vec::new() };
        (rows >= 1.0).then_some(book)
    }

    fn row(request: &Request<'_>) -> f64 {
        ROW * request.font.size
    }

    fn next(&self) -> u32 {
        // записей не больше, чем подписей в запросе
        self.entries.len() as u32 + 1
    }

    /// Поставить на поле номер, а текст — записью в полосу. Запись целиком
    /// переходит на новую строку.
    fn add(
        &mut self,
        board: &mut Board<'a>,
        label: &'a Label,
        text: Size,
    ) -> Result<Placed, Reason> {
        let Request { font, gaps, width, height, .. } = self.request;
        let number = self.next();
        let own = font.measure(&digits(number));
        let shift = own.width + gaps.pad_x;
        let (long, right) = (shift + text.width, width - gaps.edge);
        if gaps.edge + long > right {
            return Err(Reason::TooLong);
        }
        let (x, line) =
            if self.x + long > right { (gaps.edge, self.line + 1.0) } else { (self.x, self.line) };
        if line + 1.0 > self.rows {
            return Err(Reason::StripFull);
        }
        let placed = board.one(label, own, Some(number))?;
        let y = height + gaps.edge + Self::row(self.request) * line + font.size;
        let (number_at, at) = (Point { x, y }, Point { x: x + shift, y });
        self.entries.push(Entry { id: label.id.clone(), number, number_at, at });
        (self.x, self.line) = (x + long + 2.0 * font.size, line);
        Ok(placed)
    }

    fn close(self) -> StripPlace {
        let height = match self.request.strip {
            Strip::Fixed { height } => height,
            _ => (self.line + 1.0) * Self::row(self.request) + 2.0 * self.request.gaps.edge,
        };
        StripPlace { height, entries: self.entries }
    }
}

/// Расставить подписи.
///
/// Полоса пояснений включается не больше одного раза. Обязательные подписи, для
/// текста которых места не нашлось, получают на поле номер и ставятся первыми:
/// номер мал. Остальные расставляются заново в прежнем порядке; обязательная,
/// которой теперь тесно, тоже переходит в полосу, пока там есть строки.
#[must_use]
pub fn place(request: &Request<'_>) -> Placement {
    let mut queue: Vec<_> =
        request.labels.iter().map(|l| (l, request.font.measure(&l.text))).collect();
    queue.sort_by(|(a, _), (b, _)| {
        let key =
            |l: &Label| (l.priority, Reverse(l.active), Reverse(l.selected), l.series, l.point);
        key(a).cmp(&key(b)).then_with(|| a.id.cmp(&b.id))
    });
    let mut board = Board::new(request);
    let mut first: Vec<_> = queue.iter().map(|(l, size)| (*l, board.one(l, *size, None))).collect();
    let tight = |(label, done): &(&Label, Result<Placed, Reason>)| {
        required(label) && matches!(done, Err(Reason::NoRoom | Reason::TooLong))
    };
    settle(&board, &mut first);
    if first.iter().any(tight)
        && let Some(mut book) = Book::new(request)
    {
        board.clear();
        let mut again = Vec::with_capacity(queue.len());
        for ((label, size), _) in queue.iter().zip(&first).filter(|(_, was)| tight(was)) {
            again.push((*label, book.add(&mut board, label, *size)));
        }
        for ((label, size), _) in queue.iter().zip(&first).filter(|(_, was)| !tight(was)) {
            let mut done = board.one(label, *size, None);
            if required(label) && done == Err(Reason::NoRoom) {
                done = book.add(&mut board, label, *size);
            }
            again.push((*label, done));
        }
        settle(&board, &mut again);
        if !book.entries.is_empty() {
            return answer(again, Some(book.close()));
        }
    }
    answer(first, None)
}

/// Подпись не вошла, а то же событие потом подписано у другой серии: не потеря.
fn settle(board: &Board<'_>, all: &mut [(&Label, Result<Placed, Reason>)]) {
    for (label, done) in all {
        if done.is_err() && board.named(label) {
            *done = Err(Reason::Repeated);
        }
    }
}

fn answer(all: Vec<(&Label, Result<Placed, Reason>)>, strip: Option<StripPlace>) -> Placement {
    let (mut placed, mut missed) = (Vec::new(), Vec::new());
    for (label, done) in all {
        match done {
            Ok(place) => placed.push(place),
            Err(reason) => {
                let required = required(label) && reason != Reason::Repeated;
                missed.push(Missed { id: label.id.clone(), reason, required });
            }
        }
    }
    Placement { placed, missed, strip }
}
