//! Поиск минимума целиком: сетка → корни → горизонт → процесс → лучшие.
//! `docs/math/g_minimum.md`, контрольные числа М-G-001…М-G-009.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use common::*;
use tay4_control::Position::{G, InF, InV, N, R, W};
use tay4_control::minimum::*;
use tay4_control::{BlockOrder, CalcParams, Halt, Letter, LoopReason, Mode, NumberText};
use tay4_core::cancel::Cancel;

const ONE: [&str; 3] = ["1", "1", "0"];
const NONE: [&str; 3] = ["", "", ""];

/// Запрос с полями текстом.
struct Case {
    variant: tay4_control::Variant,
    params: CalcParams,
    a: Range,
    b: Range,
    settling: NumberText,
    curves: bool,
    limits: Limits,
}

fn number(t: &str) -> NumberText {
    NumberText::parse(t).unwrap()
}

fn case(cells: &[Cell<'_>], a: [&str; 3], b: [&str; 3], settling: &str) -> Case {
    let range = |[from, to, step]: [&str; 3]| Range {
        from: number(from),
        to: number(to),
        step: number(step),
    };
    Case {
        variant: variant(cells),
        params: CalcParams::default(),
        a: range(a),
        b: range(b),
        settling: number(settling),
        curves: false,
        limits: Limits::default(),
    }
}

impl Case {
    fn compat(mut self) -> Self {
        self.params.set_mode(Mode::Compat11);
        self
    }
    fn step(mut self, step: &str) -> Self {
        assert!(self.params.set_step(step));
        self
    }
    fn search(&self) -> Search {
        self.try_search().unwrap()
    }
    fn try_search(&self) -> Result<Search, Refusal> {
        Search::new(&Request {
            variant: &self.variant,
            params: &self.params,
            order: BlockOrder::RN,
            a: &self.a,
            b: &self.b,
            settling: &self.settling,
            curves: self.curves,
            limits: self.limits,
        })
    }
    fn report(&self) -> Report {
        let mut s = self.search();
        assert!(s.run(&(), &()));
        s.report()
    }
}

/// Все варианты по номеру обхода.
fn variants(case: &Case) -> (Report, Vec<Variant>) {
    let (mut s, all) = (case.search(), Seen::default());
    assert!(s.run(&(), &all));
    let mut all = all.0.into_inner().unwrap();
    all.sort_by_key(|v| v.number);
    (s.report(), all)
}

#[derive(Default)]
struct Seen(Mutex<Vec<Variant>>);

impl Watch for Seen {
    fn variant(&self, variant: Variant, _: u64) {
        self.0.lock().unwrap().push(variant);
    }
}

#[track_caller]
fn near(got: f64, want: f64, relative: f64) {
    assert!((got / want - 1.0).abs() <= relative, "{got} ≠ {want}: {:e}", got / want - 1.0);
}

/// Оценки единственного варианта с W = `w` при A = 1.
fn single(w: &str, settling: &str, compat: bool) -> Scores {
    let mut c = case(&[(W, 21, &[w]), STEP], ONE, NONE, settling);
    if compat {
        c = c.compat();
    }
    let r = c.report();
    assert_eq!((r.count, r.total, r.message()), (1, 1, "MSG-016"), "{r:?}");
    r.best[0].unwrap().scores
}

#[test]
fn m_g_006_first_order() {
    // tр по корню −1: 3 с. Точные значения и прямоугольники на РК4
    let s = single("A/p", "", false);
    near(s.values[0], 0.950_212_931_632_136, 1e-12);
    near(s.values[1], 0.498_760_623_911_666_8, 1e-12);
    assert_eq!(s.values[2], 3.0);
    // ПД-25: T(I₁) = T·E_тр(y), T(I₂) = 2T·max|e|·E_тр; max|y| = 1 − e⁻³, max|e| = 1
    let path = 100.0 * (1e-9 * 0.950_212_931_632_136 + 1e-12);
    near(s.errors[0], 3.0 * path, 1e-9);
    near(s.errors[1], 6.0 * path, 1e-9);
    let s = single("A/p", "", true);
    near(s.values[0], 0.949_500_450_098_36, 2e-14);
    near(s.values[1], 0.498_012_857_046_23, 2e-14);
    // Граница прямоугольников: h·TV(|e|) = h(1 − e⁻³), h·TV(e²) = h(1 − e⁻⁶)
    near(s.errors[0], 0.0015 * 0.950_212_931_632_136, 1e-9);
    near(s.errors[1], 0.0015 * 0.997_521_247_823_333_6, 1e-9);
    // Быстрая мода: основной режим считает, у РК4 множитель шага 1645
    let fast = case(&[(W, 21, &["1000*A/p"]), STEP], ONE, NONE, "3").step("0.1");
    let r = fast.report();
    near(r.best[0].unwrap().scores.values[0], 0.001, 2e-6);
    near(r.best[1].unwrap().scores.values[1], 0.0005, 1e-9);
    let r = fast.compat().report();
    assert_eq!((r.count, r.message(), r.last_done), (0, "MSG-015", None));
    assert_eq!(r.skipped[0].reason, Skip::Process(Halt::Rk4Unstable));
    assert!(r.complete && r.best == [None; 3]);
}

#[test]
fn m_g_007_systems_with_kinks() {
    // Полный путь: корни → tр → T → I₁, I₂. Точные значения — mpmath
    for (w, t, first, second, rough) in [
        ("A/(p(p+1))", 6.0, 1.645_474_942_573_240_6, 0.998_816_261_849_035_9, [9.1e-4, 1.5e-3]),
        ("A/(p(p+2))", 3.0, 1.751_064_658_160_680_3, 1.224_592_790_189_169_8, [3.4e-4, 5.9e-4]),
        (
            "A/(p(p+1)(0.5p+1))",
            12.5,
            3.020_251_414_642_328_4,
            1.622_675_591_343_570_9,
            [9.9e-4, 1.9e-3],
        ),
        ("A/(p+1)^3", 6.0, 3.734_561_711_255_313, 2.582_499_712_286_885_4, [2.1e-4, 4.5e-4]),
        (
            "4*A/(p(p+0.4))",
            15.0,
            3.064_848_931_489_869_7,
            1.296_960_212_635_911_5,
            [1.2e-3, 2.9e-3],
        ),
    ] {
        let s = single(w, "", false);
        assert_eq!(s.values[2], t, "{w}");
        near(s.values[0], first, 1e-10);
        near(s.values[1], second, 1e-10);
        assert!((s.values[0] - first).abs() <= s.errors[0]);
        let c = single(w, "", true);
        assert_eq!(c.values[2], t, "{w}");
        for (k, exact) in [first, second].into_iter().enumerate() {
            near((1.0 - c.values[k] / exact) / rough[k], 1.0, 0.06);
            assert!((c.values[k] - exact).abs() <= c.errors[k], "{w} {:?}", c.errors);
        }
    }
}

#[test]
fn m_g_007_squares_that_overflow() {
    // e = 2·10¹⁵⁴·e⁻ᵗ на [0; 0,1]: сам квадрат вне f64, интеграл — нет
    let cells = [(W, 21, &["A/p"][..]), (InF, 1, &["2e154"])];
    let c = case(&cells, ONE, NONE, "0.1").step("0.1");
    let s = c.report().best[1].unwrap().scores;
    near(s.values[0], 1.903_251_639_280_81e153, 1e-9);
    near(s.values[1], 3.625_384_938_440_36e307, 1e-9);
    let s = c.compat().report().best[1].unwrap().scores;
    near(s.values[1], 3.623_572_548_086_55e307, 1e-9);
    // e = e²⁰ᵗ, T = 20: истинное I₂ вне f64
    let r = case(&[(W, 21, &["-20*A/p"]), STEP], ONE, NONE, "20").report();
    assert_eq!((r.count, r.skipped[0].reason), (0, Skip::Process(Halt::Overflow)));
}

#[test]
fn m_g_003_criteria() {
    let relay: [Cell<'_>; 3] = [(W, 21, &["A/(p+1)"]), (N, 3, &["1", "0.1"]), STEP];
    assert_eq!(case(&relay, ONE, NONE, "").try_search().err(), Some(Refusal::NoSettlingTime));
    let r = case(&relay, ["1", "3", "1"], NONE, "10").report();
    assert_eq!((r.criteria, r.count), (2, 3));
    // tрег у всех одно: третьего «лучшего» нет
    assert_eq!((r.best[0].unwrap().scores.values[2], r.best[2]), (10.0, None));
    let plain = [(W, 21, &["1/(p+1)"][..]), STEP];
    assert_eq!(case(&plain, ONE, ONE, "").try_search().err(), Some(Refusal::NoLetters));
    let negative = case(&relay, ONE, NONE, "-1").try_search().err();
    assert_eq!(negative, Some(Refusal::NegativeSettlingTime));
    let r = case(&[(W, 21, &["A/(p+1)"]), STEP], ONE, NONE, "100").report();
    assert_eq!((r.criteria, r.best[0].unwrap().scores.values[2]), (2, 50.0));
}

#[test]
fn m_g_002_letters_of_the_grid() {
    // A и B из варианта не берутся, C — берётся; буквы B в схеме нет — ноль
    let mut c = case(&[(W, 21, &["A/(p+1)"]), (InF, 1, &["C"])], ["1", "2", "0.5"], ONE, "2");
    c.variant.letters.set(Letter::A, number("77"));
    c.variant.letters.set(Letter::C, number("4"));
    let (r, all) = variants(&c);
    assert_eq!((r.last_index, r.total), ([2, 0], 3));
    let letters: Vec<_> = all.iter().map(|v| (v.index, v.letters)).collect();
    assert_eq!(letters, [([0, 0], [1.0, 0.0]), ([1, 0], [1.5, 0.0]), ([2, 0], [2.0, 0.0])]);
    // e(0+) = 4, у y⁠∞ = 4K/(1 + K): I₁ при C = 4 — вчетверо больше
    c.variant.letters.set(Letter::C, number("1"));
    let one = c.report();
    near(r.best[0].unwrap().scores.values[0], 4.0 * one.best[0].unwrap().scores.values[0], 1e-9);
    // Узел вне f64 пропускает вариант, а не перебор
    let wide =
        case(&[(W, 21, &["1/(p+1)"]), (InF, 1, &["A"])], ["0", "1.5e308", "1e308"], NONE, "1");
    let (r, all) = variants(&wide);
    assert_eq!((r.total, all[2].outcome), (3, Err(Skip::NodeOutOfRange)));
    assert!(all[2].letters[0].is_nan() && r.complete);
    // Внутренний цикл — по A
    let two = case(&[(W, 21, &["A/(p+B)"]), STEP], ["1", "3", "1"], ["1", "2", "1"], "1");
    let (_, all) = variants(&two);
    let index: Vec<_> = all.iter().map(|v| v.index).collect();
    assert_eq!(index, [[0, 0], [1, 0], [2, 0], [0, 1], [1, 1], [2, 1]]);
}

#[test]
fn m_g_009_skipped_nodes() {
    // D = (1 + A)(p + 1)(p + 2): при A = −1 — ноль
    let g = [(W, 21, &["1/(p+1)"][..]), (G, 21, &["A*(p+2)/(p+1)"]), STEP];
    let r = case(&g, ["-2", "0", "1"], NONE, "").report();
    let reason = Skip::DegenerateLoop(LoopReason::DegenerateLoopLinks);
    assert_eq!((r.count, r.complete, r.message()), (2, true, "MSG-016"));
    assert_eq!(r.skipped, [SkipCount { reason, count: 1, first: 1 }]);
    assert_eq!(r.best[2].unwrap().scores.values[2], 3.0);
    let r = case(&g, ["-1", "-1", "0"], NONE, "").report();
    let links = LoopReason::DegenerateLoopLinks;
    assert_eq!((r.count, r.message(), r.loop_reason()), (0, "MSG-011", Some(links)));
    // N и мгновенная петля G: A = 0 — петли нет, A = 1 — узел пропущен
    let relay = [(W, 21, &["1/(p+1)"][..]), (N, 3, &["1", "0.1"]), (G, 1, &["A"]), STEP];
    let r = case(&relay, ["0", "1", "1"], NONE, "3").report();
    assert_eq!((r.count, r.skipped[0].first), (1, 1));
    assert_eq!(r.skipped[0].reason, Skip::DegenerateLoop(LoopReason::NonlinearLoop));
    // Запаздывание G не больше половины шага — только режим 1.1
    let late = [(W, 21, &["1/(p+1)"][..]), (N, 8, &["1", "10"]), (G, 20, &["0.5", "A"]), STEP];
    let c = case(&late, ["0.001", "0.001", "0"], NONE, "10");
    assert_eq!(c.report().count, 1);
    let r = c.compat().report();
    assert_eq!((r.count, r.message()), (0, "MSG-072"));
    // Неустойчивые — без счёта процесса
    let r = case(&[(W, 21, &["A/(p(p+1)(0.5p+1))"]), STEP], ["1", "5", "1"], NONE, "").report();
    assert_eq!((r.count, r.skipped[0].reason, r.skipped[0].count), (2, Skip::Unstable, 3));
}

#[test]
fn m_g_009_step_budget() {
    // τ = 10⁻⁶ на 50 с: 5·10⁷ шагов — отказ до счёта, перебор идёт дальше
    let c =
        case(&[(W, 21, &["1/(p+1)*exp(-A*p)"]), STEP], ["0.000001", "1.000001", "1"], NONE, "50");
    let (r, all) = variants(&c);
    assert_eq!(all[0].outcome, Err(Skip::Process(Halt::StepBudget)));
    assert_eq!((r.count, r.complete), (1, true));
}

#[test]
fn m_g_009_errors_stop_the_search() {
    // T = 5 с, h = 0,0025: τ = 2,555 — 1022 шага, дальше — отказ
    let w = [(W, 21, &["1/(p+1)*exp(-A*p)"][..]), STEP];
    let r = case(&w, ["2.555", "2.565", "0.0025"], NONE, "5").compat().report();
    assert_eq!((r.count, r.last_done, r.complete), (1, Some([0, 0]), false));
    assert_eq!(r.failure, Some((1, SearchError::DelayTooLong)));
    assert_eq!((r.message(), SearchError::DelayTooLong.message()), ("MSG-016", "MSG-014"));
    // Основной режим: D = 1 999 998 помещается, следующее — нет
    let r = case(&w, ["4999.995", "4999.9975", "0.0025"], NONE, "5").report();
    assert_eq!((r.count, r.failure), (1, Some((1, SearchError::DelayTooLong))));
    // Ошибка на первом варианте
    let bad = [(W, 21, &["1/(p+1)"][..]), (InF, 8, &["1", "A"])];
    let r = case(&bad, ["0", "2", "1"], NONE, "5").report();
    let (number, error) = r.failure.clone().unwrap();
    assert_eq!((r.count, r.message(), number, error.message()), (0, "MSG-015", 0, "MSG-007"));
    // Ошибка посередине: дальше неё в итог ничего не входит
    let r = case(&bad, ["2", "-3", "-1"], NONE, "5").report();
    assert_eq!((r.count, r.failure.unwrap().0, r.last_done), (2, 2, Some([1, 0])));
}

/// Останавливает счёт на каждом k-м опросе, пока не кончится запас остановок.
struct Every(usize, AtomicUsize);

impl Cancel for Every {
    fn is_cancelled(&self) -> bool {
        self.1.fetch_add(1, Ordering::Relaxed) % self.0 == self.0 - 1
    }
}

fn mixed(compat: bool) -> Case {
    // Есть устойчивые, неустойчивые, с вырождением петли и с запаздыванием
    let c = case(
        &[
            (W, 21, &["A/(p(0.4p+1))*exp(-0.1p)"]),
            (R, 21, &["B+0.3/(p+1)"]),
            (G, 20, &["-0.5", "0"]),
            (InV, 6, &["0.2", "1"]),
            STEP,
        ],
        ["0.2", "3", "0.4"],
        ["0.5", "3", "0.5"],
        "",
    );
    if compat { c.compat() } else { c }
}

#[test]
fn stopping_changes_nothing() {
    for compat in [false, true] {
        let c = mixed(compat).step("0.1");
        let (want, all) = variants(&c);
        assert!(want.count > 10 && want.skipped.len() >= 2, "{want:?}");
        let (mut s, seen) = (c.search(), Seen::default());
        let mut stops = 0;
        // Между остановками — всё больше опросов: иначе длинный вариант не кончится
        while !s.run(&Every(400 + 100 * stops, AtomicUsize::new(0)), &seen) {
            stops += 1;
            let r = s.report();
            assert!(!r.complete && r.count <= want.count && stops < 2000);
            // Посчитанное остаётся: итог — по тем же вариантам, что уже отданы
            let done = seen.0.lock().unwrap().iter().filter(|v| v.outcome.is_ok()).count();
            assert_eq!(r.count, done as u64);
        }
        assert!(stops > 5, "{stops}");
        assert_eq!(s.report(), want);
        let mut seen = seen.0.into_inner().unwrap();
        seen.sort_by_key(|v| v.number);
        assert_eq!(seen, all);
        // Отмена до первого варианта
        let mut s = c.search();
        assert!(!s.run(&AtomicBool::new(true), &()));
        assert_eq!((s.report().count, s.report().message()), (0, "MSG-015"));
    }
}

#[test]
fn report_agrees_with_the_list_of_variants() {
    for compat in [false, true] {
        let (r, all) = variants(&mixed(compat).step("0.1"));
        assert_eq!((all.len() as u64, r.complete, r.failure.clone()), (r.total, true, None));
        assert!((0_u64..).zip(&all).all(|(m, v)| m == v.number));
        let skipped: u64 = r.skipped.iter().map(|s| s.count).sum();
        assert_eq!(r.count + skipped, r.total);
        for s in &r.skipped {
            let same: Vec<_> = all.iter().filter(|v| v.outcome == Err(s.reason)).collect();
            assert_eq!((same.len() as u64, same[0].number), (s.count, s.first));
        }
        let done: Vec<_> = all.iter().filter_map(|v| Some((v, v.outcome.ok()?))).collect();
        assert_eq!(r.last_done, Some(done.last().unwrap().0.index));
        for k in 0..3 {
            // Свой перебор: сортировка по значению, равные — по номеру
            let mut order = done.clone();
            order.sort_by(|a, b| a.1.values[k].total_cmp(&b.1.values[k]));
            let (best, first, second) = (r.best[k].unwrap(), &order[0], &order[1]);
            assert_eq!((best.number, best.index), (first.0.number, first.0.index));
            assert_eq!((best.letters, best.scores), (first.0.letters, first.1));
            let rival = best.rival.unwrap();
            assert_eq!((rival.number, rival.value), (second.0.number, second.1.values[k]));
        }
    }
}

/// Три инерции: установившаяся ошибка не ноль, и I₁, I₂ растут с T.
fn static_plant() -> Case {
    let w = "A/((0.51p+1)(0.21p+1)(B*p+1))";
    case(&[(W, 21, &[w]), STEP], ["0.4", "5.6", "0.4"], ["0.3", "1.9", "0.4"], "")
}

#[test]
fn m_g_005_one_horizon_for_the_main_mode() {
    let c = static_plant().step("0.1");
    let (r, all) = variants(&c);
    let own = |v: &Variant| horizon(v.outcome.unwrap().values[2]).unwrap();
    let longest = all.iter().map(own).fold(0.0, f64::max);
    assert_eq!((r.count, r.criteria, r.horizons), (70, 3, Some([longest; 2])));
    assert!(all.iter().any(|v| own(v) < longest / 2.0));
    // Отрезок задал первый по обходу из самых медленных
    let first = all.iter().find(|v| own(v) == longest).unwrap();
    let slowest = r.slowest.unwrap();
    assert_eq!((slowest.number, slowest.index), (first.number, first.index));
    assert_eq!((slowest.letters, slowest.horizon), (first.letters, longest));
    assert_eq!(table::remarks(&r), [table::Remark::CommonHorizon(slowest)]);
    // Те же числа, что при заданном tрег = T: отрезок у всех один
    let mut given = static_plant().step("0.1");
    given.settling = number(&longest.to_string());
    let (same, list) = variants(&given);
    assert!(same.slowest.is_none() && table::remarks(&same).is_empty());
    for (a, b) in all.iter().zip(&list) {
        assert_eq!(a.outcome.unwrap().values[..2], b.outcome.unwrap().values[..2]);
    }
    for k in 0..2 {
        assert_eq!(r.best[k].unwrap().number, same.best[k].unwrap().number);
    }
    // Режим 1.1: у каждого свой отрезок, и лучший по I₂ другой — причуда Q-033
    let (old, list) = variants(&c.compat());
    assert!(list.iter().all(|v| v.outcome.unwrap().horizon == own(v)));
    assert_eq!((old.slowest, table::remarks(&old)), (None, vec![table::Remark::OwnHorizons]));
    let best = |r: &Report| r.best[1].unwrap().letters[0];
    assert!(best(&old) < best(&r), "{} {}", best(&old), best(&r));
}

/// Отмена на одном опросе, дальше — нет.
struct Once(usize, AtomicUsize);

impl Cancel for Once {
    fn is_cancelled(&self) -> bool {
        self.1.fetch_add(1, Ordering::Relaxed) + 1 == self.0
    }
}

#[test]
fn m_g_005_stop_while_looking_for_the_horizon() {
    // Остановка в первом проходе: пока T известен не для всех, вариантов не считают
    let mut c = static_plant().step("0.1");
    c.a = Range { from: number("0.4"), to: number("5.6"), step: number("2.6") };
    let want = c.report();
    for k in [1, 2, 5, 20] {
        let (mut s, course) = (c.search(), Course::default());
        assert!(!s.run(&Once(k, AtomicUsize::new(0)), &course));
        assert!(course.prepared.into_inner() < 15 && s.report().count == 0);
        // Отрезок ещё не известен: ни его, ни кривых
        assert_eq!((s.report().slowest, s.curve(0, &())), (None, Err(CurveError::NotReady)));
        assert!(course.started.into_inner().unwrap().is_empty());
        assert!(s.run(&(), &()));
        assert_eq!(s.report(), want, "{k}");
    }
}

#[test]
fn m_g_005_skipped_variants_do_not_set_the_horizon() {
    // A = 1/16 и 1/8 — вещественные корни, A = 1/400 — корень −0,0025: пропуск
    let c = case(&[(W, 21, &["A/(p(p+1))"]), STEP], ["0.0025", "2.0025", "1"], NONE, "");
    let r = c.report();
    assert_eq!((r.count, r.skipped[0].reason), (2, Skip::Unstable));
    assert_eq!(r.horizons, Some([6.0, 6.0]));
    // Все пропущены
    let r = case(&[(W, 21, &["A/(p(p+1))"]), STEP], ["-2", "-1", "1"], NONE, "").report();
    assert_eq!((r.count, r.horizons, r.complete), (0, None, true));
    // Ошибка сборки видна уже по первому проходу; отрезок — по вариантам до неё
    let bad = [(W, 21, &["1/(p+1)"][..]), (InF, 8, &["1", "A"])];
    let r = case(&bad, ["2", "-3", "-1"], NONE, "").report();
    assert_eq!((r.count, r.failure.unwrap().0, r.horizons), (2, 2, Some([1.5; 2])));
}

#[test]
fn best_among_counted_is_said_aloud() {
    // Квантователь в скольжении: основной режим считает не все узлы. Лучший по 1.1
    // среди пропущенных
    let cells = [(W, 21, &["A/(0.5p+1)"][..]), (N, 10, &["0.25"]), STEP];
    let c = case(&cells, ["0.5", "5", "0.5"], NONE, "8");
    let r = c.report();
    assert_eq!((r.count, r.uncounted(), r.message()), (5, 5, "MSG-016"));
    let counts = table::Remark::Skipped { unstable: 0, degenerate: 0, uncounted: 5 };
    let want = [counts, table::Remark::OnlyAmongCounted, table::Remark::TryCompat];
    assert_eq!(table::remarks(&r), want);
    assert_eq!(r.best[0].unwrap().letters[0], 3.5);
    let old = c.compat().report();
    assert_eq!((old.count, old.only_among_counted()), (10, false));
    assert_eq!(old.best[0].unwrap().letters[0], 5.0);
}

#[test]
fn skipped_variants_that_say_nothing_about_the_best() {
    // Полюс справа: при A = −30 и −14 процесс расходится до переполнения. Это
    // неустойчивые варианты, лучший доказан
    let c = case(&[(W, 21, &["A/(p-1)"]), STEP], ["-30", "2", "16"], NONE, "50").step("0.1");
    let r = c.report();
    let overflow = SkipCount { reason: Skip::Process(Halt::Overflow), count: 2, first: 0 };
    assert_eq!((r.count, &r.skipped[..]), (1, &[overflow][..]));
    let counts = table::Remark::Skipped { unstable: 2, degenerate: 0, uncounted: 0 };
    assert_eq!((r.only_among_counted(), table::remarks(&r)), (false, vec![counts]));
    // Мгновенная петля через N: система есть, но её не посчитали
    let relay = [(W, 21, &["1/(p+1)"][..]), (N, 3, &["1", "0.1"]), (G, 1, &["A"]), STEP];
    let r = case(&relay, ["0", "1", "0.5"], NONE, "3").step("0.1").report();
    assert_eq!((r.count, r.uncounted(), r.only_among_counted()), (1, 2, true));
}

/// Записывает ход счёта.
#[derive(Default)]
struct Course {
    prepared: AtomicUsize,
    started: Mutex<Vec<u64>>,
    shares: Mutex<Vec<(u64, f64)>>,
}

impl Watch for Course {
    fn prepared(&self, done: u64) {
        self.prepared.fetch_max(done as usize, Ordering::Relaxed);
    }
    fn started(&self, number: u64) {
        self.started.lock().unwrap().push(number);
    }
    fn progress(&self, number: u64, share: f64) {
        self.shares.lock().unwrap().push((number, share));
    }
    fn variant(&self, variant: Variant, _: u64) {
        assert!(self.started.lock().unwrap().contains(&variant.number));
    }
}

#[test]
fn course_of_a_long_variant_is_visible() {
    for compat in [false, true] {
        let mut c = case(&[(W, 21, &["A/(p+1)"]), STEP], ["1", "2", "1"], NONE, "");
        if compat {
            c = c.compat();
        }
        let course = Course::default();
        assert!(c.search().run(&(), &course));
        let prepared = course.prepared.into_inner();
        assert_eq!(prepared, if compat { 0 } else { 2 });
        let mut started = course.started.into_inner().unwrap();
        started.sort_unstable();
        assert_eq!(started, [0, 1]);
        let shares = course.shares.into_inner().unwrap();
        for number in [0, 1] {
            let one = shares.iter().filter(|s| s.0 == number).map(|s| s.1);
            let one: Vec<f64> = one.collect();
            assert!((90..=100).contains(&one.len()), "{}", one.len());
            assert!(one.windows(2).all(|w| w[0] < w[1]) && one[0] < 0.02);
            assert!(*one.last().unwrap() > 0.98 && *one.last().unwrap() <= 1.0);
        }
    }
}

#[test]
fn m_g_010_curves_are_limited() {
    let mut c = case(&[(W, 21, &["A/(p+1)"]), STEP], ["1", "10", "1"], NONE, "1").step("0.1");
    c.curves = true;
    let drawn = |c: &Case| {
        let with = variants(c).1;
        with.iter().filter(|v| v.curve.is_some()).map(|v| v.number).collect::<Vec<_>>()
    };
    assert_eq!(drawn(&c).len(), 10);
    assert_eq!(c.report().curves, Some(Curves { given: 10, every: 1 }));
    c.limits.max_curves = 9;
    assert_eq!(c.report().curves, Some(Curves { given: 5, every: 2 }));
    assert_eq!(drawn(&c), [0, 2, 4, 6, 8]);
    c.limits.max_curves = 3;
    assert_eq!(drawn(&c), [0, 4, 8]);
    c.limits.max_curves = 0;
    assert_eq!(drawn(&c), [0; 0]);
    assert_eq!(c.report().curves, Some(Curves { given: 0, every: 0 }));
    // Частый меандр: у e по скачку на фронт, точек больше предела. Кривой нет, вариант
    // есть
    let cells = [(W, 21, &["A/(p+1)"][..]), (InF, 8, &["1", "0.001"])];
    let mut c = case(&cells, ONE, NONE, "20").step("0.1");
    c.curves = true;
    let (mut s, seen) = (c.search(), Seen::default());
    assert!(s.run(&(), &seen));
    assert!(seen.0.into_inner().unwrap()[0].curve.is_none());
    assert_eq!(s.report().curves, Some(Curves { given: 0, every: 1 }));
    // А у лучшего она есть и такой длины
    let points = s.best_curves()[0].unwrap().t.len();
    assert!(points > 40_000, "{points}");
}

#[test]
fn m_g_010_best_curves_are_always_there() {
    for compat in [false, true] {
        let mut c = static_plant().step("0.1");
        if compat {
            c = c.compat();
        }
        c.a.step = number("1.3");
        c.curves = true;
        let (full, all) = variants(&c);
        assert!(all.len() == 25 && all.iter().all(|v| v.curve.is_some()));
        for most in [500, 7, 1, 0] {
            c.limits.max_curves = most;
            let mut s = c.search();
            assert!(s.run(&(), &()));
            assert_eq!(s.report().best, full.best);
            // Кривая каждого лучшего — та же до бита, что без прореживания
            for (curve, best) in s.best_curves().into_iter().zip(full.best) {
                let want = &all[usize::try_from(best.unwrap().number).unwrap()];
                assert_eq!(curve, want.curve.as_ref());
            }
            // И любого другого — пересчётом
            for v in &all {
                assert_eq!(s.curve(v.number, &()).map(|x| x.0).as_ref(), Ok(v));
            }
        }
        let s = c.search();
        let stopped = s.curve(0, &AtomicBool::new(true));
        let early = if compat { CurveError::Cancelled } else { CurveError::NotReady };
        assert_eq!((stopped, s.curve(25, &())), (Err(early), Err(CurveError::NotReady)));
        // Не заказаны — нет и лучших
        c.curves = false;
        let mut s = c.search();
        assert!(s.run(&(), &()));
        assert_eq!((s.best_curves(), s.report().curves), ([None; 3], None));
    }
}

#[test]
fn m_g_010_best_curves_of_a_stopped_search() {
    // Остановка посреди перебора: кривые — у лучших среди посчитанных
    let mut c = static_plant().step("0.1");
    c.curves = true;
    c.limits.max_curves = 0;
    let mut s = c.search();
    let mut quota = 3000;
    let mut seen = 0;
    while !s.run(&Every(quota, AtomicUsize::new(0)), &()) {
        let r = s.report();
        for (curve, best) in s.best_curves().into_iter().zip(r.best) {
            assert_eq!(curve.is_some(), best.is_some());
            if let Some(best) = best {
                let again = s.curve(best.number, &()).unwrap().0;
                assert_eq!(curve, again.curve.as_ref());
                seen += 1;
            }
        }
        quota += 1000;
    }
    assert!(seen > 3, "{seen}");
}

#[test]
fn m_g_010_curve_of_the_error() {
    let mut c = case(&[(W, 21, &["A/p"]), (InF, 6, &["1", "0.1234"])], ONE, NONE, "1");
    let plain = c.report();
    c.curves = true;
    let (r, all) = variants(&c);
    assert_eq!(Report { curves: None, ..r }, plain);
    let curve = all[0].curve.as_ref().unwrap();
    // 2001 узел и пара точек в моменте скачка
    assert_eq!((curve.t.len(), curve.columns.len(), curve.jumps.len()), (2003, 1, 1));
    let at = curve.jumps[0].at;
    assert_eq!((curve.t[at], curve.t[at + 1]), (0.1234, 0.1234));
    assert_eq!((curve.columns[0][at], curve.columns[0][at + 1]), (0.0, 1.0));
    assert_eq!((curve.t[0], curve.t[2002]), (0.0, 1.0));
    assert!(variants(&mixed(false)).1.iter().all(|v| v.curve.is_none()));
    // Скачку негде лечь: кривой нет, числа те же. У лучшего она есть и тогда
    c.limits.max_bytes = 8;
    let (mut s, seen) = (c.search(), Seen::default());
    assert!(s.run(&(), &seen));
    assert!(seen.0.into_inner().unwrap()[0].curve.is_none());
    assert_eq!(Report { curves: None, ..s.report() }, plain);
    assert_eq!(s.best_curves(), [Some(curve), Some(curve), None]);
    // Лучший по обоим критериям один, и пересчитан он один раз
    let course = Course::default();
    assert!(c.search().run(&(), &course));
    assert_eq!(course.started.into_inner().unwrap(), [0, 0]);
}

#[test]
fn notes_about_finished_variants() {
    // Импульс короче шага в режиме 1.1; вычитание больших воздействий — в основном
    let pulse = [(W, 21, &["A/(p+1)"][..]), (InF, 9, &["1", "0.0001", "0"])];
    let c = case(&pulse, ["1", "2", "1"], NONE, "10");
    assert_eq!(c.report().notes, Notes::default());
    assert_eq!(c.compat().report().notes.short_pulses, 2);
    let big = [
        (W, 21, &["A/(p+1)"][..]),
        (InF, 1, &["10000000001"]),
        (tay4_control::Position::InZ, 1, &["10000000000"]),
    ];
    assert_eq!(case(&big, ONE, NONE, "1").report().notes.rounding, 1);
}

#[test]
fn limits_belong_to_one_variant() {
    // Реле с запаздыванием 10⁻⁴: переключений больше предела — пропуск с причиной,
    // остальные посчитаны
    let c = case(
        &[(W, 21, &["1/(p+1)*exp(-A*p)"]), (N, 3, &["1", "0"]), (InF, 1, &["0"])],
        ["0.0001", "0.1001", "0.05"],
        NONE,
        "10",
    );
    // Предел — как в окне процесса
    let process = tay4_core::ode::Options::default();
    let same = [c.limits.max_steps, c.limits.max_switches.into()];
    assert_eq!(same, [process.max_steps, process.max_switches.into()]);
    // Память истории и число кривых — М-G-006 и М-G-010
    assert_eq!((c.limits.max_bytes, c.limits.max_curves), (32 << 20, 500));
    let mut c = c;
    c.limits.max_switches = 1000;
    let (r, all) = variants(&c);
    assert_eq!(all[0].outcome, Err(Skip::Process(Halt::Switches)), "{all:?}");
    assert_eq!((r.count, r.complete, r.only_among_counted()), (2, true, true));
    // Шаги и память — тоже по полям запроса
    let mut c = case(&[(W, 21, &["1/(p+1)*exp(-A*p)"]), STEP], ["0.1", "0.1", "0"], NONE, "10");
    assert_eq!(c.report().count, 1);
    c.limits.max_steps = 99;
    assert_eq!(c.report().skipped[0].reason, Skip::Process(Halt::StepBudget));
    c.limits = Limits { max_bytes: 1000, ..Limits::default() };
    assert_eq!(c.report().skipped[0].reason, Skip::Process(Halt::Memory));
}

#[cfg(feature = "parallel")]
mod threads {
    use super::*;

    fn pool(n: usize) -> rayon::ThreadPool {
        rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap()
    }

    #[test]
    fn answer_does_not_depend_on_threads() {
        for compat in [false, true] {
            let c = mixed(compat).step("0.1");
            let want = pool(1).install(|| variants(&c));
            for n in [2, 3, 4, 8] {
                assert_eq!(pool(n).install(|| variants(&c)), want, "{n}");
                // С остановками — то же
                let mut s = c.search();
                let mut quota = 3000;
                pool(n).install(|| {
                    while !s.run(&Every(quota, AtomicUsize::new(0)), &()) {
                        quota += 1000;
                    }
                });
                assert_eq!(s.report(), want.0);
            }
        }
    }

    #[test]
    fn best_curves_do_not_depend_on_threads() {
        let mut c = static_plant().step("0.1");
        c.curves = true;
        c.limits.max_curves = 9;
        let go = |n| {
            let mut s = c.search();
            assert!(pool(n).install(|| s.run(&(), &())));
            s
        };
        let want = go(1);
        for n in [2, 3, 8] {
            let s = go(n);
            assert_eq!((s.report(), s.best_curves()), (want.report(), want.best_curves()));
        }
        assert_eq!(want.report().curves, Some(Curves { given: 9, every: 8 }));
        assert!(want.best_curves().iter().all(Option::is_some));
    }

    #[test]
    fn failure_does_not_depend_on_threads() {
        // Ошибка у номера 3; следующие варианты другие потоки успевают посчитать
        let bad = [(W, 21, &["1/(p+1)"][..]), (InF, 8, &["1", "A"])];
        // Без tрег ошибку находит уже первый проход
        for settling in ["5", ""] {
            let c = case(&bad, ["0.3", "-3", "-0.1"], ["0", "0", "0"], settling);
            let want = pool(1).install(|| c.report());
            assert_eq!((want.count, want.failure.as_ref().unwrap().0), (3, 3));
            for n in [2, 4, 8] {
                for _ in 0..5 {
                    assert_eq!(pool(n).install(|| c.report()), want);
                }
            }
        }
    }

    /// Запоминает, сколько было готово, когда закончился вариант 0.
    struct First(AtomicUsize);

    impl Watch for First {
        fn variant(&self, v: Variant, done: u64) {
            if v.number == 0 {
                self.0.store(done as usize, Ordering::Relaxed);
            }
        }
    }

    #[test]
    fn heavy_variant_holds_one_thread() {
        // Первый вариант — 10⁵ шагов по запаздыванию, остальные — тысячи
        let w = [(W, 21, &["1/(p+1)*exp(-A*p)"][..]), STEP];
        let c = case(&w, ["0.00001", "0.41001", "0.01"], NONE, "5");
        let first = First(AtomicUsize::new(0));
        let mut s = c.search();
        assert!(pool(4).install(|| s.run(&(), &first)));
        assert!(first.0.load(Ordering::Relaxed) > 20, "{first:?}", first = first.0);
    }
}
