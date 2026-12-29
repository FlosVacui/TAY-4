//! Фаззинг файлов варианта: любые байты — без паник и зависаний.
//!
//! Четыре вида входов: случайные байты, набор кусков JSON, порченые настоящие
//! файлы всех трёх форматов, случайные верные варианты. Проверяется:
//! * отказ называет место, которое есть в файле;
//! * прочитанное записывается, читается обратно тем же вариантом и пишется теми
//!   же байтами — в каждом формате, куда помещается;
//! * синтаксис JSON принимаем и отвергаем там же, где `serde_json`.
//!
//! Обычный прогон — 5 000 входов каждого вида. Долгий, 10⁶ входов:
//! `FUZZ_ITER=250000 cargo test --release -p tay4-control --test fuzz_files`.
#![allow(clippy::unwrap_used, clippy::panic, clippy::disallowed_methods, missing_docs)]

use std::fs;
use std::path::PathBuf;

use tay4_control::files::{
    Format, MAX_UNKNOWN_SIZE, Reason, SaveTarget, autosave_target, is_variant, needs_backup, read,
    to_control2, to_v3, to_vrt,
};
use tay4_control::variant::UnknownField;
use tay4_control::{BlockOrder, Letter, NumberText, Position, Record, Value, Variant};

/// `SplitMix64`.
struct Rng(u64);

impl Rng {
    fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.bits() % n as u64) as usize
    }

    fn pick<'a, T: ?Sized>(&mut self, items: &[&'a T]) -> &'a T {
        items[self.below(items.len())]
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}

fn iterations() -> usize {
    std::env::var("FUZZ_ITER").ok().and_then(|x| x.parse().ok()).unwrap_or(5_000)
}

/// Вариант без записей, которые в файл не идут.
fn saved(v: &Variant, unknown: bool) -> Vec<Record> {
    let keep = |r: &&Record| {
        r.is_selected()
            || !r.params().is_empty()
            || !r.formula().is_empty()
            || (unknown && !r.unknown.is_empty())
    };
    v.records().iter().filter(keep).cloned().collect()
}

/// Круги «запись — чтение — запись» во всех форматах.
fn round_trips(v: &Variant) {
    let data = to_v3(v).unwrap();
    let again = read(&data, "x.json").unwrap();
    assert_eq!((again.format, again.variant.records()), (Format::V3, &saved(v, true)[..]));
    let head = |v: &Variant| {
        (v.title().to_owned(), v.order(), v.random_seed, v.letters.clone(), v.unknown.clone())
    };
    assert_eq!(head(&again.variant), head(v));
    assert_eq!(to_v3(&again.variant).unwrap(), data);

    let bare: Vec<_> = saved(v, false)
        .into_iter()
        .map(|mut r| {
            r.unknown.clear();
            r
        })
        .collect();
    let old = Variant::new(bare).unwrap();
    let c2 = to_control2(v).data;
    let again = read(&c2, "x.json").unwrap();
    assert_eq!((again.format, &again.variant), (Format::Control2, &old));
    assert_eq!(to_control2(&again.variant).data, c2);
    if let Ok(vrt) = to_vrt(v) {
        let again = read(&vrt.data, "x.vrt").unwrap();
        assert_eq!((again.format, &again.variant), (Format::Vrt, &old));
        assert_eq!(to_vrt(&again.variant).unwrap().data, vrt.data);
        assert_eq!(vrt.data.len(), old.records().len() * 166);
    }
}

/// Одни байты под разными именами. Возвращает, сколько раз файл прочитан.
fn check(data: &[u8]) -> usize {
    let mut accepted = 0;
    for name in ["x.json", "x.vrt", "x"] {
        match read(data, name) {
            Ok(got) => {
                accepted += 1;
                round_trips(&got.variant);
                assert_eq!(needs_backup(data, name, got.format), got.is_partial());
                assert!(is_variant(data));
                let target = autosave_target(got.format, name, &got.variant);
                if target == SaveTarget::Same(Format::Vrt) {
                    assert!(to_vrt(&got.variant).is_ok());
                }
                if got.format != Format::Vrt {
                    let text = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
                    // `1.50E+400` незнакомого поля в f64 не помещается — это не синтаксис
                    let json = serde_json::from_slice::<serde_json::Value>(text);
                    assert!(json.is_ok_and(|v| v.is_object()) || holds(text, b"E+400"));
                }
            }
            Err(e) => {
                assert_eq!(needs_backup(data, name, Format::V3), !data.is_empty());
                if e.reason == Reason::NotJson {
                    let text = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
                    let json = serde_json::from_slice::<serde_json::Value>(text);
                    assert!(!json.is_ok_and(|v| v.is_object()));
                }
                let Some(place) = e.place else {
                    assert!(matches!(e.reason, Reason::NoRecords | Reason::NotSelected(_)));
                    continue;
                };
                // такая строка есть, и позиция не дальше её конца
                let ends = |i: usize| {
                    data[i] == b'\n' || (data[i] == b'\r' && data.get(i + 1) != Some(&b'\n'))
                };
                let starts = (0..data.len()).filter(|&i| ends(i)).map(|i| i + 1);
                let start = std::iter::once(0).chain(starts).nth(place.line - 1).unwrap();
                let rest = &data[start..];
                let end = rest.iter().position(|b| matches!(b, b'\r' | b'\n'));
                assert!(
                    place.column >= 1 && place.column <= end.unwrap_or(rest.len()) + 2,
                    "{place:?}"
                );
            }
        }
    }
    accepted
}

fn holds(data: &[u8], part: &[u8]) -> bool {
    data.windows(part.len()).any(|w| w == part)
}

fn corpus() -> Vec<Vec<u8>> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/examples");
    let mut paths: Vec<_> = fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).collect();
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        let data = fs::read(path).unwrap();
        let v = read(&data, "x.json").unwrap().variant;
        out.push(to_control2(&v).data);
        out.extend(to_vrt(&v).map(|e| e.data));
        out.push(data);
    }
    out
}

const PIECES: [&str; 40] = [
    "{",
    "}",
    "[",
    "]",
    ",",
    ":",
    "\"",
    "\\",
    " ",
    "\n",
    "\r",
    "\t",
    "\u{FEFF}",
    "0",
    "-1",
    "3",
    "1.5e3",
    "null",
    "true",
    "false",
    "\"A\"",
    "\"1.5\"",
    "\"*\"",
    "\"W\"",
    "\\u0041",
    "\\ud83d\\ude00",
    "\\ud800",
    "\"format\":",
    "\"version\":3",
    "\"elements\":[",
    "\"params\":[\"1\"]",
    "\"type\":21",
    "\"formula\":\"1/p\"",
    "\"selected\":true",
    "\"letters\":{\"A\":\"1\"}",
    "\"title\":\"я\"",
    "\"format\":\"TAU-4 CONTROL variant\"",
    "\"format\":\"CONTROL 2 variant\"",
    "*W 1",
    "\0",
];

#[test]
fn random_bytes() {
    let mut r = Rng(1);
    for _ in 0..iterations() {
        let len = r.below(400);
        let alphabet = r.pick::<[u8]>(&[
            b"*WRHGNfgvz 0123456789.\r\n-eABCD",
            b"{}[]\",:\\u0 1e.-truefalsn",
            b"",
        ]);
        let byte = |r: &mut Rng| match alphabet.len() {
            0 => r.bits() as u8,
            n => alphabet[r.below(n)],
        };
        let data: Vec<u8> = (0..len).map(|_| byte(&mut r)).collect();
        check(&data);
    }
}

#[test]
fn pieces_of_json() {
    let mut r = Rng(2);
    for _ in 0..iterations() {
        let count = r.below(60);
        let body: String = (0..count).map(|_| r.pick(&PIECES)).collect();
        check(if r.one_in(2) { format!("{{{body}}}") } else { body }.as_bytes());
    }
}

#[test]
fn spoiled_files() {
    let corpus = corpus();
    let mut r = Rng(3);
    let mut accepted = 0;
    for _ in 0..iterations() {
        let mut data = corpus[r.below(corpus.len())].clone();
        for _ in 0..=r.below(3) {
            let at = r.below(data.len() + 1);
            let to = (at + [1, 1, 3, 30, 170][r.below(5)]).min(data.len());
            match r.below(6) {
                0 if at < data.len() => data[at] = r.bits() as u8,
                1 => drop(data.drain(at..to)),
                2 => drop(data.splice(at..at, r.pick(&PIECES).bytes())),
                3 => {
                    let copy = data[at..to].to_vec();
                    let place = r.below(data.len() + 1);
                    drop(data.splice(place..place, copy));
                }
                4 => data.truncate(at.max(data.len() / 2)),
                // один знак разметки вместо другого
                _ => {
                    let marks: Vec<_> =
                        (0..data.len()).filter(|&i| b"{}[]\",:*".contains(&data[i])).collect();
                    if !marks.is_empty() {
                        data[marks[r.below(marks.len())]] = b"{}[]\",:* "[r.below(9)];
                    }
                }
            }
        }
        accepted += check(&data);
    }
    // порча мягкая: заметная часть файлов обязана читаться
    assert!(accepted > iterations() / 10, "{accepted}");
}

const VALUES: [&str; 22] = [
    "",
    "",
    "0",
    "1",
    "-0",
    "00.50",
    "2.",
    ".5",
    "-.5",
    "1e-3",
    "12345678",
    "A",
    "B",
    "C",
    "D",
    "1E+3",
    "1e-324",
    "1.23456789e-5",
    "-.12345678901234",
    "5e-324",
    "1e23",
    "9007199254740993",
];

fn number(r: &mut Rng) -> String {
    if r.one_in(2) {
        return r.pick(&VALUES).to_owned();
    }
    // короткая запись случайного f64, если она помещается: вернутся те же биты
    let x = f64::from_bits(r.bits());
    let text = format!("{x:e}");
    if x.is_finite() && text.len() <= 16 {
        text
    } else {
        format!("{}", r.bits() as i32 as f64 / 1e3)
    }
}

fn random_variant(r: &mut Rng) -> Variant {
    let chars: Vec<char> = "p+1/()*AB.5\"\\\n\t\u{1}\u{7f}\u{2028}я😀".chars().collect();
    let unknown = |r: &mut Rng| {
        let raw =
            ["-0", "1.50E+400", "[1 ,\r\n2]", "{\"\":{\"~/\":[]}}", "\"\\ud83d\\ude00\"", "null"];
        let name = ["note", "цвет", "a/b~", "\n", "Type", "\"\\"];
        let count = if r.one_in(10) { 1 + r.below(3) } else { 0 };
        let start = r.below(name.len());
        let field = |i: usize| UnknownField {
            name: name[(start + i) % name.len()].into(),
            raw: raw[(start + 5 * i) % raw.len()].into(),
        };
        (0..count).map(field).collect::<Vec<_>>()
    };
    let mut records = Vec::new();
    let extra = [0, 1, 5, 40][r.below(4)];
    for i in 0..9 + extra {
        let p = if i < 9 { Position::ALL[i] } else { Position::ALL[r.below(9)] };
        let kind = 1 + r.below(p.max_type().into()) as u8;
        let count = [0, 1, 3, 20][r.below(4)];
        let params = (0..count).map(|_| Value::parse(&number(r)).unwrap()).collect();
        let len = if kind == 21 { [0, 5, 400][r.below(3)] } else { 0 };
        let formula = (0..len).map(|_| chars[r.below(chars.len())]).collect();
        let mut record = Record::new(p, kind, i < 9, params, formula).unwrap();
        record.unknown = unknown(r);
        records.push(record);
    }
    for i in (1..records.len()).rev() {
        records.swap(i, r.below(i + 1));
    }
    let mut v = Variant::new(records).unwrap();
    v.set_title(r.pick(&["", "Реле", "\" \\ \u{85}😀"])).unwrap();
    v.set_order([None, Some(BlockOrder::RN), Some(BlockOrder::NR)][r.below(3)]);
    v.random_seed = [None, Some(0), Some(u32::MAX), Some(r.bits() as u32)][r.below(4)];
    for l in Letter::ALL {
        v.letters.set(l, NumberText::parse(&number(r)).unwrap_or_default());
    }
    v.unknown = unknown(r);
    v
}

#[test]
fn random_variants_round_trip() {
    let mut r = Rng(4);
    for _ in 0..iterations() {
        round_trips(&random_variant(&mut r));
    }
}

/// Входы, на которых небрежный разбор зависает, рекурсирует или ест память.
#[test]
fn hostile_files() {
    let good = String::from_utf8(to_v3(&Variant::default()).unwrap()).unwrap();
    let good = good.trim_end().strip_suffix('}').unwrap();
    let keys: String = (0..200_000).map(|i| format!("\"{i:x}\":1,")).collect();
    let code = |data: &str| match read(data.as_bytes(), "x.json") {
        Ok(got) => format!("{} предупреждений", got.warnings.len()),
        Err(e) => e.reason.code().to_owned(),
    };
    assert_eq!(code(&"[".repeat(4_000_000)), "too_deep");
    assert_eq!(code(&"{\"a\":".repeat(800_000)), "too_deep");
    assert_eq!(code(&"]".repeat(4_000_000)), "not_json");
    assert_eq!(code(&"\"".repeat(4_000_000)), "not_json");
    assert_eq!(code(&"\\".repeat(4_000_000)), "not_json");
    assert_eq!(code(&format!("{{\"x\": \"{}\"}}", "\\\"[".repeat(1_000_000))), "not_variant");
    let deep = |s: String| format!("{good}, \"x\": {}{s}1{}}}", "[".repeat(31), "]".repeat(31));
    assert_eq!(code(&deep(String::new())), "1 предупреждений");
    assert_eq!(code(&deep("1,".repeat(2_000_000))), "unknown_too_large");
    assert_eq!(code(&deep(format!("{},", "9".repeat(200_000)))), "1 предупреждений");
    assert_eq!(code(&format!("{good}, \"x\": {{{keys}\"\": 1}}}}")), "unknown_too_large");
    assert_eq!(code(&format!("{good}, {keys}\"\": 1}}")), "unknown_too_large");
    assert_eq!(code(&format!("{good}, {keys}\"0\": 1}}")), "duplicate_key");
    let c2 = String::from_utf8(to_control2(&Variant::default()).data).unwrap();
    let c2 = c2.trim_end().strip_suffix('}').unwrap();
    assert_eq!(code(&format!("{c2}, {keys}\"\": 1}}")), "1 предупреждений");
    let limit = "я".repeat(MAX_UNKNOWN_SIZE / 2);
    assert_eq!(code(&format!("{good}, \"x\": \"{limit}\"}}")), "unknown_too_large");
}
