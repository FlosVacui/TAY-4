use super::*;

fn law(kind: u8, p: &[f64]) -> Option<Nonlinearity> {
    let mut all = [0.0; MAX_PARAMS];
    all[..p.len()].copy_from_slice(p);
    Nonlinearity::new(kind, all).ok()
}

/// Номер неверного параметра.
fn broken(kind: u8, p: &[f64]) -> Option<usize> {
    let mut all = [0.0; MAX_PARAMS];
    all[..p.len()].copy_from_slice(p);
    Nonlinearity::new(kind, all).unwrap_err().param
}

#[test]
fn m_b_031_names_the_parameter() {
    assert_eq!(broken(2, &[0.0, -1.0, -5.0, 90.0]), Some(3));
    assert_eq!(broken(2, &[0.0, -1.0, -5.0]), Some(0));
    assert_eq!(broken(4, &[1.0, -1.0]), Some(1));
    for kind in [2, 5, 6] {
        assert_eq!(broken(kind, &[1.0, 0.6, 0.5]), Some(2));
    }
    assert_eq!((broken(8, &[1.0]), broken(9, &[1.0, -1.0])), (Some(1), Some(1)));
    assert_eq!((broken(10, &[]), broken(12, &[])), (Some(0), Some(2)));
    assert_eq!((broken(11, &[]), broken(11, &[1.0, -1.0])), (Some(0), Some(1)));
    assert_eq!(broken(7, &[1.0, 2.0, f64::INFINITY]), Some(2));
    assert_eq!((broken(0, &[]), broken(13, &[])), (None, None));
}

/// Выходы на последовательности входов от начальной памяти.
fn run(n: &Nonlinearity, xs: &[f64], sampled: bool) -> Vec<f64> {
    let mut m = n.initial_memory();
    xs.iter()
        .map(|&x| {
            let y = if sampled { n.output_sampled(x, &m) } else { n.output(x, &m) };
            m = n.remember(x, y, &m);
            y
        })
        .collect()
}

fn at(n: &Nonlinearity, x: f64) -> f64 {
    n.output(x, &n.initial_memory())
}

#[test]
fn m_b_031_validity() {
    let relay = |kind, p: &[f64]| law(kind, p).map(|n| n.is_relay());
    // Тип 2 (c, a, b, α)
    assert_eq!(relay(2, &[1.0, 0.1, 0.5, 30.0]), Some(false));
    assert_eq!(relay(2, &[1.0, 0.5, 0.5, 0.0]), Some(true));
    assert_eq!(relay(2, &[1.0, 0.6, 0.5, 0.0]), None);
    assert_eq!(relay(2, &[1.0, 0.1, 0.5, 90.0]), None);
    assert_eq!(relay(2, &[1.0, 0.1, 0.5, -0.1]), None);
    assert_eq!(relay(2, &[1.0, 0.1, 0.5, MAX_ALPHA]), Some(false));
    // Граница η: b = a + η — ещё реле, b = a − η — ещё допустимо
    assert_eq!(relay(2, &[1.0, 0.5, 0.5 + 1e-10, 0.0]), Some(true));
    assert_eq!(relay(2, &[1.0, 0.5, 0.5 + 3e-10, 0.0]), Some(false));
    assert_eq!(relay(5, &[1.0, 0.5, 0.5 - 0.9e-10]), Some(true));
    for kind in 2..=6 {
        assert!(law(kind, &[1e-10, 0.0, 0.0]).is_some(), "тип {kind}");
        assert_eq!(law(kind, &[0.9e-10, 0.0, 0.0]), None, "тип {kind}");
        assert_eq!(law(kind, &[1.0, -1e-300, 1.0]), None, "тип {kind}");
    }
    for kind in [5, 6] {
        assert_eq!(law(kind, &[1.0, 0.6, 0.5]), None);
    }
    for kind in [3, 4] {
        assert_eq!(relay(kind, &[-1.0, 0.6]), Some(true));
    }
    assert_eq!(law(8, &[1.0, 0.0]), None);
    assert_eq!(relay(8, &[1.0, 1e-300]), Some(false));
    assert_eq!(law(9, &[1.0, -0.1]), None);
    assert_eq!(relay(9, &[1.0, 0.0]), Some(false));
    assert_eq!(law(10, &[0.0]), None);
    assert_eq!(relay(10, &[1e-12]), Some(false));
    assert_eq!(law(11, &[0.9e-10, 0.0]), None);
    assert_eq!(law(11, &[-1.0, -0.1]), None);
    assert_eq!(relay(11, &[-1e-10, 0.0]), Some(false));
    assert_eq!(law(12, &[0.0, 1.0, 0.0, 2.0]), None);
    assert_eq!(relay(12, &[-1.0, 1.0, 0.0, 2.0]), Some(false));
    assert!(law(1, &[]).is_some_and(|n| n.is_linear() && n.kind() == 1));
    assert!(law(7, &[]).is_some_and(|n| !n.is_linear() && n.params() == &[0.0; MAX_PARAMS]));
    assert_eq!(law(0, &[]), None);
    assert_eq!(law(13, &[1.0; MAX_PARAMS]), None);
    assert_eq!(law(7, &[f64::NAN]), None);
}

#[test]
fn m_f_003_initial_memory() {
    let output = |kind, p: &[f64]| law(kind, p).unwrap().initial_memory().output;
    assert_eq!(output(3, &[-2.0, 1.0]), -2.0);
    assert_eq!(output(2, &[-2.1, 1.8, 1.8 + 1e-10]), -2.1);
    assert_eq!(output(2, &[-2.1, 1.8, 1.9]), 0.0);
    assert_eq!(output(11, &[2.0, 1.0, 0.7]), 0.7);
    assert_eq!(output(8, &[2.0, 1.0]), 0.0);
    // Тип 3, c = −2, a = 1, вход 0 → −2
    assert_eq!(at(&law(3, &[-2.0, 1.0]).unwrap(), 0.0), -2.0);
    let memory = |kind, p: &[f64]| law(kind, p).unwrap().has_memory();
    assert!(memory(3, &[1.0]) && memory(11, &[1.0]) && memory(2, &[1.0]));
    assert!(!memory(1, &[]) && !memory(2, &[1.0, 0.0, 1.0]) && !memory(10, &[1.0]));
}

#[test]
fn m_f_008_relays_with_zone() {
    let xs = [0.0, 1.5, 3.0, 1.5, 0.0];
    for sampled in [false, true] {
        let t5 = law(5, &[2.0, 1.0, 2.0]).unwrap();
        assert_eq!(run(&t5, &xs, sampled), [0.0, 0.0, 2.0, 2.0, 0.0]);
        let t6 = law(6, &[2.0, 1.0, 2.0]).unwrap();
        assert_eq!(run(&t6, &xs, sampled), [0.0, 2.0, 2.0, 0.0, 0.0]);
        let mirror: Vec<f64> = xs.iter().map(|x| -x).collect();
        assert_eq!(run(&t6, &mirror, sampled), [0.0, -2.0, -2.0, 0.0, 0.0]);
    }
    // Тип 5, c = −2, память −2: в полосе |c|·sign x
    let t5 = law(5, &[-2.0, 1.0, 2.0]).unwrap();
    assert_eq!((at(&t5, 1.5), at(&t5, -1.5)), (2.0, -2.0));
    // Тип 6 внутри полосы удерживает то, что решил вход в неё
    let t6 = law(6, &[2.0, 1.0, 2.0]).unwrap();
    let y = run(&t6, &[0.0, 1.5, 1.6, 3.0, 1.9, 1.2], false);
    assert_eq!(y, [0.0, 2.0, 2.0, 2.0, 0.0, 0.0]);
}

#[test]
fn m_f_008_hysteresis() {
    let t3 = law(3, &[2.0, 1.0]).unwrap();
    assert_eq!(run(&t3, &[0.0, 1.5, -0.5, -1.5, 0.5], false), [2.0, 2.0, 2.0, -2.0, -2.0]);
    // Тип 3, c = −2: за a + δ выход +2
    assert_eq!(at(&law(3, &[-2.0, 1.0]).unwrap(), 1.5), 2.0);
    // Полоса: |x| ≤ a + δ — ещё удержание
    assert_eq!(at(&t3, -1.000_09), 2.0);
    assert_eq!(at(&t3, -1.000_11), -2.0);
    // Тип 4: внутри после внешней области знак меняется один раз
    let t4 = law(4, &[1.0, 1.0]).unwrap();
    let y = run(&t4, &[0.0, 1.5, 0.5, 0.2, 1.5, 0.0], false);
    assert_eq!(y, [1.0, 1.0, -1.0, -1.0, 1.0, -1.0]);
    // Полоса сохраняет признак только в основном режиме (`f_process.md`, раздел 6)
    assert_eq!(run(&t4, &[1.1, 1.0, 0.9], false), [1.0, 1.0, -1.0]);
    assert_eq!(run(&t4, &[1.1, 1.0, 0.9], true), [1.0, 1.0, 1.0]);
    assert_eq!(run(&t4, &[1.1, 0.9, 0.8], true), [1.0, -1.0, -1.0]);
    // Вход во внутреннюю область признак потребляет, полоса его не ставит
    assert_eq!(run(&t4, &[0.5, 1.0, 0.5], false), [1.0, 1.0, 1.0]);
}

#[test]
fn m_f_008_type_2() {
    // Гладкая ветвь: 0 до a, линейно до b, наклон α за b
    let n = law(2, &[1.0, 0.1, 0.5, 45.0]).unwrap();
    assert_eq!((at(&n, 0.0), at(&n, 0.099)), (0.0, 0.0));
    assert!((at(&n, 0.3) - 0.5).abs() < 1e-15);
    assert_eq!((at(&n, 0.5), at(&n, -0.5)), (1.0, -1.0));
    assert!((at(&n, 1.5) - 2.0).abs() < 1e-15 && (at(&n, -1.5) + 2.0).abs() < 1e-15);
    let flat = law(2, &[-3.0, 0.1, 0.5, 0.0]).unwrap();
    assert_eq!((at(&flat, 9.0), at(&flat, -9.0)), (3.0, -3.0));
    // a = 0 и вход ниже η: знак — ноль, выход — тоже
    assert_eq!(at(&law(2, &[1.0, 0.0, 1.0]).unwrap(), 0.0), 0.0);
    // πα/180 < η считается нулём, чуть больше — уже нет
    assert_eq!(at(&law(2, &[1.0, 0.0, 1.0, 5e-9]).unwrap(), 1e12), 1.0);
    assert!(at(&law(2, &[1.0, 0.0, 1.0, 7e-9]).unwrap(), 1e12) > 100.0);

    // Реле: a = 1,8, c = ±2,1, b = a + η и b = a − η
    for (c, b) in [(2.1, 1.8 + 1e-10), (2.1, 1.8 - 0.9e-10), (-2.1, 1.8)] {
        let n = law(2, &[c, 1.8, b, 0.0]).unwrap();
        assert_eq!(n.initial_memory().output, c);
        for x in [1.8 - 0.99e-4, 1.8, 1.8 + 0.99e-4] {
            assert_eq!((at(&n, x), at(&n, -x)), (2.1, -2.1), "c = {c}, x = {x}");
        }
        assert_eq!((at(&n, 1.79), at(&n, 1.81)), (0.0, 2.1));
    }
    // b = a + 2η — гладкая: на входе a ещё ноль
    assert_eq!(at(&law(2, &[2.1, 1.8, 1.8 + 2e-10, 0.0]).unwrap(), 1.8), 0.0);
    // После внутренней области память — ноль, и в полосе он удерживается
    let n = law(2, &[2.1, 1.8, 1.8, 30.0]).unwrap();
    let tan30 = 0.577_350_269_189_625_8;
    let y = run(&n, &[0.0, 1.8, 2.8, 1.8], false);
    assert_eq!((y[0], y[1], y[3]), (0.0, 0.0, 2.1));
    assert!((y[2] - (2.1 + tan30)).abs() < 1e-15);
    // a = 0: внутренней области нет, в полосе — память
    let ideal = law(2, &[2.0, 0.0, 0.0, 0.0]).unwrap();
    assert_eq!(run(&ideal, &[0.0, -1.0, 0.0, 5e-5], false), [2.0, -2.0, -2.0, -2.0]);
}

#[test]
fn m_f_008_edge_of_the_band() {
    // |x| = a + δ точно — ещё полоса, внешней области нет
    let n = law(4, &[1.0, 1.0]).unwrap();
    let edge = 1.0 + RELAY_BAND;
    let m = Memory { output: 1.0, input: edge, outside: false };
    assert_eq!(n.output_sampled(0.0, &m), 1.0);
    assert_eq!(n.output_sampled(0.0, &Memory { input: edge.next_up(), ..m }), -1.0);
    assert!(!n.remember(edge, 1.0, &m).outside && n.remember(edge.next_up(), 1.0, &m).outside);
    // Нижний край полосы признак ещё сохраняет
    let m = Memory { outside: true, ..m };
    let low = 1.0 - RELAY_BAND;
    assert!(n.remember(low, 1.0, &m).outside && !n.remember(low.next_down(), 1.0, &m).outside);
    // Оба края принадлежат полосе: там — прежний выход
    assert_eq!(at(&law(3, &[2.0, 1.0]).unwrap(), -edge), 2.0);
    let n = law(5, &[2.0, 1.0, 2.0]).unwrap();
    assert_eq!((at(&n, low), at(&n, low.next_down())), (2.0, 0.0));
    // Тип 6: вход в промежуток решает область, а не полоса у её края
    let n = law(6, &[2.0, 1.0, 2.0]).unwrap();
    let held = |output, input| n.output(1.5, &Memory { output, input, outside: false });
    assert_eq!([1.0, low, low.next_down()].map(|j| held(0.0, j)), [0.0, 0.0, 2.0]);
    let high = 2.0 + RELAY_BAND;
    assert_eq!([1.95, 2.0, high, high.next_up()].map(|j| held(2.0, j)), [2.0, 2.0, 2.0, 0.0]);
    // Память и порог, равные η, знака входа не берут: выход прежний
    assert_eq!(at(&law(5, &[ETA, 1.0, 2.0]).unwrap(), -1.5), ETA);
    assert_eq!(at(&law(5, &[2.0, ETA, 2.0]).unwrap(), -1.5), 2.0);
    let n = law(8, &[2.0, 3.0]).unwrap();
    assert_eq!((n.kind(), &n.params()[..3]), (8, &[2.0, 3.0, 0.0][..]));
}

#[test]
fn m_f_008_sign_threshold() {
    // 0 < a < δ, память 2: в полосе выход |c|·s, а s = 0 при |x| < η
    let n = law(5, &[2.0, 5e-5, 1.0]).unwrap();
    // после скачка входа; непрерывный проход — в m_f_008_sign_changes_at_zero…
    let y = [0.0, 0.99e-10, ETA, -ETA].map(|x| n.output_landed(x, &n.initial_memory()));
    assert_eq!(y, [0.0, 0.0, 2.0, -2.0]);
}

#[test]
fn m_f_008_polynomial() {
    // Наклон не ограничен, только если есть член выше первой степени
    let curved = |kind, p: &[f64]| law(kind, p).unwrap().is_curved();
    assert!(!curved(7, &[2.0]) && curved(7, &[1.0, 2.0]) && curved(7, &[0.0, 0.0, 0.0, 0.0, 1.0]));
    assert!(!curved(8, &[1.0, 2.0]) && !curved(1, &[]));
    let n = law(7, &[1.0, 2.0]).unwrap();
    assert_eq!(at(&n, -2.0), 6.0);
    let n = law(7, &[1.0, 2.0, 3.0, 4.0, 5.0]).unwrap();
    assert_eq!(at(&n, 2.0), 2.0 + 8.0 + 24.0 + 64.0 + 160.0);
    assert_eq!(at(&law(1, &[]).unwrap(), -7.25), -7.25);
}

#[test]
fn m_f_009_static_types() {
    let n = law(8, &[-2.0, 3.0]).unwrap();
    assert_eq!([1.0, 1.5, 2.0, -2.0].map(|x| at(&n, x)), [-2.0, -3.0, -3.0, 3.0]);
    let n = law(9, &[2.0, 1.0]).unwrap();
    assert_eq!([1.0, -1.0, 0.0, 1.5, -3.0].map(|x| at(&n, x)), [0.0, 0.0, 0.0, 1.0, -4.0]);
    let n = law(12, &[-1.0, -1.0, 1.0, 1.0]).unwrap();
    assert_eq!([-5.0, -1.0, 0.25, 1.0, 5.0].map(|x| at(&n, x)), [-1.0, -1.0, 0.25, 1.0, 1.0]);
    let n = law(12, &[-1.0, 4.0, 0.0, 2.0, 2.0, 8.0, 3.0, 0.0]).unwrap();
    assert_eq!(
        [-2.0, -0.5, 0.0, 1.0, 2.0, 2.5, 3.0, 9.0].map(|x| at(&n, x)),
        [4.0, 3.0, 2.0, 5.0, 8.0, 4.0, 0.0, 0.0]
    );
    // Десять точек — таблица без хвоста
    let full: Vec<f64> = (0..10).flat_map(|i| [f64::from(i), f64::from(i * i)]).collect();
    let n = law(12, &full).unwrap();
    assert_eq!([8.5, 9.0, 10.0].map(|x| at(&n, x)), [72.5, 81.0, 81.0]);
}

#[test]
fn m_f_009_quantizer() {
    let n = law(10, &[2.0]).unwrap();
    let y = [-1.0, 1.0, 0.99, -0.99, 3.0, 5.1].map(|x| at(&n, x));
    assert_eq!(y, [-2.0, 2.0, 0.0, 0.0, 4.0, 6.0]);
    let q = |x: f64, q: f64| at(&law(10, &[q]).unwrap(), x);
    // В f64 0,49999999999999994 + 0,5 = 1: без точного остатка вышел бы 1
    assert_eq!(q(0.499_999_999_999_999_94, 1.0), 0.0);
    // Порог — ближайшее к (n + 1/2)q число f64: 0,25 и 0,45 на нём стоят, а 0,15 и
    // 0,35 записаны на разряд ниже
    assert_eq!((q(0.25, 0.1), q(0.45, 0.1)), (0.1 * 3.0, 0.5));
    assert_eq!((q(0.15, 0.1), q(0.35, 0.1)), (0.1, 0.1 * 3.0));
    // Края диапазона
    assert_eq!(q(1e300, 1e-300), 1e300);
    assert_eq!(q(1e-310, 1e-310), 1e-310);
    assert_eq!(q(0.6e300, 1e300), 1e300);
    assert_eq!(q(-1e-320, 1e300), 0.0);
    assert_eq!(q(9_007_199_254_740_991.0, 1.0), 9_007_199_254_740_991.0);
    // От 2⁵² до 2⁵³ ступеней соседние пороги сливаются со входом: ветвь — сам вход, а не
    // ноль. R-bug007-6
    let fine = law(10, &[0.258]).unwrap();
    for x in [7.28e15 * 0.258, -7.28e15 * 0.258, 4.6e15 * 0.258, 1e17] {
        let branch = fine.branch(x, &fine.initial_memory());
        assert_eq!(branch.line.map(|l| l.output(x)), Some(x), "{x:e}");
        assert!(branch.low <= x && x <= branch.high);
    }
}

/// BUG-012: вход на половине ступени в десятичной записи.
#[test]
fn m_f_009_input_at_a_decimal_threshold() {
    let noise = |x: f64| 8.0 * f64::EPSILON * x.abs();
    let n = law(10, &[0.1]).unwrap();
    let m = n.initial_memory();
    for i in 0..400 {
        // «i,5 ступени» — то, что введено, например 0,15; половина — от нуля
        let x: f64 = format!("{}e-2", 10 * i + 5).parse().unwrap();
        for x in [x, -x] {
            let y = n.output(n.at_threshold(x, noise(x), &m), &m);
            assert_eq!(y, x.signum() * f64::from(i + 1) * 0.1, "{x}");
            // Порог — только свой: в 10⁻¹² от него вход остаётся собой
            for x in [x * (1.0 + 1e-12), x * (1.0 - 1e-12)] {
                assert_eq!(n.at_threshold(x, noise(x), &m), x);
            }
        }
    }
    // Ступень тоньше погрешности входа: снимать со входа нечего
    let fine = law(10, &[1e-15]).unwrap();
    assert_eq!(fine.at_threshold(1.3, noise(1.3), &m), 1.3);
    // Реле: 0,4 − 0,0999 = a + δ при a = 0,3. Внутри полосы выход держится
    let relay = law(3, &[-1.0, 0.3]).unwrap();
    let (x, m) = (0.4 - 0.0999, relay.initial_memory());
    assert_eq!(relay.output(x, &m), 1.0);
    assert_eq!(relay.output(relay.at_threshold(x, noise(0.5), &m), &m), -1.0);
    // Закон без скачков у порога непрерывен: решать нечего
    let zone = law(9, &[1.0, 0.3]).unwrap();
    assert_eq!(zone.at_threshold(0.3_f64.next_up(), 1e-15, &m), 0.3_f64.next_up());
}

#[test]
fn m_f_009_backlash() {
    let n = law(11, &[-2.0, 1.0, 0.0]).unwrap();
    for sampled in [false, true] {
        assert_eq!(run(&n, &[0.0, 3.0, 2.0, 0.0], sampled), [0.0, -4.0, -4.0, -2.0]);
    }
    // Обе стороны зоны: |x − P/k| ≤ a — выход прежний
    assert_eq!(run(&n, &[0.5, 1.0, -0.5, -1.0, -1.5], false), [0.0, 0.0, 0.0, 0.0, 1.0]);
    // Удержание — тот же выход до бита, хотя k·(P/k) дал бы другой
    let n = law(11, &[3.0, 1.0, 0.1]).unwrap();
    assert_eq!(at(&n, 0.0), 0.1);
    // a = 0 — просто усиление
    let n = law(11, &[3.0, 0.0, 0.0]).unwrap();
    assert_eq!(run(&n, &[1.0, -2.0, 0.5], false), [3.0, -6.0, 1.5]);
}

#[test]
fn thresholds_by_type() {
    let near = |kind, p: &[f64], x: f64| {
        let n = law(kind, p).unwrap();
        n.thresholds(x, &n.initial_memory())
    };
    let d = RELAY_BAND;
    assert_eq!(near(1, &[], 0.0), [None, None]);
    assert_eq!(near(7, &[1.0], 0.0), [None, None]);
    // 2, гладкая: ±a, ±b
    assert_eq!(near(2, &[1.0, 0.1, 0.5], 0.0), [Some(-0.1), Some(0.1)]);
    assert_eq!(near(2, &[1.0, 0.1, 0.5], 0.1), [Some(-0.1), Some(0.5)]);
    assert_eq!(near(2, &[1.0, 0.1, 0.5], -0.7), [None, Some(-0.5)]);
    // 2, реле, и 4: ±(a ± δ); 3 — только внешний край
    for kind in [2, 4] {
        assert_eq!(near(kind, &[1.0, 1.0, 1.0], 1.0), [Some(1.0 - d), Some(1.0 + d)]);
        assert_eq!(near(kind, &[1.0, 1.0, 1.0], 0.0), [Some(d - 1.0), Some(1.0 - d)]);
    }
    assert_eq!(near(3, &[1.0, 1.0], 1.0), [Some(-1.0 - d), Some(1.0 + d)]);
    // 5, 6: ±(a − δ), ±(b + δ)
    for kind in [5, 6] {
        assert_eq!(near(kind, &[1.0, 1.0, 2.0], 1.5), [Some(1.0 - d), Some(2.0 + d)]);
        // 0 < a < δ: внутренней области нет, но знак в полосе важен
        // Полоса накрывает ноль: порог — сам ноль
        assert_eq!(near(kind, &[1.0, 5e-5, 2.0], 1e-12)[0], Some(0.0));
        assert_eq!(near(kind, &[1.0, 5e-5, 2.0], -1e-12)[1], Some(0.0));
        for a in [0.0, ETA] {
            assert_eq!(near(kind, &[1.0, a, 2.0], 0.0), [Some(-2.0 - d), Some(2.0 + d)]);
        }
        // a = δ: внутренней области тоже нет
        assert_eq!(near(kind, &[1.0, d, 2.0], ETA / 2.0), [Some(0.0), Some(2.0 + d)]);
    }
    assert_eq!(near(4, &[1.0, 5e-5], 0.0), [Some(-5e-5 - d), Some(5e-5 + d)]);
    assert_eq!(near(8, &[-2.0, 3.0], 0.0), [Some(-1.5), Some(1.5)]);
    assert_eq!(near(8, &[0.0, 3.0], 0.0), [None, None]);
    assert_eq!(near(9, &[2.0, 1.0], 5.0), [Some(1.0), None]);
    // 10: середины квантов
    assert_eq!(near(10, &[2.0], 0.5), [Some(-1.0), Some(1.0)]);
    assert_eq!(near(10, &[2.0], 1.0), [Some(-1.0), Some(3.0)]);
    assert_eq!(near(10, &[2.0], 2.2), [Some(1.0), Some(3.0)]);
    assert_eq!(near(10, &[2.0], -7.5), [Some(-9.0), Some(-7.0)]);
    assert_eq!(near(10, &[1e-300], 1.0), [None, None]);
    // 11: зона удержания вокруг P/k
    let n = law(11, &[-2.0, 1.0, 4.0]).unwrap();
    assert_eq!(n.thresholds(-2.5, &n.initial_memory()), [Some(-3.0), Some(-1.0)]);
    // 12: узлы таблицы
    let table = [-1.0, 4.0, 0.0, 2.0, 2.0, 8.0];
    assert_eq!(near(12, &table, 0.0), [Some(-1.0), Some(2.0)]);
    assert_eq!(near(12, &table, 3.0), [Some(2.0), None]);
}

/// Между соседними порогами закон гладкий: у кусочно-линейных типов середина
/// отрезка даёт среднее концов.
#[test]
fn law_is_smooth_between_thresholds() {
    let cases: [(u8, &[f64]); 9] = [
        (2, &[1.0, 0.3, 0.9, 20.0]),
        (2, &[1.0, 0.3, 0.3, 20.0]),
        (3, &[1.0, 0.4]),
        (4, &[-1.0, 0.4]),
        (5, &[1.0, 0.4, 0.8]),
        (6, &[1.0, 0.4, 0.8]),
        (8, &[-3.0, 1.1]),
        (10, &[0.37]),
        (12, &[-1.0, 4.0, 0.0, 2.0, 2.0, 8.0]),
    ];
    for (kind, p) in cases {
        let n = law(kind, p).unwrap();
        let m = n.initial_memory();
        for i in -300..300 {
            let x = f64::from(i) * 0.01 + 0.0037;
            let [lo, hi] = n.thresholds(x, &m).map(|t| t.unwrap_or(x));
            let (lo, hi) = (x + (lo - x) * 0.999, x + (hi - x) * 0.999);
            let middle = n.output(lo + (hi - lo) / 2.0, &m);
            let mean = f64::midpoint(n.output(lo, &m), n.output(hi, &m));
            assert!((middle - mean).abs() < 1e-12, "тип {kind}, x = {x}: {middle} ≠ {mean}");
        }
    }
}

#[test]
fn m_f_015_branches() {
    let memory = Memory { output: 0.0, input: 0.0, outside: false };
    let branch = |kind, p: &[f64], x: f64| law(kind, p).unwrap().branch(x, &memory);
    let ends = |b: Branch| (b.low, b.high);
    let line = |b: Branch| b.line.map(|l| (l.at, l.value, l.slope)).unwrap();
    let inf = f64::INFINITY;
    // Насыщение: наклон 2 до ±0,5, дальше — уровень
    assert_eq!(ends(branch(8, &[2.0, 1.0], 0.1)), (-0.5, 0.5));
    assert_eq!(line(branch(8, &[2.0, 1.0], 0.1)), (0.0, 0.0, 2.0));
    let b = branch(8, &[2.0, 1.0], 0.7);
    assert_eq!((ends(b), b.line.unwrap().output(9.0)), ((0.5, inf), 1.0));
    // Зона нечувствительности; порог −0,5 изнутри и снаружи
    assert_eq!(line(branch(9, &[3.0, 0.5], -2.0)), (-0.5, 0.0, 3.0));
    assert_eq!(ends(branch(9, &[3.0, 0.5], (-0.5_f64).next_up())), (-0.5, 0.5));
    assert_eq!(ends(branch(9, &[3.0, 0.5], (-0.5_f64).next_down())), (-inf, -0.5));
    // Квантователь: половина — от нуля, порог принадлежит внешней ступени
    let b = branch(10, &[0.2], 0.1);
    assert_eq!(b.line.unwrap().output(7.0), 0.2);
    assert_eq!(b.low, 0.1);
    let b = branch(10, &[0.2], -0.1);
    assert_eq!((b.high, b.line.unwrap().value), (-0.1, -0.2));
    // Квант меньше шага f64: выход — вход
    for x in [1.0, -1.0] {
        assert_eq!(line(branch(10, &[1e-300], x)), (0.0, 0.0, 1.0));
    }
    assert_eq!(ends(branch(10, &[0.5], -1e17)), (-inf, -2_251_799_813_685_248.0));
    // Люфт при удержанном 1: зона 0,8…1,2 и ход в обе стороны
    let n = law(11, &[1.0, 0.2]).unwrap();
    let held = Memory { output: 1.0, ..memory };
    assert_eq!(ends(n.branch(1.0, &held)), (0.8, 1.2));
    assert_eq!(n.branch(1.1, &held).line.unwrap().output(5.0), 1.0);
    assert_eq!(line(n.branch(1.5, &held)), (0.2, 0.0, 1.0));
    assert_eq!(line(n.branch(0.5, &held)), (-0.2, 0.0, 1.0));
    // Ломаная: середина и крайняя ордината
    let table = [0.0, 1.0, 2.0, 5.0, 4.0, 5.0];
    assert_eq!(line(branch(12, &table, 1.0)), (0.0, 1.0, 2.0));
    assert_eq!(ends(branch(12, &table, 9.0)), (4.0, inf));
    assert_eq!(branch(12, &table, -9.0).line.unwrap().output(3.0), 1.0);
    // Реле: в полосе порога — память
    let b = law(3, &[1.0, 0.5]).unwrap().branch(0.5, &held);
    assert_eq!((ends(b), b.line.unwrap().value), ((-0.5001, 0.5001), 1.0));
    // Тип 2: линейный участок и наклон 45° за b
    let p = [1.0, 0.5, 1.0, 45.0];
    assert_eq!(line(branch(2, &p, 0.75)), (0.5, 0.0, 2.0));
    let (at, value, slope) = line(branch(2, &p, -3.0));
    assert!((at, value) == (-1.0, -1.0) && (slope - 1.0).abs() < 1e-15);
    // Линейная и многочлен
    assert_eq!(
        branch(1, &[], 3.0),
        Branch { low: -inf, high: inf, line: Some(Line { at: 0.0, value: 0.0, slope: 1.0 }) }
    );
    assert_eq!(branch(7, &[1.0, 2.0], 3.0), Branch { low: -inf, high: inf, line: None });
}

#[test]
fn m_f_008_sign_changes_at_zero_in_the_band() {
    // a < δ: полоса накрывает ноль. Основной режим меняет знак ровно в нуле и
    // модуль не теряет; выборка 1.1 при |x| < η даёт ноль, как прежде
    for (kind, c, p) in [(2, 1.0, [5e-5, 5e-5]), (5, -1.0, [5e-5, 6e-5]), (6, 1.0, [5e-5, 6e-5])] {
        let n = law(kind, &[c, p[0], p[1]]).unwrap();
        let m = n.initial_memory();
        for x in [1e-5, 1e-11, 5e-324] {
            assert_eq!((n.output(x, &m), n.output(-x, &m)), (1.0, -1.0), "{kind} {x:e}");
        }
        assert_eq!((n.output(0.0, &m), n.output(-0.0, &m)), (c, c));
        assert_eq!((n.output_landed(1e-11, &m), n.output_landed(1e-9, &m)), (0.0, 1.0));
        assert_eq!((n.output_sampled(1e-11, &m), n.output_sampled(-1e-9, &m)), (0.0, -1.0));
        let b = n.branch(1e-300, &m);
        assert_eq!((b.low, b.line.unwrap().output(0.0)), (0.0, 1.0));
        assert_eq!(n.branch(-1e-300, &m).high, 0.0);
        // Начало ровно в нуле: сторону задаёт знак памяти
        let b = n.branch(0.0, &m);
        assert_eq!(b.line.unwrap().output(0.0), c);
    }
    // Погашенная память остаётся нулём
    let n = law(5, &[1.0, 5e-5, 6e-5]).unwrap();
    let off = Memory { output: 0.0, ..n.initial_memory() };
    assert_eq!((n.output(1e-5, &off), n.output(-1e-5, &off)), (0.0, 0.0));
}

#[test]
fn m_f_013_steepness() {
    for (kind, p, want) in [
        (1, &[][..], 1.0),
        (2, &[-3.0, 1.0, 2.5, 0.0], 2.0),
        (3, &[5.0, 1.0], 0.0),
        (6, &[5.0, 1.0, 2.0], 0.0),
        (7, &[1.0, -2.0, 0.5], 1.0 + 4.0 + 1.5),
        (8, &[-7.0, 1.0], 7.0),
        (9, &[4.0, 1.0], 4.0),
        (10, &[0.5], 1.0),
        (11, &[-2.0, 1.0], 2.0),
        (12, &[0.0, 0.0, 1.0, 3.0, 2.0, -5.0], 8.0),
    ] {
        assert_eq!(law(kind, p).unwrap().steepness(), want, "{kind}");
    }
    // Наклон за порогом: 45° — единица, у крутого — tg α
    for p in [[1.0, 1.0, 1.0, 60.0], [1.0, 1.0, 9.0, 60.0]] {
        assert!((law(2, &p).unwrap().steepness() - 3.0_f64.sqrt()).abs() < 1e-14);
    }
}
