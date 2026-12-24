//! Вариант процесса из JSON: форма `fixtures/variants.json`.

use serde_json::Value as Json;
use tay4_control::{BlockOrder, Letter, NumberText, Position, Value, Variant};

pub(crate) fn variant(doc: &Json) -> Variant {
    let mut v = Variant::default();
    v.set_param(Position::R, 1, 0, Value::parse("1").unwrap()).unwrap();
    for (name, e) in doc["elements"].as_object().unwrap() {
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
    for (k, t) in doc["letters"].as_object().into_iter().flatten() {
        let value = NumberText::parse(t.as_str().unwrap()).unwrap();
        v.letters.set(Letter::from_text(k).unwrap(), value);
    }
    v.set_order(Some(if doc["order"] == "N" { BlockOrder::NR } else { BlockOrder::RN }));
    v.random_seed = doc["randseed"].as_u64().and_then(|s| u32::try_from(s).ok());
    v
}

/// Точная дробь «a/b» или целое.
#[allow(dead_code)] // нужна не каждому примеру
pub(crate) fn exact(text: &str) -> tay4_core::poly::RBig {
    text.parse().unwrap()
}
