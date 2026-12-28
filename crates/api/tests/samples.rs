//! Образцы ответов для стенда (ADR-0004, «Образцы двух видов»). `recorded` —
//! ответ ядра на подключённое исследование, перед записью сверенный с эталоном
//! (модуль `recorded`). `staged` — собран из `fixtures/` и таблиц
//! `docs/requirements/use-cases.md`, пока расчёт не подключён.
//!
//! Проверка — `cargo test -p tay4-api --test samples`: файлы свежие, каждый
//! ответ проходит [`check`], гладкие кривые проходят через точки эталона,
//! показатели пересчитываются из самих кривых (модуль `consistent`).
//! Пересоздать — то же с `TAY4_WRITE=1`.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "тест читает и пишет файлы"
)]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::unreachable,
    reason = "сломанный эталон — провал теста"
)]
// tmax UC-02 при ξ = 0,8 случайно равно 2π
#![allow(clippy::approx_constant)]

mod consistent;
mod recorded;
mod staged;

use std::path::PathBuf;

use serde_json::{Value as Json, json};
use tay4_api::check::check;

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../app/contract/samples")
}

/// JSON не знает NaN: в файле это `null`, загрузчик возвращает NaN обратно.
fn columns(all: &[Vec<f64>]) -> Json {
    json!(
        all.iter()
            .map(|c| c.iter().map(|v| v.is_finite().then(|| short(*v))).collect())
            .collect::<Vec<Vec<_>>>()
    )
}

/// Девять значащих цифр: для рисунка хватает, а файл вдвое короче. Сверка с
/// эталоном идёт до округления.
fn short(v: f64) -> f64 {
    format!("{v:.8e}").parse().unwrap()
}

/// Одна строка на ответ: дифф в git остаётся читаемым.
fn text(scenario: &staged::Scenario) -> String {
    let mut out = String::from("{\n");
    let head = [
        ("id", json!(scenario.id)),
        ("title", json!(scenario.title)),
        ("system", json!(scenario.system)),
        ("params", scenario.params.clone()),
    ];
    for (name, value) in head {
        out += &format!("\"{name}\": {value},\n");
    }
    let answers: Vec<_> = scenario
        .answers
        .iter()
        .map(|a| {
            // Звенья, которые отличаются от варианта сценария: UC-02 меняет H
            let own = a.system.elements.iter().filter(|e| !scenario.system.elements.contains(e));
            let answer = json!({
                "source": { "kind": a.kind, "from": a.from },
                "letters": a.system.letters,
                "elements": own.collect::<Vec<_>>(),
                "study": a.study,
                "result": a.result.as_ref().map(|r| &r.meta),
                "problem": a.problem,
                "columns": columns(a.result.as_ref().map_or(&[], |r| &r.columns)),
            });
            answer.to_string()
        })
        .collect();
    out + "\"answers\": [\n" + &answers.join(",\n") + "\n]}\n"
}

#[test]
fn samples_are_fresh_and_valid() {
    let mut names = Vec::new();
    let mut all = staged::all();
    all.iter_mut().for_each(recorded::replace);
    all.iter_mut().for_each(recorded::add_missing);
    all.iter_mut().for_each(recorded::add_process);
    all.iter_mut().for_each(recorded::add_region);
    all.extend([recorded::plane(), recorded::cluster(), recorded::holes()]);
    all.extend([recorded::sliding(), recorded::sensitive(), recorded::search()]);
    all.push(recorded::doubt());
    for mut scenario in all {
        for answer in &scenario.answers {
            if let Some(result) = &answer.result {
                let place = format!("{} {:?}", scenario.id, answer.study);
                assert_eq!(check(result), Ok(()), "{place}");
            }
            assert!(answer.result.is_some() || answer.problem.is_some());
        }
        consistent::check(&scenario);
        recorded::drop_repeats(&mut scenario);
        let path = folder().join(format!("{}.json", scenario.id));
        let fresh = text(&scenario);
        names.push(path.file_name().unwrap().to_owned());
        if std::env::var_os("TAY4_WRITE").is_some() {
            std::fs::create_dir_all(folder()).unwrap();
            std::fs::write(&path, fresh).unwrap();
            continue;
        }
        let stored = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        assert!(stored == fresh, "{} устарел: повторите с TAY4_WRITE=1", path.display());
    }
    // Лишний файл в папке стенд показал бы как ответ
    for entry in std::fs::read_dir(folder()).unwrap() {
        let entry = entry.unwrap();
        // Подпапки стенд не читает: в `labels` — образец быстрой функции
        if entry.file_type().unwrap().is_dir() {
            continue;
        }
        let name = entry.file_name();
        assert!(names.contains(&name), "{name:?}: нет такого сценария");
    }
}
