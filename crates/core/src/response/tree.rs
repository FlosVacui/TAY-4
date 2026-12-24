//! Дерево скоплений: какие полюсы считать вместе (М-K-082).
//!
//! Лист — один полюс (простой, кратный или неразделённый). Узел — скопление
//! соседних. У узла два представления вклада: своё разложение по степеням t
//! ([`Moments`]) и сумма вкладов ветвей. Первое точнее, пока полюсы не успели
//! разойтись по времени, второе — потом. Оба с доказанной ошибкой.

use core::cell::OnceCell;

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
        if own.1 < leaf.1 { own } else { leaf }
    }
}

/// Сумма вычетов дроби как функция времени.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Tree {
    root: Node,
    start: Option<Start>,
    weight: bool,
}

/// Доля наибольшего значения к этому моменту, с которой ошибка суммы ветвей
/// заставляет считать узел целиком.
const ROUGH: f64 = 1e-11;

/// Что нужно, чтобы построить узел.
struct Builder<'a> {
    cancel: &'a dyn Cancel,
    weight: bool,
    num: &'a Bounded,
    den: Bounded,
    points: Vec<Point>,
    leaves: Vec<Leaf>,
    wheel: &'a OnceCell<Wheel>,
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
        let (members, pair) = (c.members, im > 0.0);
        let mut node = Node { members, pair, count, own: None, leaf, kids, split: false };
        node.split = node.is_split();
        // ближе трёх разбросов нескольких окружностей не провести
        let alone = node.leaf == Leaf::None && gap > 3.0 * reach;
        if alone && !(node.split && self.is_fine(&node)) && !self.cancel.is_cancelled() {
            let place = Place { center: center.into(), reach, gap, count };
            let wheel = self.wheel.get_or_init(Wheel::new);
            node.own = Moments::new(self.num, &self.den, place, wheel, self.cancel);
            node.split = node.is_split();
        }
        Some(node)
    }

    /// Сумма ветвей не теряет цифр ни в один момент окна: своё разложение не нужно.
    fn is_fine(&self, node: &Node) -> bool {
        let size = self.points.iter().map(|p| p.z.abs()).filter(|&z| z > 0.0);
        let (slow, fast) = size.fold((f64::INFINITY, 0.0_f64), |(a, b), z| (a.min(z), b.max(z)));
        if fast == 0.0 {
            return false;
        }
        let ratio = ln(100.0 * fast / slow);
        let mut top = 0.0_f64;
        (0..=24).all(|k| {
            let (v, e) = node.at(0.3 / fast * exp(ratio * f64::from(k) / 24.0), self.weight);
            top = top.max(v.to_f64().abs());
            // растущая составляющая вышла из f64 — дальше не проверить
            !top.is_finite() || e <= ROUGH * top
        })
    }

    fn build(self) -> Option<Tree> {
        let root = self.node(self.clusters()?)?;
        // полюсы сочтены все: иначе сумма неполна. Точки — от поиска корней, и их
        // число тоже проверяется
        if root.count != self.den.degree() {
            return None;
        }
        let start = Start::new(self.num, &self.den);
        root.disks().is_some().then_some(Tree { root, start, weight: self.weight })
    }
}

impl Tree {
    /// w(t): вычеты N/D.
    pub(super) fn weight(
        num: &Bounded,
        den: &Bounded,
        points: &[Point],
        simples: &[Option<Simple>],
        (wheel, cancel): (&OnceCell<Wheel>, &dyn Cancel),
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
        (wheel, cancel): (&OnceCell<Wheel>, &dyn Cancel),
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
        let later = self.root.at(t, self.weight);
        if first.1 < later.1 { first } else { later }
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

    /// Составляющие для показа и свободный член переходной. `dc` — Φ(0).
    pub(super) fn modes(&self, dc: Option<Dd>, points: &[Point]) -> Result<(Vec<Mode>, f64)> {
        let mut out: Vec<Mode> = Vec::new();
        let mut free = 0.0;
        collect(&self.root, points, &mut out, &mut free);
        let finite = |c: &Complex| c.is_finite();
        if !out.iter().all(|m| m.step.iter().chain(&m.residue).all(finite)) {
            return Err(Error::RangeHigh);
        }
        out.sort_by(|a, b| b.pole.re.total_cmp(&a.pole.re).then(a.pole.im.total_cmp(&b.pole.im)));
        // h(0) = 0
        Ok((out, dc.map_or(0.0 - free, Dd::to_f64)))
    }
}

/// Доля, меньше которой разница полюсов в формуле для показа не видна.
const SAME: f64 = 1e-12;

/// Насколько видно, что полюсы узла не совпадают: следующие за кратностью степени
/// t против остальных к моменту 1/|c|. `None` — судить не по чему: центр в нуле.
fn spread(m: &Moments) -> Option<f64> {
    let scale = m.center.abs();
    let size = |k: usize| {
        let (c, e) = m.coefficient(k);
        // неотличимое от нуля — ноль
        if c.abs() <= e { 0.0 } else { (0..k).fold(c.abs(), |c, _| c / scale) }
    };
    let top = (0..m.count).map(size).fold(0.0, f64::max);
    (scale > 0.0 && top > 0.0).then(|| size(m.count).max(size(m.count + 1)) / top)
}

/// Составляющие формулы: самые мелкие доказанные узлы. Полюсы, разница которых не
/// видна, — один кратный: иначе вместо t·e^(pt) показывались бы огромные
/// коэффициенты, которые почти уничтожаются.
fn collect(node: &Node, points: &[Point], out: &mut Vec<Mode>, free: &mut f64) {
    let same = node.own.as_ref().and_then(spread).is_some_and(|s| s <= SAME);
    if node.leaf == Leaf::None && node.split && !same {
        for kid in &node.kids {
            collect(kid, points, out, free);
        }
        return;
    }
    let doubtful = node.members.iter().any(|&i| points[i].group.doubtful);
    let (pole, weight, approximate) = match (&node.leaf, &node.own) {
        (Leaf::Simple(s), _) => (s.pole, vec![(s.residue, s.residue_error)], false),
        (_, Some(m)) => {
            let terms: Vec<_> = (0..m.count).map(|k| m.coefficient(k)).collect();
            (m.center, terms, spread(m).is_some_and(|s| s > SAME))
        }
        _ => return,
    };
    let at_zero = pole.abs() == 0.0;
    // первообразная Σ a_k·t^k·e^(pt): p·A_k + (k + 1)·A_(k+1) = a_k
    let n = weight.len();
    let mut step = vec![(ComplexDd::ZERO, 0.0); n + usize::from(at_zero)];
    if at_zero {
        for (k, (a, e)) in weight.iter().enumerate() {
            let by = (k + 1) as f64;
            let part = |x: Dd| x / Dd::from(by);
            step[k + 1] = (ComplexDd::new(part(a.re), part(a.im)), e / by);
        }
    } else {
        let mut last = (ComplexDd::ZERO, 0.0);
        for k in (0..n).rev() {
            let (a, e) = weight[k];
            let by = (k + 1) as f64;
            let value = (a - last.0 * Dd::from(by)) / pole;
            let error = (e + by * last.1) / pole.abs() + 32.0 * U_DD * value.abs();
            last = (value, error);
            step[k] = last;
        }
        if let (Leaf::Simple(s), Some(first)) = (&node.leaf, step.first_mut()) {
            *first = (s.step, s.step_error);
        }
    }
    let shown = |v: &[(ComplexDd, f64)]| -> Vec<Complex> {
        let one =
            |(c, e): &(ComplexDd, f64)| if c.abs() <= *e { Complex::ZERO } else { c.to_f64() };
        v.iter().map(one).collect()
    };
    let twice = if node.pair { 2.0 } else { 1.0 };
    *free += twice * step.first().map_or(0.0, |c| c.0.re.to_f64());
    out.push(Mode {
        pole: pole.to_f64(),
        multiplicity: node.count,
        step: shown(&step),
        residue: shown(&weight),
        approximate,
        doubtful,
    });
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
        Tree::weight(&one, den, points, &simples, (&OnceCell::new(), &()))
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
        };
        let node = |kids: Vec<Node>, count: usize, own: Option<Moments>| Node {
            members: vec![0, 1],
            pair: false,
            count,
            own,
            leaf: Leaf::None,
            kids,
            split: false,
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
        let own = Moments::new(&poly(&[1.0]), &den.unwrap(), place, &Wheel::new(), &());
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
