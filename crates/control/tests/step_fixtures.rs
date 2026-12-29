//! Окно `weight` из `fixtures/delphi` (переходная и весовая, РК4, 2000 шагов)
//! против `tay4_core::response` — М-K-081, М-K-082, М-K-084.
//!
//! РК4 на линейной системе с постоянным входом шаг за шагом умножает каждую
//! составляющую на R(ph) = 1 + z + z²/2 + z³/6 + z⁴/24 вместо e^(ph). Поэтому
//! числа Delphi предсказываются по корням вместе с ошибкой метода, и сверяются
//! не «примерно», а до округлений: корни, вычеты и Φ(0) проверены все.
#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::disallowed_methods, missing_docs)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde_json::Value as Json;
use tay4_control::{
    Letter, LetterValues, NumberText, Position, StepRefusal, Value, Variant, step_by_roots,
};
use tay4_core::Complex;
use tay4_core::pade::PadeOrder;
use tay4_core::response::{Refusal, RootResponse};

fn variant(input: &Json) -> Variant {
    let mut v = Variant::default();
    v.set_param(Position::R, 1, 0, Value::parse("1").unwrap()).unwrap();
    for (name, e) in input["elements"].as_object().unwrap() {
        let p = Position::from_letter(name.chars().next().unwrap()).unwrap();
        let kind = u8::try_from(e["type"].as_u64().unwrap()).unwrap();
        v.select(p, kind).unwrap();
        v.set_param(p, kind, 0, Value::default()).unwrap();
        for (i, t) in e["params"].as_array().unwrap().iter().enumerate() {
            v.set_param(p, kind, i, Value::parse(t.as_str().unwrap()).unwrap()).unwrap();
        }
        if let Some(formula) = e["formula"].as_str() {
            v.set_formula(p, formula).unwrap();
        }
    }
    for (k, t) in input["letters"].as_object().unwrap() {
        let value = NumberText::parse(t.as_str().unwrap()).unwrap();
        v.letters.set(Letter::from_text(k).unwrap(), value);
    }
    v
}

/// Величины окна `weight`: имя → (номер узла, значение).
fn window(doc: &Json) -> BTreeMap<String, Vec<(u32, f64)>> {
    let rows = doc["values"].as_array().unwrap().iter().filter(|r| r["window"] == "weight");
    rows.filter(|r| !r["dec"].is_null())
        .map(|r| {
            let args = r["args"].as_array().unwrap().iter();
            let nodes = args.map(|a| a.as_str().unwrap().parse().unwrap_or(0));
            let values = r["dec"].as_array().unwrap().iter();
            let values = values.map(|x| x.as_str().unwrap().parse().unwrap());
            (r["quantity"].as_str().unwrap().to_owned(), nodes.zip(values).collect())
        })
        .collect()
}

/// h и w после k шагов РК4 длины `step` и сумма модулей слагаемых.
fn rk4(r: &RootResponse, step: f64, k: u32) -> [(f64, f64); 2] {
    let mut out = [(r.constant(), r.constant().abs()), (0.0, 0.0)];
    for m in r.modes() {
        let z = m.pole * step;
        let one = Complex::ONE;
        let growth = one + z * (one + z * (one * 0.5 + z * (one * (1.0 / 6.0) + z * (1.0 / 24.0))));
        let power = (0..k).fold(one, |p, _| p * growth);
        let twice = if m.is_pair() { 2.0 } else { 1.0 };
        for (o, c) in out.iter_mut().zip([m.step[0], m.residue[0]]) {
            let v = c * power * twice;
            *o = (o.0 + v.re, o.1 + c.abs() * power.abs() * twice);
        }
    }
    out
}

#[test]
fn m_k_082_delphi_weight_window() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/delphi");
    let mut files: Vec<PathBuf> = fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();
    let (mut systems, mut count, mut worst) = (0, 0, 0.0_f64);
    let mut refusals: BTreeMap<String, u32> = BTreeMap::new();
    for file in files {
        let doc: Json = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        let v = variant(&doc["input"]);
        let pade = u32::try_from(doc["input"]["pade"].as_u64().unwrap()).unwrap();
        let pade = PadeOrder::try_from(pade).unwrap();
        // C и D в линейной сборке Delphi берёт после процесса (ОВ-А-8)
        if v.letter_use().cd != 0 {
            continue;
        }
        let r = match step_by_roots(&v, &LetterValues::from(&v.letters), pade, &()) {
            Ok(r) => r,
            Err(e) => {
                let name = match e {
                    StepRefusal::Build(e) => e.message().to_owned(),
                    StepRefusal::Delay(_) => "запаздывание".to_owned(),
                    StepRefusal::Roots(Refusal::ClosePoles) => "близкие полюсы".to_owned(),
                    StepRefusal::Roots(e) => e.code().to_owned(),
                    _ => "N".to_owned(),
                };
                *refusals.entry(name).or_default() += 1;
                continue;
            }
        };
        // у кратного полюса множитель РК4 дифференцируется по p; такие системы
        // сверяются с процессом в `step_process.rs`
        if r.modes().iter().any(|m| m.multiplicity > 1 || m.pole == Complex::ZERO) {
            *refusals.entry("кратные".to_owned()).or_default() += 1;
            continue;
        }
        let w = window(&doc);
        let Some(end) = w.get("tend") else { continue };
        let step = end[0].1 / 2000.0;
        systems += 1;
        for (i, name) in ["h", "w"].into_iter().enumerate() {
            // Y(t) — максимум по всем s ≤ t: округления шагов копятся (табл. 5.1)
            let mut top = 0.0_f64;
            for &(k, want) in &w[name] {
                let (got, size) = rk4(&r, step, k)[i];
                top = top.max(size);
                // округления: k умножений в f64 здесь и корень с ошибкой
                // порядка чувствительности за всё время
                let slack: f64 = r
                    .modes()
                    .iter()
                    .map(|m| m.pole.abs() * step * f64::from(k) * 4.0 + 8.0 * f64::from(k) + 64.0)
                    .fold(0.0, f64::max);
                let allowed = top * slack * f64::EPSILON;
                let ratio = (got - want).abs() / allowed.max(1e-300);
                assert!(ratio <= 1.0, "{} {name}[{k}]: {got} {want}", file.display());
                worst = worst.max(ratio);
                count += 1;
            }
        }
    }
    println!("{systems} систем, {count} чисел, худшее {worst:.3}; отказы {refusals:?}");
    assert!(systems > 200 && count > 9000);
}
