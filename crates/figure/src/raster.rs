//! Растр: контуры листа — в точки серого. Свой, а не `tiny-skia`: рисунку нужны
//! только заливка и обводка, а счёт в f64 без функций ОС даёт одни точки на всех
//! машинах и в WASM.
//!
//! Заливка: строка точек делится на `ROWS` тонких, на каждой ищутся пересечения с
//! контуром, по x доля закрытого считается точно. Обводка: доля — по расстоянию
//! от середины точки до отрезка, из наложений берётся наибольшая. Поэтому тысячи
//! линий друг на друге — шум, частые переключения — счёта не удлиняют.

use tay4_core::cancel::Cancel;

use crate::ink::{Item, Pen, Sheet, Step};
use crate::shape::{Point, Rect};

/// Тонких строк в точке.
const ROWS: f64 = 10.0;
/// Отрезков у кривой: дуги знаков и маркеров — доли миллиметра.
const CURVE: u32 = 6;
/// Картинка в оттенках серого.
pub(crate) struct Bitmap {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) pixels: Vec<u8>,
}

/// Ломаная и замкнута ли она.
type Chain = (Vec<Point>, bool);

/// Ломаные в точках растра.
fn chains(steps: &[Step], scale: f64) -> Vec<Chain> {
    let to = |p: Point| Point { x: p.x * scale, y: p.y * scale };
    let mut all: Vec<Chain> = Vec::new();
    for step in steps {
        if let Step::Move(p) = *step {
            all.push((vec![to(p)], false));
            continue;
        }
        let Some((points, closed)) = all.last_mut() else { continue };
        match *step {
            Step::Line(p) => points.push(to(p)),
            Step::Quad(c, p) => {
                let Some(&a) = points.last() else { continue };
                let (c, p) = (to(c), to(p));
                for i in 1..=CURVE {
                    let t = f64::from(i) / f64::from(CURVE);
                    let mix = |a: f64, c: f64, p: f64| {
                        (1.0 - t) * (1.0 - t) * a + 2.0 * t * (1.0 - t) * c + t * t * p
                    };
                    points.push(Point { x: mix(a.x, c.x, p.x), y: mix(a.y, c.y, p.y) });
                }
            }
            Step::Close => *closed = true,
            Step::Move(_) => {}
        }
    }
    all
}

/// Разрезать линию на штрихи. Их бывает много: об отмене спрашивают и здесь.
fn dashed((points, closed): &Chain, dash: &[f64], scale: f64, cancel: &dyn Cancel) -> Vec<Chain> {
    let mut points = points.clone();
    if *closed {
        points.extend(points.first().copied());
    }
    let (mut out, mut open) = (Vec::new(), Vec::new());
    let mut lengths = dash.iter().map(|d| d * scale).cycle();
    let mut left = lengths.next().unwrap_or(f64::INFINITY);
    let mut ink = true;
    open.extend(points.first().copied());
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let whole = length(a, b);
        let mut gone = 0.0;
        while whole - gone > left {
            if cancel.is_cancelled() {
                return out;
            }
            gone += left;
            let k = gone / whole;
            let cut = Point { x: a.x + (b.x - a.x) * k, y: a.y + (b.y - a.y) * k };
            if ink {
                open.push(cut);
                out.push((std::mem::take(&mut open), false));
            } else {
                open = vec![cut];
            }
            ink = !ink;
            left = lengths.next().unwrap_or(f64::INFINITY);
        }
        left -= whole - gone;
        if ink {
            open.push(b);
        }
    }
    if ink {
        out.push((open, false));
    }
    out
}

fn length(a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    (dx * dx + dy * dy).sqrt()
}

/// Отрезок пера. Концы круглые: так соседние отрезки сходятся на изломе. Прямой
/// конец — только у самой линии и у штриха.
struct Stroke {
    a: Point,
    b: Point,
    radius: f64,
    /// Обрезать начало и конец.
    cut: (bool, bool),
}

impl Stroke {
    /// Закрыть в строке `cover` то, что задевает перо. Уже закрытое не считается:
    /// на тысячах линий друг на друге это почти всё.
    fn row(&self, y: usize, (left, right): (usize, usize), cover: &mut [f32]) {
        let Self { a, b, radius, cut } = self;
        let whole = length(*a, *b);
        let (ux, uy) = ((b.x - a.x) / whole, (b.y - a.y) / whole);
        let reach = radius + 0.5;
        let down = y as f64 + 0.5 - a.y;
        // Полоса вдоль прямой пересекает строку здесь; у лежачей — вся строка
        let (mut from, mut to) = (a.x.min(b.x) - reach, a.x.max(b.x) + reach);
        if uy != 0.0 {
            let (middle, half) = (a.x + down * ux / uy, reach / uy.abs());
            from = from.max(middle - half);
            to = to.min(middle + half);
        }
        let (first, last) =
            ((from.max(0.0) as usize).max(left), (to.max(0.0).ceil() as usize).min(right));
        // Перо мимо поля: отрезок строки вывернут, и его нет
        for (i, cell) in cover.get_mut(first..last).unwrap_or_default().iter_mut().enumerate() {
            if *cell >= 1.0 {
                continue;
            }
            let across = (first + i) as f64 + 0.5 - a.x;
            let along = across * ux + down * uy;
            let side = (across * uy - down * ux).abs();
            let past = (-along).max(along - whole).max(0.0);
            let mut part =
                reach - if past > 0.0 { (side * side + past * past).sqrt() } else { side };
            if cut.0 {
                part = part.min(along + 0.5);
            }
            if cut.1 {
                part = part.min(whole - along + 0.5);
            }
            *cell = cell.max(part.min(1.0) as f32);
        }
    }
}

/// Отрезки обводки.
fn strokes((points, closed): &Chain, width: f64, out: &mut Vec<Stroke>) {
    let mut points = points.clone();
    points.dedup();
    if *closed && points.first() != points.last() {
        points.extend(points.first().copied());
    }
    let last = points.len().saturating_sub(2);
    out.extend(points.windows(2).enumerate().map(|(i, pair)| Stroke {
        a: pair[0],
        b: pair[1],
        radius: width / 2.0,
        cut: (!closed && i == 0, !closed && i == last),
    }));
}

/// Общая длина отрезка [a; a + 1] и отрезка [from; to].
fn shared(a: usize, from: f64, to: f64) -> f64 {
    ((a as f64 + 1.0).min(to) - (a as f64).max(from)).max(0.0)
}

impl Bitmap {
    fn new(width: usize, height: usize) -> Self {
        Self { width, height, pixels: vec![255; width * height] }
    }

    fn blend(&mut self, at: usize, part: f64, gray: u8) {
        let pixel = &mut self.pixels[at];
        *pixel = (f64::from(*pixel) * (1.0 - part) + f64::from(gray) * part).round() as u8;
    }

    /// Обвести. `cover` — чистый лист размером с картинку, чистым и остаётся.
    fn stroke(
        &mut self,
        all: &[Stroke],
        gray: u8,
        within: &Rect,
        cover: &mut [f32],
        cancel: &dyn Cancel,
    ) {
        let size = |mm: f64, most: usize| (mm.max(0.0).ceil() as usize).min(most);
        let (left, right) = (within.x.max(0.0) as usize, size(within.right(), self.width));
        let (top, bottom) = (within.y.max(0.0) as usize, size(within.bottom(), self.height));
        let mut touched = (usize::MAX, 0);
        for one in all {
            // Дальше картинка не нужна: `draw` её не отдаст
            if cancel.is_cancelled() {
                return;
            }
            let reach = one.radius + 0.5;
            let first = (one.a.y.min(one.b.y) - reach).max(0.0) as usize;
            let last = size(one.a.y.max(one.b.y) + reach, bottom);
            for y in first.max(top)..last {
                let row = &mut cover[y * self.width..(y + 1) * self.width];
                one.row(y, (left, right), row);
                touched = (touched.0.min(y), touched.1.max(y + 1));
            }
        }
        for y in touched.0..touched.1 {
            let high = shared(y, within.y, within.bottom());
            for x in left..right {
                let part = std::mem::take(&mut cover[y * self.width + x]);
                if part > 0.0 {
                    let wide = shared(x, within.x, within.right());
                    self.blend(y * self.width + x, f64::from(part) * high * wide, gray);
                }
            }
        }
    }

    /// Залить всё, что внутри хотя бы одного контура (правило ненулевого обхода).
    fn fill(&mut self, polygons: &[Vec<Point>], gray: u8, within: &Rect) {
        let (top, bottom) = ((within.y * ROWS).max(0.0), (within.y + within.height) * ROWS);
        let bottom = bottom.min(self.height as f64 * ROWS);
        let (left, right) = (within.x.max(0.0), (within.x + within.width).min(self.width as f64));
        // Тонкая строка, место пересечения и направление
        let mut hits: Vec<(u32, f64, i32)> = Vec::new();
        for polygon in polygons {
            for (i, &a) in polygon.iter().enumerate() {
                let b = polygon[(i + 1) % polygon.len()];
                let (from, to, way) = if a.y < b.y { (a, b, 1) } else { (b, a, -1) };
                // Середины строк, которые пересекает отрезок
                let first = (from.y * ROWS - 0.5).ceil().max((top - 0.5).ceil());
                let end = (to.y * ROWS - 0.5).ceil().min((bottom - 0.5).ceil());
                let slope = (to.x - from.x) / (to.y - from.y);
                let mut row = first;
                while row < end {
                    let x = from.x + ((row + 0.5) / ROWS - from.y) * slope;
                    hits.push((row as u32, x, way));
                    row += 1.0;
                }
            }
        }
        hits.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        let rows = ROWS as u32;
        let mut cover = vec![0.0; self.width];
        for line in hits.chunk_by(|a, b| a.0 / rows == b.0 / rows) {
            let y = (line[0].0 / rows) as usize;
            let (mut from, mut to) = (self.width, 0);
            for thin in line.chunk_by(|a, b| a.0 == b.0) {
                let mut turns = 0;
                for pair in thin.windows(2) {
                    turns += pair[0].2;
                    let (a, b) = (pair[0].1.max(left), pair[1].1.min(right));
                    if turns == 0 || a >= b {
                        continue;
                    }
                    let (first, last) = (a as usize, (b.ceil() as usize).min(self.width));
                    from = from.min(first);
                    to = to.max(last);
                    for (i, cell) in cover[first..last].iter_mut().enumerate() {
                        let x = (first + i) as f64;
                        *cell += (b.min(x + 1.0) - a.max(x)) / ROWS;
                    }
                }
            }
            for (i, cell) in cover.get_mut(from..to).unwrap_or_default().iter_mut().enumerate() {
                self.blend(y * self.width + from + i, std::mem::take(cell), gray);
            }
        }
    }

    fn item(
        &mut self,
        Item { steps, fill, pen, clip, .. }: &Item,
        field: &Rect,
        scale: f64,
        cover: &mut [f32],
        cancel: &dyn Cancel,
    ) {
        let whole = Rect { x: 0.0, y: 0.0, width: self.width as f64, height: self.height as f64 };
        let within = if *clip { field } else { &whole };
        let lines = chains(steps, scale);
        if let Some(gray) = fill {
            let polygons: Vec<_> = lines.iter().map(|(points, _)| points.clone()).collect();
            self.fill(&polygons, *gray, within);
        }
        if let Some(Pen { width, dash, gray }) = pen {
            let mut all = Vec::new();
            for line in &lines {
                if dash.is_empty() {
                    strokes(line, width * scale, &mut all);
                } else {
                    for part in dashed(line, dash, scale, cancel) {
                        strokes(&part, width * scale, &mut all);
                    }
                }
            }
            self.stroke(&all, *gray, within, cover, cancel);
        }
    }
}

/// Нарисовать лист: `scale` — точек в миллиметре. `None` — отменено: об этом
/// спрашивают на каждом отрезке, у шума одна кривая — это полсекунды.
pub(crate) fn draw(sheet: &Sheet, scale: f64, cancel: &dyn Cancel) -> Option<Bitmap> {
    let side = |mm: f64| (mm * scale).round().max(1.0) as usize;
    let mut all = Bitmap::new(side(sheet.width), side(sheet.height));
    let f = &sheet.field;
    let field =
        Rect { x: f.x * scale, y: f.y * scale, width: f.width * scale, height: f.height * scale };
    let mut cover = vec![0.0; all.pixels.len()];
    for item in &sheet.items {
        all.item(item, &field, scale, &mut cover, cancel);
        if cancel.is_cancelled() {
            return None;
        }
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELD: Rect = Rect { x: 0.0, y: 0.0, width: 10.0, height: 10.0 };

    fn point(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    fn drawn(steps: Vec<Step>, fill: Option<u8>, pen: Option<Pen>, clip: bool) -> Bitmap {
        let item = Item { class: "", text: String::new(), steps, fill, pen, clip };
        let field = Rect { x: 2.0, y: 2.0, width: 6.0, height: 6.0 };
        let sheet = Sheet { width: FIELD.width, height: FIELD.height, field, items: vec![item] };
        draw(&sheet, 1.0, &()).unwrap()
    }

    fn ink(b: &Bitmap) -> f64 {
        b.pixels.iter().map(|p| 1.0 - f64::from(*p) / 255.0).sum()
    }

    fn square(a: f64, b: f64, back: bool) -> Vec<Step> {
        let mut all = [point(a, a), point(b, a), point(b, b), point(a, b)];
        if back {
            all.reverse();
        }
        let mut out = vec![Step::Move(all[0])];
        out.extend(all[1..].iter().map(|p| Step::Line(*p)));
        out.push(Step::Close);
        out
    }

    #[test]
    fn an_area_keeps_its_size() {
        assert!((ink(&drawn(square(1.0, 4.0, false), Some(0), None, false)) - 9.0).abs() < 1e-9);
        // Доли точки — серым
        let part = drawn(square(1.2, 3.4, false), Some(0), None, false);
        assert!((ink(&part) - 4.84).abs() < 0.03, "{}", ink(&part));
        // Дырка — контур в обратную сторону
        let ring = [square(1.0, 9.0, false), square(3.0, 7.0, true)].concat();
        assert!((ink(&drawn(ring, Some(0), None, false)) - 48.0).abs() < 1e-9);
        // Наложение дважды не считается
        let twice = [square(1.0, 5.0, false), square(3.0, 7.0, false)].concat();
        assert!((ink(&drawn(twice, Some(0), None, false)) - 28.0).abs() < 1e-9);
        // За полем — ничего
        assert!((ink(&drawn(square(0.0, 10.0, false), Some(0), None, true)) - 36.0).abs() < 1e-9);
    }

    #[test]
    fn a_line_is_a_pen_wide_and_a_dash_leaves_gaps() {
        let line = vec![Step::Move(point(1.0, 5.0)), Step::Line(point(9.0, 5.0))];
        let pen = |dash| Some(Pen { width: 2.0, dash, gray: 0 });
        assert!((ink(&drawn(line.clone(), None, pen(&[]), false)) - 16.0).abs() < 1e-9);
        // 1–3, 4–6, 7–9
        assert!((ink(&drawn(line, None, pen(&[2.0, 1.0]), false)) - 12.0).abs() < 1e-9);
        // Штрих переходит через излом
        let corner = [point(1.0, 1.0), point(5.0, 1.0), point(5.0, 9.0)];
        let steps = vec![Step::Move(corner[0]), Step::Line(corner[1]), Step::Line(corner[2])];
        let thin = Some(Pen { width: 1.0, dash: &[3.0, 3.0], gray: 0 });
        assert!((ink(&drawn(steps, None, thin, false)) - 6.0).abs() < 0.1);
        // Излом закруглён: угол не выколот
        let steps = vec![Step::Move(corner[0]), Step::Line(corner[1]), Step::Line(corner[2])];
        let wide = drawn(steps, None, Some(Pen { width: 2.0, dash: &[], gray: 0 }), false);
        assert!(wide.pixels[5] < 128, "{}", wide.pixels[5]);
    }

    /// Косая линия — той же толщины, что прямая, а излом не темнее её самой.
    #[test]
    fn a_slanted_line_keeps_its_width() {
        let pen = Some(Pen { width: 1.5, dash: &[], gray: 0 });
        let line = |all: &[Point]| {
            let mut steps = vec![Step::Move(all[0])];
            steps.extend(all[1..].iter().map(|p| Step::Line(*p)));
            ink(&drawn(steps, None, pen, false))
        };
        let slanted = line(&[point(2.0, 2.0), point(8.0, 7.0)]);
        // Углы концов сглажены: на такой короткой линии это до точки площади
        assert!((slanted - 1.5 * 61.0_f64.sqrt()).abs() < 1.0, "{slanted}");
        // Лишняя точка посреди линии ничего не меняет
        assert!(
            (line(&[point(2.0, 2.0), point(5.0, 4.5), point(8.0, 7.0)]) - slanted).abs() < 0.02
        );
        // Туда и обратно — одна линия
        assert!((line(&[point(2.0, 2.0), point(8.0, 7.0), point(2.0, 2.0)]) - slanted).abs() < 2.0);
        // Линия по краю поля обрезана по долям точки
        let edge = vec![Step::Move(point(2.0, 0.0)), Step::Line(point(2.0, 10.0))];
        assert!((ink(&drawn(edge, None, pen, true)) - 0.75 * 6.0).abs() < 0.8);
    }

    /// Штрихов может быть больше, чем кто-либо дождётся: просьбу слышно и там.
    #[test]
    fn a_stop_is_heard_between_dashes() {
        struct Now;
        impl Cancel for Now {
            fn is_cancelled(&self) -> bool {
                true
            }
        }
        let line = (vec![point(0.0, 0.0), point(1e12, 0.0)], false);
        assert!(dashed(&line, &[1.0, 1.0], 1.0, &Now).is_empty());
    }

    /// Просьба пришла посреди длинной линии: она не дорисовывается.
    #[test]
    fn a_stop_is_heard() {
        struct Later(std::sync::atomic::AtomicU32);
        impl Cancel for Later {
            fn is_cancelled(&self) -> bool {
                self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= 5
            }
        }
        let zigzag = (0..1000).map(|i| point(f64::from(i % 10), f64::from(i % 7)));
        let steps =
            zigzag.enumerate().map(|(i, p)| if i == 0 { Step::Move(p) } else { Step::Line(p) });
        let pen = Some(Pen { width: 1.0, dash: &[], gray: 0 });
        let item = Item {
            class: "",
            text: String::new(),
            steps: steps.collect(),
            fill: None,
            pen,
            clip: false,
        };
        let sheet = Sheet { width: 10.0, height: 10.0, field: FIELD, items: vec![item] };
        let later = Later(0.into());
        assert!(draw(&sheet, 1.0, &later).is_none());
        assert!(later.0.into_inner() < 10);
    }
}
