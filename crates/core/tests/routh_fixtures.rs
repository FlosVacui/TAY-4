//! Раус и сетка против `fixtures/delphi` и `fixtures/core` (пара Б).
//!
//! Правила — `docs/testing/tolerances.md`, ПД-27, ПД-28, ПД-30 и раздел 6
//! `d_routh.md`: клетка Delphi сверяется с точным счётом по битам Extended,
//! клетка ядра — по своим f64. Определители против Delphi с допуском ПД-1
//! проверяет `crates/core/scripts/routh_check.py`.
// Чтение фикстур — в тесте, не в ядре.
#![allow(clippy::unwrap_used, clippy::panic, clippy::disallowed_methods, missing_docs)]

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use tay4_core::grid::{Grid, GridNumber, ROUTH_LAST};
use tay4_core::poly::RBig;
use tay4_core::roots::axis_groups;
use tay4_core::routh::{
    AxisProximity, Cell, RootCount, RootGroup, axis_proximity, routh, routh_exact,
};
use tay4_core::{Bounded, Complex, Error, Poly, U};

/// Единица округления Extended.
const U_EXT: f64 = 1.0 / 18_446_744_073_709_551_616.0;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn read(path: PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Точное значение hex80: знак и порядок (2 байта), мантисса с явной единицей.
fn hex80(s: &str) -> RBig {
    let head = u16::from_str_radix(&s[..4], 16).unwrap();
    let mantissa = RBig::from(u64::from_str_radix(&s[4..], 16).unwrap());
    let v = mantissa * RBig::from(2).pow(isize::from((head & 0x7FFF).cast_signed()) - 16383 - 63);
    if head & 0x8000 != 0 { -v } else { v }
}

/// Величины одного окна: имя → аргумент → точное число или целое.
struct Window<'a> {
    reals: HashMap<(&'a str, &'a str), RBig>,
    ints: HashMap<(&'a str, &'a str), i64>,
}

fn window<'a>(doc: &'a Value, name: &str) -> Window<'a> {
    let mut w = Window { reals: HashMap::new(), ints: HashMap::new() };
    for row in doc["values"].as_array().unwrap().iter().filter(|r| r["window"] == name) {
        let quantity = row["quantity"].as_str().unwrap();
        for (i, arg) in row["args"].as_array().unwrap().iter().enumerate() {
            let key = (quantity, arg.as_str().unwrap());
            if let Some(x) = row["hex80"][i].as_str() {
                w.reals.insert(key, hex80(x));
            } else {
                w.ints.insert(key, row["int"][i].as_i64().unwrap());
            }
        }
    }
    w
}

/// Итоги сверки: сколько клеток и сколько из них с оговоркой.
#[derive(Debug, Default, PartialEq)]
struct Tally {
    cells: usize,
    /// Прочерк 1.1 при известном ответе (Q-003).
    dashes: usize,
    /// Разные ответы ядра и Delphi из-за разных битов входа.
    other_input: usize,
    /// Старший коэффициент D — ноль (раздел 6, «D₀ = 0»).
    zero_lead: usize,
    /// Корни на оси.
    on_axis: usize,
    /// Понадобился точный пересчёт.
    rechecked: usize,
}

fn exact_count(p: &Poly<RBig>) -> RootCount {
    match routh_exact(p, &()) {
        Ok(r) => r,
        Err(Error::ZeroPolynomial) => RootCount { right: 0, axis: 0 },
        Err(e) => panic!("{e}"),
    }
}

/// Одна клетка: биты Extended, ответы Delphi — V2, «на оси», 1.1.
fn check(tally: &mut Tally, at: &str, bits: Vec<RBig>, v2: Option<(i64, i64)>, v1: i64) {
    let zero_lead = bits[0] == RBig::ZERO;
    let p = Poly::new(bits).unwrap();
    let truth = exact_count(&p);
    if let Some((count, zero)) = v2 {
        assert_eq!((count, zero != 0), (truth.right as i64, truth.axis > 0), "{at}: V2");
    }
    if v1 == -1 {
        tally.dashes += 1;
    } else if !zero_lead {
        assert_eq!(v1, truth.right as i64, "{at}: 1.1");
    }
    // Ядро: Extended точно помещается в double-double, до f64 округляет Раус.
    let d = p.to_dd().unwrap();
    let mine = exact_count(&d.to_f64().to_dd().to_exact());
    let r = routh(&Bounded::from(d), &()).unwrap();
    assert_eq!(r.count, mine, "{at}: ядро");
    tally.cells += 1;
    tally.other_input += usize::from(mine != truth);
    tally.zero_lead += usize::from(zero_lead);
    tally.on_axis += usize::from(mine.axis > 0);
    tally.rechecked += usize::from(r.recheck.is_some());
}

fn delphi() -> Vec<Value> {
    let mut files: Vec<_> =
        fs::read_dir(fixtures().join("delphi")).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    files.into_iter().map(read).collect()
}

fn coefficients(w: &Window<'_>, order: i64, name: impl Fn(i64) -> String) -> Vec<RBig> {
    (0..=order).map(|k| w.reals[&("P1584", name(k).as_str())].clone()).collect()
}

#[test]
fn routh_and_grid_windows_match_delphi() {
    let variants = read(fixtures().join("variants.json"));
    let variants: HashMap<&str, &Value> = variants["variants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["id"].as_str().unwrap(), v))
        .collect();
    let (mut single, mut table, mut nodes) = (Tally::default(), Tally::default(), 0);
    for doc in delphi() {
        let id = doc["id"].as_str().unwrap();
        let (scheme, w) = (window(&doc, "scheme"), window(&doc, "routh"));
        if let Some(&count) = w.ints.get(&("count", "-")) {
            let order = scheme.ints[&("order", "-")];
            let bits = coefficients(&scheme, order, |k| k.to_string());
            let v2 = (count, w.ints[&("zero", "-")]);
            check(&mut single, id, bits, Some(v2), w.ints[&("count11", "-")]);
        }

        let w = window(&doc, "rthgrid");
        let Some(&na) = w.ints.get(&("na", "-")) else { continue };
        let nb = w.ints[&("nb", "-")];
        for (letter, last) in [("A", na), ("B", nb)] {
            let text = &variants[id]["grid"][letter];
            let Some(fields) = text.as_array().filter(|_| last > 0) else {
                assert_eq!(last, 0, "{id} {letter}");
                continue;
            };
            let n = |i: usize| fields[i].as_str().unwrap().parse::<GridNumber>().unwrap();
            let grid = Grid::by_step(&n(0), &n(1), &n(2), ROUTH_LAST);
            assert_eq!(grid.last() as i64, last, "{id} {letter}");
            let (from, step) = (n(0).to_f64().abs(), n(2).to_f64().abs());
            for k in 0..=grid.last() {
                let key = if letter == "A" { format!("{k},0") } else { format!("0,{k}") };
                let Some(theirs) = w.reals.get(&(letter, key.as_str())) else { continue };
                let x = grid.node(k).unwrap();
                // ПД-30: накопление Delphi (Q-001)
                let k = k as f64;
                let t = 4.0 * U * x.abs() + k * U_EXT * (from + k * step);
                let error = (RBig::try_from(x).unwrap() - theirs).to_f64().value().abs();
                assert!(error <= t, "{id} {letter} {k}: {error:e} > {t:e}");
                nodes += 1;
            }
        }
        for j in 0..=nb {
            for i in 0..=na {
                let key = format!("{i},{j}");
                let get = |q: &'static str| w.ints.get(&(q, key.as_str())).copied();
                let Some(order) = get("order") else { continue };
                let bits = coefficients(&w, order, |k| format!("{key},{k}"));
                let v2 = (get("count").unwrap(), get("zero").unwrap());
                check(&mut table, &format!("{id} {key}"), bits, Some(v2), get("count11").unwrap());
            }
        }
    }
    // Прочерки 1.1 — 8 и 1, как в DISCREPANCIES.md, раздел 3.1 (Q-003). Случаев
    // ПД-28 и различий из-за битов входа в наборе нет.
    let want =
        Tally { cells: 352, dashes: 8, other_input: 0, zero_lead: 1, on_axis: 4, rechecked: 4 };
    assert_eq!(single, want);
    let want = Tally { cells: 886, dashes: 1, on_axis: 1, ..Tally::default() };
    assert_eq!(table, want);
    assert_eq!(nodes, 608);
}

/// Десять результатов 1.1 из `golden.txt` (М-D-009, «Эталон 1.1»).
#[test]
fn golden_results_of_version_11() {
    let mut tally = Tally::default();
    let mut counts = Vec::new();
    for i in 1..=10 {
        let doc = read(fixtures().join(format!("core/core{i:02}.json")));
        let w = window(&doc, "scheme");
        let v1 = w.ints[&("routh", "-")];
        let bits = coefficients(&w, w.ints[&("order", "-")], |k| k.to_string());
        check(&mut tally, &format!("core{i:02}"), bits, None, v1);
        counts.push(v1);
    }
    assert_eq!(counts, [0, 2, 0, 2, 0, 0, 0, 0, 0, 0]);
    assert_eq!((tally.cells, tally.dashes, tally.other_input), (10, 0, 0));
}

fn bits(v: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(v.as_str().unwrap(), 16).unwrap())
}

/// Восемь отдельных входов М-D-009. Группы корней — mpmath, их пишет
/// `routh_check.py --groups`; r здесь — округление центра до f64.
#[test]
fn m_d_009_stars_of_the_named_inputs() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/axis_groups.json");
    let mut cells = Vec::new();
    for row in read(path).as_array().unwrap() {
        let name = row["name"].as_str().unwrap();
        let number = |key: &str| row[key].as_u64().unwrap() as usize;
        let list = |key: &str| row[key].as_array().unwrap().iter().map(bits).collect::<Vec<_>>();
        let d = Poly::new(list("d")).unwrap().to_dd();
        let d = Bounded::new(d, Poly::new(list("majorant")).unwrap()).unwrap();
        let r = routh(&d, &()).unwrap();
        assert_eq!(r.count, RootCount { right: number("right"), axis: number("axis") }, "{name}");

        let group = |g: &Value| RootGroup {
            center: Complex::new(bits(&g[0]), bits(&g[1])),
            multiplicity: g[2].as_u64().unwrap() as usize,
            radius: bits(&g[3]),
            noise: bits(&g[4]),
        };
        let groups: Vec<_> = row["groups"].as_array().unwrap().iter().map(group).collect();
        assert_eq!(groups.iter().map(|g| g.multiplicity).sum::<usize>(), r.degree, "{name}");
        let p = axis_proximity(r.count, |level| (level == 0).then(|| groups.clone()));
        assert_eq!(p.roots, number("near"), "{name}");
        // Основание звезды — отдельно от самой звезды.
        let state = match (r.count.axis, p.roots) {
            (0, 0) => AxisProximity::Away,
            (0, _) => AxisProximity::Noise,
            _ => AxisProximity::Exact,
        };
        assert_eq!(p.state, state, "{name}");
        cells.push(Cell::Count { right: r.count.right, near_axis: p.is_near() }.to_string());

        // То же по корням самого ядра
        let own = axis_proximity(r.count, |level| axis_groups(&d, level, &()));
        assert_eq!(own, p, "{name}");
    }
    assert_eq!(cells, [" 0 ", " 0 ", " 0 ", " 0 ", " 4 ", " 3*", " 0*", " 2*"]);
}
