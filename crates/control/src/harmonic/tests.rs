use tay4_core::harmonic::{CycleStability, State};
use tay4_core::pade::PadeOrder::P4;

use super::*;
use crate::Position::{G, H, N, R, W};
use crate::testing::{Cell, letters, variant};

fn model(cells: &[Cell<'_>], a: &str, mode: Mode) -> Result<HarmonicModel> {
    HarmonicModel::build(&variant(cells), &letters([a, "0", "0", "0"]), mode, P4)
}

/// UC-07 и UC-08: реле с зоной, R = 1/(Ap + 1), W = 15/((2,2p + 1)(1,5p + 1)).
const UC_08: [Cell<'static>; 3] =
    [(N, 2, &["2.1", "1.8", "1.8", "0"]), (R, 3, &["1", "A"]), (W, 5, &["15", "0", "2.2", "1.5"])];

#[track_caller]
fn near(x: f64, want: f64, digits: f64) {
    assert!((x - want).abs() <= digits, "{x} ≠ {want}");
}

#[test]
fn uc_08_two_cycles() {
    let m = model(&UC_08, "2.15", Mode::Main).unwrap();
    let n = m.describing().at(3.0).unwrap();
    near(n.re, 0.713_014, 5e-7);
    near(n.im, -2.971e-5, 5e-9);
    let n = m.describing().at(4.425).unwrap();
    near(n.re, 0.551_998, 5e-7);
    near(n.im, -1.366e-5, 5e-9);
    let r = m.report(&()).unwrap();
    assert!(r.cycles.is_complete() && r.verdict() == Verdict::Present, "{r:?}");
    let [small, big] = r.details[..] else { panic!("{r:?}") };
    near(small.cycle.amplitude, 1.9703, 5e-5);
    near(small.cycle.omega, 0.907_94, 5e-6);
    near(big.cycle.amplitude, 4.4252, 5e-5);
    near(big.cycle.omega, 0.908_02, 5e-6);
    assert_eq!(small.stability.unwrap().verdict, CycleStability::Unstable);
    assert_eq!(big.stability.unwrap().verdict, CycleStability::Stable);
    // расхождение с процессом в UC-07 — 0,6 % по амплитуде: фильтр хороший
    let f = big.filtering.unwrap();
    assert!(f.is_trusted() && f.bias == 0.0 && (0.001..0.03).contains(&f.distortion), "{f:?}");
    // решение лежит на обеих кривых
    let z = m.describing().minus_inverse(big.cycle.amplitude).unwrap();
    assert!((big.place.unwrap() - z).abs() < 1e-13);
    let c = m.curves(&r);
    assert_eq!((c.gain.len(), c.hodograph.len()), (500, 1200));
    near(c.gain[0].parameter, 0.018, 1e-15);
    near(c.gain[499].parameter, 1.8e4, 1e-10);
    assert!(c.gain[0].z.is_none() && c.gain[499].z.is_some());
    near(c.hodograph[1199].parameter, 1e3, 1e-12);
    assert!(c.radius >= 3.0 * z.abs());
    assert!(small.is_trusted() && big.is_trusted() && !m.differs_from_process());
    // классические числа: 4,4250 и 1,9704 при 0,90803; q(3) = 0,71301
    let m = m.classical();
    near(m.describing().at(3.0).unwrap().re, 0.713_014_145_052, 1e-11);
    let r = m.report(&()).unwrap();
    near(r.details[0].cycle.amplitude, 1.9704, 5e-5);
    near(r.details[1].cycle.amplitude, 4.4250, 5e-5);
    near(r.details[1].cycle.omega, 0.908_03, 5e-6);
}

/// Объект с правым полюсом (ОМ-K-13): мера фильтра мала, но ничего не
/// подтверждает.
#[test]
fn om_k_13_unstable_plant_is_not_trusted() {
    let w = "55.741*(3.5166p+1)/(p*(0.88402p^2+0.3458p+1)*(3.57195p-1))";
    let cells = [(N, 5, &["1.3306", "0.5249", "0.5249"][..]), (W, 21, &[w][..])];
    let r = model(&cells, "0", Mode::Main).unwrap().report(&()).unwrap();
    let d = r.details.iter().find(|d| (d.cycle.omega - 0.942_73).abs() < 1e-4).unwrap();
    assert!(d.filtering.unwrap().is_trusted() && !d.is_trusted(), "{d:?}");
    let s = d.stability.unwrap();
    assert_eq!((s.verdict, s.doubt), (CycleStability::Undetermined, Some(Doubt::UnstablePlant)));
}

/// Колонки «ГЛ» таблицы UC-07 — формула без полосы.
#[test]
fn uc_07_table() {
    for (tau, omega, amplitude) in [
        ("1", 1.1934, 3.9907),
        ("1.6", 1.0019, 4.4417),
        ("2.15", 0.908_03, 4.4250),
        ("3", 0.822_66, 4.1268),
        ("4", 0.763_76, 3.6505),
    ] {
        let r = model(&UC_08, tau, Mode::Main).unwrap().classical().report(&()).unwrap();
        assert!(r.cycles.is_complete() && r.details.len() == 2, "{tau}");
        near(r.details[1].cycle.omega, omega, 5.1e-5);
        near(r.details[1].cycle.amplitude, amplitude, 5.1e-5);
        assert_eq!(r.details[1].stability.unwrap().verdict, CycleStability::Stable);
    }
    // ниже области: доказано, что автоколебаний нет
    let r = model(&UC_08, "0.35", Mode::Main).unwrap().report(&()).unwrap();
    assert!(r.verdict() == Verdict::Absent && r.cycles.is_complete());
}

#[test]
fn dz_2_region_and_least_gain() {
    let v = variant(&UC_08);
    let letters = LetterValues::default();
    let over = |v: &Variant, letter, classical| {
        let range = (letter, 0.01, 50.0);
        HarmonicModel::over_letter(v, &letters, range, (Mode::Main, P4), classical, &())
    };
    let r = over(&v, Letter::A, true).unwrap();
    let states: Vec<_> = r.iter().map(|s| s.state).collect();
    assert_eq!(
        states,
        [State::Absent, State::Unknown, State::Present, State::Unknown, State::Absent]
    );
    near(r[2].from, 0.583_80, 5e-6);
    near(r[2].to, 5.6526, 5e-5);
    // наименьшее K при τ = 2,15: (a₂a₁/a₃ − 1)/q_max
    let m = model(&UC_08, "2.15", Mode::Main).unwrap().classical();
    let r = m.over_gain(0.01, 2.0, &()).unwrap();
    let (a1, a2, a3) = (5.85, 3.3 + 3.7 * 2.15, 3.3 * 2.15);
    let least = (a1 * a2 / a3 - 1.0) * 1.8 * core::f64::consts::PI / 4.2;
    assert_eq!(
        r.iter().map(|s| s.state).collect::<Vec<_>>(),
        [State::Absent, State::Unknown, State::Present]
    );
    near(15.0 * r[2].from, least, 1e-7);
    near(least, 11.148, 5e-4);
    // с полосой процесса — 11,1471
    let r = model(&UC_08, "2.15", Mode::Main).unwrap().over_gain(0.01, 2.0, &()).unwrap();
    near(15.0 * r[2].from, 11.1471, 5e-5);
    // астатический объект (R-5.6b-1): K_min = 1,50960
    let cells = [(N, 2, &["2.1", "1.8", "1.8", "0"][..]), (W, 21, &["1/(p(2.2p+1)(1.5p+1))"][..])];
    let r = model(&cells, "0", Mode::Main).unwrap().classical().over_gain(0.01, 5.0, &()).unwrap();
    assert_eq!(
        r.iter().map(|s| s.state).collect::<Vec<_>>(),
        [State::Absent, State::Unknown, State::Present]
    );
    near(r[2].from, 1.509_60, 5e-6);
    assert_eq!(m.over_gain(0.0, 1.0, &()), Err(HarmonicError::Calc(tay4_core::Error::OutOfDomain)));
    // буква в пороге N
    let v = variant(&[(N, 3, &["1", "A"]), (W, 21, &["1/(p+1)^3"])]);
    let e = over(&v, Letter::A, false).unwrap_err();
    assert_eq!((e.clone(), e.message()), (HarmonicError::LetterInNonlinearity, "MSG-034"));
}

#[test]
fn m_k_042_linear_part_is_the_channel_x() {
    // R(HW + G) со всеми звеньями: при ω решения W_x·N = −1
    let cells = [
        (N, 8, &["1", "1"][..]),
        (W, 21, &["6/((p+1)(0.5p+1))"][..]),
        (H, 21, &["1/(0.2p+1)"][..]),
        (R, 21, &["2/(p+2)"][..]),
        (G, 21, &["0.5/(p+3)"][..]),
    ];
    let m = model(&cells, "0", Mode::Main).unwrap();
    let r = m.report(&()).unwrap();
    assert!(!r.details.is_empty() && r.cycles.is_complete(), "{r:?}");
    for d in &r.details {
        let p = Complex::new(0.0, d.cycle.omega);
        let one = |k: f64, t: f64| Complex::ONE / (p * t + Complex::new(k, 0.0));
        let w = one(1.0, 1.0) * one(1.0, 0.5) * 6.0;
        let loop_ = one(2.0, 1.0) * 2.0 * (one(1.0, 0.2) * w + one(3.0, 1.0) * 0.5);
        assert!((loop_ * d.cycle.gain + Complex::ONE).abs() < 1e-13);
    }
    // точное запаздывание и Паде дают близкие, но разные числа
    let cells = [(N, 3, &["1", "0.1"][..]), (W, 21, &["2exp(-0.3p)/((p+1)(p+2))"][..])];
    let at = |mode| model(&cells, "0", mode).unwrap().report(&()).unwrap();
    let (main, pade) = (at(Mode::Main), at(Mode::Compat11));
    assert_eq!(main.details[0].stability.unwrap().verdict, CycleStability::Stable);
    let shift = main.details[0].cycle.omega - pade.details[0].cycle.omega;
    assert!(shift != 0.0 && shift.abs() < 1e-4, "{shift}");
    // у канала с запаздыванием решений много: подробности — у первых
    let cells = [(N, 3, &["1", "0.1"][..]), (W, 21, &["200exp(-p)/(p+1)"][..])];
    let r = model(&cells, "0", Mode::Main).unwrap().report(&()).unwrap();
    assert!(r.details.len() > DETAILED && r.cycles.unresolved.is_empty(), "{}", r.details.len());
    assert!(r.details[DETAILED].stability.is_none() && r.details[DETAILED - 1].stability.is_some());
}

#[test]
fn msg_035_and_build_refusals() {
    let w: Cell<'_> = (W, 21, &["1/(p+1)^3"]);
    let err = |cells: &[Cell<'_>]| model(cells, "0", Mode::Main).unwrap_err();
    let e = err(&[w]);
    assert_eq!((e.clone(), e.message()), (HarmonicError::NotIncluded, "MSG-035"));
    // чётный закон
    let e = err(&[w, (N, 7, &["0", "1"])]);
    assert_eq!((e.clone(), e.to_string()), (HarmonicError::Undefined, "MSG-035".into()));
    // неверный параметр N называет себя
    let HarmonicError::Build(e) = err(&[w, (N, 8, &["1", "0"])]) else { panic!() };
    assert_eq!(e.elements(), [BadElement { position: N, kind: 8, param: Some(1) }]);
    assert_eq!(err(&[(W, 3, &["0", "1"]), (N, 3, &["1", "0"])]).message(), "MSG-013");
    let stop = std::sync::atomic::AtomicBool::new(true);
    let m = model(&UC_08, "2.15", Mode::Main).unwrap();
    assert_eq!(m.report(&stop), Err(HarmonicError::Calc(tay4_core::Error::Cancelled)));
    // буквы C и D в N подставляются, как в процессе
    let v = variant(&[w, (N, 3, &["C", "D"])]);
    let m = HarmonicModel::build(&v, &letters(["0", "0", "2", "0.5"]), Mode::Main, P4).unwrap();
    assert_eq!(m.describing().law().params()[..2], [2.0, 0.5]);
    assert!(!m.differs_from_process());
    // а в звене — нет, и об этом сказано
    let v =
        variant(&[(W, 21, &["1/(p+1)^3"]), (H, 20, &["C"]), (G, 20, &["1"]), (N, 3, &["1", "0"])]);
    let m = HarmonicModel::build(&v, &letters(["0", "0", "2", "0"]), Mode::Main, P4).unwrap();
    assert!(m.differs_from_process() && m.classical().differs_from_process());
}

/// Для показа доказанное и проверенное в точках «нет» — один участок, а
/// различие остаётся внутри; граница — только узкая и только между «есть» и
/// «нет» (R-5.6b-13).
#[test]
fn fr_anl_006_zones_for_the_panel() {
    use State::{Absent, AbsentAtNodes, Present, Unknown};
    let chain = |list: &[(f64, State)]| {
        let mut from = 0.0;
        let piece = |&(to, state): &(f64, State)| {
            let s = Stretch { from, to, state };
            from = to;
            s
        };
        list.iter().map(piece).collect::<Vec<_>>()
    };
    let kinds = |list: &[(f64, State)]| {
        let all = chain(list);
        let z = zones(&all);
        // ничего не потеряно и порядок прежний
        assert_eq!(z.iter().flat_map(|z| z.parts.clone()).collect::<Vec<_>>(), all);
        assert!(
            z.iter().all(|z| z.from == z.parts[0].from && z.to == z.parts[z.parts.len() - 1].to)
        );
        z.iter().map(|z| z.kind).collect::<Vec<_>>()
    };
    let e = 1e-7;
    assert_eq!(
        kinds(&[
            (0.2, Absent),
            (0.3, AbsentAtNodes),
            (0.5, Absent),
            (0.5 + e, Unknown),
            (1.0, Present)
        ]),
        [ZoneKind::AbsentPartly, ZoneKind::Border, ZoneKind::Present]
    );
    assert_eq!(
        kinds(&[(0.5, Present), (0.5 + e, Unknown), (0.9, AbsentAtNodes), (1.0, Unknown)]),
        [ZoneKind::Present, ZoneKind::Border, ZoneKind::AbsentAtNodes, ZoneKind::Unknown]
    );
    // широкая граница и узкое сомнение среди «нет» границей не называются
    assert_eq!(
        kinds(&[(0.5, Absent), (0.51, Unknown), (1.0, Present)]),
        [ZoneKind::Absent, ZoneKind::Unknown, ZoneKind::Present]
    );
    assert_eq!(
        kinds(&[(0.5, Absent), (0.5 + e, Unknown), (1.0, Absent)]),
        [ZoneKind::Absent, ZoneKind::Unknown, ZoneKind::Absent]
    );
    assert_eq!(kinds(&[(e, Unknown), (1.0, Present)]), [ZoneKind::Unknown, ZoneKind::Present]);
    assert!(zones(&[]).is_empty());
}

/// Несимметричный закон: колебания идут вокруг сдвинутого среднего, и метод
/// неприменим. Процесс: у второй ломаной полуразмах 0,740 вместо 1,173.
#[test]
fn m_k_043_asymmetric_laws_are_refused() {
    let plant = "9/((1p+1)*(0.8p+1)*(0.6p+1))";
    let build = |kind: u8, q: &[&str], w: &str| {
        model(&[(N, kind, q), (W, 21, &[w][..])], "0", Mode::Main).unwrap()
    };
    let skew: &[&str] = &["-1", "-0.5", "1", "1.5"];
    let m = build(12, skew, plant);
    let r = m.report(&()).unwrap();
    assert!(r.shifted_mean && !r.details[0].is_trusted());
    let s = r.details[0].stability.unwrap();
    assert_eq!((s.verdict, s.doubt), (CycleStability::Undetermined, Some(Doubt::ShiftedMean)));
    assert_eq!(m.over_gain(0.1, 1.0, &()), Err(HarmonicError::ShiftedMean));
    assert_eq!(HarmonicError::ShiftedMean.message(), "MSG-034");
    // «нет» вокруг нуля — не вывод
    for (kind, q) in [(12, skew), (7, &["0.1", "0.4"][..])] {
        let r = build(kind, q, "0.5/((1p+1)*(0.8p+1)*(0.6p+1))").report(&()).unwrap();
        assert_eq!((r.cycles.verdict(), r.verdict()), (Verdict::Absent, Verdict::Undetermined));
    }
    // постоянная составляющая через канал не проходит: сдвига нет
    let m = build(12, skew, "2p/((1p+1)*(0.8p+1)*(0.6p+1))");
    assert!(!m.shifts_mean() && m.over_gain(0.1, 1.0, &()).is_ok());
    // симметричные ломаная и полином
    let odd: &[&str] = &["-2", "-0.3", "-1", "-1", "1", "1", "2", "0.3"];
    for (kind, q) in [(12, odd), (7, &["3", "0", "-0.5"][..])] {
        let r = build(kind, q, plant).report(&()).unwrap();
        assert!(!r.shifted_mean && r.details[0].stability.unwrap().doubt.is_none(), "{r:?}");
    }
    // симметрия — во всех изломах, а не только на концах
    let bent: &[&str] = &["-2", "-1", "0.5", "1", "2", "1"];
    assert!(build(12, bent, plant).shifts_mean());
}

/// Контур без потерь — по схеме, а не по кривой: чётная линейная часть, закон без
/// памяти, запаздываний нет. М-K-124.
#[test]
fn m_k_124_a_loop_without_losses() {
    const SAT: Cell<'static> = (N, 8, &["1", "0.3"]);
    let lossless = |cells: &[Cell<'_>]| {
        let m = crate::testing::process(cells).unwrap();
        is_lossless(m.links(), m.nonlinearity())
    };
    for w in ["1/p^2", "3/(0.1*p^2+0.3)", "(p^2+2)/(p^2*(0.7*p^2+1.3))"] {
        assert!(lossless(&[(W, 21, &[w]), SAT]), "{w}");
        // Инерционность R — это потери
        assert!(!lossless(&[(W, 21, &[w]), SAT, (R, 3, &["1", "0.01"])]), "{w}");
    }
    // Общий множитель сокращать не нужно
    assert!(lossless(&[(W, 21, &["(p+1)/(p^2*(p+1))"]), SAT]));
    // Чётна вся цепь, а не звенья: W·R = 1/(p²(1 − p²))
    let pair: [Cell<'_>; 3] = [(W, 21, &["1/(p^2*(p+1))"]), SAT, (R, 21, &["1/(1-p)"])];
    assert!(lossless(&pair) && !lossless(&pair[..2]));
    for (w, n) in [
        // Трение, даже малое
        ("1/(p^2+0.001*p)", SAT),
        ("4/(p*(0.5*p+1)^2)", SAT),
        // Память закона и линейная система
        ("1/p^2", (N, 3, &["1", "0.1"][..])),
        ("1/p^2", (N, 11, &["1", "0.2", "0"][..])),
        ("1/p^2", (N, 1, &[][..])),
    ] {
        assert!(!lossless(&[(W, 21, &[w]), n]), "{w} {n:?}");
    }
    // Запаздывание
    assert!(!lossless(&[(W, 21, &["1/p^2"]), SAT, (H, 20, &["1", "0.1"])]));
}

/// Точка области — та же схема, что получилась бы правкой: и по усилению, и по букве.
#[test]
fn one_point_of_a_region() {
    let m = model(&UC_08, "2.15", Mode::Main).unwrap();
    let at = |m: &HarmonicModel| {
        let r = m.report(&()).unwrap();
        r.details.iter().map(|d| (d.cycle.amplitude, d.cycle.omega)).collect::<Vec<_>>()
    };
    let twice = [UC_08[0], UC_08[1], (W, 5, &["30", "0", "2.2", "1.5"])];
    let (a, b) = (at(&m.at_gain(2.0).unwrap()), at(&model(&twice, "2.15", Mode::Main).unwrap()));
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(&b) {
        near(x.0, y.0, 1e-10);
        near(x.1, y.1, 1e-10);
    }
    let own = letters(["7", "0", "0", "0"]);
    let m = HarmonicModel::at_letter(&variant(&UC_08), &own, (Letter::A, 2.15), (Mode::Main, P4));
    assert_eq!(at(&m.unwrap()), at(&model(&UC_08, "2.15", Mode::Main).unwrap()));
}
