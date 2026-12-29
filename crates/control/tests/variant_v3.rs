//! Модель вмещает формат v3: все примеры `schemas/examples` читаются в
//! [`Variant`], собираются и возвращаются теми же полями. Настоящее чтение и
//! запись файлов — подэтап 5.9.
#![allow(clippy::unwrap_used, clippy::panic, clippy::disallowed_methods, missing_docs)]

use std::fs;
use std::path::PathBuf;

use serde_json::{Map, Value as Json, json};
use tay4_control::{
    BlockOrder, Letter, LetterValues, LinearModel, NumberText, Position, ProcessModel, Record,
    Value, Variant,
};
use tay4_core::pade::PadeOrder;

fn texts(v: &Json) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_owned()).collect()
}

fn read(doc: &Json) -> Variant {
    let record = |r: &Json| {
        let position = r["position"].as_str().unwrap().chars().next().unwrap();
        Record::new(
            Position::from_letter(position).unwrap(),
            u8::try_from(r["type"].as_u64().unwrap()).unwrap(),
            r["selected"].as_bool().unwrap(),
            texts(&r["params"]).iter().map(|t| Value::parse(t).unwrap()).collect(),
            r["formula"].as_str().unwrap_or_default().to_owned(),
        )
        .unwrap()
    };
    let mut v =
        Variant::new(doc["elements"].as_array().unwrap().iter().map(record).collect()).unwrap();
    v.set_title(doc["title"].as_str().unwrap_or_default()).unwrap();
    v.set_order(doc["order"].as_str().map(|o| match o {
        "R" => BlockOrder::RN,
        "N" => BlockOrder::NR,
        _ => panic!("order {o}"),
    }));
    v.random_seed = doc["randomSeed"].as_u64().map(|s| u32::try_from(s).unwrap());
    for (k, x) in doc["letters"].as_object().into_iter().flatten() {
        let value = NumberText::parse(x.as_str().unwrap()).unwrap();
        v.letters.set(Letter::from_text(k).unwrap(), value);
    }
    v
}

fn write(v: &Variant) -> Json {
    let mut doc = Map::new();
    doc.insert("format".into(), json!("TAU-4 CONTROL variant"));
    doc.insert("version".into(), json!(3));
    if !v.title().is_empty() {
        doc.insert("title".into(), json!(v.title()));
    }
    if let Some(order) = v.order() {
        doc.insert("order".into(), json!(if order == BlockOrder::RN { "R" } else { "N" }));
    }
    if let Some(seed) = v.random_seed {
        doc.insert("randomSeed".into(), json!(seed));
    }
    let letters: Map<_, _> = Letter::ALL
        .iter()
        .map(|&l| (l.text().to_owned(), v.letters.get(l).text()))
        .filter(|(_, t)| !t.is_empty())
        .map(|(l, t)| (l, json!(t)))
        .collect();
    if !letters.is_empty() {
        doc.insert("letters".into(), letters.into());
    }
    let record = |r: &Record| {
        let params: Vec<_> = r.params().iter().map(Value::text).collect();
        let mut e = json!({
            "position": r.position().to_string(),
            "type": r.kind(),
            "selected": r.is_selected(),
            "params": params,
        });
        if !r.formula().is_empty() {
            e["formula"] = json!(r.formula());
        }
        e
    };
    doc.insert("elements".into(), v.records().iter().map(record).collect::<Vec<_>>().into());
    doc.into()
}

#[test]
fn examples_fit_the_model_and_build() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/examples");
    let mut seen = 0;
    for file in fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let mut doc: Json = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        // Снимки на модель не влияют: их проверяют тесты файлов
        doc.as_object_mut().unwrap().remove("snapshots");
        let v = read(&doc);
        assert_eq!(write(&v), doc, "{name}");
        let letters = LetterValues::from(&v.letters);
        let linear = LinearModel::build(&v, &letters, PadeOrder::P4);
        let process = ProcessModel::build(&v, &letters, BlockOrder::RN);
        if name == "default" {
            // W = 0: система не собирается (FR-SCH-008)
            assert_eq!(v.records(), Variant::default().records());
            assert_eq!(linear.unwrap_err().to_string(), "MSG-007");
            assert_eq!(process.unwrap_err().to_string(), "MSG-007");
        } else {
            linear.unwrap_or_else(|e| panic!("{name}: {e:?}"));
            process.unwrap_or_else(|e| panic!("{name}: {e:?}"));
        }
        seen += 1;
    }
    assert_eq!(seen, 55);
}
