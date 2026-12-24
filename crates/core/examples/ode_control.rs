//! Траектории `core::ode` для сверки с оракулом (`scripts/ode_check.py`).
//!
//! Печатает JSON: системы, моменты переключений, узлы выдачи. Числа — биты f64
//! в шестнадцатеричной записи.
#![allow(clippy::unwrap_used, clippy::print_stdout)]

#[path = "support/ode_systems.rs"]
mod systems;

use serde_json::{Value, json};
use systems::{Feedback, Plant, RelayLaw, RelayLoop, grid};
use tay4_core::math::ldexp;
use tay4_core::ode::{Dopri5, Kind, Options, System, Trajectory, WithIntegrals};

fn hex(x: f64) -> Value {
    json!(format!("{:016x}", x.to_bits()))
}

fn list(v: impl IntoIterator<Item = f64>) -> Value {
    Value::Array(v.into_iter().map(hex).collect())
}

fn solve<S: System>(system: S, y: &[f64], mode: S::Mode, nodes: &[f64]) -> (Dopri5<S>, Trajectory) {
    let mut out = Trajectory::new();
    let mut s = Dopri5::new(system, 0.0, y, mode, Options::default()).unwrap();
    s.run(nodes, &(), &mut out).unwrap();
    (s, out)
}

/// Произведение многочленов (по убыванию степеней).
fn product(factors: &[&[f64]]) -> Vec<f64> {
    factors.iter().fold(vec![1.0], |acc, f| {
        let mut out = vec![0.0; acc.len() + f.len() - 1];
        for (i, a) in acc.iter().enumerate() {
            for (j, b) in f.iter().enumerate() {
                out[i + j] += a * b;
            }
        }
        out
    })
}

fn stats<S: System>(s: &Dopri5<S>) -> Value {
    let k = s.stats();
    json!([k.accepted, k.rejected, k.shortened])
}

/// W с единичной обратной связью, f = 1: системы примера 10 `tolerances.md` и
/// случайные.
fn linear() -> Vec<Value> {
    let lags = product(&[&[1.17, 1.0], &[0.73, 1.0], &[0.37, 1.0]]);
    let critical = 10.184_895_116_401_966;
    let osc = |z: f64, w: f64| (vec![w * w], vec![1.0, 2.0 * z * w, 0.0]);
    let mut cases: Vec<(String, Vec<f64>, Vec<f64>, f64)> = [0.1, 0.2, 0.3, 0.4]
        .into_iter()
        .map(|k| (format!("UC-05, K/Kкр = {k}"), vec![k * critical], lags.clone(), 40.0))
        .collect();
    cases.push(("UC-06".into(), vec![0.92058], product(&[&lags, &[1.0, 0.0]]), 40.0));
    for (z, w, t) in [
        (0.3, 1.0, 20.0),
        (0.05, 1.0, 40.0),
        (0.01, 1.0, 50.0),
        (0.002, 2.0, 50.0),
        (0.01, 5.0, 50.0),
    ] {
        let (n, d) = osc(z, w);
        cases.push((format!("ζ = {z}, ω = {w}"), n, d, t));
    }
    cases.push(("1000/p".into(), vec![1000.0], vec![1.0, 0.0], 3.0));
    let mut out = vec![];
    for (name, num, den, t) in cases {
        for n in [20, 200, 2000] {
            let plant = Plant::new(&num, &den);
            let y = vec![0.0; plant.order()];
            let (s, tr) = solve(Feedback::new(plant, 0.0), &y, (), &grid(0.0, t, n));
            out.push(json!({"name": name, "num": list(num.clone()), "den": list(den.clone()),
                "t": list(tr.times().iter().copied()), "y": list(tr.column(0)),
                "w": list(tr.column(1)), "stats": stats(&s)}));
        }
    }
    out
}

fn integrals() -> Vec<Value> {
    let cases: [(&[f64], &[f64], f64); 7] = [
        (&[1.0], &[1.0, 0.0], 3.0),
        (&[1.0], &[1.0, 1.0, 0.0], 6.0),
        (&[1.0], &[1.0, 2.0, 0.0], 3.0),
        (&[1.0], &[0.5, 1.5, 1.0, 0.0], 12.5),
        (&[1.0], &[1.0, 3.0, 3.0, 1.0], 6.0),
        (&[4.0], &[1.0, 0.4, 0.0], 15.0),
        (&[3.0, 2.0], &[1.0, 0.7, 5.0, 0.0], 20.0),
    ];
    let mut out = vec![];
    for (num, den, t) in cases {
        for n in [20, 2000] {
            let plant = Plant::new(num, den);
            let y = WithIntegrals::<Feedback>::initial(&vec![0.0; plant.order()]);
            let system = WithIntegrals::new(Feedback::new(plant, 0.0));
            let (s, tr) = solve(system, &y, (), &grid(0.0, t, n));
            let (i1, i2) = WithIntegrals::<Feedback>::integrals(s.state()).unwrap();
            let top = tr.column(0).fold(0.0, |a: f64, y| a.max(y.abs()));
            let e = tr.column(0).fold(1.0, |a: f64, y| a.max((1.0 - y).abs()));
            out.push(json!({"num": list(num.to_vec()), "den": list(den.to_vec()), "T": hex(t),
                "n": n, "I1": hex(i1), "I2": hex(i2), "top": hex(top), "e": hex(e),
                "stats": stats(&s)}));
        }
    }
    out
}

/// Случай с реле: имя, звено, закон, f и скачки f, задержки W и H, окно, начало.
struct Case {
    name: &'static str,
    num: Vec<f64>,
    den: Vec<f64>,
    law: [f64; 3],
    f: Vec<(f64, f64)>,
    tau: [f64; 2],
    t: f64,
    s0: i8,
}

fn relays() -> Vec<Value> {
    let q = |k: i32| ldexp(1.0, k);
    let case = |name, num: &[f64], den: Vec<f64>, law, f: &[(f64, f64)], tau, t, s0| Case {
        name,
        num: num.to_vec(),
        den,
        law,
        f: f.to_vec(),
        tau,
        t,
        s0,
    };
    let second = product(&[&[1.0, 0.0], &[1.0, 1.0]]);
    let uc07 = product(&[&[2.2, 1.0], &[1.5, 1.0], &[2.15, 1.0]]);
    let es1 = product(&[
        &[1.0, 1.0],
        &[0.5, 1.0],
        &[0.25, 1.0],
        &[0.125, 1.0],
        &[2.0, 1.0],
        &[0.75, 1.0],
    ]);
    let cases = [
        case(
            "пример 4",
            &[1.0],
            second.clone(),
            [0.2001, -0.2001, 1.0],
            &[(0.0, 0.0)],
            [0.0; 2],
            50.0,
            1,
        ),
        case(
            "гистерезис и τ_W",
            &[2.0],
            vec![1.5, 1.0],
            [0.25, -0.25, 1.0],
            &[(0.0, 1.0), (0.5, 0.0)],
            [0.4, 0.0],
            50.0,
            0,
        ),
        case(
            "зона, τ_W",
            &[1.0],
            second.clone(),
            [0.3, 0.1, 1.0],
            &[(0.0, 1.0)],
            [0.35, 0.0],
            50.0,
            0,
        ),
        case(
            "зона, τ_W и τ_H",
            &[1.0],
            second,
            [0.3, 0.1, 1.0],
            &[(0.0, 1.0), (7.3, -0.5)],
            [q(-3), 0.21],
            40.0,
            0,
        ),
        case(
            "UC-07, τ = 2,15",
            &[15.0],
            uc07,
            [1.8001, 1.7999, 2.1],
            &[(0.0, 9.0), (10.0, 0.0)],
            [0.0; 2],
            50.0,
            0,
        ),
        case(
            "ЭС-1, точная задержка",
            &[2.0],
            es1,
            [0.1001, 0.0499, 1.0],
            &[(0.0, 1.0)],
            [0.5, 0.0],
            50.0,
            0,
        ),
        case(
            "колебательное, τ_H",
            &[1.0, 1.0],
            vec![1.0, 0.3, 4.0],
            [0.2, 0.15, 3.0],
            &[(0.0, 0.7)],
            [0.0, 0.3],
            30.0,
            0,
        ),
    ];
    let mut out = vec![];
    for c in cases {
        for n in [100, 1000] {
            let law = RelayLaw { on: c.law[0], off: c.law[1], b: c.law[2] };
            let mut system =
                RelayLoop::new(Plant::new(&c.num, &c.den), law, c.f[0].1, c.tau[0], c.tau[1]);
            for &(t, v) in &c.f[1..] {
                system = system.with_jump(t, v);
            }
            let y = vec![0.0; system.dim()];
            let (s, tr) = solve(system, &y, (c.s0, 0), &grid(0.0, c.t, n));
            let jumps: Vec<Value> = tr
                .events
                .iter()
                .filter(|e| e.left[3] != e.right[3] || matches!(e.kind, Kind::Cross(_)))
                .map(|e| json!([hex(e.t), hex(e.right[3]), matches!(e.kind, Kind::Cross(_))]))
                .collect();
            out.push(json!({"name": c.name, "n": n, "num": list(c.num.clone()),
                "den": list(c.den.clone()), "law": list(c.law), "s0": c.s0,
                "f": c.f.iter().map(|p| json!([hex(p.0), hex(p.1)])).collect::<Vec<_>>(),
                "tau": list(c.tau), "T": hex(c.t), "switches": jumps,
                "t": list(tr.times().iter().copied()), "y": list(tr.column(0)),
                "w": list(tr.column(1)), "stats": stats(&s)}));
        }
    }
    out
}

fn main() {
    println!("{}", json!({"linear": linear(), "integrals": integrals(), "relay": relays()}));
}
