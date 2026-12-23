//! Сборка вариантов набора для сверки с оракулом: биты многочленов и значения
//! в jω. Вход — файл в формате `fixtures/variants.json`, читает вывод
//! `crates/control/scripts/scheme_check.py`.
#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::disallowed_methods)]

use serde_json::{Value as Json, json};
use tay4_control::{
    BlockOrder, Channel, ChannelPoint, Letter, LetterValues, LinearModel, NumberText, Opening,
    Position, Trust, Value, Variant,
};
use tay4_core::pade::PadeOrder;
use tay4_core::poly::Scaled;
use tay4_core::{Bounded, Dd};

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

fn pair(x: Dd) -> Json {
    json!([bits(x.hi()), bits(x.lo())])
}

fn poly(b: &Bounded) -> Json {
    b.poly().coeffs().iter().map(|&x| pair(x)).collect()
}

fn scaled(z: &Scaled) -> Json {
    json!([pair(z.mantissa().re), pair(z.mantissa().im), z.exponent()])
}

fn point(p: &ChannelPoint) -> Json {
    json!({
        "value": p.value().unwrap().as_ref().map(scaled),
        "num_zero": p.num_is_zero,
        "den_zero": p.den_is_zero,
        "phase": p.phase == Trust::Reliable,
        "modulus": p.modulus == Trust::Reliable,
    })
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let doc: Json = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for x in doc["variants"].as_array().unwrap() {
        let v = variant(x);
        let letters = LetterValues::from(&v.letters);
        let pade = PadeOrder::try_from(u32::try_from(x["pade"].as_u64().unwrap()).unwrap());
        let row = match LinearModel::build(&v, &letters, pade.unwrap()) {
            Err(e) => json!({"id": x["id"], "error": e.message(), "reason": format!("{e:?}")}),
            Ok(m) => {
                let opening = if x["openpt"] == 2 { Opening::X } else { Opening::H };
                let (num, den) = m.channel(Channel::Open(opening)).unwrap();
                let [.., pf] = m.parts();
                let (exact, compat) = (m.response(), m.response_pade());
                let points: Vec<_> = x["omega"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|w| {
                        let w = w.as_f64().unwrap();
                        let (a, b) = (exact.at(w).unwrap(), compat.at(w).unwrap());
                        let of = |t: &tay4_control::JwTerms| -> Vec<Json> {
                            Channel::ALL.iter().map(|&c| point(&t.channel(c).unwrap())).collect()
                        };
                        let inputs: Vec<_> = [BlockOrder::RN, BlockOrder::NR]
                            .iter()
                            .map(|&o| point(&a.from_input(Position::InV, o).unwrap().unwrap()))
                            .collect();
                        json!({"omega": bits(w), "exact": of(&a), "pade": of(&b), "v": inputs})
                    })
                    .collect();
                json!({
                    "id": x["id"],
                    "order": m.order(),
                    "P13DC": poly(&num),
                    "P14B0": poly(&den),
                    "P1584": poly(m.characteristic()),
                    "P1658": poly(pf),
                    "tau": m.links().iter().map(|t| bits(t.delay())).collect::<Vec<_>>(),
                    "krg": pair(m.loop_gain()),
                    "points": points,
                })
            }
        };
        println!("{row}");
    }
}
