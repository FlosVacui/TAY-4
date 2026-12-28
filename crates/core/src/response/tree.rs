//! Дерево скоплений: какие полюсы считать вместе (М-K-082).
//!
//! Лист — один полюс (простой, кратный или неразделённый). Узел — скопление
//! соседних. У узла два представления вклада: своё разложение по степеням t
//! ([`Moments`]) и сумма вкладов ветвей. Первое точнее, пока полюсы не успели
//! разойтись по времени, второе — потом. Оба с доказанной ошибкой.

use core::f64::consts::LN_2;

use super::contour::{Moments, Place, Wheel};
use super::start::Start;
use super::{Error, Mode, Result, Simple, simple};
use crate::U_DD;
use crate::cancel::Cancel;
use crate::complex::{Complex, ComplexDd};
use crate::dd::Dd;
use crate::math::{exp, ln};
use crate::poly::{Bounded, Poly};
use crate::roots::Group;

/// Полюс или неразличимая группа. Множество симметрично относительно
/// вещественной оси.
#[derive(Clone, Copy, Debug)]
pub(super) struct Point {
    z: Complex,
    count: usize,
    group: Group,
}

/// Окно движения: от десятой доли самого быстрого до десяти самых медленных.
/// Затухание идёт по |Re p|, а не по |p|: у слабо затухающей пары это в сотни раз
/// дольше (R-5.6b-19). Если есть растущая составляющая, ждать медленных незачем:
/// она уже закрыла всё. У кратности m наибольшее t^(m−1)·e^(pt) — около
/// (m − 1)/|Re p|.
fn window(poles: &[(Complex, usize)]) -> (f64, f64) {
    let moving = || poles.iter().filter(|p| p.0 != Complex::ZERO);
    let fast = moving().map(|p| p.0.abs()).fold(0.0, f64::max);
    if fast == 0.0 {
        // одни интеграторы: масштаба времени нет
        return (0.1, 10.0);
    }
    let grows = moving().any(|(z, _)| z.re > 1e-6 * z.abs());
    let last = |(z, _): &(Complex, usize)| {
        let size = z.abs();
        let near = |q: &&(Complex, usize)| (q.0 - *z).abs() < 0.3 * size;
        let many: usize = poles.iter().filter(near).map(|q| q.1).sum();
        // у самой оси и правее затухания нет: достаточно нескольких оборотов
        let rate = if !grows && z.re < -1e-6 * size { -z.re } else { size };
        (10.0 + 2.0 * many.saturating_sub(1) as f64) / rate
    };
    (0.1 / fast, moving().map(last).fold(0.0, f64::max))
}

/// Точки по группам. Если корни не разделены, приближения не вполне симметричны:
/// пары подбираются и усредняются. Доказательство на них не опирается.
pub(super) fn points(groups: &[Group]) -> Vec<Point> {
    let mut rest: Vec<Group> = groups.to_vec();
    let mut out = Vec::new();
    while let Some(g) = rest.pop() {
        let z = g.center;
        let point = |z: Complex| Point { z, count: g.multiplicity, group: g };
        if z.im == 0.0 {
            out.push(point(z));
            continue;
        }
        let far = |x: &Group| (x.center - z.conj()).abs();
        let twin = (0..rest.len())
            .filter(|&i| rest[i].center.im * z.im < 0.0 && rest[i].multiplicity == g.multiplicity)
            .min_by(|&a, &b| far(&rest[a]).total_cmp(&far(&rest[b])));
        // без пары — значит, вещественный
        let Some(i) = twin.filter(|&i| far(&rest[i]) < z.im.abs()) else {
            out.push(point(Complex::new(z.re, 0.0)));
            continue;
        };
        let other = rest.remove(i).center;
        let mean = Complex::new(0.5 * (z.re + other.re), 0.5 * (z.im.abs() + other.im.abs()));
        out.push(point(mean));
        out.push(point(mean.conj()));
    }
    out.sort_by(|a, b| {
        let by = b.z.re.total_cmp(&a.z.re).then(a.z.im.abs().total_cmp(&b.z.im.abs()));
        by.then(b.z.im.total_cmp(&a.z.im))
    });
    out
}

/// Простые полюсы точек: `None` — кратный, неотличимый от соседа или нижний из
/// пары.
pub(super) fn simples(
    num: &Bounded,
    den: &Bounded,
    points: &[Point],
) -> Result<Vec<Option<Simple>>> {
    let one = |(i, p): (usize, &Point)| {
        if p.count > 1 || p.z.im < 0.0 || p.z == Complex::ZERO {
            return Ok(None);
        }
        let others = points.iter().enumerate().filter(|(j, _)| *j != i);
        let gap = others.map(|(_, q)| (q.z - p.z).abs()).fold(p.z.abs(), f64::min);
        simple(num, den, &Group { center: p.z, ..p.group }, gap)
    };
    points.iter().enumerate().map(one).collect()
}

/// Чем считается лист.
#[derive(Clone, Debug, PartialEq)]
enum Leaf {
    Simple(Simple),
    /// Полюс 1/p у переходной: Φ(0) и ошибка.
    Constant(Dd, f64),
    /// Только разложением узла.
    None,
}

/// Узел с вещественным или верхним центром. Нижние не хранятся: их вклад
/// сопряжённый.
#[derive(Clone, Debug, PartialEq)]
struct Node {
    /// Номера точек.
    members: Vec<usize>,
    pair: bool,
    /// Полюсов.
    count: usize,
    own: Option<Moments>,
    leaf: Leaf,
    kids: Vec<Node>,
    /// Ветви вместе содержат ровно полюсы узла.
    split: bool,
    /// Где строить своё разложение.
    place: Place,
}

/// Круг, внутри которого ровно `count` полюсов.
#[derive(Clone, Copy)]
struct Disk {
    center: Complex,
    radius: f64,
    count: usize,
}

impl Disk {
    fn is_apart(&self, b: &Self) -> bool {
        (self.center - b.center).abs() * (1.0 - 1e-12) > self.radius + b.radius
    }
}

impl Node {
    /// Круги, в которых доказанно лежат полюсы узла; у пары — без сопряжённых.
    fn disks(&self) -> Option<Vec<Disk>> {
        if let Leaf::Simple(s) = &self.leaf {
            let radius = s.pole_error + crate::U * s.pole.abs();
            return Some(vec![Disk { center: s.pole.to_f64(), radius, count: 1 }]);
        }
        if let Leaf::Constant(..) = &self.leaf {
            return Some(vec![Disk { center: Complex::ZERO, radius: 0.0, count: 1 }]);
        }
        if let Some(m) = &self.own {
            return Some(vec![Disk { center: m.center.to_f64(), radius: m.disk, count: m.count }]);
        }
        if self.split { self.inner() } else { None }
    }

    /// Круги ветвей вместе с сопряжёнными.
    fn inner(&self) -> Option<Vec<Disk>> {
        let mut out = Vec::new();
        for kid in &self.kids {
            let disks = kid.disks()?;
            if kid.pair && !self.pair {
                out.extend(disks.iter().map(|d| Disk { center: d.center.conj(), ..*d }));
            }
            out.extend(disks);
        }
        Some(out)
    }

    /// Ветви покрывают ровно полюсы узла: круги не пересекаются, полюсов в них
    /// сколько надо, и все они внутри круга узла.
    fn is_split(&self) -> bool {
        let Some(disks) = self.inner().filter(|d| !d.is_empty()) else { return false };
        let within = |d: &Disk| {
            self.own
                .as_ref()
                .is_none_or(|m| (d.center - m.center.to_f64()).abs() + d.radius < m.reach)
        };
        disks.iter().map(|d| d.count).sum::<usize>() == self.count
            && disks.iter().all(within)
            && disks.iter().enumerate().all(|(i, a)| disks[i + 1..].iter().all(|b| a.is_apart(b)))
    }

    fn at(&self, t: f64, weight: bool) -> (Dd, f64) {
        let unknown = (Dd::ZERO, f64::INFINITY);
        let leaf = match &self.leaf {
            Leaf::Simple(s) => s.at(t, weight),
            Leaf::Constant(v, e) => (*v, *e),
            Leaf::None if self.split => self.kids.iter().fold((Dd::ZERO, 0.0), |(s, e), kid| {
                let (v, dv) = kid.at(t, weight);
                (s + v, e + dv + 8.0 * U_DD * v.abs().to_f64())
            }),
            Leaf::None => unknown,
        };
        let own = self.own.as_ref().map_or(unknown, |m| m.at(t));
        // оба неизвестны: рост за пределы f64 важнее, чем «не посчитано»
        let grown = leaf.1 == f64::INFINITY && !own.0.is_finite();
        if own.1 < leaf.1 || grown { own } else { leaf }
    }
}

/// Сумма вычетов дроби как функция времени.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Tree {
    root: Node,
    start: Option<Start>,
    /// Разложение всего набора с большим числом степеней — только для значений.
    long: Option<Moments>,
    weight: bool,
}

/// Доля наибольшего значения к этому моменту, с которой ошибка суммы ветвей
/// заставляет считать узел целиком.
pub(super) const ROUGH: f64 = 1e-11;
/// Узлов окна, на которых это проверяется, не меньше.
const CHECKS: u32 = 24;

/// Ошибка в допуске. Растущая составляющая вышла из f64 —
/// дальше не проверить.
fn is_enough((v, e): (Dd, f64), limit: f64) -> bool {
    e <= limit || !v.is_finite()
}

/// Что нужно, чтобы построить узел.
struct Builder<'a> {
    cancel: &'a dyn Cancel,
    weight: bool,
    num: &'a Bounded,
    den: Bounded,
    points: Vec<Point>,
    leaves: Vec<Leaf>,
    wheel: &'a Wheel,
}

/// Скопление при сборке: номера точек и вложенные скопления.
struct Cluster {
    members: Vec<usize>,
    parts: Vec<Cluster>,
}

impl Builder<'_> {
    fn distance(&self, a: &Cluster, b: &Cluster) -> f64 {
        let to = |i: &usize| {
            let z = self.points[*i].z;
            b.members.iter().map(|j| (self.points[*j].z - z).abs()).fold(f64::INFINITY, f64::min)
        };
        a.members.iter().map(to).fold(f64::INFINITY, f64::min)
    }

    /// Дерево слияний по ближайшему соседу; одинаковые расстояния — разом, поэтому
    /// скопление и его зеркало появляются вместе.
    fn clusters(&self) -> Option<Cluster> {
        let one = |i: usize| Cluster { members: vec![i], parts: Vec::new() };
        let mut all: Vec<Cluster> = (0..self.points.len()).map(one).collect();
        while all.len() > 1 {
            let n = all.len();
            let mut far = vec![vec![f64::INFINITY; n]; n];
            for i in 0..n {
                for j in 0..i {
                    far[i][j] = self.distance(&all[i], &all[j]);
                }
            }
            let least = far.iter().flatten().copied().fold(f64::INFINITY, f64::min);
            let mut label: Vec<usize> = (0..n).collect();
            for i in 0..n {
                for j in 0..i {
                    let (a, b) = (label[i].min(label[j]), label[i].max(label[j]));
                    if a != b && far[i][j] <= least * (1.0 + 1e-9) {
                        label.iter_mut().filter(|x| **x == b).for_each(|x| *x = a);
                    }
                }
            }
            let mut next: Vec<(usize, Vec<Cluster>)> = Vec::new();
            for (c, l) in all.into_iter().zip(label) {
                match next.iter_mut().find(|(k, _)| *k == l) {
                    Some((_, parts)) => parts.push(c),
                    None => next.push((l, vec![c])),
                }
            }
            let join = |(_, mut parts): (usize, Vec<Cluster>)| {
                if parts.len() == 1 {
                    return parts.remove(0);
                }
                let mut members: Vec<usize> =
                    parts.iter().flat_map(|p| p.members.clone()).collect();
                members.sort_unstable();
                Cluster { members, parts }
            };
            all = next.into_iter().map(join).collect();
        }
        all.pop()
    }

    /// `None` — скопление ниже вещественной оси.
    fn node(&self, c: Cluster) -> Option<Node> {
        let own: Vec<&Point> = c.members.iter().map(|&i| &self.points[i]).collect();
        let count: usize = own.iter().map(|p| p.count).sum();
        let sum = |f: fn(&Point) -> f64| own.iter().map(|p| p.count as f64 * f(p)).sum::<f64>();
        // у симметричного скопления мнимые части сокращаются
        let real = own.iter().all(|p| own.iter().any(|q| q.z == p.z.conj()));
        let im = if real { 0.0 } else { sum(|p| p.z.im) / count as f64 };
        if im < 0.0 {
            return None;
        }
        let center = Complex::new(sum(|p| p.z.re) / count as f64, im);
        let far = |i: &usize| (self.points[*i].z - center).abs();
        let reach = c.members.iter().map(far).fold(0.0, f64::max);
        let strangers = (0..self.points.len()).filter(|i| !c.members.contains(i));
        let gap = strangers.map(|i| far(&i)).fold(f64::INFINITY, f64::min);
        let leaf = match c.members[..] {
            [i] => self.leaves[i].clone(),
            _ => Leaf::None,
        };
        let kids = c.parts.into_iter().filter_map(|p| self.node(p)).collect();
        let place = Place { center: center.into(), reach, gap, count };
        let (members, pair) = (c.members, im > 0.0);
        let mut node = Node { members, pair, count, own: None, leaf, kids, split: false, place };
        node.split = node.is_split();
        // кратный или неразделённый полюс иначе не посчитать
        if !node.split {
            self.expand(&mut node);
        }
        Some(node)
    }

    /// Своё разложение узла по степеням t.
    fn expand(&self, node: &mut Node) {
        let Place { reach, gap, .. } = node.place;
        // ближе трёх разбросов нескольких окружностей не провести
        if node.leaf == Leaf::None && gap > 3.0 * reach && !self.cancel.is_cancelled() {
            node.own = Moments::new(self.num, &self.den, node.place, self.wheel, self.cancel);
            node.split = node.is_split();
        }
    }

    /// Моменты окна и допустимая ошибка в каждый из них. Второе — хватает ли
    /// точности и без своих разложений.
    ///
    /// Мера — наибольшее значение к этому моменту, а не за всё окно: растущая на много
    /// порядков кривая иначе теряла бы начало, а на него тоже смотрят (R-5.6b-27).
    fn profile(&self, tree: &Tree) -> (Vec<(f64, f64)>, bool) {
        let size = self.points.iter().map(|p| p.z.abs()).filter(|&z| z > 0.0);
        let (slow, fast) = size.fold((f64::INFINITY, 0.0_f64), |(a, b), z| (a.min(z), b.max(z)));
        let ratio = if fast > 0.0 { ln(100.0 * fast / slow) } else { ln(1e3) };
        let first = if fast > 0.0 { 0.3 / fast } else { 0.1 };
        // у широкого разброса полюсов окно длиннее: узел — не реже чем вдвое
        let count = (ratio / LN_2).ceil().clamp(f64::from(CHECKS), 64.0) as u32;
        let (mut top, mut fine) = (0.0_f64, tree.root.split);
        let at = |k: u32| {
            let t = first * exp(ratio * f64::from(k) / f64::from(count));
            let (v, e) = tree.at(t);
            // без ошибки, то есть снизу
            top = top.max(v.to_f64().abs() - e);
            let limit = ROUGH * top;
            fine &= is_enough((v, e), limit);
            (t, limit)
        };
        ((0..=count).map(at).collect(), fine)
    }

    /// Сумма ветвей не теряет цифр ни в один момент окна: своё разложение не нужно.
    /// Мерой служит вся характеристика: у отдельного скопления при малых t вклад
    /// мал всегда.
    fn is_fine(&self, node: &Node, profile: &[(f64, f64)]) -> bool {
        profile.iter().all(|&(t, limit)| is_enough(node.at(t, self.weight), limit))
    }

    /// Свои разложения там, где без них теряются цифры.
    fn enrich(&self, node: &mut Node, profile: &[(f64, f64)]) {
        for kid in &mut node.kids {
            self.enrich(kid, profile);
        }
        if node.own.is_none() && !(node.split && self.is_fine(node, profile)) {
            self.expand(node);
        }
    }

    fn build(self) -> Option<Tree> {
        let root = self.node(self.clusters()?)?;
        // полюсы сочтены все: иначе сумма неполна. Точки — от поиска корней, и их
        // число тоже проверяется
        if root.count != self.den.degree() {
            return None;
        }
        let start = Start::new(self.num, &self.den);
        let mut tree = Tree { root, start, long: None, weight: self.weight };
        // у обычной системы на этом всё: сумма по корням и ряд в начале
        let (profile, fine) = self.profile(&tree);
        if !fine {
            self.enrich(&mut tree.root, &profile);
            // между рядом и суммой по ветвям осталась дыра — разложение всего набора
            // длиннее (R-5.6b-27)
            let scale = self.profile(&tree).0;
            if !scale.iter().all(|&(t, limit)| is_enough(tree.at(t), limit)) {
                let place = tree.root.place;
                tree.long = Moments::long(self.num, &self.den, place, self.wheel, self.cancel);
            }
        }
        tree.root.disks().is_some().then_some(tree)
    }
}

impl Tree {
    /// w(t): вычеты N/D.
    pub(super) fn weight(
        num: &Bounded,
        den: &Bounded,
        points: &[Point],
        simples: &[Option<Simple>],
        (wheel, cancel): (&Wheel, &dyn Cancel),
    ) -> Option<Self> {
        let leaves = simples.iter().map(|s| s.map_or(Leaf::None, Leaf::Simple)).collect();
        let (den, points) = (den.clone(), points.to_vec());
        Builder { cancel, weight: true, num, den, points, leaves, wheel }.build()
    }

    /// h(t): вычеты N/(p·D).
    pub(super) fn step(
        num: &Bounded,
        den: &Bounded,
        points: &[Point],
        simples: &[Option<Simple>],
        (wheel, cancel): (&Wheel, &dyn Cancel),
    ) -> Option<Self> {
        let mut leaves: Vec<Leaf> =
            simples.iter().map(|s| s.map_or(Leaf::None, Leaf::Simple)).collect();
        let mut points = points.to_vec();
        if let Some(i) = points.iter().position(|p| p.z == Complex::ZERO) {
            points[i].count += 1;
        } else {
            let last = |p: &Bounded| {
                let k = p.degree();
                (p.poly().coeffs()[k], 8.0 * (k as f64 + 1.0) * U_DD * p.majorant()[k])
            };
            let ((n0, en), (d0, ed)) = (last(num), last(den));
            let dc = n0 / d0;
            let (size, least) = (dc.abs().to_f64(), d0.abs().to_f64() - ed);
            let error = (en + size * ed) / least + 8.0 * U_DD * size;
            let known = least > 0.0 && error.is_finite();
            leaves.push(if known { Leaf::Constant(dc, error) } else { Leaf::None });
            let group = Group {
                center: Complex::ZERO,
                center_error: 0.0,
                radius: 0.0,
                multiplicity: 1,
                sensitivity: 0.0,
                doubtful: false,
            };
            points.push(Point { z: Complex::ZERO, count: 1, group });
        }
        // p·D(p): новый младший коэффициент — точный ноль
        let coeffs = den.poly().coeffs().iter().copied().chain([Dd::ZERO]).collect();
        let sizes = den.majorant().iter().copied().chain([0.0]).collect();
        let den = Bounded::new(Poly::new(coeffs).ok()?, Poly::new(sizes).ok()?).ok()?;
        Builder { cancel, weight: false, num, den, points, leaves, wheel }.build()
    }

    pub(super) fn at(&self, t: f64) -> (Dd, f64) {
        let first = self.start.as_ref().map_or((Dd::ZERO, f64::INFINITY), |s| s.at(t));
        // точнее f64: сумма по корням лучше не будет
        if first.1 <= crate::U * first.0.abs().to_f64() {
            return first;
        }
        let later = self.root.at(t, self.weight);
        let best = if first.1 < later.1 { first } else { later };
        // сумма по корням точнее f64: длинное разложение не нужно
        let Some(long) = self.long.as_ref().filter(|_| best.1 > crate::U * best.0.abs().to_f64())
        else {
            return best;
        };
        let whole = long.at(t);
        if whole.1 < best.1 { whole } else { best }
    }

    /// Φ(0), если полюса в нуле нет.
    pub(super) fn constant(&self) -> Option<Dd> {
        fn find(n: &Node) -> Option<Dd> {
            match &n.leaf {
                Leaf::Constant(v, _) => Some(*v),
                _ => n.kids.iter().find_map(find),
            }
        }
        find(&self.root)
    }

    /// Окно движения по уточнённым полюсам. Приближения поиска корней не годятся: у
    /// пары на оси их вещественная часть — шум, и он сошёл бы за медленное затухание.
    pub(super) fn window(&self) -> (f64, f64) {
        fn poles(n: &Node, out: &mut Vec<(Complex, usize)>) {
            match (&n.leaf, &n.own) {
                (Leaf::Simple(s), _) => out.push((s.pole.to_f64(), 1)),
                (Leaf::None, _) if n.split && !n.kids.is_empty() => {
                    n.kids.iter().for_each(|k| poles(k, out));
                }
                (Leaf::None, Some(m)) => out.push((m.center.to_f64(), m.count)),
                _ => {}
            }
        }
        let mut all = Vec::new();
        poles(&self.root, &mut all);
        window(&all)
    }

    /// Все полюсы левее мнимой оси.
    pub(super) fn settles(&self) -> bool {
        let left = |d: &Disk| d.center.re + d.radius < 0.0;
        self.root.disks().is_some_and(|d| d.iter().all(left)) || {
            // круг всего скопления широк, а круги ветвей — нет
            fn all(n: &Node, left: &dyn Fn(&Disk) -> bool) -> bool {
                let own = n.disks().is_some_and(|d| d.iter().all(left));
                own || (n.split && n.kids.iter().all(|k| all(k, left)))
            }
            all(&self.root, &left)
        }
    }

    /// Составляющие для показа и свободный член переходной. `dc` — Φ(0); `times` —
    /// моменты, в которые сравниваются записи, `top` — наибольшие |w| и |h| в них.
    /// `apart` — по одному везде, где полюсы разделены.
    pub(super) fn modes(
        &self,
        dc: Option<Dd>,
        points: &[Point],
        times: &[f64],
        top: [f64; 2],
        apart: bool,
    ) -> Result<(Vec<Mode>, f64)> {
        let parts = choose(&self.root, points, times, top, apart).parts;
        // h(0) = 0. Свободный член, неотличимый от нуля, — ноль
        let free = parts.iter().fold((Dd::ZERO, 0.0), |(v, e), p| {
            let twice = if p.pair { 2.0 } else { 1.0 };
            let Some((c, de)) = p.step.first() else { return (v, e) };
            (v - c.re * twice, e + twice * (de + 8.0 * U_DD * c.abs()))
        });
        let free = if free.0.abs().to_f64() <= free.1 { 0.0 } else { free.0.to_f64() };
        let mut out: Vec<Mode> = parts.into_iter().map(Part::shown).collect();
        let finite = |c: &Complex| c.is_finite();
        if !out.iter().all(|m| m.step.iter().chain(&m.residue).all(finite)) {
            return Err(Error::RangeHigh);
        }
        out.sort_by(|a, b| b.pole.re.total_cmp(&a.pole.re).then(a.pole.im.total_cmp(&b.pole.im)));
        Ok((out, dc.map_or(free, Dd::to_f64)))
    }
}

/// Доля, с которой ошибка записи видна в формуле для показа.
pub(super) const VISIBLE: f64 = 1e-9;
/// Коэффициенты при t^k·e^(pt) и их ошибки.
type Coefficients = Vec<(ComplexDd, f64)>;

/// Одна составляющая формулы.
struct Part {
    pole: ComplexDd,
    count: usize,
    pair: bool,
    weight: Coefficients,
    step: Coefficients,
    approximate: bool,
    doubtful: bool,
}

/// Запись узла: составляющие и ошибка вклада в w и h в каждый из моментов.
struct Choice {
    parts: Vec<Part>,
    loss: Vec<[f64; 2]>,
}

impl Choice {
    /// Наибольшая ошибка в долях `top` — наибольших |w| и |h|.
    fn worst(&self, top: [f64; 2]) -> f64 {
        let one = |l: &[f64; 2]| (l[0] / top[0]).max(l[1] / top[1]);
        // NaN: 0/0 или переполнение — судить не по чему
        self.loss
            .iter()
            .map(one)
            .fold(0.0, |a, b| if b.is_nan() { f64::INFINITY } else { a.max(b) })
    }
}

/// Коэффициенты переходной: первообразная Σ a_k·t^k·e^(pt),
/// p·B_k + (k + 1)·B_(k+1) = a_k; у полюса в нуле — ещё одна степень t.
fn primitive(pole: ComplexDd, a: &[(ComplexDd, f64)]) -> Coefficients {
    if pole.abs() == 0.0 {
        let one = |(k, (a, e)): (usize, &(ComplexDd, f64))| {
            let by = Dd::from((k + 1) as f64);
            let value = ComplexDd::new(a.re / by, a.im / by);
            (value, e / (k + 1) as f64 + 8.0 * U_DD * value.abs())
        };
        return core::iter::once((ComplexDd::ZERO, 0.0))
            .chain(a.iter().enumerate().map(one))
            .collect();
    }
    let mut step = vec![(ComplexDd::ZERO, 0.0); a.len()];
    let mut last = (ComplexDd::ZERO, 0.0);
    for k in (0..a.len()).rev() {
        let (a, e) = a[k];
        let by = (k + 1) as f64;
        let value = (a - last.0 * Dd::from(by)) / pole;
        let error = (e + by * last.1) / pole.abs() + 32.0 * U_DD * value.abs();
        last = (value, error);
        step[k] = last;
    }
    step
}

/// Σ|c_k|·t^k·e^(Re p·t).
fn size(pole: ComplexDd, c: impl DoubleEndedIterator<Item = f64>, t: f64) -> f64 {
    let sum = c.rev().fold(0.0, |s, c| s * t + c);
    if sum == 0.0 { 0.0 } else { sum * exp(pole.re.to_f64() * t) }
}

impl Part {
    /// Простой полюс.
    fn simple(s: &Simple, node: &Node, doubtful: bool) -> Self {
        Self {
            pole: s.pole,
            count: 1,
            pair: node.pair,
            weight: vec![(s.residue, s.residue_error)],
            step: vec![(s.step, s.step_error)],
            approximate: false,
            doubtful,
        }
    }

    /// Узел одним полюсом кратности `node.count` и то, чего эта запись не учла.
    fn joined(m: &Moments, node: &Node, doubtful: bool) -> (Self, [Coefficients; 2]) {
        let whole: Vec<_> = (0..m.len()).map(|k| m.coefficient(k)).collect();
        let known = m.count.min(whole.len());
        let (weight, rest) = whole.split_at(known);
        let step = primitive(m.center, weight);
        let full = primitive(m.center, &whole);
        let zero = (ComplexDd::ZERO, 0.0);
        let missed =
            full.iter().enumerate().map(|(k, (c, _))| (*c - step.get(k).unwrap_or(&zero).0, 0.0));
        let missed = missed.collect();
        let rest = core::iter::repeat_n(zero, known).chain(rest.iter().copied()).collect();
        let part = Self {
            pole: m.center,
            count: node.count,
            pair: node.pair,
            weight: weight.to_vec(),
            step,
            approximate: false,
            doubtful,
        };
        (part, [rest, missed])
    }

    /// Ошибка записи: округление показанных чисел.
    fn loss(&self, times: &[f64]) -> Vec<[f64; 2]> {
        let one = |c: &Coefficients, t: f64| {
            8.0 * crate::U * size(self.pole, c.iter().map(|c| c.0.abs()), t)
        };
        times.iter().map(|&t| [one(&self.weight, t), one(&self.step, t)]).collect()
    }

    fn shown(self) -> Mode {
        let list = |v: &Coefficients| -> Vec<Complex> {
            let one =
                |(c, e): &(ComplexDd, f64)| if c.abs() <= *e { Complex::ZERO } else { c.to_f64() };
            v.iter().map(one).collect()
        };
        Mode {
            pole: self.pole.to_f64(),
            multiplicity: self.count,
            step: list(&self.step),
            residue: list(&self.weight),
            approximate: self.approximate,
            // у доказанно кратного общее значение известно: чувствителен не центр,
            // а разброс, которого здесь нет
            doubtful: self.doubtful && (self.count == 1 || self.approximate),
        }
    }
}

/// Запись узла для формулы: одним кратным полюсом или по ветвям — та, что теряет
/// меньше цифр. У близких полюсов коэффициенты растут как d^(−(m − 1)) и почти
/// уничтожаются, а одним полюсом не учесть разницу между ними (R-5.6b-18).
fn choose(node: &Node, points: &[Point], times: &[f64], top: [f64; 2], apart_only: bool) -> Choice {
    let doubtful = node.members.iter().any(|&i| points[i].group.doubtful);
    if let Leaf::Simple(s) = &node.leaf {
        let part = Part::simple(s, node, doubtful);
        return Choice { loss: part.loss(times), parts: vec![part] };
    }
    let apart = node.split.then(|| {
        let nothing = Choice { parts: Vec::new(), loss: vec![[0.0; 2]; times.len()] };
        node.kids.iter().map(|k| choose(k, points, times, top, apart_only)).fold(
            nothing,
            |mut all, one| {
                all.parts.extend(one.parts);
                for (a, b) in all.loss.iter_mut().zip(one.loss) {
                    *a = [a[0] + b[0], a[1] + b[1]];
                }
                all
            },
        )
    });
    // скопление вокруг нуля одним полюсом не показывается: при больших t это не
    // степени t
    let around_zero = node.kids.len() > 1 && node.place.center.abs() == 0.0;
    let joined = node.own.as_ref().filter(|_| !around_zero).map(|m| {
        let (part, missed) = Part::joined(m, node, doubtful);
        // чего запись одним полюсом не учитывает: полюсы не совпадают
        let missed = times.iter().map(|&t| {
            // хвост ряда: у широкого скопления при больших t он не мал, и запись одним
            // полюсом не годится; его первообразная у полюса в нуле растёт как t
            let rest = m.tail(t);
            let speed = part.pole.abs();
            let slow = if speed > 0.0 { rest / speed } else { rest * t };
            let far = |c: &Coefficients| size(part.pole, c.iter().map(|c| c.0.abs()), t);
            [rest + far(&missed[0]), slow + far(&missed[1])]
        });
        let mut choice = Choice { loss: missed.collect(), parts: Vec::new() };
        let approximate = choice.worst(top) > VISIBLE;
        for (l, own) in choice.loss.iter_mut().zip(part.loss(times)) {
            *l = [l[0] + own[0], l[1] + own[1]];
        }
        choice.parts.push(Part { approximate, ..part });
        choice
    });
    match (joined, apart) {
        (Some(one), Some(many)) => {
            if !apart_only && one.worst(top) <= many.worst(top) {
                one
            } else {
                many
            }
        }
        (Some(one), None) => one,
        (None, Some(many)) => many,
        (None, None) => Choice { parts: Vec::new(), loss: vec![[f64::INFINITY; 2]; times.len()] },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roots;

    fn poly(c: &[f64]) -> Bounded {
        Bounded::from(&Poly::new(c.to_vec()).unwrap())
    }

    fn found(den: &Bounded) -> Vec<Point> {
        points(roots::find(den, &()).unwrap().groups())
    }

    fn build(den: &Bounded, points: &[Point]) -> Option<Tree> {
        let one = poly(&[1.0]);
        let simples = simples(&one, den, points).unwrap();
        Tree::weight(&one, den, points, &simples, (&Wheel::default(), &()))
    }

    /// Потерянный или лишний корень — нет доказательства, а не тихо неполная сумма.
    #[test]
    fn m_k_082_every_pole_is_accounted_for() {
        // простые полюсы, двойной и тройка рядом с ним
        let simple =
            Bounded::product(&[&poly(&[1.0, 1.0]), &poly(&[1.0, 2.0]), &poly(&[1.0, 5.0])]);
        let double = poly(&[1.0, 1.0]).mul(&poly(&[1.0, 4.0, 4.0])).unwrap();
        for den in [simple.unwrap(), double] {
            let all = found(&den);
            assert!(build(&den, &all).is_some());
            for i in 0..all.len() {
                let mut part = all.clone();
                part.remove(i);
                assert!(build(&den, &part).is_none(), "без {i}");
            }
            // один посчитан дважды, другой потерян: степень та же. Ответ бывает —
            // по кругу, где доказаны все полюсы, — но только верный
            let whole = build(&den, &all).unwrap();
            for i in 1..all.len() {
                let mut twice = all.clone();
                twice[0] = twice[i];
                let Some(tree) = build(&den, &twice) else { continue };
                for t in [0.1, 1.0, 6.0] {
                    let ((a, e), (b, f)) = (whole.at(t), tree.at(t));
                    assert!((a - b).abs().to_f64() <= e + f, "{i} {t}: {a:?} {b:?} {f:e}");
                }
            }
        }
    }

    /// Обычной системе хватает простых полюсов и ряда у нуля: контурные интегралы —
    /// самое дорогое — не считаются (R-5.6b-20).
    #[test]
    fn m_k_082_plain_system_needs_no_circles() {
        fn circles(n: &Node) -> usize {
            usize::from(n.own.is_some()) + n.kids.iter().map(circles).sum::<usize>()
        }
        for n in 1..=6 {
            let parts: Vec<_> = (1..=n).map(|k| poly(&[0.3 * f64::from(k), 1.0])).collect();
            let den = Bounded::product(&parts.iter().collect::<Vec<_>>()).unwrap();
            assert_eq!(circles(&build(&den, &found(&den)).unwrap().root), 0, "{n}");
        }
        let den = poly(&[1.0, 2.0, 1.0]);
        assert_eq!(circles(&build(&den, &found(&den)).unwrap().root), 1);
    }

    /// Ветви считаются разбиением, только если их круги не пересекаются, полюсов в
    /// них сколько надо и все внутри круга узла.
    #[test]
    fn m_k_082_branches_must_be_a_partition() {
        let leaf = |at: f64, error: f64| Node {
            members: vec![0],
            pair: false,
            count: 1,
            own: None,
            leaf: Leaf::Simple(Simple {
                pole: Complex::new(at, 0.0).into(),
                step: ComplexDd::ZERO,
                residue: ComplexDd::ZERO,
                pole_error: error,
                step_error: 0.0,
                residue_error: 0.0,
            }),
            kids: Vec::new(),
            split: false,
            place: Place { center: ComplexDd::ZERO, reach: 0.0, gap: 1.0, count: 1 },
        };
        let node = |kids: Vec<Node>, count: usize, own: Option<Moments>| Node {
            members: vec![0, 1],
            pair: false,
            count,
            own,
            leaf: Leaf::None,
            kids,
            split: false,
            place: Place { center: ComplexDd::ZERO, reach: 0.0, gap: 1.0, count },
        };
        let two = |a: f64, b: f64, error: f64| vec![leaf(a, error), leaf(b, error)];
        assert!(node(two(-1.0, -1.5, 0.1), 2, None).is_split());
        // круги пересекаются: в обоих может быть один и тот же полюс
        assert!(!node(two(-1.0, -1.5, 0.3), 2, None).is_split());
        assert!(!node(two(-1.0, -1.5, 0.1), 3, None).is_split());
        assert!(!node(Vec::new(), 0, None).is_split());
        // ветвь без доказательства
        let mut lost = two(-1.0, -1.5, 0.1);
        lost[0].leaf = Leaf::None;
        assert!(!node(lost, 2, None).is_split());
        // круг узла: 1/((p + 1)(p + 1,5)(p + 9)), два полюса внутри
        let den = Bounded::product(&[&poly(&[1.0, 1.0]), &poly(&[1.0, 1.5]), &poly(&[1.0, 9.0])]);
        let place =
            Place { center: Complex::new(-1.25, 0.0).into(), reach: 0.25, gap: 7.75, count: 2 };
        let own = Moments::new(&poly(&[1.0]), &den.unwrap(), place, &Wheel::default(), &());
        assert!(own.is_some() && node(two(-1.0, -1.5, 0.1), 2, own.clone()).is_split());
        assert!(!node(two(-1.0, -9.0, 0.1), 2, own).is_split());
    }

    /// Несимметричные приближения неразделённых корней становятся симметричными.
    #[test]
    fn points_are_symmetric() {
        let group = |re: f64, im: f64| Group {
            center: Complex::new(re, im),
            center_error: 1.0,
            radius: 1.0,
            multiplicity: 1,
            sensitivity: 0.0,
            doubtful: true,
        };
        let list = [group(-1.0, 0.0), group(-1.0, 1e-3), group(-1.001, -1.1e-3), group(-3.0, 2e-6)];
        let p = points(&list);
        assert_eq!(p.len(), 4);
        for a in &p {
            assert!(p.iter().any(|b| b.z == a.z.conj()), "{a:?}");
        }
        // без пары — вещественный
        assert!(p.iter().any(|a| a.z == Complex::new(-3.0, 0.0)));
    }
}
