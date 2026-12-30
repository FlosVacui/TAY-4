//! Свойства показателей качества на случайных кривых, корнях и годографах.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use proptest::prelude::*;
use tay4_core::math::{cos, exp, exp10, ldexp, sin};
use tay4_core::quality::{
    Band, Curve, LocusNode, Missing, Model, ModelFn, RootPoint, Steady, StepQuality, compat,
    critical, integrals_of_record, root_quality, step_quality,
};
use tay4_core::roots::find;
use tay4_core::routh::{NodePoly, RootCount, Stability};
use tay4_core::{Bounded, Complex, Error, Poly};

/// y = 1 + Σ e^(−at)·(b·cos ωt + c·sin ωt), y(0) = 0.
#[derive(Clone, Debug)]
struct Waves(Vec<[f64; 4]>);

impl Waves {
    fn new(mut w: Vec<[f64; 4]>) -> Self {
        let sum: f64 = w.iter().map(|x| x[2]).sum();
        w[0][2] -= 1.0 + sum;
        Self(w)
    }

    fn end(&self) -> f64 {
        20.0 / self.0.iter().map(|w| w[0]).fold(f64::INFINITY, f64::min)
    }

    fn curve(&self, intervals: usize) -> Curve {
        let end = self.end();
        let t: Vec<f64> = (0..=intervals).map(|k| end * k as f64 / intervals as f64).collect();
        let y: Vec<f64> = t.iter().map(|&t| self.at(t).unwrap().0).collect();
        Curve::new(&t, &y).unwrap()
    }
}

impl Model for Waves {
    fn at(&self, t: f64) -> Option<(f64, f64)> {
        Some(self.0.iter().fold((1.0, 0.0), |s, &[a, w, b, c]| {
            let (e, x, y) = (exp(-a * t), cos(w * t), sin(w * t));
            (s.0 + e * (b * x + c * y), s.1 + e * ((c * w - a * b) * x - (b * w + a * c) * y))
        }))
    }

    fn steps(&self) -> &[f64] {
        &[]
    }
}

fn waves() -> impl Strategy<Value = Waves> {
    let wave = (0.2..2.0_f64, 0.0..6.0_f64, -1.0..1.0_f64, -1.0..1.0_f64);
    prop::collection::vec(wave.prop_map(|(a, w, b, c)| [a, w, b, c]), 1..4).prop_map(Waves::new)
}

fn numbers(q: &StepQuality) -> [Result<f64, Missing>; 5] {
    [q.y_max, q.overshoot, q.peak_time, q.rise_time, q.settling_time]
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(512) })]

    /// Масштаб 2ᵏ и знак y меняют только y∞ и yмакс.
    #[test]
    fn scale_and_sign(w in waves(), k in -20..20_i32, negative: bool) {
        let c = w.curve(400);
        let scale = if negative { -ldexp(1.0, k) } else { ldexp(1.0, k) };
        let y: Vec<f64> = c.values().iter().map(|y| y * scale).collect();
        let other = Curve::new(c.times(), &y).unwrap();
        for (a, b) in [(Steady::Exact(1.0), Steady::Exact(scale)), (Steady::Tail, Steady::Tail)] {
            let (p, q) = (step_quality(&c, a, Band::FIVE, None), step_quality(&other, b, Band::FIVE, None));
            prop_assert_eq!(&numbers(&p)[1..], &numbers(&q)[1..]);
            prop_assert_eq!(p.y_max.map(|y| y * scale), q.y_max);
            prop_assert_eq!((p.settled, p.oscillations), (q.settled, q.oscillations));
        }
    }

    /// Полоса меняет только tр, N и статус.
    #[test]
    fn band_is_local(w in waves(), band in 0.001..0.3_f64, exact: bool) {
        let c = w.curve(300);
        let steady = if exact { Steady::Exact(1.0) } else { Steady::Tail };
        let of = |b| step_quality(&c, steady, b, None);
        let (p, q) = (of(Band::FIVE), of(Band::new(band)));
        prop_assert_eq!(p.y_inf, q.y_inf);
        prop_assert_eq!(&numbers(&p)[..4], &numbers(&q)[..4]);
        prop_assert_eq!(q.settling_time.is_ok(), q.settled.is_ok() && q.y_inf.is_ok());
        prop_assert_eq!(q.oscillations.is_ok(), q.settling_time.is_ok());
    }

    /// Любые биты на входе: без паники, а каждое число ответа конечно.
    #[test]
    fn any_bits(raw in prop::collection::vec(any::<(u64, u64)>(), 0..40), sorted: bool, y_inf: u64) {
        let t: Vec<f64> = raw.iter().enumerate()
            .map(|(i, x)| if sorted { i as f64 } else { f64::from_bits(x.0) }).collect();
        let y: Vec<f64> = raw.iter().map(|x| f64::from_bits(x.1)).collect();
        let c = Curve::new(&t, &y).unwrap();
        let at = |t: f64| Some((f64::from_bits(t.to_bits().rotate_left(17)), t - 3.0));
        let model = ModelFn::new(at, y.clone());
        for steady in [Steady::Tail, Steady::Exact(f64::from_bits(y_inf))] {
            for m in [None, Some(&model as &dyn Model)] {
                let q = step_quality(&c, steady, Band::TWO, m);
                let all = [q.y_inf, q.y_max, q.overshoot, q.peak_time, q.rise_time, q.settling_time];
                prop_assert!(all.iter().flatten().all(|x| x.is_finite()), "{:?}", q);
            }
        }
        let i = integrals_of_record(&t, &y).unwrap();
        prop_assert!([i.i1, i.i2].iter().flatten().all(|x| x.is_finite() && *x >= 0.0));
        prop_assert!(i.horizon.is_finite());
    }

    /// Погрешности η, μ и ψ покрывают любые корни внутри кругов.
    #[test]
    fn root_errors_cover(
        roots in prop::collection::vec((-3.0..0.5_f64, 0.0..5.0_f64, 0.0..0.3_f64, 0.0..1.0_f64, 0.0..6.3_f64), 1..8)
    ) {
        let point = |re, im, r| RootPoint::simple(re, im, r);
        let given: Vec<_> = roots.iter().map(|x| point(x.0, x.1, x.2)).collect();
        // сдвиг внутри круга; корни у оси сторону не меняют
        let moved: Vec<_> = roots.iter().map(|x| {
            point(x.0 + x.2 * x.3 * cos(x.4), x.1 + x.2 * x.3 * sin(x.4), 0.0)
        }).collect();
        let (a, b) = (root_quality(&given).unwrap(), root_quality(&moved).unwrap());
        let (x, y) = (a.eta.unwrap(), b.eta.unwrap());
        prop_assert!((x.value - y.value).abs() <= x.error + 1e-14);
        if a.counts.axis == 0 {
            prop_assert_eq!(a.stability, b.stability);
            if let (Ok(x), Ok(y)) = (a.mu, b.mu) {
                prop_assert!((x.value - y.value).abs() <= x.error * (1.0 + 1e-12) + 1e-12);
            }
            if let (Ok(x), Ok(y)) = (a.psi, b.psi) {
                prop_assert!((x.value - y.value).abs() <= x.error + 1e-12);
            }
        }
    }

    /// Кубика p³ + a₁p² + a₂p + A: граница Гурвица A = a₁a₂, ω = √a₂.
    #[test]
    fn cubic_gain(a1 in 0.3..5.0_f64, a2 in 0.3..5.0_f64, nodes in 3..12_usize, share in 0.2..0.8_f64) {
        let limit = a1 * a2;
        let end = limit / share;
        let system = |a: f64| Ok::<_, Error>(NodePoly::Poly((&Poly::new(vec![1.0, a1, a2, a])?).into()));
        let grid: Vec<LocusNode> = (0..=nodes).map(|k| {
            let value = 0.01 + end * k as f64 / nodes as f64;
            LocusNode { value, roots: cubic_roots(a1, a2, value) }
        }).collect();
        let q = critical(&grid, system, &()).unwrap();
        let c = q.first().unwrap();
        prop_assert!((c.value - limit).abs() <= 1e-14 * limit, "{} {}", c.value, limit);
        prop_assert!((c.omega - a2.sqrt()).abs() <= 1e-13, "{} {}", c.omega, a2.sqrt());
        prop_assert_eq!((c.before, c.after), (RootCount { right: 0, axis: 0 }, RootCount { right: 2, axis: 0 }));
        prop_assert!(c.before.stability() == Stability::Stable);
        prop_assert_eq!(q.events.len(), 1);
        let rough = compat::critical(&grid).unwrap().first().unwrap();
        prop_assert_eq!(rough.nodes, c.nodes);
        let step = end / nodes as f64;
        prop_assert!((rough.value - c.value).abs() <= step);
    }

    /// Пара подходит к оси внутри шага сетки: заходит за неё на 10⁻¹⁰…10⁻² или
    /// столько же не доходит. Re — несимметричная кривая четвёртой степени. Молча
    /// потерять два пересечения или выдумать их нельзя.
    #[test]
    fn narrow_window(
        depth in -10.0..-2.0_f64, center in 2.0..3.0_f64, skew in -0.15..0.15_f64,
        slope in -0.5..0.5_f64, c in 0.02..0.32_f64, inside in any::<bool>(),
    ) {
        check_turn(depth, center, skew, slope, c, inside);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(96) })]

    /// Уточнение по модели — то же, что очень частая сетка.
    #[test]
    fn model_is_the_limit_of_dense_nodes(w in waves()) {
        let q = step_quality(&w.curve(400), Steady::Exact(1.0), Band::FIVE, Some(&w));
        let dense = w.curve(20_000);
        let h = w.end() / 20_000.0;
        prop_assert!(q.y_inf == Ok(1.0));
        // у оборванного на подъёме окна σ и yмакс нет
        prop_assert!(q.y_max.is_ok() || q.y_max == Err(Missing::MaximumAtEdge));
        let top = dense.values().iter().copied().fold(0.0, f64::max);
        // узлы 20 000 точек не выше истинной вершины больше чем на шум
        if let Ok(y) = q.y_max {
            prop_assert!(y >= top - 1e-12 && y <= top + 40.0 * h * h, "{} {}", y, top);
        }
        if let Ok(t) = q.settling_time {
            let last = dense.values().iter().rposition(|y| (y - 1.0).abs() > 0.05);
            let last = last.map_or(0.0, |i| dense.times()[i]);
            prop_assert!(t >= last - 1e-9 && t <= last + h + 1e-9, "{} {}", t, last);
        }
        if let Ok(t) = q.peak_time {
            let (y, slope) = w.at(t).unwrap();
            prop_assert!(y > 1.0 && slope.abs() < 1e-11, "{}", slope);
        }
    }

    /// То же, но вершина намного острее и кривее: за один шаг пара проходит от −100 до оси
    /// и обратно, мимо неподвижной пары. BUG-010.
    #[test]
    fn sharp_window(
        depth in -10.0..-2.0_f64, center in 2.0..3.0_f64, skew in -0.6..0.6_f64,
        slope in -0.5..0.5_f64, order in -4.0..-0.4_f64, inside in any::<bool>(),
    ) {
        check_turn(depth, center, skew, slope, exp10(order), inside);
    }

    /// D = P + A·Q, степень Q на единицу больше: в узле A = 0 порядок ниже. Через ноль корень
    /// проходит при A = −P(0)/Q(0), и потеряться это не должно. BUG-010.
    #[test]
    fn order_drops_at_a_node(
        p in prop::collection::vec((0.05..10.0_f64, any::<bool>()), 1..4),
        q in prop::collection::vec((0.05..10.0_f64, any::<bool>()), 4),
        (gain, negative) in (0.05..20.0_f64, any::<bool>()), share in 0.02..0.98_f64,
        steps in 1..6_i32,
    ) {
        let product = |t: &[(f64, bool)]| t.iter().fold(vec![1.0], |c, (t, left)| {
            let t = if *left { *t } else { -t };
            let mut out: Vec<f64> = c.iter().map(|x| x * t).collect();
            out.push(0.0);
            c.iter().zip(&mut out[1..]).for_each(|(x, y)| *y += x);
            out
        });
        let (p, q) = (product(&p), product(&q[..=p.len()]));
        let gain = if negative { -gain } else { gain };
        let want = -1.0 / gain;
        let poly = |a: f64| {
            let low = core::iter::once(0.0).chain(p.iter().copied());
            let all: Vec<f64> = q.iter().zip(low).map(|(q, p)| p + a * gain * q).collect();
            let all = &all[all.iter().position(|x| *x != 0.0).unwrap()..];
            // сборка держит старший коэффициент положительным
            let all = all.iter().map(|x| x * all[0].signum()).collect();
            Ok::<_, Error>(Bounded::from(&Poly::new(all)?))
        };
        let step = want.abs() / share;
        let grid: Vec<LocusNode> = (-steps..=steps).map(|k| {
            let a = step * f64::from(k);
            LocusNode::new(a, &find(&poly(a).unwrap(), &()).unwrap())
        }).collect();
        let found = critical(&grid, |a| poly(a).map(NodePoly::Poly), &()).unwrap();
        let hit = |value: f64, omega: f64| omega < 1e-6 && (value - want).abs() < 1e-9 * step;
        prop_assert!(
            found.events.iter().any(|e| hit(e.value, e.omega)) || !found.unresolved.is_empty(),
            "{} {:?}", want, found
        );
    }

    /// Несколько пар с известными точками перехода, в том числе встречные
    /// внутри одного шага: найдены все, у каждой своя частота и счёт корней.
    #[test]
    fn known_crossings(
        pairs in prop::collection::vec((0.05..9.95_f64, 0.02..0.09_f64, any::<bool>()), 1..5),
        nodes in 4..12_usize,
    ) {
        for (i, a) in pairs.iter().enumerate() {
            prop_assume!(pairs[..i].iter().all(|b| (a.0 - b.0).abs() > 1e-3));
        }
        check_pairs(&pairs, nodes, 1e-11);
    }

}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(16) })]

    /// То же для порядка 11…19: обусловленность хуже, шумовая полоса шире.
    #[test]
    fn known_crossings_of_high_order(
        pairs in prop::collection::vec((0.05..9.95_f64, 0.02..0.09_f64, any::<bool>()), 5..10),
        nodes in 4..12_usize,
    ) {
        for (i, a) in pairs.iter().enumerate() {
            prop_assume!(pairs[..i].iter().all(|b| (a.0 - b.0).abs() > 1e-2));
        }
        check_pairs(&pairs, nodes, 1e-6);
    }
}

/// Re пары — кривая четвёртой степени с вершиной ±10^depth при A = center, рядом стоит
/// пара −0,3 ± j√5. Пересечений два или ни одного; другой ответ — только «не разделено».
fn check_turn(depth: f64, center: f64, skew: f64, slope: f64, c: f64, inside: bool) {
    let top = if inside { exp10(depth) } else { -exp10(depth) };
    let steep = skew * skew / c / 3.0 + 0.02;
    let poly = |a: f64| {
        let x = a - center;
        let s = top - x * x * (c + x * (skew + x * steep));
        let w = 2.0 + slope * (a - 2.5);
        let (b, d, e, f) = (-2.0 * s, s * s + w * w, 0.6, 5.09);
        let all = vec![1.0, b + e, d + b * e + f, d * e + b * f, d * f];
        Ok::<_, Error>(Bounded::from(&Poly::new(all)?))
    };
    let grid: Vec<LocusNode> = (0..6)
        .map(|k| LocusNode::new(f64::from(k), &find(&poly(f64::from(k)).unwrap(), &()).unwrap()))
        .collect();
    let q = critical(&grid, |a| poly(a).map(NodePoly::Poly), &()).unwrap();
    let want = if inside { 2 } else { 0 };
    assert!(q.events.len() == want || !q.unresolved.is_empty(), "{q:?}");
}

/// Пары (точка перехода r, скорость k, уходит влево): Re = ±k·(A − r),
/// |z| = 1, 2, 3…; ещё корень −1,5. Узлы — на [0; 10].
fn check_pairs(pairs: &[(f64, f64, bool)], nodes: usize, tolerance: f64) {
    let pair = |i: usize, a: f64| {
        let (at, k, left) = pairs[i];
        let k = if left { -k } else { k };
        (k * (a - at), 1.0 + i as f64)
    };
    let system = |a: f64| {
        let mut c = vec![1.0, 1.5];
        for i in 0..pairs.len() {
            let (re, w) = pair(i, a);
            let mut next = vec![0.0; c.len() + 2];
            for (j, x) in c.iter().enumerate() {
                next[j] += x;
                next[j + 1] -= 2.0 * re * x;
                next[j + 2] += w * w * x;
            }
            c = next;
        }
        Ok::<_, Error>(NodePoly::Poly((&Poly::new(c)?).into()))
    };
    let node = |n: usize| {
        let value = 10.0 * n as f64 / nodes as f64;
        let mut roots = vec![RootPoint::simple(-1.5, 0.0, 1e-12)];
        for i in 0..pairs.len() {
            let (re, w) = pair(i, value);
            let im = (w * w - re * re).sqrt();
            roots.extend([RootPoint::simple(re, im, 1e-12), RootPoint::simple(re, -im, 1e-12)]);
        }
        LocusNode { value, roots }
    };
    let grid: Vec<LocusNode> = (0..=nodes).map(node).collect();
    let q = critical(&grid, system, &()).unwrap();
    assert!(q.unresolved.is_empty(), "{q:?}");
    let mut want: Vec<_> =
        pairs.iter().enumerate().map(|(i, p)| (p.0, 1.0 + i as f64, p.2)).collect();
    want.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(q.events.len(), want.len(), "{q:?}");
    for (e, (value, omega, left)) in q.events.iter().zip(want) {
        assert!((e.value - value).abs() < tolerance, "{e:?} {value}");
        assert!((e.omega - omega).abs() < 10.0 * tolerance, "{e:?} {omega}");
        let (more, less) = if left { (e.before, e.after) } else { (e.after, e.before) };
        assert_eq!(more.right, less.right + 2);
    }
    assert_eq!(compat::critical(&grid).unwrap().events.len(), pairs.len());
}

/// Корни кубики: вещественный — делением пополам, пара — из квадратного.
fn cubic_roots(a1: f64, a2: f64, a: f64) -> Vec<RootPoint> {
    let p = |x: f64| ((x + a1) * x + a2) * x + a;
    let (mut lo, mut hi) = (-(1.0 + a1 + a2 + a), 0.0);
    for _ in 0..200 {
        let m = 0.5 * (lo + hi);
        if p(m) < 0.0 { lo = m } else { hi = m }
    }
    let x = 0.5 * (lo + hi);
    let (b, c) = (a1 + x, a2 + (a1 + x) * x);
    let d = b * b / 4.0 - c;
    let root = |z: Complex| RootPoint::simple(z.re, z.im, 1e-12);
    let s = d.abs().sqrt();
    let pair = if d < 0.0 {
        [Complex::new(-b / 2.0, s), Complex::new(-b / 2.0, -s)]
    } else {
        [Complex::new(-b / 2.0 + s, 0.0), Complex::new(-b / 2.0 - s, 0.0)]
    };
    vec![root(Complex::new(x, 0.0)), root(pair[0]), root(pair[1])]
}
