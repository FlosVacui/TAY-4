//! Процесс, весовая и портрет. Числа — UC-05…UC-07, `docs/math/f_process.md`,
//! `docs/math/k2_analysis.md`.

use tay4_api::diagram::{DiagramKind, Guide, Jump, JumpNode, Zoom};
use tay4_api::problem::Severity;
use tay4_api::reply::{Indicator, IndicatorId as I, IndicatorSource as From_};

use super::*;

type Reply = Envelope<StudyResult>;

fn window(to: &str) -> Study {
    with(to, None, Band::Five)
}

fn with(to: &str, second: Option<Signal>, band: Band) -> Study {
    let to = (!to.is_empty()).then(|| to.to_owned());
    Study::Process { from: None, to, second, band, resume: None }
}

fn indicator(r: &Reply, id: I) -> &Indicator {
    let found = r.meta.indicators[0].items.iter().find(|i| i.id == id);
    found.unwrap_or_else(|| panic!("нет показателя {id:?}"))
}

fn value(r: &Reply, id: I) -> f64 {
    let i = indicator(r, id);
    i.value.unwrap_or_else(|| panic!("{id:?}: {:?}", i.reason)).n
}

fn absent(r: &Reply, id: I) -> ReasonCode {
    let i = indicator(r, id);
    assert!(i.value.is_none(), "{id:?}: {:?}", i.value);
    i.reason.as_ref().unwrap().reason.unwrap()
}

fn near(got: f64, want: f64, limit: f64, what: &str) {
    assert!((got - want).abs() <= limit, "{what}: {got}, а нужно {want}");
}

/// Запрос в режиме 1.1.
fn compat(system: SystemInput, study: Study, step: &str) -> Outcome {
    let mut r = request(system, study);
    r.meta.calc.mode = CalcMode::Compat11;
    r.meta.calc.step = step.into();
    run(&r, &mut Log::default(), &())
}

/// UC-07: реле с зоной, порядок N → R → W, f = 9 до 10 с, τ — буква A.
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

/// UC-06: R = 1/p.
fn uc06(k: &str) -> SystemInput {
    system(&[(Position::W, 5, &["A", "0", "0.73", "0.37"]), (Position::R, 6, &["1", "0"])], k, "")
}

/// Простое апериодическое звено в петле: W = K/(p + 1), R = H = 1.
fn lag(changed: &[(Position, u32, &[&str])]) -> SystemInput {
    let mut all: Vec<(Position, u32, &[&str])> =
        vec![(Position::W, 3, &["1", "1"]), (Position::R, 1, &["1"])];
    all.retain(|c| changed.iter().all(|own| own.0 != c.0));
    all.extend(changed);
    system(&all, "", "")
}

// ------------------------------------------------------------------- UC-05…07

/// Таблица UC-05: семь K, окна 10 и 40 с. K в запросе — с 14 знаками: в таблице он не
/// округлён.
#[test]
fn uc05_table() {
    let critical = 1.5571 * 2.27 / 0.316_017 - 1.0;
    let rows = [
        (0.10, 0.504_580, 10.112, 4.1156, 49.542),
        (0.15, 0.604_389, 17.391, 3.7880, 39.561),
        (0.20, 0.670_725, 24.206, 4.9975, 32.927),
        (0.25, 0.718_010, 30.481, 4.8709, 28.199),
        (0.30, 0.753_419, 36.255, 6.0353, 24.658),
        (0.35, 0.780_928, 41.587, 5.9511, 21.907),
        (0.40, 0.802_915, 46.531, 7.1383, 19.708),
    ];
    for (share, steady, sigma, settling, error) in rows {
        let k = format!("{:.14}", share * critical);
        for to in ["10", "40"] {
            let r = ask(uc03(&k), window(to)).unwrap();
            let what = format!("K = {share}, {to} с");
            near(value(&r, I::SteadyState), steady, 6e-7, &what);
            near(value(&r, I::Overshoot), sigma, 6e-4, &what);
            near(value(&r, I::SteadyError), error, 6e-4, &what);
            // На 10 с при 0,35·Kкр кривая ещё дрейфует: tр не выводится (М-K-095)
            if share == 0.35 && to == "10" {
                assert_eq!(absent(&r, I::SettlingTime), ReasonCode::NotSettled);
                let sigma = indicator(&r, I::Overshoot);
                assert_eq!(sigma.reason.as_ref().unwrap().reason, Some(ReasonCode::ByWindow));
                continue;
            }
            near(value(&r, I::SettlingTime), settling, 6e-5, &what);
            assert!(indicator(&r, I::Overshoot).reason.is_none());
            // Опора — точный предел у каждого показателя кривой, интегралы — состояния
            for i in &r.meta.indicators[0].items {
                let states = matches!(i.id, I::Integral1 | I::Integral2);
                let want = if states { From_::States } else { From_::ExactLimit };
                assert_eq!(i.source, Some(want), "{:?}", i.id);
            }
        }
    }
}

#[test]
fn uc05_panel_marks_and_band() {
    let r = ask(uc03("4.0739580465609"), window("40")).unwrap();
    // `f_process.md`: h_max = 1,176521 при 1,874435; tр = 7,138295
    near(value(&r, I::Maximum), 1.176_521, 6e-7, "ymax");
    near(value(&r, I::PeakTime), 1.874_435, 6e-7, "tм");
    near(value(&r, I::SettlingTime), 7.138_295, 1e-6, "tр");
    assert_eq!(value(&r, I::Oscillations), 2.0);
    let d = &r.meta.diagrams[0];
    assert_eq!((d.kind, d.zoom), (DiagramKind::Process, Zoom::Process));
    assert_eq!((d.home.x.from, d.home.x.to), (0.0, 40.0));
    let peak = d.marks.iter().find(|m| m.kind == MarkKind::Peak).unwrap();
    near(peak.x, 1.874_435, 6e-7, "отметка tм");
    near(peak.y, 1.176_521, 6e-7, "отметка ymax");
    let settling = d.marks.iter().find(|m| m.kind == MarkKind::Settling).unwrap();
    near((settling.y / 0.802_915 - 1.0).abs(), 0.05, 2e-6, "край полосы");
    let [Guide::Band { from, to, .. }, Guide::Level { y, .. }] = d.guides[..] else { panic!() };
    near(from / y, 0.95, 1e-12, "полоса");
    near(to / y, 1.05, 1e-12, "полоса");
    // Щелчок по показателю ставит курсор на его точку
    let at = indicator(&r, I::SettlingTime).at.unwrap();
    assert_eq!((at.x, at.y), (settling.x, settling.y));
    // Полоса меняет только tр и N (М-K-122)
    let two = ask(uc03("4.0739580465609"), with("40", None, Band::Two)).unwrap();
    assert!(value(&two, I::SettlingTime) > value(&r, I::SettlingTime) + 0.5);
    for id in [I::SteadyState, I::Overshoot, I::PeakTime, I::RiseTime, I::Integral1] {
        assert_eq!(value(&two, id), value(&r, id), "{id:?}");
    }
    assert_eq!(two.columns, r.columns);
}

/// UC-06, K = 0,92058: σ = 24,142 %, tр = 7,7038, ε — точный ноль. Предел точный,
/// поэтому и на 10 с числа те же.
#[test]
fn uc06_astatic() {
    for to in ["10", "40"] {
        let r = ask(uc06("0.92058"), window(to)).unwrap();
        assert_eq!((value(&r, I::SteadyState), value(&r, I::SteadyError)), (1.0, 0.0));
        near(value(&r, I::Overshoot), 24.142_09, 6e-6, "σ");
        near(value(&r, I::SettlingTime), 7.703_825, 1e-6, "tр");
        near(value(&r, I::PeakTime), 3.687_650, 1e-6, "tм");
    }
}

/// UC-07: автоколебания реле. Амплитуда — наибольшее y последнего периода, частота —
/// по нему же; эталон — `f_process.md`, раздел 4.
#[test]
fn uc07_cycles() {
    for (tau, amplitude, late, omega) in [
        ("1", 4.014_489, 0.038, 1.190_537),
        ("1.6", 4.468_265, 0.068, 0.999_080),
        ("2.15", 4.451_384, 0.214, 0.905_497),
        ("3", 4.150_875, 0.061, 0.820_612),
        ("4", 3.676_958, -0.419, 0.761_818),
    ] {
        let r = ask(uc07(tau), window("50")).unwrap();
        // Наибольшее y на 40…50 с — как меряет сценарий
        let d = &r.meta.diagrams[0];
        let (t, y) = (&r.columns[d.curves[0].x as usize], &r.columns[d.curves[0].y as usize]);
        let from = t.partition_point(|&t| t < 40.0);
        let top = y[from..].iter().copied().fold(f64::MIN, f64::max);
        near(100.0 * (top / amplitude - 1.0), late, 0.006, &format!("τ = {tau}, 40…50 с"));
        near(value(&r, I::CycleAmplitude), amplitude, 0.007 * amplitude, tau);
        near(value(&r, I::CycleFrequency), omega, 0.002 * omega, tau);
        // Точного предела нет, хвост не установился: σ и tр не выдумываются
        for id in [I::SteadyState, I::Overshoot, I::SettlingTime, I::SteadyError] {
            assert_eq!(absent(&r, id), ReasonCode::CycleLasts);
        }
        assert!(r.meta.notes.is_empty(), "{:?}", r.meta.notes);
    }
    // Ниже области существования колебания затухают: |y| на 30…50 с — 0,192893
    let r = ask(uc07("0.35"), window("50")).unwrap();
    let from = r.columns[0].partition_point(|&t| t < 30.0);
    let top = r.columns[1][from..].iter().map(|y| y.abs()).fold(0.0, f64::max);
    near(top, 0.192_893, 2e-6, "τ = 0,35");
    assert_eq!(absent(&r, I::CycleAmplitude), ReasonCode::NoCycle);
}

/// «Автоколебания» — только установившиеся: до предела меньше 1 %. Пределы — счёт до
/// 600 с (RV-4.3c-5). τ = 0,5 и 6,5 — затухнут, 5,5 и 5,65 — ещё на 3–4 % выше цикла.
#[test]
fn unsettled_relay_oscillations_are_not_cycles() {
    for (tau, limit) in [("0.58", 2.7993), ("0.6", 2.9121), ("0.7", 3.3234), ("5", 3.1767)] {
        let r = ask(uc07(tau), window("50")).unwrap();
        near(value(&r, I::CycleAmplitude), limit, 0.01 * limit, tau);
    }
    for tau in ["0.5", "0.53", "0.54", "0.55", "5.5", "5.65", "6", "6.5"] {
        let r = ask(uc07(tau), window("50")).unwrap();
        for id in [I::CycleAmplitude, I::CycleFrequency] {
            assert_eq!(absent(&r, id), ReasonCode::CycleChanging, "τ = {tau}");
        }
        // Предел есть или нет, а размах ещё меняется: «не установился», не «автоколебания»
        assert_eq!(absent(&r, I::SteadyState), ReasonCode::NotSettled, "τ = {tau}");
        // Среднее и дрейф хвоста у колебаний ничего не значат (R-4.3c-37)
        assert!(r.meta.notes.is_empty(), "{:?}", r.meta.notes);
    }
    let r = ask(uc07("5.5"), window("50")).unwrap();
    let why = indicator(&r, I::CycleAmplitude).reason.clone().unwrap();
    let ArgValue::Text(change) = &why.args["change"] else { panic!() };
    near(change.parse().unwrap(), -2.8, 0.1, "изменение за период");
}

/// Насыщение в схеме UC-03: медленное затухание, рост, граница, вынужденные колебания.
/// Ни одно из них — не автоколебания (R-4.3c-31).
#[test]
fn slow_and_forced_oscillations_are_not_cycles() {
    let critical = 10.184_895_116_401_965;
    let own = |share: f64, f: (u32, &[&str])| {
        let k = format!("{:.12}", share * critical);
        let own = [
            (Position::W, 5, &["A", "0", "0.73", "0.37"][..]),
            (Position::R, 10, &["1.17"]),
            (Position::N, 8, &["1", "0.5"]),
            (Position::F, f.0, f.1),
        ];
        ask(system(&own, &k, ""), window("50")).unwrap()
    };
    let pulse: (u32, &[&str]) = (4, &["1", "0.1"]);
    let level: (u32, &[&str]) = (1, &["0.1"]);
    for share in [0.95, 0.97, 0.98, 0.99, 0.995, 0.9999, 0.99995, 1.0001, 1.001, 1.005, 1.02, 1.05]
    {
        for f in [pulse, level] {
            let r = own(share, f);
            let why = absent(&r, I::CycleAmplitude);
            assert_eq!(why, ReasonCode::CycleChanging, "{share} {f:?}");
            // Меньше сотой процента за период числом не пишется (R-4.3c-44)
            let args = &indicator(&r, I::CycleAmplitude).reason.as_ref().unwrap().args;
            let ArgValue::Text(slow) = &args["slow"] else { panic!() };
            let near_border = (share - 1.0_f64).abs() < 7e-5;
            assert_eq!(slow == "yes", near_border, "{share} {args:?}");
        }
    }
    // Настоящий цикл: насыщение держит размах
    let r = own(1.2, pulse);
    near(value(&r, I::CycleAmplitude), 2.3296, 1e-3, "K = 1,2 Kкр");
    // Точно на границе размах постоянен, но задан импульсом, а не нелинейностью
    let own_ = system(
        &[
            (Position::W, 21, &["6/(p*(p+1)*(p+2))"]),
            (Position::R, 1, &["1"]),
            (Position::N, 8, &["1", "0.5"]),
            (Position::F, 4, &["0.5", "0.1"]),
        ],
        "",
        "",
    );
    let r = ask(own_.clone(), window("50")).unwrap();
    assert_eq!(absent(&r, I::CycleAmplitude), ReasonCode::CycleLinear);
    assert_ne!(absent(&r, I::SteadyState), ReasonCode::CycleLasts);
    // В режиме 1.1 — то же, а у настоящего цикла N работает
    let old = |own: SystemInput| match compat(own, window("50"), "0.01") {
        Outcome::Done(r) => r,
        other => panic!("{other:?}"),
    };
    assert_eq!(absent(&old(own_), I::CycleAmplitude), ReasonCode::CycleLinear);
    let k = format!("{:.12}", 1.2 * critical);
    let real = system(
        &[
            (Position::W, 5, &["A", "0", "0.73", "0.37"]),
            (Position::R, 10, &["1.17"]),
            (Position::N, 8, &["1", "0.5"]),
            (Position::F, 4, &["1", "0.1"]),
        ],
        &k,
        "",
    );
    near(value(&old(real), I::CycleAmplitude), 2.3296, 1e-3, "K = 1,2 Kкр, режим 1.1");
    // Синус на входе: колебания вынужденные, и предела ждать нечего
    for share in [0.2, 1.2] {
        let r = own(share, (3, &["1", "1", "0"]));
        assert_eq!(absent(&r, I::CycleAmplitude), ReasonCode::CycleForced, "{share}");
        assert_eq!(absent(&r, I::SteadyState), ReasonCode::NoInputLimit, "{share}");
    }
}

/// Двухпозиционное регулирование: цикл мал рядом со средним, и полоса ±5 % его
/// накрывает. Установлением это не становится, какой бы полоса ни была (R-4.3c-40).
#[test]
fn a_thermostat_keeps_oscillating() {
    let own = |f: &'static str, w: &'static str, law: &'static [&'static str]| {
        let own = [
            (Position::W, 21, &[w][..]),
            (Position::R, 1, &["1"]),
            (Position::N, 3, law),
            (Position::F, 1, &[f]),
        ];
        // Массив живёт до конца выражения
        system(&own.map(|(p, k, v)| (p, k, v)), "", "")
    };
    let boiler = || own("80", "120/((8*p+1)*(0.6*p+1))", &["1", "1"]);
    for band in [Band::Five, Band::Two] {
        let r = ask(boiler(), with("50", None, band)).unwrap();
        near(value(&r, I::CycleAmplitude), 2.569, 2e-3, "амплитуда");
        near(value(&r, I::CycleMean), 78.64, 1e-2, "середина");
        for id in [I::SteadyState, I::Overshoot, I::SettlingTime, I::SteadyError] {
            assert_eq!(absent(&r, id), ReasonCode::CycleLasts, "{id:?}");
        }
        // Ни полосы, ни линии y∞, ни слов о хвосте
        assert!(r.meta.diagrams[0].guides.is_empty() && r.meta.notes.is_empty());
    }
    let Outcome::Done(r) = compat(boiler(), window("50"), "0.01") else { panic!() };
    // Шаг 0,025 с при периоде 2,6 с: размах гуляет на 3 %, и числа с точностью 1 % нет
    assert_eq!(absent(&r, I::CycleAmplitude), ReasonCode::CycleJitters);
    assert_eq!(absent(&r, I::SteadyState), ReasonCode::CycleLasts);
    // Совет верен: мельче шаг — есть число
    let Outcome::Done(r) = compat(boiler(), window("50"), "0.0005") else { panic!() };
    near(value(&r, I::CycleAmplitude), 2.569, 1e-2, "режим 1.1, мелкий шаг");
    // Реле, которое сработало и замолчало, установлению не мешает
    let r = ask(own("0.5", "0.2/(p+1)", &["1", "1"]), window("20")).unwrap();
    near(value(&r, I::SteadyState), 0.2, 1e-6, "y∞");
}

/// Период короче восьми узлов сетки: цикл есть, и по плотному выводу он виден. «По хвосту
/// установилось» здесь было бы неверно.
#[test]
fn fast_cycles_are_seen_between_nodes() {
    let own = system(
        &[
            (Position::W, 5, &["5.636", "0", "2.188", "0.2061"]),
            (Position::R, 1, &["1"]),
            (Position::N, 2, &["1.169", "0", "0", "0"]),
            (Position::F, 2, &["2.96", "0.5164"]),
        ],
        "",
        "",
    );
    let r = ask(own, window("50")).unwrap();
    assert_eq!(absent(&r, I::SteadyState), ReasonCode::CycleLasts);
    let a = value(&r, I::CycleAmplitude);
    assert!((0.0016..0.0024).contains(&a), "{a}");
}

/// Режим 1.1: переключения привязаны к шагу, и размах вечно гуляет на доли процента.
/// Цикл при этом есть, и в следующих окнах — тоже (R-4.3c-39).
#[test]
fn compat_cycles_are_recognised_window_after_window() {
    for (tau, limit) in [("0.8", 3.649), ("1.6", 4.4683), ("2.5", 4.372)] {
        let mut path = None;
        for k in 0..4 {
            let mut study = window("50");
            if let Study::Process { resume, .. } = &mut study {
                *resume = path;
            }
            let Outcome::Done(r) = compat(uc07(tau), study, "0.01") else { panic!() };
            near(value(&r, I::CycleAmplitude), limit, 0.01 * limit, &format!("{tau}, окно {k}"));
            path = r.meta.path;
        }
    }
}

/// Полином из одной первой степени — линейная система: автоколебаний не бывает
/// (R-4.3c-41). Периодов мало — так и сказано, а не «колебаний нет» (R-4.3c-43).
#[test]
fn proportional_law_and_short_windows() {
    let own = system(
        &[
            (Position::W, 21, &["1/p^2"]),
            (Position::R, 1, &["1"]),
            (Position::N, 7, &["1"]),
            (Position::F, 1, &["1"]),
        ],
        "",
        "",
    );
    let r = ask(own, window("50")).unwrap();
    assert!(r.meta.indicators[0].items.iter().all(|i| i.id != I::CycleAmplitude));
    let own = system(
        &[
            (Position::W, 21, &["1/(p*(45*p+1))"]),
            (Position::R, 1, &["1"]),
            (Position::N, 3, &["1", "0.2"]),
            (Position::F, 1, &["1"]),
        ],
        "",
        "",
    );
    let r = ask(own, window("50")).unwrap();
    assert_eq!(absent(&r, I::CycleAmplitude), ReasonCode::CycleTooFew);
    assert!(r.meta.notes.is_empty(), "{:?}", r.meta.notes);
    // Полного периода ещё нет: реле с широким гистерезисом; воздействие постоянно лишь
    // с 39,9 с
    for (w, law, f) in [
        ("1/(p*(45*p+1))", ["1", "2"], (1, &["1"][..])),
        ("1/(p*(p+1)*(0.5*p+1))", ["2", "0.05"], (2, &["1", "0.2508"][..])),
        ("0.3156/(p*(1.852*p+1)*(0.8366*p+1))", ["0.7708", "0"], (2, &["0.9445", "0.206"])),
        ("2.22/(p*(0.3103*p+1)*(3.972*p+1))", ["0.7666", "0"], (2, &["0.658", "0.2202"])),
    ] {
        let own = system(
            &[
                (Position::W, 21, &[w]),
                (Position::R, 1, &["1"]),
                (Position::N, 3, &law),
                (Position::F, f.0, f.1),
            ],
            "",
            "",
        );
        let r = ask(own, window("50")).unwrap();
        assert_eq!(absent(&r, I::CycleAmplitude), ReasonCode::CycleTooFew, "{w}");
        assert!(r.meta.notes.is_empty(), "{:?}", r.meta.notes);
    }
}

/// Размахи 1,860; 1,555; 0,913 повторяются без конца: числа нет, и ждать его незачем
/// (R-4.3c-42).
#[test]
fn a_cycle_of_several_swings_is_named() {
    let own = system(
        &[
            (Position::W, 21, &["11.85/((0.3357*p+1)*(0.5306*p+1)*(2.778*p+1))"]),
            (Position::R, 10, &["0.3899"]),
            (Position::N, 4, &["1.058", "0.8372"]),
            (Position::F, 4, &["1.376", "7.356"]),
        ],
        "",
        "",
    );
    let own = SystemInput { order: BlockOrder::N, ..own };
    let r = ask(own, window("50")).unwrap();
    assert_eq!(absent(&r, I::CycleAmplitude), ReasonCode::CycleRepeats);
    let why = indicator(&r, I::CycleAmplitude).reason.clone().unwrap();
    assert_eq!(why.args["count"], ArgValue::Number(3.0));
}

/// Линейная система колеблется на границе устойчивости: автоколебаний у неё не бывает,
/// и клеток о них нет.
#[test]
fn linear_oscillations_have_no_cycle_cells() {
    let r = ask(uc03("10.1849"), window("50")).unwrap();
    assert!(r.meta.indicators[0].items.iter().all(|i| i.id != I::CycleAmplitude));
}

/// Амплитуда — полуразмах, середина отдельно (R-4.3c-30): интегратор и реле при f = 1,
/// y = 0,1227…1,8773.
#[test]
fn a_shifted_cycle_has_its_mean() {
    let own = |f: &'static str| {
        let own = system(
            &[
                (Position::W, 21, &["1/(p*(p+1)*(0.5*p+1))"]),
                (Position::R, 1, &["1"]),
                (Position::N, 2, &["2", "0.05", "0.05", "0"]),
                (Position::F, 1, &[f]),
            ],
            "",
            "",
        );
        ask(SystemInput { order: BlockOrder::N, ..own }, window("50")).unwrap()
    };
    let r = own("1");
    near(value(&r, I::CycleAmplitude), 0.8773, 2e-4, "амплитуда");
    near(value(&r, I::CycleMean), 1.0, 1e-3, "середина");
    // Вокруг нуля середины нет: у UC-07 она меньше процента
    let r = ask(uc07("2.15"), window("50")).unwrap();
    assert!(r.meta.indicators[0].items.iter().all(|i| i.id != I::CycleMean));
}

// -------------------------------------------------------------------- кривые

/// Выход реле — вторая кривая: ступеньки парами точек, y при этом гладкая.
#[test]
fn relay_output_is_drawn_with_jumps() {
    let r = ask(uc07("2.15"), with("50", Some(Signal::X), Band::Five)).unwrap();
    let [y, x] = &r.meta.diagrams[0].curves[..] else { panic!() };
    assert_eq!((y.id.as_str(), x.id.as_str()), ("y", "x"));
    assert!(y.jumps.is_empty() && x.jumps.len() > 10, "{}", x.jumps.len());
    let (t, x_) = (&r.columns[x.x as usize], &r.columns[x.y as usize]);
    for j in &x.jumps {
        let k = j.at as usize;
        assert!(t[k] == t[k + 1] && (x_[k + 1] - x_[k]).abs() > 2.0, "{j:?}");
    }
    assert!(x_.iter().all(|v| [-2.1, 0.0, 2.1].contains(v)));
    // y во второй раз не рисуется
    let r = ask(uc07("2.15"), with("50", Some(Signal::Y), Band::Five)).unwrap();
    assert_eq!(r.meta.diagrams[0].curves.len(), 1);
}

/// Точки, которые добавил скачок другой кривой, узлами не считаются: показатели и
/// замечания те же, что без неё. Скачок f — между узлами, в хвосте, где y ещё движется.
#[test]
fn second_curve_changes_no_numbers() {
    let late = lag(&[(Position::N, 8, &["5", "5"]), (Position::F, 6, &["0.01", "1.9713"])]);
    let late = SystemInput {
        elements: late
            .elements
            .into_iter()
            .map(|e| if e.position == Position::V { step_input(e) } else { e })
            .collect(),
        ..late
    };
    for (system, to, second) in
        [(late, "2", Signal::F), (uc07("1"), "50", Signal::X), (uc07("0.35"), "50", Signal::X)]
    {
        let one = ask(system.clone(), window(to)).unwrap();
        let two = ask(system, with(to, Some(second), Band::Five)).unwrap();
        assert!(!two.meta.diagrams[0].curves[1].jumps.is_empty());
        assert!(two.columns[0].len() > one.columns[0].len());
        assert_eq!(one.meta.indicators, two.meta.indicators);
        assert_eq!(one.meta.notes, two.meta.notes);
    }
}

/// Единичная ступенька вместо нуля.
fn step_input(e: ElementInput) -> ElementInput {
    ElementInput { params: vec!["1".into()], ..e }
}

/// Скачок g виден прямо в y: ступенька в узле сетки и между узлами.
#[test]
fn output_jumps_with_the_disturbance() {
    for (at, node) in [("5", JumpNode::Right), ("5.0013", JumpNode::None)] {
        let r = ask(lag(&[(Position::Disturbance, 6, &["0.2", at])]), window("10")).unwrap();
        let c = &r.meta.diagrams[0].curves[0];
        let [Jump { at: k, node: got }] = c.jumps[..] else { panic!("{:?}", c.jumps) };
        assert_eq!(got, node);
        let y = &r.columns[c.y as usize];
        near(y[k as usize + 1] - y[k as usize], 0.2, 1e-9, "скачок");
        // Показатели считают по узлам: точка скачка между ними веса не имеет
        near(value(&r, I::SteadyState), 0.6, 1e-12, "y∞");
    }
}

#[test]
fn subject_names_every_letter_of_the_process() {
    let mut own = lag(&[(Position::F, 1, &["C"]), (Position::W, 3, &["A", "1"])]);
    own.letters.a = Some("2".into());
    own.letters.c = Some("3".into());
    let r = ask(own, window("10")).unwrap();
    let subject: Vec<_> = r.meta.subject.iter().map(|s| (s.letter, s.text.as_str())).collect();
    assert_eq!(subject, [(Letter::A, "2"), (Letter::C, "3")]);
    near(value(&r, I::SteadyState), 2.0, 1e-12, "C подставлена");
}

// ---------------------------------------------------------------------- окно

#[test]
fn window_is_chosen_or_checked() {
    let end = |system, study| {
        let r = ask(system, study).unwrap();
        let path = r.meta.path.clone().unwrap();
        assert_eq!(*r.columns[0].last().unwrap(), path.to.parse::<f64>().unwrap());
        (path.to, reasons(&r.meta.notes))
    };
    // W = 1/(p + 1) в петле: корень −2, T = 3 (М-F-001)
    assert_eq!(end(lag(&[]), window("")), ("3".into(), vec![]));
    assert_eq!(end(uc07("1"), window("")).0, "10");
    // Правее 50 с окно не бывает, и это сказано
    assert_eq!(end(lag(&[]), window("80")), ("50".into(), vec![ReasonCode::WindowLimited]));
    // Клетки кратны 0,01 с
    assert_eq!(end(lag(&[]), window("3.33")), ("3.35".into(), vec![]));
    let p = ask(lag(&[]), window("0")).unwrap_err();
    assert_eq!(p.msg, Some(MsgCode::M050));
}

/// Шаг S задаёт сетку: 20/S интервалов (М-F-002). Слишком мелкий — отказ с причиной,
/// и готовой части он не обещает.
#[test]
fn step_sets_the_grid() {
    let of = |step: &str| {
        let mut r = request(lag(&[]), window("10"));
        r.meta.calc.step = step.into();
        run(&r, &mut Log::default(), &())
    };
    let Outcome::Done(r) = of("0.1") else { panic!() };
    assert_eq!(r.columns[0].len(), 201);
    let Outcome::Failed(p, None) = of("0.000001") else { panic!() };
    assert_eq!((p.msg, p.reason), (Some(MsgCode::M048), Some(ReasonCode::StepLimit)));
}

// ------------------------------------------------------- причины и замечания

#[test]
fn missing_numbers_have_reasons() {
    // Неустойчивая: 1/(p − 1) без обратной связи
    let own = system(&[(Position::W, 21, &["1/(p-1)"]), (Position::H, 1, &["0"])], "", "");
    let r = ask(with_r(own), window("10")).unwrap();
    for id in [I::SteadyState, I::Maximum, I::Overshoot, I::SettlingTime, I::SteadyError] {
        assert_eq!(absent(&r, id), ReasonCode::Unstable, "{id:?}");
    }
    // Интегралы конечны и у неё
    assert!(value(&r, I::Integral1) > 1e3);
    // Апериодический процесс: σ — ноль, вершины нет
    let r = ask(lag(&[]), window("10")).unwrap();
    assert_eq!(value(&r, I::Overshoot), 0.0);
    assert_eq!(absent(&r, I::PeakTime), ReasonCode::NoOvershoot);
    // Нарастание: ln 9 / 2
    near(value(&r, I::RiseTime), 1.098_612_288_668, 1e-9, "tн");
    // Задания нет: ε не с чем сравнить, y∞ ≈ 0 нормировать нельзя
    let own = lag(&[(Position::F, 1, &["0"]), (Position::V, 4, &["1", "1"])]);
    let r = ask(own, window("10")).unwrap();
    assert_eq!(value(&r, I::SteadyState), 0.0);
    assert_eq!(absent(&r, I::Overshoot), ReasonCode::NearZeroSteady);
    assert_eq!(absent(&r, I::SteadyError), ReasonCode::ZeroReference);
    // Задание — синусоида: предела нет, хвост не установился
    let own = lag(&[(Position::F, 3, &["1", "2", "0"])]);
    let r = ask(own, window("10")).unwrap();
    for id in [I::SteadyState, I::Overshoot, I::SettlingTime, I::SteadyError] {
        assert_eq!(absent(&r, id), ReasonCode::NoInputLimit, "{id:?}");
    }
    // И у медленно растущего: хвост ровный, но это не предел (R-4.3c-34)
    let r = ask(lag(&[(Position::F, 1, &["1", "0.001"])]), window("10")).unwrap();
    assert_eq!(absent(&r, I::SteadyState), ReasonCode::NoInputLimit);
    // На границе устойчивости — своя причина (R-4.3c-33)
    let own = system(
        &[
            (Position::W, 21, &["1/(p*(p+1))"]),
            (Position::H, 1, &["0"]),
            (Position::F, 4, &["1", "1"]),
        ],
        "",
        "",
    );
    let r = ask(with_r(own), window("40")).unwrap();
    assert_eq!(absent(&r, I::SteadyState), ReasonCode::OnBoundary);
    // Окно мало: до 90 % не дошли, вершина впереди
    let own = system(&[(Position::W, 21, &["1/(p^2+0.4*p)"])], "", "");
    let r = ask(with_r(own), window("1")).unwrap();
    assert_eq!(absent(&r, I::RiseTime), ReasonCode::LevelNotReached);
    assert_eq!(absent(&r, I::SettlingTime), ReasonCode::NotSettled);
}

fn with_r(mut own: SystemInput) -> SystemInput {
    own.elements[1].params = vec!["1".into()];
    own
}

/// ε без единичной обратной связи: число прежнее, но сказано, что это за число
/// (R-4.3c-32). Инерционность в H единичности не мешает: важен H(0).
#[test]
fn steady_error_needs_unit_feedback() {
    let note = |h: (u32, &[&str])| {
        let r = ask(lag(&[(Position::H, h.0, h.1)]), window("20")).unwrap();
        let i = indicator(&r, I::SteadyError);
        (i.value.unwrap().n, i.reason.as_ref().and_then(|p| p.reason))
    };
    assert_eq!(note((1, &["1"])), (50.0, None));
    assert_eq!(note((3, &["1", "0.1"])).1, None);
    let (error, why) = note((1, &["0"]));
    assert_eq!((error, why), (0.0, Some(ReasonCode::FeedbackNotUnit)));
    near(note((1, &["2"])).0, 200.0 / 3.0, 1e-12, "ε");
}

/// Хвост как опора: N включена, а процесс установился. Все числа — «по хвосту».
#[test]
fn tail_is_the_basis_when_there_is_no_limit() {
    // Насыщение с наклоном 5, до которого вход не доходит
    let own = lag(&[(Position::N, 8, &["5", "5"])]);
    let r = ask(own, window("20")).unwrap();
    let i = indicator(&r, I::SteadyState);
    assert_eq!(i.source, Some(From_::Tail));
    near(i.value.unwrap().n, 5.0 / 6.0, 1e-6, "y∞ по хвосту");
    assert_eq!(indicator(&r, I::SettlingTime).source, Some(From_::Tail));
}

#[test]
fn sliding_names_the_way_out() {
    // Квантователь в быстрой петле: скольжение по границе кванта (М-F-016)
    let own = lag(&[(Position::N, 10, &["1"]), (Position::F, 1, &["0.7"])]);
    let r = run(&request(own.clone(), window("10")), &mut Log::default(), &());
    let Outcome::Failed(p, Some(part)) = r else { panic!("{r:?}") };
    assert_eq!((p.msg, p.reason), (Some(MsgCode::M065), Some(ReasonCode::SlidingMode)));
    // Готовая часть видна, продолжать нечего, чисел по ней нет
    assert!(part.columns[0].len() > 40 && !part.meta.complete);
    assert_eq!(part.meta.path, None);
    assert_eq!(absent(&part, I::Overshoot), ReasonCode::Interrupted);
    // Совет — режим 1.1: там процесс считается
    let Outcome::Done(r) = compat(own, window("10"), "0.01") else { panic!() };
    assert!(r.meta.complete);
}

#[test]
fn compat_numbers_are_by_nodes() {
    let Outcome::Done(r) = compat(uc03("4.0739580465609"), window("10"), "0.01") else { panic!() };
    // Сетка 0,005 с: σ и tр отличаются в 4–5 знаке, опора — тот же точный предел
    near(value(&r, I::Overshoot), 46.531, 2e-3, "σ");
    near(value(&r, I::SettlingTime), 7.138_29, 1e-4, "tр");
    assert_eq!(indicator(&r, I::Overshoot).source, Some(From_::ExactLimit));
    assert_eq!(indicator(&r, I::Integral1).source, Some(From_::Archive));
    // Шаг раскачивает быстрый корень: отказ до счёта, части нет
    let own = system(&[(Position::W, 21, &["1/(0.001*p+1)"])], "", "");
    let r = compat(with_r(own), window("10"), "0.1");
    let Outcome::Failed(p, None) = r else { panic!("{r:?}") };
    assert_eq!((p.msg, p.reason), (Some(MsgCode::M048), Some(ReasonCode::UnstableStep)));
}

/// То, о чём ядро предупреждает, доходит до ответа. М-F-010, М-F-011, М-F-016.
#[test]
fn doubts_of_the_core_are_said() {
    let find = |r: &Reply, code| {
        let found = r.meta.notes.iter().find(|n| n.reason == Some(code)).cloned();
        let found = found.unwrap_or_else(|| panic!("{code:?}: {:?}", r.meta.notes));
        assert_eq!(found.severity, Severity::Warning);
        found
    };
    // Импульс короче шага РК4
    let own = lag(&[(Position::F, 9, &["1", "0.0001", "1"])]);
    let Outcome::Done(r) = compat(own, window("10"), "0.1") else { panic!() };
    assert_eq!(find(&r, ReasonCode::ShortPulse).args["inputs"], ArgValue::Text("f".into()));
    // Частые переключения: кривая чувствительна к данным
    let own = system(
        &[
            (Position::W, 21, &["0.83264/((0.08517*p+1)*(0.02304*p+1))"]),
            (Position::R, 1, &["0.60015"]),
            (Position::G, 20, &["0.28342", "0.1"]),
            (Position::N, 6, &["0.78266", "0.16742", "0.16742"]),
            (Position::F, 2, &["0.802", "0.2348"]),
            (Position::Disturbance, 2, &["1.3765", "0.5763"]),
        ],
        "",
        "",
    );
    let r = ask(own, window("5")).unwrap();
    let note = find(&r, ReasonCode::CurveSensitive);
    let ArgValue::Text(error) = &note.args["error"] else { panic!() };
    assert!((1e-4..1.0).contains(&error.parse::<f64>().unwrap()), "{error}");
    // Вычитаются большие воздействия
    let own = system(
        &[
            (Position::W, 21, &["exp(-0.5*p)/(0.05*p+1)"]),
            (Position::R, 1, &["1"]),
            (Position::F, 1, &["10000000001"]),
            (Position::Z, 1, &["10000000000"]),
        ],
        "",
        "",
    );
    find(&ask(own, window("5")).unwrap(), ReasonCode::CurveRounding);
}

/// u(t) = N(1 − u(t − 0,1)), N(x) = 1,9x²: u кусочно-постоянно, и ошибка округления за
/// период удваивается. RV-5.6-bug007-1, `map.py`.
fn square_map(gain: &str) -> SystemInput {
    let own = system(
        &[
            (Position::W, 3, &["A", "1"]),
            (Position::R, 1, &["1"]),
            (Position::H, 1, &["0"]),
            (Position::G, 20, &["1", "0.1"]),
            (Position::N, 7, &["0", "1.9"]),
        ],
        gain,
        "",
    );
    SystemInput { order: BlockOrder::N, ..own }
}

/// Осциллятор с ломаной N: 74 пересечения порогов за 30 с. RV-5.6-bug007-1, X_1#42.
fn broken_line() -> SystemInput {
    let table = [
        "-1952", "-2013", "-781", "486.4", "-0.7536", "0", "0.7536", "0", "781", "-520.1", "1952",
        "2541",
    ];
    let own = system(
        &[
            (Position::W, 3, &["1", "1"]),
            (Position::R, 1, &["1"]),
            (Position::H, 1, &["0"]),
            (Position::G, 21, &["12.81/(p^2+0.861*p)"]),
            (Position::N, 12, &table),
            (Position::F, 1, &["0"]),
            (Position::V, 3, &["447.1", "3.563"]),
        ],
        "",
        "",
    );
    SystemInput { order: BlockOrder::N, ..own }
}

fn warned(r: &Reply, code: ReasonCode) -> usize {
    let own = r.meta.notes.iter().filter(|n| n.reason == Some(code));
    own.inspect(|n| assert_eq!(n.severity, Severity::Warning)).count()
}

/// Кривая гарантирована не до конца: замечание есть у каждого исследования, которое
/// считает процесс, а числа с этой кривой не публикуются. М-F-016.
#[test]
fn numbers_of_a_doubtful_curve_are_not_published() {
    let curve = [
        I::SteadyState,
        I::Maximum,
        I::Overshoot,
        I::PeakTime,
        I::RiseTime,
        I::SettlingTime,
        I::Oscillations,
        I::Integral1,
        I::Integral2,
        I::CycleAmplitude,
        I::CycleFrequency,
    ];
    for (own, to) in [(square_map("1"), "10"), (broken_line(), "30")] {
        let r = ask(own, window(to)).unwrap();
        assert_eq!(warned(&r, ReasonCode::CurveSensitive), 1);
        for id in curve {
            assert_eq!(absent(&r, id), ReasonCode::CurveUnreliable, "{id:?}");
        }
        let d = &r.meta.diagrams[0];
        assert!(d.marks.is_empty() && d.guides.is_empty());
    }
    // До момента из замечания всё как обычно
    let r = ask(square_map("1"), window("3")).unwrap();
    assert_eq!(warned(&r, ReasonCode::CurveSensitive), 0);
    assert!(value(&r, I::Integral1) > 0.0);
    // Весовая: реакция на ступеньку — та же кривая
    let r = ask(square_map("1"), Study::Weight {}).unwrap();
    assert_eq!(warned(&r, ReasonCode::CurveSensitive), 1);
    for id in [I::StepEnd, I::WeightArea, I::WeightPeak, I::WeightPeakTime] {
        assert_eq!(absent(&r, id), ReasonCode::CurveUnreliable, "{id:?}");
    }
    // Портрет: у каждой траектории свой момент
    let r = ask(square_map("1"), Study::PhasePortrait {}).unwrap();
    assert_eq!(warned(&r, ReasonCode::TrackSensitive), 5);
    assert_eq!(absent(&r, I::PortraitScale), ReasonCode::CurveUnreliable);
    // Поиск минимума: числа остаются, но с пометкой
    let grid = StepGrid { from: "0.5".into(), to: "1.5".into(), step: "0.5".into() };
    let study = Study::Minimum { a: grid, b: None, settling: "10".into(), show: None };
    let r = ask(square_map("1"), study).unwrap();
    let count = warned(&r, ReasonCode::BestSensitive);
    assert!((1..=2).contains(&count), "{count}");
    let first = indicator(&r, I::Integral1);
    let reason = first.reason.as_ref().and_then(|p| p.reason);
    assert!(first.value.is_some() && reason == Some(ReasonCode::CurveUnreliable));
}

/// Вариант минимума, выбранный по номеру, проверяется, как и лучшие. R-bug007-9.
#[test]
fn a_variant_shown_by_its_number_is_marked() {
    let grid = StepGrid { from: "0.5".into(), to: "1.5".into(), step: "0.5".into() };
    let show = |own, number| {
        let settling = "10".into();
        let a = grid.clone();
        ask(own, Study::Minimum { a, b: None, settling, show: Some(number) }).unwrap()
    };
    let best = |r: &Reply| {
        let number = |row: &tay4_api::reply::Row| match &row.cells[1] {
            Cell::Value { value, .. } => value.n,
            other => panic!("{other:?}"),
        };
        r.meta.tables[0].rows.iter().map(number).collect::<Vec<_>>()
    };
    let (mut shown, mut own) = (0, 0);
    for number in 0..3 {
        let r = show(square_map("1"), number);
        assert!(reasons(&r.meta.notes).contains(&ReasonCode::VariantShown));
        // О лучшем сказано один раз: своим замечанием
        if best(&r).contains(&f64::from(number)) {
            assert_eq!(warned(&r, ReasonCode::VariantSensitive), 0);
            own += 1;
        } else {
            assert_eq!(warned(&r, ReasonCode::VariantSensitive), 1);
            let note = r.meta.notes.iter().find(|n| n.reason == Some(ReasonCode::VariantSensitive));
            assert_eq!(note.unwrap().args["number"], ArgValue::Number(f64::from(number)));
            shown += 1;
        }
    }
    assert!(shown > 0 && own > 0, "{shown} {own}");
}

/// Черновик ползунка: второго расчёта нет, чисел с кривой — тоже, и сказано почему. Тот
/// же запрос без признака считает всё заново. R-bug007-10.
#[test]
fn a_draft_is_not_checked_and_says_so() {
    let ids = [
        (window("10"), &[I::SteadyState, I::Maximum, I::Integral1, I::CycleAmplitude][..]),
        (Study::Weight {}, &[I::StepEnd, I::WeightPeak]),
        (Study::PhasePortrait {}, &[I::PortraitScale]),
    ];
    let sensitive = [ReasonCode::CurveSensitive, ReasonCode::TrackSensitive];
    let doubts =
        |r: &Reply| r.meta.notes.iter().filter(|n| sensitive.contains(&n.reason.unwrap())).count();
    for (study, ids) in ids {
        let own = square_map("1");
        let draft = ask_draft(own.clone(), study.clone()).unwrap();
        assert_eq!(doubts(&draft), 0);
        assert!(reasons(&draft.meta.notes).contains(&ReasonCode::CurveDraft));
        for &id in ids {
            assert_eq!(absent(&draft, id), ReasonCode::CurveDraft, "{id:?}");
        }
        // Отпустили: черновик за ответ не сходит, кривая — та же до бита
        let full = ask(own, study).unwrap();
        assert!(!reasons(&full.meta.notes).contains(&ReasonCode::CurveDraft));
        assert!(doubts(&full) > 0);
        assert!(ids.iter().all(|&id| absent(&full, id) == ReasonCode::CurveUnreliable));
        assert_eq!(draft.columns, full.columns);
    }
    // Верная кривая: числа появляются после проверки
    let draft = ask_draft(uc07("2.15"), window("50")).unwrap();
    assert_eq!(absent(&draft, I::CycleAmplitude), ReasonCode::CurveDraft);
    assert!(value(&ask(uc07("2.15"), window("50")).unwrap(), I::CycleAmplitude) > 0.0);
    // Строка процесса у гармонической линеаризации — о том же
    let harmonic = Study::Harmonic { to: Some("50".into()) };
    let draft = ask_draft(uc07("2.15"), harmonic).unwrap();
    assert!(reasons(&draft.meta.notes).contains(&ReasonCode::CurveDraft));
    let last = draft.meta.indicators.last().unwrap();
    let amplitude = last.items.iter().find(|i| i.id == I::CycleAmplitude).unwrap();
    let reason = amplitude.reason.as_ref().and_then(|p| p.reason);
    assert_eq!((amplitude.value, reason), (None, Some(ReasonCode::CurveDraft)));
    // Линейной схеме проверять нечего: её черновик — уже ответ
    for study in [window("5"), Study::Weight {}] {
        let draft = ask_draft(lag(&[]), study.clone()).unwrap();
        assert_eq!(draft, ask(lag(&[]), study).unwrap());
    }
}

/// Строка процесса у гармонической линеаризации: то же замечание и та же причина.
#[test]
fn harmonic_says_that_its_process_is_doubtful() {
    let own = system(
        &[
            (Position::W, 21, &["0.83264/((0.08517*p+1)*(0.02304*p+1))"]),
            (Position::R, 1, &["0.60015"]),
            (Position::G, 20, &["0.28342", "0.1"]),
            (Position::N, 6, &["0.78266", "0.16742", "0.16742"]),
            (Position::F, 2, &["0.802", "0.2348"]),
            (Position::Disturbance, 2, &["1.3765", "0.5763"]),
        ],
        "",
        "",
    );
    let r = ask(own, Study::Harmonic { to: Some("5".into()) }).unwrap();
    assert_eq!(warned(&r, ReasonCode::CurveSensitive), 1);
    let process = r.meta.indicators.last().unwrap();
    assert_eq!(process.cycle, Some(tay4_api::reply::CycleKind::Process));
    for id in [I::CycleAmplitude, I::CycleFrequency] {
        let i = process.items.iter().find(|i| i.id == id).unwrap();
        let reason = i.reason.as_ref().and_then(|p| p.reason);
        assert_eq!((i.value, reason), (None, Some(ReasonCode::CurveUnreliable)));
    }
    // UC-07: процесс гарантирован, числа на месте
    let r = ask(uc07("2.15"), Study::Harmonic { to: Some("50".into()) }).unwrap();
    assert_eq!(warned(&r, ReasonCode::CurveSensitive), 0);
    assert!(r.meta.indicators.last().unwrap().items.iter().any(|i| i.value.is_some()));
}

/// Расхождение мельче последней показанной цифры числа не портит.
#[test]
fn a_slight_doubt_keeps_the_numbers() {
    let r = ask(uc07("2.15"), window("50")).unwrap();
    assert_eq!(warned(&r, ReasonCode::CurveSensitive), 0);
    assert!(value(&r, I::CycleAmplitude) > 0.0);
}

#[test]
fn assembly_refusals_are_the_same_as_everywhere() {
    let own = system(&[(Position::W, 12, &["1"])], "", "");
    for study in [window("10"), Study::Weight {}, Study::PhasePortrait {}] {
        assert_eq!(ask(own.clone(), study).unwrap_err().msg, Some(MsgCode::M007));
    }
    // Запаздывание больше истории: у окна — MSG-014, у исследований — MSG-051
    let own = lag(&[(Position::H, 20, &["1", "30000"])]);
    assert_eq!(ask(own.clone(), window("0.05")).unwrap_err().msg, Some(MsgCode::M014));
    let p = ask(own, Study::Weight {}).unwrap_err();
    assert_eq!(p.msg, Some(MsgCode::M051));
}

// -------------------------------------------------------- весовая и портрет

/// М-K-080, М-K-081: W = 2/(p + 1), h = ⅔(1 − e⁻³ᵗ), w = 2e⁻³ᵗ на [0; 2].
#[test]
fn weight_and_step() {
    let r =
        ask(lag(&[(Position::W, 3, &["2", "1"]), (Position::F, 2, &["5", "1"])]), Study::Weight {})
            .unwrap();
    let d = &r.meta.diagrams[0];
    assert_eq!(d.kind, DiagramKind::Weight);
    let [w, h] = &d.curves[..] else { panic!() };
    assert_eq!((w.id.as_str(), h.id.as_str()), ("weight", "step"));
    let (t, w, h) = (&r.columns[w.x as usize], &r.columns[w.y as usize], &r.columns[h.y as usize]);
    assert_eq!((t.len(), t[2000]), (2001, 2.0));
    near(h[2000], 0.665_014_165_216, 1e-9, "h(2)");
    near(w[2000], 0.004_957_504_353, 1e-9, "w(2)");
    assert_eq!((h[0], w[0]), (0.0, 2.0));
    near(value(&r, I::StepEnd), 0.665_014_165_216, 1e-9, "h(T)");
    near(value(&r, I::WeightArea), 0.665_014_663_976, 1e-9, "площадь");
    assert_eq!((value(&r, I::WeightPeak), value(&r, I::WeightPeakTime)), (2.0, 0.0));
    // N включена: w — производная отклика
    let r = ask(lag(&[(Position::N, 8, &["5", "5"])]), Study::Weight {}).unwrap();
    assert_eq!(reasons(&r.meta.notes), [ReasonCode::WeightNonlinear]);
}

/// М-K-051, М-K-052: W = 1/(p + 1): y₀ = s·u, ẏ₀ = 1 − 2su.
#[test]
fn portrait_has_five_tracks() {
    use ReasonCode::{PortraitWindow, ProcessOverflow, TrackFailed};
    let r = ask(lag(&[]), Study::PhasePortrait {}).unwrap();
    let d = &r.meta.diagrams[0];
    let u = value(&r, I::PortraitScale);
    // Окно — 3 с: корень −2
    near(u, 0.5 * (1.0 - tay4_core::math::exp(-6.0)), 1e-9, "u");
    let starts: Vec<_> = d.marks.iter().filter(|m| m.kind == MarkKind::Start).collect();
    assert_eq!((d.curves.len(), starts.len()), (5, 5));
    for (m, s) in starts.iter().zip([0.0, -1.0, -0.5, 0.5, 1.0]) {
        near(m.x, s * u, 1e-12, "y₀");
        near(m.y, 1.0 - 2.0 * s * u, 1e-9, "ẏ₀");
    }
    let c = &d.curves[0];
    assert_eq!(r.columns[c.x as usize].len(), 2001);
    assert_eq!(c.param.unwrap().quantity, Quantity::Time);
    let to = r.meta.notes.iter().find(|n| n.reason == Some(PortraitWindow)).unwrap();
    assert_eq!(to.args["to"], ArgValue::Text("3".into()));
    // Траектория, которая не посчиталась, названа вместе с причиной
    // e′ = −e(1,8 − e): из e = 1 процесс сходится, из e = 2 уходит в бесконечность
    let own = system(&[(Position::W, 21, &["1/p"]), (Position::N, 7, &["1.8", "-1"])], "", "");
    let r = ask(with_r(own), Study::PhasePortrait {}).unwrap();
    assert_eq!(r.meta.diagrams[0].curves.len(), 4);
    let notes: Vec<_> = r.meta.notes.iter().map(|n| n.reason.unwrap()).collect();
    assert_eq!(notes, [PortraitWindow, TrackFailed, ProcessOverflow]);
    assert_eq!(r.meta.notes[1].args["value"], ArgValue::Text("-1".into()));
}

/// Отмена на любом месте: части у исследований нет, у процесса — есть.
#[test]
fn cancelled_studies_have_no_part() {
    for study in [Study::Weight {}, Study::PhasePortrait {}] {
        let stop = After(AtomicUsize::new(5));
        let r = run(&request(uc03("2"), study), &mut Log::default(), &stop);
        assert_eq!(r, Outcome::Cancelled(None));
    }
}
