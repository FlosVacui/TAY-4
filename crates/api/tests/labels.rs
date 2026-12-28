//! Образец `app/contract/samples/labels/place.json`: то же поле, те же
//! координаты до бита у ядра без WASM. Файл пишет `app/tests/unit/labels.test.ts`.
#![allow(clippy::disallowed_methods, clippy::disallowed_types, reason = "тест читает файл")]

use std::path::PathBuf;

use serde::Deserialize;
use tay4_api::labels::{LabelPlacement, LabelRequest};
use tay4_api::{Envelope, SyncReply, SyncRequest, sync};

#[derive(Deserialize)]
struct Sample {
    columns: Vec<Vec<Option<f64>>>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    title: String,
    request: LabelRequest,
    placement: LabelPlacement,
}

#[test]
fn the_sample_answers_bit_for_bit() {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../app/contract/samples/labels/place.json");
    let sample: Sample = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let columns: Vec<Vec<f64>> =
        sample.columns.iter().map(|c| c.iter().map(|v| v.unwrap_or(f64::NAN)).collect()).collect();
    assert_eq!(sample.cases.len(), 3);
    for Case { title, request, placement } in sample.cases {
        let meta = SyncRequest::PlaceLabels { request: Box::new(request) };
        let reply = sync(&Envelope { meta, columns: columns.clone(), blobs: Vec::new() });
        assert_eq!(reply, SyncReply::PlaceLabels { placement }, "{title}");
    }
}
