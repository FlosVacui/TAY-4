//! Показатели качества по запросам для сверки с оракулом: вход — строки JSON,
//! ответ — строка на запрос. Числа — биты f64. Читает
//! `crates/control/scripts/quality_check.py`.
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::io::{BufRead, Write};

use serde_json::{Value as Json, json};
use tay4_control::quality::{critical_gain, steady_state};
use tay4_control::{
    BlockOrder, Letter, LetterValues, NumberText, Position, ProcessModel, Value, Variant,
};
use tay4_core::math::{cos, exp, sin};
use tay4_core::pade::PadeOrder;
use tay4_core::quality;
use tay4_core::quality::{
    Band, Basis, Critical, Curve, Indicator, LocusNode, Model, Profile, RootPoint, Steady, compat,
    step_quality,
};
use tay4_core::roots::{self, find, locus::Finder};
use tay4_core::routh::NodePoly;
use tay4_core::{Bounded, Complex, Error, Poly};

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
    v.set_order(Some(if doc["order"] == "N" { BlockOrder::NR } else { BlockOrder::RN }));
    v
}

fn number(x: &Json) -> f64 {
    f64::from_bits(u64::from_str_radix(x.as_str().unwrap(), 16).unwrap())
}

fn numbers(x: &Json) -> Vec<f64> {
    x.as_array().unwrap().iter().map(number).collect()
}

fn bits(x: f64) -> Json {
    json!(format!("{:016x}", x.to_bits()))
}

fn indicator(x: Indicator) -> Json {
    x.map_or_else(|e| json!(format!("{e:?}")), |x| json!([bits(x)]))
}

/// Сумма экспонент: предел, записи (Re p, Im p, Re c, Im c) и моменты шагов.
struct Modes(f64, Vec<[f64; 4]>, Vec<f64>);

impl Model for Modes {
    fn at(&self, t: f64) -> Option<(f64, f64)> {
        Some(self.1.iter().fold((self.0, 0.0), |s, &[pr, pi, cr, ci]| {
            let (r, a) = (exp(pr * t), pi * t);
            let y = Complex::new(cr, ci) * Complex::new(r * cos(a), r * sin(a));
            (s.0 + y.re, s.1 + (Complex::new(pr, pi) * y).re)
        }))
    }

    fn steps(&self) -> &[f64] {
        &self.2
    }
}

fn step(q: &Json) -> Json {
    let band = Band::new(number(&q["band"]));
    let modes = q["modes"].as_array().map(|m| {
        let row = |x: &Json| <[f64; 4]>::try_from(numbers(x)).unwrap();
        Modes(
            number(&q["limit"]),
            m.iter().map(row).collect(),
            q["steps"].as_array().map_or(vec![], |_| numbers(&q["steps"])),
        )
    });
    let t = numbers(&q["t"]);
    let y = modes
        .as_ref()
        .map_or_else(|| numbers(&q["y"]), |m| t.iter().map(|&t| m.at(t).unwrap().0).collect());
    let curve = Curve::new(&t, &y).unwrap();
    let steady =
        if q["limit"].is_null() { Steady::Tail } else { Steady::Exact(number(&q["limit"])) };
    let model = modes.as_ref().map(|m| m as &dyn Model);
    let s = step_quality(&curve, steady, band, model);
    // Свойства кривой без решения «установился»: так их выдаёт CONTROL 2.
    let mean = curve.tail_mean();
    let raw = mean.and_then(|mean| Profile::new(&curve, mean, None)).map_or(Json::Null, |p| {
        let (top, exit) = (p.maximum().0, p.last_exit(band.value()));
        json!({
            "yinf": bits(mean.unwrap()),
            "ymax": bits(top.value),
            "sigma": bits(100.0 * top.excess.max(0.0)),
            "tpeak": bits(p.first_peak(1e-12).map_or(top.time, |x| x.time)),
            "trise": p.first_rise(0.9).zip(p.first_rise(0.1)).map(|(b, a)| bits(b - a)),
            "tsettle": bits(exit.time),
            "settled": u8::from(p.settled(band.value(), Basis::Tail).is_ok()),
            "nosc": p.oscillations(band.value(), exit.time),
        })
    });
    json!({
        "raw": raw,
        "method": format!("{:?}", s.method),
        "by_window": s.by_window,
        "y_inf": indicator(s.y_inf),
        "y_max": indicator(s.y_max),
        "sigma": indicator(s.overshoot),
        "t_max": indicator(s.peak_time),
        "t_rise": indicator(s.rise_time),
        "t_r": indicator(s.settling_time),
        "nosc": s.oscillations.map_or_else(|e| json!(format!("{e:?}")), |n| json!(n)),
        "settled": s.settled.map_or_else(|e| json!(format!("{e:?}")), |()| json!(1)),
    })
}

fn events(q: &Critical) -> Json {
    let event = |e: &quality::Crossing| {
        json!({
            "A": bits(e.value),
            "omega": bits(e.omega),
            "direction": format!("{:?}", e.direction),
            "boundary": format!("{:?}", e.boundary()),
            "before": [e.before.right, e.before.axis],
            "after": [e.after.right, e.after.axis],
        })
    };
    json!({
        "events": q.events.iter().map(event).collect::<Vec<_>>(),
        "unresolved": q.unresolved,
        "undamped": q.undamped,
        "first": q.first().map_or_else(|e| json!(format!("{e:?}")), |c| bits(c.value)),
    })
}

fn pade(q: &Json) -> PadeOrder {
    PadeOrder::try_from(u32::try_from(q["pade"].as_u64().unwrap()).unwrap()).unwrap()
}

fn locus_nodes(q: &Json) -> Vec<LocusNode> {
    q["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            let root = |z: &Json| {
                let z = numbers(z);
                RootPoint::simple(z[0], z[1], z[2])
            };
            LocusNode {
                value: number(&n["A"]),
                roots: n["roots"].as_array().unwrap().iter().map(root).collect(),
            }
        })
        .collect()
}

/// Kкр по букве A схемы.
fn critical(q: &Json) -> Json {
    let (v, nodes) = (variant(&q["variant"]), locus_nodes(q));
    let letters = LetterValues::from(&v.letters);
    let refined = critical_gain(&v, &letters, pade(&q["variant"]), &nodes, &());
    json!({
        "main": refined.map_or_else(|e| json!(format!("{e:?}")), |r| events(&r)),
        "compat": events(&compat::critical(&nodes).unwrap()),
    })
}

/// Kкр у D(p, A) = P(p) + A·Q(p).
fn locus(q: &Json) -> Json {
    let (p, a) = (numbers(&q["P"]), numbers(&q["Q"]));
    let poly = |x: f64| {
        let c = p.iter().zip(&a).map(|(p, q)| p + x * q).collect();
        Ok::<_, Error>(Bounded::from(&Poly::new(c)?))
    };
    let system = |x: f64| poly(x).map(NodePoly::Poly);
    // корни в узлах — из запроса или методами ядра
    let nodes = if q["grid"].is_array() {
        let finder: Finder = if q["old"] == json!(true) { roots::compat::find } else { find };
        let l = roots::locus::locus(&numbers(&q["grid"]), poly, finder, &()).unwrap();
        l.values().iter().zip(l.roots()).map(|(&v, r)| LocusNode::new(v, r)).collect()
    } else {
        locus_nodes(q)
    };
    json!({
        "main": events(&quality::critical(&nodes, system, &()).unwrap()),
        "compat": events(&compat::critical(&nodes).unwrap()),
    })
}

fn steady(q: &Json) -> Json {
    let v = variant(&q["variant"]);
    let p = match ProcessModel::build(&v, &LetterValues::from(&v.letters), BlockOrder::RN) {
        Ok(p) => p,
        Err(e) => return json!({"build": e.message()}),
    };
    let s = steady_state(&p, pade(&q["variant"]), number(&q["end"]), &()).unwrap();
    json!({"y": indicator(s.output), "f": indicator(s.reference), "error": indicator(s.error)})
}

fn main() {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let q: Json = serde_json::from_str(&line.unwrap()).unwrap();
        let answer = match q["kind"].as_str().unwrap() {
            "step" => step(&q),
            "critical" => critical(&q),
            "locus" => locus(&q),
            _ => steady(&q),
        };
        writeln!(out, "{answer}").unwrap();
        out.flush().unwrap();
    }
}
