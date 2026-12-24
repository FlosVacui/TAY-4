//! Поиск минимума для сверки: варианты и итог — биты f64. Вход — файл со списком
//! случаев, читает вывод `crates/control/scripts/minimum_check.py`.
//!
//!     cargo run --release --example minimum_dump -- cases.json
#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::disallowed_methods)]

#[path = "support/case.rs"]
mod case;

use std::sync::Mutex;

use serde_json::{Value as Json, json};
use tay4_control::minimum::{Limits, Range, Request, Search, Variant, Watch, table};
use tay4_control::{BlockOrder, CalcParams, Mode, NumberText};
use tay4_core::pade::PadeOrder;

fn bits(x: f64) -> String {
    format!("{:016x}", x.to_bits())
}

#[derive(Default)]
struct All(Mutex<Vec<Variant>>);

impl Watch for All {
    fn variant(&self, variant: Variant, _: u64) {
        self.0.lock().unwrap().push(variant);
    }
}

fn run(doc: &Json) -> Json {
    let text = |t: &Json| NumberText::parse(t.as_str().unwrap_or("")).unwrap();
    let range = |k: &str| {
        let g = &doc["grid"][k];
        Range { from: text(&g[0]), to: text(&g[1]), step: text(&g[2]) }
    };
    let mut params = CalcParams::default();
    if doc["mode"] == "compat" {
        params.set_mode(Mode::Compat11);
    }
    let pade = doc["variant"]["pade"].as_u64().unwrap_or(4) as u32;
    assert!(params.set_pade(PadeOrder::try_from(pade).unwrap()));
    assert!(params.set_step(doc["step"].as_str().unwrap_or("0.01")));
    let (a, b) = (range("A"), range("B"));
    let request = Request {
        variant: &case::variant(&doc["variant"]),
        params: &params,
        order: BlockOrder::RN,
        a: &a,
        b: &b,
        settling: &text(&doc["treg"]),
        curves: doc["curves"] == true,
        limits: Limits::default(),
    };
    let mut search = match Search::new(&request) {
        Ok(s) => s,
        Err(e) => return json!({"refusal": format!("{e:?}")}),
    };
    let all = All::default();
    search.run(&(), &all);
    let report = search.report();
    let mut all = all.0.into_inner().unwrap();
    all.sort_by_key(|v| v.number);
    let row = |v: &[f64]| v.iter().map(|&x| bits(x)).collect::<Vec<_>>();
    let variants: Vec<_> = all
        .iter()
        .map(|v| {
            json!({
                "i": v.index, "letters": row(&v.letters),
                "scores": v.outcome.ok().map(|s| row(&s.values)),
                "errors": v.outcome.ok().map(|s| row(&s.errors)),
                "T": v.outcome.ok().map(|s| bits(s.horizon)),
                "skip": v.outcome.err().map(|e| format!("{e:?}")),
                "curve": v.curve.as_ref().map(|c| [row(&c.t), row(&c.columns[0])]),
            })
        })
        .collect();
    let best: Vec<_> = report
        .best
        .iter()
        .map(|b| {
            b.map(|b| {
                json!({"m": b.number, "i": b.index, "scores": row(&b.scores.values),
                       "letters": row(&b.letters), "close": b.rival.map(|r| r.close)})
            })
        })
        .collect();
    json!({
        "last": report.last_index, "count": report.count, "criteria": report.criteria,
        "best": best, "variants": variants, "slowest": report.slowest.map(|s| s.number), "message": report.message(),
        "failure": report.failure.as_ref().map(|(m, e)| json!([m, e.to_string()])),
        "rows": table::rows(&report),
    })
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let doc: Json = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for case in doc.as_array().unwrap() {
        let mut row = run(case);
        row["id"] = case["id"].clone();
        println!("{row}");
    }
}
