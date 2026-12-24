//! Показатели по корням и Kкр против `fixtures/delphi`: окна `rootq` и `god`
//! (пара Б).
//!
//! Корни берутся из самой выгрузки (окна `roots`, `god`) и округляются до f64:
//! разность с Delphi — только арифметика показателя, поэтому допуск — перенос
//! (ПД-3) от округления входа. Показатели процесса `stepq` сверяет
//! `crates/control/scripts/quality_check.py`: для них нужна модель процесса.
#![allow(clippy::unwrap_used, clippy::panic, clippy::disallowed_methods, missing_docs)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use tay4_core::U;
use tay4_core::math::exp;
use tay4_core::poly::RBig;
use tay4_core::quality::{Direction, LocusNode, Missing, RootPoint, compat, root_quality};
use tay4_core::routh::Stability;

/// Единица округления Extended.
const U_EXT: f64 = 1.0 / 18_446_744_073_709_551_616.0;
/// Порог оси в CONTROL 2 (`Quality.pas`, `EpsRe`).
const DELPHI_AXIS: f64 = 1e-10;

/// hex80, округлённое до f64.
fn hex80(s: &str) -> f64 {
    let head = u16::from_str_radix(&s[..4], 16).unwrap();
    let mantissa = RBig::from(u64::from_str_radix(&s[4..], 16).unwrap());
    let v = mantissa * RBig::from(2).pow(isize::from((head & 0x7FFF).cast_signed()) - 16383 - 63);
    let v = v.to_f64().value();
    if head & 0x8000 != 0 { -v } else { v }
}

type Window = BTreeMap<String, BTreeMap<String, f64>>;

fn window(doc: &Value, name: &str) -> Window {
    let mut w = Window::new();
    for row in doc["values"].as_array().unwrap().iter().filter(|r| r["window"] == name) {
        let column = w.entry(row["quantity"].as_str().unwrap().to_owned()).or_default();
        for (i, arg) in row["args"].as_array().unwrap().iter().enumerate() {
            let x = match row["hex80"][i].as_str() {
                Some(x) => hex80(x),
                None => row["int"][i].as_i64().unwrap() as f64,
            };
            column.insert(arg.as_str().unwrap().to_owned(), x);
        }
    }
    w
}

fn delphi() -> Vec<Value> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/delphi");
    let mut files: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    files.iter().map(|p| serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap()).collect()
}

#[test]
fn root_quality_against_delphi() {
    let (mut checked, mut near_axis, mut no_left, mut worst) = (0, 0, 0, 0.0_f64);
    for doc in delphi() {
        let id = &doc["id"];
        let (q, z) = (window(&doc, "rootq"), window(&doc, "roots"));
        let Some(valid) = q.get("valid") else { continue };
        let want = |name: &str| q[name]["-"];
        assert_eq!(valid["-"], 1.0, "{id}");
        let roots: Vec<RootPoint> =
            z["re"].iter().map(|(k, &re)| RootPoint::simple(re, z["im"][k], DELPHI_AXIS)).collect();
        checked += 1;
        // Порог Delphi подставлен вместо радиусов: правило сравнения то же.
        let mine = root_quality(&roots).unwrap();
        near_axis += usize::from(mine.counts.axis > 0);
        assert_eq!(mine.stability == Ok(Stability::Stable), want("stable") == 1.0, "{id}");
        let mut compare = |name: &str, got: f64, tolerance: f64| {
            let gap = (got - want(name)).abs();
            assert!(gap <= tolerance, "{id} {name}: {got} ≠ {}", want(name));
            worst = worst.max(if tolerance > 0.0 { gap / tolerance } else { 0.0 });
        };
        compare("eta", mine.eta.unwrap().value, 4.0 * U * want("eta").abs());
        let mu = want("mu");
        match mine.mu {
            Ok(x) => {
                compare("mu", x.value, 8.0 * U * mu);
                // ψ выдаётся и при μ < 6,28·10⁻⁴, где Delphi писал 0
                let psi = x.value > 1e-12 && core::f64::consts::TAU / x.value < 10_000.0;
                assert_eq!(psi, mine.psi.is_ok(), "{id}");
                if let Ok(psi) = mine.psi {
                    let r = core::f64::consts::TAU / mu;
                    let carried = r / mu * exp(-r) * 8.0 * U * mu;
                    // у Delphi 1 − Exp(−2π/μ): при большом μ разность теряет
                    // разряды Extended; expm1 ядра — нет
                    let lost = 8.0 * U_EXT;
                    compare("psi", psi.value, 4.0 * U * want("psi") + carried + lost);
                } else {
                    assert_eq!((want("psi"), mine.psi), (0.0, Err(Missing::NoOscillation)), "{id}");
                }
            }
            // Delphi писал 0, у ядра — причина
            Err(reason) => {
                assert_eq!((mu, want("psi"), reason), (0.0, 0.0, Missing::NoLeftRoots), "{id}");
                no_left += 1;
            }
        }
    }
    println!(
        "наборов {checked}, корни у оси {near_axis}, без левых {no_left}, наибольшее отношение {worst:.2}"
    );
    assert_eq!(checked, 351);
}

#[test]
fn critical_value_against_delphi() {
    let (mut crossed, mut none, mut worst) = (0, 0, 0.0_f64);
    let mut edges = Vec::new();
    let mut more = Vec::new();
    for doc in delphi() {
        let id = doc["id"].as_str().unwrap();
        let g = window(&doc, "god");
        if g.is_empty() {
            continue;
        }
        let nodes: Vec<LocusNode> = (0..g["A"].len())
            .map(|k| {
                let at = |name: &str, i: usize| g[name].get(&format!("{k},{i}")).copied();
                let root = |i| Some(RootPoint::simple(at("re", i)?, at("im", i)?, 1e-13));
                LocusNode { value: g["A"][&k.to_string()], roots: (1..).map_while(root).collect() }
            })
            .collect();
        let q = compat::critical(&nodes).unwrap();
        let Some(want) = g.get("Acr").map(|x| x["-"]) else {
            assert_eq!(g["nocross"]["-"], 1.0, "{id}");
            // Delphi следит только за самым правым корнем
            if q.first() != Err(Missing::NoCrossing) {
                more.push((id.to_owned(), q.clone()));
            }
            none += 1;
            continue;
        };
        // Корень в нуле при A = 0: Delphi считает |Re| = 0 правым и выдаёт
        // Kкр = 0. Это край сетки, а не пересечение.
        let c = if want == nodes[0].value {
            edges.push(id.to_owned());
            assert!(q.first().unwrap().value > want, "{id}");
            q.events[0]
        } else {
            q.first().unwrap()
        };
        let on_edge = c.direction == Direction::OnAxis;
        assert_eq!(on_edge, want == nodes[0].value, "{id}");
        let (a, b) = (&nodes[c.nodes.0], &nodes[c.nodes.1]);
        let step = b.value - a.value;
        // перенос: доля f = −re₁/(re₂ − re₁) знает оба Re с ошибкой u|re|
        let share = 4.0 * U;
        for (name, got, span) in [("Acr", c.value, step), ("wcr", c.omega, c.omega)] {
            let want = if name == "Acr" { want } else { g[name]["-"] };
            let tolerance = 4.0 * U * want.abs() + share * span;
            let gap = (got - want).abs();
            assert!(gap <= tolerance, "{id} {name}: {got} ≠ {want}, {:.2}", gap / tolerance);
            worst = worst.max(gap / tolerance);
        }
        crossed += 1;
    }
    println!(
        "пересечений {crossed}, нет {none}, наибольшее отношение {worst:.2}, край {edges:?}, ещё: {more:#?}"
    );
    assert_eq!((crossed, none), (10, 67));
    assert_eq!((edges, more.len()), (vec!["UC03B".to_owned()], 0));
}
