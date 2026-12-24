//! Все решения D(jω) + N(a)·B(jω) = 0 с доказательством полноты (М-K-042).
//!
//! Уравнение берётся без деления: у полюса канала и на бесконечной амплитуде
//! это обычная точка. Область делится на прямоугольники «отрезок частот ×
//! отрезок амплитуд». На каждом по границам значения и производных доказывается
//! одно из двух:
//! - решения нет: ноль не попадает в границы левой части;
//! - решение не больше одного: якобиан не обращается в нуль. Тогда его находит
//!   метод Ньютона, а существование подтверждает интервальный шаг Ньютона.
//!
//! Иначе прямоугольник делится. Место, где деление уже ничего не даёт (касание
//! кривых, исчерпанный бюджет), возвращается областью [`Region`].

use super::describing::{Describing, Piece};
use super::interval::{Civ, Iv};
use super::{Cause, Cycle, Cycles, Region};
use crate::cancel::Cancel;
use crate::complex::Complex;
use crate::error::{Error, Result};
use crate::freq::{Arcs, Channel, RealPlaces};
use crate::math::{exp, ldexp, ln};

/// Проверок прямоугольника на один участок частот и на весь поиск.
const STRIP_BUDGET: usize = 10_000;
/// То же для первого участка, который тянется до нулевой частоты.
const ORIGIN_BUDGET: usize = 60_000;
const TOTAL_BUDGET: usize = 200_000;
/// Прибавка к бюджету всего поиска за каждое найденное решение: у канала с
/// запаздыванием их сотни.
const ROOT_BUDGET: usize = 1_000;
/// После стольких найденных решений поиск останавливается: у канала с
/// запаздыванием их бывает сколько угодно, и дальние никому не нужны.
const MAX_ROOTS: usize = 1_200;
/// Доля, на которую проверяемый прямоугольник шире своего: решение на границе
/// лежит внутри обоих соседей.
const MARGIN: f64 = 0.1;
/// Вариация левой части меньше стольких её ошибок: деление ничего не даст.
const NOISE: f64 = 32.0;
/// То же у семейства каналов: его ошибка — разброс самих систем, и делить
/// участок стоит, пока вариация с ней сравнима.
const FAMILY_NOISE: f64 = 0.25;

/// Линейная часть: одна или множество, для которого доказывается отсутствие
/// решений.
#[derive(Clone, Copy)]
pub(super) enum Plant<'a> {
    One(&'a Channel),
    /// Все смеси (1 − s)·first + s·second сторон двух каналов.
    Between(&'a Channel, &'a Channel),
}

impl Plant<'_> {
    fn arcs(&self, lo: f64, hi: f64, precise: bool) -> Option<Arcs> {
        match self {
            Self::One(ch) => ch.arcs(lo, hi, precise),
            Self::Between(a, b) => Some(a.arcs(lo, hi, precise)?.between(b.arcs(lo, hi, precise)?)),
        }
    }

    fn ends(&self) -> [&Channel; 2] {
        match self {
            Self::One(a) => [a, a],
            Self::Between(a, b) => [a, b],
        }
    }
}

/// Кусок амплитуд в прямоугольнике.
#[derive(Clone, Copy, Debug)]
struct Side {
    piece: usize,
    lo: f64,
    hi: f64,
}

/// Подтверждённое решение.
#[derive(Clone, Copy, Debug)]
struct Root {
    piece: usize,
    t: f64,
    t_error: f64,
    omega: f64,
    omega_error: f64,
}

/// Что известно о прямоугольнике.
enum Answer {
    /// Решений нет.
    Empty,
    Found(Root),
    /// Решение есть, но амплитуда неотличима от бесконечной (у полинома — от
    /// нулевой): контур и без нелинейности на границе устойчивости.
    Edge(Root),
    /// Нужно делить: вклад амплитуды и частоты в вариацию.
    Split(f64, f64),
    /// Левая часть неотличима от нуля.
    Noise,
}

pub(super) struct Search<'a> {
    plant: Plant<'a>,
    law: &'a Describing,
    cancel: &'a dyn Cancel,
    roots: Vec<Root>,
    regions: Vec<Region>,
    /// Где D/B бывает вещественным: у кусков с вещественным N решения только там.
    real: (f64, f64),
    /// D/B вещественно на всех частотах.
    always_real: bool,
    /// Ниже этой частоты стороны канала ведут себя как свои младшие члены.
    slow: f64,
    /// Полюсы и нули канала на оси, ω ≥ 0.
    poles: Vec<f64>,
    zeros: Vec<f64>,
    /// Доказывается только отсутствие: первое сомнение прекращает поиск.
    strict: bool,
}

/// Диапазон поиска.
struct Span {
    /// Ниже этой частоты доказательства может не быть.
    floor: f64,
    /// Начало октав.
    step: f64,
    /// Ниже `from` решений нет доказуемо.
    from: f64,
    to: f64,
    /// Выше `to` решений нет доказуемо.
    closed: bool,
    /// Наибольшая ширина участка: поворот задержки на 8 рад.
    width: f64,
}

impl<'a> Search<'a> {
    pub(super) fn new(
        plant: Plant<'a>,
        law: &'a Describing,
        strict: bool,
        cancel: &'a dyn Cancel,
    ) -> Self {
        let [a, b] = plant.ends();
        let ((mut poles, mut zeros), mut real) = (a.axis_zeros(), (0.0, f64::INFINITY));
        if let Plant::Between(..) = plant {
            // общий для всех смесей нуль виден только в начале координат
            let other = b.axis_zeros();
            let origin = |x: &mut Vec<f64>, y: &[f64]| x.retain(|&w| w == 0.0 && y.contains(&0.0));
            origin(&mut poles, &other.0);
            origin(&mut zeros, &other.1);
        } else {
            real = match a.real_places() {
                Some(RealPlaces::Within(lo, hi)) => (lo * (1.0 - 1e-6), hi * (1.0 + 1e-6)),
                Some(RealPlaces::Nowhere) => (f64::INFINITY, f64::INFINITY),
                Some(RealPlaces::Everywhere) => real,
                None => (a.quiet_origin(), f64::INFINITY),
            };
        }
        let always_real =
            !matches!(plant, Plant::Between(..)) && a.real_places() == Some(RealPlaces::Everywhere);
        let slowest = [a, b].into_iter().filter_map(|c| c.root_scale()).map(|r| r.0);
        let delay = a.longest_delay().max(b.longest_delay());
        let slow = slowest.fold(1.0 / delay, f64::min) / 1024.0;
        let (roots, regions) = (Vec::new(), Vec::new());
        Self { plant, law, cancel, roots, regions, real, always_real, slow, poles, zeros, strict }
    }

    fn span(&self, up_to: f64) -> Span {
        let [a, b] = self.plant.ends();
        let largest = self.law.largest();
        let mut edge = a.dominated_beyond(b, largest);
        let mut from = 0.0;
        if self.law.is_real() {
            from = self.real.0;
            if self.real.1.is_finite() {
                edge = Some(edge.map_or(self.real.1, |e| e.min(self.real.1)));
            }
        }
        let closed = edge.is_some_and(|e| e <= up_to);
        let to = edge.filter(|_| closed).unwrap_or(up_to);
        // у канала без корней и задержек масштаб — сам верхний край
        let step = self.slow.min(ldexp(to, -10));
        let width = 8.0 / a.longest_delay().max(b.longest_delay());
        Span { floor: ldexp(step, -10), step, from, to, closed, width }
    }

    /// Поиск на (0; `up_to`]. Ответ — проверенный диапазон; `None` — только при
    /// `strict`: отсутствие решений не доказано.
    ///
    /// # Errors
    /// [`Error::Cancelled`].
    pub(super) fn run(&mut self, up_to: f64) -> Result<Option<(f64, f64)>> {
        if self.law.is_real() && self.real.0 == f64::INFINITY {
            return Ok(Some((0.0, f64::INFINITY)));
        }
        let span = self.span(up_to);
        let mut total = 0;
        let mut origin = 0.0_f64;
        let mut lo = span.from;
        while lo < span.to {
            let hi = if lo == 0.0 { span.step } else { (2.0 * lo).min(lo + span.width) };
            let hi = hi.min(span.to);
            let found = self.roots.len();
            // при огромной задержке участок короче разряда самой частоты
            let stuck = hi <= lo;
            if stuck || total > TOTAL_BUDGET + ROOT_BUDGET * found || found > MAX_ROOTS {
                self.unresolved(lo, span.to, None, Cause::Budget);
                break;
            }
            total += self.strip(lo, hi, span.floor, &mut origin)?;
            if self.strict && !(self.regions.is_empty() && self.roots.is_empty()) {
                return Ok(None);
            }
            lo = hi;
        }
        let to = if span.closed { f64::INFINITY } else { span.to };
        let doubt = origin > 0.0 || !span.closed || !self.regions.is_empty();
        if self.strict && doubt {
            return Ok(None);
        }
        Ok(Some((origin, to)))
    }

    /// Один участок частот со всеми амплитудами. Ответ — сколько проверок ушло.
    fn strip(&mut self, lo: f64, hi: f64, floor: f64, origin: &mut f64) -> Result<usize> {
        let sides = self.law.pieces().iter().enumerate();
        let all: Vec<Side> = sides.map(|(piece, p)| Side { piece, lo: p.lo, hi: p.hi }).collect();
        let budget = if lo == 0.0 { ORIGIN_BUDGET } else { STRIP_BUDGET };
        let mut nodes = vec![(lo, hi, all)];
        let mut used = 0;
        while let Some((a, b, mut work)) = nodes.pop() {
            if self.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            // на узком участке f64 теряет цифры раньше, чем кончается деление
            let mut precise = b - a < ldexp(b, -20);
            let wide = MARGIN * (b - a);
            let plant = self.plant;
            let get = |precise| plant.arcs(a - wide, b + wide, precise);
            let Some(mut arcs) = get(precise) else {
                self.unresolved(a, b, None, Cause::Unresolved);
                continue;
            };
            let mut keep: Vec<Side> = Vec::new();
            while let Some(side) = work.pop() {
                used += 1;
                if used > budget {
                    // остаток участка — одной областью
                    keep.push(side);
                    keep.append(&mut work);
                    let left = nodes.drain(..).chain([(a, b, keep)]);
                    let left: Vec<_> = left.collect();
                    for (a, b, sides) in left {
                        for s in sides {
                            self.unresolved(a, b, Some(s), Cause::Budget);
                        }
                    }
                    return Ok(used);
                }
                let narrow = side.hi - side.lo
                    <= ldexp(side.hi + side.lo, -44)
                        .max(ldexp(self.law.pieces()[side.piece].hi, -90));
                match self.check(&side, &arcs, a, b) {
                    Answer::Empty => {}
                    Answer::Found(root) => self.roots.push(root),
                    Answer::Edge(r) => {
                        let piece = &self.law.pieces()[r.piece];
                        self.regions.push(Region {
                            omega: (r.omega - r.omega_error, r.omega + r.omega_error),
                            amplitude: piece.amplitudes(Iv::new(0.0, r.t.abs() + r.t_error)),
                            cause: Cause::Unresolved,
                        });
                    }
                    Answer::Noise if !precise => {
                        // тот же прямоугольник в double-double
                        precise = true;
                        if let Some(x) = get(true) {
                            arcs = x;
                        }
                        work.push(side);
                    }
                    Answer::Noise => {
                        self.unresolved(a, b, Some(side), Cause::Unresolved);
                    }
                    Answer::Split(t, w) => {
                        let flat = self.law.pieces()[side.piece].is_flat();
                        let thin = b - a <= ldexp(b, -44);
                        if !flat && !narrow && (t >= w || thin) {
                            let middle = 0.5 * side.lo + 0.5 * side.hi;
                            work.push(Side { lo: middle, ..side });
                            work.push(Side { hi: middle, ..side });
                        } else if thin {
                            self.unresolved(a, b, Some(side), Cause::Unresolved);
                        } else if a == 0.0 && b <= floor {
                            *origin = origin.max(b);
                        } else {
                            keep.push(side);
                        }
                    }
                }
                if self.strict && !(self.regions.is_empty() && self.roots.is_empty()) {
                    return Ok(used);
                }
            }
            if !keep.is_empty() {
                let middle = 0.5 * a + 0.5 * b;
                nodes.push((middle, b, keep.clone()));
                nodes.push((a, middle, keep));
            }
        }
        Ok(used)
    }

    fn unresolved(&mut self, a: f64, b: f64, side: Option<Side>, cause: Cause) {
        let piece = side.map(|s| &self.law.pieces()[s.piece]);
        let amplitude = side
            .zip(piece)
            .map_or((0.0, f64::INFINITY), |(s, p)| p.amplitudes(Iv::new(s.lo, s.hi)));
        // при вещественных N и D/B решения идут сплошной линией
        let line = self.always_real && piece.is_none_or(Piece::is_real);
        let cause = if line { Cause::Continuum } else { cause };
        self.regions.push(Region { omega: (a, b), amplitude, cause });
    }

    /// Разбор прямоугольника: участок частот [a; b] и отрезок параметра.
    fn check(&self, side: &Side, arcs: &Arcs, a: f64, b: f64) -> Answer {
        let piece = &self.law.pieces()[side.piece];
        let real = piece.is_real();
        // D/B = −N: вещественное вещественному или комплексное комплексному
        if (real && (b <= self.real.0 || a >= self.real.1))
            || (!real && self.always_real)
            || self.is_quiet_corner(piece, side, b)
        {
            return Answer::Empty;
        }
        let width = side.hi - side.lo;
        let wide = Iv::new(
            side.lo - MARGIN * width,
            // дальше последнего порога N не определён
            (side.hi + MARGIN * width).min(piece.hi),
        );
        let (den, num) = (&arcs.den, &arcs.num);
        let g = piece.enclose(wide);
        let p = g.p;
        let d = Civ::disk(den.center, den.blur() + den.spread);
        let n = Civ::disk(num.center, num.blur() + num.spread);
        if !d.scale(g.r).add(n.mul(p)).has_zero() {
            return Answer::Empty;
        }
        // по модулям: поворот задержки на широком участке неизвестен
        let far = |z: Complex, r: f64| ((z.abs() - r) * (1.0 - 1e-14)).max(0.0);
        let near = |z: Complex, r: f64| (z.abs() + r) * (1.0 + 1e-14);
        let low = |x: &crate::freq::Arc| far(x.center, x.blur() + x.spread);
        let top = |x: &crate::freq::Arc| near(x.center, x.blur() + x.spread);
        if low(den) * g.r.bottom() > top(num) * p.top() * (1.0 + 1e-14)
            || low(num) * p.bottom() > top(den) * g.r.top() * (1.0 + 1e-14)
        {
            return Answer::Empty;
        }
        let (Some(ds), Some(ns)) = (den.slope, num.slope) else {
            return Answer::Split(0.0, f64::INFINITY);
        };
        // F(t, h) = F₀ + Jₜ·Δt + Jₕ·Δh, производные — границы на всём участке
        let t0 = 0.5 * side.lo + 0.5 * side.hi;
        let g0 = piece.enclose(Iv::point(t0));
        let (d0, n0) = (Civ::disk(den.center, den.error), Civ::disk(num.center, num.error));
        let f0 = d0.scale(g0.r).add(n0.mul(g0.p));
        let jt = d.scale(g.dr).add(n.mul(g.dp));
        let jh = Civ::disk(ds.0, ds.1).scale(g.r).add(Civ::disk(ns.0, ns.1).mul(p));
        let (dt, dh) = (wide.sub(Iv::point(t0)), Iv::new(-arcs.rho, arcs.rho));
        // разброс смеси каналов в центре: отрезок ±swing, общий для сторон
        let swing = den.swing * g0.r.middle() + num.swing * g0.p.middle();
        for direction in [jh.middle(), jt.middle(), swing] {
            // вдоль этого направления вклад одной переменной (или параметра
            // смеси) почти целиком в вещественной части: мнимая — кривизна
            let size = direction.abs();
            if !(size > 0.0 && size.is_finite()) {
                continue;
            }
            let e = Civ::point(direction.conj() * (1.0 / size));
            let turned = f0.mul(e).add(jt.mul(e).scale(dt)).add(jh.mul(e).scale(dh));
            let s = swing * direction.conj() * (1.0 / size);
            let pad = 1e-14 * swing.abs();
            let own = Civ {
                re: Iv::around(0.0, s.re.abs() + pad),
                im: Iv::around(0.0, s.im.abs() + pad),
            };
            let turned = if self.strict { turned.add(own) } else { turned };
            if !turned.has_zero() {
                return Answer::Empty;
            }
        }
        let half = arcs.rho * arcs.unit;
        let reach = Iv::new(arcs.middle - half, arcs.middle + half);
        let (far_end, threshold) = self.trivial(piece, wide, reach);
        // У порога производная N по амплитуде бесконечна или ноль. Но F линейна
        // по самому N: корень (N, ω) на участке не больше одного, и это N = 0
        if threshold && real && !n.cross(jh).has_zero() {
            return Answer::Empty;
        }
        let det = jt.cross(jh);
        if !det.has_zero() {
            // решение на участке не больше одного
            if far_end || threshold {
                return Answer::Empty;
            }
            let whole = f0.add(Civ::disk(Complex::ZERO, swing.abs() * (1.0 + 1e-14)));
            let whole = if self.strict { whole } else { f0 };
            let t = Iv::point(t0).sub(whole.cross(jh).div(det));
            let h = jt.cross(whole).div(det).neg();
            let own = Iv::new(side.lo, side.hi);
            let half = arcs.rho / (1.0 + 2.0 * MARGIN) * (1.0 + 1e-9);
            let apart = |x: Iv, y: Iv| x.hi < y.lo || x.lo > y.hi;
            if apart(t, own) || apart(h, Iv::new(-half, half)) {
                return Answer::Empty;
            }
            if !self.strict
                && let Some(answer) = self.settle(side, (a, b), wide, reach, t0, arcs.middle)
            {
                return answer;
            }
        }
        let error = |x: Iv| 0.5 * (x.hi - x.lo);
        let noise = error(f0.re).max(error(f0.im)) + swing.abs();
        let (st, sh) = (jt.top() * 0.5 * width, jh.top() * arcs.rho);
        // у порога производная бесконечна, а изменение самого N конечно
        let change = top(den) * error(g.r) + top(num) * error(p.re).max(error(p.im));
        let st = if piece.is_flat() { 0.0 } else { st.min(2.0 * change) };
        let limit = if self.strict { FAMILY_NOISE } else { NOISE };
        if st + sh <= limit * noise { Answer::Noise } else { Answer::Split(st, sh) }
    }

    /// Известные корни уравнения, которые не автоколебания, есть ли они на
    /// участке: полюс канала на оси при N = 0 — на бесконечной амплитуде или на
    /// пороге срабатывания — и нуль канала при N = ∞.
    fn trivial(&self, piece: &Piece, wide: Iv, reach: Iv) -> (bool, bool) {
        let within = |x: &[f64]| x.iter().any(|&w| reach.contains(w));
        let far_end = wide.lo <= 0.0
            && ((piece.vanishes() && within(&self.poles))
                || (piece.diverges() && within(&self.zeros)));
        let threshold = wide.hi >= piece.hi && piece.starts_from_zero() && within(&self.poles);
        (far_end, threshold)
    }

    /// Угол области, где ω → 0 вместе с N → 0 (бесконечная амплитуда или порог
    /// срабатывания у канала с интеграторами): доказано ли, что решений в нём
    /// нет.
    ///
    /// Равенство D/B = −N там проверяется по направлениям. Оба вектора при
    /// подходе к углу прижимаются к осям: D/B ~ (jω)^m отходит от оси на угол
    /// порядка ω, а N — порядка t или, у порога люфта, √σ. Если оси разные,
    /// решений нет. Если ось одна, отклонения сравниваются там, где модули
    /// равны: ближе к углу большее из них обгоняет меньшее ещё сильнее.
    fn is_quiet_corner(&self, piece: &Piece, side: &Side, b: f64) -> bool {
        if b > self.slow || piece.is_real() || matches!(self.plant, Plant::Between(..)) {
            return false;
        }
        let far_end = side.lo == 0.0 && piece.vanishes();
        let threshold = side.hi == piece.hi && piece.starts_from_zero();
        let [ch, _] = self.plant.ends();
        let order = -ch.order_at_zero();
        if !(far_end || threshold) || order < 1 {
            return false;
        }
        let n = piece.enclose(Iv::point(if far_end { side.hi } else { side.lo }));
        let target = -n.p.middle();
        let ratio = |w: f64| {
            let (d, b) = ch.sides_at(w);
            (d / b).to_f64()
        };
        let (near, tiny) = (ratio(b), ratio(ldexp(b, -10)));
        let ((q0, d0), (q1, d1), (qn, dn)) = (axis(near), axis(tiny), axis(target));
        // ведущий член уже решает: отклонение мало и убывает вместе с ω
        // N у бесконечной амплитуды прижат к вещественной оси, у порога люфта — к
        // мнимой, и отклонение растёт с удалением от угла
        let limit = if far_end { qn % 2 == 0 } else { qn % 2 == 1 };
        if !(d0 < 0.1 && dn < 0.1 && limit && q0 == q1 && d1 <= 0.01 * d0) {
            return false;
        }
        if q0 != qn {
            return true;
        }
        // Точка области, где модули равны и которая дальше всех от угла: или на
        // краю по амплитуде, или на верхней частоте. Во втором случае N берётся
        // ближе к углу; у порога его отклонение убывает как √σ, модуль — как σ
        let scale = target.abs() / near.abs();
        let omega = b * exp(ln(scale) / f64::from(order)).min(1.0);
        let (_, dq) = axis(ratio(omega));
        if far_end {
            order >= 2 && dq >= 3.0 * dn
        } else {
            order == 1 && dn * (1.0 / scale).min(1.0).sqrt() >= 3.0 * dq
        }
    }

    /// Единственное возможное решение прямоугольника: найти и подтвердить.
    /// `None` — не вышло, прямоугольник надо делить.
    fn settle(
        &self,
        side: &Side,
        (a, b): (f64, f64),
        wide: Iv,
        reach: Iv,
        t0: f64,
        omega0: f64,
    ) -> Option<Answer> {
        let piece = &self.law.pieces()[side.piece];
        let (t, omega) = self.newton(piece, wide, reach, t0, omega0)?;
        let (t_error, omega_error) = self.confirm(piece, t, omega, wide.hi - wide.lo)?;
        if !(wide.contains(t) && reach.contains(omega)) {
            return None;
        }
        let root = Root { piece: side.piece, t, t_error, omega, omega_error };
        // решение соседа: здесь другого нет
        if t < side.lo - t_error
            || t > side.hi + t_error
            || omega < a - omega_error
            || omega > b + omega_error
        {
            return Some(Answer::Empty);
        }
        // N(a) = 0 на полюсе канала: амплитуда не определена
        let pole =
            || self.poles.iter().any(|w| (w - omega).abs() <= omega_error + ldexp(omega, -49));
        if self.law.at(piece.amplitude(t)).is_none() && pole() {
            return Some(Answer::Empty);
        }
        Some(if t <= t_error { Answer::Edge(root) } else { Answer::Found(root) })
    }

    /// Значение и производные левой части в точке: (F, ∂F/∂t, ∂F/∂ω).
    fn point(&self, piece: &Piece, t: f64, omega: f64, r: f64) -> Option<[Complex; 3]> {
        let arcs = self.plant.arcs(omega - r, omega + r, true)?;
        let g = piece.enclose(Iv::point(t));
        let (p, dp) = (g.p.middle(), g.dp.middle());
        let (k, dk) = (g.r.middle(), g.dr.middle());
        let (d, n) = (arcs.den.center, arcs.num.center);
        let (ds, ns) = (arcs.den.slope?.0, arcs.num.slope?.0);
        let value = [d * k + n * p, d * dk + n * dp, (ds * k + ns * p) * (1.0 / arcs.unit)];
        value.iter().all(|z| z.is_finite()).then_some(value)
    }

    fn newton(
        &self,
        piece: &Piece,
        wide: Iv,
        reach: Iv,
        t0: f64,
        omega0: f64,
    ) -> Option<(f64, f64)> {
        let (mut t, mut omega) = (t0, omega0);
        let (span_t, span_w) = (wide.hi - wide.lo, reach.hi - reach.lo);
        let mut last = f64::INFINITY;
        for _ in 0..40 {
            let r = ldexp(omega.abs().max(span_w), -26);
            let [f, jt, jw] = self.point(piece, t, omega, r)?;
            let cross = |a: Complex, b: Complex| a.re * b.im - a.im * b.re;
            let det = cross(jt, jw);
            let (dt, dw) = (-cross(f, jw) / det, -cross(jt, f) / det);
            if !(dt.is_finite() && dw.is_finite()) {
                return None;
            }
            (t, omega) = ((t + dt).min(piece.hi), omega + dw);
            let outside = |x: f64, i: Iv, span: f64| x < i.lo - span || x > i.hi + span;
            if outside(t, wide, span_t) || outside(omega, reach, span_w) {
                return None;
            }
            // шаг в долях прямоугольника; дальше он не убывает из-за округлений
            let step = (dt / span_t).abs().max((dw / span_w).abs());
            if step == 0.0 || (step < 1e-6 && step >= 0.5 * last) {
                break;
            }
            last = step;
        }
        Some((t, omega))
    }

    /// Интервальный шаг Ньютона вокруг найденной точки: решение существует, и
    /// ошибки обеих координат.
    fn confirm(&self, piece: &Piece, t: f64, omega: f64, span: f64) -> Option<(f64, f64)> {
        let size = t.abs().max(ldexp(span, -20));
        for k in [-48, -45, -42, -38, -34, -30, -26, -22, -18, -14] {
            let (rt, rw) = (ldexp(size, k), ldexp(omega.abs(), k));
            let Some(arcs) = self.plant.arcs(omega - rw, omega + rw, true) else { continue };
            let (Some(ds), Some(ns)) = (arcs.den.slope, arcs.num.slope) else { continue };
            let around = Iv::around(t, rt);
            let (g, g0) = (piece.enclose(around), piece.enclose(Iv::point(t)));
            let disk = |x: &crate::freq::Arc| Civ::disk(x.center, x.error + x.spread);
            let f0 = Civ::disk(arcs.den.center, arcs.den.error)
                .scale(g0.r)
                .add(Civ::disk(arcs.num.center, arcs.num.error).mul(g0.p));
            let jt = disk(&arcs.den).scale(g.dr).add(disk(&arcs.num).mul(g.dp));
            let jh = Civ::disk(ds.0, ds.1).scale(g.r).add(Civ::disk(ns.0, ns.1).mul(g.p));
            let det = jt.cross(jh);
            if det.has_zero() {
                continue;
            }
            let step_t = f0.cross(jh).div(det);
            let step_h = jt.cross(f0).div(det);
            if step_t.is_inside(Iv::new(-rt, rt)) && step_h.is_inside(Iv::new(-arcs.rho, arcs.rho))
            {
                let round = |x: f64| ldexp(x.abs(), -52);
                return Some((step_t.top() + round(t), step_h.top() * arcs.unit + round(omega)));
            }
        }
        None
    }

    /// Ответ поиска: одно решение соседних прямоугольников — одно, области
    /// слиты.
    pub(super) fn finish(mut self, checked: (f64, f64)) -> Cycles {
        let pieces = self.law.pieces();
        let mut found: Vec<Cycle> = Vec::new();
        self.roots.sort_by(|a, b| a.omega.total_cmp(&b.omega).then(a.t.total_cmp(&b.t)));
        for r in &self.roots {
            let piece = &pieces[r.piece];
            let amplitude = piece.amplitude(r.t);
            let (lo, hi) = piece.amplitudes(Iv::new(r.t - r.t_error, r.t + r.t_error));
            let amplitude_error = (amplitude - lo).max(hi - amplitude);
            let same = |c: &Cycle| {
                (c.omega - r.omega).abs() <= 2.0 * (c.omega_error + r.omega_error)
                    && (c.amplitude - amplitude).abs()
                        <= 2.0 * (c.amplitude_error + amplitude_error)
            };
            if found.iter().rev().any(same) {
                continue;
            }
            let g = piece.enclose(Iv::point(r.t));
            let gain = self.law.at(amplitude);
            found.push(Cycle {
                amplitude,
                amplitude_error,
                omega: r.omega,
                omega_error: r.omega_error,
                gain: gain.unwrap_or_else(|| g.p.middle() * (1.0 / g.r.middle())),
            });
        }
        found.sort_by(|a, b| a.omega.total_cmp(&b.omega).then(a.amplitude.total_cmp(&b.amplitude)));
        let unresolved = merged(core::mem::take(&mut self.regions));
        Cycles { found, unresolved, checked }
    }
}

/// Ближайшая полуось (номер четверти) и тангенс отклонения от неё.
fn axis(z: Complex) -> (u8, f64) {
    if z.re.abs() >= z.im.abs() {
        (if z.re > 0.0 { 0 } else { 2 }, (z.im / z.re).abs())
    } else {
        (if z.im > 0.0 { 1 } else { 3 }, (z.re / z.im).abs())
    }
}

/// Сливает соприкасающиеся области в охватывающие.
fn merged(mut regions: Vec<Region>) -> Vec<Region> {
    regions.sort_by(|a, b| a.omega.0.total_cmp(&b.omega.0));
    let touch = |a: (f64, f64), b: (f64, f64)| {
        let slack = 1e-9 * a.1.min(b.1);
        a.0 <= b.1 + slack && b.0 <= a.1 + slack
    };
    let mut out: Vec<Region> = Vec::new();
    for mut r in regions {
        // слитая область может коснуться и других
        while let Some(i) = out.iter().rposition(|o: &Region| {
            touch(o.omega, r.omega) && touch(o.amplitude, r.amplitude) && o.cause == r.cause
        }) {
            let o = out.swap_remove(i);
            let hull = |a: (f64, f64), b: (f64, f64)| (a.0.min(b.0), a.1.max(b.1));
            r.omega = hull(o.omega, r.omega);
            r.amplitude = hull(o.amplitude, r.amplitude);
        }
        out.push(r);
    }
    out.sort_by(|a, b| {
        a.omega.0.total_cmp(&b.omega.0).then(a.amplitude.0.total_cmp(&b.amplitude.0))
    });
    out
}
