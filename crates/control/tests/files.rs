//! Файлы варианта: общие с эталоном примеры и порченые файлы (`schemas/`),
//! контрольные числа М-V-008…М-V-012 и правила `variant-v3.md`. Полная сверка
//! с эталоном на Python — `scripts/files_check.py`.
#![allow(clippy::unwrap_used, clippy::panic, clippy::disallowed_methods, missing_docs)]

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use serde_json::{Value as Json, json};
use tay4_control::files::{
    Export, FieldName, FileError, Format, Loaded, Loss, MAX_FILE_SIZE, MAX_UNKNOWN_SIZE, Place,
    Reason, RecordReason, SaveTarget, Warning, autosave_target, is_variant, left_out, needs_backup,
    read, to_control2, to_v3, to_vrt,
};
use tay4_control::snapshot::Snapshot;
use tay4_control::variant::UnknownField;
use tay4_control::{BlockOrder, Letter, NumberText, Position, Record, Value, Variant};

#[path = "support/ru.rs"]
mod ru;

fn schemas(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas").join(name)
}

fn value(text: &str) -> Value {
    Value::parse(text).unwrap()
}

/// W — тип 3 с параметрами 2 и 1.5, остальное по умолчанию: `base` эталона.
fn base() -> Variant {
    let mut records = Variant::default().records().to_vec();
    let params = vec![value("2"), value("1.5")];
    records[0] = Record::new(Position::W, 3, true, params, String::new()).unwrap();
    Variant::new(records).unwrap()
}

fn text(v: &Variant) -> String {
    String::from_utf8(to_v3(v).unwrap()).unwrap()
}

fn control2(v: &Variant) -> String {
    String::from_utf8(to_control2(v).data).unwrap()
}

fn vrt(v: &Variant) -> String {
    String::from_utf8(to_vrt(v).unwrap().data).unwrap()
}

fn json(text: &str) -> Result<Loaded, FileError> {
    read(text.as_bytes(), "x.json")
}

/// Замена единственного вхождения.
fn swap(text: &str, old: &str, new: &str) -> String {
    assert_eq!(text.matches(old).count(), 1, "{old}");
    text.replace(old, new)
}

fn with_root_field(text: &str, field: &str) -> String {
    format!("{}, {field}}}", text.trim_end().strip_suffix('}').unwrap())
}

fn refused(text: &str) -> (String, usize, usize, String) {
    let e = json(text).unwrap_err();
    let Place { line, column, path } = e.place.unwrap();
    (e.reason.code().to_owned(), line, column, path)
}

fn warnings(loaded: &Loaded) -> Vec<String> {
    loaded.warnings.iter().map(ru::warning).collect()
}

// --- Общие с эталоном данные ----------------------------------------------------------

#[test]
fn examples_are_written_back_byte_for_byte() {
    let mut seen = 0;
    for file in fs::read_dir(schemas("examples")).unwrap() {
        let path = file.unwrap().path();
        let data = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let got = json(&data).unwrap();
        assert_eq!((got.format, &got.warnings[..]), (Format::V3, &[][..]), "{}", path.display());
        assert_eq!(text(&got.variant), data, "{}", path.display());
        // и тем же файлом с BOM и CRLF
        let windows = format!("\u{FEFF}{}", data.replace('\n', "\r\n"));
        assert_eq!(json(&windows), Ok(got));
        seen += 1;
    }
    assert_eq!(seen, 55);
}

#[test]
fn bad_files_have_the_code_and_reason_of_the_table() {
    let cases: Json =
        serde_json::from_str(&fs::read_to_string(schemas("invalid-cases.json")).unwrap()).unwrap();
    let cases = cases.as_array().unwrap();
    assert_eq!(cases.len(), 118);
    for case in cases {
        let field = |k: &str| case[k].as_str().unwrap();
        let data = match case["latin1"].as_str() {
            Some(s) => s.chars().map(|c| u8::try_from(u32::from(c)).unwrap()).collect(),
            None => field("text").as_bytes().to_vec(),
        };
        let e = read(&data, field("file")).unwrap_err();
        let got = (e.reason.code(), ru::reason(&e.reason));
        assert_eq!(got, (field("code"), field("reason").to_owned()), "{}", field("name"));
        // у файла целиком места нет, у остального — есть
        let whole =
            field("file") == "x.vrt" && matches!(e.reason.code(), "no_records" | "not_selected");
        assert_eq!(e.place.is_none(), whole, "{}", field("name"));
    }
}

// --- Снимки, раздел 3.1 ---------------------------------------------------------------

fn with_snapshots() -> (String, Variant) {
    let data = fs::read_to_string(schemas("examples/snapshots.json")).unwrap();
    let data = data.replace("\r\n", "\n");
    let variant = json(&data).unwrap().variant;
    (data, variant)
}

#[test]
fn snapshots_are_read_with_their_own_system_and_params() {
    let (data, v) = with_snapshots();
    let [hand, first, second] = &v.snapshots[..] else { panic!() };
    assert_eq!((hand.slot, first.slot, second.slot), (1, 1, 2));
    assert_eq!((hand.params.mode, hand.params.pade.order()), (tay4_control::Mode::Compat11, 2));
    assert_eq!(hand.params.open_bode, tay4_control::Opening::X);
    assert_eq!(hand.resume.as_ref().unwrap().nodes, 1001);
    assert_eq!(hand.variant.letters.get(Letter::A).text(), "2.037");
    assert!(hand.family.is_none() && first.family == second.family);
    assert_eq!(first.family.as_ref().unwrap().last, "3");
    // Сам вариант — тот же, что без снимков
    let mut bare = v.clone();
    bare.snapshots.clear();
    let short = text(&bare);
    assert!(!short.contains("snapshots") && data.starts_with(short.trim_end_matches("\n}\n")));
    // Незнакомые поля снимка и его записи возвращаются дословно
    let more = data.replacen("\"slot\": 1,", "\"slot\": 1,\n      \"note\": 1.50E+400,", 1);
    let got = json(&more).unwrap();
    assert_eq!(warnings(&got), ["неизвестные поля сохранены без изменений: note"]);
    assert!(text(&got.variant).contains("\n      \"note\": 1.50E+400\n    }"));
}

/// Негодный снимок открыть файл не мешает: назван номер и место, перед записью нужна
/// копия. RV-6.1-1, R-6.1-2.
#[test]
fn bad_snapshot_is_skipped_and_named() {
    let file = fs::read_to_string(schemas("skipped-snapshots.json")).unwrap();
    let cases: Json = serde_json::from_str(&file).unwrap();
    let cases = cases.as_array().unwrap();
    assert_eq!(cases.len(), 34);
    for case in cases {
        let (name, data) = (&case["name"], case["text"].as_str().unwrap());
        let got = json(data).unwrap();
        assert_eq!(json!(warnings(&got)), case["warnings"], "{name}");
        assert_eq!(json!(got.variant.snapshots.len()), case["kept"], "{name}");
        let (Warning::SnapshotSkipped { place, .. } | Warning::SnapshotsSkipped { place }) =
            &got.warnings[0]
        else {
            panic!("{name}")
        };
        assert_eq!(json!(place.as_ref().unwrap().path), case["path"], "{name}");
        assert!(needs_backup(data.as_bytes(), "x.json", Format::V3), "{name}");
        // Система — как без снимков, а записанное читается уже без замечаний
        let mut bare = got.variant.clone();
        bare.snapshots.clear();
        assert_eq!(bare, base(), "{name}");
        let again = text(&got.variant);
        assert_eq!(json(&again).unwrap(), Loaded { warnings: vec![], ..got }, "{name}");
        assert!(!needs_backup(again.as_bytes(), "x.json", Format::V3), "{name}");
    }
}

/// Чтение снимки по объёму не отбирает: файл с лишними прежняя программа всё равно не
/// откроет, а терять их здесь незачем.
#[test]
fn snapshots_over_the_limit_are_read() {
    let (_, mut v) = with_snapshots();
    v.snapshots.truncate(1);
    let raw = format!("\"{}\"", "y".repeat(MAX_UNKNOWN_SIZE - 100));
    let got = json(&with_root_field(&text(&v), &format!("\"x\": {raw}"))).unwrap();
    assert_eq!((got.variant.snapshots.len(), got.is_partial()), (1, false));
    assert_eq!(left_out(&got.variant), 1);
    // Запись их выбросит: сначала копия (R-6.1-10). Свой файл таким не бывает
    let huge = with_root_field(&text(&v), &format!("\"x\": {raw}"));
    assert!(needs_backup(huge.as_bytes(), "x.json", Format::V3));
    assert!(!needs_backup(text(&got.variant).as_bytes(), "x.json", Format::V3));
}

/// Файл со снимками должен открываться и прежней программой: у неё они — незнакомое
/// поле, а таких полей не больше 256 КиБ. Лишние снимки не пишутся.
#[test]
fn snapshots_that_do_not_fit_are_left_out() {
    let (_, mut v) = with_snapshots();
    let [hand, first, second] = <[_; 3]>::try_from(v.snapshots.clone()).unwrap();
    let mut big = hand.clone();
    let spare =
        Record::new(Position::W, 12, false, vec![value("-1.2345678901234"); 20], String::new());
    let mut records = big.variant.records().to_vec();
    records.extend(vec![spare.unwrap(); 100]);
    big.variant = Variant::new(records).unwrap();
    v.snapshots = vec![hand, big.clone(), first.clone(), second.clone()];
    // Сколько места займут незнакомые поля, чтобы снимкам хватило ровно `left` байт
    let mut bare = v.clone();
    bare.snapshots.clear();
    let base = text(&bare).len();
    let fill = |v: &mut Variant, left: usize| {
        let head = ",\n  \"x\": \"\"".len();
        let raw = format!("\"{}\"", "y".repeat(MAX_UNKNOWN_SIZE - left - head));
        v.unknown = vec![UnknownField { name: "x".into(), raw }];
    };
    let size = |snapshots: &[Snapshot]| {
        let mut own = bare.clone();
        own.snapshots = snapshots.to_vec();
        text(&own).len() - base
    };
    let check = |v: &mut Variant, left: usize, kept: &[Snapshot]| {
        fill(v, left);
        assert_eq!(left_out(v), v.snapshots.len() - kept.len());
        let back = json(&text(v)).unwrap().variant.snapshots;
        assert!(back == kept, "осталось {} из {}", back.len(), v.snapshots.len());
    };
    let all = v.snapshots.clone();
    // Ровно предел проходит, на байт больше — нет: счёт тот же, что при чтении. Семейство
    // уходит целиком, а если и этого мало — следующий с конца
    check(&mut v, size(&all), &all);
    check(&mut v, size(&all) - 1, &all[..2]);
    check(&mut v, size(&all[..2]) - 1, &all[..1]);
    check(&mut v, size(&all[..1]) - 1, &[]);
    // Ручной закреплён позже семейства — первым уходит он
    let mixed = [first, second, big];
    v.snapshots = mixed.to_vec();
    check(&mut v, size(&mixed) - 1, &mixed[..2]);
    check(&mut v, size(&mixed[..2]) - 1, &[]);
}

/// Система от снимка не зависит: негодное незнакомое поле снимка роняет только его.
#[test]
fn snapshot_with_a_bad_unknown_field_does_not_block_the_file() {
    let (_, mut v) = with_snapshots();
    v.snapshots[0].variant.unknown = vec![UnknownField { name: "x".into(), raw: "{".into() }];
    assert_eq!(left_out(&v), 1);
    assert_eq!(json(&text(&v)).unwrap().variant.snapshots, v.snapshots[1..]);
}

#[test]
fn old_formats_lose_snapshots_and_say_so() {
    let (_, v) = with_snapshots();
    for losses in [to_vrt(&v).unwrap().losses, to_control2(&v).losses] {
        assert!(losses.contains(&Loss::Snapshots(3)), "{losses:?}");
    }
}

// --- Место отказа ---------------------------------------------------------------------

#[test]
fn refusals_have_a_place() {
    let good = text(&base());
    let at = |old: &str, new: &str| {
        let (code, line, column, path) = refused(&swap(&good, old, new));
        format!("{code} {line}:{column} {path}")
    };
    assert_eq!(at("\"version\": 3", "\"version\": 4"), "version_newer 3:14 /version");
    assert_eq!(at("\"version\": 3", "\"title\": 3"), "version_not_integer 1:1 /version");
    assert_eq!(at("\"1.5\"", "\"1,5\""), "record_param_not_number 11:9 /elements/0/params/1");
    assert_eq!(at("\"type\": 3", "\"type\": 22"), "record_type_range 7:15 /elements/0/type");
    assert_eq!(at("\"type\": 3,", ""), "record_type_not_integer 5:5 /elements/0/type");
    assert_eq!(at("\"type\": 3", "\"type\": 3 3"), "not_json 7:17 ");
    assert_eq!(
        at("\"type\": 3", "\"я\": 1, \"type\": 3, \"type\": 1"),
        "duplicate_key 7:26 /elements/0/type"
    );
    assert_eq!(at("\"position\": \"z\"", "\"position\": \"v\""), "many_selected 4:15 /elements");
    let twice = with_root_field(&good, "\"letters\": {\"A\": \"1\", \"Б/\": \"\"}");
    assert_eq!(refused(&twice).3, "/letters/Б~1");
    // После отказа журнал получает код и место.
    let e = json(&swap(&good, "\"version\": 3", "\"version\": 4")).unwrap_err();
    assert_eq!(e.to_string(), "version_newer 3:14 /version");
    let e = json(&good[..20]).unwrap_err();
    assert_eq!((e.reason.clone(), e.to_string()), (Reason::NotJson, "not_json 2:19".into()));
    assert_eq!(read(&[b' '; MAX_FILE_SIZE + 1], "x").unwrap_err().to_string(), "too_large");
    // Ровно предел ещё читается.
    assert_eq!(read(&[b' '; MAX_FILE_SIZE], "x").unwrap_err().reason, Reason::NoRecords);
    // BOM в счёт не идёт, байты не UTF-8 — место первого из них.
    let e = read(b"\xEF\xBB\xBF{\"\xD1\x8F\xFF\"}", "x").unwrap_err();
    assert_eq!(e.to_string(), "not_json 1:4");
}

#[test]
fn vrt_refusals_name_line_and_column() {
    let good = vrt(&base());
    let lines: Vec<&str> = good.split("\r\n").collect();
    let at = |line: &str| {
        // пустые строки не записи, но в номере строки считаются
        let data = format!("{}\n \t \r\r\n{line}\n{}", lines[0], lines[2..].join("\n"));
        let e = read(data.as_bytes(), "x.vrt").unwrap_err();
        (e.to_string(), ru::reason(&e.reason))
    };
    let want = |place: &str, reason: &str| (place.to_owned(), format!("запись 2: {reason}"));
    assert_eq!(at("*R"), want("record_short 4:3", "короче 4 знаков"));
    assert_eq!(at("*X 1"), want("record_bad_letter 4:2", "буква 'X' не из WRHGNfgvz"));
    assert_eq!(at("*R1 "), want("record_type_not_number 4:3", "тип не число"));
    assert_eq!(at("*R22"), want("record_type_range 4:3", "тип 22 вне 1..21 для R"));
    assert_eq!(at("*R 0"), want("record_type_range 4:3", "тип 0 вне 1..21 для R"));
    assert_eq!(at("xR 1"), want("record_bad_sel 4:1", "Sel не \"*\" и не \" \""));
    assert_eq!(at("*R 1        1.5x"), want("record_param_not_number 4:13", "параметр 2 не число"));
    assert_eq!(at("*R 11 2"), want("record_param_not_number 4:5", "параметр 1 не число"));
}

// --- Чтение v3 ------------------------------------------------------------------------

#[test]
fn defaults_and_canonical_form() {
    let records: String = "WRHGNfgvz".chars().fold(String::new(), |mut s, c| {
        write!(s, "{{\"type\":1,\"position\":\"{c}\",\"selected\":true}},").unwrap();
        s
    });
    let short = format!(
        "{{\"elements\":[{records}{{\"position\":\"R\",\"type\":2}}],\"version\":3,\
         \"format\":\"TAU-4 CONTROL variant\",\"title\":\"\",\"letters\":{{\"B\":\"\"}}}}"
    );
    let v = json(&short).unwrap().variant;
    assert_eq!((v.title(), v.order(), v.random_seed), ("", None, None));
    let last = v.records().last().unwrap();
    assert_eq!((last.kind(), last.is_selected(), last.params()), (2, false, &[][..]));
    // пустая невыбранная запись не пишется
    assert_eq!(json(&text(&v)).unwrap().variant.records().len(), 9);
    assert!(!text(&v).contains("title") && !text(&v).contains("letters"));
    let tail = swap(&text(&base()), "\"1.5\"", "\"\", \"1.5\", \"\", \"\"");
    assert_eq!(json(&tail).unwrap().variant.records()[0].params().len(), 3);
}

#[test]
fn numbers_keep_their_text_and_bits() {
    let typed = [
        "00.50",
        "-0",
        "2.",
        ".5",
        "1E+3",
        "1e-324",
        "-.12345678901234",
        "1e-005",
        "0",
        "C",
        "A",
        "",
        "0.1",
        "5e-324",
        "1.797693134e308",
        "9007199254740993",
        "1e23",
        "2.2250738585e-3",
    ];
    let mut v = base();
    v.select(Position::W, 12).unwrap();
    for (i, t) in typed.iter().enumerate() {
        v.set_param(Position::W, 12, i, value(t)).unwrap();
    }
    v.letters.set(Letter::D, NumberText::parse("1.23456789e-5").unwrap());
    v.letters.set(Letter::A, NumberText::parse("-0.000000004").unwrap());
    let again = json(&text(&v)).unwrap().variant;
    assert_eq!(again, v);
    let texts: Vec<_> = again.selected(Position::W).params().iter().map(Value::text).collect();
    assert_eq!(texts, typed);
    for t in typed.iter().filter(|t| !matches!(**t, "A" | "C" | "")) {
        let Value::Number(n) = value(t) else { panic!("{t}") };
        // «−0» хранится текстом, а число — плюс ноль
        assert_eq!(
            n.number().value().to_bits(),
            (t.parse::<f64>().unwrap() + 0.0).to_bits(),
            "{t}"
        );
    }
}

#[test]
fn strings_are_kept_and_escaped_like_serde_json() {
    let all: String =
        (0..0x180).chain([0x2028, 0xFFFF, 0x1F600]).filter_map(char::from_u32).collect();
    let mut v = base();
    v.set_formula(Position::W, &all).unwrap();
    v.set_title("\u{85} \\ \" / \u{2028} 😀").unwrap();
    let data = text(&v);
    assert!(data.contains(&format!("\"formula\": {}\n", serde_json::to_string(&all).unwrap())));
    assert_eq!(json(&data).unwrap().variant, v);
    // весь файл — вывод serde_json с отступами
    let doc: Json = serde_json::from_str(&data).unwrap();
    assert_eq!(doc["title"], v.title());
    let escaped = swap(&text(&base()), "\"W\"", "\"\\u0057\"");
    assert_eq!(json(&escaped).unwrap().variant, base());
}

const RAW: [&str; 13] = [
    "-0",
    "1E+5",
    "1.50E+400",
    "123456789012345678901234567890",
    "[1,2 , 3.0]",
    "{ \"a\":{},\r\n\t\"b\" : [ ] }",
    "\"\\u0041\\/ я\"",
    "null",
    "{\"$serde_json::private::Number\":\"abc\"}",
    "{\"$serde_json::private::RawValue\":\"5\"}",
    "\"} , ] \\\" {\"",
    "\"\\ud83d\\ude00\"",
    "[[[]]]",
];

#[test]
fn unknown_fields_survive_verbatim() {
    let good = text(&base());
    for raw in RAW {
        let data = swap(&good, "\"version\": 3", &format!("\"study\" :\n {raw} , \"version\": 3"));
        let data = swap(&data, "\"type\": 3", &format!("\"no\\u0074e\":{raw},\"type\": 3"));
        let got = json(&data).unwrap();
        let want = "неизвестные поля сохранены без изменений: study, запись 1: note";
        assert_eq!(warnings(&got), [want]);
        let field = |name: &str| UnknownField { name: name.into(), raw: raw.into() };
        assert_eq!(got.variant.unknown, [field("study")]);
        assert_eq!(got.variant.records()[0].unknown, [field("note")]);
        let written = text(&got.variant);
        assert!(written.ends_with(&format!("\n  ],\n  \"study\": {raw}\n}}\n")), "{written}");
        assert!(
            written.contains(&format!("\n      ],\n      \"note\": {raw}\n    }}")),
            "{written}"
        );
        assert_eq!(json(&written), Ok(got));
    }
    // Запись только с неизвестным полем остаётся; в старые форматы не идёт.
    let extra =
        swap(&good, "\"elements\": [", "\"elements\": [{\"position\":\"W\",\"type\":7,\"x\":1},");
    let v = json(&extra).unwrap().variant;
    assert_eq!(json(&text(&v)).unwrap().variant, v);
    assert_eq!(vrt(&v), vrt(&base()));
    assert_eq!(control2(&v), control2(&base()));
}

#[test]
fn unknown_fields_limit_is_exact() {
    assert_eq!((MAX_FILE_SIZE, MAX_UNKNOWN_SIZE), (4_194_304, 262_144));
    let good = text(&base());
    // «,\n  "x": » — 9 байт, у записи отступ больше на 4
    let root = |n: usize| with_root_field(&good, &format!("\"x\": \"{}\"", "y".repeat(n - 2)));
    let inner = |n: usize| {
        swap(&good, "\"type\": 3", &format!("\"x\": \"{}\", \"type\": 3", "y".repeat(n - 2)))
    };
    for (make, frame) in [(&root as &dyn Fn(usize) -> String, 9), (&inner, 13)] {
        let v = json(&make(MAX_UNKNOWN_SIZE - frame)).unwrap().variant;
        assert_eq!(text(&v).len(), good.len() + MAX_UNKNOWN_SIZE);
        let e = json(&make(MAX_UNKNOWN_SIZE - frame + 1)).unwrap_err();
        assert_eq!(e.reason, Reason::UnknownTooLarge);
        assert!(e.place.unwrap().path.ends_with("/x"));
    }
}

#[test]
fn largest_variant_can_be_written_and_read() {
    let params = vec![value("-1.2345678901234"); 20];
    let record = |p, on| Record::new(p, 21, on, params.clone(), "\u{1}".repeat(400)).unwrap();
    let mut records = Variant::default().records().to_vec();
    records[0] = record(Position::W, true);
    records.resize(500, record(Position::R, false));
    let mut v = Variant::new(records).unwrap();
    v.set_title(&"😀".repeat(200)).unwrap();
    v.unknown = vec![UnknownField {
        name: "x".into(),
        raw: format!("\"{}\"", "y".repeat(MAX_UNKNOWN_SIZE - 11)),
    }];
    let data = to_v3(&v).unwrap();
    assert!(data.len() < MAX_FILE_SIZE, "{}", data.len());
    assert_eq!(read(&data, "x.json").unwrap().variant, v);
    let one_more = swap(&text(&v), "\"elements\": [", "\"elements\": [7,");
    let e = json(&one_more).unwrap_err();
    assert_eq!(e.reason, Reason::Record { number: 1, reason: RecordReason::NotObject });
    let data = String::from_utf8(data).unwrap();
    let more = data.replacen("\n  ],\n  \"x\"", ",\n 7],\n  \"x\"", 1);
    let e = json(&more).unwrap_err();
    assert_eq!(e.reason, Reason::Record { number: 501, reason: RecordReason::TooMany });
    assert_eq!(e.place.unwrap().path, "/elements/500");
}

#[test]
fn bad_unknown_fields_are_not_written() {
    let field = |name: &str, raw: &str| UnknownField { name: name.into(), raw: raw.into() };
    let refused = |fields: &[UnknownField]| {
        let mut v = base();
        v.unknown = fields.to_vec();
        to_v3(&v).map(drop).map_err(|e| (e.field, e.reason))
    };
    let root = |name: &str| FieldName { record: None, name: name.into() };
    let duplicate = |key: &str| Reason::DuplicateKey { key: key.into() };
    assert_eq!(refused(&[field("title", "\"x\"")]), Err((root("title"), duplicate("title"))));
    assert_eq!(refused(&[field("a", "1"), field("a", "2")]), Err((root("a"), duplicate("a"))));
    assert_eq!(refused(&[field("a", "1, \"order\": \"R\"")]), Err((root("a"), Reason::NotJson)));
    let nested = |n: usize| "[".repeat(n) + &"]".repeat(n);
    assert_eq!(refused(&[field("a", &nested(31))]), Ok(()));
    assert_eq!(refused(&[field("a", &nested(32))]), Err((root("a"), Reason::TooDeep)));
    let long = format!("\"{}\"", "y".repeat(MAX_UNKNOWN_SIZE - 11));
    assert_eq!(refused(&[field("a", &long)]), Ok(()));
    assert_eq!(
        refused(&[field("a", &long), field("b", "1")]),
        Err((root("b"), Reason::UnknownTooLarge))
    );

    let in_record = |name: &str, raw: &str| {
        let mut records = base().records().to_vec();
        records[1].unknown = vec![field(name, raw)];
        let v = Variant::new(records).unwrap();
        to_v3(&v)
            .map(|data| assert_eq!(read(&data, "x.json").unwrap().variant, v))
            .map_err(|e| (e.field, e.reason))
    };
    let second = |name: &str| FieldName { record: Some(2), name: name.into() };
    // «title» занято в корне, но не в записи
    assert_eq!(in_record("title", &nested(29)), Ok(()));
    assert_eq!(in_record("title", &nested(30)), Err((second("title"), Reason::TooDeep)));
    assert_eq!(in_record("params", "1"), Err((second("params"), duplicate("params"))));
}

#[test]
fn repeated_pairs_are_kept_with_a_warning() {
    let r = |p, k, t: &str| Record::new(p, k, false, vec![value(t)], String::new()).unwrap();
    let mut records = base().records().to_vec();
    records.extend([r(Position::R, 2, "1"), r(Position::N, 3, "5"), r(Position::R, 2, "2")]);
    let v = Variant::new(records).unwrap();
    let got = json(&text(&v)).unwrap();
    assert_eq!(got.variant, v);
    let repeated = Warning::RepeatedType { position: Position::R, kind: 2, count: 2 };
    assert_eq!(got.warnings, [repeated]);
}

// --- Старые форматы -------------------------------------------------------------------

#[test]
fn m_v_008_and_m_v_011_control_numbers() {
    let v = Variant::default();
    let c2 = control2(&v);
    assert_eq!(c2.len(), 884);
    assert!(c2.starts_with("{\n  \"format\": \"CONTROL 2 variant\",\n  \"version\": 1,\n"));
    let old = vrt(&v);
    assert_eq!(old.len(), 1494);
    assert!(old.split("\r\n").take(9).all(|s| s.len() == 164));
    assert!(vrt(&base()).starts_with("*W 32       1.5             "));
    for (data, name, format) in [(&c2, "x.json", Format::Control2), (&old, "x.vrt", Format::Vrt)] {
        let got = read(data.as_bytes(), name).unwrap();
        assert_eq!(got, Loaded { variant: v.clone(), format, warnings: vec![] });
    }
}

#[test]
fn m_v_009_vrt_details() {
    // все двадцать параметров на своих местах, лишних знаков нет
    let mut full = base();
    (0..20).for_each(|i| full.set_param(Position::R, 12, i, value(&format!("{i}.25"))).unwrap());
    let got = read(vrt(&full).as_bytes(), "x.vrt").unwrap();
    assert_eq!((got.variant, got.warnings), (full, vec![]));
    let good = vrt(&base());
    let mut lines: Vec<String> = good.split_terminator("\r\n").map(Into::into).collect();
    // короткая строка, пробелы и табуляция вокруг значений, тип «01»
    lines[0] = "*W 3 -1     \t2      1e-3    ".into();
    lines[1] = format!("*R01{}", &lines[1][4..]);
    lines[2].push_str(" хвост");
    let data = format!("{}\n\n   \n{}", lines[..3].join("\r"), lines[3..].join("\r\n"));
    // «хвост» в cp1251 — любые байты после позиции 164
    let bytes: Vec<u8> = data.chars().map(|c| u8::try_from(c).unwrap_or(0x98)).collect();
    let got = read(&bytes, "ПАПКА/X.VRT").unwrap();
    let texts = |i: usize| -> Vec<&str> {
        got.variant.records()[i].params().iter().map(Value::text).collect()
    };
    assert_eq!((texts(0), got.variant.records()[1].kind()), (vec!["-1", "2", "1e-3"], 1));
    assert_eq!(got.warnings, [Warning::TailIgnored { record: 3 }]);
    assert!(vrt(&got.variant).starts_with("*W 3-1      2       1e-3    "));
    // Байт 0x98 — знак U+0098, остальное — таблица cp1251: перевод не отказывает.
    let high: String = (0x80..=0xFF)
        .map(|byte| match read(&[b'*', byte, b' ', b'1'], "x.vrt").unwrap_err().reason {
            Reason::Record { reason: RecordReason::BadLetter { letter, .. }, .. } => letter,
            other => panic!("{byte:#x}: {other:?}"),
        })
        .collect();
    let table = "ЂЃ‚ѓ„…†‡€‰Љ‹ЊЌЋЏђ‘’“”•–—\u{98}™љ›њќћџ\u{A0}ЎўЈ¤Ґ¦§Ё©Є«¬\u{AD}®Ї°±Ііґµ¶·ё№є»јЅѕї\
                 АБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдежзийклмнопрстуфхцчшщъыьэюя";
    assert_eq!(high, table);
    let one = read(&[0x98], "x.vrt").unwrap_err();
    assert_eq!(ru::reason(&one.reason), "запись 1: короче 4 знаков");
    // 501-я запись: предел проверяется раньше длины строки.
    let spare = format!(" W 1{:<160}\r\n", "1");
    let full = good.clone() + &spare.repeat(491);
    assert_eq!(read(full.as_bytes(), "x.vrt").unwrap().variant.records().len(), 500);
    let e = read((full + "x").as_bytes(), "x.vrt").unwrap_err();
    assert_eq!(ru::reason(&e.reason), "запись 501: больше 500 записей");
    // Строка читается до 255 знаков: непустая только дальше пропускается, но
    // не молча.
    let far = format!("{}\r\n\n{}x\r\n", good.trim_end(), " ".repeat(255));
    let ignored = Warning::LinesIgnored { first: 11, total: 1 };
    assert_eq!(read(far.as_bytes(), "x.vrt").unwrap().warnings, [ignored]);
    let near = format!("{}\r\n{}x\r\n", good.trim_end(), " ".repeat(254));
    assert_eq!(read(near.as_bytes(), "x.vrt").unwrap_err().reason.code(), "record_bad_letter");
}

#[test]
fn last_of_several_selected_works_in_old_files() {
    let old = vrt(&base()) + &format!("*W12{:<160}\r\n*W 3{:<160}\r\n*W12{:<160}", "7", "8", "9");
    let got = read(old.as_bytes(), "x.vrt").unwrap();
    let w = got.variant.selected(Position::W);
    assert_eq!((w.kind(), w.params()), (12, &[value("9")][..]));
    assert_eq!(got.variant.records().iter().filter(|r| r.is_selected()).count(), 9);
    assert_eq!(
        warnings(&got),
        [
            "W: выбрано записей 4; оставлена последняя",
            "W: тип 3 записан 2 раза; действует выбранная запись, а если её нет — первая",
            "W: тип 12 записан 2 раза; действует выбранная запись, а если её нет — первая",
        ]
    );
}

#[test]
fn control2_fields() {
    let mut v = base();
    v.set_formula(Position::W, "3*(0.5*p+1)/(p+1)*exp(-0.3*p)").unwrap();
    v.set_param(Position::R, 9, 0, value("1.2345678e-5")).unwrap();
    v.set_param(Position::R, 9, 2, value("A")).unwrap();
    v.select(Position::W, 21).unwrap();
    let data = control2(&v);
    assert_eq!(json(&data).unwrap().variant, v);
    // Так пишет Delphi: BOM, CRLF, пустой массив на двух строках.
    let delphi = format!("\u{FEFF}{}", data.replace("[]", "[\n      ]").replace('\n', "\r\n"));
    assert_eq!(json(&delphi).unwrap().variant, v);
    // Нет sel — не выбрана; пробелы вокруг значения снимаются, но в длину входят.
    let c2 = control2(&base());
    let e = json(&c2.replacen("\"sel\": \"*\",", "", 1)).unwrap_err();
    assert_eq!(ru::reason(&e.reason), "не выбрано звено W");
    assert_eq!(json(&swap(&c2, "\"1.5\"", "\" 1.5\\t\"")).unwrap().variant, base());
    let e = json(&swap(&c2, "\"1.5\"", "\"1.5              \"")).unwrap_err();
    assert_eq!(ru::reason(&e.reason), "запись 1: параметр 2 длиннее 16 знаков");
    // Чужие поля не читаются, формула — только у типа 21.
    let extra = swap(&c2, "\"name\": \"W\"", "\"name\": \"W\", \"formula\": 5");
    let got = json(&with_root_field(&extra, "\"author\": 1")).unwrap();
    assert_eq!(got.variant, base());
    assert_eq!(warnings(&got), ["поля не читаются: author, запись 1: formula"]);
    // Номер версии 0 и меньше CONTROL 2 принимает.
    assert!(json(&swap(&c2, "\"version\": 1", "\"version\": -1")).is_ok());
}

#[test]
fn m_v_010_what_does_not_fit_into_vrt() {
    let mut v = base();
    v.set_formula(Position::W, "1/p").unwrap();
    for (i, t) in ["123456789", "12345678", "-0.123456"].iter().enumerate() {
        v.set_param(Position::R, 1, i, value(t)).unwrap();
    }
    let reasons: Vec<_> = to_vrt(&v).unwrap_err().iter().map(ru::misfit).collect();
    let want = [
        "R, тип 1: параметр 1 «123456789» длиннее 8 знаков",
        "R, тип 1: параметр 3 «-0.123456» длиннее 8 знаков",
        "W, тип 21: формула",
    ];
    assert_eq!(reasons, want);
}

#[test]
fn losses_and_notes() {
    let clean = to_vrt(&base()).unwrap();
    assert_eq!((clean.losses, clean.notes), (vec![], vec![]));
    let mut records = base().records().to_vec();
    let params = ["1", "2", "0", "10"].map(value).to_vec();
    records[1] = Record::new(Position::R, 19, true, params, String::new()).unwrap();
    records[0].unknown = vec![UnknownField { name: "note".into(), raw: "1".into() }];
    let mut v = Variant::new(records).unwrap();
    v.set_title("Мой").unwrap();
    v.set_order(Some(BlockOrder::NR));
    v.letters.set(Letter::A, NumberText::parse("2.15").unwrap());
    v.random_seed = Some(5);
    v.unknown = vec![UnknownField { name: "study".into(), raw: "{}".into() }];
    let show = |e: &Export| -> (Vec<String>, Vec<String>) {
        (e.losses.iter().map(|l| ru::loss(l, &v)).collect(), e.notes.iter().map(ru::note).collect())
    };
    let losses = [
        "название варианта",
        "порядок блоков N → R",
        "значения букв: A = 2.15",
        "зерно случайного воздействия 5",
        "неизвестные поля: study, W, тип 3: note",
    ];
    let (got, notes) = show(&to_vrt(&v).unwrap());
    assert_eq!(
        (&got[..], &notes[..]),
        (&losses.map(String::from)[..], &["R: типа 19 нет в CONTROL 1.1".into()][..])
    );
    let (got, notes) = show(&to_control2(&v));
    assert_eq!((&got[..], notes.len()), (&losses.map(String::from)[..], 0));
    v = base();
    v.random_seed = Some(1);
    assert_eq!(to_vrt(&v).unwrap().losses, [Loss::RandomSeed(1)]);
    // Зерно 0 — то же, что нет зерна.
    let mut zero = base();
    zero.random_seed = Some(0);
    zero.set_order(Some(BlockOrder::RN));
    assert_eq!(to_vrt(&zero).unwrap().losses, [Loss::Order(BlockOrder::RN)]);
    // Последние типы 1.1 примечания не дают, следующие — дают; записей — до 75.
    for (p, last) in [(Position::G, 12), (Position::N, 7), (Position::InZ, 5)] {
        for (kind, notes) in [(last, 0), (last + 1, 1)] {
            let mut v = base();
            v.select(p, kind).unwrap();
            assert_eq!(to_vrt(&v).unwrap().notes.len(), notes, "{p} {kind}");
        }
    }
    let mut records = base().records().to_vec();
    let spare = Record::new(Position::W, 2, false, vec![value("1")], String::new()).unwrap();
    records.resize(75, spare.clone());
    assert_eq!(to_vrt(&Variant::new(records.clone()).unwrap()).unwrap().notes, []);
    records.push(spare);
    let notes = to_vrt(&Variant::new(records).unwrap()).unwrap().notes;
    assert_eq!(ru::note(&notes[0]), "записей 76, CONTROL 1.1 читает не больше 75");
}

// --- Формат и правила для оболочки ----------------------------------------------------

#[test]
fn format_is_chosen_by_name_then_content() {
    let (v3, old) = (text(&base()), vrt(&base()));
    let format = |data: &str, name| read(data.as_bytes(), name).map(|l| l.format);
    assert_eq!(format(&format!(" \r\n\t{v3}"), "вариант"), Ok(Format::V3));
    assert_eq!(format(&format!("\u{FEFF}{v3}"), "x.vrt"), Ok(Format::V3));
    assert_eq!(format(&old, "вариант"), Ok(Format::Vrt));
    assert_eq!(format(&old, "json"), Ok(Format::Vrt));
    assert_eq!(format(&old, "я.JSON").unwrap_err().reason, Reason::NotJson);
    assert_eq!(format("", "").unwrap_err().reason, Reason::NoRecords);
}

#[test]
fn backup_is_needed_for_another_format_or_unreadable_file() {
    let (v3, c2, old) = (text(&base()), control2(&base()), vrt(&base()));
    let newer = swap(&v3, "\"version\": 3", "\"version\": 4");
    let need = |data: &str, name, target| needs_backup(data.as_bytes(), name, target);
    assert!(!need(&v3, "x.json", Format::V3));
    assert!(need(&c2, "x.json", Format::V3));
    assert!(need(&v3, "x.json", Format::Control2));
    assert!(!need(&old, "x.vrt", Format::Vrt));
    assert!(need(&v3, "x.vrt", Format::Vrt));
    assert!(need(&newer, "x.json", Format::V3));
    assert!(need("испорчен", "x.json", Format::V3));
    // в пустом файле терять нечего
    assert!(!need("", "x.json", Format::V3));
    assert!(!need("", "x.vrt", Format::Vrt));
    assert!(need("\n", "x.vrt", Format::Vrt));
}

/// Вариант узнаётся без имени, в том числе новее программы, оборванный и
/// испорченный; файлы результатов и чужие — нет.
#[test]
fn variant_is_recognised_by_content() {
    let (v3, c2, old) = (text(&base()), control2(&base()), vrt(&base()));
    let is = |data: &str| is_variant(data.as_bytes());
    for data in [
        &v3,
        &c2,
        &old,
        &format!("\u{FEFF}{v3}"),
        &format!("\u{FEFF}{old}"),
        &swap(&v3, "\"version\": 3", "\"version\": 4"),
        &swap(&v3, "TAU-4 CONTROL", "TAU-4\\u0020CONTROL"),
        &v3[..v3.len() / 2],
        &c2[..c2.len() - 9],
        &old.replacen('*', "?", 1),
        &format!("{old}мусор в конце"),
        // начало испорчено
        &format!("x{v3}"),
        &format!(",\n{c2}"),
        &format!("[{v3}]"),
        &v3.replacen('{', "", 1),
        &format!("\0\0{v3}"),
    ] {
        assert!(is(data), "{data}");
    }
    // UTF-16 обоих порядков, с меткой и без неё
    for data in [&v3, &c2, &old, &format!("\u{FEFF}{v3}"), &format!("\u{FEFF}{old}")] {
        let units: Vec<u16> = data.encode_utf16().collect();
        let little: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
        let big: Vec<u8> = units.iter().flat_map(|u| u.to_be_bytes()).collect();
        assert!(is_variant(&little) && is_variant(&big), "{data}");
    }
    for data in [
        "",
        "\r\n \r\n",
        "w;A;code\n0.01;1;\n",
        "Передаточные функции, размыкание в точке h, порядок системы 3\n",
        "{\"name\": \"package\", \"version\": 3}",
        "[1, 2]",
        "\0\0\0\0",
        // название формата бывает именем файла в журнале
        "\u{FEFF}Вариант: CONTROL 2 variant.json\nВариант: TAU-4 CONTROL variant\n",
        "2026-12-24 01:02:03\r\n--------\r\n  0      1.000000      Re            Im \r\n",
    ] {
        assert!(!is(data), "{data}");
    }
}

/// Файл, предупреждения о нём и нужна ли копия, если писать тот же формат.
#[test]
fn whatever_was_not_read_is_reported_and_backed_up() {
    let old = vrt(&base());
    let blank = " ".repeat(255);
    let cases = [
        (old.clone(), vec![], false),
        // так кончались файлы DOS; пробелы — не данные
        (format!("{old}\u{1a}"), vec![], false),
        (format!("{old}\u{1}\u{1f} \t\r\n{blank}{blank}"), vec![], false),
        (old.trim_end_matches("\r\n").to_owned(), vec![], false),
        (
            old.replacen("\r\n", "  my note\r\n", 1),
            vec!["запись 1: знаки после позиции 164 не читаются"],
            true,
        ),
        // хвост виден и дальше позиции 255
        (
            old.replacen("\r\n", &format!("{}note\r\n", " ".repeat(91)), 1),
            vec!["запись 1: знаки после позиции 164 не читаются"],
            true,
        ),
        (
            format!("{old}{blank}my note\n{blank}x\n"),
            vec!["строка 10: знаки после позиции 255 не читаются; таких строк 2"],
            true,
        ),
        (
            old[..old.len() - 3].to_owned(),
            vec![
                "запись 9: последняя строка обрывается; файл, возможно, оборван, проверьте \
                 параметры",
            ],
            true,
        ),
        // метку UTF-8 ставит Блокнот: данные те же
        (format!("\u{FEFF}{old}"), vec!["снята метка UTF-8 в начале файла"], false),
    ];
    for (data, want, copied) in cases {
        let got = read(data.as_bytes(), "x.vrt").unwrap();
        assert_eq!(
            (&got.variant, warnings(&got)),
            (&base(), want.iter().map(ToString::to_string).collect::<Vec<_>>()),
            "{data:?}"
        );
        assert_eq!(got.is_partial(), copied, "{data:?}");
        assert_eq!(needs_backup(data.as_bytes(), "x.vrt", Format::Vrt), copied, "{data:?}");
    }
    let c2 = control2(&base()).replacen('{', "{\"note\": \"x\",", 1);
    let got = json(&c2).unwrap();
    assert_eq!((warnings(&got), got.is_partial()), (vec!["поля не читаются: note".into()], true));
    assert!(needs_backup(c2.as_bytes(), "x.json", Format::Control2));
    // Незнакомые поля v3 вернутся в файл: копия не нужна.
    let v3 = with_root_field(&text(&base()), "\"note\": 1");
    assert!(!needs_backup(v3.as_bytes(), "x.json", Format::V3));
}

#[test]
fn cut_vrt_never_gives_another_system_silently() {
    // W — последняя строка, как в файлах 1.1
    let mut v = base();
    ["2.25", "12.5", "0.125"].iter().enumerate().for_each(|(i, t)| {
        v.set_param(Position::W, 3, i, value(t)).unwrap();
    });
    let mut records = v.records().to_vec();
    records.rotate_left(1);
    let v = Variant::new(records).unwrap();
    let data = to_vrt(&v).unwrap().data;
    let mut other = 0;
    for size in 0..data.len() {
        if let Ok(got) = read(&data[..size], "x.vrt") {
            assert!(got.variant == v || got.is_partial(), "{size}");
            other += usize::from(got.variant != v);
        }
    }
    assert!(other > 10, "{other}");
}

#[test]
fn long_lists_of_fields_are_cut() {
    let names: Vec<String> = (1..=20).map(|i| format!("поле {i}")).collect();
    let fields = |extra: usize| -> String {
        let more = (0..extra).map(|i| format!("x{i}"));
        names.iter().cloned().chain(more).map(|n| format!("\"{n}\": 1,")).collect()
    };
    let twenty = names.join(", ");
    for (extra, more) in [(0, ""), (2, " и ещё 2")] {
        let c2 = control2(&base()).replacen('{', &format!("{{{}", fields(extra)), 1);
        assert_eq!(warnings(&json(&c2).unwrap()), [format!("поля не читаются: {twenty}{more}")]);
        let v3 = text(&base()).replacen('{', &format!("{{{}", fields(extra)), 1);
        let got = json(&v3).unwrap();
        assert_eq!(got.variant.unknown.len(), 20 + extra);
        let kept = "неизвестные поля сохранены без изменений";
        assert_eq!(warnings(&got), [format!("{kept}: {twenty}{more}")]);
        let loss = &to_control2(&got.variant).losses[0];
        assert_eq!(ru::loss(loss, &got.variant), format!("неизвестные поля: {twenty}{more}"));
    }
    let long = with_root_field(&text(&base()), &format!("\"{}\": 1", "я".repeat(33)));
    let want = format!("неизвестные поля сохранены без изменений: {}…", "я".repeat(32));
    assert_eq!(warnings(&json(&long).unwrap()), [want]);
}

#[test]
fn autosave_never_turns_a_vrt_into_json() {
    let short = base();
    let mut long = base();
    long.set_param(Position::R, 1, 0, value("1.23456789e-5")).unwrap();
    use Format::{Control2, V3, Vrt};
    use SaveTarget::{NewJson, Same};
    for (format, name, v, want) in [
        (V3, "x.json", &short, Same(V3)),
        (V3, "вариант", &long, Same(V3)),
        (Control2, "x.json", &short, Same(V3)),
        (Vrt, "x.vrt", &short, Same(Vrt)),
        (Vrt, "вариант", &short, Same(Vrt)),
        (Vrt, "x.vrt", &long, NewJson),
        (Vrt, "вариант", &long, NewJson),
        (V3, "x.VRT", &short, NewJson),
        (Control2, "x.vrt", &short, NewJson),
        (V3, "vrt", &short, Same(V3)),
    ] {
        assert_eq!(autosave_target(format, name, v), want, "{format:?} {name}");
    }
}
