use super::*;
use crate::signal::Side;
use crate::testing::{Cell, bad_positions, f, letters, process, variant};
use Position::{G, H, InF, InG, InV, InZ, N, R, W};

const LAG: Cell<'static> = (W, 3, &["1", "1"]);

fn refusal(cells: &[Cell<'_>]) -> BuildError {
    process(cells).unwrap_err()
}

#[test]
fn m_b_034_with_nonlinearity() {
    let relay: Cell<'_> = (N, 3, &["1", "0.1"]);
    let loop_n = BuildError::DirectLoop(LoopReason::NonlinearLoop);
    // N — реле, G = 0,5 без задержки: отказ; с τ_G = 0,1 — нет
    assert_eq!(refusal(&[LAG, relay, (G, 20, &["0.5", "0"])]), loop_n);
    assert!(process(&[LAG, relay, (G, 20, &["0.5", "0.1"])]).is_ok());
    // Без N та же петля допустима
    assert!(process(&[LAG, (G, 20, &["0.5", "0"])]).is_ok());
    // |K| ≤ η — допустимо
    assert!(process(&[LAG, relay, (G, 1, &["5e-11"])]).is_ok());
    assert!(process(&[LAG, relay, (G, 1, &["1e-10"])]).is_ok());
    assert_eq!(refusal(&[LAG, relay, (G, 1, &["1.01e-10"])]), loop_n);
    // K далеко ниже диапазона — это ноль
    let m = process(&[LAG, relay, (R, 1, &["1e-200"]), (G, 1, &["1e-200"])]).unwrap();
    assert_eq!(m.loop_gain(), Dd::ZERO);
    // 1 + K = 0: D не строится, причина — без него
    let links = BuildError::DirectLoop(LoopReason::DegenerateLoopLinks);
    assert_eq!(refusal(&[LAG, relay, (G, 1, &["-1"])]), links);
    assert_eq!(refusal(&[LAG, (R, 1, &["-1"]), (G, 20, &["1", "0.1"])]), links);
    assert_eq!(refusal(&[LAG, (G, 21, &["-(p+2)/(p+1)"])]), links);
}

#[test]
fn m_b_031_n_joins_the_list() {
    assert_eq!(bad_positions(&refusal(&[LAG, (N, 2, &["1", "0.1", "0.5", "90"])])), [N]);
    let cells: [Cell<'_>; 5] = [
        (G, 12, &["1"]),
        (N, 3, &["0", "1"]),
        (InF, 8, &["1", "0"]),
        (InV, 5, &["0", "1"]),
        (InZ, 9, &["1", "0", "0"]),
    ];
    assert_eq!(bad_positions(&refusal(&cells)), [W, G, N, InF, InV, InZ]);
    assert_eq!(bad_positions(&refusal(&cells[2..3])), [W, InF]);
    assert_eq!(bad_positions(&refusal(&[LAG, cells[2]])), [InF]);
    // Номера параметров: c у N, период, длительности
    let params: Vec<_> = refusal(&cells).elements().iter().map(|e| e.param).collect();
    assert_eq!(params, [None, Some(19), Some(0), Some(1), Some(0), Some(1)]);
    // В линейной сборке N и воздействия не проверяются
    let bad: [Cell<'_>; 3] = [LAG, cells[1], cells[2]];
    assert!(crate::testing::linear(&bad, tay4_core::pade::PadeOrder::P4).is_ok());
}

#[test]
fn m_b_014_letters_everywhere() {
    let mut v = variant(&[
        (W, 3, &["C", "1"]),
        (H, 1, &["A"]),
        (N, 3, &["-D", "0.1"][..0]),
        (InG, 1, &["B"]),
        (InZ, 6, &["D", "C"]),
    ]);
    v.select(N, 3).unwrap();
    v.set_param(N, 3, 0, crate::Letter::D.into()).unwrap();
    let x = letters(["2", "3", "5", "7"]);
    let m = ProcessModel::build(&v, &x, BlockOrder::RN).unwrap();
    assert_eq!(f(m.links()[0].num().coeffs()), [5.0]);
    assert_eq!(f(m.links()[2].num().coeffs()), [2.0]);
    assert_eq!(m.nonlinearity().params()[0], 7.0);
    // Параметры воздействия — после подстановки букв; тип 3 даёт частоты
    let z = m.signal(InZ).unwrap();
    assert_eq!((z.kind(), z.params()[0].value(), z.params()[1].value()), (6, 7.0, 5.0));
    assert_eq!(m.signal(InG).unwrap().params()[0].value(), 3.0);
    assert!(m.signal(N).is_none());
    let mut s = m.signals();
    let mut at = |p, t| s.value(p, t, Side::At).unwrap();
    assert_eq!((at(InF, 1.0), at(InG, 1.0), at(InV, 1.0)), (1.0, 3.0, 0.0));
    assert_eq!((at(InZ, 4.9), at(InZ, 5.0)), (0.0, 7.0));
}

#[test]
fn m_b_033_direct_and_order() {
    let m = process(&[
        (W, 5, &["1", "0.5", "1", "2"]),
        (R, 21, &["-(p+1)/(0.5p+1)"]),
        (H, 7, &["1", "0.5", "2", "0.3"]),
        (G, 3, &["0.5", "0.2"]),
    ])
    .unwrap();
    crate::testing::close(&f(m.direct()), &[0.0, -2.0, 1.2, 0.0]);
    // Без Паде: 2 + 1 + 2 + 1
    assert_eq!((m.order(), m.links()[0].delay()), (6, 0.5));
    let m = process(&[LAG, (R, 1, &["3"]), (G, 1, &["0.5"])]).unwrap();
    assert_eq!(m.loop_gain(), 1.5.into());
    // Тип 2 с шумом в n₀: K∞ = 0
    let m = process(&[LAG, (R, 2, &["3", "1", "-0.3", "0.1"])]).unwrap();
    assert_eq!(m.direct()[1], Dd::ZERO);
}

#[test]
fn block_order_and_seed() {
    let mut v = variant(&[LAG, (InF, 5, &["1", "2"])]);
    let build = |v: &Variant, order| ProcessModel::build(v, &LetterValues::default(), order);
    // Порядок варианта старше настройки
    assert_eq!(build(&v, BlockOrder::NR).unwrap().block_order(), BlockOrder::NR);
    v.set_order(Some(BlockOrder::RN));
    assert_eq!(build(&v, BlockOrder::NR).unwrap().block_order(), BlockOrder::RN);
    // «Повторить» — с того же зерна, зерно по умолчанию 0
    let m = build(&v, BlockOrder::RN).unwrap();
    for _ in 0..2 {
        let mut s = m.signals();
        assert_eq!(s.value(InF, 0.0, Side::At), Ok(2.0));
        assert_eq!(s.value(InF, 0.05, Side::At), Ok(-1.44));
    }
    v.random_seed = Some(1);
    let mut s = build(&v, BlockOrder::RN).unwrap().signals();
    assert_ne!(s.value(InF, 0.0, Side::At), Ok(2.0));
    assert!(m.nonlinearity().is_linear());
    assert_eq!(m.links()[usize::from(H.letter() == 'H') * 2].order(), 0);
}

#[test]
fn m_f_012_exact_delays() {
    use tay4_core::ode::compat::delay_steps;
    use tay4_core::poly::RBig;
    let ratio = |a: u32, b: u32| RBig::from(a) / RBig::from(b);
    let h = ratio(5, 1000);
    // 0,0125/0,005 = 2,5 → 2; в f64 частное больше половины
    let rounded = RBig::try_from(0.0125).unwrap();
    assert_eq!(delay_steps(&rounded, &h), Ok(3));
    let links: [Cell<'_>; 4] = [
        (W, 5, &["1", "0.0125", "1", "1"]),
        (H, 20, &["1", "0.0125"]),
        (G, 21, &["0.5exp(-0.0125p)"]),
        (R, 1, &["1"]),
    ];
    let m = process(&links).unwrap();
    assert_eq!(
        *m.delays(),
        [ratio(125, 10_000), RBig::ZERO, ratio(125, 10_000), ratio(125, 10_000)]
    );
    for i in [0, 2, 3] {
        assert_eq!(delay_steps(&m.delays()[i], &h), Ok(2));
        assert_eq!(m.links()[i].delay(), 0.0125);
    }
    // Половины k + 1/2 у десятичных τ: всегда к чётному
    for k in 0..200_u32 {
        let text = format!("{}e-4", 50 * k + 25);
        let m = process(&[LAG, (G, 20, &["1", &text]), (N, 1, &[])]).unwrap();
        assert_eq!(delay_steps(&m.delays()[3], &h), Ok(k.next_multiple_of(2) as usize), "{text}");
    }
    // BUG-016: слагаемое, которого в звене нет, запаздывания не отнимает
    let m = process(&[LAG, (G, 21, &["(p+1)^9-(p+1)^9+exp(-0.0125p)"])]).unwrap();
    assert_eq!((m.links()[3].delay(), &m.delays()[3]), (0.0125, &ratio(125, 10_000)));
    // |τ| < η — без запаздывания; остальные типы — тоже
    let m = process(&[LAG, (G, 20, &["1", "9e-11"]), (H, 3, &["1", "7"])]).unwrap();
    assert_eq!(*m.delays(), [RBig::ZERO, RBig::ZERO, RBig::ZERO, RBig::ZERO]);
    // Буква
    let mut v = variant(&[LAG]);
    v.select(G, 20).unwrap();
    v.set_param(G, 20, 0, crate::Letter::A.into()).unwrap();
    v.set_param(G, 20, 1, crate::Letter::D.into()).unwrap();
    let x = letters(["1", "0", "0", "0.0125"]);
    let m = ProcessModel::build(&v, &x, BlockOrder::RN).unwrap();
    assert_eq!(m.delays()[3], ratio(125, 10_000));
}

/// Останавливает счёт на опросе с заданным номером.
struct At(usize, std::sync::atomic::AtomicUsize);

impl tay4_core::cancel::Cancel for At {
    fn is_cancelled(&self) -> bool {
        self.1.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == self.0
    }
}

#[test]
fn m_f_007_too_many_edges() {
    // «Ресурс шагов» с названием входа; отмена приходит и во время розыгрыша.
    // Предел здесь меньше настоящего: `random::MAX_STEPS`
    let g = Grid::new(&RBig::ZERO, &RBig::from(50), 100).unwrap();
    let modes = [crate::Mode::Main, crate::Mode::Compat11];
    for (kind, p, param, modes) in
        [(5, ["1e-4", "1"], 0, &modes[..]), (8, ["1", "1e-4"], 1, &modes[1..])]
    {
        let m = process(&[LAG, (InZ, kind, &p)]).unwrap();
        for &mode in modes {
            let s = Settings { mode, ..Settings::default() };
            let mut run = Process::new(&m, &g, &s).unwrap();
            let stop = At(20, 0.into());
            assert_eq!(run.run(&stop, &mut ()), Err(ProcessError::Cancelled));
            assert_eq!(run.time(), 0.0);
            let e = run.run(&(), &mut ()).unwrap_err();
            let ProcessError::TooManyEdges(steps) = &e else { panic!("{e:?}") };
            assert_eq!((steps.element.position, steps.element.param), (InZ, Some(param)));
            assert_eq!((e.message(), e.halt()), (Some("MSG-065"), Some(Halt::StepBudget)));
        }
    }
}

#[test]
fn m_f_013_fronts_are_counted_in_the_window() {
    // MAX_STEPS в этих тестах — 50 000. Меандр: фронт каждые полпериода; ПСП — такт
    let ends = |kind, period: &str, to: u32| {
        let m = process(&[LAG, (InG, kind, &["1", period]), (InF, 1, &["1"])]).unwrap();
        let grid = Grid::new(&RBig::ZERO, &RBig::from(to), 2).unwrap();
        let mut p = Process::new(&m, &grid, &Settings::default()).unwrap();
        let first = p.run(&(), &mut ());
        (first.clone(), first.and_then(|()| p.resume(&m, &(), &mut ())))
    };
    // 40 000 фронтов в каждом окне: второе считается от своего начала
    assert_eq!(ends(8, "0.0001", 2), (Ok(()), Ok(())));
    assert_eq!(ends(10, "0.00005", 2), (Ok(()), Ok(())));
    for (kind, period) in [(8, "0.0001"), (10, "0.00005")] {
        let e = ends(kind, period, 3).0.unwrap_err();
        assert!(matches!(e, ProcessError::TooManyEdges(_)), "{e:?}");
    }
}

#[test]
fn every_refusal_has_its_message() {
    use tay4_core::Error;
    let element = crate::BadElement { position: InF, kind: 5, param: Some(0) };
    let all = [
        (ProcessError::from(BuildError::ZeroOrder), Some("MSG-010"), None),
        (ProcessError::DelayTooLong, Some("MSG-014"), None),
        (ProcessError::DelayBelowStep, Some("MSG-072"), None),
        (crate::TooManySteps { element }.into(), Some("MSG-065"), Some(Halt::StepBudget)),
        (ProcessError::Interval, Some("MSG-050"), None),
        (ProcessError::Cancelled, None, None),
        (ProcessError::OtherVariant, None, None),
        (ProcessError::Misuse, Some("MSG-067"), None),
    ];
    for (e, message, halt) in all {
        assert_eq!((e.message(), e.halt()), (message, halt));
        assert_eq!(e.to_string(), message.unwrap_or("—"));
    }
    for (core, halt) in [
        (Error::StepBudget, Halt::StepBudget),
        (Error::HistoryMemory, Halt::Memory),
        (Error::StepAccuracy, Halt::StepAccuracy),
        (Error::EventFailure, Halt::Event),
        (Error::SwitchBudget, Halt::Switches),
        (Error::Sliding, Halt::Sliding),
        (Error::Rk4Unstable, Halt::Rk4Unstable),
        (Error::RangeHigh, Halt::Overflow),
        (Error::RangeLow, Halt::Overflow),
        (Error::NotFinite, Halt::NotFinite),
    ] {
        let e = ProcessError::core(core, 1.5);
        assert_eq!(e, ProcessError::Halted { halt, at: 1.5 });
        assert_eq!((e.message(), e.halt()), (Some("MSG-065"), Some(halt)));
    }
    assert_eq!(ProcessError::core(Error::Cancelled, 0.0), ProcessError::Cancelled);
    assert_eq!(ProcessError::core(Error::DelayTooLong, 0.0), ProcessError::DelayTooLong);
    assert_eq!(ProcessError::core(Error::TimeGrid, 0.0), ProcessError::Misuse);
}
