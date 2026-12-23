//! Свойства сборки, формулы, нелинейностей и воздействий на случайных входах.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use proptest::prelude::*;
use tay4_control::{
    BlockOrder, BuildError, Channel, Formula, Letter, LetterValues, LinearModel, NumberText,
    Position, ProcessModel, Record, Scalar, Side, Value, Variant, link,
};
use tay4_core::pade::PadeOrder;
use tay4_core::poly::RBig;
use tay4_core::{Bounded, Complex, Poly, U, U_DD};

fn text(v: &Value) -> String {
    v.text().to_owned()
}

/// Десятичное число с двумя знаками, как его вводят.
fn number(range: core::ops::Range<i32>) -> impl Strategy<Value = Value> {
    range.prop_map(|k| Value::parse(&format!("{}", f64::from(k) / 100.0)).unwrap())
}

/// Значение любого вида: пусто, буква, обычное и крайнее число.
fn any_value() -> impl Strategy<Value = Value> {
    prop_oneof![
        1 => Just(Value::default()),
        2 => prop::sample::select(Letter::ALL.to_vec()).prop_map(Value::from),
        6 => number(-300..1000),
        1 => (-999_i32..999, -330_i32..310)
            .prop_filter_map("вне f64", |(m, e)| Value::parse(&format!("{m}e{e}")).ok()),
        1 => Just(Value::parse("0").unwrap()),
    ]
}

fn any_formula() -> impl Strategy<Value = String> {
    prop_oneof![
        "[ -~]{0,30}",
        "[0-9pABexp.,+*/^()−·×÷ -]{0,60}",
        prop::collection::vec(
            prop::sample::select(vec![
                "p", "1", "2.5", "A", "B", "(", ")", "+", "-", "*", "/", "^2", "^", "exp(-", "p+1",
                "1e3", " ", ".5", "(p+1)", "0",
            ]),
            0..24
        )
        .prop_map(|v| v.concat()),
    ]
}

/// Любой вариант, который принимает модель: типы, параметры и буквы случайны.
fn any_variant() -> impl Strategy<Value = Variant> {
    let record = |p: Position| {
        let params = prop::collection::vec(any_value(), 0..=20);
        (1..=p.max_type(), params, any_formula()).prop_map(move |(kind, params, formula)| {
            let formula = if kind == 21 && p.is_link() { formula } else { String::new() };
            Record::new(p, kind, true, params, formula).unwrap()
        })
    };
    let [w, r, h, g, n, inf, ing, inv, inz] = Position::ALL.map(record);
    (w, r, h, g, n, inf, ing, inv, inz, prop::array::uniform4(any_value())).prop_map(
        |(w, r, h, g, n, inf, ing, inv, inz, letters)| {
            let mut v = Variant::new(vec![w, r, h, g, n, inf, ing, inv, inz]).unwrap();
            for (l, x) in Letter::ALL.into_iter().zip(&letters) {
                if let Ok(x) = NumberText::parse(&text(x)) {
                    v.letters.set(l, x);
                }
            }
            v
        },
    )
}

fn any_pade() -> impl Strategy<Value = PadeOrder> {
    prop::sample::select(PadeOrder::ALL.to_vec())
}

/// Устойчиво собираемая система: положительные постоянные времени.
fn good_system() -> impl Strategy<Value = Variant> {
    let t = || number(1..300);
    let w = prop_oneof![
        (t(), t(), t(), t()).prop_map(|(k, d, a, b)| (5, vec![k, d, a, b])),
        (t(), t(), t(), t(), t()).prop_map(|(k, x, a, b, d)| (4, vec![k, x, a, b, d])),
        (t(), t()).prop_map(|(k, a)| (3, vec![k, a])),
        (t(), t(), t()).prop_map(|(k, a, z)| (15, vec![k, a, z])),
    ];
    let r = prop_oneof![
        (t(), t()).prop_map(|(k, a)| (6, vec![k, a])),
        (t(), t(), t(), t()).prop_map(|(k, i, d, n)| (19, vec![k, i, d, n])),
        (t(), t(), t()).prop_map(|(k, a, b)| (18, vec![k, a, b])),
    ];
    let h = prop_oneof![
        (t(), t()).prop_map(|(k, d)| (20, vec![k, d])),
        t().prop_map(|a| (10, vec![a])),
        t().prop_map(|k| (1, vec![k])),
    ];
    let g = prop_oneof![
        (t(), t()).prop_map(|(k, a)| (3, vec![k, a])),
        (t(), t()).prop_map(|(k, d)| (20, vec![k, d])),
        Just((1, vec![])),
    ];
    (w, r, h, g).prop_map(|(w, r, h, g)| {
        let mut v = Variant::default();
        for (p, (kind, params)) in Position::LINKS.into_iter().zip([w, r, h, g]) {
            v.select(p, kind).unwrap();
            for (i, x) in params.into_iter().enumerate() {
                v.set_param(p, kind, i, x).unwrap();
            }
        }
        v
    })
}

fn linear(v: &Variant, pade: PadeOrder) -> Result<LinearModel, BuildError> {
    LinearModel::build(v, &LetterValues::from(&v.letters), pade)
}

/// То же звено отдельной записью на точных дробях: формулы М-B-010 (типы,
/// которые даёт `good_system`).
fn exact_link(kind: u8, p: &[RBig]) -> (Vec<RBig>, Vec<RBig>, RBig) {
    let c = |i: i32| RBig::from(i);
    let x = |i: usize| p.get(i).cloned().unwrap_or(RBig::ZERO);
    match kind {
        1 => (vec![x(0)], vec![c(1)], c(0)),
        3 => (vec![x(0)], vec![x(1), c(1)], c(0)),
        4 => (vec![x(0) * x(1), x(0)], vec![x(2) * x(3), x(2) + x(3), c(1), c(0)], x(4)),
        5 => (vec![x(0)], vec![x(2) * x(3), x(2) + x(3), c(1)], x(1)),
        6 => (vec![x(0) * x(1), x(0)], vec![c(1), c(0)], c(0)),
        10 => (vec![c(1)], vec![x(0), c(1)], c(0)),
        15 => (vec![x(0)], vec![x(1) * x(1), c(2) * x(2) * x(1), c(1)], c(0)),
        18 => (vec![x(0) * x(1), x(0)], vec![x(2), c(1)], c(0)),
        19 => {
            let f = x(2) / x(3);
            let n = vec![x(0) * x(1) * (x(2) + &f), x(0) * (x(1) + &f), x(0)];
            (n, vec![x(1) * f, x(1), c(0)], c(0))
        }
        20 => (vec![x(0)], vec![c(1)], x(1)),
        _ => panic!("тип {kind} в наборе не встречается"),
    }
}

fn exact_poly(b: &Bounded) -> Poly<RBig> {
    b.poly().to_exact()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Любой вариант, который хранит модель, собирается или получает отказ с
    /// номером MSG. Паники нет, результат конечен.
    #[test]
    fn build_never_panics(v in any_variant(), pade in any_pade(), omega in 1e-3..1e3_f64) {
        let letters = LetterValues::from(&v.letters);
        for p in Position::ALL {
            let _ = link::view(&v, p, &letters);
        }
        match linear(&v, pade) {
            Ok(m) => {
                prop_assert!(m.order() >= 1 && m.order() <= 60);
                for part in m.parts() {
                    prop_assert_eq!(part.degree(), m.order());
                    for (x, bound) in part.poly().coeffs().iter().zip(part.majorant()) {
                        prop_assert!(x.is_finite() && bound.is_finite());
                        prop_assert!(x.abs().to_f64() <= bound * (1.0 + 1e-12));
                    }
                }
                for c in Channel::ALL {
                    let _ = m.reduced(c);
                    for r in [m.response(), m.response_pade()] {
                        let _ = r.at(omega).unwrap().channel(c).unwrap().value().unwrap();
                    }
                }
            }
            Err(e) => prop_assert!(e.message().starts_with("MSG-0")),
        }
        if let Ok(m) = ProcessModel::build(&v, &letters, BlockOrder::RN) {
            let (mut s, n) = (m.signals(), m.nonlinearity());
            for input in Position::SIGNALS {
                let _ = s.value(input, omega, Side::Right);
                let _ = s.next_edge(input, omega);
            }
            let memory = n.initial_memory();
            let y = n.output(omega, &memory);
            let _ = n.output_sampled(-omega, &n.remember(omega, y, &memory));
            let _ = n.thresholds(omega, &memory);
        }
    }

    /// Проверки звеньев у двух сборок одинаковы: разные отказы возможны только
    /// из-за Паде, N, воздействий, C и D (М-B-030).
    #[test]
    fn assemblies_agree_on_links(v in good_system(), pade in any_pade()) {
        let a = linear(&v, pade).unwrap();
        let b = ProcessModel::build(&v, &LetterValues::default(), BlockOrder::RN).unwrap();
        prop_assert_eq!(a.links(), b.links());
        prop_assert_eq!((a.direct(), a.loop_gain()), (b.direct(), b.loop_gain()));
    }

    /// Пара А: многочлены против точных дробей от тех же f64. ПД-1 с ρ_вх = 0.
    #[test]
    fn polynomials_match_exact_fractions(v in good_system(), pade in any_pade()) {
        let m = linear(&v, pade).unwrap();
        let mut links = Vec::new();
        for p in Position::LINKS {
            let r = v.selected(p);
            let values: Vec<RBig> = r.params().iter().map(|x| {
                let x = NumberText::parse(x.text()).unwrap().number().value();
                RBig::try_from(x).unwrap()
            }).collect();
            let (n, d, tau) = exact_link(r.kind(), &values);
            let (mut n, mut d) = (Poly::new(n).unwrap().trim(), Poly::new(d).unwrap().trim());
            if tau != RBig::ZERO {
                let q = |tau: RBig| {
                    let c = pade.coeffs().iter().enumerate();
                    let c = c.map(|(k, &a)| RBig::try_from(a).unwrap() * tau.pow(k as isize));
                    Poly::new(c.rev().collect()).unwrap()
                };
                n = n.mul(&q(-tau.clone())).unwrap();
                d = d.mul(&q(tau)).unwrap();
            }
            links.push((n.pad_to(d.degree()).unwrap(), d));
        }
        let [(nw, dw), (nr, dr), (nh, dh), (ng, dg)] = &links[..] else { panic!("звеньев четыре") };
        let mul = |f: [&Poly<RBig>; 4]| Poly::product(&f.map(Clone::clone)).unwrap();
        let p0 = mul([dr, dw, dh, dg]);
        let pg = mul([nr, ng, dh, dw]);
        let ph = mul([nr, nw, nh, dg]);
        let pf = mul([nr, nw, dg, dh]);
        let d = p0.add(&pg).unwrap().add(&ph).unwrap();
        let cn = 8.0 * (m.order() as f64 + 1.0);
        let got = [m.parts()[0], m.parts()[1], m.parts()[2], m.parts()[3], m.characteristic()];
        for (got, want) in got.into_iter().zip([p0, pg, ph, pf, d]) {
            prop_assert_eq!(got.degree(), want.degree());
            for (k, (x, y)) in exact_poly(got).coeffs().iter().zip(want.coeffs()).enumerate() {
                let error = (x - y).to_f64().value().abs();
                prop_assert!(error <= cn * U_DD * got.majorant()[k], "{}: {error:e}", k);
            }
        }
    }

    /// Тождества 1 + W_h = Δ/(1 + RG), 1 + W_x = Δ, Φ·Δ = RW в jω — с точными
    /// запаздываниями и с Паде.
    #[test]
    fn channels_are_consistent(v in good_system(), pade in any_pade(), lg in -2.0..2.0_f64) {
        let m = linear(&v, pade).unwrap();
        let omega = tay4_core::math::exp10(lg);
        for r in [m.response(), m.response_pade()] {
            let t = r.at(omega).unwrap();
            let [h, x, phi] = Channel::ALL.map(|c| t.channel(c).unwrap());
            if h.den_is_zero || x.den_is_zero || phi.den_is_zero {
                continue;
            }
            let of = |p: &tay4_control::ChannelPoint| p.value().unwrap().unwrap().to_complex().unwrap();
            let (h, x, phi) = (of(&h), of(&x), of(&phi));
            let one = Complex::new(1.0, 0.0);
            // числители и знаменатели общие: (1 + W_h)(P₀ + P_G) = (1 + W_x)P₀ = D
            let of_input = |i| of(&t.from_input(i, BlockOrder::RN).unwrap().unwrap());
            let yg = of_input(Position::InG);
            let left = yg * (one + h);
            prop_assert!((left - one).abs() < 1e-11 * (1.0 + h.abs()) * (1.0 + yg.abs()));
            // y/z + W_h·y/g = 0
            let zero = of_input(Position::InZ) + h * yg;
            prop_assert!(zero.abs() < 1e-11 * (1.0 + h.abs()) * (1.0 + yg.abs()));
            prop_assert!(x.is_finite() && phi.is_finite());
        }
    }

    /// Значение по звеньям и по многочленам без запаздываний — одно число.
    #[test]
    fn links_and_polynomials_agree(k in number(1..300), t in number(1..300), lg in -2.0..2.0_f64) {
        let mut v = Variant::default();
        for (p, kind, params) in [
            (Position::W, 5, vec![k.clone(), Value::default(), t.clone(), k.clone()]),
            (Position::R, 6, vec![k.clone(), t.clone()]),
            (Position::G, 3, vec![t, k]),
        ] {
            v.select(p, kind).unwrap();
            for (i, x) in params.into_iter().enumerate() {
                v.set_param(p, kind, i, x).unwrap();
            }
        }
        let m = linear(&v, PadeOrder::P4).unwrap();
        let omega = tay4_core::math::exp10(lg);
        let (a, b) = (m.response().at(omega).unwrap(), m.response_pade().at(omega).unwrap());
        for c in Channel::ALL {
            let of = |t: &tay4_control::JwTerms| t.channel(c).unwrap().value().unwrap().unwrap();
            let (x, y) = (of(&a).to_complex().unwrap(), of(&b).to_complex().unwrap());
            prop_assert!((x - y).abs() <= 8.0 * U * x.abs(), "{c:?}: {x:?} {y:?}");
        }
    }

    /// Буква с тем же значением даёт ту же систему, что число.
    #[test]
    fn letter_equals_number(v in good_system(), pade in any_pade()) {
        let mut with_letters = v.clone();
        for (p, l) in [(Position::W, Letter::A), (Position::R, Letter::B)] {
            let r = v.selected(p);
            let value = NumberText::parse(r.params()[0].text()).unwrap();
            with_letters.set_param(p, r.kind(), 0, l.into()).unwrap();
            with_letters.letters.set(l, value);
        }
        prop_assert_eq!(linear(&with_letters, pade), linear(&v, pade));
        prop_assert_eq!(with_letters.letter_use().ab_links, 3);
    }

    /// Формула и звено типа 5 — одна и та же система до бита.
    #[test]
    fn formula_equals_typed_link(k in 1..300_u32, tau in 1..300_u32, t in 1..300_u32) {
        let f = |x: u32| format!("{}", f64::from(x) / 100.0);
        let mut v = Variant::default();
        v.set_param(Position::R, 1, 0, Value::parse("1").unwrap()).unwrap();
        let mut typed = v.clone();
        typed.select(Position::W, 5).unwrap();
        for (i, x) in [f(k), f(tau), f(t), "0".into()].iter().enumerate() {
            typed.set_param(Position::W, 5, i, Value::parse(x).unwrap()).unwrap();
        }
        v.select(Position::W, 21).unwrap();
        let formula = format!("{}*exp(-{}p)/({}p+1)", f(k), f(tau), f(t));
        v.set_formula(Position::W, &formula).unwrap();
        prop_assert_eq!(linear(&v, PadeOrder::P6), linear(&typed, PadeOrder::P6));
    }

    /// Разбор любой строки не паникует, место ошибки — внутри строки.
    #[test]
    fn formula_parser_is_total(t in any_formula(), a in -3.0..3.0_f64) {
        let len = t.chars().count();
        let a = Scalar::try_from(a).unwrap();
        let e = match Formula::parse(&t).and_then(|f| f.eval(a, a)) {
            Ok(v) => {
                prop_assert!(v.num.degree() <= 60 && v.den.degree() <= 60);
                prop_assert!(v.den.coeffs()[0].to_f64() > 0.0 && v.tau >= 0.0);
                return Ok(());
            }
            Err(e) => e,
        };
        prop_assert!(e.position.is_none_or(|p| (1..=len + 1).contains(&p)), "{t:?}: {e:?}");
    }

    /// Нормализация ввода: повтор ничего не меняет, число то же, строка — не
    /// длиннее 16 знаков.
    #[test]
    fn entry_is_idempotent(t in "-?[0-9]{0,6}[.,]?[0-9]{0,8}(e[+-]?[0-9]{1,3})?") {
        if let Ok(v) = NumberText::entry(&t) {
            prop_assert!(v.text().chars().count() <= 16);
            let again = NumberText::entry(v.text()).unwrap();
            prop_assert_eq!(again.text(), v.text());
            prop_assert_eq!(again.number().value(), v.number().value());
            prop_assert_eq!(again.number().exact(), v.number().exact());
            // точная дробь округляется в то же f64
            prop_assert_eq!(v.number().exact().to_f64().value(), v.number().value());
        }
    }

    /// Произвольная строка поля: место ошибки — от 1 до длины + 1.
    #[test]
    fn entry_error_is_inside(t in "[ -~]{0,20}") {
        if let Err(e) = Value::entry(&t) {
            prop_assert!((1..=17).contains(&e.position), "{t:?}");
        }
    }

    /// Воздействия: пределы сторон совпадают вдали от границ, а сигнал не
    /// зависит от порядка запросов.
    #[test]
    fn signals_have_consistent_sides(
        kind in 1_u8..=10,
        p in prop::array::uniform3(number(1..300)),
        times in prop::collection::vec(0.0..20.0_f64, 1..12),
    ) {
        let mut v = Variant::default();
        v.select(Position::W, 13).unwrap();
        v.select(Position::InF, kind).unwrap();
        for (i, x) in p.into_iter().enumerate() {
            v.set_param(Position::InF, kind, i, x).unwrap();
        }
        let m = ProcessModel::build(&v, &LetterValues::default(), BlockOrder::RN).unwrap();
        let (mut forward, mut backward) = (m.signals(), m.signals());
        let at = |s: &mut tay4_control::Signals, t: f64| {
            [Side::Left, Side::At, Side::Right].map(|side| s.value(Position::InF, t, side).unwrap())
        };
        let a: Vec<_> = times.iter().map(|&t| at(&mut forward, t)).collect();
        let b: Vec<_> = times.iter().rev().map(|&t| at(&mut backward, t)).collect();
        prop_assert!(a.iter().eq(b.iter().rev()));
        for (&t, x) in times.iter().zip(&a) {
            if let Some(edge) = forward.next_edge(Position::InF, t).unwrap().map(|e| e.time) {
                prop_assert!(edge > t);
                let y = at(&mut forward, edge);
                // между t и границей уровень один (у типа 7 — рост)
                if kind != 7 {
                    prop_assert_eq!(y[0], x[2], "тип {}, t = {}, граница {}", kind, t, edge);
                }
            }
        }
    }
}
