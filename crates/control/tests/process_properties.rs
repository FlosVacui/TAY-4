//! Свойства процесса на случайных схемах: счёт кончается ответом или причиной,
//! не зависит от отмены и деления на окна, режимы согласованы.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use common::*;
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use tay4_control::process::Curve;
use tay4_control::{
    BlockOrder, Halt, LetterValues, Position, Process, ProcessError, ProcessModel, Settings, Value,
    Variant,
};
use tay4_core::cancel::Cancel;
use tay4_core::ode::{Kind, Options, Trajectory};

/// Останавливает счёт через заданное число опросов, каждый раз новое.
struct Random(AtomicUsize, usize);

impl Cancel for Random {
    fn is_cancelled(&self) -> bool {
        self.0.fetch_add(1, Ordering::Relaxed) % self.1 == self.1 - 1
    }
}

/// Любой тип в каждой позиции, параметры — короткие десятичные числа.
fn any_variant() -> impl Strategy<Value = Variant> {
    let number = prop_oneof![
        3 => (-300_i32..300).prop_map(|x| f64::from(x) / 100.0),
        1 => Just(0.0),
        1 => (1_i32..100).prop_map(|x| f64::from(x) / 1000.0),
    ];
    let record = (1_u8..=20, prop::collection::vec(number, 20));
    (prop::collection::vec(record, 9), any::<bool>(), any::<u32>()).prop_map(|(all, nr, seed)| {
        let mut v = Variant::default();
        for (p, (kind, numbers)) in Position::ALL.into_iter().zip(all) {
            let mut kind = 1 + kind % p.max_type().min(20);
            // У W нужна строго правильная дробь, у R — без запаздывания
            if p == Position::W {
                kind = [3, 5, 9, 13, 15, 16][usize::from(kind) % 6];
            } else if p == Position::R && [4, 5, 8, 9, 20].contains(&kind) {
                kind = 3;
            }
            v.select(p, kind).unwrap();
            let positive = p.is_link() || !matches!(kind, 1..=3 | 7);
            for (i, x) in numbers.iter().enumerate().take(v.selected(p).params().len().max(5)) {
                let x = if positive && i > 0 { x.abs() } else { *x };
                let _ = v.set_param(p, kind, i, Value::parse(&x.to_string()).unwrap());
            }
        }
        v.set_order(Some(if nr { BlockOrder::NR } else { BlockOrder::RN }));
        v.random_seed = Some(seed);
        v
    })
}

fn build(v: &Variant) -> Option<ProcessModel> {
    ProcessModel::build(v, &LetterValues::default(), BlockOrder::RN).ok()
}

fn limited(s: Settings) -> Settings {
    let options = Options { max_steps: 2000, max_bytes: 1 << 22, ..Options::default() };
    Settings { options, integrals: true, ..s }
}

/// Обычный прогон — 400 случаев с постоянным зерном: ответ повторяется. Большой
/// перебор — `PROCESS_CASES=8000`, зерно тогда случайное. Упрощение найденного
/// примера — не дольше 20 с.
fn config() -> ProptestConfig {
    let many = std::env::var("PROCESS_CASES").ok().and_then(|n| n.parse().ok());
    ProptestConfig {
        cases: many.unwrap_or(400),
        rng_seed: if many.is_some() { RngSeed::Random } else { RngSeed::Fixed(56) },
        max_shrink_time: 20_000,
        ..ProptestConfig::default()
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn always_an_answer_or_a_reason(v in any_variant()) {
        let Some(m) = build(&v) else { return Ok(()) };
        for s in [limited(main_mode()), limited(compat())] {
            let mut p = match Process::new(&m, &grid("0", "1.5", 60), &s) {
                Ok(p) => p,
                Err(e) => {
                    prop_assert!(e != ProcessError::Misuse, "{e:?}");
                    continue;
                }
            };
            let mut out = Trajectory::new();
            let end = p.run(&(), &mut out);
            prop_assert!(end != Err(ProcessError::Misuse));
            prop_assert_eq!(p.is_complete(), end.is_ok());
            prop_assert_eq!(out.times().len() == 61, end.is_ok());
            // Нечисел в выдаче нет, стороны событий — тоже числа
            for k in 0..out.times().len() {
                prop_assert!(out.row(k).unwrap().iter().all(|x| x.is_finite()));
            }
            prop_assert!(out.events.iter().all(|e| e.left.iter().chain(&e.right).all(|x| x.is_finite())));
            let c = Curve::new(&out, &[Y, U]);
            prop_assert!(c.t.windows(2).all(|w| w[0] <= w[1]));
            prop_assert_eq!(c.column(0).len(), c.t.len());
        }
    }

    #[test]
    fn grid_does_not_change_the_answer(v in any_variant()) {
        let Some(m) = build(&v) else { return Ok(()) };
        let run = |n: usize, r: f64| {
            let options = Options {
                rtol: 1e-9 * r,
                atol: 1e-12 * r,
                max_steps: 1_000_000,
                max_switches: 5000,
                max_bytes: 1 << 25,
            };
            let s = Settings { options, ..main_mode() };
            let mut p = Process::new(&m, &grid("0", "1.5", n), &s).ok()?;
            let mut out = Trajectory::new();
            // Шаги и память кончаются почти вместе: какой предел раньше, решают узлы
            let end = p.run(&(), &mut out).map_err(|e| match e.halt() {
                Some(Halt::Memory) => Some(Halt::StepBudget),
                halt => halt,
            });
            let y: Vec<f64> = out.column(Y).step_by(n / 5).collect();
            let crossed = out.events.iter().filter(|e| matches!(e.kind, Kind::Cross(_))).count();
            Some((end, p.sensitivity().is_some(), p.rounding_error().is_some(), y, crossed))
        };
        let Some(all) = [5, 50, 500, 2000, 4000].map(|n| run(n, 1.0)).into_iter().collect::<Option<Vec<_>>>()
        else {
            return Ok(());
        };
        let fine = &all[4];
        // Замечание — от самой ошибки: у её порога сетки вправе разойтись
        for one in &all {
            prop_assert_eq!((one.0, one.2), (fine.0, fine.2));
        }
        if fine.0.is_err() || all.iter().any(|one| one.1) {
            return Ok(());
        }
        let top = fine.3.iter().fold(0.0, |a: f64, y| a.max(y.abs()));
        let apart = |a: &[f64], b: &[f64]| {
            let d = a.iter().zip(b).map(|(a, b)| (a - b).abs());
            d.fold(0.0, f64::max) / (100.0 * (1e-9 * top + 1e-12))
        };
        let worst = all.iter().map(|one| apart(&one.3, &fine.3)).fold(0.0, f64::max);
        // Полином проверяется всегда: без замечания ошибка каждой сетки — не больше E_тр
        prop_assert!(worst <= 3.0 || v.selected(Position::N).kind() != 7, "{} E_тр", worst);
        if worst > 3.0 {
            // Без замечания так бывает только у схемы, которая чувствительна сама,
            // без частых переключений: их проверка не видит
            prop_assert!(fine.4 < 100, "{} E_тр при {} пересечениях", worst, fine.4);
            let tight = run(500, 0.01).filter(|t| t.0.is_ok());
            let own = tight.map_or(f64::INFINITY, |t| apart(&t.3, &all[2].3));
            prop_assert!(worst <= 10.0 * own, "{} E_тр, сама схема — {}", worst, own);
        }
    }

    #[test]
    fn cancel_does_not_change_a_bit(v in any_variant(), every in 40_usize..200) {
        let Some(m) = build(&v) else { return Ok(()) };
        for s in [limited(main_mode()), limited(compat())] {
            let g = grid("0", "1", 40);
            let Ok(mut whole) = Process::new(&m, &g, &s) else { continue };
            let mut one = Trajectory::new();
            let end = whole.run(&(), &mut one);
            let mut parts = Process::new(&m, &g, &s).unwrap();
            let mut two = Trajectory::new();
            let stop = Random(AtomicUsize::new(0), every);
            let mut last = parts.run(&stop, &mut two);
            let mut stops = 0;
            while last == Err(ProcessError::Cancelled) && stops < 2000 {
                stops += 1;
                last = parts.resume(&m, &stop, &mut two);
            }
            if last == Err(ProcessError::Cancelled) {
                continue;
            }
            prop_assert_eq!(&last, &end);
            prop_assert_eq!(&one, &two);
            prop_assert_eq!(whole.state(), parts.state());
        }
    }
}
