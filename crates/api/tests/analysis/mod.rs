//! «Анализ»: описывающая функция, гармоническая линеаризация, область автоколебаний,
//! переходная по корням, показатели готовой кривой. Числа — UC-07, UC-08,
//! `docs/math/k2_analysis.md` и формулы.

use tay4_api::diagram::{CurveRole, DiagramKind, Join};
use tay4_api::formula::FormulaStyle;
use tay4_api::problem::Severity;
use tay4_api::reply::{CycleKind, Indicator, IndicatorId as I, IndicatorSource, Row};
use tay4_core::math::exp;

use super::*;

type Reply = Envelope<StudyResult>;

fn near(got: f64, want: f64, limit: f64, what: &str) {
    assert!((got - want).abs() <= limit, "{what}: {got}, а нужно {want}");
}

/// UC-07: реле c = 1,8, b = 2,1; порядок N → R → W.
fn uc07(tau: &str) -> SystemInput {
    let own = system(
        &[
            (Position::W, 5, &["15", "0", "2.2", "1.5"]),
            (Position::R, 3, &["1", "A"]),
            (Position::N, 2, &["2.1", "1.8", "1.8", "0"]),
            (Position::F, 4, &["10", "9"]),
        ],
        tau,
        "",
    );
    SystemInput { order: BlockOrder::N, ..own }
}

/// Схема без букв; R = 1, если не задан.
fn scheme(changed: &[(Position, u32, &[&str])]) -> SystemInput {
    let mut all = vec![(Position::R, 1, &["1"][..])];
    all.retain(|own| changed.iter().all(|c| c.0 != own.0));
    all.extend(changed);
    system(&all, "", "")
}

fn harmonic() -> Study {
    Study::Harmonic { to: Some("50".into()) }
}

fn has(r: &Reply, reason: ReasonCode) -> bool {
    r.meta.notes.iter().any(|n| n.reason == Some(reason))
}

fn cell(r: &Reply, row: usize, id: I) -> &Indicator {
    r.meta.indicators[row].items.iter().find(|i| i.id == id).unwrap()
}

fn value(r: &Reply, row: usize, id: I) -> f64 {
    let i = cell(r, row, id);
    i.value.unwrap_or_else(|| panic!("{id:?}: {:?}", i.reason)).n
}

fn absent(r: &Reply, row: usize, id: I) -> ReasonCode {
    assert!(cell(r, row, id).value.is_none(), "{id:?}");
    cell(r, row, id).reason.as_ref().unwrap().reason.unwrap()
}

fn kinds(r: &Reply) -> Vec<CycleKind> {
    r.meta.indicators.iter().map(|g| g.cycle.unwrap()).collect()
}

/// Значение кривой в узле с такой абсциссой.
fn at_node(r: &Reply, id: &str, x: f64) -> f64 {
    let c = r.meta.diagrams[0].curves.iter().find(|c| c.id == id).unwrap();
    let k = r.columns[c.x as usize].iter().position(|v| (v - x).abs() < 1e-9).expect("узел");
    r.columns[c.y as usize][k]
}

// -------------------------------------------------------- описывающая функция

/// UC-08, шаг 2: N(3), N(4,425) — в узлах сетки, наибольшее Re N — у a = c√2.
#[test]
fn uc08_describing_function() {
    let r = ask(uc07("2.15"), Study::DescribingFunction {}).unwrap();
    near(at_node(&r, "describingRe", 3.0), 0.713014, 5e-7, "Re N(3)");
    near(at_node(&r, "describingIm", 3.0), -2.971e-5, 5e-9, "Im N(3)");
    near(at_node(&r, "describingRe", 4.425), 0.551998, 5e-7, "Re N(4,425)");
    near(at_node(&r, "describingIm", 4.425), -1.366e-5, 5e-9, "Im N(4,425)");
    near(value(&r, 0, I::GainPeak), 0.74272, 5e-6, "max Re N");
    near(value(&r, 0, I::GainPeakAmplitude), 2.5456, 1e-4, "a = c√2");
    let home = &r.meta.diagrams[0].home;
    assert_eq!((home.x.from, home.x.to), (0.0, 10.0));
}

/// Насыщение: N вещественный, наибольшее — полка у малых амплитуд. Двухпозиционное
/// реле: N у нуля бесконечен, и область показа за ним не тянется.
#[test]
fn describing_function_without_an_inner_peak() {
    let law = |kind, params| scheme(&[(Position::N, kind, params)]);
    let r = ask(law(8, &["2", "1"]), Study::DescribingFunction {}).unwrap();
    let curves = &r.meta.diagrams[0].curves;
    assert_eq!((curves.len(), curves[0].id.as_str()), (1, "describing"));
    assert_eq!(absent(&r, 0, I::GainPeak), ReasonCode::GainPeakAtEdge);
    let r = ask(law(2, &["1", "0", "0", "0"]), Study::DescribingFunction {}).unwrap();
    assert_eq!(absent(&r, 0, I::GainPeakAmplitude), ReasonCode::GainPeakAtEdge);
    // 4b/(πa) у десятой доли оси
    let d = &r.meta.diagrams[0];
    let top = 4.0 / (core::f64::consts::PI * 0.1 * d.home.x.to);
    assert!(d.home.y[0].to < 1.3 * top, "{:?}", d.home);
}

#[test]
fn nothing_to_linearize() {
    for study in [Study::DescribingFunction {}, harmonic()] {
        let p = ask(uc03("1"), study.clone()).unwrap_err();
        assert_eq!((p.msg, p.reason), (Some(MsgCode::M035), Some(ReasonCode::HarmonicNotIncluded)));
        // Чётный закон: первой гармоники нет
        let even = scheme(&[(Position::W, 3, &["1", "1"]), (Position::N, 7, &["0", "1"])]);
        let p = ask(even, study).unwrap_err();
        assert_eq!(p.reason, Some(ReasonCode::HarmonicUndefined));
    }
}

// --------------------------------------------------------------- автоколебания

/// UC-08, шаг 3: два решения, устойчивость, мера точности и процесс рядом.
#[test]
fn uc08_cycles_and_the_process() {
    let r = ask(uc07("2.15"), harmonic()).unwrap();
    assert_eq!(kinds(&r), [CycleKind::Unstable, CycleKind::Stable, CycleKind::Process]);
    for (row, a, omega) in [(0, 1.9703, 0.90794), (1, 4.4252, 0.90802)] {
        near(value(&r, row, I::CycleInput), a, 5e-5, "a");
        near(value(&r, row, I::CycleFrequency), omega, 5e-6, "ω");
        // H = 1: y колеблется с амплитудой входа N
        near(value(&r, row, I::CycleAmplitude), a, 1e-4, "a_y");
        // Отметка стоит на решении, и к ней ведёт число
        let at = cell(&r, row, I::CycleInput).at.unwrap();
        let mark = r.meta.diagrams[0].marks.iter().find(|m| (m.x - at.x).abs() < 1e-12).unwrap();
        near(mark.value.unwrap().value.n, a, 5e-5, "отметка");
    }
    near(value(&r, 1, I::CycleDistortion), 0.63, 0.005, "доля гармоник, %");
    // Процесс — то же число, что в окне «Процесс»
    let process = Study::Process {
        from: Some("0".into()),
        to: Some("50".into()),
        second: None,
        band: Band::Five,
        resume: None,
    };
    let own = ask(uc07("2.15"), process).unwrap();
    for id in [I::CycleAmplitude, I::CycleFrequency] {
        assert_eq!(value(&r, 2, id).to_bits(), value(&own, 0, id).to_bits());
    }
    let note = r.meta.notes.iter().find(|n| n.reason == Some(ReasonCode::CycleCompared)).unwrap();
    let share = |k: &str| match &note.args[k] {
        ArgValue::Text(t) => t.parse::<f64>().unwrap(),
        ArgValue::Number(n) => *n,
    };
    near(share("amplitude"), -0.7, 0.2, "амплитуда, %");
    near(share("omega"), 0.28, 0.1, "частота, %");
    assert!(has(&r, ReasonCode::HarmonicZeroInput));
    // Оба решения и начало координат — в области показа
    let home = &r.meta.diagrams[0].home;
    assert!(home.x.from < -1.82 && home.x.to > 0.0 && home.x.from > -8.0, "{home:?}");
}

/// Порядок R → N → W: на входе N — выход R, и амплитуда y другая.
#[test]
fn the_amplitude_of_the_output_is_its_own() {
    let own = |order| SystemInput { order, ..uc07("2.15") };
    let a = ask(own(BlockOrder::N), harmonic()).unwrap();
    let b = ask(own(BlockOrder::R), harmonic()).unwrap();
    for id in [I::CycleInput, I::CycleFrequency] {
        assert_eq!(value(&a, 1, id), value(&b, 1, id));
    }
    // |R(jω)| = 1/√(1 + τ²ω²)
    let gain = 1.0 / (1.0 + (2.15_f64 * 0.90802) * (2.15 * 0.90802)).sqrt();
    near(value(&b, 1, I::CycleAmplitude), 4.4252 / gain, 2e-3, "a_y");
    // И с процессом сходится именно она; третья гармоника у y здесь заметнее
    near(value(&b, 2, I::CycleAmplitude), 4.4252 / gain, 0.03 * 9.7, "процесс");
}

/// Нет решений — «нет» доказано, а не «не найдено»; процесс затухает.
#[test]
fn absence_is_proved() {
    let r = ask(uc07("0.35"), harmonic()).unwrap();
    assert_eq!(kinds(&r), [CycleKind::Method, CycleKind::Process]);
    assert_eq!(absent(&r, 0, I::CycleAmplitude), ReasonCode::CyclesAbsent);
    assert_eq!(absent(&r, 1, I::CycleAmplitude), ReasonCode::NoCycle);
    assert!(has(&r, ReasonCode::CyclesAbsent) && !has(&r, ReasonCode::CycleCompared));
    // Режима нет — и «процесс к нему не пришёл» не говорится
    assert!(judgements(&r).is_empty());
}

/// Процесс колеблется, а метод решений не видит: реле с опережением работает одной
/// полярностью, вокруг середины. И второй случай: дрожь около порога — процесс для
/// сравнения не ждут минутами.
#[test]
fn the_process_may_know_better() {
    let own = scheme(&[
        (Position::W, 21, &["1.393/((0.4827*p+1)*(0.307*p+1)*(0.5815*p+1))"]),
        (Position::R, 10, &["0.5954"]),
        (Position::N, 4, &["1.058", "0.6205"]),
        (Position::F, 4, &["0.7438", "9.878"]),
    ]);
    let own = SystemInput { order: BlockOrder::N, ..own };
    let r = ask(own, harmonic()).unwrap();
    assert_eq!(kinds(&r), [CycleKind::Method, CycleKind::Process]);
    near(value(&r, 1, I::CycleAmplitude), 0.4268, 1e-3, "процесс");
    let only = |n: &&Problem| n.reason == Some(ReasonCode::CycleOnlyProcess);
    let note = r.meta.notes.iter().find(only).unwrap();
    assert_eq!(note.args["shifted"], ArgValue::Text("yes".into()));
    let fast = scheme(&[
        (Position::W, 5, &["3.569", "0", "0.3923", "0.4156"]),
        (Position::R, 10, &["0.2872"]),
        (Position::G, 1, &["0.3489"]),
        (Position::N, 2, &["0.9636", "0", "0", "0"]),
        (Position::F, 4, &["0.2173", "9.381"]),
    ]);
    let r = ask(fast, harmonic()).unwrap();
    let last = r.meta.indicators.len() - 1;
    assert_eq!(absent(&r, last, I::CycleAmplitude), ReasonCode::CycleProcessLong);
}

/// Сотни переключений за окно — обычное дело, сравнение остаётся. R-4.3d-13.
#[test]
fn fast_oscillations_are_still_compared() {
    let own = scheme(&[
        (Position::W, 21, &["80/(p*(0.05*p+1)^2)"]),
        (Position::N, 2, &["1", "0", "0", "0"]),
        (Position::F, 4, &["1", "1"]),
    ]);
    let r = ask(SystemInput { order: BlockOrder::N, ..own }, harmonic()).unwrap();
    // ω ≈ 20: за 50 с больше трёхсот переключений
    assert!(value(&r, r.meta.indicators.len() - 1, I::CycleFrequency) > 19.0);
    assert_eq!(judgements(&r), [ReasonCode::CycleCompared]);
}

/// Где метод молчит или не годится, сказано почему.
#[test]
fn doubts_have_their_reasons() {
    let own = |w, n: (u32, &'static [&'static str])| {
        scheme(&[(Position::W, 21, &[w]), (Position::N, n.0, n.1)])
    };
    // Правый полюс: устойчивость не определена, мера ничего не подтверждает
    let r = ask(own("20/((p-0.5)*(p+1)*(0.2*p+1))", (3, &["1", "0.1"])), harmonic()).unwrap();
    assert_eq!(kinds(&r)[0], CycleKind::Undetermined);
    let why = cell(&r, 0, I::CycleInput).reason.as_ref().unwrap();
    assert_eq!(why.reason, Some(ReasonCode::CycleUnstablePlant));
    assert!(has(&r, ReasonCode::CycleUnstablePlant));
    let measure = |row| (value(&r, row, I::CycleDistortion), cell(&r, row, I::CycleDistortion));
    let why = |i: &Indicator| i.reason.as_ref().unwrap().reason.unwrap();
    let (rough, fine) = (measure(0), measure(1));
    assert!(rough.0 > 10.0 && why(rough.1) == ReasonCode::CycleApproximate);
    assert!(fine.0 < 10.0 && why(fine.1) == ReasonCode::CycleMeasureUseless);
    // У процесса здесь есть середина, у метода её не бывает — и сказано почему
    assert_eq!(absent(&r, 0, I::CycleMean), ReasonCode::CycleAroundZero);
    assert!(value(&r, r.meta.indicators.len() - 1, I::CycleMean) > 1.0);
    // Несимметричный закон: «нет» не вывод
    let r = ask(own("1/(p+1)^3", (7, &["1", "0.5"])), harmonic()).unwrap();
    assert!(has(&r, ReasonCode::HarmonicShifted) && !has(&r, ReasonCode::CyclesAbsent));
    let study = Study::CycleRegion { by: RegionBy::K, from: "0.1".into(), to: "10".into() };
    let p = ask(own("1/(p+1)^3", (7, &["1", "0.5"])), study).unwrap_err();
    assert_eq!((p.msg, p.reason), (Some(MsgCode::M034), Some(ReasonCode::HarmonicShifted)));
}

/// D в звене: здесь ноль, а в процессе — значение. Сравнения нет, предупреждение —
/// первым, и вывод назван выводом о другой схеме. R-4.3d-11.
#[test]
fn letters_c_and_d_make_another_scheme() {
    let mut own = uc07("2.15");
    own.elements[0].params[1] = "D".into();
    own.letters.d = Some("0.5".into());
    let r = ask(own, harmonic()).unwrap();
    let last = r.meta.indicators.len() - 1;
    assert_eq!(absent(&r, last, I::CycleAmplitude), ReasonCode::HarmonicOtherScheme);
    assert!(!has(&r, ReasonCode::CycleCompared));
    assert_eq!(r.meta.notes[0].reason, Some(ReasonCode::HarmonicOtherScheme));
    // UC-08, τ = C: при C = 0 колебаний нет, и это сказано про C = 0
    let mut own = uc07("2.15");
    own.elements[1].params[1] = "C".into();
    own.letters.c = Some("2.15".into());
    let r = ask(own.clone(), harmonic()).unwrap();
    assert_eq!(r.meta.notes[0].reason, Some(ReasonCode::HarmonicOtherScheme));
    let zero = |r: &Reply, reason| said(r, reason).args["zero"].clone();
    assert_eq!(zero(&r, ReasonCode::CyclesAbsent), ArgValue::Text("C".into()));
    let r = ask(own, region(RegionBy::K, "0.1", "1")).unwrap();
    assert_eq!(r.meta.notes[0].reason, Some(ReasonCode::HarmonicOtherScheme));
    assert_eq!(zero(&r, ReasonCode::RegionAbsent), ArgValue::Text("C".into()));
    let r = ask(uc07("0.35"), harmonic()).unwrap();
    assert_eq!(zero(&r, ReasonCode::CyclesAbsent), ArgValue::Text("none".into()));
}

fn said(r: &Reply, reason: ReasonCode) -> &Problem {
    let found = r.meta.notes.iter().find(|n| n.reason == Some(reason));
    found.unwrap_or_else(|| panic!("{reason:?}: {:?}", r.meta.notes))
}

/// Что панель говорит о методе и процессе вместе.
fn judgements(r: &Reply) -> Vec<ReasonCode> {
    use ReasonCode as R;
    let all = [
        R::CycleLossless,
        R::CycleCompared,
        R::CycleOnlyProcess,
        R::CycleUnresolved,
        R::CycleShiftedInput,
        R::CycleNotReached,
        R::CyclesContinuum,
    ];
    r.meta.notes.iter().filter_map(|n| n.reason).filter(|x| all.contains(x)).collect()
}

/// Консервативная система: размах задали условия. На панели одно суждение, и окно
/// «Процесс» говорит то же. R-4.3d-2.
#[test]
fn a_lossless_loop_has_one_verdict_everywhere() {
    let own = |w, n: (u32, &'static [&'static str])| {
        scheme(&[(Position::W, 21, &[w]), (Position::N, n.0, n.1), (Position::F, 1, &["1"])])
    };
    let process = || Study::Process {
        from: Some("0".into()),
        to: Some("50".into()),
        second: None,
        band: Band::Five,
        resume: None,
    };
    let lossless = own("1/p^2", (8, &["1", "0.3"]));
    let r = ask(lossless.clone(), harmonic()).unwrap();
    assert_eq!(judgements(&r), [ReasonCode::CycleLossless]);
    assert!(!has(&r, ReasonCode::CyclesUndetermined));
    for row in [0, 1] {
        assert_eq!(absent(&r, row, I::CycleAmplitude), ReasonCode::CycleLossless);
    }
    let r = ask(lossless, process()).unwrap();
    for id in [I::CycleAmplitude, I::SteadyState] {
        assert_eq!(absent(&r, 0, id), ReasonCode::CycleLossless);
    }
    // Те же полюсы с памятью реле — обычные автоколебания, а не семейство
    let r = ask(own("1/p^2", (3, &["1", "0.1"])), process()).unwrap();
    assert!(
        cell(&r, 0, I::CycleAmplitude).reason.as_ref().and_then(|p| p.reason)
            != Some(ReasonCode::CycleLossless)
    );
    // Метод не определил, а процесс колеблется: «одной первой гармоники мало» —
    // неправда. K ровно на границе насыщения
    let r = ask(own("4/(p*(0.5*p+1)^2)", (8, &["1", "0.5"])), harmonic()).unwrap();
    if cell(&r, 1, I::CycleAmplitude).value.is_some() {
        assert_eq!(judgements(&r), [ReasonCode::CycleUnresolved]);
    }
}

/// Постоянное f сдвигает вход N термостата — режимы разные, и разница не выдаётся за
/// ошибку метода. С интегратором в контуре вход N остаётся вокруг нуля, хотя y — нет.
/// R-4.3d-3.
#[test]
fn a_shifted_input_is_not_compared() {
    let thermostat = |f: &'static str| {
        let own = scheme(&[
            (Position::W, 21, &["120/((8*p+1)*(0.6*p+1))"]),
            (Position::N, 3, &["1", "1"]),
        ]);
        let mut own = SystemInput { order: BlockOrder::N, ..own };
        own.elements[5] =
            ElementInput { kind: 1, params: vec![f.into()], ..own.elements[5].clone() };
        ask(own, harmonic()).unwrap()
    };
    for (f, middle, size) in [("40", 0.611, 2.25), ("80", 1.36, 2.57), ("110", 2.28, 3.29)] {
        let r = thermostat(f);
        assert_eq!(judgements(&r), [ReasonCode::CycleShiftedInput], "{f}");
        let note = said(&r, ReasonCode::CycleShiftedInput);
        for (name, want) in [("middle", middle), ("size", size)] {
            let ArgValue::Text(t) = &note.args[name] else { panic!() };
            near(t.parse().unwrap(), want, 0.02, name);
        }
    }
    assert_eq!(judgements(&thermostat("0")), [ReasonCode::CycleCompared]);
    let own = scheme(&[
        (Position::W, 21, &["1/(p*(p+1)*(0.5*p+1))"]),
        (Position::N, 2, &["2", "0.05", "0.05", "0"]),
        (Position::F, 1, &["1"]),
    ]);
    let r = ask(SystemInput { order: BlockOrder::N, ..own }, harmonic()).unwrap();
    near(value(&r, r.meta.indicators.len() - 1, I::CycleMean), 1.0, 1e-3, "середина y");
    assert_eq!(judgements(&r), [ReasonCode::CycleCompared]);
    // Несимметричный закон: метод неприменим, и сравнивать нечего
    let own = scheme(&[
        (Position::W, 21, &["12/((p+1)*(0.8*p+1)*(0.6*p+1))"]),
        (Position::N, 7, &["1", "0.3", "-0.2"]),
        (Position::F, 1, &["1"]),
    ]);
    let r = ask(SystemInput { order: BlockOrder::N, ..own }, harmonic()).unwrap();
    assert!(value(&r, r.meta.indicators.len() - 1, I::CycleAmplitude) > 1.0);
    assert!(has(&r, ReasonCode::HarmonicShifted) && judgements(&r).is_empty());
}

/// Метод: устойчивое; процесс затух. Причины названы как возможные. R-4.3d-9.
#[test]
fn a_mode_the_process_did_not_reach() {
    let own = scheme(&[
        (Position::W, 21, &["9.559/((1.642*p+1)*(0.7257*p+1)*(0.1935*p+1))"]),
        (Position::R, 10, &["1.981"]),
        (Position::N, 2, &["1.46", "0.5524", "0.5524", "0"]),
        (Position::F, 4, &["4.394", "0.317"]),
    ]);
    let mut own = SystemInput { order: BlockOrder::N, ..own };
    own.elements[1] = ElementInput {
        kind: 21,
        params: vec![],
        formula: Some("0.504/(1.981*p+1)".into()),
        ..own.elements[1].clone()
    };
    let r = ask(own, harmonic()).unwrap();
    assert!(kinds(&r).contains(&CycleKind::Stable), "{:?}", kinds(&r));
    let last = r.meta.indicators.len() - 1;
    assert_eq!(absent(&r, last, I::CycleAmplitude), ReasonCode::NoCycle);
    assert_eq!(judgements(&r), [ReasonCode::CycleNotReached]);
}

/// Режим 1.1 берёт вместо запаздывания дробь Паде и говорит об этом; основной — нет.
#[test]
fn compat_uses_the_pade_fraction() {
    let own = scheme(&[
        (Position::W, 5, &["10", "0.5", "1", "2"]),
        (Position::N, 3, &["1", "0.1"]),
        (Position::F, 4, &["1", "2"]),
    ]);
    let by = |mode| {
        let mut r = request(own.clone(), harmonic());
        r.meta.calc.mode = mode;
        match run(&r, &mut Log::default(), &()) {
            Outcome::Done(r) => r,
            other => panic!("{other:?}"),
        }
    };
    let (main, old) = (by(CalcMode::Main), by(CalcMode::Compat11));
    assert!(!has(&main, ReasonCode::PadeUsed) && has(&old, ReasonCode::PadeUsed));
    let (a, b) = (value(&main, 0, I::CycleInput), value(&old, 0, I::CycleInput));
    assert!(a != b && (a / b - 1.0).abs() < 1e-3, "{a} и {b}");
}

/// Запаздывание и реле: решений сотни. Показаны первые, и сказано, сколько всего.
#[test]
fn delays_have_many_solutions() {
    let own = scheme(&[
        (Position::W, 5, &["10", "2", "1", "0.1"]),
        (Position::N, 2, &["1", "0", "0", "0"]),
    ]);
    let r = ask(own, harmonic()).unwrap();
    let rows = r.meta.indicators.len();
    assert_eq!(rows, 41);
    assert!(has(&r, ReasonCode::CyclesMany));
}

// --------------------------------------------------------------------- область

fn region(by: RegionBy, from: &str, to: &str) -> Study {
    Study::CycleRegion { by, from: from.into(), to: to.into() }
}

/// Границы области: числа строк «граница» по порядку, у каждого расчёта свои.
fn borders(r: &Reply) -> Vec<(CellCode, f64)> {
    let mut method = CellCode::ByLaw;
    let mut out = Vec::new();
    for row in &r.meta.tables[0].rows {
        if let Cell::Code { code, .. } = row.cells[0] {
            method = code;
        }
        let border = matches!(row.cells[3], Cell::Code { code: CellCode::CycleBorder, .. });
        if let (true, Cell::Value { value, .. }) = (border, &row.cells[1]) {
            out.push((method, value.n));
        }
    }
    out
}

/// UC-07: автоколебания есть при τ = 0,58380…5,6526 по формуле и при
/// 0,583678…5,65376 по закону процесса.
#[test]
fn uc07_region_by_letter_and_by_gain() {
    let r = ask(uc07("2.15"), region(RegionBy::A, "0.01", "10")).unwrap();
    let found = borders(&r);
    let want = [
        (CellCode::ByFormula, 0.58380),
        (CellCode::ByFormula, 5.6526),
        (CellCode::ByLaw, 0.58368),
        (CellCode::ByLaw, 5.6538),
    ];
    assert_eq!(found.len(), want.len(), "{found:?}");
    for (got, want) in found.iter().zip(want) {
        assert_eq!(got.0, want.0);
        near(got.1, want.1, 6e-5, "граница τ");
    }
    // При τ = 2,15 запас по усилению: 1/(max N · |W|)
    let r = ask(uc07("2.15"), region(RegionBy::K, "0.1", "2")).unwrap();
    let least = borders(&r)[0].1;
    // −1/N касается годографа: K·|W(jω)|·max N = 1, |W| = 1/N(4,4252)
    near(least, 0.55198 / 0.74272, 2e-4, "наименьшее усиление");
    assert!(has(&r, ReasonCode::RegionLeast) && has(&r, ReasonCode::RegionLimits));
    // Ниже — нет ни при каком K отрезка, и отрезок назван
    let r = ask(uc07("2.15"), region(RegionBy::K, "0.1", "0.5")).unwrap();
    assert!(has(&r, ReasonCode::RegionAbsent) && borders(&r).is_empty());
}

/// «Ни при каком» — только доказанное. Область шириной 0,045 между посчитанными точками
/// не видна, и панель говорит, что именно проверено. R-4.3d-1.
#[test]
fn absence_at_nodes_is_not_absence() {
    let narrow = |a: &str| {
        let own = scheme(&[
            (Position::W, 21, &["8/((1+2000*(A-5.03)^2)*p*(0.5*p+1)^2)"]),
            (Position::N, 8, &["1", "0.5"]),
        ]);
        let letters = Letters { a: Some(a.into()), ..Letters::default() };
        SystemInput { letters, order: BlockOrder::N, ..own }
    };
    let r = ask(narrow("1"), region(RegionBy::A, "0", "10")).unwrap();
    assert!(has(&r, ReasonCode::RegionNotFound) && !has(&r, ReasonCode::RegionAbsent));
    near(value(&ask(narrow("5.03"), harmonic()).unwrap(), 0, I::CycleInput), 1.2377, 1e-3, "a");
    // Насыщение: отсутствие ниже границы доказано, и «начинаются при» — вывод
    let own = |w, n: (u32, &'static [&'static str]), g: &'static [&'static str]| {
        let mut all = vec![(Position::W, 21, w), (Position::N, n.0, n.1)];
        all.extend((!g.is_empty()).then_some((Position::G, 1, g)));
        SystemInput { order: BlockOrder::N, ..scheme(&all) }
    };
    let least = |r: &Reply| {
        let all =
            [ReasonCode::RegionLeast, ReasonCode::RegionLeastFound, ReasonCode::RegionLeastUnclear];
        let own = r.meta.notes.iter().filter_map(|n| n.reason).filter(|x| all.contains(x));
        own.collect::<Vec<_>>()
    };
    let w: &[&str] = &["4/(p*(0.5*p+1)^2)"];
    let gain = |from| region(RegionBy::K, from, "5");
    let r = ask(own(w, (8, &["1", "0.5"]), &[]), gain("0.1")).unwrap();
    assert_eq!(least(&r), [ReasonCode::RegionLeast]);
    // Прямая связь G: ниже границы — только точки
    let r = ask(own(w, (8, &["1", "0.3"]), &["0.1"]), gain("0.05")).unwrap();
    assert_eq!(least(&r), [ReasonCode::RegionLeastFound]);
    // По закону процесса ниже границы ответа нет вовсе
    let r = ask(own(w, (2, &["1", "0.3", "0.3", "0"]), &["0.1"]), gain("0.05")).unwrap();
    assert_eq!(least(&r), [ReasonCode::RegionLeastFound, ReasonCode::RegionLeastUnclear]);
    let note = said(&r, ReasonCode::RegionUndetermined);
    assert_eq!(note.args["method"], ArgValue::Text("law".into()));
    assert!(!has(&r, ReasonCode::RegionLeast));
    // Та же причина — в клетке участка
    let state = r.meta.tables[0].rows.iter().find_map(|row| match &row.cells[3] {
        Cell::Code { code: CellCode::CycleUndetermined, reason } => reason.as_ref(),
        _ => None,
    });
    assert_eq!(state, Some(note));
}

/// Только неустойчивые решения — граница, а не автоколебания. R-4.3d-5.
#[test]
fn unstable_solutions_are_not_a_limit_cycle() {
    let own = |w, n: (u32, &'static [&'static str])| {
        let all = [(Position::W, 21, w), (Position::N, n.0, n.1)];
        SystemInput { order: BlockOrder::N, ..scheme(&all) }
    };
    let states = |r: &Reply| -> Vec<CellCode> {
        let state = |row: &Row| match row.cells[3] {
            Cell::Code { code, .. } => code,
            _ => panic!(),
        };
        r.meta.tables[0].rows.iter().map(state).collect()
    };
    // Зона нечувствительности: a_1 неустойчиво при любом K больше границы
    let r = ask(own(&["4/(p*(0.5*p+1)^2)"], (9, &["1", "0.5"])), region(RegionBy::K, "0.1", "10"))
        .unwrap();
    assert_eq!(states(&r), [CellCode::CycleAbsent, CellCode::CycleBorder, CellCode::CycleUnstable]);
    assert!(has(&r, ReasonCode::RegionUnstable) && !has(&r, ReasonCode::RegionLeast));
    // Условно устойчивый контур: у границы неустойчивые, дальше есть и устойчивые
    let w: &[&str] = &["(p+1)^2/(p^3*(0.05*p+1)^2)"];
    let r = ask(own(w, (8, &["1", "0.5"])), region(RegionBy::K, "0.05", "50")).unwrap();
    assert_eq!(states(&r)[2], CellCode::CyclePresent);
    assert!(has(&r, ReasonCode::RegionUnstableStart) && !has(&r, ReasonCode::RegionLeast));
    assert!(!has(&r, ReasonCode::RegionUnstable));
}

/// У типа 6 тоже есть полоса δ: расчёта два. R-4.3d-13.
#[test]
fn relay_laws_have_two_methods() {
    let methods = |n: (u32, &'static [&'static str])| {
        let own = scheme(&[(Position::W, 21, &["8/(p+1)^3"]), (Position::N, n.0, n.1)]);
        let r = ask(own, region(RegionBy::K, "0.5", "2")).unwrap();
        r.meta.tables[0].rows.iter().filter(|r| matches!(r.cells[0], Cell::Code { .. })).count()
    };
    assert_eq!(methods((5, &["1", "0.2", "0.3"])), 2);
    assert_eq!(methods((6, &["1", "0.2", "0.3"])), 2);
    assert_eq!(methods((9, &["1", "0.2"])), 1);
}

#[test]
fn region_refusals() {
    let ask = |study| ask(uc07("2.15"), study).unwrap_err();
    assert_eq!(ask(region(RegionBy::B, "0", "1")).reason, Some(ReasonCode::RegionNoLetter));
    let p = ask(region(RegionBy::K, "0", "1"));
    assert_eq!((p.msg, p.reason), (Some(MsgCode::M037), Some(ReasonCode::RegionGainPositive)));
    assert_eq!(ask(region(RegionBy::A, "2", "2")).msg, Some(MsgCode::M037));
    let mut own = uc07("2.15");
    own.elements[4].params[0] = "A".into();
    let p = super::ask(own, region(RegionBy::A, "0.1", "1")).unwrap_err();
    assert_eq!(p.reason, Some(ReasonCode::RegionLetterInLaw));
    // У закона без полосы реле расчёт один
    let own = scheme(&[(Position::W, 21, &["8/(p+1)^3"]), (Position::N, 8, &["1", "1"])]);
    let r = super::ask(own, region(RegionBy::K, "0.5", "2")).unwrap();
    let rows = &r.meta.tables[0].rows;
    let named = rows.iter().filter(|r| matches!(r.cells[0], Cell::Code { .. })).count();
    assert_eq!(named, 1);
    // K_кр = 8
    near(borders(&r)[0].1, 1.0, 1e-5, "граница K");
}

// ------------------------------------------------------- переходная по корням

fn text(r: &Reply) -> String {
    write(&r.meta.formulas[0].node, FormulaStyle::Text, Lang::En).unwrap()
}

/// W = 2/(p + 1), H = 1: h = 2/3·(1 − e^(−3t)).
#[test]
fn step_by_one_root() {
    let r = ask(scheme(&[(Position::W, 3, &["2", "1"])]), Study::StepByRoots {}).unwrap();
    let d = &r.meta.diagrams[0];
    assert_eq!((d.kind, d.curves[1].role), (DiagramKind::StepByRoots, CurveRole::Second));
    let c = &d.curves[0];
    for (t, h) in r.columns[c.x as usize].iter().zip(&r.columns[c.y as usize]) {
        near(*h, 2.0 / 3.0 * (1.0 - exp(-3.0 * t)), 1e-15, "h(t)");
    }
    // Численная — точками: линия закрыла бы расхождение. Их около ста
    assert_eq!(d.curves[1].join, Join::None);
    let n = r.columns[d.curves[1].x as usize].len();
    assert!((100..=103).contains(&n), "{n}");
    near(value(&r, 0, I::SteadyState), 2.0 / 3.0, 1e-15, "h(∞)");
    assert_eq!(cell(&r, 0, I::SteadyState).source, Some(IndicatorSource::ExactLimit));
    near(value(&r, 0, I::StepAtZero), 0.0, 1e-15, "h(0)");
    assert!(value(&r, 0, I::StepDeviation) < 1e-6);
    assert_eq!(text(&r), "0.66667 \u{2212} 0.66667·e^(\u{2212}3·t)");
}

/// Комплексная пара и растущая составляющая: предела нет, и это сказано.
#[test]
fn step_formulas_of_pairs_and_growth() {
    // Φ = 1/(p² + p + 1)
    let own = |w| scheme(&[(Position::W, 21, &[w]), (Position::H, 1, &["0"])]);
    let r = ask(own("1/(p^2+p+1)"), Study::StepByRoots {}).unwrap();
    let want = "1 + e^(\u{2212}0.5·t)·(\u{2212}cos(0.86603·t) \u{2212} 0.57735·sin(0.86603·t))";
    assert_eq!(text(&r), want);
    let r = ask(own("1/(p-1)"), Study::StepByRoots {}).unwrap();
    assert_eq!(absent(&r, 0, I::SteadyState), ReasonCode::Unstable);
    assert_eq!(text(&r), "\u{2212}1 + e^t");
    let r = ask(own("1/(p^2+1)"), Study::StepByRoots {}).unwrap();
    assert_eq!(absent(&r, 0, I::SteadyState), ReasonCode::OnBoundary);
}

/// W в формуле, H = 0: Φ = W.
fn alone(w: &str) -> SystemInput {
    scheme(&[(Position::W, 21, &[w]), (Position::H, 1, &["0"])])
}

/// Кратные полюсы и интеграторы: дробь, h(t) из таблицы преобразований и почему нет
/// предела. Знаки минуса — U+2212, в таблице для чтения стоит дефис.
#[test]
fn step_formulas_of_multiple_poles() {
    use ReasonCode::{OnBoundary, Unstable};
    let table = [
        ("1/(p+1)^2", "1 - e^(-t) - t·e^(-t)", None),
        (
            "1/(p+1)^5",
            "1 - e^(-t) - t·e^(-t) - 0.5·t^2·e^(-t) - 0.16667·t^3·e^(-t) - 0.041667·t^4·e^(-t)",
            None,
        ),
        ("(p+3)/((p+1)^2*(p+2))", "1.5 - e^(-t) - 2·t·e^(-t) - 0.5·e^(-2·t)", None),
        ("2/(0.1*p+1)^3", "2 - 2·e^(-10·t) - 20·t·e^(-10·t) - 100·t^2·e^(-10·t)", None),
        ("1/(100*p+1)^2", "1 - e^(-0.01·t) - 0.01·t·e^(-0.01·t)", None),
        ("1/(p*(p+1)^2)", "-2 + t + 2·e^(-t) + t·e^(-t)", Some(OnBoundary)),
        ("1/p", "t", Some(OnBoundary)),
        ("1/(p^2+1)", "1 - cos(t)", Some(OnBoundary)),
        // кратный полюс на оси растёт
        ("1/p^2", "0.5·t^2", Some(Unstable)),
        ("1/(p^2*(p+1))", "1 - t + 0.5·t^2 - e^(-t)", Some(Unstable)),
        ("1/(p^2+1)^2", "1 - cos(t) - 0.5·t·sin(t)", Some(Unstable)),
        ("1/(p*(p^2+1)^2)", "t - 1.5·sin(t) + 0.5·t·cos(t)", Some(Unstable)),
        ("1/(p-1)^2", "1 - e^t + t·e^t", Some(Unstable)),
        (
            "1/(p^2+0.4*p+1)^2",
            "1 + e^(-0.2·t)·(-cos(0.9798·t) - 0.31044·sin(0.9798·t)) \
             + t·e^(-0.2·t)·(0.10417·cos(0.9798·t) - 0.51031·sin(0.9798·t))",
            None,
        ),
    ];
    for (w, want, no_limit) in table {
        let r = ask(alone(w), Study::StepByRoots {}).unwrap();
        let want = want.replace('-', "\u{2212}");
        assert_eq!(text(&r), want, "{w}");
        let node = &r.meta.formulas[0].node;
        let russian = write(node, FormulaStyle::Text, Lang::Ru).unwrap();
        assert_eq!(russian, want.replace('.', ","), "{w}");
        match no_limit {
            Some(reason) => assert_eq!(absent(&r, 0, I::SteadyState), reason, "{w}"),
            None => assert_eq!(
                cell(&r, 0, I::SteadyState).source,
                Some(IndicatorSource::ExactLimit),
                "{w}"
            ),
        }
        // формула в нуле — ноль, с численной сходится, оговорок нет
        assert_eq!(value(&r, 0, I::StepAtZero), 0.0, "{w}");
        let c = &r.meta.diagrams[0].curves[0];
        let top = r.columns[c.y as usize].iter().fold(0.0, |a: f64, v| a.max(v.abs()));
        near(value(&r, 0, I::StepDeviation), 0.0, 1e-7 * top, w);
        assert!(r.meta.notes.is_empty() && c.runs.is_empty(), "{w}: {:?}", r.meta.notes);
    }
    // та же строка идёт в KaTeX
    let latex = |w, lang| {
        let r = ask(alone(w), Study::StepByRoots {}).unwrap();
        write(&r.meta.formulas[0].node, FormulaStyle::Latex, lang).unwrap()
    };
    let ru = "1-e^{-t}-t\\cdot e^{-t}-0{,}5\\cdot t^{2}\\cdot e^{-t}";
    assert_eq!(latex("1/(p+1)^3", Lang::Ru), ru);
    assert_eq!(latex("1/(p+1)^3", Lang::En), ru.replace("{,}", "."));
    assert_eq!(
        latex("1/(p^2+1)^2", Lang::En),
        "1-\\cos\\left(t\\right)-0.5\\,t\\,\\sin\\left(t\\right)"
    );
}

/// Близкие полюсы: одна запись помечена словами, другой хватает лишних цифр.
#[test]
fn step_formula_says_when_it_is_approximate() {
    let r = ask(alone("1/((p+1)*(1.0001*p+1)*(1.0002*p+1)*(1.0003*p+1))"), Study::StepByRoots {});
    let r = r.unwrap();
    let note = r.meta.notes.iter().find(|n| n.reason == Some(ReasonCode::StepApproximate));
    let note = note.expect("пометка");
    assert_eq!(note.severity, Severity::Warning);
    assert!(format!("{:?}", note.args["error"]).contains("2.5E-6"), "{:?}", note.args);
    // h(0) показан по самой формуле, а кривая точна
    let start = value(&r, 0, I::StepAtZero);
    // в процентах наибольшего
    assert!(start != 0.0 && start.abs() < 1e-5, "{start:e}");
    let unit = cell(&r, 0, I::StepAtZero).value.unwrap().unit;
    assert_eq!(unit, tay4_api::number::Unit::Percent);
    assert!(value(&r, 0, I::StepDeviation) < 1e-12);
    // Шестнадцать полюсов через 0,05: формула уже негодна, а кривая верна
    let many: Vec<_> = (0..16).map(|k| format!("(p+{})", 1.0 + 0.05 * f64::from(k))).collect();
    let r = ask(alone(&format!("1/({})", many.join("*"))), Study::StepByRoots {}).unwrap();
    let note = r.meta.notes.iter().find(|n| n.reason == Some(ReasonCode::StepUnfit));
    assert_eq!(note.expect("негодна").severity, Severity::Warning);
    assert!(!has(&r, ReasonCode::StepApproximate));
    assert!(value(&r, 0, I::StepAtZero).abs() > 1.0);
    assert!(value(&r, 0, I::StepDeviation) < 1e-9);
    let r = ask(alone("1/((p+1)*(p+1.00001))"), Study::StepByRoots {}).unwrap();
    assert!(!has(&r, ReasonCode::StepApproximate) && !has(&r, ReasonCode::StepUnfit));
    let want = "0.99999 - 100000·e^(-t) + 99999·e^(-1.00001·t)".replace('-', "\u{2212}");
    assert_eq!(text(&r), want);
}

#[test]
fn step_refusals() {
    let own = |w| scheme(&[(Position::W, 21, &[w]), (Position::H, 1, &["0"])]);
    let why = |s| {
        let p = ask(s, Study::StepByRoots {}).unwrap_err();
        assert_eq!(p.msg, Some(MsgCode::M034));
        p.reason.unwrap()
    };
    // Кратный полюс и интегратор — не отказ; отказ — когда не остаётся верных цифр
    assert_eq!(why(own("1/(p^2+0.02*p+1)^12")), ReasonCode::StepClosePoles);
    assert_eq!(why(uc07("1")), ReasonCode::StepNonlinear);
    let delay = scheme(&[(Position::W, 4, &["1", "0.5", "1", "1", "1"])]);
    let p = ask(delay, Study::StepByRoots {}).unwrap_err();
    assert_eq!(p.reason, Some(ReasonCode::StepDelay));
    assert_eq!(p.at.unwrap().position, Some(Position::W));
}

// ------------------------------------------------------ показатели по точкам

/// Готовая кривая даёт те же показатели, что процесс, из которого она взята.
#[test]
fn indicators_of_a_stored_curve() {
    let process = Study::Process {
        from: Some("0".into()),
        to: Some("20".into()),
        second: None,
        band: Band::Five,
        resume: None,
    };
    let whole = ask(uc03("3"), process).unwrap();
    let limit = value(&whole, 0, I::SteadyState);
    let by = |steady, diagram| {
        let mut r =
            request(uc03("3"), Study::CurveIndicators { diagram, band: Band::Five, steady });
        r.columns = whole.columns[..2].to_vec();
        run(&r, &mut Log::default(), &())
    };
    let Outcome::Done(r) = by(SteadyRef::Exact { value: limit }, DiagramKind::Process) else {
        panic!()
    };
    for id in [I::SteadyState, I::Maximum, I::Overshoot, I::PeakTime, I::SettlingTime] {
        let (got, want) = (value(&r, 0, id), value(&whole, 0, id));
        near(got, want, 1e-3 * want.abs(), &format!("{id:?}"));
    }
    assert_eq!(absent(&r, 0, I::Integral1), ReasonCode::PointsNoError);
    let Outcome::Done(r) = by(SteadyRef::Tail, DiagramKind::Process) else { panic!() };
    assert_eq!(cell(&r, 0, I::SteadyState).source, Some(IndicatorSource::Tail));
    let Outcome::Failed(p, None) = by(SteadyRef::Tail, DiagramKind::Nyquist) else { panic!() };
    assert_eq!(p.reason, Some(ReasonCode::PointsOnlyProcess));
    // Скачок: левая точка — не узел, и всплеск в ней — не вершина
    let stored = |t: Vec<f64>, y: Vec<f64>| {
        let study = Study::CurveIndicators {
            diagram: DiagramKind::Process,
            band: Band::Five,
            steady: SteadyRef::Exact { value: 1.0 },
        };
        let mut r = request(uc03("3"), study);
        r.columns = vec![t, y];
        match run(&r, &mut Log::default(), &()) {
            Outcome::Done(r) => r,
            other => panic!("{other:?}"),
        }
    };
    let t: Vec<f64> = (0..=40).map(|k| f64::from(k) * 0.25).collect();
    let y: Vec<f64> = t.iter().map(|t| 1.0 - exp(-t) * (1.0 + t) + 0.3 * t * exp(-t)).collect();
    let (mut t2, mut y2) = (t.clone(), y.clone());
    t2.insert(20, t[20]);
    y2.insert(20, 9.0);
    let (plain, jump) = (stored(t.clone(), y.clone()), stored(t2, y2));
    for id in [I::Maximum, I::SettlingTime] {
        let read = |r: &Reply| (cell(r, 0, id).value, cell(r, 0, id).reason.clone());
        assert_eq!(read(&jump), read(&plain), "{id:?}");
    }
    // Начала опыта на кривой нет: вершина могла остаться левее
    let late = stored(t.iter().map(|t| t + 1.0).collect(), y);
    assert!(cell(&late, 0, I::Overshoot).value.is_none());
    // Столбцов нет — запрос негодный
    let study = Study::CurveIndicators {
        diagram: DiagramKind::Process,
        band: Band::Five,
        steady: SteadyRef::Tail,
    };
    assert_eq!(ask(uc03("3"), study).unwrap_err().reason, Some(ReasonCode::BadRequest));
}
