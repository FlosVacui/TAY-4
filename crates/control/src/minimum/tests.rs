use tay4_core::Complex;

use super::plan::given_time;
use super::search::SearchError;
use super::table::{Remark, caption, number, remarks, rows};
use super::tally::{Record, Tally};
use super::variant::Marks;
use super::*;
use crate::error::LoopReason;
use crate::process::window::Pole;
use crate::{Letter, NumberText};

fn text(t: &str) -> NumberText {
    NumberText::parse(t).unwrap()
}

fn range(from: &str, to: &str, step: &str) -> Range {
    Range { from: text(from), to: text(to), step: text(step) }
}

fn pole(re: f64, radius: f64) -> Pole {
    Pole { value: Complex::new(re, 0.0), radius }
}

#[test]
fn m_g_001_number_of_intervals() {
    for (from, to, step, last) in [
        ("0", "12", "1", 12),
        ("0", "1", "0.3", 3),
        ("0", "1", "0.4", 2),
        ("0", "3", "0.4", 8),
        ("0", "100", "1", 100),
        ("0", "0.35", "0.1", 4),
        ("0.3", "0.65", "0.1", 4),
        ("0.1", "0.35", "0.1", 2),
        ("1", "0", "0.1", 0),
        ("1", "0", "-0.1", 10),
        ("0", "20000", "1", 10_000),
        ("0", "1", "5e-11", 0),
        ("-1e308", "1e308", "1e308", 2),
        ("-1e308", "1e308", "1", 10_000),
        ("1e15", "1000000000000007", "2.75", 3),
        ("0", "1e5", "1e-6", 10_000),
        // Пустые поля и число с немыслимым порядком — нули
        ("", "", "", 0),
        ("0", "1e-99999", "1", 0),
    ] {
        assert_eq!(range(from, to, step).grid().last(), last, "{from}; {to}; {step}");
    }
}

#[test]
fn m_g_002_nodes_are_rounded_once() {
    let node = |from: &str, step: &str, i| range(from, "1e308", step).grid().node(i);
    assert_eq!(range("0.1", "2", "0.1").grid().node(19), Ok(2.0));
    assert_eq!((node("0", "0.1", 3), node("0.3", "0.1", 3)), (Ok(0.3), Ok(0.6)));
    assert_eq!(range("1e308", "-1e308", "-1e308").grid().node(2), Ok(-1e308));
    // 1,5·10³⁰⁸ по шагу 10³⁰⁸ — узлы 0, 1, 2; третий не представим
    let last = range("0", "1.5e308", "1e308").grid();
    assert_eq!((last.last(), last.node(1)), (2, Ok(1e308)));
    assert!(last.node(2).is_err());
    // Обход: внутренний цикл — по A
    assert_eq!((tally::place(7, 2), tally::total([2, 3])), ([1, 2], 12));
    assert_eq!(tally::total([10_000, 10_000]), 100_020_001);
}

#[test]
fn m_g_003_given_time() {
    let given = |t: &str| given_time(&text(t));
    assert_eq!((given(""), given("0"), given("5e-11")), (Ok(None), Ok(None), Ok(None)));
    assert_eq!(
        (given("100"), given("50"), given("10")),
        (Ok(Some(50.0)), Ok(Some(50.0)), Ok(Some(10.0)))
    );
    assert_eq!(given("1e-10"), Ok(Some(1e-10)));
    assert_eq!(given("-1"), Err(Refusal::NegativeSettlingTime));
    let messages = [Refusal::NoLetters, Refusal::NoSettlingTime, Refusal::NegativeSettlingTime];
    assert_eq!(messages.map(Refusal::message), [Some("MSG-006"), Some("MSG-015"), None]);
}

#[test]
fn m_g_004_time_by_the_leading_root() {
    let time = |re: f64| settling_time(&[pole(re, 0.0), pole(re - 5.0, 0.1)]);
    for (re, want) in [
        (-2.0, 1.5),
        (-1.5, 2.0),
        (-1.0, 3.0),
        (-0.1, 30.0),
        (-0.08, 37.5),
        (-0.061, 49.2),
        (-0.06, 50.0),
        (-0.05, 50.0),
        (-6.666_666_666_666_666, 0.4),
        (-60.0, 0.1),
        (-601.0, 0.1),
    ] {
        assert_eq!(time(re), Ok(want), "{re}");
    }
    // Порядок корней безразличен
    assert_eq!(settling_time(&[pole(-5.0, 0.0), pole(-0.02, 0.0)]), Err(Skip::Unstable));
    assert_eq!(settling_time(&[pole(-0.02, 0.0), pole(-5.0, 0.0)]), Err(Skip::Unstable));
    // Соседние f64 у порога
    assert_eq!(time(-0.030_000_000_000_000_002), Ok(50.0));
    assert_eq!(time(-0.029_999_999_999_999_995), Err(Skip::Unstable));
    assert_eq!(settling_time(&[pole(-0.030_000_000_000_000_002, 2.5e-18)]), Err(Skip::OnThreshold));
    // Круг накрывает −0,06: формула не применяется
    assert_eq!(settling_time(&[pole(-0.061, 0.0011)]), Ok(50.0));
    assert_eq!(settling_time(&[pole(-0.061, 0.0009)]), Ok(49.2));
    for bad in [
        &[][..],
        &[pole(f64::NAN, 0.0)],
        &[pole(-1.0, f64::INFINITY)],
        &[pole(-1.0, f64::NAN), pole(-2.0, 0.0)],
    ] {
        assert_eq!(settling_time(bad), Err(Skip::NoRoots));
    }
}

#[test]
fn m_g_004_components_of_circles() {
    // Тесная пара справа не у того корня, который даёт maxRe
    let pair = [pole(-0.040, 1e-15), pole(-0.045, 0.02), pole(-0.045, 0.02)];
    assert_eq!(settling_time(&pair), Err(Skip::OnThreshold));
    // Компонента из двух кругов: оба корня могут лежать левее порога
    assert_eq!(settling_time(&[pole(-0.020, 0.005), pole(-0.031, 0.008)]), Err(Skip::OnThreshold));
    // Те же круги порознь
    assert_eq!(settling_time(&[pole(-0.020, 0.005), pole(-0.031, 0.002)]), Err(Skip::Unstable));
    // Цепочка: крайние касаются через средний
    let chain = [pole(-0.020, 0.003), pole(-0.032, 0.004), pole(-0.026, 0.004)];
    assert_eq!(settling_time(&chain), Err(Skip::OnThreshold));
}

#[test]
fn m_g_005_horizon() {
    for (settling, end) in [
        (3.0, 3.0),
        (4.52, 4.55),
        (37.5, 37.5),
        (50.0, 50.0),
        (0.35, 0.35),
        (0.7, 0.7),
        (0.1, 0.1),
        (0.06, 0.1),
        (0.01, 0.05),
        (0.25, 0.25),
    ] {
        assert_eq!(horizon(settling), Ok(end), "{settling}");
    }
    // Любое tр по корням (десятые) и по полю: T — десятичная дробь с двумя знаками,
    // прочитанная как f64, не меньше tр и не больше чем на клетку длиннее
    for hundredths in 1..=5000_u32 {
        let settling = f64::from(hundredths) / 100.0;
        let end = horizon(settling).unwrap();
        assert_eq!(format!("{end:.2}").parse(), Ok(end), "{settling}");
        assert!(end >= settling && end < settling + 0.05, "{settling} {end}");
    }
    let n = |s: &str| variant::intervals(&text(s).number().exact());
    let steps = crate::calc::STEPS.map(n);
    assert_eq!(steps, [200, 400, 800, 2000, 4000]);
    assert_eq!(n("0"), 0);
}

fn done(values: [f64; 3], error: f64) -> Record {
    let scores = Scores { values, errors: [error, error, 0.0], horizon: 5.0 };
    Record { letters: [values[0], 0.0], outcome: Ok(scores), marks: Marks::default(), drawn: false }
}

fn skipped(reason: Skip) -> Record {
    Record { letters: [0.0; 2], outcome: Err(reason), marks: Marks::default(), drawn: false }
}

fn tally(records: &[(u64, Record)]) -> Tally {
    let mut t = Tally::default();
    records.iter().for_each(|&(m, r)| t.add(m, r));
    t
}

#[test]
fn m_g_008_smaller_number_wins_a_tie() {
    // Сетка 2 × 2, оценки по обходу 2, 1, 1, 2: побеждает m = 1, кто бы ни закончил
    // первым
    let all = [2.0, 1.0, 1.0, 2.0].map(|x| done([x, x, 3.0], 0.0));
    let all: Vec<_> = (0_u64..).zip(all).collect();
    let mut want = None;
    for order in [[0, 1, 2, 3], [3, 2, 1, 0], [2, 1, 3, 0], [1, 3, 0, 2]] {
        let t = tally(&order.map(|i: usize| all[i]));
        let report = t.report([1, 1], 3, None, true);
        let best = report.best.map(|b| b.unwrap());
        assert_eq!(best.map(|b| b.number), [1, 1, 0]);
        assert_eq!((best[0].index, best[2].index), ([1, 0], [0, 0]));
        let rivals = best.map(|b| b.rival.unwrap());
        assert_eq!(rivals.map(|r| (r.number, r.close)), [(2, true), (2, true), (1, true)]);
        assert_eq!((report.count, report.last_done), (4, Some([1, 1])));
        assert_eq!(*want.get_or_insert(report.clone()), report);
    }
}

#[test]
fn m_g_008_close_values_need_the_sum_of_errors() {
    // Разрыв 0,00375: больше каждой границы 0,0025, но меньше их суммы
    let gap = |error| {
        let t = tally(&[(0, done([0.5, 1.0, 1.0], error)), (1, done([0.503_75, 2.0, 1.0], error))]);
        t.report([1, 0], 3, None, true).best[0].unwrap().rival.unwrap().close
    };
    assert!(gap(0.0025) && !gap(0.0018));
}

#[test]
fn best_on_the_edge_is_marked() {
    let best = |m, last: [usize; 2]| {
        let t = tally(&[(m, done([1.0; 3], 0.0))]);
        t.report(last, 2, None, true).best[0].unwrap()
    };
    assert_eq!(best(5, [3, 2]).edge, [None, None]);
    assert_eq!(best(4, [3, 2]).edge, [Some(End::First), None]);
    assert_eq!(best(11, [3, 2]).edge, [Some(End::Last), Some(End::Last)]);
    // Один узел по букве — не край
    assert_eq!(best(0, [3, 0]).edge, [Some(End::First), None]);
    assert_eq!(best(0, [3, 0]).rival, None);
}

#[test]
fn m_g_009_message_when_nothing_is_done() {
    let nl = Skip::DegenerateLoop(LoopReason::NonlinearLoop);
    let links = Skip::DegenerateLoop(LoopReason::DegenerateLoopLinks);
    let report = |records: &[Record], complete| {
        let all: Vec<_> = (0_u64..).zip(records.iter().copied()).collect();
        tally(&all).report([records.len().max(1) - 1, 0], 3, None, complete)
    };
    let r = report(&[skipped(nl), skipped(links), skipped(nl)], true);
    assert_eq!((r.message(), r.loop_reason()), ("MSG-011", Some(LoopReason::NonlinearLoop)));
    let counts: Vec<_> = r.skipped.iter().map(|s| (s.reason, s.count, s.first)).collect();
    assert_eq!(counts, [(nl, 2, 0), (links, 1, 1)]);
    // Варианты заканчиваются не по порядку
    let mixed = tally(&[(2, skipped(nl)), (1, skipped(links)), (0, skipped(nl))]);
    assert_eq!(mixed.report([2, 0], 3, None, true), r);
    assert_eq!(report(&[skipped(Skip::DelayBelowStep); 2], true).message(), "MSG-072");
    let mixed = [skipped(Skip::DelayBelowStep), skipped(links)];
    assert_eq!(report(&mixed, true).message(), "MSG-015");
    // Прервано: остальные узлы могли и посчитаться
    assert_eq!(report(&[skipped(links)], false).message(), "MSG-015");
    let r = report(&[skipped(links), done([1.0; 3], 0.0)], true);
    assert_eq!((r.message(), r.best[1].unwrap().number), ("MSG-016", 1));
    assert_eq!(report(&[], false).message(), "MSG-015");
}

#[test]
fn m_i_013_numbers() {
    for (x, places, want) in [
        (0.0, 2, "0"),
        (-0.0, 2, "0"),
        (1.5, 2, "1.50"),
        (123_456.789, 2, "123456.79"),
        (-0.001, 2, "0"),
        (1e-300, 2, "0"),
        (1e15, 2, "1.00000E+15"),
        (999_999_999_999_999.9, 0, "1.00000E+15"),
        (999_999_999_999_999.0, 0, "999999999999999"),
        (-123_456_789_012_345_678.0, 2, "-1.23457E+17"),
        (9.999_996e20, 2, "1.00000E+21"),
        (1e300, 2, "1.00000E+300"),
        (-1e-17, 17, "-0.00000000000000001"),
        (2.5, 0, "3"),
        (-2.5, 0, "-3"),
        (2.675, 2, "2.67"),
        (13.1715, 3, "13.171"),
        (9.999, 2, "10.00"),
        (0.999, 2, "1.00"),
    ] {
        assert_eq!(number(x, places), want, "{x:e}");
    }
}

#[test]
fn m_g_010_captions() {
    let a = |x| caption(0, Letter::A, x);
    assert_eq!((a(10.0), a(1.0)), ("(0) A = 10.00".into(), "(0) A = 1.000".into()));
    assert_eq!((a(123_456.7), a(0.0)), ("(0) A = 123456.70".into(), "(0) A = 0".into()));
    assert_eq!(a(9.5), "(0) A = 9.500");
    assert_eq!(caption(1, Letter::B, 2.0), "(1) B = 2.000");
}

#[test]
fn m_g_011_rows() {
    let one = |i1: f64, criteria| {
        let scores =
            Scores { values: [i1, 0.498_012_857_046_210_7, 3.0], errors: [0.0; 3], horizon: 5.0 };
        let record = Record {
            letters: [1.0, 2.0],
            outcome: Ok(scores),
            marks: Marks::default(),
            drawn: false,
        };
        rows(&tally(&[(0, record)]).report([0, 0], criteria, None, true))
    };
    let r = one(0.949_500_450_098_329_4, 2);
    let line = "1.        0.95        0.50        3.00        1.00        2.00";
    assert_eq!((r.len(), r[0].as_str(), r[0].len()), (2, line, 62));
    assert_eq!(r[1], line.replacen('1', "2", 1));
    let r = one(1_234_567_890.123, 3);
    assert_eq!((r.len(), r[0].len()), (3, 64));
    assert!(r[0].starts_with("1. 1234567890.12        0.50"), "{}", r[0]);
    assert!(rows(&tally(&[]).report([0, 0], 2, None, true)).is_empty());
}

#[test]
fn errors_name_their_messages() {
    let build = SearchError::Build(crate::BuildError::ZeroOrder);
    let all = [build, SearchError::DelayTooLong, SearchError::Internal];
    assert_eq!(all.map(|e| e.to_string()), ["MSG-010", "MSG-014", "MSG-067"]);
}

#[test]
fn m_g_008_two_criteria_have_no_third_best() {
    let t = tally(&[(0, done([1.0; 3], 0.0)), (1, done([2.0; 3], 0.0))]);
    let r = t.report([1, 0], 2, None, true);
    assert_eq!(r.best.map(|b| b.is_some()), [true, true, false]);
}

#[test]
fn skipped_by_the_count_or_by_the_variant() {
    use crate::process::error::Halt;
    let links = Skip::DegenerateLoop(LoopReason::DegenerateLoopLinks);
    let known = [Skip::Unstable, Skip::Process(Halt::Overflow), links];
    assert!(known.iter().all(|s| !s.is_uncounted()));
    assert_eq!(known.map(Skip::is_unstable), [true, true, false]);
    assert_eq!(known.map(Skip::is_degenerate), [false, false, true]);
    let unknown = [
        Skip::OnThreshold,
        Skip::NoRoots,
        Skip::NodeOutOfRange,
        Skip::DelayBelowStep,
        Skip::DegenerateLoop(LoopReason::NonlinearLoop),
        Skip::Process(Halt::Sliding),
        Skip::Process(Halt::StepBudget),
    ];
    assert!(unknown.iter().all(|s| s.is_uncounted()));
}

#[test]
fn m_g_011_remarks() {
    use crate::process::error::Halt;
    let report = |records: &[Record], criteria, complete| {
        let all: Vec<_> = (0_u64..).zip(records.iter().copied()).collect();
        tally(&all).report([records.len() - 1, 0], criteria, None, complete)
    };
    let good = done([1.0; 3], 0.0);
    let far = |t| {
        let mut r = good;
        r.outcome = r.outcome.map(|s| Scores { horizon: t, ..s });
        r
    };
    let nl = skipped(Skip::DegenerateLoop(LoopReason::NonlinearLoop));
    let bad = skipped(Skip::Unstable);
    // Всё посчитано или пропущено по делу: лучший доказан
    let links = skipped(Skip::DegenerateLoop(LoopReason::DegenerateLoopLinks));
    let r = report(&[good, bad, links, bad], 2, true);
    assert!(!r.only_among_counted());
    assert_eq!(remarks(&r), [Remark::Skipped { unstable: 2, degenerate: 1, uncounted: 0 }]);
    assert_eq!(remarks(&report(&[good], 2, true)), []);
    // Счёт не удался: лучший мог быть там
    let slides = skipped(Skip::Process(Halt::Sliding));
    let r = report(&[slides, good, skipped(Skip::OnThreshold), bad], 2, true);
    assert_eq!((r.uncounted(), r.only_among_counted()), (2, true));
    let counts = Remark::Skipped { unstable: 1, degenerate: 0, uncounted: 2 };
    assert_eq!(remarks(&r), [counts, Remark::OnlyAmongCounted, Remark::TryCompat]);
    // Таблицы нет, а причины и совет — есть
    let r = report(&[slides, slides], 2, true);
    let counts = Remark::Skipped { unstable: 0, degenerate: 0, uncounted: 2 };
    assert_eq!((r.message(), remarks(&r)), ("MSG-015", vec![counts, Remark::TryCompat]));
    // Прерванный перебор тоже ничего не доказывает
    assert_eq!(remarks(&report(&[good, good], 2, false)), [Remark::OnlyAmongCounted]);
    // Отрезки
    let r = report(&[far(50.0), far(3.0), far(4.0)], 3, true);
    assert_eq!((r.horizons, remarks(&r)), (Some([3.0, 50.0]), vec![Remark::OwnHorizons]));
    // Режим 1.1, а отрезки случайно одни: предупреждать не о чем
    let mut r = report(&[far(3.0), far(3.0)], 3, true);
    assert_eq!(remarks(&r), []);
    let slowest = Slowest { number: 1, index: [1, 0], letters: [2.0, 0.0], horizon: 3.0 };
    r.slowest = Some(slowest);
    assert_eq!(remarks(&r), [Remark::CommonHorizon(slowest)]);
    // tрег на пределе: первый такой вариант, и только при трёх критериях
    let slow = |a: f64| Record { letters: [a, 0.0], ..done([1.0, 1.0, 50.0], 0.0) };
    let all = [good, slow(4.0), slow(5.0)];
    assert_eq!(report(&all, 3, true).cut, Some([4.0, 0.0]));
    assert_eq!((report(&all, 2, true).cut, report(&[good], 3, true).cut), (None, None));
    let back = tally(&[(2, slow(5.0)), (0, good), (1, slow(4.0))]);
    assert_eq!(back.report([2, 0], 3, None, true).cut, Some([4.0, 0.0]));
    // Расходящийся процесс — это неустойчивый вариант, а петля через N — непосчитанный
    let overflow = skipped(Skip::Process(Halt::Overflow));
    let r = report(&[overflow, bad, links, good], 2, true);
    assert!(!r.only_among_counted());
    assert_eq!(remarks(&r), [Remark::Skipped { unstable: 2, degenerate: 1, uncounted: 0 }]);
    let r = report(&[nl, good], 2, true);
    let counts = Remark::Skipped { unstable: 0, degenerate: 0, uncounted: 1 };
    assert_eq!(remarks(&r), [counts, Remark::OnlyAmongCounted]);
}

proptest::proptest! {
    /// Порядок завершения вариантов итога не меняет, а лучший — наименьшая пара
    /// (значение, номер). М-G-008.
    #[test]
    fn order_of_threads_does_not_matter(
        cells in proptest::collection::vec((0_u8..5, 0_u8..4, 0_u8..3), 1..40),
        keys in proptest::collection::vec(proptest::num::u32::ANY, 40),
    ) {
        let records = cells.iter().map(|&(first, second, kind)| match kind {
            0 => skipped(if first < 2 { Skip::Unstable } else { Skip::NoRoots }),
            _ => done([f64::from(first), f64::from(second), 1.0], 0.1),
        });
        let all: Vec<_> = (0_u64..).zip(records).collect();
        let mut shuffled = all.clone();
        shuffled.sort_by_key(|(m, _)| keys[*m as usize]);
        let last = [all.len() - 1, 0];
        let report = tally(&all).report(last, 3, None, true);
        proptest::prop_assert_eq!(&tally(&shuffled).report(last, 3, None, true), &report);
        for (k, best) in report.best.iter().enumerate() {
            let scores = all.iter().filter_map(|(m, r)| Some((r.outcome.ok()?.values[k], *m)));
            let want = scores.min_by(|a, b| a.partial_cmp(b).unwrap());
            proptest::prop_assert_eq!(best.map(|b| (b.scores.values[k], b.number)), want);
        }
    }
}
