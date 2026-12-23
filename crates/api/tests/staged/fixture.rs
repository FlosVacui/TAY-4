//! Чтение `fixtures/delphi/<id>.json` и чисел оракула `oracle.json`.

use std::path::PathBuf;

use serde_json::Value as Json;
use tay4_api::problem::Position;
use tay4_api::request::{BlockOrder, ElementInput, Letters, StepGrid, SystemInput};

pub(crate) struct Fixture {
    pub(crate) id: String,
    /// Откуда числа: для пометки источника.
    pub(crate) from: String,
    pub(crate) system: SystemInput,
    json: Json,
}

const POSITIONS: [(&str, Position); 9] = [
    ("W", Position::W),
    ("R", Position::R),
    ("H", Position::H),
    ("G", Position::G),
    ("N", Position::N),
    ("f", Position::F),
    ("g", Position::Disturbance),
    ("v", Position::V),
    ("z", Position::Z),
];

fn strings(list: &Json) -> Vec<String> {
    list.as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect()
}

impl Fixture {
    pub(crate) fn load(id: &str) -> Self {
        let mut oracle: Json = serde_json::from_str(include_str!("oracle.json")).unwrap();
        let mut json = oracle["systems"][id].take();
        let from = if json.is_null() {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../fixtures/delphi/{id}.json"));
            json = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            // Поправки оракула заслоняют те же величины эталона
            if let Some(better) = oracle["overlay"][id].as_array_mut() {
                let all = json["values"].as_array_mut().unwrap();
                let place = |v: &Json| (v["window"].clone(), v["quantity"].clone());
                all.retain(|old| better.iter().all(|new| place(new) != place(old)));
                all.append(better);
            }
            format!("fixtures/delphi/{id}.json")
        } else {
            format!("оракул mpmath (staged_oracle.py), {id}")
        };
        let input = &json["input"];
        let letter = |name: &str| input["letters"][name].as_str().map(str::to_owned);
        let elements = POSITIONS.map(|(name, position)| {
            let element = &input["elements"][name];
            // Чего в эталоне нет, то по умолчанию (FR-SCH-008): f — ступенька
            let default = if position == Position::F { vec!["1".to_owned()] } else { Vec::new() };
            ElementInput {
                position,
                kind: element["type"].as_u64().unwrap_or(1) as u32,
                params: if element.is_null() { default } else { strings(&element["params"]) },
                formula: None,
            }
        });
        Self {
            id: id.into(),
            from,
            system: SystemInput {
                order: if input["order"] == "N" { BlockOrder::N } else { BlockOrder::R },
                elements: elements.to_vec(),
                letters: Letters { a: letter("A"), b: letter("B"), c: letter("C"), d: letter("D") },
                random_seed: 0,
            },
            json,
        }
    }

    fn find(&self, window: &str, quantity: &str) -> Option<&Json> {
        let all = self.json["values"].as_array().unwrap();
        all.iter().find(|v| v["window"] == window && v["quantity"] == quantity)
    }

    pub(crate) fn has(&self, window: &str, quantity: &str) -> bool {
        self.find(window, quantity).is_some()
    }

    fn need(&self, window: &str, quantity: &str) -> &Json {
        self.find(window, quantity)
            .unwrap_or_else(|| panic!("{}: нет {window}.{quantity}", self.id))
    }

    /// Числа величины. Запись с 21 цифрой читается в ближайшее f64.
    pub(crate) fn num(&self, window: &str, quantity: &str) -> Vec<f64> {
        strings(&self.need(window, quantity)["dec"]).iter().map(|s| s.parse().unwrap()).collect()
    }

    pub(crate) fn one(&self, window: &str, quantity: &str) -> f64 {
        self.num(window, quantity)[0]
    }

    pub(crate) fn int(&self, window: &str, quantity: &str) -> Vec<i64> {
        let list = self.need(window, quantity)["int"].as_array().unwrap();
        list.iter().map(|v| v.as_i64().unwrap()).collect()
    }

    /// Диапазон буквы из входа варианта.
    pub(crate) fn grid(&self, letter: char) -> Option<StepGrid> {
        let list = &self.json["input"]["grid"][letter.to_string()];
        list.is_array().then(|| {
            let [from, to, step] = strings(list).try_into().unwrap();
            StepGrid { from, to, step }
        })
    }
}
