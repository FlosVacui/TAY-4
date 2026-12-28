//! Что уже нарисовано на поле: линии, маркеры, сетка. Поиск — по клеткам: у
//! девяти кривых восемнадцать тысяч отрезков, перебирать их для каждого места
//! нельзя.

use crate::shape::{Point, Rect, Segment};

/// Сторона клетки поиска, точек.
const CELL: f64 = 24.0;
/// Клеток по стороне, не больше.
const CELLS: f64 = 256.0;
/// На сколько за край поля ещё смотрим: больше любого отступа.
const RIM: f64 = 32.0;

/// Чья линия.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    /// Кривая с данными.
    Data,
    /// Опорная: единичная окружность, уровень, полоса. Весит как сетка.
    Guide,
}

/// Прорежённая ломаная.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    /// Чья.
    pub kind: LineKind,
    /// x₀, y₀, x₁, y₁…; нечисловая точка — разрыв.
    pub points: &'a [f64],
}

/// Нарисованная отметка.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    /// Место.
    pub at: Point,
    /// Радиус вместе с обводкой.
    pub radius: f64,
}

/// Отрезки, разложенные по клеткам поля.
#[derive(Default)]
struct Net {
    segments: Vec<Segment>,
    /// Номера вдоль линии: у соседних отрезков — подряд, на разрыве — через один.
    order: Vec<u32>,
    /// С какого места `items` начинается клетка.
    starts: Vec<usize>,
    items: Vec<usize>,
    size: (usize, usize),
    cell: (f64, f64),
    /// Каким обходом отрезок уже найден: он лежит в нескольких клетках.
    seen: Vec<u32>,
    turn: u32,
}

impl Net {
    fn new(field: Rect, segments: Vec<Segment>, order: Vec<u32>) -> Self {
        let side = |length: f64| {
            let count = (length / CELL).ceil().clamp(1.0, CELLS);
            // не больше 256, приведение точно
            (count as usize, length / count)
        };
        let ((columns, wide), (rows, high)) = (side(field.width), side(field.height));
        let mut net = Self { size: (columns, rows), cell: (wide, high), ..Self::default() };
        let mut starts = vec![0; columns * rows + 1];
        for s in &segments {
            for cell in net.cells(&s.frame()) {
                if let Some(count) = starts.get_mut(cell + 1) {
                    *count += 1;
                }
            }
        }
        for i in 1..starts.len() {
            starts[i] += starts[i - 1];
        }
        let mut next = starts.clone();
        let mut items = vec![0; starts.last().copied().unwrap_or(0)];
        for (i, s) in segments.iter().enumerate() {
            for cell in net.cells(&s.frame()) {
                items[next[cell]] = i;
                next[cell] += 1;
            }
        }
        net.seen = vec![0; segments.len()];
        (net.segments, net.order, net.starts, net.items) = (segments, order, starts, items);
        net
    }

    /// Номера клеток под рамкой. Что за краем — в крайних клетках.
    fn cells(&self, frame: &Rect) -> impl Iterator<Item = usize> + use<> {
        let (columns, rows) = self.size;
        let at = |v: f64, cell: f64, count: usize| {
            // отрицательное и слишком большое приведение само зажимает в 0…count
            ((v / cell).floor() as usize).min(count - 1)
        };
        let (left, right) =
            (at(frame.x, self.cell.0, columns), at(frame.right(), self.cell.0, columns));
        let (top, bottom) = (at(frame.y, self.cell.1, rows), at(frame.bottom(), self.cell.1, rows));
        (top..=bottom).flat_map(move |row| (left..=right).map(move |column| row * columns + column))
    }

    /// Обойти отрезки, чьи клетки задеты рамкой; каждый — один раз.
    fn visit(&mut self, frame: &Rect, mut look: impl FnMut(usize, &Segment)) {
        self.any(frame, |i, s| {
            look(i, s);
            false
        });
    }

    /// Есть ли под рамкой отрезок, о котором `look` скажет «да». Дальше первого
    /// не ищет: на частой сетке отметок их в клетке сотни.
    fn any(&mut self, frame: &Rect, mut look: impl FnMut(usize, &Segment) -> bool) -> bool {
        self.turn += 1;
        for cell in self.cells(frame) {
            for &i in &self.items[self.starts[cell]..self.starts[cell + 1]] {
                if self.seen[i] != self.turn {
                    self.seen[i] = self.turn;
                    if look(i, &self.segments[i]) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Сколько раз линии проходят через рамку: соседние отрезки — один проход.
    fn passes(&mut self, frame: &Rect, found: &mut Vec<u32>) -> u32 {
        found.clear();
        let mut hits = std::mem::take(found);
        let order = std::mem::take(&mut self.order);
        self.visit(frame, |i, s| {
            if frame.cut_by(s) {
                hits.push(order[i]);
            }
        });
        self.order = order;
        let count = passes(&mut hits);
        *found = hits;
        count
    }
}

/// Групп подряд идущих номеров.
fn passes(hits: &mut [u32]) -> u32 {
    hits.sort_unstable();
    let mut count = 0;
    let mut last = None;
    for &hit in hits.iter() {
        if last.is_none_or(|l: u32| hit > l + 1) {
            count += 1;
        }
        last = Some(hit);
    }
    count
}

/// Насколько место чистое: чем меньше, тем лучше. Сначала линии данных, затем
/// оси и сетка (`labels.md`, «Геометрия», шаг 2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Crossed {
    pub(crate) data: u32,
    pub(crate) grid: u32,
}

/// Отступы, которые нужны поиску.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Clear {
    /// От подписи до чужой линии или маркера.
    pub(crate) data: f64,
    /// Ближе этого выноска идёт вдоль линии.
    pub(crate) along: f64,
    /// Ближе этого к чужому маркеру линию данных не пересекать.
    pub(crate) node: f64,
}

/// Всё, что на поле не двигается.
pub(crate) struct Scene {
    data: Net,
    guides: Net,
    markers: Net,
    radii: Vec<f64>,
    widest: f64,
    grid_x: Vec<f64>,
    grid_y: Vec<f64>,
    clear: Clear,
    found: Vec<u32>,
}

/// Отрезки линий одного вида, задевающие поле.
fn net(field: Rect, lines: &[Line<'_>], kind: LineKind) -> Net {
    let near = field.grow(RIM);
    let (mut segments, mut order) = (Vec::new(), Vec::new());
    let mut at = 0;
    for line in lines.iter().filter(|l| l.kind == kind) {
        // между линиями и на разрыве номер пропущен
        at += 1;
        let points = line.points.as_chunks::<2>().0;
        for pair in points.windows(2) {
            let [[x0, y0], [x1, y1]] = [pair[0], pair[1]];
            at += 1;
            if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
                continue;
            }
            let s = Segment { a: Point { x: x0, y: y0 }, b: Point { x: x1, y: y1 } };
            let frame = s.frame();
            let seen = frame.x <= near.right()
                && frame.right() >= near.x
                && frame.y <= near.bottom()
                && frame.bottom() >= near.y;
            if seen {
                segments.push(s);
                order.push(at);
            }
        }
    }
    Net::new(field, segments, order)
}

impl Scene {
    pub(crate) fn new(
        field: Rect,
        lines: &[Line<'_>],
        markers: &[Marker],
        (grid_x, grid_y): (&[f64], &[f64]),
        clear: Clear,
    ) -> Self {
        let near = field.grow(RIM);
        // Нечисловой отметки на рисунке нет, а расстояние до NaN вышло бы нулём
        let real = |m: &&Marker| m.at.x.is_finite() && m.at.y.is_finite();
        let seen = markers.iter().filter(real).filter(|m| near.far2(m.at) == 0.0);
        let (spots, radii): (Vec<_>, Vec<_>) =
            seen.map(|m| (Segment { a: m.at, b: m.at }, m.radius)).unzip();
        let order = vec![0; spots.len()];
        Self {
            data: net(field, lines, LineKind::Data),
            guides: net(field, lines, LineKind::Guide),
            markers: Net::new(field, spots, order),
            widest: radii.iter().copied().fold(0.0, f64::max),
            radii,
            grid_x: grid_x.to_vec(),
            grid_y: grid_y.to_vec(),
            clear,
            found: Vec::new(),
        }
    }

    /// Есть ли ближе `gap` чужой маркер. Свой — тот, что стоит в самом якоре.
    fn marked(&mut self, near: &Rect, gap: f64, own: Point, far2: impl Fn(Point) -> f64) -> bool {
        let radii = &self.radii;
        self.markers.any(&near.grow(gap + self.widest), |i, s| {
            let mine = Segment { a: own, b: own }.far2(s.a) <= 1.0;
            let clear = radii[i] + gap;
            !mine && far2(s.a) < clear * clear
        })
    }

    /// Закрывает ли прямоугольник чужой маркер.
    pub(crate) fn hides(&mut self, rect: &Rect, own: Point) -> bool {
        self.marked(rect, self.clear.data, own, |p| rect.far2(p))
    }

    /// Что пересекает подпись.
    pub(crate) fn under(&mut self, rect: &Rect) -> Crossed {
        let data = self.data.passes(&rect.grow(self.clear.data), &mut self.found);
        let on = |list: &[f64], from: f64, to: f64| {
            list.iter().filter(|v| from < **v && **v < to).count() as u32
        };
        let grid = on(&self.grid_x, rect.x, rect.right()) + on(&self.grid_y, rect.y, rect.bottom());
        Crossed { data, grid: grid + self.guides.passes(rect, &mut self.found) }
    }

    /// Сколько линий данных пересекает выноска. `None` — так вести нельзя: чужой
    /// маркер, путь вдоль линии или пересечение вкось. Опорные линии пересекать
    /// можно, но не вдоль: штрих у них похож.
    pub(crate) fn across(&mut self, path: &[Segment], own: Point, zone: f64) -> Option<u32> {
        let Clear { data: gap, along, node } = self.clear;
        let mut hits = std::mem::take(&mut self.found);
        hits.clear();
        let mut good = true;
        let mut points = Vec::new();
        for leg in path {
            if !good || self.marked(&leg.frame(), gap, own, |p| leg.far2(p)) {
                good = false;
                break;
            }
            let mut found = Vec::new();
            let near = leg.frame().grow(along);
            // Идёт ли выноска вдоль линии. У самого якоря своя линия рядом всегда
            let hugs = |s: &Segment, met: bool| {
                let far = || {
                    let there = [s.a, s.b].map(|p| leg.far2(p));
                    let back = [leg.a, leg.b].map(|p| s.far2(p));
                    there.into_iter().chain(back).fold(f64::INFINITY, f64::min)
                };
                leg.level_with(s) && (met || (far() < along * along && s.far2(own) >= zone * zone))
            };
            self.data.visit(&near, |i, s| {
                let met = leg.meet(s);
                good &= !hugs(s, met.is_some());
                if let Some(p) = met {
                    points.push(p);
                    found.push(i);
                }
            });
            good = good && !self.guides.any(&near, |_, s| hugs(s, leg.meet(s).is_some()));
            let order = &self.data.order;
            hits.extend(found.into_iter().filter_map(|i| order.get(i)));
        }
        for p in points {
            let spot = Rect { x: p.x, y: p.y, width: 0.0, height: 0.0 };
            good = good && !self.marked(&spot, node, own, |m| spot.far2(m));
        }
        let count = passes(&mut hits);
        self.found = hits;
        good.then_some(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELD: Rect = Rect { x: 0.0, y: 0.0, width: 200.0, height: 100.0 };
    const CLEAR: Clear = Clear { data: 4.0, along: 3.0, node: 12.0 };

    fn scene(lines: &[&[f64]], markers: &[(f64, f64)]) -> Scene {
        let lines: Vec<_> =
            lines.iter().map(|points| Line { kind: LineKind::Data, points }).collect();
        let markers: Vec<_> =
            markers.iter().map(|&(x, y)| Marker { at: Point { x, y }, radius: 4.0 }).collect();
        Scene::new(FIELD, &lines, &markers, (&[50.0], &[]), CLEAR)
    }

    const BOX: Rect = Rect { x: 40.0, y: 40.0, width: 40.0, height: 16.0 };
    const AWAY: Point = Point { x: 190.0, y: 90.0 };

    #[test]
    fn one_curve_is_one_crossing() {
        // Волна из мелких отрезков проходит насквозь: один проход, а не сорок
        let wave: Vec<f64> =
            (0..=200).flat_map(|i| [f64::from(i), 48.0 + f64::from(i % 3)]).collect();
        assert_eq!(scene(&[&wave], &[]).under(&BOX), Crossed { data: 1, grid: 1 });
        // Туда и обратно — два; разрыв внутри — тоже два куска
        let twice = [0.0, 44.0, 100.0, 44.0, 100.0, 52.0, 0.0, 52.0];
        assert_eq!(scene(&[&twice], &[]).under(&BOX).data, 2);
        let torn = [0.0, 48.0, 55.0, 48.0, f64::NAN, f64::NAN, 60.0, 48.0, 90.0, 48.0];
        assert_eq!(scene(&[&torn], &[]).under(&BOX).data, 2);
        assert_eq!(scene(&[&twice, &wave], &[]).under(&BOX).data, 3);
        // Просвет до линии — 4 точки
        assert_eq!(scene(&[&[0.0, 36.0, 200.0, 36.0]], &[]).under(&BOX).data, 0);
        assert_eq!(scene(&[&[0.0, 36.5, 200.0, 36.5]], &[]).under(&BOX).data, 1);
    }

    #[test]
    fn foreign_markers_are_kept_clear() {
        let mut one = scene(&[], &[(86.0, 48.0)]);
        assert!(one.hides(&BOX, AWAY));
        assert!(!one.hides(&BOX, Point { x: 86.5, y: 48.0 }), "свой маркер");
        assert!(!scene(&[], &[(88.0, 48.0)]).hides(&BOX, AWAY));
        // Отметка за краем поля всё ещё видна наполовину
        let edge = Rect { x: 2.0, ..BOX };
        assert!(scene(&[], &[(-3.0, 48.0)]).hides(&edge, AWAY));
    }

    fn leg(x0: f64, y0: f64, x1: f64, y1: f64) -> [Segment; 1] {
        [Segment { a: Point { x: x0, y: y0 }, b: Point { x: x1, y: y1 } }]
    }

    #[test]
    fn a_leader_crosses_only_straight() {
        let curve = [0.0, 50.0, 200.0, 50.0];
        let own = Point { x: 60.0, y: 20.0 };
        let mut one = scene(&[&curve], &[]);
        assert_eq!(one.across(&leg(60.0, 26.0, 60.0, 80.0), own, 18.0), Some(1));
        assert_eq!(one.across(&leg(60.0, 26.0, 160.0, 60.0), own, 18.0), None, "вкось");
        assert_eq!(one.across(&leg(60.0, 48.0, 160.0, 48.0), own, 18.0), None, "вдоль");
        assert_eq!(one.across(&leg(60.0, 46.0, 160.0, 46.0), own, 18.0), Some(0));
        let mut near = scene(&[&curve], &[(70.0, 50.0)]);
        assert_eq!(near.across(&leg(60.0, 26.0, 60.0, 80.0), own, 18.0), None, "рядом узел");
        // Опорную линию пересекать можно даром, вести вдоль неё — нельзя
        let lines = [Line { kind: LineKind::Guide, points: &curve }];
        let mut circle = Scene::new(FIELD, &lines, &[], (&[], &[]), CLEAR);
        assert_eq!(circle.across(&leg(60.0, 26.0, 60.0, 80.0), own, 18.0), Some(0));
        assert_eq!(circle.across(&leg(60.0, 48.0, 160.0, 48.0), own, 18.0), None);
    }

    /// Точка за краем поля и поле больше сетки клеток — не паника.
    #[test]
    fn far_points_are_harmless() {
        let wild = [-16_000.0, 16_000.0, 16_000.0, -16_000.0, f64::INFINITY, 0.0, 1.0, 1.0];
        assert_eq!(scene(&[&wild], &[(1e300, -1e300)]).under(&BOX).data, 0);
        let field = Rect { x: 0.0, y: 0.0, width: 1e6, height: 0.5 };
        let lines = [Line { kind: LineKind::Data, points: &[0.0, 0.25, 1e6, 0.25] }];
        let mut wide = Scene::new(field, &lines, &[], (&[], &[]), CLEAR);
        assert_eq!(wide.under(&BOX).data, 0);
        assert_eq!(wide.under(&Rect { y: -4.0, ..BOX }).data, 1);
    }
}
