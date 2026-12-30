use tay4_core::Complex;
use tay4_core::math::{cos, sin};
use tay4_core::quality::{Band, Boundary, Curve, Direction, RootPoint, compat, step_quality};

use super::*;
use crate::linear::LinearModel;
use crate::testing::{Cell, letters, linear, number, process, variant};
use Position::{G, H, InF, InG, InV, InZ, N, R, W};

const ONE: Cell<'static> = (InF, 1, &["1"]);
/// Во вновь созданном варианте f = 1.
const NO_F: Cell<'static> = (InF, 1, &["0"]);
/// UC-05: объект и регулятор, K = A.
const UC05: [Cell<'static>; 2] = [(W, 5, &["A", "0", "0.73", "0.37"]), (R, 10, &["1.17"])];

fn steady(cells: &[Cell<'_>]) -> SteadyState {
    steady_state(&process(cells).unwrap(), PadeOrder::P4, 10.0, &()).unwrap()
}

#[track_caller]
fn near(got: Indicator, want: f64, tolerance: f64) {
    let got = got.unwrap();
    assert!((got - want).abs() <= tolerance, "{got} ≠ {want}");
}

#[test]
fn m_k_090_exact_limit() {
    // UC-05, K = 0,4·Kкр
    let k = 0.4 * (1.5571 * 2.27 / 0.316017 - 1.0);
    let k = k.to_string();
    let cells = [(W, 5, &[&*k, "0", "0.73", "0.37"][..]), (R, 10, &["1.17"][..]), ONE];
    // параметр с 15 знаками
    let k = &k[..k.len().min(16)];
    let q = steady(&[(W, 5, &[k, "0", "0.73", "0.37"]), cells[1], ONE]);
    near(q.output, 0.802915201343, 1e-12);
    near(q.error, 19.708479870, 1e-8);
    assert_eq!(q.reference, Ok(1.0));
    // W = 1/p, R = 1: H = 2 — половина, H = 1 — слежение без ошибки
    let integrator: Cell<'_> = (W, 21, &["1/p"]);
    let q = steady(&[integrator, (H, 1, &["2"]), ONE]);
    assert_eq!((q.output, q.error), (Ok(0.5), Ok(50.0)));
    let q = steady(&[integrator, ONE]);
    assert_eq!((q.output, q.error), (Ok(1.0), Ok(0.0)));
    // UC-06: ошибка — точный ноль и при запаздывании
    for delay in ["0", "0.1"] {
        let w: Cell<'_> = (W, 5, &["0.920577", delay, "0.73", "0.37"]);
        let q = steady(&[w, (R, 6, &["1", "0"]), (InF, 1, &["-0.3"])]);
        assert_eq!((q.output, q.error), (Ok(-0.3), Ok(0.0)));
        assert_eq!(q.basis(), Steady::Exact(-0.3));
    }
}

#[test]
fn m_k_090_all_inputs_and_letters() {
    // W = 2/(p + 1), R = 3, H = 0,5, G = 0,25: 1 + RG + RWH = 4,75
    let links: [Cell<'_>; 4] =
        [(W, 3, &["2", "1"]), (R, 1, &["3"]), (H, 1, &["0.5"]), (G, 1, &["0.25"])];
    let with = |more: &[Cell<'_>]| steady(&[&links, more].concat());
    near(with(&[ONE]).output, 6.0 / 4.75, 1e-15);
    near(with(&[NO_F, (InG, 1, &["1"])]).output, 1.75 / 4.75, 1e-15);
    near(with(&[NO_F, (InZ, 1, &["1"])]).output, -3.0 / 4.75, 1e-15);
    near(with(&[NO_F, (InV, 1, &["1"])]).output, 2.0 / 4.75, 1e-15);
    // возмущение входит и в выход, и в ошибку: y = (6·2 − 1,75)/4,75
    let q = with(&[(InF, 6, &["2", "1"]), (InG, 1, &["-1"])]);
    near(q.output, 10.25 / 4.75, 1e-15);
    near(q.error, 50.0 * (2.0 - 10.25 / 4.75), 1e-13);
    // без задания ошибку не с чем сравнить
    let q = with(&[NO_F, (InG, 1, &["1"])]);
    assert_eq!((q.reference, q.error), (Ok(0.0), Err(Missing::ZeroReference)));
    // схема «N»: v → y как f → y
    let mut v = variant(&[&links[..], &[NO_F, (InV, 1, &["1"])]].concat());
    v.set_order(Some(BlockOrder::NR));
    let p = ProcessModel::build(&v, &LetterValues::default(), BlockOrder::RN).unwrap();
    near(steady_state(&p, PadeOrder::P4, 10.0, &()).unwrap().output, 6.0 / 4.75, 1e-15);
    // буква C в звене процесса — число, а не ноль линейной сборки
    let v = variant(&[(W, 3, &["C", "1"]), ONE]);
    let p = ProcessModel::build(&v, &letters(["0", "0", "3", "0"]), BlockOrder::RN).unwrap();
    near(steady_state(&p, PadeOrder::P4, 10.0, &()).unwrap().output, 0.75, 1e-15);
}

#[test]
fn m_k_090_no_exact_limit() {
    let relay: Cell<'_> = (N, 3, &["1", "0.1"]);
    let lag: Cell<'_> = (W, 3, &["2", "1"]);
    let q = steady(&[lag, relay, ONE]);
    assert_eq!(
        (q.output, q.error, q.basis()),
        (Err(Missing::Nonlinear), Err(Missing::Nonlinear), Steady::Tail)
    );
    let q = steady(&[lag, (InF, 3, &["1", "2", "0"])]);
    assert_eq!((q.output, q.basis()), (Err(Missing::NoInputLimit), Steady::Tail));
    assert_eq!(q.reference, Err(Missing::NoInputLimit));
    // UC-05 за границей и точно на ней: опоры нет никакой
    for (cells, axis) in [
        ([(W, 5, &["11", "0", "0.73", "0.37"][..]), UC05[1], ONE], 0),
        ([(W, 21, &["8/(p+1)^3"][..]), (R, 1, &["1"]), ONE], 2),
    ] {
        let p = process(&cells).unwrap();
        let d = Loop::new(&p, PadeOrder::P4).unwrap().d;
        assert_eq!(routh(&d, &()).unwrap().count.axis, axis);
        let q = steady(&cells);
        assert_eq!(
            (q.output, q.basis()),
            (Err(Missing::Unstable), Steady::Absent(Missing::Unstable))
        );
    }
    // неустойчивость важнее воздействия без предела
    let q = steady(&[(W, 21, &["1/(p-3)"]), (InF, 3, &["1", "2", "0"])]);
    assert_eq!(q.output, Err(Missing::Unstable));
}

#[test]
fn m_k_090_hidden_zero_root() {
    // R = (p + 1)/p и W = p/((p + 1)(p + 2)): у D есть корень в нуле, но в
    // каналах f и v он сокращается, и предел выхода существует
    let w: Cell<'_> = (W, 21, &["p/((p+1)*(p+2))"]);
    let r: Cell<'_> = (R, 6, &["1", "1"]);
    near(steady(&[w, r, ONE]).output, 1.0 / 3.0, 1e-15);
    assert_eq!(steady(&[w, r, NO_F, (InV, 1, &["1"])]).output, Ok(0.0));
    // H = 0: интегратор W ничем не охвачен
    let open: [Cell<'_>; 2] = [(W, 21, &["1/p"]), (H, 1, &["0"])];
    assert_eq!(steady(&[open[0], open[1], ONE]).output, Err(Missing::Unstable));
    // рампа на другом входе опору «хвост» не даёт: выход уходит и без неё
    let ramp: Cell<'_> = (InG, 7, &["1", "0"]);
    let q = steady(&[open[0], open[1], ONE, ramp]);
    assert_eq!((q.output, q.basis()), (Err(Missing::Unstable), Steady::Absent(Missing::Unstable)));
    // импульс: предел сигнала ноль, а интегратор его запомнит
    let pulse: Cell<'_> = (InF, 9, &["1", "1", "0"]);
    assert_eq!(steady(&[open[0], open[1], pulse]).output, Err(Missing::Unstable));
    // нулевое воздействие в процессе не участвует; g к интегратору не идёт
    let q = steady(&[open[0], open[1], (InG, 1, &["2"]), NO_F]);
    near(q.output, 2.0, 0.0);
    // числитель канала тождественно нулевой
    let q = steady(&[(W, 3, &["2", "1"]), (R, 1, &["0"]), ONE]);
    assert_eq!((q.output, q.error), (Ok(0.0), Ok(100.0)));
}

#[test]
fn m_k_003_noise_is_an_exact_zero() {
    // 10·100000,1 и 10·0,1 в двоичном виде — не целые: разности вместо нуля
    // дают 10⁻¹¹ при коэффициентах порядка 10⁶.
    let r: Cell<'_> = (R, 1, &["10"]);
    // D(0) = 1000001 − 10·100000,1 = 0: интегратор
    let w: Cell<'_> = (W, 21, &["-100000.1/(1000001*p+1000001)"]);
    assert_eq!(steady(&[w, r, ONE]).output, Err(Missing::Unstable));
    // 1 + R·G(0) = 0: слежение без ошибки, хотя интегратора нет
    let w: Cell<'_> = (W, 21, &["1000001/(1000001*p+1000001)"]);
    let q = steady(&[w, r, (G, 21, &["-0.1/(p+1)"]), ONE]);
    assert_eq!((q.output, q.error), (Ok(1.0), Ok(0.0)));
}

#[test]
fn m_f_006_limits_of_signals() {
    let none = Err(Missing::NoInputLimit);
    let cases: [(u8, &[&str], Indicator, bool); 44] = [
        (1, &["2"], Ok(2.0), false),
        (1, &["0"], Ok(0.0), true),
        (1, &["2", "0", "0", "1.5"], Ok(1.5), false),
        (1, &["-2", "0", "0", "1.5"], Ok(-1.5), false),
        (1, &["2", "0", "0", "1e-11"], Ok(2.0), false),
        (1, &["2", "0", "0", "1e-10"], Ok(2.0), false),
        (1, &["0", "1"], none, false),
        (1, &["0", "1", "0", "3"], Ok(3.0), false),
        (1, &["0", "-1", "0", "-3"], Ok(-3.0), false),
        (1, &["0", "1", "-0.1", "3"], Ok(-3.0), false),
        (1, &["0", "0", "0.1"], none, false),
        (2, &["3", "2"], Ok(3.0), false),
        (2, &["3", "0"], Ok(0.0), true),
        (2, &["0", "-1"], Ok(0.0), true),
        (2, &["3", "-1"], none, false),
        (3, &["1", "2", "0"], none, false),
        (3, &["0", "2", "0", "0", "0", "0", "0", "1", "1"], Ok(0.0), true),
        (3, &["2", "0", "0.5"], Ok(0.958851077208406), false),
        (3, &["0", "2", "0", "2", "0", "0.5"], Ok(0.958851077208406), false),
        (3, &["0", "0", "0", "0", "0", "0", "1", "1", "0"], none, false),
        (3, &["0", "0", "0", "0", "0", "0", "2", "0", "0.5"], Ok(0.958851077208406), false),
        (4, &["5", "3"], Ok(0.0), false),
        (4, &["10", "3"], Ok(3.0), false),
        (4, &["100", "3"], Ok(3.0), false),
        (4, &["100", "0"], Ok(0.0), true),
        (5, &["1", "3"], none, false),
        (5, &["1", "0"], Ok(0.0), true),
        (6, &["3", "4"], Ok(3.0), false),
        (6, &["3", "10"], Ok(3.0), false),
        (6, &["3", "10.1"], Ok(0.0), true),
        (7, &["3", "4"], none, false),
        (7, &["0", "4"], Ok(0.0), true),
        (7, &["3", "11"], Ok(0.0), true),
        (8, &["3", "4"], none, false),
        (8, &["3", "15"], none, false),
        (8, &["3", "20"], Ok(3.0), false),
        (8, &["0", "4"], Ok(0.0), true),
        (9, &["3", "2", "1"], Ok(0.0), false),
        (9, &["3", "2", "9"], Ok(1.5), false),
        (9, &["3", "2", "8"], Ok(0.0), false),
        (9, &["3", "2", "10"], Ok(1.5), false),
        (9, &["3", "2", "10.5"], Ok(0.0), true),
        (10, &["3", "1", "7"], none, false),
        (10, &["0", "1", "7"], Ok(0.0), true),
    ];
    for (kind, texts, want, quiet) in cases {
        let mut p = [Scalar::ZERO; 9];
        for (p, t) in p.iter_mut().zip(texts) {
            *p = number(t);
        }
        let s = Signal::new(kind, &p).unwrap();
        let got = limit(&s, 10.0);
        let same = got == want || got.unwrap_or(9.0) - want.unwrap_or(0.0) == f64::EPSILON / 2.0;
        assert!(same, "{kind} {texts:?}: {got:?}");
        assert_eq!(silent(&s, 10.0), quiet, "{kind} {texts:?}");
    }
}

#[test]
fn m_k_090_error_with_the_tail_basis() {
    // Реле в контуре: точного предела нет, ε — по хвосту кривой y → 0,8
    let s = steady(&[(W, 3, &["2", "1"]), (N, 3, &["1", "0.1"]), ONE]);
    let t: Vec<f64> = (0..=1000).map(|k| f64::from(k) * 0.02).collect();
    let y: Vec<f64> = t.iter().map(|t| 0.8 * (1.0 - tay4_core::math::exp(-2.0 * t))).collect();
    let curve = Curve::new(&t, &y).unwrap();
    let q = step_quality(&curve, s.basis(), Band::FIVE, None);
    near(s.error_for(&q), 20.0, 1e-9);
    // короткое окно: нет y∞ — нет и ошибки
    let short = Curve::new(&t[..60], &y[..60]).unwrap();
    let q = step_quality(&short, s.basis(), Band::FIVE, None);
    assert_eq!((s.error_for(&q), q.basis), (q.y_inf, Some(quality::Basis::Tail)));
    assert!(q.y_inf.is_err());
    // линейная система: точное число, а не разность округлённых
    let s = steady(&[(W, 21, &["1/p"]), ONE]);
    let q = step_quality(&curve, s.basis(), Band::FIVE, None);
    assert_eq!(s.error_for(&q), Ok(0.0));
    // без задания — причина
    let s = steady(&[(W, 3, &["2", "1"]), (N, 3, &["1", "0.1"]), NO_F, (InG, 1, &["1"])]);
    let q = step_quality(&curve, s.basis(), Band::FIVE, None);
    assert_eq!(s.error_for(&q), Err(Missing::ZeroReference));
}

#[test]
fn m_k_095_basis_reaches_the_indicators() {
    // y = 1 − e^(−2t): W = 1/p, R = 2
    let q = steady(&[(W, 21, &["1/p"]), (R, 1, &["2"]), ONE]);
    let t: Vec<f64> = (0..=1000).map(|k| f64::from(k) * 0.01).collect();
    let y: Vec<f64> = t.iter().map(|t| 1.0 - tay4_core::math::exp(-2.0 * t)).collect();
    let q = step_quality(&Curve::new(&t, &y).unwrap(), q.basis(), Band::FIVE, None);
    near(q.settling_time, tay4_core::math::ln(20.0) / 2.0, 1e-4);
    assert_eq!(q.y_inf, Ok(1.0));
}

/// Корни многочлена в узле: Дюран — Кернер.
fn roots(d: &Bounded) -> Vec<RootPoint> {
    let c: Vec<f64> = d.poly().trim().to_f64().coeffs().to_vec();
    let real = |x: f64| Complex::new(x, 0.0);
    let n = c.len() - 1;
    let mut z: Vec<Complex> = (0..n)
        .map(|k| Complex::new(2.0 * cos(0.4 + 2.1 * k as f64), 2.0 * sin(0.4 + 2.1 * k as f64)))
        .collect();
    for _ in 0..300 {
        for i in 0..n {
            let p = c.iter().fold(Complex::ZERO, |s, &a| s * z[i] + real(a));
            let q = (0..n).filter(|&j| j != i).fold(real(c[0]), |q, j| q * (z[i] - z[j]));
            z[i] = z[i] - p / q;
        }
    }
    z.into_iter().map(|z| RootPoint::simple(z.re, z.im, 1e-13)).collect()
}

fn nodes(v: &Variant, values: &[f64]) -> Vec<LocusNode> {
    let node = |&value: &f64| {
        let l = LetterValues { a: Scalar::try_from(value).unwrap(), ..LetterValues::default() };
        let m = LinearModel::build(v, &l, PadeOrder::P4).unwrap();
        LocusNode { value, roots: roots(m.characteristic()) }
    };
    values.iter().map(node).collect()
}

#[test]
fn m_k_113_gain_by_letter() {
    let v = variant(&UC05);
    let grid: Vec<f64> = (1..=12).map(f64::from).collect();
    let nodes = nodes(&v, &grid);
    let l = LetterValues::default();
    let q = critical_gain(&v, &l, PadeOrder::P4, &nodes, &()).unwrap();
    let c = q.first().unwrap();
    assert!((c.value - 10.184895116402).abs() < 5e-13, "{}", c.value);
    assert!((c.omega - 2.680141389571).abs() < 1e-12);
    assert_eq!((c.direction, c.boundary()), (Direction::Right, Some(Boundary::Destabilizes)));
    let c = compat::critical(&nodes).unwrap().first().unwrap();
    assert!((c.value - 10.189582440688).abs() < 1e-11 && (c.omega - 2.680115430022).abs() < 1e-11);
    // отмена и отказ сборки между узлами
    struct Yes;
    impl Cancel for Yes {
        fn is_cancelled(&self) -> bool {
            true
        }
    }
    let e = critical_gain(&v, &l, PadeOrder::P4, &nodes, &Yes);
    assert_eq!(e, Err(QualityError::Core(Error::Cancelled)));
    // G = A, D = (1 + A)(p + 1) + 1: при A = −2 корень проходит через ноль, при
    // A = −1 — MSG-011, корень уходит через бесконечность
    let algebraic = variant(&[(W, 3, &["1", "1"]), (G, 1, &["A"])]);
    let nodes = self::nodes(&algebraic, &[-3.0, -1.7, -0.8]);
    let q = critical_gain(&algebraic, &l, PadeOrder::P4, &nodes, &()).unwrap();
    let [e] = q.events[..] else { panic!("{q:?}") };
    assert_eq!((e.value, e.omega, e.boundary()), (-2.0, 0.0, Some(Boundary::Destabilizes)));
    assert!(q.unresolved.is_empty(), "{q:?}");
    let [e] = q.escapes[..] else { panic!("{q:?}") };
    assert!((e.value + 1.0).abs() < 1e-14 && e.boundary() == Some(Boundary::Stabilizes), "{e:?}");
    // W = 1/(Ap + 1): при A = 0 система не собирается, MSG-007. Нуля в сетке нет, и
    // весь поиск из-за него не отказывает; корень там уходит через бесконечность.
    let lag = variant(&[(W, 3, &["1", "A"])]);
    let q = critical_gain(&lag, &l, PadeOrder::P4, &self::nodes(&lag, &[-1.5, -0.5, 0.5]), &())
        .unwrap();
    assert_eq!((q.events.len(), &q.unresolved[..]), (0, &[(1, 2)][..]));
    let bad = variant(&[(W, 12, &["1"])]);
    let e = critical_gain(&bad, &l, PadeOrder::P4, &nodes, &()).unwrap_err();
    assert!(matches!(e, QualityError::Build(e) if e.message() == "MSG-007"));
}

/// При 1 + R·G = 0 степень падает на три, и через бесконечность уходят сразу три корня.
/// Это один уход, а не «не определено». Числа — точные дроби и корни в 60 знаков, сверка
/// `s2.py` из RV-bug010-2. R-bug010-12.
#[test]
fn m_k_114_several_roots_leave_together() {
    type Case<'a> = ([Cell<'a>; 4], (f64, f64, i32), f64, (usize, usize), Vec<f64>);
    let cases: [Case<'_>; 3] = [
        (
            [
                (W, 5, &["0.24", "0", "0.312", "0.319"]),
                (R, 1, &["A"]),
                (H, 10, &["0.12"]),
                (G, 1, &["1"]),
            ],
            (-5.1, 0.25, 40),
            -1.0,
            (2, 1),
            vec![-1.0245408393860649, -0.8064516129032258],
        ),
        (
            [
                (W, 15, &["-0.35", "0.133", "0.56"]),
                (R, 1, &["A"]),
                (H, 10, &["0.221"]),
                (G, 1, &["0.637"]),
            ],
            (-5.0, 2.0, 5),
            -1.0 / 0.637,
            (1, 2),
            vec![-3.484320557491289, -1.3710632339712754],
        ),
        (
            [
                (W, 15, &["4.6", "3.55", "0.18"]),
                (R, 1, &["A"]),
                (H, 10, &["0.05"]),
                (G, 1, &["0.35"]),
            ],
            (-20.0, 5.0, 8),
            -1.0 / 0.35,
            (2, 1),
            vec![-5.84882378574303, -0.20202020202020202],
        ),
    ];
    for (cells, (from, step, count), at, (before, after), crossings) in cases {
        let v = variant(&cells);
        let grid: Vec<f64> = (0..=count).map(|k| from + step * f64::from(k)).collect();
        let nodes = nodes(&v, &grid);
        let q = critical_gain(&v, &LetterValues::default(), PadeOrder::P4, &nodes, &()).unwrap();
        assert_eq!((q.unresolved.len(), q.undamped.len()), (0, 0), "{at}: {q:?}");
        let [e] = q.escapes[..] else { panic!("{at}: {q:?}") };
        assert!((e.value - at).abs() < 1e-13 * at.abs().max(1.0), "{at}: {e:?}");
        assert_eq!((e.before.right, e.after.right), (before, after), "{at}");
        let found: Vec<f64> = q.events.iter().map(|e| e.value).collect();
        assert_eq!(found.len(), crossings.len(), "{at}: {found:?}");
        assert!(found.iter().zip(&crossings).all(|(x, y)| (x - y).abs() < 1e-12), "{found:?}");
    }
}

fn mark(
    cells: &[Cell<'_>],
    plot: FrequencyPlot,
    mark: FrequencyMark,
    w: f64,
) -> Indicator<MarkPoint> {
    let m = linear(cells, PadeOrder::P4).unwrap();
    frequency_mark(&m.response(), plot, mark, w).unwrap()
}

const OPEN: FrequencyPlot = FrequencyPlot::Bode(Channel::Open(Opening::H));
const CLOSED: FrequencyPlot = FrequencyPlot::Bode(Channel::Closed);
const NYQUIST: FrequencyPlot = FrequencyPlot::Nyquist(Opening::H);

#[track_caller]
fn at(got: Indicator<MarkPoint>, x: f64, y: f64) {
    let p = got.unwrap();
    assert!((p.x - x).abs() < 1e-9 && (p.y - y).abs() < 1e-8, "{p:?}");
}

#[test]
fn m_k_123_marks() {
    use FrequencyMark::{Bandwidth, Critical, Cutoff, Resonance};
    let root3 = 3.0_f64.sqrt();
    let lag: [Cell<'_>; 1] = [(W, 3, &["2", "1"])];
    at(mark(&lag, OPEN, Cutoff, root3), root3, 0.0);
    // γ = 120°: точка на единичной окружности под углом −60°
    at(mark(&lag, NYQUIST, Cutoff, root3), 0.5, -root3 / 2.0);
    let cube: [Cell<'_>; 1] = [(W, 21, &["4/(p+1)^3"])];
    at(mark(&cube, OPEN, Critical, root3), root3, -6.020599913280);
    at(mark(&cube, NYQUIST, Critical, root3), -0.5, 0.0);
    let second: [Cell<'_>; 1] = [(W, 21, &["4/(p^2+p+1)"])];
    let w = 4.5_f64.sqrt();
    at(mark(&second, OPEN, Resonance, w), w, -0.198948287);
    at(mark(&second, CLOSED, Resonance, w), w, 5.274263730);
    at(mark(&second, FrequencyPlot::Magnitude, Resonance, w), w, 2.294157338706 * 0.8);
    let band = 3.350643523793;
    let level = 0.8 / 2.0_f64.sqrt();
    at(mark(&second, FrequencyPlot::Magnitude, Bandwidth, band), band, level);

    // событие не этой кривой или не этого графика
    let missing = Err(Missing::NotOnCurve);
    assert_eq!(mark(&lag, OPEN, Cutoff, 1.7), missing);
    assert_eq!(mark(&cube, NYQUIST, Critical, 1.7), missing);
    assert_eq!(mark(&lag, NYQUIST, Resonance, 1.0), missing);
    assert_eq!(mark(&lag, NYQUIST, Bandwidth, 1.0), missing);
    assert_eq!(mark(&lag, OPEN, Bandwidth, 1.0), missing);
    assert_eq!(mark(&second, CLOSED, Cutoff, w), missing);
    assert_eq!(mark(&second, CLOSED, Bandwidth, band), missing);
    assert_eq!(mark(&second, FrequencyPlot::Magnitude, Cutoff, band), missing);
    // ноль W в точке: у отметки нет ординаты
    let zero: [Cell<'_>; 1] = [(W, 21, &["(p^2+1)/(p+1)^3"])];
    assert_eq!(mark(&zero, OPEN, Resonance, 1.0), missing);
    let m = linear(&lag, PadeOrder::P4).unwrap();
    assert_eq!(frequency_mark(&m.response(), OPEN, Cutoff, -1.0), Err(Error::OutOfDomain));
}

/// Корень уходит через бесконечность: старший коэффициент обращается в ноль в узле,
/// между узлами, при A = 0 и на краю. Это не Kкр, а отдельное событие (М-K-114,
/// R-4.3c-17, R-4.3c-22). Сборка держит старший коэффициент положительным, и вместе с ним знак
/// меняет весь многочлен.
#[test]
fn m_k_114_root_through_infinity_is_not_a_crossing() {
    let grid = |from: f64, step: f64, n: i32| -> Vec<f64> {
        (0..=n).map(|k| from + f64::from(k) * step).collect()
    };
    let search = |w: &str, values: &[f64]| {
        let v = variant(&[(W, 21, &[w]), (R, 1, &["1"])]);
        let nodes = nodes(&v, values);
        critical_gain(&v, &LetterValues::default(), PadeOrder::P4, &nodes, &()).unwrap()
    };
    let inertia = "2/((A*p+1)*(0.73*p+1)*(0.37*p+1))";
    let node = "1/((A-1)*p^2+3*p+1)";
    for (w, values, step, at) in [
        // D(0) = 3: корня в нуле нет ни при каком A
        (inertia, grid(-1.0, 0.25, 8), (3, 4), 0.0),
        (inertia, grid(-0.9, 0.25, 7), (3, 4), 0.0),
        (inertia, grid(-1.0, 0.25, 4), (3, 4), 0.0),
        (node, grid(0.0, 0.5, 6), (1, 2), 1.0),
        (node, grid(0.0, 0.7, 4), (1, 2), 1.0),
        (node, grid(0.0, 0.5, 2), (1, 2), 1.0),
        // очень крупный шаг
        (node, vec![-1e6, 1e6], (0, 1), 1.0),
    ] {
        let q = search(w, &values);
        assert_eq!((q.events.len(), q.unresolved.len()), (0, 0), "{w} {values:?}");
        let [e] = q.escapes[..] else { panic!("{w} {values:?}: {q:?}") };
        assert!((e.value - at).abs() < 1e-13 && e.nodes == step, "{e:?}");
        // Слева от особого значения корень справа, правее — все слева
        assert_eq!((e.before.right, e.after.right), (1, 0));
        assert_eq!(e.boundary(), Some(Boundary::Stabilizes));
        assert_eq!(q.first(), Err(Missing::NoCrossing), "{w} {values:?}");
    }
    // Шаг в 2·10⁻⁹: ноль коэффициента шире тысячной доли шага, и разобрать нечего. Но
    // и пересечением это не названо
    let q = search(node, &grid(1.0 - 3e-9, 2e-9, 3));
    assert_eq!((&q.events[..], &q.unresolved[..]), (&[][..], &[(1, 2)][..]));
    // Справа от особого значения корни уже слева: событий нет вовсе
    let q = search(node, &grid(1.0, 0.5, 4));
    assert_eq!((q.events.len(), q.first()), (0, Err(Missing::NoCrossing)));
    assert!(q.escapes.is_empty(), "{q:?}");

    // Настоящие пересечения рядом не теряются: пара уходит вправо при A = √10
    for values in [grid(0.0, 1.0, 4), grid(0.3, 0.7, 5), vec![1.9, 4.0]] {
        let q = search("1/((A^2-4)*p^3+3*p^2+4*p+1)", &values);
        let [e] = q.events[..] else { panic!("{values:?}: {q:?}") };
        assert!((e.value - 10.0_f64.sqrt()).abs() < 1e-14 && e.omega > 0.8, "{e:?}");
        // Kкр назван, хотя раньше него корень ушёл через бесконечность
        assert_eq!(q.first(), Ok(e), "{values:?}");
        assert_eq!((q.unresolved.len(), q.escapes.len()), (0, 1), "{values:?}");
    }
    // Старший — ноль при A = 1, свободный — при A = 1 + δ: пересечение ω = 0 своё
    for (w, at) in [
        ("(A-1.5)/((A-1)*p^2+3*p+1-(A-1.5))", None),
        ("0.5/((A-1)*p^2+3*p+(0.5-A))", Some(1.0)),
        ("0.5/((A-1)*p^2+3*p+(0.501-A))", Some(1.001)),
        ("0.5/((A-1)*p^2+3*p+(0.500001-A))", Some(1.000_001)),
        ("0.5/((A-1)*p^2+3*p+(1.2-A))", Some(1.7)),
    ] {
        for values in [grid(0.0, 0.5, 6), grid(0.1, 0.7, 4)] {
            let q = search(w, &values);
            let zeros: Vec<f64> =
                q.events.iter().filter(|e| e.omega == 0.0).map(|e| e.value).collect();
            match at {
                // оба коэффициента — ноль при одном A: событий два, не разделить
                Some(1.0) => assert!(zeros.is_empty(), "{w} {values:?}: {q:?}"),
                Some(at) => {
                    let [found] = zeros[..] else { panic!("{w} {values:?}: {q:?}") };
                    assert!((found - at).abs() < 1e-13, "{w} {values:?}: {found}");
                }
                None => assert!(zeros.is_empty(), "{w} {values:?}: {q:?}"),
            }
            // Вместе — шаг не решён, порознь — уход корня назван сам
            let together = at == Some(1.0);
            let found = (!q.unresolved.is_empty(), !q.escapes.is_empty());
            assert_eq!(found, (together, !together), "{w} {values:?}: {q:?}");
        }
    }
}
