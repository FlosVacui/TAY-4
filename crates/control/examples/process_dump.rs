//! Процесс для сверки: сигналы в узлах, события, интегралы — биты f64. Вход —
//! файл со списком случаев, читает вывод `crates/control/scripts/process_check.py`.
//!
//!     cargo run --release --example process_dump -- cases.json
#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::disallowed_methods)]

#[path = "support/case.rs"]
mod case;

use case::{exact, variant};
use serde_json::{Value as Json, json};
use tay4_control::process::{Grid, Pole, ProcessError};
use tay4_control::{LetterValues, Mode, Process, ProcessModel, Quantity, Settings};
use tay4_core::Complex;
use tay4_core::ode::{Options, Trajectory};

fn bits(x: f64) -> String {
    format!("{:016x}", x.to_bits())
}

fn run(case: &Json) -> Result<Json, ProcessError> {
    let v = variant(&case["variant"]);
    let letters = LetterValues::from(&v.letters);
    let mut model = ProcessModel::build(&v, &letters, tay4_control::BlockOrder::RN)?;
    if case["unit"] == true {
        model = model.with_unit_step();
    }
    let text = |k: &str| exact(case[k].as_str().unwrap());
    let n = usize::try_from(case["n"].as_u64().unwrap()).unwrap();
    let grid = Grid::new(&text("from"), &text("to"), n)?;
    let numbers = |k: &str| {
        case[k].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap()).collect::<Vec<_>>())
    };
    let mut outputs = Quantity::SIGNALS.to_vec();
    outputs.push(Quantity::Rate);
    let settings = Settings {
        mode: if case["mode"] == "compat" { Mode::Compat11 } else { Mode::Main },
        outputs,
        integrals: case["integrals"] == true,
        start: numbers("start"),
        verify: case["verify"] == true,
        poles: numbers("poles")
            .map(|p| p.chunks(2).map(|z| Pole::from(Complex::new(z[0], z[1]))).collect::<Vec<_>>()),
        options: Options {
            rtol: case["rtol"].as_f64().unwrap_or(1e-9),
            atol: case["atol"].as_f64().unwrap_or(1e-12),
            ..Options::default()
        },
        ..Settings::default()
    };
    let mut process = Process::new(&model, &grid, &settings)?;
    let mut out = Trajectory::new();
    let end = process.run(&(), &mut out);
    let every = case["every"].as_u64().unwrap_or(1) as usize;
    let row = |v: &[f64]| v.iter().map(|&x| bits(x)).collect::<Vec<_>>();
    let rows: Vec<_> = (0..out.times().len())
        .filter(|k| k % every == 0 || k + 1 == out.times().len())
        .map(|k| json!([k, bits(out.times()[k]), row(out.row(k).unwrap())]))
        .collect();
    let events: Vec<_> = out
        .events
        .iter()
        .map(|e| {
            json!([bits(e.t), format!("{:?}", e.kind), e.counted, row(&e.left), row(&e.right)])
        })
        .collect();
    let i = process.integrals().ok().flatten();
    Ok(json!({
        "rows": rows,
        "events": if case["events"] == true { json!(events) } else { json!(events.len()) },
        "integrals": i.map(|(a, b)| [bits(a), bits(b)]),
        "end": end.err().map(|e| format!("{e:?}")),
        "message": Json::Null,
        "stats": process.stats().map(|s| [s.accepted, s.rejected]),
        "sensitive": process.sensitivity().map(|s| json!([s.from, s.error])),
        "rounding": process.rounding_error(),
        "check": format!("{:?}", process.step_check()),
    }))
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let doc: Json = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for case in doc.as_array().unwrap() {
        let mut row = run(case).unwrap_or_else(
            |e| json!({"rows": [], "events": 0, "end": format!("{e:?}"), "message": e.message()}),
        );
        row["id"] = case["id"].clone();
        println!("{row}");
    }
}
