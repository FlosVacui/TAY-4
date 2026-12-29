//! Свойства частотных расчётов (М-E-001…М-E-011) на случайных каналах.
#![allow(clippy::unwrap_used, missing_docs)]

use proptest::prelude::*;
use tay4_core::freq::{
    AxisLine, Channel, Field, Found, Gap, Phase, Range, Term, bandwidth, bode, crossings,
    frequency_table, margins, nyquist, peak,
};
use tay4_core::math::{exp10, ldexp};
use tay4_core::roots::{self, Roots, Side, Status};
use tay4_core::tf::Trust;
use tay4_core::{Bounded, Dd, Poly};

fn p(c: &[f64]) -> Bounded {
    Bounded::from(&Poly::new(c.to_vec()).unwrap())
}

fn term(factors: Vec<Bounded>, tau: f64) -> Term {
    Term::new(factors, Dd::from(tau)).unwrap()
}

/// Корень или пара.
fn factor() -> impl Strategy<Value = Bounded> {
    let size = (-2.0..2.0f64).prop_map(exp10);
    prop_oneof![
        // (p + a), справа и слева
        (size.clone(), any::<bool>()).prop_map(|(a, left)| p(&[1.0, if left { a } else { -a }])),
        // p² + 2ζωp + ω²
        (size.clone(), -0.9..0.9f64).prop_map(|(w, zeta)| p(&[1.0, 2.0 * zeta * w, w * w])),
        // пара на оси
        size.prop_map(|w| p(&[1.0, 0.0, w * w])),
        Just(p(&[1.0, 0.0])),
    ]
}

fn rational(top: usize) -> impl Strategy<Value = Channel> {
    let side = |n| prop::collection::vec(factor(), 0..n);
    (side(top / 2), side(top), -3.0..3.0f64, any::<bool>(), 0.0..3.0f64).prop_map(
        |(mut n, d, k, minus, tau)| {
            n.push(p(&[if minus { -exp10(k) } else { exp10(k) }]));
            let tau = if tau < 1.0 { 0.0 } else { tau };
            Channel::new(&[term(n, tau)], &[term(d, 0.0)]).unwrap()
        },
    )
}

/// Дробь с разными запаздываниями внутри числителя и знаменателя.
fn delayed() -> impl Strategy<Value = Channel> {
    let k =
        || (-1.5..1.5f64, any::<bool>()).prop_map(|(x, m)| if m { -exp10(x) } else { exp10(x) });
    let lag = || (-1.5..1.0f64).prop_map(|t| p(&[exp10(t), 1.0]));
    let part = move || (k(), prop::collection::vec(lag(), 0..3), 0.0..4.0f64);
    (prop::collection::vec(part(), 1..3), prop::collection::vec(part(), 1..4)).prop_filter_map(
        "нулевой канал",
        |(num, den)| {
            let side = |v: Vec<(f64, Vec<Bounded>, f64)>| -> Vec<Term> {
                v.into_iter()
                    .map(|(k, mut f, tau)| {
                        f.push(p(&[k]));
                        term(f, if tau < 1.0 { 0.0 } else { tau })
                    })
                    .collect()
            };
            Channel::new(&side(num), &side(den)).ok()
        },
    )
}

fn grid(n: i32) -> impl Iterator<Item = f64> {
    (0..=n).map(move |i| exp10(-2.0 + 4.0 * f64::from(i) / f64::from(n)))
}

/// Все частоты единичного модуля: таблица повторяется правее найденной.
fn all_cuts(phase: &Phase<'_>) -> Vec<(f64, bool)> {
    let (mut from, mut list) = (1e-2, Vec::new());
    while let Ok(range) = Range::new(from, 1e2) {
        let t = frequency_table(phase, range, &()).unwrap();
        // полюс, у которого |M| > 1 лишь ближе одного разряда f64 к частоте,
        // честно остаётся неразрешённым участком
        let pole = |w: f64| {
            phase.axis_points().iter().any(|x| x.poles > 0 && (x.omega - w).abs() < 1e-11 * w)
        };
        assert!(t.cut.gaps.iter().all(|g| pole(g.from) && pole(g.to)), "{:?}", t.cut.gaps);
        let Some(c) = t.cut.value() else { break };
        list.push((c.omega, c.touch));
        from = c.omega * (1.0 + 1e-14);
        assert!(list.len() < 500);
    }
    list
}

/// Каждая смена знака |M| − 1 на густой сетке объяснена найденной частотой, а
/// число частот между узлами той же чётности.
fn cuts_match(ch: &Channel) -> Result<(), TestCaseError> {
    let phase = Phase::track(ch, 1e2, &()).unwrap();
    let cuts = all_cuts(&phase);
    let mut last: Option<(f64, f64)> = None;
    for w in grid(3000) {
        let Ok(level) = ch.at(w).unwrap().level() else {
            last = None;
            continue;
        };
        if level.abs() < 1e-9 {
            last = None;
            continue;
        }
        if let Some((a, before)) = last {
            // срезы по обе стороны узкого полюса могут попасть в один разряд f64
            if phase.axis_points().iter().any(|x| x.omega > a && x.omega < w) {
                last = Some((w, level));
                continue;
            }
            let inside = cuts.iter().filter(|c| c.0 > a && c.0 < w && !c.1).count();
            prop_assert_eq!(inside % 2 == 1, before * level < 0.0, "[{}; {}] {:?}", a, w, cuts);
        }
        last = Some((w, level));
    }
    for (w, _) in cuts {
        // рядом с узким полюсом уровень меняется на дБ за один разряд частоты
        let level = |k: f64| ch.at(w * (1.0 + k)).unwrap().level();
        // а в самом полюсе уровня нет: он выше любого
        let above = |k: f64| level(k).is_err() || level(k).unwrap() > 0.0;
        let changes = above(-1e-15) != above(1e-15);
        prop_assert!(changes || level(0.0).unwrap().abs() < 1e-6, "{}", w);
    }
    Ok(())
}

/// Между точками нет скачка: делением пополам приращение дробится до 20°.
fn smooth(at: &dyn Fn(f64) -> Option<f64>, a: (f64, f64), b: (f64, f64), depth: u32) -> bool {
    if (a.1 - b.1).abs() < 20.0 {
        return true;
    }
    let w = 0.5 * (a.0 + b.0);
    let Some(d) = at(w).filter(|_| depth < 45) else { return false };
    smooth(at, a, (w, d), depth + 1) && smooth(at, (w, d), b, depth + 1)
}

/// Точный счёт срезов рядом со скоплением: многочлен |N|² − |D|² от t = ω² в
/// дробях и цепь Штурма. Ничего общего с поиском ядра.
mod exact {
    use dashu_base::{Gcd, Sign, UnsignedAbs};
    use dashu_int::{IBig, UBig};

    /// Целые коэффициенты по возрастанию степеней. Все входы — f64, то есть
    /// двоичные дроби: общий множитель 2ᵏ знаков не меняет.
    type Poly = Vec<IBig>;

    /// x·2ᵏ точно; k не меньше длины дробной части.
    fn scaled(x: f64, k: usize) -> IBig {
        let bits = x.abs().to_bits();
        let e = (bits >> 52) as usize;
        let m = IBig::from(bits & ((1 << 52) - 1) | if e > 0 { 1 << 52 } else { 0 });
        // |x| = m·2^(e − 1075)
        let v = match (e.max(1) + k).checked_sub(1075) {
            Some(up) => m << up,
            None => {
                let down = 1075 - e.max(1) - k;
                assert_eq!((&m >> down) << down, m, "{x:e} не помещается");
                m >> down
            }
        };
        if x < 0.0 { -v } else { v }
    }

    fn mul(a: &Poly, b: &Poly) -> Poly {
        let mut r = vec![IBig::ZERO; a.len() + b.len() - 1];
        for (i, x) in a.iter().enumerate() {
            for (j, y) in b.iter().enumerate() {
                r[i + j] += x * y;
            }
        }
        r
    }

    fn sub(a: &Poly, b: &Poly) -> Poly {
        let at = |p: &Poly, i: usize| p.get(i).cloned().unwrap_or(IBig::ZERO);
        primitive((0..a.len().max(b.len())).map(|i| at(a, i) - at(b, i)).collect())
    }

    fn derivative(p: &Poly) -> Poly {
        p.iter().enumerate().skip(1).map(|(i, x)| x * IBig::from(i)).collect()
    }

    /// Без старших нулей и общего множителя коэффициентов.
    fn primitive(mut p: Poly) -> Poly {
        while p.len() > 1 && p.last() == Some(&IBig::ZERO) {
            p.pop();
        }
        let size = |x: &IBig| x.clone().unsigned_abs();
        let g = p.iter().filter(|x| **x != IBig::ZERO).map(size).reduce(|a, b| a.gcd(b));
        let g = IBig::from(g.unwrap_or(UBig::ONE));
        p.iter().map(|x| x / &g).collect()
    }

    /// −(a mod b) с точностью до положительного множителя.
    fn next(a: &Poly, b: &Poly) -> Poly {
        let mut r = a.clone();
        let lead = b.last().unwrap();
        let size = IBig::from(lead.clone().unsigned_abs());
        while r.len() >= b.len() {
            let top = r.pop().unwrap();
            let top = if *lead < IBig::ZERO { -top } else { top };
            let shift = r.len() + 1 - b.len();
            for x in &mut r {
                *x *= &size;
            }
            for (i, y) in b[..b.len() - 1].iter().enumerate() {
                r[shift + i] -= &top * y;
            }
        }
        if r.is_empty() {
            r.push(IBig::ZERO);
        }
        primitive(r.iter().map(|x| -x).collect())
    }

    /// Знак p(n/2ᵏ).
    fn sign(p: &Poly, n: &IBig, k: usize) -> Option<Sign> {
        let top = p.len() - 1;
        let v = p
            .iter()
            .enumerate()
            .rev()
            .fold(IBig::ZERO, |s, (i, x)| s * n + (x.clone() << (k * (top - i))));
        (v != IBig::ZERO).then(|| v.sign())
    }

    /// Простые корни на [lo; hi]: деление пополам до 2⁻⁷⁰ исходной длины.
    fn roots(p: &Poly, lo: f64, hi: f64) -> Vec<f64> {
        const K: usize = 180;
        let mut chain = vec![p.clone(), primitive(derivative(p))];
        while chain.last().unwrap().len() > 1 {
            let r = next(&chain[chain.len() - 2], &chain[chain.len() - 1]);
            if r == [IBig::ZERO] {
                break;
            }
            chain.push(r);
        }
        let changes = |t: &IBig| {
            let s: Vec<Sign> = chain.iter().filter_map(|p| sign(p, t, K)).collect();
            s.windows(2).filter(|w| w[0] != w[1]).count()
        };
        let mut stack = vec![(scaled(lo, K), scaled(hi, K), 0)];
        let mut out = Vec::new();
        while let Some((mut a, mut b, depth)) = stack.pop() {
            let n = changes(&a) - changes(&b);
            if n == 0 {
                continue;
            }
            if n == 1 {
                // один простой корень: дальше хватает знака самого многочлена
                let left = sign(p, &a, K);
                for _ in depth..70 {
                    let c: IBig = (&a + &b) >> 1;
                    if sign(p, &c, K) == left { a = c } else { b = c }
                }
                out.push(a.to_f64().value() / tay4_core::math::ldexp(1.0, K as i32));
                continue;
            }
            assert!(depth < 100, "кратный корень");
            let c: IBig = (&a + &b) >> 1;
            stack.push((c.clone(), b, depth + 1));
            stack.push((a, c, depth + 1));
        }
        out.sort_by(f64::total_cmp);
        out
    }

    /// Π((b − t)² + a²t)·k² в целых: |p² + ap + b|² = (b − t)² + a²t. Порядок
    /// масштаба у обеих сторон дроби делается одинаковым.
    fn modulus(quads: &[(f64, f64)], k: f64, count: usize) -> Poly {
        const E: usize = 300;
        let k = scaled(k, E);
        let mut r = vec![&k * &k];
        for i in 0..count {
            r = match quads.get(i) {
                Some(&(a, b)) => {
                    let (a, b) = (scaled(a, E), scaled(b, E));
                    let one: IBig = IBig::ONE << (2 * E);
                    mul(&r, &vec![&b * &b, &a * &a - ((&b << 1) << E), one])
                }
                None => r.iter().map(|x| x.clone() << (2 * E)).collect(),
            };
        }
        r
    }

    /// Частоты |M| = 1 и стационарные точки |M|² канала k·ΠN/ΠD.
    pub(super) fn cuts_and_peaks(
        k: f64,
        num: &[(f64, f64)],
        den: &[(f64, f64)],
        (lo, hi): (f64, f64),
    ) -> (Vec<f64>, Vec<f64>) {
        let count = num.len().max(den.len());
        let (n, d) = (modulus(num, k, count), modulus(den, 1.0, count));
        let (nk, dk) = (primitive(n.clone()), primitive(d.clone()));
        let slope = sub(&mul(&derivative(&nk), &dk), &mul(&nk, &derivative(&dk)));
        let run =
            |p: &Poly| roots(p, lo * lo, hi * hi).into_iter().map(f64::sqrt).collect::<Vec<_>>();
        (run(&sub(&n, &d)), run(&slope))
    }

    #[test]
    fn reference_itself() {
        // 2/(p² + 2): |M| = 1 при ω = 0 и 2; 1/(p² + 0,6p + 1): пик √0,82
        let (cuts, _) = cuts_and_peaks(2.0, &[], &[(0.0, 2.0)], (0.5, 3.0));
        assert!(cuts.len() == 1 && (cuts[0] - 2.0).abs() < 1e-15, "{cuts:?}");
        let (_, peaks) = cuts_and_peaks(1.0, &[], &[(0.6, 1.0)], (0.5, 3.0));
        assert!(peaks.len() == 1 && (peaks[0] - 0.82f64.sqrt()).abs() < 1e-15, "{peaks:?}");
    }
}

/// Скопление слабо затухающих пар около ω = 1. `s` — относительный разнос.
#[derive(Clone, Debug)]
struct Cluster {
    s: f64,
    num: Vec<(f64, f64)>,
    den: Vec<(f64, f64)>,
    k: f64,
}

impl Cluster {
    fn range(&self) -> (f64, f64) {
        let w = (40.0 * self.s).min(0.5);
        (1.0 - w, 1.0 + w)
    }

    fn quads(v: &[(f64, f64)]) -> Vec<Bounded> {
        v.iter().map(|&(a, b)| p(&[1.0, a, b])).collect()
    }

    fn terms(&self, k: f64) -> (Term, Term) {
        let mut n = Self::quads(&self.num);
        n.push(p(&[k]));
        (term(n, 0.0), term(Self::quads(&self.den), 0.0))
    }

    fn channel(&self) -> Channel {
        let (n, d) = self.terms(self.k);
        Channel::new(&[n], &[d]).unwrap()
    }

    /// Узлы по скоплению: без них событий такого масштаба не увидеть.
    fn grid(&self, n: i32) -> impl Iterator<Item = f64> {
        let (lo, hi) = self.range();
        (1..n).map(move |i| lo + (hi - lo) * f64::from(i) / f64::from(n))
    }
}

/// Разнос от 10⁻¹⁰ до 10⁻², от двух до пяти полюсов, до двух нулей.
fn cluster() -> impl Strategy<Value = Cluster> {
    let quad = || (-3.0..3.0f64, -1.7..0.5f64);
    let side = move |r| prop::collection::vec(quad(), r);
    (-10.0..-2.0f64, side(2..6), side(0..3), -1.0..1.0f64).prop_map(|(x, den, num, gain)| {
        let s = exp10(x);
        let make = |v: Vec<(f64, f64)>| -> Vec<(f64, f64)> {
            v.into_iter()
                .map(|(shift, zeta)| {
                    let w = 1.0 + s * shift;
                    (2.0 * s * exp10(zeta) * w, w * w)
                })
                .collect()
        };
        let mut c = Cluster { s, num: make(num), den: make(den), k: 1.0 };
        // усиление — около уровня пика, иначе срезов почти не бывает
        let ch = c.channel();
        let top = c.grid(300).map(|w| ch.at(w).unwrap().modulus().unwrap()).fold(0.0, f64::max);
        c.k = exp10(0.4 * gain) / top;
        c
    })
}

fn inside(gaps: &[Gap], w: f64) -> bool {
    gaps.iter().any(|g| g.from <= w && w <= g.to)
}

/// Все срезы диапазона и все неразрешённые участки.
fn cuts_and_gaps(ch: &Channel, (lo, hi): (f64, f64)) -> (Vec<(f64, bool)>, Vec<Gap>) {
    let phase = Phase::track(ch, hi, &()).unwrap();
    let (mut from, mut cuts, mut gaps) = (lo, Vec::new(), Vec::new());
    while let Ok(range) = Range::new(from, hi) {
        let t = frequency_table(&phase, range, &()).unwrap().cut;
        gaps.extend(&t.gaps);
        let Some(c) = t.value() else { break };
        cuts.push((c.omega, c.touch));
        from = c.omega * (1.0 + 4e-15);
        assert!(cuts.len() < 200);
    }
    (cuts, gaps)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

    /// М-E-005 и М-E-006: корни и продолжение дают один номер оборота.
    #[test]
    fn roots_and_track_agree(ch in rational(9)) {
        let track = Phase::track(&ch, 1e2, &()).unwrap();
        prop_assert!(track.gap(1e2).is_none());
        let (num, den) = ch.ratio().unwrap().unwrap();
        let (num, den) = (roots::find(&num, &()).unwrap(), roots::find(&den, &()).unwrap());
        let touches = |r: &Roots| {
            r.groups().iter().any(|g| g.side() == Side::Axis && (g.center.re, g.radius) != (0.0, 0.0))
        };
        let ready = num.status() == Status::Ready && den.status() == Status::Ready;
        let by_roots = Phase::from_roots(&ch, &num, &den);
        // отказ — только из-за неразделённых корней, круга на оси или кругов,
        // которые вместе сдвигают угол больше чем на 3 рад
        let blur: f64 = num.groups().iter().chain(den.groups()).map(|g| {
            if g.radius == 0.0 { 0.0 } else { g.multiplicity as f64 * (g.radius / g.center.re.abs()) }
        }).sum();
        prop_assert!(by_roots.is_none() || (ready && !touches(&num) && !touches(&den)));
        prop_assert!(by_roots.is_some() || !ready || touches(&num) || touches(&den) || blur > 1.5);
        if let Some(roots) = by_roots {
            prop_assert_eq!(roots.start(), track.start());
            for w in grid(60) {
                let q = ch.at(w).unwrap();
                let (a, b) = (track.at(&q), roots.at(&q));
                prop_assert_eq!(a, b, "{}", w);
            }
        }
    }

    /// М-E-010: поиск среза не теряет корней.
    #[test]
    fn rational_cuts_are_complete(ch in rational(7)) {
        cuts_match(&ch)?;
    }

    /// М-E-010 с разными запаздываниями внутри канала.
    #[test]
    fn delayed_cuts_are_complete(ch in delayed()) {
        cuts_match(&ch)?;
    }

    /// М-E-010 на скоплении корней: каждый точный срез найден или лежит в
    /// неразрешённом участке, выдуманных нет. То же с наибольшим модулем.
    #[test]
    fn clustered_roots_are_found_or_enclosed(c in cluster()) {
        let (range, ch) = (c.range(), c.channel());
        let (exact, peaks) = exact::cuts_and_peaks(c.k, &c.num, &c.den, range);
        let (cuts, gaps) = cuts_and_gaps(&ch, range);
        let close = |a: f64, b: f64| (a - b).abs() <= 3e-14;
        for &w in &exact {
            let known = cuts.iter().any(|c| close(c.0, w)) || inside(&gaps, w);
            prop_assert!(known, "потерян {} из {:?}: {:?} {:?}", w, exact, cuts, gaps);
        }
        for &(w, touch) in &cuts {
            let near = exact.iter().filter(|x| close(**x, w)).count();
            prop_assert!(near > 0 || touch, "выдуман {}: {:?}", w, exact);
        }
        // касание — только там, где уровень неотличим от нуля
        for &(w, _) in cuts.iter().filter(|c| c.1) {
            let level = ch.at(w).unwrap().level().unwrap();
            prop_assert!(level.abs() < 1e-10, "{} {}", w, level);
        }
        let top = peak(&ch, range.1, &()).unwrap();
        let highest = peaks.iter().map(|&w| ch.at(w).unwrap().modulus().unwrap()).fold(0.0, f64::max);
        if let Found::At(t) = top.found {
            let lost = t.value < highest * (1.0 - 1e-9);
            prop_assert!(!lost || !top.is_complete(), "{} < {} {:?}", t.value, highest, top.gaps);
        }
    }

    /// То же, когда в знаменателе есть слагаемое с другой задержкой, а в
    /// числителе — вынесенная: эталон — сетка по скоплению.
    #[test]
    fn clustered_sums_with_delays_are_complete(
        c in cluster(),
        (part, tau, lead) in (-2.0..0.5f64, 0.5..6.0f64, 0.0..3.0f64),
    ) {
        let (_, d) = c.terms(c.k);
        // добавка того же порядка, что сам знаменатель в скоплении
        let size = Channel::new(std::slice::from_ref(&d), &[term(vec![p(&[1.0])], 0.0)]).unwrap();
        let least = c.grid(300).map(|w| size.at(w).unwrap().modulus().unwrap()).fold(f64::MAX, f64::min);
        let extra = term(vec![p(&[least * exp10(part)])], tau);
        // у половины каналов общая задержка вынесена, у половины — нет
        let shift = if lead < 1.0 { 0.0 } else { lead };
        let mut num = Cluster::quads(&c.num);
        num.push(p(&[c.k]));
        let ch = Channel::new(&[term(num, shift)], &[d, extra]).unwrap();
        let (cuts, gaps) = cuts_and_gaps(&ch, c.range());
        let mut last: Option<(f64, f64)> = None;
        for w in c.grid(6000) {
            let Ok(level) = ch.at(w).unwrap().level() else { last = None; continue };
            if let Some((a, before)) = last {
                let near = |x: f64| x >= a * (1.0 - 1e-15) && x <= w * (1.0 + 1e-15);
                let vague = gaps.iter().any(|g| g.from <= w && g.to >= a)
                    || cuts.iter().any(|c| near(c.0) && (c.1 || c.0 - a < 1e-15 || w - c.0 < 1e-15));
                let count = cuts.iter().filter(|c| c.0 > a && c.0 < w).count();
                prop_assert!(vague || (count % 2 == 1) == (before * level < 0.0), "[{}; {}] {:?}", a, w, cuts);
            }
            last = Some((w, level));
        }
        // Пара срезов внутри одной клетки чётности не меняет: её выдаёт вершина
        // уровня между узлами, найденная троичным делением
        let level = |w: f64| ch.at(w).unwrap().level().unwrap_or(f64::NAN);
        let nodes: Vec<(f64, f64)> = c.grid(6000).map(|w| (w, level(w))).collect();
        let mut highest = 0.0_f64;
        for t in nodes.windows(3) {
            highest = highest.max(ch.at(t[1].0).unwrap().modulus().unwrap_or(0.0));
            let up = t[1].1 < 0.0;
            let outer = if up { t[0].1.max(t[2].1) } else { t[0].1.min(t[2].1) };
            if t[1].1.is_nan() || outer.is_nan() || (t[1].1 > outer) != up || outer * t[1].1 <= 0.0 {
                continue;
            }
            let (mut a, mut b) = (t[0].0, t[2].0);
            for _ in 0..60 {
                let (x, y) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
                if (level(x) < level(y)) == up { a = x } else { b = y }
            }
            // 10⁻¹⁰ дБ — запас на округление частоты
            let top = level(0.5 * (a + b));
            if top * t[1].1 < 0.0 && top.abs() > 1e-10 {
                let hit = cuts.iter().any(|c| c.0 > t[0].0 && c.0 < t[2].0)
                    || gaps.iter().any(|g| g.from <= t[2].0 && g.to >= t[0].0);
                prop_assert!(hit, "пара в [{}; {}]: {} {:?}", t[0].0, t[2].0, top, cuts);
            }
        }
        let best = peak(&ch, 2.0, &()).unwrap();
        let reached = best.value().is_none_or(|t| t.value >= highest * (1.0 - 1e-12));
        prop_assert!(reached || !best.is_complete(), "{:?} < {}", best, highest);
        let phase = Phase::track(&ch, 2.0, &()).unwrap();
        let (lo, hi) = c.range();
        let real = crossings(&phase, Range::new(lo, hi).unwrap(), AxisLine::Real, &()).unwrap();
        let mut last: Option<(f64, f64)> = None;
        for w in c.grid(6000) {
            let Ok(z) = ch.at(w).unwrap().nyquist() else { last = None; continue };
            if let Some((a, before)) = last {
                // Точка у самого узла (ближе разряда) не попадает ни в одну из двух клеток, а
                // знак Im в узле уже сменился: клетка неясна, как и у срезов (BUG-011)
                let near = |x: f64| x >= a * (1.0 - 1e-15) && x <= w * (1.0 + 1e-15);
                let vague = real.gaps.iter().any(|g| g.from <= w && g.to >= a)
                    || real.points.iter().any(|c| {
                        near(c.omega) && (c.touch || c.omega - a < 1e-15 || w - c.omega < 1e-15)
                    });
                let count = real.points.iter().filter(|c| c.omega > a && c.omega < w).count();
                prop_assert!(vague || (count % 2 == 1) == (before * z.im < 0.0), "ось [{}; {}]", a, w);
            }
            last = Some((w, z.im));
        }
    }

    /// М-E-006: фаза непрерывна на мелкой сетке и не зависит от конца пути.
    #[test]
    fn delayed_phase_is_continuous(ch in delayed()) {
        let long = Phase::track(&ch, 50.0, &()).unwrap();
        let short = Phase::track(&ch, 5.0, &()).unwrap();
        prop_assert!(long.gap(50.0).is_none());
        let axis = long.axis_points();
        let at = |w: f64| long.at(&ch.at(w).unwrap()).degrees.ok();
        let mut last: Option<(f64, f64)> = None;
        for i in 0..4000 {
            let w = 1e-3 + 5e-3 * f64::from(i);
            let q = ch.at(w).unwrap();
            let v = long.at(&q);
            if w <= 5.0 {
                prop_assert_eq!(v, short.at(&q));
            }
            let Ok(d) = v.degrees else { last = None; continue };
            if let Some((a, before)) = last {
                // скачок законен только на нуле или полюсе оси
                let jump = axis.iter().any(|x| x.omega > a && x.omega < w);
                prop_assert!(jump || smooth(&at, (a, before), (w, d), 0), "{} {} {}", w, before, d);
            }
            last = Some((w, d));
        }
    }

    /// М-E-009, М-E-011: у каждого пересечения вторая координата — ноль, а
    /// первая критическая частота есть в общем списке.
    #[test]
    fn crossings_contain_the_critical_frequency(ch in delayed()) {
        let phase = Phase::track(&ch, 1e2, &()).unwrap();
        let range = Range::new(1e-2, 30.0).unwrap();
        let real = crossings(&phase, range, AxisLine::Real, &()).unwrap();
        for c in &real.points {
            let z = ch.at(c.omega).unwrap().nyquist().unwrap();
            let slope = 1.0 + c.omega * 30.0;
            prop_assert!(z.im.abs() <= 1e-9 * slope * z.abs().max(1e-300), "{:?} {:?}", c, z);
        }
        let m = margins(&phase, range, &()).unwrap();
        if let Found::At(c) = m.critical.found {
            let first = real.points.iter().find(|x| x.value < 0.0 && !x.touch).unwrap();
            prop_assert!((first.omega - c.omega).abs() <= 1e-14 * c.omega, "{:?} {:?}", first, c);
        }
    }

    /// М-K-101…103: ни один узел сетки не выше максимума, а до полосы |Φ| не
    /// падает ниже A₀/√2.
    #[test]
    fn nothing_is_above_the_peak(ch in delayed()) {
        let (top, band) = (peak(&ch, 1e2, &()).unwrap(), bandwidth(&ch, 1e2, &()).unwrap());
        if let Found::At(t) = top.found {
            prop_assert!(top.is_complete());
            let a0 = ch.at(0.0).unwrap().modulus().unwrap();
            let edge = band.value().copied().unwrap_or(1e2);
            for w in grid(2000) {
                let a = ch.at(w).unwrap().modulus().unwrap();
                prop_assert!(a <= t.value * (1.0 + 1e-12), "{} {} {:?}", w, a, t);
                if a0 > 1e-9 && w < edge {
                    prop_assert!(a >= a0 / 2f64.sqrt() * (1.0 - 1e-12), "{} {} {}", w, a, edge);
                }
            }
        }
    }

    /// М-E-002: общий множитель числителя и знаменателя точку не меняет.
    #[test]
    fn common_scale_is_invisible(
        c in prop::collection::vec(-5.0..5.0f64, 2..8),
        d in prop::collection::vec(0.1..5.0f64, 2..8),
        k in -300i32..300,
        x in -3.0..3.0f64,
    ) {
        prop_assume!(c[0] != 0.0);
        let scaled = |v: &[f64]| -> Vec<f64> { v.iter().map(|x| ldexp(*x, k)).collect() };
        let a = Channel::from_ratio(&p(&c), &p(&d)).unwrap();
        let b = Channel::from_ratio(&p(&scaled(&c)), &p(&scaled(&d))).unwrap();
        let w = exp10(x);
        prop_assert_eq!(a.at(w).unwrap().value(), b.at(w).unwrap().value());
    }

    /// Правило 3 ADR-0002: на любых конечных числах нет паники и нет NaN.
    #[test]
    fn no_panic_and_no_nan(
        c in prop::collection::vec(any::<f64>().prop_filter("конечные", |x| x.is_finite()), 1..6),
        d in prop::collection::vec(any::<f64>().prop_filter("конечные", |x| x.is_finite()), 1..6),
        t in prop_oneof![Just(0.0), 1e-10..1e10f64, 1e200..1e300f64],
        w in prop_oneof![1e-6..1e6f64, 1e-300..1e300f64],
    ) {
        let (n, m) = (term(vec![p(&c)], t), term(vec![p(&d)], 0.0));
        for (num, den) in [
            (vec![n.clone()], vec![m.clone()]),
            (vec![n.clone(), m.clone()], vec![m, n]),
        ] {
            let Ok(ch) = Channel::new(&num, &den) else { continue };
            let q = ch.at(w).unwrap();
            for v in [q.modulus(), q.level(), q.nyquist().map(|z| z.re), q.popov().map(|z| z.im)] {
                prop_assert!(v.is_err() || v.unwrap().is_finite());
            }
            let f = Phase::track(&ch, 10.0, &()).unwrap();
            for w in [w, 1e-3, 1.0] {
                let v = f.at(&ch.at(w).unwrap()).degrees;
                prop_assert!(v.is_err() || v.unwrap().is_finite());
            }
        }
    }
}

/// Регрессия: участок с запаздыванием, известным лишь границей, отсеивался по
/// углу центра круга, и первая критическая частота 8,095 терялась.
#[test]
fn first_critical_frequency_is_not_skipped() {
    let num = [
        term(
            vec![
                p(&[0.782_007_202_790_079_5, 1.0]),
                p(&[0.242_677_991_326_528_48, 1.0]),
                p(&[-0.130_969]),
            ],
            0.0,
        ),
        term(vec![p(&[1.521_728])], 2.661_373_743_223_017_6),
    ];
    let ch = Channel::new(&num, &[term(vec![p(&[22.995_68])], 2.901_796_881_632_114_5)]).unwrap();
    let phase = Phase::track(&ch, 1e2, &()).unwrap();
    let m = margins(&phase, Range::new(1e-2, 30.0).unwrap(), &()).unwrap();
    let c = m.critical.value().unwrap();
    assert!((c.omega - 8.095).abs() < 1e-3 && c.turn == 180.0, "{c:?}");
}

/// Регрессия: у обхода полюса 8,72 остаток вдали от центра тонул в ошибке f64,
/// и таблица называла касанием частоту 0,0124, где |M| ≈ 0,04.
#[test]
fn tail_of_a_detour_is_not_a_touch() {
    let den = vec![
        p(&[1.0, 0.001_661_752_784_472_334, 0.000_154_824_349_842_266_07]),
        p(&[1.0, 0.0, 76.101_157_213_930_42]),
    ];
    let num = vec![p(&[0.005_448_193_241_706_865, 0.0])];
    let ch = Channel::new(&[term(num, 0.0)], &[term(den, 0.0)]).unwrap();
    let phase = Phase::track(&ch, 1e2, &()).unwrap();
    let t = frequency_table(&phase, Range::TABLE, &()).unwrap();
    let cut = t.cut.value().unwrap();
    assert!((cut.omega - 8.723_6).abs() < 1e-3 && !cut.touch, "{cut:?}");
}

/// Найквист целиком конечен, а отметки и полюсы на месте.
#[test]
fn curves_of_a_closed_loop() {
    // Φ: знаменатель p(p + 1) + 2e^(−0,3p) + 0,5p·e^(−0,1p)
    let den = [
        term(vec![p(&[1.0, 0.0]), p(&[1.0, 1.0])], 0.0),
        term(vec![p(&[2.0])], 0.3),
        term(vec![p(&[0.5, 0.0])], 0.1),
    ];
    let ch = Channel::new(&[term(vec![p(&[2.0])], 0.3)], &den).unwrap();
    let phase = Phase::track(&ch, 1e4, &()).unwrap();
    assert!(phase.gap(1e4).is_none());
    let field = Field { x: (-3.0, 2.0), y: (-2.0, 3.0), pixel: (0.01, 0.01) };
    let r = nyquist(&ch, false, 0.01, &field, &[1.0, 2.0], &[], &()).unwrap();
    assert!(r.points.iter().all(|q| q.at.unwrap().is_finite()));
    assert!(r.truncated.is_none());
    let b = bode(&phase, &grid(500).collect::<Vec<_>>(), &()).unwrap();
    assert!(b.points.iter().all(|q| q.level.is_ok() && q.phase.trust == Trust::Reliable));
}

/// Правило 4 ADR-0002: числа не зависят от числа потоков.
#[cfg(feature = "parallel")]
#[test]
fn threads_do_not_change_the_curve() {
    let ch = Channel::new(
        &[term(vec![p(&[2.0])], 0.4)],
        &[term(vec![p(&[1.0, 0.3, 1.0]), p(&[0.1, 1.0])], 0.0), term(vec![p(&[1.0])], 1.7)],
    )
    .unwrap();
    let phase = Phase::track(&ch, 1e2, &()).unwrap();
    let omegas: Vec<f64> = grid(5000).collect();
    let run = |threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| bode(&phase, &omegas, &()).unwrap())
    };
    let one = run(1);
    assert_eq!(one.points.len(), omegas.len());
    for threads in [2, 5, 16] {
        assert_eq!(run(threads), one, "{threads}");
    }
}

/// Сводка по разносу скопления: сколько точных срезов найдено, сколько лежит в
/// неразрешённых участках, потеряно ли что-нибудь. Не проверка, а замер:
/// `cargo test --release -p tay4-core --test freq statistics -- --ignored --nocapture`
#[test]
#[ignore = "замер, минута счёта"]
#[allow(clippy::disallowed_types)]
fn cluster_statistics() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;

    let mut runner = TestRunner::deterministic();
    let mut rows = vec![(0, 0, 0, 0, 0.0_f64, 0.0_f64); 8];
    for _ in 0..1600 {
        let c = cluster().new_tree(&mut runner).unwrap().current();
        let (range, ch) = (c.range(), c.channel());
        let (exact, _) = exact::cuts_and_peaks(c.k, &c.num, &c.den, range);
        let start = std::time::Instant::now();
        let (cuts, gaps) = cuts_and_gaps(&ch, range);
        let time = start.elapsed().as_secs_f64();
        let row = &mut rows[(-tay4_core::math::log10(c.s) - 2.0) as usize];
        row.0 += 1;
        row.1 += exact.len();
        for w in exact {
            if cuts.iter().any(|c| (c.0 - w).abs() <= 3e-14) {
                row.2 += 1;
            } else if !inside(&gaps, w) {
                row.3 += 1;
            }
        }
        let widest = gaps.iter().map(|g| (g.to - g.from) / g.from).fold(0.0, f64::max);
        (row.4, row.5) = (row.4.max(widest / c.s), row.5.max(time));
    }
    println!("разнос  каналов  срезов  найдено  потеряно  участок/разнос  худшее время, с");
    for (i, r) in rows.iter().enumerate() {
        println!(
            "1e-{:<4} {:>8} {:>7} {:>8} {:>9} {:>14.1e} {:>10.2}",
            i + 3,
            r.0,
            r.1,
            r.2,
            r.3,
            r.4,
            r.5
        );
    }
}
