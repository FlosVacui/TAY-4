//! Таблица поиска минимума для программ без окна: те же биты, что у самого поиска,
//! строка на каждый вариант, отказы полей. FR-CLI-019.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::*;
use tay4_control::Position::{G, InF, N, W};
use tay4_control::minimum::{
    Limits, Range, Refusal, Request, Search, SearchError, Skip, Variant as Counted, Watch,
};
use tay4_control::tables::minimum::{MAX_VARIANTS, NOT_COUNTED, skip_code};
use tay4_control::tables::{FieldError, Fields, Minimum, Session, Setup};
use tay4_control::{
    BlockOrder, CalcParams, Halt, Letter, LetterValues, LoopReason, Mode, NumberText, Scalar,
    Variant,
};
use tay4_core::cancel::Cancel;
use tay4_core::pade::PadeOrder;

const COMPAT: Setup =
    Setup { mode: Mode::Compat11, pade: PadeOrder::P4, opening: tay4_control::Opening::H };

fn number(t: &str) -> NumberText {
    NumberText::parse(t).unwrap()
}

fn range(from: &str, to: &str, step: &str) -> Option<Range> {
    Some(Range { from: number(from), to: number(to), step: number(step) })
}

fn find(v: &Variant, setup: Setup, fields: &Fields) -> Result<Minimum, FieldError> {
    Minimum::new(v, &LetterValues::from(&v.letters), setup, fields)
}

#[derive(Default)]
struct Seen(Mutex<Vec<Counted>>);

impl Watch for Seen {
    fn variant(&self, variant: Counted, _: u64) {
        self.0.lock().unwrap().push(variant);
    }
}

/// Останавливает счёт после стольких опросов.
struct After(usize, AtomicUsize);

impl Cancel for After {
    fn is_cancelled(&self) -> bool {
        self.1.fetch_add(1, Ordering::Relaxed) >= self.0
    }
}

fn two_letters() -> Variant {
    variant(&[(W, 21, &["A/(p(p+1)(0.5p+1))"]), (G, 21, &["B/(0.1p+1)"]), STEP])
}

#[test]
fn rows_are_the_search_itself() {
    let v = two_letters();
    let fields = Fields {
        a: range("0.1", "4.3", "0.7"),
        b: range("0", "0.3", "0.1"),
        curves: true,
        ..Fields::default()
    };
    for setup in [Setup::default(), COMPAT] {
        let mut m = find(&v, setup, &fields).unwrap();
        let mut params = CalcParams::default();
        params.set_mode(setup.mode);
        let (a, b) = (fields.a.clone().unwrap(), fields.b.clone().unwrap());
        let mut search = Search::new(&Request {
            variant: &v,
            params: &params,
            order: BlockOrder::RN,
            a: &a,
            b: &b,
            settling: &NumberText::default(),
            curves: true,
            limits: Limits::default(),
        })
        .unwrap();
        let seen = Seen::default();
        assert!(m.run(&(), &()) && search.run(&(), &seen));
        let mut want = seen.0.into_inner().unwrap();
        want.sort_by_key(|v| v.number);
        let rows: Vec<_> = m.rows().collect();
        assert_eq!((rows.len(), m.total(), m.used()), (28, 28, [true, true]));
        for (row, want) in rows.iter().zip(&want) {
            assert_eq!((row.number, row.outcome), (want.number, Some(want.outcome)));
            assert_eq!(row.letters, want.letters.map(Some));
        }
        assert!(rows.iter().any(|r| r.code() == "unstable" && r.scores().is_none()));
        assert!(rows.iter().any(|r| r.code().is_empty() && r.scores().is_some()));
        let mut report = search.report();
        report.curves = m.report().curves;
        assert_eq!(m.report(), report);
        assert_eq!(m.best_curves(), search.best_curves());
        assert!(m.best_curves().iter().all(Option::is_some));
    }
}

/// Порядок дроби Паде доходит до корней, а от них зависит tрег.
#[test]
fn pade_order_reaches_the_roots() {
    let v = variant(&[(W, 21, &["A*exp(-p)/(p+1)"]), STEP]);
    let fields = Fields { a: range("0.5", "2", "0.25"), ..Fields::default() };
    let settling = |pade| {
        let mut m = find(&v, Setup { pade, ..Setup::default() }, &fields).unwrap();
        m.run(&(), &());
        m.rows().map(|r| r.scores().map(|s| s.values[2])).collect::<Vec<_>>()
    };
    assert_ne!(settling(PadeOrder::P2), settling(PadeOrder::P10));
}

/// Буква без диапазона стоит на своём значении; C, D и длинные числа — тоже из
/// переданных значений, а не из варианта.
#[test]
fn letters_without_a_range_are_fixed() {
    let v = two_letters();
    let third = Scalar::printed(1.0 / 3.0).unwrap();
    let letters = LetterValues { b: third, ..LetterValues::default() };
    let fields = Fields { a: range("0.1", "0.3", "0.1"), ..Fields::default() };
    let mut m = Minimum::new(&v, &letters, Setup::default(), &fields).unwrap();
    m.run(&(), &());
    let rows: Vec<_> = m.rows().collect();
    let b: Vec<_> = rows.iter().map(|r| r.letters[1]).collect();
    assert_eq!(b, [Some(1.0 / 3.0); 3]);
    // Тот же ответ, что у диапазона из одной точки
    let one = NumberText::from(third);
    let point = Range { from: one.clone(), to: one, step: NumberText::default() };
    let both = Fields { b: Some(point), ..fields.clone() };
    let mut other = find(&v, Setup::default(), &both).unwrap();
    other.run(&(), &());
    assert!(other.rows().eq(rows));
    // C из переданных значений: W = 1/(p + C)
    let v = variant(&[(W, 21, &["1/(p+1)"]), (InF, 1, &["C"]), (G, 21, &["A/(p+1)"])]);
    let at = |c: f64| {
        let letters = LetterValues { c: c.try_into().unwrap(), ..LetterValues::default() };
        let mut m = Minimum::new(&v, &letters, Setup::default(), &fields).unwrap();
        m.run(&(), &());
        m.rows().next().unwrap().scores().unwrap().values[0]
    };
    let (one, two) = (at(1.0), at(2.0));
    assert!((two / one - 2.0).abs() < 1e-6, "{one} {two}");
    // Поиск из собранной системы берёт её буквы
    let v = two_letters();
    let letters = LetterValues { a: 0.5.try_into().unwrap(), b: third, ..Default::default() };
    let s = Session::with_letters(&v, &letters, Setup::default()).unwrap();
    let m = s.minimum(&fields).unwrap();
    assert_eq!(m.rows().next().unwrap().letters, [Some(0.1), Some(1.0 / 3.0)]);
}

#[test]
fn stopped_and_failed_searches_have_all_rows() {
    let v = two_letters();
    let fields =
        Fields { a: range("0.1", "2.9", "0.4"), settling: number("5"), ..Fields::default() };
    let mut whole = find(&v, Setup::default(), &fields).unwrap();
    assert!(whole.rows().all(|r| r.code() == NOT_COUNTED && r.letters[0].is_some()));
    whole.run(&(), &());
    let want: Vec<_> = whole.rows().collect();
    // Прерванный: посчитанное — то же, остальное названо; остаток досчитывается
    let mut m = find(&v, Setup::default(), &fields).unwrap();
    let mut partial = 0;
    // Прерванный вариант начинается заново, поэтому запас опросов растёт
    let mut budget = 100;
    // Два потока на восемь вариантов: если поток есть у каждого, запас кончается у
    // всех одновременно и части не бывает
    let pool = rayon::ThreadPoolBuilder::new().num_threads(2).build().unwrap();
    while !pool.install(|| m.run(&After(budget, AtomicUsize::new(0)), &())) {
        budget += budget / 4;
        let rows: Vec<_> = m.rows().collect();
        assert_eq!(rows.len(), 8);
        let counted = rows.iter().filter(|r| r.outcome.is_some()).count() as u64;
        assert_eq!(counted, m.report().count);
        partial += usize::from(counted > 0);
        for (got, want) in rows.iter().zip(&want) {
            assert!(got == want || got.code() == "notCounted" && got.letters == want.letters);
        }
    }
    assert!(partial > 0);
    assert!(m.rows().eq(want));
    // Ошибка посередине: варианты после неё не посчитаны, хотя до них и дошли
    let bad = variant(&[(W, 21, &["1/(p+1)"]), (InF, 8, &["1", "A"])]);
    let fields = Fields { a: range("2", "-3", "-1"), settling: number("5"), ..Fields::default() };
    let mut m = find(&bad, Setup::default(), &fields).unwrap();
    m.run(&(), &());
    let codes: Vec<_> = m.rows().map(|r| r.code()).collect();
    assert_eq!(codes, ["", "", "notCounted", "notCounted", "notCounted", "notCounted"]);
    assert!(matches!(m.report().failure, Some((2, SearchError::Build(_)))));
    // Значения A и B в варианте не собираются — поиску это не мешает
    let v = variant(&[(W, 5, &["1", "0", "A", "0"]), STEP]);
    let fields = Fields { a: range("1", "2", "1"), ..Fields::default() };
    assert_eq!(find(&v, Setup::default(), &fields).unwrap().total(), 2);
}

#[test]
fn refusals() {
    let v = two_letters();
    let a = |from, to, step| Fields { a: range(from, to, step), ..Fields::default() };
    let refuse = |f: &Fields| find(&v, Setup::default(), f).unwrap_err();
    let a_ = Letter::A;
    for (from, to, step, want) in [
        ("0", "1", "0", FieldError::ZeroStep(a_)),
        ("0", "1", "1e-10", FieldError::TinyStep(a_)),
        ("1", "0", "1e-11", FieldError::TinyStep(a_)),
        ("0", "1", "-0.1", FieldError::WrongWay(a_)),
        ("1", "0", "0.1", FieldError::WrongWay(a_)),
    ] {
        assert_eq!(refuse(&a(from, to, step)), want, "{from} {to} {step}");
    }
    for (from, to, step, total) in [
        ("0", "1", "1e-4", 10_001),
        ("1", "0", "-0.5", 3),
        ("1", "1", "0", 1),
        ("0", "1", "5", 1),
        ("0", "0.35", "0.1", 5),
    ] {
        assert_eq!(find(&v, Setup::default(), &a(from, to, step)).unwrap().total(), total);
    }
    // 10 000,4 интервала округляются до 10 000, 10 000,6 — до 10 001
    assert!(a("0", "1.00004", "1e-4").check().is_ok());
    assert_eq!(a("0", "1.00006", "1e-4").check(), Err(FieldError::TooManyValues(Letter::A)));
    let both = |b| Fields { b, ..a("0", "999", "1") };
    assert_eq!(MAX_VARIANTS, 1_000_000);
    assert!(both(range("0", "999", "1")).check().is_ok());
    let too_many = FieldError::TooManyVariants(1_001_000);
    assert_eq!(both(range("0", "1000", "1")).check(), Err(too_many));
    assert_eq!(both(range("0", "1", "0")).check(), Err(FieldError::ZeroStep(Letter::B)));
    assert_eq!(refuse(&Fields::default()), FieldError::NoRange);
    // Чего нет в схеме
    let only_a = variant(&[(W, 21, &["A/(p+1)"]), STEP]);
    let b = Fields { b: range("0", "1", "1"), ..Fields::default() };
    let e = find(&only_a, Setup::default(), &b).unwrap_err();
    assert_eq!(e, FieldError::Absent(Letter::B));
    let none = variant(&[(W, 21, &["1/(p+1)"]), STEP]);
    let e = find(&none, Setup::default(), &b).unwrap_err();
    assert_eq!(e, FieldError::Search(Refusal::NoLetters));
    let relay = variant(&[(W, 21, &["A/(p+1)"]), (N, 3, &["1", "0.1"]), STEP]);
    let e = find(&relay, Setup::default(), &a("0", "1", "1")).unwrap_err();
    assert_eq!(e, FieldError::Search(Refusal::NoSettlingTime));
}

/// Последнее значение — не «до»: об этом надо сказать. FR-MIN-003.
#[test]
fn step_that_does_not_fit_the_range() {
    let v = two_letters();
    let ends = |a: Option<Range>, b| {
        find(&v, Setup::default(), &Fields { a, b, ..Fields::default() }).unwrap().other_ends()
    };
    let b = || range("0", "1", "0.1");
    assert_eq!(ends(range("0", "3", "0.4"), b()), [Some(3.2), None]);
    assert_eq!(ends(range("0", "1", "0.4"), b()), [Some(0.8), None]);
    assert_eq!(ends(range("0", "1", "5"), b()), [Some(0.0), None]);
    assert_eq!(ends(range("3", "0.5", "-0.5"), range("1", "0", "-0.3")), [None, Some(0.1)]);
    // Одна точка — это и есть «до»; буква без диапазона конца не имеет
    assert_eq!(ends(range("2", "2", "1"), None), [None, None]);
}

#[test]
fn every_reason_has_a_code() {
    let halts = [
        Halt::StepBudget,
        Halt::Memory,
        Halt::StepAccuracy,
        Halt::Event,
        Halt::Switches,
        Halt::Sliding,
        Halt::Rk4Unstable,
        Halt::NotFinite,
        Halt::Overflow,
    ];
    let own = [
        Skip::Unstable,
        Skip::OnThreshold,
        Skip::NoRoots,
        Skip::NodeOutOfRange,
        Skip::DegenerateLoop(LoopReason::NonlinearLoop),
        Skip::DegenerateLoop(LoopReason::DegenerateLoop),
        Skip::DelayBelowStep,
    ];
    let all = halts.map(Skip::Process).into_iter().chain(own).map(skip_code);
    let codes: std::collections::HashSet<_> = all.chain([NOT_COUNTED, ""]).collect();
    assert_eq!(codes.len(), 9 + 7 + 2);
    for reason in [LoopReason::ZeroCharacteristic, LoopReason::DegenerateLoopLinks] {
        assert_eq!(skip_code(Skip::DegenerateLoop(reason)), "degenerateLoop");
    }
    // Узел вне диапазона f64: клетка A пуста, причина названа
    let v = variant(&[(W, 21, &["1/(p+1)"]), (InF, 1, &["A"])]);
    let fields =
        Fields { a: range("0", "1.5e308", "1e308"), settling: number("1"), ..Fields::default() };
    let mut m = find(&v, Setup::default(), &fields).unwrap();
    m.run(&(), &());
    let last = m.rows().last().unwrap();
    assert_eq!((last.number, last.letters, last.code()), (2, [None, Some(0.0)], "nodeOutOfRange"));
}
