//! Частотные окна `fixtures/delphi` против `tay4_core::freq` (пара Б): `lah`,
//! `lah11`, `nyq`, `ach`, срез и запас панели `freqq`.
//!
//! Допуск — ПД-1 с грубой границей S_p, как в `tools/fixtures_check.py`. Точный
//! счёт, причуды и таблица частот — в `scripts/freq_check.py`.
#![allow(clippy::unwrap_used, clippy::disallowed_methods, missing_docs)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde_json::Value as Json;
use tay4_control::{
    Channel, Letter, LetterValues, LinearModel, NumberText, Opening, Position, Value, Variant,
};
use tay4_core::freq::{Channel as FreqChannel, Phase, Point, Range, margins};
use tay4_core::math::exp10;
use tay4_core::pade::PadeOrder;
use tay4_core::roots;
use tay4_core::tf::Trust;
use tay4_core::{U, U_DD};

/// Единица округления Extended.
const U_EXT: f64 = 1.0 / 18_446_744_073_709_551_616.0;

type Column = BTreeMap<String, f64>;

struct Fixture {
    id: String,
    variant: Variant,
    pade: PadeOrder,
    opening: Opening,
    /// (окно, величина) → аргумент → значение в f64.
    values: BTreeMap<(String, String), Column>,
    quirks: Vec<(String, String)>,
}

fn load(text: &str) -> Fixture {
    let doc: Json = serde_json::from_str(text).unwrap();
    let input = &doc["input"];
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
    let (mut values, mut quirks) = (BTreeMap::new(), Vec::new());
    for row in doc["values"].as_array().unwrap() {
        let key = |k: &str| row[k].as_str().unwrap().to_owned();
        if !["lah", "lah11", "nyq", "ach", "freqq"].contains(&row["window"].as_str().unwrap()) {
            continue;
        }
        let name = (key("window"), key("quantity"));
        if !row["quirk"].is_null() {
            quirks.push(name.clone());
        }
        // 21 знак десятичной записи: разбор Rust округляет верно
        let number = |x: &Json| match x.as_str() {
            Some(t) => t.parse().unwrap(),
            None => x.as_f64().unwrap(),
        };
        let list = if row["dec"].is_null() { &row["int"] } else { &row["dec"] };
        let args = row["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_owned());
        values.insert(name, args.zip(list.as_array().unwrap().iter().map(number)).collect());
    }
    Fixture {
        id: doc["id"].as_str().unwrap().to_owned(),
        variant: v,
        pade: PadeOrder::try_from(u32::try_from(input["pade"].as_u64().unwrap()).unwrap()).unwrap(),
        opening: if input["openpt"] == 2 { Opening::X } else { Opening::H },
        values,
        quirks,
    }
}

/// Канал с тем, что нужно допуску.
struct Checked<'a> {
    ch: &'a FreqChannel,
    phase: Phase<'a>,
    order: f64,
    delay: f64,
}

impl<'a> Checked<'a> {
    fn new(ch: &'a FreqChannel, m: &LinearModel, delay: f64) -> Self {
        let phase = Phase::track(ch, 1e4, &()).unwrap();
        Self { ch, phase, order: m.order() as f64, delay }
    }

    /// Относительная ошибка |W| пары Б, она же — ошибка угла, рад.
    fn relative(&self, p: &Point, x: f64) -> f64 {
        let omega = p.omega();
        // чувствительность к самой частоте
        let near = |k: f64| self.ch.at(omega * (1.0 + k)).unwrap().value();
        let slope = match (near(1e-6), near(-1e-6)) {
            (Ok(a), Ok(b)) => {
                let r = a.div(&b).unwrap().to_complex().unwrap();
                (r.re - 1.0).abs().max(r.im.abs()) / 2e-6
            }
            _ => 0.0,
        };
        // lg ω округлён до f64: u·|x|·ln 10, и сама степень — до 1 ulp
        let rounded = 2.0 + 2.31 * x.abs();
        let inputs = 16.0 + self.order * (1.0 + 2.31 * x.abs()) + omega * self.delay;
        (U + U_EXT) * inputs + p.error() * (1.0 + U_EXT / U_DD) + rounded * U * slope
    }
}

struct Tally {
    checked: usize,
    worst: f64,
}

impl Tally {
    fn near(&mut self, got: f64, want: f64, tolerance: f64, what: &str) {
        let error = (got - want).abs();
        assert!(error <= tolerance, "{what}: {got} ≠ {want}, {error:e} > {tolerance:e}");
        self.checked += 1;
        self.worst = self.worst.max(error / tolerance);
    }
}

fn window(x: &Fixture, t: &mut Tally, win: &str, grid: &str, c: &Checked<'_>) {
    let get = |q: &str| x.values.get(&(win.to_owned(), q.to_owned()));
    let (Some(codes), Some(xs)) = (get("code"), x.values.get(&(grid.to_owned(), "x".to_owned())))
    else {
        return;
    };
    for (arg, &lg) in xs {
        let p = c.ch.at(exp10(lg)).unwrap();
        if codes[arg] != 0.0 || p.code() != 0 {
            continue;
        }
        let e = c.relative(&p, lg);
        let what = format!("{} {win}[{arg}]", x.id);
        let mut one = |q: &str, got: f64, tolerance: f64| {
            if let Some(&want) = get(q).and_then(|v| v.get(arg)) {
                t.near(got, want, tolerance, &format!("{what} {q}"));
            }
        };
        let level = p.level().unwrap();
        let (z, size) = (p.nyquist().unwrap(), p.modulus().unwrap());
        one("L", level, 4.0 * U * level.abs() + 8.686 * (4.0 * U + e));
        // фаза 1.1 — по корням Бэрстоу, около 12 цифр (tolerances.md, раздел 6)
        let phi = c.phase.at(&p).degrees.unwrap();
        let method = if win == "lah11" { 1e-6 } else { 0.0 };
        one("phi", phi, 4.0 * U * phi.abs() + 57.3 * e + method);
        let t = (4.0 * U + e) * size;
        one("A", size, t);
        one("re", z.re, t);
        one("im", z.im, t);
        one("pre", z.re, t);
        one("pim", p.popov().unwrap().im, t * p.omega());
    }
}

fn paths() -> Vec<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/delphi");
    let mut paths: Vec<_> = fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).collect();
    paths.sort();
    paths
}

/// М-E-005 на корнях `core::roots`: у каждого канала набора, где путь по корням
/// есть, фаза та же до бита, что у продолжения. Отказ — только с причиной.
#[test]
fn phase_by_roots_is_the_same() {
    let (mut used, mut refused, mut points) = (0, 0, 0);
    for path in paths() {
        let x = load(&fs::read_to_string(path).unwrap());
        let letters = LetterValues::from(&x.variant.letters);
        let Ok(m) = LinearModel::build(&x.variant, &letters, x.pade) else { continue };
        let channels = [Channel::Open(x.opening), Channel::Closed]
            .into_iter()
            .flat_map(|c| [m.frequency(c), m.frequency_pade(c)]);
        for (i, ch) in channels.enumerate() {
            let Ok(ch) = ch else { continue };
            let Some((num, den)) = ch.ratio().unwrap() else { continue };
            let what = format!("{} канал {i}", x.id);
            let (num, den) = (roots::find(&num, &()).unwrap(), roots::find(&den, &()).unwrap());
            let track = Phase::track(&ch, 1e4, &()).unwrap();
            let Some(f) = Phase::from_roots(&ch, &num, &den) else {
                let mut groups = num.groups().iter().chain(den.groups());
                let cause = groups.any(|g| g.radius >= 0.05 * g.center.re.abs());
                assert!(cause, "{what}: отказ без причины");
                refused += 1;
                continue;
            };
            assert_eq!(
                (f.start(), f.panel_shift()),
                (track.start(), track.panel_shift()),
                "{what}"
            );
            used += 1;
            for k in 0..=400 {
                let p = ch.at(exp10(0.02 * f64::from(k) - 4.0)).unwrap();
                let (a, b) = (f.at(&p), track.at(&p));
                assert_eq!(a, b, "{what} ω = {}", p.omega());
                points += usize::from(a.trust == Trust::Reliable);
            }
        }
    }
    println!("по корням {used} каналов, {points} точек; отказов {refused}");
    assert!(used > 900 && points > 300_000, "{used} {points}");
}

#[test]
fn frequency_windows() {
    let mut t = Tally { checked: 0, worst: 0.0 };
    for path in paths() {
        let x = load(&fs::read_to_string(path).unwrap());
        // C и D в линейной сборке: у Delphi своя система (DISCREPANCIES.md)
        if matches!(x.id.as_str(), "X031" | "X032") {
            continue;
        }
        let letters = LetterValues::from(&x.variant.letters);
        let Ok(m) = LinearModel::build(&x.variant, &letters, x.pade) else { continue };
        let delay: f64 = m.links().iter().map(|l| l.delay()).sum();
        let open = Channel::Open(x.opening);
        if let Ok(ch) = m.frequency(open) {
            let c = Checked::new(&ch, &m, delay);
            window(&x, &mut t, "lah", "lah", &c);
            window(&x, &mut t, "nyq", "nyq", &c);
            let panel = margins(&c.phase, Range::PANEL, &()).unwrap();
            let wanted = |q: &str| {
                let key = ("freqq".to_owned(), q.to_owned());
                let v = x.values.get(&key).filter(|_| !x.quirks.contains(&key))?;
                v.get("-").copied()
            };
            if let (Some(w), Some(gamma)) = (wanted("wcut"), wanted("pm")) {
                let cut = panel.cut.value().unwrap();
                // бисекция панели: 50 шагов по lg ω
                t.near(cut.omega, w, 1e-11 * w, &format!("{} wcut", x.id));
                t.near(cut.phase_margin().unwrap(), gamma, 1e-8, &format!("{} pm", x.id));
            }
        }
        if let Ok(ch) = m.frequency_pade(open) {
            window(&x, &mut t, "lah11", "lah", &Checked::new(&ch, &m, 0.0));
        }
        if let Ok(ch) = m.frequency(Channel::Closed) {
            window(&x, &mut t, "ach", "ach", &Checked::new(&ch, &m, delay));
        }
    }
    println!("{} значений, худшее отношение к допуску {:.3}", t.checked, t.worst);
    assert!(t.checked > 40_000, "{}", t.checked);
}
