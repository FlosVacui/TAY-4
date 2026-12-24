//! Чтение и запись файлов варианта для сверки с эталоном `tools/variant_v3.py`
//! (`crates/control/scripts/files_check.py`).
//!
//! Вход (stdin) — подряд идущие файлы: длина имени и длина данных (u32, младший
//! байт первым), имя UTF-8, данные. Выход — строка JSON на файл: отказ с кодом,
//! текстом и местом либо вариант, записанный в трёх форматах, предупреждения и
//! биты всех чисел.
#![allow(clippy::unwrap_used, clippy::print_stdout, missing_docs)]

use std::io::{Read, Write};

use serde_json::{Value as Json, json};
use tay4_control::files::{self, Export, Format, SaveTarget};
use tay4_control::{Letter, Value, Variant};

#[path = "../tests/support/ru.rs"]
mod ru;

fn text(data: Vec<u8>) -> String {
    String::from_utf8(data).unwrap()
}

fn export(e: Export, v: &Variant) -> Json {
    json!({
        "data": text(e.data),
        "losses": e.losses.iter().map(|l| ru::loss(l, v)).collect::<Vec<_>>(),
        "notes": e.notes.iter().map(ru::note).collect::<Vec<_>>(),
    })
}

fn bits(v: &Variant) -> Vec<String> {
    let hex = |x: f64| format!("{:016x}", x.to_bits());
    let of = |p: &Value| match p {
        Value::Number(n) => hex(n.number().value()),
        Value::Letter(l) => l.text().to_owned(),
    };
    let params = v.records().iter().flat_map(|r| r.params().iter().map(of));
    params.chain(Letter::ALL.iter().map(|&l| hex(v.letters.get(l).number().value()))).collect()
}

fn answer(data: &[u8], name: &str) -> Json {
    let got = match files::read(data, name) {
        Ok(got) => got,
        Err(e) => {
            let place = e.place.as_ref().map(|p| json!([p.line, p.column, p.path]));
            return json!({
                "code": e.reason.code(), "reason": ru::reason(&e.reason), "place": place,
                "backup": files::needs_backup(data, name, Format::V3),
            });
        }
    };
    let v = &got.variant;
    let format = match got.format {
        Format::V3 => "v3",
        Format::Control2 => "c2",
        Format::Vrt => "vrt",
    };
    let vrt = match files::to_vrt(v) {
        Ok(e) => export(e, v),
        Err(why) => json!({ "reasons": why.iter().map(ru::misfit).collect::<Vec<_>>() }),
    };
    let backup = [Format::V3, Format::Control2, Format::Vrt]
        .map(|target| files::needs_backup(data, name, target));
    json!({
        "source": format,
        "partial": got.is_partial(),
        "warnings": got.warnings.iter().map(ru::warning).collect::<Vec<_>>(),
        "v3": text(files::to_v3(v).unwrap()),
        "c2": export(files::to_control2(v), v),
        "vrt": vrt,
        "bits": bits(v),
        "backup": backup,
        "beside": files::autosave_target(got.format, name, v) == SaveTarget::NewJson,
    })
}

fn main() {
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input).unwrap();
    let mut rest = &input[..];
    let mut take = |n: usize| {
        let (head, tail) = rest.split_at_checked(n)?;
        rest = tail;
        Some(head)
    };
    let size = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap()) as usize;
    let mut out = std::io::stdout().lock();
    while let Some(head) = take(8) {
        let (name, data) = (size(&head[..4]), size(&head[4..]));
        let name = str::from_utf8(take(name).unwrap()).unwrap();
        writeln!(out, "{}", answer(take(data).unwrap(), name)).unwrap();
    }
}
