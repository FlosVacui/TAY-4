use super::*;
use crate::error::RangeReason;
use crate::testing::{bad_positions, close, f, letters, linear, process, variant};
use Position::{G, H, R, W};

/// Звено в позиции H: числитель и знаменатель без выравнивания, τ.
fn tf(kind: u8, texts: &[&str]) -> (Vec<f64>, Vec<f64>, f64) {
    let v = variant(&[(H, kind, texts)]);
    let tf = build(v.selected(H), &LetterValues::default(), Substitution::Linear, None).unwrap();
    (f(tf.num().coeffs()), f(tf.den().coeffs()), tf.delay())
}

#[track_caller]
fn check(kind: u8, texts: &[&str], num: &[f64], den: &[f64]) {
    let (n, d, tau) = tf(kind, texts);
    close(&n, num);
    close(&d, den);
    assert_eq!(tau, 0.0);
}

#[test]
fn m_b_010_all_types() {
    check(1, &["2.5"], &[2.5], &[1.0]);
    check(3, &["3", "2"], &[3.0], &[2.0, 1.0]);
    check(4, &["2", "3", "0.5", "4"], &[6.0, 2.0], &[2.0, 4.5, 1.0, 0.0]);
    check(5, &["2", "0", "0.5", "4"], &[2.0], &[2.0, 4.5, 1.0]);
    check(6, &["2", "0.5"], &[1.0, 2.0], &[1.0, 0.0]);
    check(7, &["1", "0.5", "2", "0.3"], &[0.6, 2.3, 1.0], &[0.5, 1.0, 0.0]);
    check(8, &["3", "1", "0.7", "0.4", "0"], &[3.0], &[0.49, 1.05, 1.56, 1.0, 0.0]);
    check(
        9,
        &["1.5", "0", "0.4", "0.2", "1", "0.8", "0.5"],
        &[0.12, 0.9, 1.5],
        &[0.64, 1.44, 1.8, 1.0],
    );
    check(10, &["4"], &[1.0], &[4.0, 1.0]);
    check(11, &["4"], &[1.0, 0.0], &[4.0, 1.0]);
    let p12 = [
        "2", "0", "0", "0", "0", "0", "0", "1", "2", "3", "0", "0", "0", "0", "0", "0", "4", "5",
        "6", "7",
    ];
    check(12, &p12, &[2.0, 4.0, 6.0], &[4.0, 5.0, 6.0, 7.0]);
    check(13, &["3"], &[3.0], &[1.0, 0.0, 0.0]);
    check(14, &["3", "2"], &[3.0, 0.0], &[2.0, 1.0]);
    check(15, &["3", "2", "0.5"], &[3.0], &[4.0, 2.0, 1.0]);
    check(16, &["3", "2"], &[3.0], &[4.0, 0.0, 1.0]);
    check(17, &["3", "2"], &[-6.0, 3.0], &[2.0, 1.0]);
    check(18, &["3", "2", "0.5"], &[6.0, 3.0], &[0.5, 1.0]);
    check(20, &["3"], &[3.0], &[1.0]);
}

#[test]
fn m_b_010_delay_parameter() {
    let cases: [(u8, &[&str]); 5] = [
        (4, &["1", "1", "1", "1", "0.3"]),
        (5, &["1", "0.3", "1", "1"]),
        (8, &["1", "1", "1", "1", "0.3"]),
        (9, &["1", "0.3", "1", "1", "1", "1", "1"]),
        (20, &["1", "0.3"]),
    ];
    for (kind, p) in cases {
        assert_eq!(tf(kind, p).2, 0.3, "тип {kind}");
    }
}

#[test]
fn m_b_011_real_pid() {
    check(2, &["2", "0.5", "0.25", "0.1"], &[0.45, 2.05, 0.5], &[0.1, 1.0, 0.0]);
    check(2, &["2", "0.5", "0", "9"], &[2.0, 0.5], &[1.0, 0.0]);
    check(2, &["2", "0", "0", "9"], &[2.0], &[1.0]);
    check(2, &["2", "0", "0.25", "0.1"], &[0.45, 2.0], &[0.1, 1.0]);
    // UC-09
    check(2, &["0.762", "0.56485"], &[0.762, 0.56485], &[1.0, 0.0]);
    // Порог η: ОМ-B-4
    check(2, &["2", "0.99e-10"], &[2.0], &[1.0]);
    check(2, &["2", "1e-10"], &[2.0, 1e-10], &[1.0, 0.0]);
    check(2, &["2", "1", "-0.99e-10", "1"], &[2.0, 1.0], &[1.0, 0.0]);
    check(2, &["2", "1", "1e-10", "1"], &[2.000_000_000_1, 3.0, 1.0], &[1.0, 1.0, 0.0]);
}

#[test]
fn m_b_011_noise_is_zero() {
    // n₀ = K₁T + K₃ — шум округления
    check(2, &["3", "1", "-0.3", "0.1"], &[3.1, 1.0], &[0.1, 1.0, 0.0]);
    for (k1, t, k3) in [
        ("7", "0.1", "-0.7"),
        ("3", "0.7", "-2.1"),
        ("6", "0.05", "-0.3"),
        ("0.07", "0.1", "-0.007"),
    ] {
        let (n, d, _) = tf(2, &[k1, "1", k3, t]);
        assert_eq!((n.len(), d.len()), (2, 3), "{k1}, {t}, {k3}");
    }
    // n₁ = K₁ + K₂T
    check(2, &["-0.3", "3", "1", "0.1"], &[0.97, 0.0, 3.0], &[0.1, 1.0, 0.0]);
}

#[test]
fn m_b_011_noise_threshold_counts_both_terms() {
    // K₁T = 1, K₃ = −(1 − 3·2⁻⁵⁰): шум 3·2⁻⁵⁰ между порогами ε₀·1 и ε₀·2 (R-5.2-7)
    let v = variant(&[(H, 2, &["1", "1", "A", "1"])]);
    let at = |k3: f64| {
        let x = LetterValues { a: Scalar::try_from(k3).unwrap(), ..LetterValues::default() };
        let tf = build(v.selected(H), &x, Substitution::Linear, None).unwrap();
        tf.num().degree()
    };
    let unit = tay4_core::math::ldexp(1.0, -50);
    assert_eq!(at(-(1.0 - 3.0 * unit)), 1);
    assert_eq!(at(-(1.0 - 5.0 * unit)), 2);
}

#[test]
fn m_b_011_letter_of_the_same_link() {
    // Буква в K₂ и K₃ со значением 0 порядок не снижает (Q-029)
    let of = |texts: &[&str], r: &[&str]| {
        let v = variant(&[(H, 2, texts), (R, 2, r)]);
        let tf = build(v.selected(H), &letters(["0", "0", "0", "0"]), Substitution::Linear, None)
            .unwrap();
        (f(tf.num().coeffs()), f(tf.den().coeffs()))
    };
    let r = ["1", "1", "1", "1"];
    assert_eq!(of(&["2", "A", "0", "0.1"], &r), (vec![2.0, 0.0], vec![1.0, 0.0]));
    assert_eq!(of(&["2", "0", "B", "0.5"], &r), (vec![1.0, 2.0], vec![0.5, 1.0]));
    assert_eq!(of(&["2", "C", "0", "0"], &r), (vec![2.0, 0.0], vec![1.0, 0.0]));
    // Буква у R на H не влияет
    assert_eq!(of(&["2", "0", "0", "0.1"], &["1", "A", "A", "1"]), (vec![2.0], vec![1.0]));
}

#[test]
fn m_b_012_filtered_pid() {
    check(19, &["2", "0.5", "0.1", "10"], &[0.11, 1.02, 2.0], &[0.005, 0.5, 0.0]);
    // Td = 0: ПИ, N не важно
    check(19, &["2", "0.5", "0", "-1"], &[1.0, 2.0], &[0.5, 0.0]);
    let bad = |p: &[&str]| {
        let e = linear(&[(W, 3, &["1", "1"]), (R, 19, p)], PadeOrder::P4).unwrap_err();
        assert_eq!(bad_positions(&e), [R]);
        e.elements()[0].param.unwrap()
    };
    assert_eq!(bad(&["1", "1", "1", "0"]), 3);
    assert_eq!(bad(&["1", "1", "1", "-2"]), 3);
    // Ti = 0: знаменатель нулевой
    assert_eq!(bad(&["1", "0", "0", "1"]), 1);
}

#[test]
fn m_b_014_letters() {
    let v = variant(&[(H, 3, &["1", "A"]), (G, 3, &["C", "B"])]);
    let x = letters(["0.5", "2", "7", "9"]);
    let of = |p, mode| {
        let tf = build(v.selected(p), &x, mode, None).unwrap();
        (f(tf.num().coeffs()), f(tf.den().coeffs()))
    };
    for mode in [Substitution::Linear, Substitution::Process] {
        assert_eq!(of(H, mode), (vec![1.0], vec![0.5, 1.0]));
    }
    // C и D — только в сборке «звенья» (ОВ-А-8)
    assert_eq!(of(G, Substitution::Linear), (vec![0.0], vec![2.0, 1.0]));
    assert_eq!(of(G, Substitution::Process), (vec![7.0], vec![2.0, 1.0]));
    let v = variant(&[(H, 1, &["D"])]);
    let tf = build(v.selected(H), &x, Substitution::Process, None).unwrap();
    assert_eq!(f(tf.num().coeffs()), [9.0]);
}

const LAG: Cell = (W, 3, &["1", "1"]);
type Cell = crate::testing::Cell<'static>;

fn refusal(cells: &[Cell]) -> BuildError {
    let linear = linear(cells, PadeOrder::P4).unwrap_err();
    assert_eq!(process(cells).unwrap_err(), linear, "сборки не согласованы");
    linear
}

fn bad(cells: &[Cell], letters: &[Position]) {
    assert_eq!(bad_positions(&refusal(cells)), letters, "{cells:?}");
}

#[test]
fn m_b_030_bad_links() {
    // Вариант по умолчанию и статическое W
    bad(&[], &[W]);
    bad(&[(W, 1, &["2"])], &[W]);
    // Не строго правильные в W; тип 6 при T = 0 — это K/p, звено верное
    for kind in [2, 6, 7, 11, 14, 17, 18, 19] {
        bad(&[(W, kind, &["1", "1", "1", "1"])], &[W]);
    }
    bad(&[(W, 20, &["1", "1"])], &[W]);
    assert!(linear(&[(W, 6, &["1", "0"])], PadeOrder::P4).is_ok());
    // R типа 3 с T = 0 — усиление; тип 11 с T = 0 — p/1, неверен везде
    assert!(linear(&[LAG, (R, 3, &["1", "0"])], PadeOrder::P4).is_ok());
    for p in [R, H, G] {
        bad(&[LAG, (p, 11, &["0"])], &[p]);
        // Все aᵢ типа 12 — нули (аудит A9)
        bad(&[LAG, (p, 12, &["1"])], &[p]);
    }
    bad(&[(W, 12, &["1", "1"])], &[W]);
    bad(&[LAG, (R, 2, &["1", "1", "1", "0"])], &[R]);
    // Отрицательное запаздывание
    bad(&[(W, 5, &["1", "-1", "1", "1"])], &[W]);
    bad(&[LAG, (R, 20, &["1", "-1"])], &[R]);
    // Список копится по порядку W, R, H, G
    bad(&[(G, 12, &["1"]), (H, 11, &["0"]), (R, 11, &["0"])], &[W, R, H, G]);
}

#[test]
fn m_b_020_delay_in_r() {
    let delay = |kind, param| BuildError::DelayInR(BadElement { position: R, kind, param });
    let r = |tau: &'static [&str]| linear(&[LAG, (R, 20, tau)], PadeOrder::P4);
    assert_eq!(r(&["1", "0.1"]), Err(delay(20, Some(1))));
    assert_eq!(r(&["1", "1e-10"]), Err(delay(20, Some(1))));
    assert!(r(&["1", "0.99e-10"]).is_ok() && r(&["1", "-0.5e-10"]).is_ok());
    assert_eq!(
        r(&["1", "-1e-10"]),
        Err(BuildError::BadElements(vec![BadElement { position: R, kind: 20, param: Some(1) }]))
    );
    assert_eq!(refusal(&[LAG, (R, 21, &["exp(-0.1p)"])]), delay(21, None));
    // MSG-008 прерывает сборку раньше накопленного MSG-007
    assert_eq!(refusal(&[(R, 20, &["1", "1"])]), delay(20, Some(1)));
}

#[test]
fn m_b_040_seniority_of_refusals() {
    let place = |position, kind| Some(BadElement { position, kind, param: None });
    let range = |position, kind| BuildError::Range {
        link: place(position, kind),
        reason: RangeReason::TooSmall,
    };
    // T₁² = 10⁻³²⁰: MSG-042 при W, «G» не выдаётся
    let tiny: Cell = (W, 8, &["1", "1", "1e-160", "0.5"]);
    assert_eq!(refusal(&[tiny, (G, 12, &["1"])]), range(W, 8));
    // MSG-042 у G старше накопленного «W»
    assert_eq!(refusal(&[(W, 1, &["1"]), (G, 15, &["1", "1e-160", "1"])]), range(G, 15));
    assert_eq!(refusal(&[(W, 21, &["1/(1e-160p+1)^2"])]), range(W, 21));
    let big: Cell = (W, 15, &["1", "1e200", "1"]);
    let overflow = BuildError::Range { link: place(W, 15), reason: RangeReason::Overflow };
    assert_eq!(refusal(&[big]), overflow);
    // MSG-012 тоже прерывает сразу
    let e = refusal(&[(W, 1, &["1"]), (H, 21, &["1/"])]);
    assert_eq!(e.message(), "MSG-012");
    assert!(matches!(e, BuildError::Formula { link: H, .. }));
    // Накопленный MSG-007 старше отказа K∞ шага 4
    let extreme: Cell = (G, 3, &["1e-300", "1"]);
    bad(&[(W, 1, &["1"]), extreme], &[W]);
}

#[test]
fn m_b_030_formula_degree_with_pade() {
    let w = |tail: &str| {
        let v = variant(&[(W, 21, &[&format!("1/(1+p)^60{tail}")])]);
        LinearModel::build(&v, &LetterValues::default(), PadeOrder::P4)
    };
    use crate::linear::LinearModel;
    // τ = 0: степень 60 допустима, Паде не подставляется
    assert_eq!(w("").unwrap().order(), 60);
    let e = w("*exp(-0.5p)").unwrap_err();
    let error = FormulaError { reason: FormulaReason::PadeDegreeTooHigh, position: None };
    assert_eq!(e, BuildError::Formula { link: W, error });
    // Сборка «звенья»: те же 60 состояний допустимы
    let p = process(&[(W, 21, &["1/(1+p)^60*exp(-0.5p)"])]).unwrap();
    assert_eq!((p.order(), p.links()[0].delay()), (60, 0.5));
    // 56 + 4 = 60
    assert_eq!(linear(&[(W, 21, &["1/(1+p)^56*exp(-p)"])], PadeOrder::P4).unwrap().order(), 60);
    // Итоговая степень 61 — отказ разбора
    let e = refusal(&[(W, 21, &["1/(1+p)^61"])]);
    let error = FormulaError { reason: FormulaReason::DegreeTooHigh, position: None };
    assert_eq!(e, BuildError::Formula { link: W, error });
}

#[test]
fn m_b_032_order() {
    assert_eq!(system_order([1, 0, 0, 0]), Ok(()));
    assert_eq!(system_order([0; 4]), Err(BuildError::ZeroOrder));
    assert_eq!(system_order([60, 0, 0, 0]), Ok(()));
    assert_eq!(system_order([30, 11, 10, 10]), Err(BuildError::OrderTooHigh { order: 61 }));
    assert_eq!(
        refusal(&[(W, 21, &["1/(1+p)^60"]), (R, 3, &["1", "1"])]),
        BuildError::OrderTooHigh { order: 61 }
    );
}

#[test]
fn m_b_030_names_the_parameter() {
    let named = |cell: Cell| {
        let cells = [LAG, cell];
        let e = refusal(if cell.0 == W { &cells[1..] } else { &cells });
        let [BadElement { position, kind, param }] = e.elements()[..] else {
            panic!("{cell:?}: {e:?}");
        };
        assert_eq!((position, kind), (cell.0, cell.1));
        param
    };
    // T = 0 при К₃ ≠ 0; T = 0 у p/(Tp + 1)
    assert_eq!(named((R, 2, &["1", "1", "1", "0"])), Some(3));
    assert_eq!(named((H, 11, &["0"])), Some(0));
    assert_eq!(named((W, 3, &["1", "0"])), Some(1));
    assert_eq!(named((W, 10, &[])), Some(0));
    assert_eq!(named((G, 18, &["1", "1", "0"])), Some(2));
    assert_eq!(named((W, 4, &["1", "1", "0", "0"])), Some(2));
    // Нужны оба: T₃ и T₄ — назван первый
    assert_eq!(named((W, 9, &["1", "0", "1", "1"])), Some(4));
    // Числитель первой степени: хватает T₄, а одной T₃ мало
    assert_eq!(named((W, 9, &["1", "0", "1", "0"])), Some(5));
    // Тип 12: наименьшая правка — свободный член, у W — следующий
    assert_eq!(named((G, 12, &["1"])), Some(19));
    let k: [&str; 10] = ["1", "0", "0", "0", "0", "0", "0", "0", "0", "1"];
    assert_eq!(named((W, 12, k.as_slice().to_vec().leak())), Some(18));
    // Числитель нулевой: K = 0
    assert_eq!(named((W, 12, &[])), Some(18));
    // τ < 0
    assert_eq!(named((W, 5, &["1", "-1", "1", "1"])), Some(1));
    assert_eq!(named((H, 4, &["1", "1", "1", "1", "-1"])), Some(4));
    assert_eq!(named((W, 8, &["1", "1", "1", "1", "-1"])), Some(4));
    // Тип не подходит позиции: параметр не назвать
    for kind in [1, 2, 6, 7, 11, 14, 17, 18, 19, 20] {
        assert_eq!(named((W, kind, &["1", "1", "1", "1"])), None, "тип {kind}");
    }
    assert_eq!(named((W, 21, &["p"])), None);
}

#[test]
fn view_of_one_link() {
    let v = variant(&[(R, 21, &["(p+A)/exp(0)"]), (H, 20, &["2", "0.5"]), (G, 12, &["1"])]);
    let x = letters(["3", "0", "0", "0"]);
    // W варианта по умолчанию — усиление 0: вид есть, позиции не годится
    let w = view(&v, W, &x).unwrap().unwrap();
    assert_eq!((f(w.tf.num().coeffs()), w.tf.order()), (vec![0.0], 0));
    assert_eq!(bad_positions(&w.refusal.unwrap()), [W]);
    // Чужие ошибки виду не мешают: G неверно, H показывается
    let h = view(&v, H, &x).unwrap().unwrap();
    assert_eq!((f(h.tf.num().coeffs()), h.tf.delay(), h.refusal), (vec![2.0], 0.5, None));
    assert_eq!(bad_positions(&view(&v, G, &x).unwrap_err()), [G]);
    let r = view(&v, R, &x).unwrap().unwrap();
    assert_eq!(f(r.tf.num().coeffs()), [1.0, 3.0]);
    assert_eq!(bad_positions(&r.refusal.unwrap()), [R]);
    assert_eq!(view(&v, Position::N, &x), Ok(None));
    // Отдельная запись — без варианта, даже невыбранная
    let one = |t: &str| Value::parse(t).unwrap();
    let record = Record::new(H, 20, false, vec![one("2"), one("0.5")], String::new()).unwrap();
    assert_eq!(view_record(&record, &x), view(&v, H, &x));
    let record = Record::new(Position::InF, 1, true, vec![one("1")], String::new()).unwrap();
    assert_eq!(view_record(&record, &x), Ok(None));
    // Запаздывание в R: вид есть, причина — MSG-008
    let v = variant(&[(R, 20, &["1", "1"])]);
    let r = view(&v, R, &x).unwrap().unwrap();
    assert_eq!((r.tf.delay(), r.refusal.unwrap().message()), (1.0, "MSG-008"));
    let v = variant(&[(R, 21, &["1/("])]);
    assert_eq!(view(&v, R, &x).unwrap_err().message(), "MSG-012");
}

#[test]
fn preview_does_not_touch_the_variant() {
    let v = variant(&[LAG, (G, 1, &["0.5"])]);
    let before = v.clone();
    let of = |t: &str| {
        let p = v.preview(G, 0, Value::parse(t).unwrap()).unwrap();
        LinearModel::build(&p, &LetterValues::default(), PadeOrder::P4)
    };
    use crate::linear::LinearModel;
    assert_eq!(of("-1").unwrap_err().message(), "MSG-011");
    assert_eq!(of("0.5"), LinearModel::build(&v, &LetterValues::default(), PadeOrder::P4));
    assert_eq!(v, before);
    assert!(v.preview(G, 20, Value::default()).is_err());
    // Всё, что меняет систему, в копии остаётся
    let mut v = v;
    v.set_order(Some(crate::BlockOrder::NR));
    v.random_seed = Some(7);
    v.letters.set(Letter::A, crate::NumberText::parse("2").unwrap());
    let p = v.preview(G, 0, Value::default()).unwrap();
    assert_eq!((p.order(), p.random_seed, &p.letters), (v.order(), Some(7), &v.letters));
}

#[test]
fn m_b_034_threshold_is_strict() {
    // Отказ при |1 + K| < η; ровно η — ещё нет
    assert!(!is_degenerate(Dd::from_sum(-1.0, ETA)));
    assert!(is_degenerate(Dd::from_sum(-1.0, ETA.next_down())));
    assert!(is_degenerate(Dd::from_sum(-1.0, -ETA.next_down())));
}
