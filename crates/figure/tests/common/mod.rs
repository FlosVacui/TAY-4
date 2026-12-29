//! Поле для проверок и независимая проверка расстановки: перебором, без клеток
//! и без функций самого крейта.
#![allow(dead_code, clippy::unwrap_used, reason = "проверки; каждому набору нужна своя часть")]

use tay4_core::math::{cos, exp, sin};
use tay4_figure::{
    Font, Gaps, Label, Line, LineKind, Marker, Part, Placement, Point, Reason, Rect, Request,
    Strip, Style,
};

pub(crate) const FONT: Font = Font { size: 13.0, script: 9.75, sub: 3.25, sup: 4.55 };
pub(crate) const GAPS: Gaps = Gaps {
    edge: 6.0,
    text: 6.0,
    data: 4.0,
    own: 6.0,
    pad_x: 4.0,
    pad_y: 2.0,
    leader: 2.0,
    shoulder: 12.0,
    reach: 96.0,
};

/// Всё, что нужно запросу, с владельцем.
#[derive(Clone, Debug)]
pub(crate) struct Field {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) lines: Vec<Vec<f64>>,
    pub(crate) guides: Vec<Vec<f64>>,
    pub(crate) markers: Vec<Marker>,
    pub(crate) grid_x: Vec<f64>,
    pub(crate) grid_y: Vec<f64>,
    pub(crate) busy: Vec<Rect>,
    pub(crate) labels: Vec<Label>,
    pub(crate) moving: bool,
    pub(crate) strip: Strip,
    pub(crate) reach: f64,
}

pub(crate) fn point(x: f64, y: f64) -> Point {
    Point { x, y }
}

pub(crate) fn label(id: &str, priority: u8, at: Point, text: &str) -> Label {
    Label {
        id: id.into(),
        priority,
        active: false,
        selected: false,
        series: 0,
        point: 0,
        event: None,
        at,
        radius: 4.0,
        free: None,
        text: vec![Part { text: text.into(), style: Style::Normal }],
    }
}

impl Field {
    pub(crate) fn new(width: f64, height: f64) -> Self {
        let steps = |size: f64, step: f64| {
            (1..).map(|i| f64::from(i) * step).take_while(|v| *v < size).collect()
        };
        Self {
            width,
            height,
            lines: Vec::new(),
            guides: Vec::new(),
            markers: Vec::new(),
            grid_x: steps(width, 80.0),
            grid_y: steps(height, 50.0),
            busy: Vec::new(),
            labels: Vec::new(),
            moving: false,
            strip: Strip::Off,
            reach: GAPS.reach,
        }
    }

    /// Подпись вместе с её отметкой.
    pub(crate) fn mark(&mut self, label: Label) -> &mut Label {
        self.markers.push(Marker { at: label.at, radius: label.radius });
        self.labels.push(label);
        self.labels.last_mut().unwrap()
    }

    pub(crate) fn place(&self) -> Placement {
        let lines: Vec<_> = [(LineKind::Data, &self.lines), (LineKind::Guide, &self.guides)]
            .into_iter()
            .flat_map(|(kind, all)| all.iter().map(move |points| Line { kind, points }))
            .collect();
        tay4_figure::place(&Request {
            width: self.width,
            height: self.height,
            font: FONT,
            gaps: Gaps { reach: self.reach, ..GAPS },
            lines: &lines,
            markers: &self.markers,
            grid_x: &self.grid_x,
            grid_y: &self.grid_y,
            busy: &self.busy,
            labels: &self.labels,
            moving: self.moving,
            strip: self.strip,
        })
    }

    /// Семейство годографов с запаздыванием: `curves` спиралей по `points` точек
    /// и по `marks` отметок на каждой.
    pub(crate) fn spirals(width: f64, height: f64, curves: u32, points: u32, marks: u32) -> Self {
        let mut field = Self::new(width, height);
        let (cx, cy, r) = (0.55 * width, 0.45 * height, 0.9 * height);
        for c in 0..curves {
            let delay = f64::from(c) * 0.35;
            let at = |t: f64| {
                let (size, turn) = (exp(-0.55 * t) * r, -(1.1 + delay) * t);
                point(cx + size * cos(turn), cy - size * sin(turn))
            };
            let t = |i: u32, n: u32| 6.0 * f64::from(i) / f64::from(n);
            field
                .lines
                .push((0..points).map(|i| at(t(i, points - 1))).flat_map(|p| [p.x, p.y]).collect());
            for m in 1..=marks {
                let text = format!("ω = {},{:03}", m / 2, 137 * m % 1000);
                let own = label(
                    &format!("w{c}-{m}"),
                    if c == 0 { 3 } else { 4 },
                    at(t(m, 2 * marks)),
                    &text,
                );
                let own = field.mark(own);
                (own.series, own.point) = (c, m);
            }
        }
        field
    }
}

fn apart(a: &Rect, b: &Rect, gap: f64) -> bool {
    a.x + a.width + gap <= b.x + EPS
        || b.x + b.width + gap <= a.x + EPS
        || a.y + a.height + gap <= b.y + EPS
        || b.y + b.height + gap <= a.y + EPS
}

/// Запас на округление координат, а не на ошибку правил.
const EPS: f64 = 1e-9;

fn far(rect: &Rect, p: Point) -> f64 {
    let dx = (rect.x - p.x).max(p.x - rect.x - rect.width).max(0.0);
    let dy = (rect.y - p.y).max(p.y - rect.y - rect.height).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

/// Точки отрезка через полточки: перебор вместо формул крейта.
fn along(a: Point, b: Point) -> impl Iterator<Item = Point> {
    let long = ((b.x - a.x) * (b.x - a.x) + (b.y - a.y) * (b.y - a.y)).sqrt();
    let n = (2.0 * long).ceil().max(1.0) as u32;
    (0..=n).map(move |i| {
        let k = f64::from(i) / f64::from(n);
        point(a.x + k * (b.x - a.x), a.y + k * (b.y - a.y))
    })
}

fn turn(a: Point, b: Point, c: Point) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Отрезки строго пересекаются.
fn cross(a: &[Point], b: &[Point]) -> bool {
    turn(a[0], a[1], b[0]) * turn(a[0], a[1], b[1]) < -EPS
        && turn(b[0], b[1], a[0]) * turn(b[0], b[1], a[1]) < -EPS
}

/// Выноска не идёт вдоль линии ближе 3 точек. У самого якоря своя линия рядом
/// всегда: там не проверяется.
fn along_no_line(field: &Field, leg: &[Point], own: &Label) {
    let zone = own.radius + GAPS.leader + GAPS.shoulder;
    let gap = |a: Point, b: Point| ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).sqrt();
    let long = gap(leg[0], leg[1]);
    let lines = field.lines.iter().map(|line| (line, zone));
    // Вдоль опорной нельзя и у самой точки
    for (line, zone) in lines.chain(field.guides.iter().map(|line| (line, 0.0))) {
        for pair in line.windows(4).step_by(2) {
            let (a, b) = (point(pair[0], pair[1]), point(pair[2], pair[3]));
            let turn = (b.x - a.x) * (leg[1].y - leg[0].y) - (b.y - a.y) * (leg[1].x - leg[0].x);
            // синус угла не меньше половины — это уже поперёк; NaN — разрыв
            if turn.is_nan() || turn.abs() >= 0.5 * gap(a, b) * long {
                continue;
            }
            if along(a, b).any(|dot| gap(dot, own.at) < zone) {
                continue;
            }
            let near = along(a, b).any(|p| along(leg[0], leg[1]).any(|q| gap(p, q) < 2.5));
            assert!(!near, "выноска {} идёт вдоль линии {a:?} {b:?}", own.id);
        }
    }
}

/// Точка внутри, а не на краю.
fn inner(r: &Rect, p: Point) -> bool {
    p.x > r.x + EPS && p.x < r.x + r.width - EPS && p.y > r.y + EPS && p.y < r.y + r.height - EPS
}

/// Подложка и линии данных. Закрыть их может только обязательная подпись, которую
/// иначе не показать.
fn covers_no_data(field: &Field, p: &tay4_figure::Placed, own: &Label) {
    let r = &p.rect;
    let covered = field.lines.iter().flat_map(|line| line.windows(4).step_by(2)).any(|pair| {
        let (a, b) = (point(pair[0], pair[1]), point(pair[2], pair[3]));
        pair.iter().all(|v| v.is_finite()) && along(a, b).any(|dot| inner(r, dot))
    });
    assert!(!covered || forced(field, p, own), "{} закрывает линию данных", own.id);
}

/// Обязательная подпись, которую иначе не показать: часть запретов ей снята.
fn forced(field: &Field, p: &tay4_figure::Placed, own: &Label) -> bool {
    let last = field.moving || field.strip == Strip::Off || p.number.is_some();
    own.priority <= 2 && last
}

/// Выноска: длина и пересечения с данными — под углом от 30°, не ближе 12 от своей
/// точки.
fn leads_well(field: &Field, p: &tay4_figure::Placed, own: &Label) {
    let gap = |a: Point, b: Point| ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).sqrt();
    let long: f64 = p.leader.windows(2).map(|leg| gap(leg[0], leg[1])).sum();
    assert!(long <= field.reach + EPS, "выноска {} длиной {long}", own.id);
    if forced(field, p, own) {
        return;
    }
    for leg in p.leader.windows(2) {
        for pair in field.lines.iter().flat_map(|line| line.windows(4).step_by(2)) {
            let (a, b) = (point(pair[0], pair[1]), point(pair[2], pair[3]));
            if pair.iter().any(|v| !v.is_finite()) || !cross(leg, &[a, b]) {
                continue;
            }
            let sine = turn(a, b, point(a.x + leg[1].x - leg[0].x, a.y + leg[1].y - leg[0].y));
            assert!(sine.abs() >= 0.5 * gap(a, b) * gap(leg[0], leg[1]) - EPS, "{}: вкось", own.id);
            let near =
                |dot: Point| gap(dot, own.at) < 11.5 && along(a, b).any(|q| gap(dot, q) < 0.2);
            assert!(!along(leg[0], leg[1]).any(near), "{}: пересечение у точки", own.id);
        }
    }
}

/// Все правила из шага 2.1 и «ничего не пропадает молча».
pub(crate) fn check(field: &Field, done: &Placement) {
    let mut named: Vec<_> =
        done.placed.iter().map(|p| &p.id).chain(done.missed.iter().map(|m| &m.id)).collect();
    let mut asked: Vec<_> = field.labels.iter().map(|l| &l.id).collect();
    named.sort();
    asked.sort();
    assert_eq!(named, asked, "каждая подпись названа ровно один раз");

    let of = |id: &str| field.labels.iter().find(|l| l.id == id).unwrap();
    for m in &done.missed {
        let own = of(&m.id);
        let repeated = m.reason == Reason::Repeated;
        assert_eq!(m.required, own.priority <= 2 && !repeated, "{}", m.id);
        let named = done.placed.iter().any(|p| own.event.is_some() && of(&p.id).event == own.event);
        assert_eq!(repeated, named, "{}: повтор — только если событие подписано", m.id);
    }
    for (i, p) in done.placed.iter().enumerate() {
        let (id, own) = (&p.id, of(&p.id));
        let r = &p.rect;
        assert!(
            r.x >= GAPS.edge - EPS
                && r.y >= GAPS.edge - EPS
                && r.x + r.width <= field.width - GAPS.edge + EPS
                && r.y + r.height <= field.height - GAPS.edge + EPS,
            "{id} вышла за поле: {r:?}"
        );
        assert!(
            p.at.x > r.x && p.at.y > r.y && p.at.y < r.y + r.height,
            "{id}: строка не в подложке"
        );
        covers_no_data(field, p, own);
        leads_well(field, p, own);
        for busy in &field.busy {
            assert!(apart(r, busy, GAPS.text), "{id} на занятом месте");
        }
        for other in &done.placed[i + 1..] {
            assert!(apart(r, &other.rect, GAPS.text), "{id} и {} наложились", other.id);
        }
        let foreign = |m: &&Marker| {
            let (dx, dy) = (m.at.x - own.at.x, m.at.y - own.at.y);
            dx * dx + dy * dy > 9.0
        };
        for m in field.markers.iter().filter(foreign) {
            assert!(far(r, m.at) >= m.radius + GAPS.data - EPS, "{id} закрыла маркер {m:?}");
        }
        assert!(p.leader.is_empty() || (2..=3).contains(&p.leader.len()));
        assert!(!(field.moving && !p.leader.is_empty()), "выноска во время жеста");
        for leg in p.leader.windows(2) {
            for end in leg {
                let on = |v: f64, size: f64| (0.0..=size).contains(&v);
                assert!(on(end.x, field.width) && on(end.y, field.height), "выноска {id} за полем");
            }
            let gap = if forced(field, p, own) { 0.0 } else { GAPS.data };
            if !forced(field, p, own) {
                along_no_line(field, leg, own);
            }
            for dot in along(leg[0], leg[1]) {
                for m in field.markers.iter().filter(foreign) {
                    let spot = Rect { x: dot.x, y: dot.y, width: 0.0, height: 0.0 };
                    assert!(far(&spot, m.at) >= m.radius + gap - EPS, "выноска {id} на маркере");
                }
                for other in done.placed.iter().filter(|o| o.id != *id) {
                    assert!(
                        far(&other.rect, dot) >= GAPS.data - 0.5,
                        "выноска {id} у {}",
                        other.id
                    );
                }
            }
            for other in done.placed.iter().filter(|o| o.id != *id) {
                assert!(
                    !other.leader.windows(2).any(|l| cross(leg, l)),
                    "выноски {id} и {}",
                    other.id
                );
            }
        }
    }
    let numbered: Vec<_> = done.placed.iter().filter_map(|p| Some((p.number?, &p.id))).collect();
    let Some(strip) = &done.strip else {
        assert!(numbered.is_empty());
        return;
    };
    assert_eq!(strip.entries.len(), numbered.len());
    for e in &strip.entries {
        assert!(numbered.contains(&(e.number, &e.id)), "запись {} без номера на поле", e.number);
        assert!(e.at.y > field.height && e.at.y < field.height + strip.height);
        assert!(e.number_at.x < e.at.x && e.at.x < field.width);
    }
}
