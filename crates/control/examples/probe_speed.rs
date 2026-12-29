//! Время пробной сборки и вида одного звена: хватает ли его ползунку
//! (FR-INP-023, FR-INP-024 — пересчёт не чаще раза в 100 мс).
// Время читает пример, а не ядро.
#![allow(
    clippy::unwrap_used,
    clippy::print_stdout,
    clippy::disallowed_methods,
    clippy::disallowed_types
)]

use std::hint::black_box;
use std::time::Instant;

use tay4_control::{
    BlockOrder, Channel, CharacteristicFamily, LetterValues, LinearModel, Opening, Position,
    ProcessModel, Value, Variant, link,
};
use tay4_core::pade::PadeOrder;

/// Лучшая серия и медиана из 31, мкс на вызов. На занятой машине верить лучшей.
fn median(name: &str, mut f: impl FnMut()) {
    let mut runs: Vec<f64> = (0..31)
        .map(|_| {
            let start = Instant::now();
            (0..200).for_each(|_| f());
            start.elapsed().as_secs_f64() * 1e6 / 200.0
        })
        .collect();
    runs.sort_by(f64::total_cmp);
    println!("{name:<44} {:8.2} мкс, медиана {:8.2}", runs[0], runs[15]);
}

fn formula(cells: [(Position, &str); 4]) -> Variant {
    let mut v = Variant::default();
    for (p, text) in cells {
        v.select(p, 21).unwrap();
        v.set_formula(p, text).unwrap();
    }
    v
}

fn main() {
    use Position::{G, H, R, W};
    let mut uc = Variant::default();
    for (p, kind, params) in
        [(W, 5, &["4.0740", "0.351", "0.73", "0.37"][..]), (R, 3, &["1", "1.17"])]
    {
        uc.select(p, kind).unwrap();
        for (i, t) in params.iter().enumerate() {
            uc.set_param(p, kind, i, Value::parse(t).unwrap()).unwrap();
        }
    }
    let big = formula([
        (W, "exp(-0.8p)/(0.5p+1)^9"),
        (R, "5(0.3p+1)^9/(0.05p+1)^9"),
        (H, "exp(-0.3p)/(0.2p+1)^9"),
        (G, "0.3exp(-0.1p)/(0.1p+1)^3"),
    ]);
    // Порядок 10 с Паде 4: объект типа 8 и он же формулой
    let mut ten = Variant::default();
    for (p, kind, params) in
        [(W, 8, &["1.5", "1", "0.7", "0.4", "0.3"][..]), (R, 2, &["1", "1.5", "0.2", "0.1"])]
    {
        ten.select(p, kind).unwrap();
        for (i, t) in params.iter().enumerate() {
            ten.set_param(p, kind, i, Value::parse(t).unwrap()).unwrap();
        }
    }
    let mut ten_formula = ten.clone();
    ten_formula.select(W, 21).unwrap();
    ten_formula.set_formula(W, "1.5*exp(-0.3p)/(p(p+1)(0.49p^2+0.56p+1))").unwrap();
    let letters = LetterValues::default();
    for (name, v, pade) in [
        ("порядок 7, UC-04", &uc, PadeOrder::P4),
        ("порядок 10", &ten, PadeOrder::P4),
        ("порядок 10, W формулой", &ten_formula, PadeOrder::P4),
        ("порядок 60", &big, PadeOrder::P10),
    ] {
        let value = Value::parse("0.36").unwrap();
        median(&format!("{name}: вид звена W"), || {
            black_box(link::view(v, W, &letters).unwrap());
        });
        median(&format!("{name}: копия с пробным значением"), || {
            black_box(v.preview(W, 1, value.clone()).unwrap());
        });
        median(&format!("{name}: многочлены"), || {
            black_box(LinearModel::build(v, &letters, pade).unwrap());
        });
        median(&format!("{name}: звенья"), || {
            black_box(ProcessModel::build(v, &letters, BlockOrder::RN).unwrap());
        });
        // узел сетки по A: A стоит усилением W, у формулы — вместо 1.5
        let mut swept = v.clone();
        if swept.selected(W).kind() == 21 {
            let text = swept.selected(W).formula().to_owned();
            let text = text.strip_prefix("1.5").map_or(format!("A*{text}"), |t| format!("A{t}"));
            swept.set_formula(W, &text).unwrap();
        } else {
            let kind = swept.selected(W).kind();
            swept.set_param(W, kind, 0, Value::parse("A").unwrap()).unwrap();
        }
        let family = CharacteristicFamily::new(&swept, pade);
        let at = LetterValues { a: 1.7.try_into().unwrap(), ..letters };
        median(&format!("{name}: узел сетки, полная сборка"), || {
            black_box(LinearModel::build(&swept, &at, pade).unwrap());
        });
        median(&format!("{name}: узел сетки, заготовка"), || {
            black_box(family.at(&at).unwrap());
        });
        let r = LinearModel::build(v, &letters, pade).unwrap().response();
        median(&format!("{name}: точка jω"), || {
            black_box(r.at(1.5).unwrap().channel(Channel::Open(Opening::H)).unwrap());
        });
    }
}
