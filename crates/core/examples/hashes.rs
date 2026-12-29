//! Хеши результатов ядра: одинаковые биты на трёх ОС и в WASM (NFR-ACC-002).
//!
//! Печатает SHA-256 каждой группы и строку `ALL` — хеш всех хешей. Сравнивает
//! их `crates/core/scripts/compare_hashes.py`.
#![allow(clippy::unwrap_used, clippy::print_stdout)]

#[path = "support/ode_systems.rs"]
mod systems;

use sha2::{Digest, Sha256};
use systems::{Feedback, Plant, RelayLaw, RelayLoop, SampledRelay, grid};
use tay4_core::axis::compat::{AxisGrid, finish_axes, str2};
use tay4_core::axis::{nice_axis, nice_ticks};
use tay4_core::freq::{Channel, Term};
use tay4_core::grid::{Grid, GridNumber};
use tay4_core::harmonic::{self as hl, Describing, cycles, filtering};
use tay4_core::math::{self, ldexp};
use tay4_core::nonlin::{MAX_PARAMS, Nonlinearity};
use tay4_core::ode::compat::Rk4;
use tay4_core::ode::{Dopri5, Options, System, Trajectory, WithIntegrals};
use tay4_core::pade::{PadeOrder, pade_fraction, phase_error};
use tay4_core::poly::JwPoly;
use tay4_core::quality::{
    Band, Curve, Indicator, LocusNode, Model, ModelFn, RootPoint, Steady, compat, critical,
    integrals_of_record, root_quality, step_quality,
};
use tay4_core::response::RootResponse;
use tay4_core::roots::locus::{Finder, locus};
use tay4_core::roots::{self, Roots};
use tay4_core::routh::{NodePoly, RootGroup, hurwitz, partition_2d, routh, routh_table};
use tay4_core::spline::{decade_table, decade_table_single};
use tay4_core::{Bounded, Complex, ComplexDd, Dd, Error, Poly};

/// `SplitMix64`: одинаковая последовательность на всех платформах.
struct Rng(u64);

impl Rng {
    fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Равномерно в [a; b).
    fn uniform(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * ((self.bits() >> 11) as f64 / 9_007_199_254_740_992.0)
    }

    /// Случайная мантисса и знак, порядок из [−e; e].
    fn wide(&mut self, e: i32) -> f64 {
        let span = 2 * e as u64 + 1;
        let k = (self.bits() % span) as i32 - e;
        let m = self.uniform(1.0, 2.0);
        if self.bits() & 1 == 0 { ldexp(m, k) } else { -ldexp(m, k) }
    }

    fn dd(&mut self, e: i32) -> Dd {
        let hi = self.wide(e);
        Dd::from_sum(hi, hi * self.uniform(-1e-16, 1e-16))
    }
}

#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn f(&mut self, x: f64) {
        // У NaN стандарт не задаёт биты — пишется один и тот же образ.
        let bits = if x.is_nan() { f64::NAN.to_bits() } else { x.to_bits() };
        self.0.extend(bits.to_le_bytes());
    }
    fn dd(&mut self, x: Dd) {
        self.f(x.hi());
        self.f(x.lo());
    }
    fn text(&mut self, s: &str) {
        self.0.extend(s.as_bytes());
        self.0.push(0);
    }
    fn error(&mut self, e: Error) {
        self.text(e.code());
    }
    fn bounded(&mut self, b: &Bounded) {
        b.poly().coeffs().iter().for_each(|&x| self.dd(x));
        b.majorant().iter().for_each(|&x| self.f(x));
    }
}

const N: usize = 20_000;

/// Имя группы и заполнение её байтов.
type Group = (&'static str, fn(&mut Bytes));

fn elementary(o: &mut Bytes) {
    let mut r = Rng(1);
    for _ in 0..N {
        let (x, y, z) = (r.uniform(-40.0, 40.0), r.wide(300), r.uniform(-300.0, 300.0));
        for v in [
            math::sin(x),
            math::cos(x),
            math::tan(x),
            math::sin(y),
            math::exp(x),
            math::ln(y.abs()),
            math::log10(y.abs()),
            math::exp10(z),
            math::exp10(z.floor()),
            math::pow(x.abs(), z / 100.0),
            math::hypot(x, z),
        ] {
            o.f(v);
        }
    }
}

fn atan2(o: &mut Bytes) {
    let mut r = Rng(2);
    for _ in 0..N {
        o.f(math::atan2(r.uniform(-9.0, 9.0), r.uniform(-9.0, 9.0)));
        o.f(math::atan2(r.wide(1000), r.wide(1000)));
        o.f(math::atan2(f64::from_bits(r.bits()), f64::from_bits(r.bits())));
        o.f(math::atan(r.wide(60)));
    }
}

fn double_double(o: &mut Bytes) {
    let mut r = Rng(3);
    for _ in 0..N {
        let (a, b) = (r.dd(40), r.dd(40));
        for v in [a + b, a - b, a * b, a / b, a * b.hi(), a + b.hi()] {
            o.dd(v);
        }
        let (x, y) = (r.wide(1070), r.wide(1070));
        match tay4_core::dd::two_prod_scaled(x, y) {
            Ok((p, e)) => {
                o.f(p);
                o.f(e);
            }
            Err(e) => o.error(e),
        }
        let (z, w) = (ComplexDd::new(a, b), ComplexDd::new(r.dd(9), r.dd(9)));
        for v in [z * w, z / w] {
            o.dd(v.re);
            o.dd(v.im);
        }
        let q = z.to_f64() / w.to_f64();
        [q.re, q.im, q.abs(), Complex::new(q.im, q.re).arg()].into_iter().for_each(|v| o.f(v));
    }
}

/// Произведение случайных множителей (Tp + 1) и дробей Паде.
fn systems(o: &mut Bytes) {
    let mut r = Rng(4);
    for k in 0..60 {
        let mut acc = Bounded::from(&Poly::new(vec![1.0]).unwrap());
        for _ in 0..k {
            let lag = Poly::new(vec![r.uniform(-0.2, 3.0), 1.0]).unwrap();
            acc = acc.mul(&(&lag).into()).unwrap();
        }
        let delay = pade_fraction(PadeOrder::ALL[k % 5], r.uniform(0.01, 2.0)).unwrap();
        let num = acc.add(&delay.num.into()).unwrap();
        let den = acc.mul(&delay.den.into()).unwrap();
        o.bounded(&num);
        o.bounded(&den);
        let (n, d) = (JwPoly::from(num.poly()), JwPoly::from(den.poly()));
        for i in -20..=40 {
            let w = math::exp10(f64::from(i) / 10.0);
            let z = n.at(w).unwrap().div(&d.at(w).unwrap()).unwrap();
            o.dd(z.mantissa().re);
            o.dd(z.mantissa().im);
            o.f(z.exponent().into());
            o.f(z.log10_abs());
            o.f(z.arg());
        }
    }
}

fn pade(o: &mut Bytes) {
    for order in PadeOrder::ALL {
        for i in 1..=200 {
            let tau = f64::from(i) * 0.137;
            let p = pade_fraction(order, tau).unwrap();
            p.num.coeffs().iter().chain(p.den.coeffs()).for_each(|&x| o.dd(x));
            o.f(phase_error(order, tau).unwrap());
        }
    }
}

fn splines(o: &mut Bytes) {
    for q in [45, 100, 135, 200, 266, 1000] {
        decade_table(q).unwrap().iter().for_each(|&v| o.f(v));
        decade_table_single(q).unwrap().iter().for_each(|&v| o.f(v.into()));
    }
}

fn axes(o: &mut Bytes) {
    let mut r = Rng(5);
    for i in 0..N as u32 {
        let e = (i % 40).cast_signed();
        let (a, b) = (r.wide(e), r.wide(e));
        match nice_ticks(a, b, i % 13) {
            Ok(t) => {
                o.f(t.step());
                t.values().for_each(|v| o.f(v));
                t.labels().for_each(|l| o.text(&l));
            }
            Err(e) => o.error(e),
        }
        match nice_axis(a, b) {
            Ok(x) => {
                [x.org, x.step, x.min, x.max].into_iter().for_each(|v| o.f(v));
                let g = AxisGrid { org: x.org, step: x.step };
                match finish_axes(g, AxisGrid { org: b, step: 1.0 }, true) {
                    Ok((p, q)) => {
                        [p.org, p.step, p.max, q.org, q.step, q.max]
                            .into_iter()
                            .for_each(|v| o.f(v));
                    }
                    Err(e) => o.error(e),
                }
            }
            Err(e) => o.error(e),
        }
        o.text(&str2(a).unwrap());
    }
}

fn root_set(o: &mut Bytes, r: &Roots) {
    o.text(&format!("{:?}", r.status()));
    for x in r.as_slice() {
        [x.z.re, x.z.im, x.radius, x.sensitivity].into_iter().for_each(|v| o.f(v));
        o.f(x.multiplicity as f64);
        o.f(x.doubtful.into());
    }
    r.groups().iter().for_each(|g| o.f(g.center_error));
}

/// Корни обоими методами: контуры с Паде, кратные множители, случайные
/// коэффициенты; годограф с ветвями.
fn polynomial_roots(o: &mut Bytes) {
    let finders: [Finder; 2] = [roots::find, roots::compat::find];
    let poly = |c: Vec<f64>| Bounded::from(&Poly::new(c).unwrap());
    let mut r = Rng(6);
    for k in 0..400 {
        let p = match k % 4 {
            0 | 1 => {
                let mut acc = poly(vec![1.0]);
                for _ in 0..=k % 13 {
                    let f = poly(vec![r.uniform(-0.2, 3.0), 1.0]);
                    // каждый второй раз множитель кратный
                    for _ in 0..=(k % 4) * 2 {
                        acc = acc.mul(&f).unwrap();
                    }
                }
                let pade = pade_fraction(PadeOrder::ALL[k % 5], r.uniform(0.01, 2.0)).unwrap();
                acc.mul(&pade.den.into()).unwrap().add(&pade.num.into()).unwrap()
            }
            2 => poly((0..2 + k % 30).map(|_| r.uniform(-1.0, 1.0)).collect()),
            _ => poly((0..2 + k % 12).map(|_| r.wide(60)).collect()),
        };
        for find in finders {
            match find(&p, &()) {
                Ok(x) => root_set(o, &x),
                Err(e) => o.error(e),
            }
        }
    }
    let plant = poly(vec![1.0, 6.0, 11.0, 6.0, 0.0]);
    let system = |k: f64| plant.add(&poly(vec![k, 2.0 * k]));
    let values: Vec<f64> = (0..600).map(|k| f64::from(k) * 0.05).collect();
    let l = locus::<Error>(&values, system, roots::find, &()).unwrap();
    l.roots().iter().for_each(|x| root_set(o, x));
    l.branches().iter().flat_map(|b| &b.roots).for_each(|x| o.f(x.z.im));
}

fn trajectory<S: System>(o: &mut Bytes, system: S, y: &[f64], mode: S::Mode, nodes: &[f64]) {
    let mut out = Trajectory::new();
    let mut s = Dopri5::new(system, 0.0, y, mode, Options::default()).unwrap();
    if let Err(e) = s.run(nodes, &(), &mut out) {
        o.error(e);
    }
    s.state().iter().for_each(|&v| o.f(v));
    (0..4).for_each(|j| out.column(j).for_each(|v| o.f(v)));
    for e in &out.events {
        o.f(e.t);
        e.left.iter().chain(&e.right).for_each(|&v| o.f(v));
    }
}

/// Случайные релейные и линейные системы с запаздываниями, интегралы, РК4.
fn ode(o: &mut Bytes) {
    let mut r = Rng(6);
    for i in 0..60 {
        let mut u = |a, b| r.uniform(a, b);
        let plant = Plant::new(&[u(0.1, 2.0), u(0.5, 2.0)], &[1.0, u(0.2, 2.0), u(0.5, 3.0)]);
        let on = u(0.05, 0.4);
        let law = RelayLaw { on, off: on * u(-1.0, 0.95), b: u(0.5, 2.0) };
        let (w, h) = (if i % 3 == 0 { 0.0 } else { u(0.05, 0.6) }, u(-0.3, 0.3));
        let relay = RelayLoop::new(plant.clone(), law, u(-1.0, 1.0), w, h)
            .with_jump(u(0.5, 6.0), u(-1.0, 1.0));
        trajectory(o, relay.clone(), &[0.0; 2], (0, 0), &grid(0.0, 10.0, 100));
        let feedback = WithIntegrals::new(Feedback::new(plant, w));
        trajectory(o, feedback, &[0.0; 4], (), &grid(0.0, 10.0, 50));
        let mut out = Trajectory::new();
        let mut s = Rk4::new(SampledRelay(relay), 0.0, 0.02, &[0.0; 2], 0).unwrap();
        s.run(&grid(0.0, 10.0, 500), &(), &mut out).unwrap();
        out.column(0).for_each(|v| o.f(v));
    }
}

/// Раус, определители, сетка и D-разбиение.
fn stability(o: &mut Bytes) {
    let mut r = Rng(6);
    let count = |o: &mut Bytes, d: &Bounded| match routh(d, &()) {
        Ok(x) => {
            let recheck = x.recheck.map(|r| (r.row, r.cause));
            o.text(&format!("{} {} {} {recheck:?}", x.count.right, x.count.axis, x.zero_roots));
            for m in hurwitz(d, &()).unwrap().minors() {
                let (m, k) = m.parts();
                o.dd(m);
                o.f(k as f64);
            }
        }
        Err(e) => o.error(e),
    };
    for i in 0..3000 {
        let e = [3, 40, 1000][i % 3];
        let c = (0..2 + i % 9).map(|_| r.wide(e)).collect();
        count(o, &(&Poly::new(c).unwrap()).into());
    }
    for k in 1..=40 {
        let lags: Vec<_> =
            (0..k).map(|_| Poly::new(vec![r.uniform(0.05, 3.0), 1.0]).unwrap()).collect();
        let delay = pade_fraction(PadeOrder::ALL[k % 5], r.uniform(0.01, 2.0)).unwrap();
        let den = lags.iter().fold(delay.den.into(), |p: Bounded, l| p.mul(&l.into()).unwrap());
        count(o, &den.add(&delay.num.into()).unwrap());
    }

    let number = |s: &str| s.parse::<GridNumber>().unwrap();
    let node = |a: f64, b: f64| {
        let c = vec![b.into(), Dd::from_sum(b, 1.0), Dd::ONE, a.into()];
        Ok::<_, Error>(NodePoly::Poly(Poly::new(c)?.into()))
    };
    let a = Grid::by_step(&number("0.21"), &number("3"), &number("0.15"), 19);
    let b = Grid::by_count(&number("0.55"), &number("2.05"), 20).unwrap();
    let none = |_: &Bounded, _: u32| None::<Vec<RootGroup>>;
    let t = routh_table(&a, &b, node, none, &()).unwrap();
    t.a.iter().chain(&t.b).for_each(|&x| o.f(x));
    t.rows.iter().flatten().for_each(|x| o.text(&x.cell().to_string()));
    let p = partition_2d(&a, &b, node, |_| None, &()).unwrap();
    p.segments.iter().flatten().flat_map(|p| [p.0, p.1]).for_each(|x| o.f(x));
}

/// Показатели процесса, корней и Kкр.
fn quality(o: &mut Bytes) {
    fn put(o: &mut Bytes, x: Indicator) {
        match x {
            Ok(x) => o.f(x),
            Err(e) => o.text(&format!("{e:?}")),
        }
    }
    let mut r = Rng(7);
    for i in 0..400 {
        // y = k·(1 − e^(−at)·(cos ωt + b·sin ωt))
        let (k, a) = (r.uniform(-3.0, 3.0), r.uniform(0.1, 2.0));
        let (w, b) = (r.uniform(0.0, 8.0), r.uniform(-1.0, 1.0));
        let at = |t: f64| {
            let (e, x, y) = (math::exp(-a * t), math::cos(w * t), math::sin(w * t));
            Some((k * (1.0 - e * (x + b * y)), k * e * ((a - b * w) * x + (a * b + w) * y)))
        };
        let end = r.uniform(3.0, 25.0) / a;
        let t: Vec<f64> = (0..=500).map(|n| end * f64::from(n) / 500.0).collect();
        let y: Vec<f64> = t.iter().map(|&t| at(t).unwrap().0).collect();
        let c = Curve::new(&t, &y).unwrap();
        let band = if i % 2 == 0 { Band::FIVE } else { Band::TWO };
        let steps = (1..40).map(|n| end * math::pow(0.8, f64::from(40 - n))).collect();
        let model = ModelFn::new(at, steps);
        for (steady, model) in [
            (Steady::Tail, None),
            (Steady::Exact(k), None),
            (Steady::Exact(k), Some(&model as &dyn Model)),
        ] {
            let q = step_quality(&c, steady, band, model);
            for x in [q.y_inf, q.y_max, q.overshoot, q.peak_time, q.rise_time, q.settling_time] {
                put(o, x);
            }
            o.text(&format!("{:?} {:?}", q.oscillations, q.settled));
        }
        let e: Vec<f64> = y.iter().map(|y| k - y).collect();
        let (p, q) = (integrals_of_record(&t, &e).unwrap(), compat::integrals(end / 500.0, &e));
        [p.i1, p.i2, q.i1, q.i2].into_iter().for_each(|x| put(o, x));
        let roots = [
            RootPoint::simple(-a, w, 1e-3),
            RootPoint::simple(-a, -w, 1e-3),
            RootPoint { multiplicity: 2, ..RootPoint::simple(b, 0.0, 0.1) },
        ];
        let q = root_quality(&roots).unwrap();
        for x in [q.eta, q.mu, q.psi] {
            put(o, x.map(|x| x.value));
            put(o, x.map(|x| x.error));
        }
    }
    // (p² − 2sp + ω²)(p + c), s меняет знак дважды
    for _ in 0..200 {
        let (x1, x2) = (r.uniform(0.0, 5.0), r.uniform(5.0, 10.0));
        let (k, w, c) = (r.uniform(-0.02, 0.02), r.uniform(1.0, 5.0), r.uniform(0.5, 3.0));
        let s = |a: f64| k * (a - x1) * (a - x2);
        let system = |a: f64| {
            let s = s(a);
            let p = vec![1.0, c - 2.0 * s, w * w - 2.0 * s * c, w * w * c];
            Ok::<_, Error>(NodePoly::Poly((&Poly::new(p)?).into()))
        };
        let node = |i: i32| {
            let value = f64::from(i);
            let (re, im) = (s(value), (w * w - s(value) * s(value)).abs().sqrt());
            let root = |re, im| RootPoint::simple(re, im, 1e-12);
            LocusNode { value, roots: vec![root(re, im), root(re, -im), root(-c, 0.0)] }
        };
        let nodes: Vec<_> = (0..=10).map(node).collect();
        for q in [critical(&nodes, system, &()).unwrap(), compat::critical(&nodes).unwrap()] {
            for e in q.events {
                o.f(e.value);
                o.f(e.omega);
                o.text(&format!("{:?} {:?} {:?}", e.direction, e.before, e.after));
            }
            o.text(&format!("{:?}", q.unresolved));
        }
    }
}

/// Автоколебания по гармонической линеаризации: все типы N, каналы с
/// запаздыванием и без; N(a) по формулам.
fn harmonic(o: &mut Bytes) {
    let mut r = Rng(7);
    let poly = |c: Vec<f64>| Bounded::from(&Poly::new(c).unwrap());
    for i in 0..110 {
        let kind = 2 + (i % 11) as u8;
        let mut p = [0.0; MAX_PARAMS];
        let (a, d) = (r.uniform(0.05, 1.5), r.uniform(0.0, 1.0));
        p[..3].copy_from_slice(&[r.uniform(0.2, 3.0), a, a + d]);
        if kind == 12 {
            p[..6].copy_from_slice(&[-a, -1.0, 0.1, d, a + d, 2.0]);
        }
        let law = Describing::new(&Nonlinearity::new(kind, p).unwrap()).unwrap();
        (0..40).for_each(|k| {
            let n = law.at(math::exp10(f64::from(k) * 0.1 - 1.0)).unwrap_or(Complex::ZERO);
            o.f(n.re);
            o.f(n.im);
        });
        let den = (0..3).map(|_| poly(vec![r.uniform(0.05, 3.0), 1.0])).collect();
        let den = Term::new(den, Dd::ZERO).unwrap();
        let tau = if i % 3 == 0 { r.uniform(0.05, 1.0) } else { 0.0 };
        let num = Term::new(vec![poly(vec![r.uniform(1.0, 40.0)])], tau.into()).unwrap();
        let ch = Channel::new(&[num], &[den]).unwrap();
        let c = cycles(&ch, &law, 50.0, &()).unwrap();
        o.f(c.checked.0);
        o.f(c.checked.1);
        for g in &c.unresolved {
            [g.omega.0, g.omega.1, g.amplitude.0, g.amplitude.1].into_iter().for_each(|v| o.f(v));
        }
        for (k, x) in c.found.iter().enumerate() {
            for v in [x.amplitude, x.amplitude_error, x.omega, x.omega_error, x.gain.re, x.gain.im]
            {
                o.f(v);
            }
            if k < 3 {
                o.text(&format!("{:?}", hl::stability(&ch, &law, &c, k, &()).unwrap()));
                if let Some(f) = filtering(&ch, &law, x) {
                    o.f(f.distortion);
                    o.f(f.bias);
                }
            }
        }
    }
}

/// Переходная и весовая по корням вместе с границами ошибок.
fn response(o: &mut Bytes) {
    let mut r = Rng(8);
    let poly = |c: Vec<f64>| Bounded::from(&Poly::new(c).unwrap());
    for i in 0..300 {
        let mut den = poly(vec![1.0]);
        for _ in 0..=i % 9 {
            let (a, b) = (r.uniform(0.05, 5.0), r.uniform(-0.2, 3.0));
            den = den.mul(&poly(if i % 2 == 0 { vec![a, 1.0] } else { vec![a, b, 1.0] })).unwrap();
        }
        let num = poly((0..=i % 2).map(|_| r.uniform(-3.0, 3.0)).collect());
        match RootResponse::new(&num, &den, &()) {
            Ok(x) => {
                for k in 0..50 {
                    let t = f64::from(k) * 0.13;
                    for v in [x.step(t).unwrap(), x.weight(t).unwrap()] {
                        o.f(v.value);
                        o.f(v.error);
                    }
                }
            }
            Err(e) => o.text(e.code()),
        }
    }
    // кратные и почти кратные полюсы, интеграторы
    for i in 0..60 {
        let (a, b) = (r.uniform(0.2, 3.0), r.uniform(0.1, 2.0));
        let gap = if i % 3 == 0 { 0.0 } else { math::exp10(-r.uniform(2.0, 13.0)) };
        let mut den = poly(vec![1.0]);
        for k in 0..2 + i % 4 {
            let near = a * (1.0 + gap * f64::from(k));
            den = den
                .mul(&poly(if i % 2 == 0 { vec![1.0, near] } else { vec![1.0, b, near] }))
                .unwrap();
        }
        if i % 5 == 0 {
            den = den.mul(&poly(vec![1.0, 0.0, 0.0])).unwrap();
        }
        let x = RootResponse::new(&poly(vec![1.0, b]), &den, &()).unwrap();
        o.f(x.constant());
        for m in x.modes() {
            for c in m.step.iter().chain(&m.residue) {
                o.f(c.re);
                o.f(c.im);
            }
        }
        for t in [0.0, 0.01, 0.4, 2.0, 9.0] {
            for v in [x.step(t).unwrap(), x.weight(t).unwrap()] {
                o.f(v.value);
                o.f(v.error);
            }
        }
    }
}

fn hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn main() {
    let groups: &[Group] = &[
        ("math", elementary),
        ("atan2", atan2),
        ("dd", double_double),
        ("systems", systems),
        ("pade", pade),
        ("spline", splines),
        ("axis", axes),
        ("roots", polynomial_roots),
        ("routh", stability),
        ("ode", ode),
        ("quality", quality),
        ("harmonic", harmonic),
        ("response", response),
    ];
    let mut all = String::new();
    for &(name, fill) in groups {
        let mut out = Bytes::default();
        fill(&mut out);
        let h = hex(&out.0);
        println!("{name:<8} {h} {}", out.0.len());
        all.push_str(&h);
    }
    println!("{:<8} {}", "ALL", hex(all.as_bytes()));
}
