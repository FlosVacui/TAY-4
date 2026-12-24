//! Точки, прямоугольники и отрезки. Только + − × ÷ и сравнения: биты одни на
//! всех ОС (ADR-0002, правило 1).

/// Точка поля.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// Вправо.
    pub x: f64,
    /// Вниз.
    pub y: f64,
}

/// Прямоугольник со сторонами вдоль осей.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// Левый край.
    pub x: f64,
    /// Верхний край.
    pub y: f64,
    /// Ширина.
    pub width: f64,
    /// Высота.
    pub height: f64,
}

/// Отрезок от `a` до `b`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Segment {
    pub(crate) a: Point,
    pub(crate) b: Point,
}

impl Rect {
    pub(crate) fn right(&self) -> f64 {
        self.x + self.width
    }

    pub(crate) fn bottom(&self) -> f64 {
        self.y + self.height
    }

    /// Раздвинуть все стороны на `by`.
    pub(crate) fn grow(&self, by: f64) -> Self {
        let (width, height) = (self.width + 2.0 * by, self.height + 2.0 * by);
        Self { x: self.x - by, y: self.y - by, width, height }
    }

    /// Общая площадь есть; касание краем — ещё не наложение.
    pub(crate) fn overlaps(&self, other: &Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    /// Лежит ли целиком внутри `outer`.
    pub(crate) fn inside(&self, outer: &Self) -> bool {
        self.x >= outer.x
            && self.y >= outer.y
            && self.right() <= outer.right()
            && self.bottom() <= outer.bottom()
    }

    /// Квадрат расстояния до точки; внутри — ноль.
    pub(crate) fn far2(&self, p: Point) -> f64 {
        let dx = (self.x - p.x).max(p.x - self.right()).max(0.0);
        let dy = (self.y - p.y).max(p.y - self.bottom()).max(0.0);
        dx * dx + dy * dy
    }

    /// Проходит ли отрезок внутри; касание краем — нет.
    pub(crate) fn cut_by(&self, s: &Segment) -> bool {
        let (left, right) = if s.a.x < s.b.x { (s.a.x, s.b.x) } else { (s.b.x, s.a.x) };
        let (top, bottom) = if s.a.y < s.b.y { (s.a.y, s.b.y) } else { (s.b.y, s.a.y) };
        if right <= self.x || left >= self.right() || bottom <= self.y || top >= self.bottom() {
            return false;
        }
        // Рамки пересеклись: отрезок мимо, только если все углы по одну его сторону
        let (dx, dy) = (s.b.x - s.a.x, s.b.y - s.a.y);
        let side = |x: f64, y: f64| dx * (y - s.a.y) - dy * (x - s.a.x);
        let corners = [
            side(self.x, self.y),
            side(self.right(), self.y),
            side(self.x, self.bottom()),
            side(self.right(), self.bottom()),
        ];
        // Точка внутри: длина нулевая, стороны у неё нет
        let point = dx == 0.0 && dy == 0.0;
        point || !(corners.iter().all(|c| *c >= 0.0) || corners.iter().all(|c| *c <= 0.0))
    }
}

/// Поворот от `u` к `v`.
pub(crate) fn cross(u: Point, v: Point) -> f64 {
    u.x * v.y - u.y * v.x
}

impl Segment {
    pub(crate) fn along(&self) -> Point {
        Point { x: self.b.x - self.a.x, y: self.b.y - self.a.y }
    }

    /// Общая точка, если отрезки пересекаются или касаются. Параллельные не
    /// пересекаются никогда: их ловит проверка «вдоль линии».
    pub(crate) fn meet(&self, other: &Self) -> Option<Point> {
        let (u, v) = (self.along(), other.along());
        let turn = cross(u, v);
        if turn == 0.0 {
            return None;
        }
        let gap = Point { x: other.a.x - self.a.x, y: other.a.y - self.a.y };
        let (t, s) = (cross(gap, v) / turn, cross(gap, u) / turn);
        let on = |k: f64| (0.0..=1.0).contains(&k);
        (on(t) && on(s)).then_some(Point { x: self.a.x + t * u.x, y: self.a.y + t * u.y })
    }

    /// Угол между отрезками меньше 30°.
    pub(crate) fn level_with(&self, other: &Self) -> bool {
        let (u, v) = (self.along(), other.along());
        let turn = cross(u, v);
        turn * turn < 0.25 * (u.x * u.x + u.y * u.y) * (v.x * v.x + v.y * v.y)
    }

    /// Квадрат расстояния до точки.
    pub(crate) fn far2(&self, p: Point) -> f64 {
        let u = self.along();
        let to = Point { x: p.x - self.a.x, y: p.y - self.a.y };
        let long = u.x * u.x + u.y * u.y;
        let t = if long > 0.0 { ((to.x * u.x + to.y * u.y) / long).clamp(0.0, 1.0) } else { 0.0 };
        let (dx, dy) = (to.x - t * u.x, to.y - t * u.y);
        dx * dx + dy * dy
    }

    /// Рамка отрезка.
    pub(crate) fn frame(&self) -> Rect {
        let (x, y) = (self.a.x.min(self.b.x), self.a.y.min(self.b.y));
        Rect { x, y, width: (self.a.x - self.b.x).abs(), height: (self.a.y - self.b.y).abs() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(x0: f64, y0: f64, x1: f64, y1: f64) -> Segment {
        Segment { a: Point { x: x0, y: y0 }, b: Point { x: x1, y: y1 } }
    }

    const BOX: Rect = Rect { x: 10.0, y: 10.0, width: 20.0, height: 10.0 };

    #[test]
    fn a_segment_cuts_a_box() {
        assert!(BOX.cut_by(&seg(0.0, 15.0, 40.0, 15.0)), "насквозь");
        assert!(BOX.cut_by(&seg(12.0, 12.0, 13.0, 13.0)), "внутри");
        assert!(BOX.cut_by(&seg(12.0, 12.0, 12.0, 12.0)), "точка внутри");
        assert!(BOX.cut_by(&seg(5.0, 15.0, 15.0, 5.0 + 1e-6)), "угол срезан");
        assert!(!BOX.cut_by(&seg(5.0, 14.0, 14.0, 5.0)), "рамки общие, угол цел");
        assert!(!BOX.cut_by(&seg(0.0, 10.0, 40.0, 10.0)), "по краю");
        assert!(!BOX.cut_by(&seg(0.0, 0.0, 5.0, 40.0)), "мимо");
    }

    #[test]
    fn segments_meet_or_run_along() {
        let a = seg(0.0, 0.0, 10.0, 0.0);
        assert_eq!(a.meet(&seg(5.0, -5.0, 5.0, 5.0)), Some(Point { x: 5.0, y: 0.0 }));
        assert_eq!(a.meet(&seg(15.0, -5.0, 15.0, 5.0)), None);
        assert_eq!(a.meet(&seg(2.0, 0.0, 8.0, 0.0)), None);
        assert!(a.level_with(&seg(0.0, 1.0, 10.0, 6.0)), "27°");
        assert!(!a.level_with(&seg(0.0, 1.0, 10.0, 7.0)), "31°");
        assert_eq!(a.far2(Point { x: 13.0, y: 4.0 }), 25.0);
    }

    #[test]
    fn boxes_touch_without_overlap() {
        assert!(!BOX.overlaps(&Rect { x: 30.0, ..BOX }));
        assert!(BOX.overlaps(&Rect { x: 29.0, ..BOX }));
        assert!(BOX.inside(&BOX) && !BOX.grow(1.0).inside(&BOX));
        assert_eq!(BOX.far2(Point { x: 33.0, y: 24.0 }), 25.0);
    }
}
