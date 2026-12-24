//! Частотные расчёты вариантов набора для сверки с независимым счётом. Вход —
//! файл в формате `fixtures/variants.json` с полем `omega` (биты f64), вывод читает
//! `crates/control/scripts/freq_check.py`.
#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::disallowed_methods)]

use serde_json::{Value as Json, json};
use tay4_control::{
    Channel, Letter, LetterValues, LinearModel, NumberText, Opening, Position, Value, Variant,
};
use tay4_core::freq::{
    AxisLine, Channel as FreqChannel, Critical, Cut, Found, Gap, Outcome, Phase, Range, bandwidth,
    crossings, frequency_table, margins, peak,
};
use tay4_core::pade::PadeOrder;
use tay4_core::roots;
use tay4_core::tf::Trust;

fn variant(doc: &Json) -> Variant {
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
    for (k, t) in doc["letters"].as_object().unwrap() {
        let value = NumberText::parse(t.as_str().unwrap()).unwrap();
        v.letters.set(Letter::from_text(k).unwrap(), value);
    }
    v
}

fn bits(x: f64) -> String {
    format!("{:016x}", x.to_bits())
}

fn number<E>(x: Result<f64, E>) -> Json {
    x.map_or(Json::Null, |x| bits(x).into())
}

fn gaps(g: &[Gap]) -> Json {
    g.iter().map(|g| json!([bits(g.from), bits(g.to), format!("{:?}", g.cause)])).collect()
}

fn outcome<T>(o: &Outcome<T>, f: impl Fn(&T) -> Json) -> Json {
    let found = match &o.found {
        Found::At(v) => json!({"at": f(v)}),
        Found::Interval { from, to } => json!({"interval": [bits(*from), bits(*to)]}),
        Found::None(a) => json!({"none": format!("{a:?}")}),
    };
    json!({"found": found, "gaps": gaps(&o.gaps)})
}

fn cut(c: &Cut) -> Json {
    json!({"w": bits(c.omega), "phi": number(c.phase.degrees), "touch": c.touch})
}

fn critical(c: &Critical) -> Json {
    json!({"w": bits(c.omega), "turn": c.turn, "L": bits(c.level)})
}

/// Все частоты единичного модуля на диапазоне панели: таблица повторяется
/// правее каждой найденной частоты.
fn all_cuts(phase: &Phase<'_>) -> Json {
    let (mut from, to, mut list) = (1e-4, 1e4, Vec::new());
    loop {
        let t = frequency_table(phase, Range::new(from, to).unwrap(), &()).unwrap();
        list.push(outcome(&t.cut, cut));
        match t.cut.value() {
            Some(c) if list.len() < 4000 && c.omega * (1.0 + 1e-14) < to => {
                from = c.omega * (1.0 + 1e-14);
            }
            _ => return list.into(),
        }
    }
}

fn channel(ch: &FreqChannel, omegas: &[f64]) -> Json {
    let phase = Phase::track(ch, 1e4, &()).unwrap();
    // путь по корням: у суммы с разными задержками его нет
    let ratio = ch.ratio().unwrap().map(|(num, den)| {
        let find = |p| roots::find(p, &()).unwrap();
        Phase::from_roots(ch, &find(&num), &find(&den))
    });
    let by_roots = ratio.as_ref().and_then(Option::as_ref);
    let points: Vec<Json> = omegas
        .iter()
        .map(|&w| {
            let p = ch.at(w).unwrap();
            let f = phase.at(&p);
            json!({
                "w": bits(w),
                "code": p.code(),
                "u": number(p.nyquist().map(|z| z.re)),
                "v": number(p.nyquist().map(|z| z.im)),
                "wv": number(p.popov().map(|z| z.im)),
                "a": number(p.modulus()),
                "l": number(p.level()),
                "phi": number(f.degrees),
                "phi_roots": by_roots.map(|r| number(r.at(&p).degrees)),
                "sure": f.trust == Trust::Reliable && p.modulus_trust() == Trust::Reliable,
            })
        })
        .collect();
    let table = frequency_table(&phase, Range::TABLE, &()).unwrap();
    let panel = margins(&phase, Range::PANEL, &()).unwrap();
    let axis = crossings(&phase, Range::new(1e-4, 1e3).unwrap(), AxisLine::Real, &()).unwrap();
    let axis_points: Vec<Json> =
        phase.axis_points().iter().map(|a| json!([bits(a.omega), a.zeros, a.poles])).collect();
    json!({
        "roots": ratio.as_ref().map(Option::is_some),
        "start": phase.start(),
        "shift": phase.panel_shift(),
        "gap": phase.gap(1e4).map(|g| gaps(&[g])),
        "points": points,
        "axis_points": axis_points,
        "table": {
            "plus": outcome(&table.plus, critical),
            "minus": outcome(&table.minus, critical),
            "cut": outcome(&table.cut, cut),
        },
        "panel": {
            "cut": outcome(&panel.cut, cut),
            "critical": outcome(&panel.critical, critical),
        },
        "cuts": all_cuts(&phase),
        "axis": {
            "points": axis.points.iter().map(|c| json!([bits(c.omega), bits(c.value), c.touch])).collect::<Vec<_>>(),
            "coincidence": axis.coincidence.is_some(),
            "gaps": gaps(&axis.gaps),
        },
        "peak": peak(ch, 1e4, &()).ok().map(|o| outcome(&o, |p| json!({
            "w": bits(p.omega), "a": bits(p.value), "place": format!("{:?}", p.place),
            "m": p.ratio.map(bits),
        }))),
        "band": bandwidth(ch, 1e4, &()).ok().map(|o| outcome(&o, |&w| bits(w).into())),
    })
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let doc: Json = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for x in doc["variants"].as_array().unwrap() {
        let v = variant(x);
        let letters = LetterValues::from(&v.letters);
        let pade = PadeOrder::try_from(u32::try_from(x["pade"].as_u64().unwrap()).unwrap());
        let mut row = json!({"id": x["id"]});
        match LinearModel::build(&v, &letters, pade.unwrap()) {
            Err(e) => row["error"] = e.message().into(),
            Ok(m) => {
                // биты: разбор десятичной записи в serde_json ошибается на ulp
                let omega = |w: &Json| {
                    f64::from_bits(u64::from_str_radix(w.as_str().unwrap(), 16).unwrap())
                };
                let omegas: Vec<f64> = x["omega"].as_array().unwrap().iter().map(omega).collect();
                row["order"] = m.order().into();
                let opening = if x["openpt"] == 2 { Opening::X } else { Opening::H };
                for (pade, name) in [(false, "exact"), (true, "pade")] {
                    for (c, kind) in [(Channel::Open(opening), "open"), (Channel::Closed, "phi")] {
                        let built = if pade { m.frequency_pade(c) } else { m.frequency(c) };
                        row[name][kind] = match built {
                            Ok(ch) => channel(&ch, &omegas),
                            Err(e) => json!({"error": e.message()}),
                        };
                    }
                }
            }
        }
        println!("{row}");
    }
}
