//! Сверка сборки со всеми вариантами `fixtures/delphi` (пара Б): окна `input`,
//! `scheme` и сборка `cls`.
//!
//! Допуск коэффициента — ПД-1: T = 4u|x| + ρ_вх·S_p + c_n·u_w·M_k. Здесь S_p
//! берётся по грубой границе ПД-4, S_p ≤ 16·M_k, — как в
//! `tools/fixtures_check.py`. Точную S_p считает `scripts/scheme_check.py`.
#![allow(clippy::unwrap_used, clippy::panic, clippy::disallowed_methods, missing_docs)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde_json::Value as Json;
use tay4_control::{
    BlockOrder, BuildError, Channel, Letter, LetterValues, LinearModel, LoopReason, NumberText,
    Opening, Position, ProcessModel, Value, Variant,
};
use tay4_core::math::ldexp;
use tay4_core::pade::PadeOrder;
use tay4_core::poly::{Coeff, RBig};
use tay4_core::{Bounded, Dd, Poly, U, U_DD};

/// Единица округления Extended.
const U_EXT: f64 = 1.0 / 18_446_744_073_709_551_616.0;

/// Точное значение hex80: знак и порядок (2 байта), мантисса с явной единицей.
fn hex80(s: &str) -> RBig {
    let head = u16::from_str_radix(&s[..4], 16).unwrap();
    let mantissa = RBig::from(u64::from_str_radix(&s[4..], 16).unwrap());
    let shift = i32::from(head & 0x7FFF) - 16383 - 63;
    let v = mantissa * RBig::from(2).pow(shift as isize);
    if head & 0x8000 != 0 { -v } else { v }
}

struct Fixture {
    id: String,
    doc: Json,
    exact: BTreeMap<(String, String), Vec<RBig>>,
    int: BTreeMap<(String, String), i64>,
}

impl Fixture {
    fn all() -> Vec<Self> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/delphi");
        let mut paths: Vec<_> = fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).collect();
        paths.sort();
        paths.iter().map(|p| Self::load(&fs::read_to_string(p).unwrap())).collect()
    }

    fn load(text: &str) -> Self {
        let doc: Json = serde_json::from_str(text).unwrap();
        let (mut exact, mut int) = (BTreeMap::new(), BTreeMap::new());
        for row in doc["values"].as_array().unwrap() {
            let name = |k: &str| row[k].as_str().unwrap().to_owned();
            if !["input", "scheme", "cls"].contains(&row["window"].as_str().unwrap()) {
                continue;
            }
            let key = (name("window"), name("quantity"));
            if let Some(hex) = row["hex80"].as_array() {
                exact.insert(key, hex.iter().map(|h| hex80(h.as_str().unwrap())).collect());
            } else if let Some(i) = row["int"][0].as_i64() {
                int.insert(key, i);
            }
        }
        Self { id: doc["id"].as_str().unwrap().to_owned(), doc, exact, int }
    }

    fn int(&self, window: &str, quantity: &str) -> i64 {
        self.int[&(window.to_owned(), quantity.to_owned())]
    }

    fn number(&self, window: &str, quantity: &str) -> &RBig {
        &self.exact[&(window.to_owned(), quantity.to_owned())][0]
    }

    fn message(&self, window: &str) -> Option<&str> {
        let mut m = self.doc["messages"].as_array().unwrap().iter();
        m.find(|m| m["window"] == window && m["name"] == "msg").map(|m| m["text"].as_str().unwrap())
    }

    /// Вариант; буквы C и D линейных звеньев при `cd` заменены числами: так их
    /// видят линейные окна выгрузки (пометка «М-B-014, ОВ-А-8»).
    fn variant(&self, cd: bool) -> Variant {
        let input = &self.doc["input"];
        let mut v = Variant::default();
        v.set_param(Position::R, 1, 0, Value::parse("1").unwrap()).unwrap();
        for (name, e) in input["elements"].as_object().unwrap() {
            let p = Position::from_letter(name.chars().next().unwrap()).unwrap();
            let kind = u8::try_from(e["type"].as_u64().unwrap()).unwrap();
            v.select(p, kind).unwrap();
            v.set_param(p, kind, 0, Value::default()).unwrap();
            for (i, t) in e["params"].as_array().unwrap().iter().enumerate() {
                let t = t.as_str().unwrap();
                let t = if cd && p.is_link() && matches!(t, "C" | "D") {
                    input["letters"][t].as_str().unwrap()
                } else {
                    t
                };
                v.set_param(p, kind, i, Value::parse(t).unwrap()).unwrap();
            }
            if let Some(formula) = e["formula"].as_str() {
                v.set_formula(p, formula).unwrap();
            }
        }
        for (k, t) in input["letters"].as_object().unwrap() {
            let value = NumberText::parse(t.as_str().unwrap()).unwrap();
            v.letters.set(Letter::from_text(k).unwrap(), value);
        }
        v.set_order(Some(if input["order"] == "N" { BlockOrder::NR } else { BlockOrder::RN }));
        v
    }
}

fn f(x: &RBig) -> f64 {
    x.to_f64().value()
}

fn exact(x: Dd) -> RBig {
    RBig::try_from(x.hi()).unwrap() + RBig::try_from(x.lo()).unwrap()
}

/// Счётчик сверенных значений и худшее отношение ошибки к допуску.
#[derive(Default)]
struct Tally {
    checked: usize,
    worst: f64,
}

impl Tally {
    fn add(&mut self, got: &RBig, want: &RBig, tolerance: f64, what: &str) {
        let error = f(&(got - want)).abs();
        assert!(error <= tolerance, "{what}: {error:e} > {tolerance:e}");
        self.checked += 1;
        self.worst = self.worst.max(if tolerance > 0.0 { error / tolerance } else { 0.0 });
    }

    fn poly(&mut self, got: &Bounded, want: &[RBig], order: usize, what: &str) {
        assert_eq!((got.degree(), want.len()), (order, order + 1), "{what}");
        let cn = 8.0 * (order as f64 + 1.0);
        for (k, (x, want)) in got.poly().coeffs().iter().zip(want).enumerate() {
            let m = got.majorant()[k];
            let t = 4.0 * U * x.to_f64().abs() + (16.0 * (U + U_EXT) + cn * (U_DD + U_EXT)) * m;
            self.add(&exact(*x), want, t, &format!("{what}[{k}]"));
        }
    }

    /// Число, которое Delphi и ТАУ-4 получили из одного десятичного текста.
    fn text(&mut self, got: f64, want: &RBig, what: &str) {
        self.add(&RBig::try_from(got).unwrap(), want, (U + U_EXT) * got.abs(), what);
    }

    fn same<T: PartialEq + core::fmt::Debug>(&mut self, got: T, want: T, what: &str) {
        assert_eq!(got, want, "{what}");
        self.checked += 1;
    }
}

fn bad(e: &BuildError) -> bool {
    matches!(e, BuildError::BadElements(p) if p.iter().map(|x| x.position).eq([Position::W]))
}

/// Сообщение Delphi ↔ отказ ТАУ-4.
fn same_refusal(message: &str, e: &BuildError) -> bool {
    match message {
        "Неверно задан элемент системы W" => bad(e),
        "Уберите запаздывание из R" => matches!(e, BuildError::DelayInR(_)),
        "Недопустимое сочетание коэффициентов R и G" => {
            e.message() == "MSG-011"
        }
        _ => false,
    }
}

#[test]
fn input_flags() {
    let mut tally = Tally::default();
    for x in Fixture::all() {
        let v = x.variant(false);
        let u = v.letter_use();
        let id = &x.id;
        tally.same(i64::from(u.ab), x.int("input", "LetAB"), id);
        tally.same(i64::from(u.ab_links), x.int("input", "LetABwrhg"), id);
        tally.same(i64::from(u.cd), x.int("input", "LetCD"), id);
        tally.same(i64::from(v.is_nonlinear()), x.int("input", "NL"), id);
        for l in Letter::ALL {
            let value = v.letters.get(l).number();
            tally.text(value.value(), x.number("input", l.text()), id);
        }
    }
    assert_eq!(tally.checked, 354 * 8);
}

#[test]
fn scheme_window() {
    let mut tally = Tally::default();
    let (mut refused, mut quirks) = (0, 0);
    for x in Fixture::all() {
        let id = x.id.as_str();
        let pade = u32::try_from(x.doc["input"]["pade"].as_u64().unwrap()).unwrap();
        let pade = PadeOrder::try_from(pade).unwrap();
        let build = |cd: bool| {
            let v = x.variant(cd);
            LinearModel::build(&v, &LetterValues::from(&v.letters), pade)
        };
        // R288: 1 + K = 0. Delphi вне процесса отказа не выдаёт (`b_scheme.md`, раздел 6)
        if id == "R288" {
            assert_eq!(x.int("scheme", "err"), 0);
            assert_eq!(f(x.number("scheme", "P1584")), 0.0);
            assert_eq!(build(false), Err(BuildError::DirectLoop(LoopReason::DegenerateLoop)));
            refused += 1;
            continue;
        }
        if let Some(message) = x.message("scheme") {
            let e = build(false).unwrap_err();
            assert!(same_refusal(message, &e), "{id}: {message} ≠ {e:?}");
            refused += 1;
            continue;
        }
        let m = build(true).unwrap();
        if matches!(id, "X031" | "X032") {
            // Без подстановки C и D — другая система: это и есть причуда
            assert_ne!(build(false).unwrap(), m, "{id}");
            quirks += 1;
        } else {
            assert_eq!(build(false).unwrap(), m, "{id}");
        }
        let order = usize::try_from(x.int("scheme", "order")).unwrap();
        tally.same(m.order(), order, id);
        let opening = if x.doc["input"]["openpt"] == 2 { Opening::X } else { Opening::H };
        let (num, den) = m.channel(Channel::Open(opening)).unwrap();
        let [.., pf] = m.parts();
        for (p, name) in
            [(&num, "P13DC"), (&den, "P14B0"), (m.characteristic(), "P1584"), (pf, "P1658")]
        {
            let want = &x.exact[&("scheme".to_owned(), name.to_owned())];
            tally.poly(p, want, order, &format!("{id} {name}"));
        }
        for (tf, name) in m.links().iter().zip(["TauW", "", "TauH", "TauG"]) {
            if !name.is_empty() {
                tally.text(tf.delay(), x.number("scheme", name), &format!("{id} {name}"));
            }
        }
        let k = m.loop_gain();
        let t = (4.0 * U + 16.0 * (U + U_EXT) + 4.0 * (U_DD + U_EXT)) * k.to_f64().abs();
        tally.add(&exact(k), x.number("scheme", "KRG"), t, &format!("{id} KRG"));
    }
    println!("scheme: {} значений, худшее отношение к допуску {:.3}", tally.checked, tally.worst);
    assert_eq!((refused, quirks), (3, 2));
    // 354 варианта без трёх отказов; R288 исключён вместе с многочленами
    assert_eq!(tally.checked, 351 * 5 + POLY_VALUES);
}

/// Коэффициентов четырёх многочленов у 351 варианта.
const POLY_VALUES: usize = 4 * 1788;

#[test]
fn process_assembly() {
    let mut tally = Tally::default();
    for x in Fixture::all() {
        let id = x.id.as_str();
        let v = x.variant(false);
        let built = ProcessModel::build(&v, &LetterValues::from(&v.letters), BlockOrder::RN);
        if let Some(message) = x.message("cls").filter(|_| x.int("cls", "err") != 0) {
            let e = built.unwrap_err();
            assert!(same_refusal(message, &e), "{id}: {message} ≠ {e:?}");
            continue;
        }
        let m = built.unwrap_or_else(|e| panic!("{id}: {e:?}"));
        tally.same(m.order() as i64, x.int("cls", "order"), id);
        for (tf, name) in m.links().iter().zip(["TauW", "", "TauH", "TauG"]) {
            if !name.is_empty() {
                tally.text(tf.delay(), x.number("cls", name), id);
            }
        }
        let n = m.nonlinearity();
        tally.same(i64::from(n.is_relay()), x.int("cls", "NLok"), id);
        if n.has_memory() {
            let output = n.initial_memory().output;
            tally.text(output, x.number("cls", "NLpar"), &format!("{id} NLpar"));
        }
        let order = if x.doc["input"]["order"] == "N" { BlockOrder::NR } else { BlockOrder::RN };
        assert_eq!(m.block_order(), order);
    }
    assert!(tally.checked > 351 * 5, "{}", tally.checked);
}

#[test]
fn hex80_reader() {
    assert_eq!(hex80("3FFF8000000000000000"), RBig::from(1));
    assert_eq!(hex80("C000C000000000000000"), RBig::from(-3));
    assert_eq!(hex80("00000000000000000000"), RBig::ZERO);
    assert!(Coeff::is_zero(&hex80("00000000000000000000")));
    assert_eq!(f(&hex80("3FFEFFFFFFFFFFFFFFFF")), 1.0);
    assert_eq!(ldexp(1.0, -64), U_EXT);
    assert_eq!(Poly::from_f64(&[1.0]).unwrap().degree(), 0);
}
