//! Контрольные числа М-K-085, 090…099, 110…114, 122 и граничные случаи.

use super::critical::follow;
use super::*;
use crate::cancel::Cancel;
use crate::complex::Complex;
use crate::dd::Dd;
use crate::math::{cos, exp, exp10, sin};
use crate::poly::{Bounded, Poly};
use crate::roots::find;
use crate::routh::{Degeneracy, NodePoly, RootCount, Stability};
use crate::{Error, U};

/// Отклик y = b/D(p) на единичную ступеньку: сумма экспонент.
pub(super) struct Step {
    limit: f64,
    /// Полюс и вычет D: y = limit + Σ Re(c·e^(pt)).
    modes: Vec<(Complex, Complex)>,
}

pub(super) fn roots_of(d: &[f64]) -> Vec<Complex> {
    let n = d.len() - 1;
    let real = |x: f64| Complex::new(x, 0.0);
    let eval = |z: Complex| d.iter().fold(Complex::ZERO, |s, &c| s * z + real(c));
    let size = 1.0 + d.iter().map(|c| (c / d[0]).abs()).fold(0.0, f64::max);
    let mut z: Vec<Complex> = (0..n)
        .map(|k| {
            let a = 0.4 + core::f64::consts::TAU * k as f64 / n as f64;
            Complex::new(0.5 * size.sqrt() * cos(a), 0.5 * size.sqrt() * sin(a))
        })
        .collect();
    for _ in 0..500 {
        for i in 0..n {
            let others = (0..n).filter(|&j| j != i).fold(real(d[0]), |p, j| p * (z[i] - z[j]));
            z[i] = z[i] - eval(z[i]) / others;
        }
    }
    z
}

impl Step {
    pub(super) fn new(b: f64, d: &[f64]) -> Self {
        let n = d.len() - 1;
        let slope = |z: Complex| {
            let c = |(i, &c): (usize, &f64)| Complex::new(c * (n - i) as f64, 0.0);
            d[..n].iter().enumerate().map(c).fold(Complex::ZERO, |s, c| s * z + c)
        };
        let mode = |p| (p, Complex::new(b, 0.0) / (p * slope(p)));
        Self { limit: b / d[n], modes: roots_of(d).into_iter().map(mode).collect() }
    }

    /// Звено 2-го порядка с усилением k, ωₙ = 1.
    fn second(zeta: f64, k: f64) -> Self {
        Self::new(k, &[1.0, 2.0 * zeta, 1.0])
    }

    /// UC-05: D = 0,316017p³ + 1,5571p² + 2,27p + 1 + K, K = доля·Kкр.
    fn uc05(share: f64) -> Self {
        let k = share * (1.5571 * 2.27 / 0.316017 - 1.0);
        Self::new(k, &[0.316017, 1.5571, 2.27, 1.0 + k])
    }

    /// UC-06: D = p(0,37p + 1)(0,73p + 1) + K.
    fn uc06() -> Self {
        let k = 0.920576734708;
        Self::new(k, &[0.37 * 0.73, 1.1, 1.0, k])
    }

    fn at(&self, t: f64) -> (f64, f64) {
        self.modes.iter().fold((self.limit, 0.0), |s, &(p, c)| {
            let (r, a) = (exp(p.re * t), p.im * t);
            let y = c * Complex::new(r * cos(a), r * sin(a));
            (s.0 + y.re, s.1 + (p * y).re)
        })
    }

    /// Узлы 0, h, …, end.
    fn curve(&self, end: f64, intervals: usize) -> Curve {
        let t: Vec<f64> = (0..=intervals).map(|k| k as f64 * end / intervals as f64).collect();
        let y: Vec<f64> = t.iter().map(|&t| self.at(t).0).collect();
        Curve::new(&t, &y).unwrap()
    }

    fn model(&self) -> impl Model + '_ {
        ModelFn::new(|t| Some(self.at(t)), vec![])
    }

    /// По модели с точной опорой, окно `end`, 1000 интервалов.
    fn exact(&self, end: f64, band: Band) -> StepQuality {
        let model = self.model();
        step_quality(&self.curve(end, 1000), Steady::Exact(self.limit), band, Some(&model))
    }

    fn by_nodes(&self, end: f64, steady: Steady) -> StepQuality {
        step_quality(&self.curve(end, 1000), steady, Band::FIVE, None)
    }
}

#[track_caller]
fn near(got: Indicator, want: f64, tolerance: f64) {
    let got = got.unwrap();
    assert!((got - want).abs() <= tolerance, "{got} ≠ {want}");
}

/// Контрольные числа даны с 9–12 знаками после точки.
const DIGITS: f64 = 1e-9;

#[test]
fn m_k_085_curve_requirements() {
    let q = Step::uc05(0.4).curve(40.0, 1000);
    assert_eq!((q.times().len(), q.tail_len()), (1001, 50));
    assert_eq!(q.check(), Ok(()));
    // скачок y в t = 0,5: узел — правый предел
    let t = [0.0, 0.5, 0.5, 1.0];
    let y = [0.0, 1.0, 2.0, 3.0];
    let c = Curve::with_nodes(&t, &y, &[true, false, true, true]).unwrap();
    assert_eq!((c.times(), c.values()), (&[0.0, 0.5, 1.0][..], &[0.0, 2.0, 3.0][..]));
    assert_eq!(Curve::new(&t, &y[1..]), Err(Error::LengthMismatch));
    assert_eq!(Curve::with_nodes(&t, &y[1..], &[true; 4]), Err(Error::LengthMismatch));
    assert_eq!(Curve::with_nodes(&t, &y, &[true; 3]), Err(Error::LengthMismatch));
}

#[test]
fn m_k_085_extra_jump_points_change_nothing() {
    let s = Step::uc05(0.4);
    let plain = s.curve(40.0, 1000);
    let (mut t, mut y) = (plain.times().to_vec(), plain.values().to_vec());
    let mut node = vec![true; t.len()];
    for (at, value) in [(990, 7.0), (400, -3.0), (1, 0.5)] {
        t.insert(at, t[at]);
        y.insert(at, value);
        node.insert(at, false);
    }
    assert_eq!(Curve::with_nodes(&t, &y, &node).unwrap(), plain);
    // без признаков узлов повтор времени — отказ, а не тихий счёт
    let q = step_quality(&Curve::new(&t, &y).unwrap(), Steady::Tail, Band::FIVE, None);
    assert_eq!(q.y_inf, Err(Missing::TimeNotIncreasing));
}

#[test]
fn m_k_090_steady_value() {
    let s = Step::uc05(0.4);
    assert!((s.limit - 0.802915201343).abs() < 1e-12);
    near(s.curve(40.0, 1000).tail_mean(), 0.8029151668, 1e-10);
    near(s.curve(10.0, 1000).tail_mean(), 0.7908948964, 1e-10);
    // расхождение опор больше 0,1 полосы показывается
    let tail = |end| s.exact(end, Band::FIVE).tail.unwrap();
    assert!(tail(10.0).deviates && !tail(40.0).deviates);
    assert!(!s.by_nodes(40.0, Steady::Tail).tail.unwrap().deviates);
    // порог — доля y∞, а не число: y∞ = 100, полоса 5 % → 0,5
    let of = |shift: f64| {
        let t: Vec<f64> = (0..100).map(f64::from).collect();
        let c = Curve::new(&t, &[100.0 + shift; 100]).unwrap();
        step_quality(&c, Steady::Exact(100.0), Band::FIVE, None).tail.unwrap().deviates
    };
    assert_eq!([of(0.4), of(0.6), of(-0.4), of(-0.6)], [false, true, false, true]);
    // сумма хвоста без потери: 10¹⁶ + 1 − 10¹⁶
    let t: Vec<f64> = (0..60).map(f64::from).collect();
    let mut y = vec![0.0; 60];
    y[57..].copy_from_slice(&[1e16, 1.0, -1e16]);
    near(Curve::new(&t, &y).unwrap().tail_mean(), 1.0 / 3.0, 1e-15);
    // сумма вне f64, среднее — нет
    let top = Curve::new(&t, &[1.5e308; 60]).unwrap();
    near(top.tail_mean(), 1.5e308, 1e293);
}

#[test]
fn m_k_091_overshoot() {
    let q = Step::second(0.3, 1.0).exact(40.0, Band::FIVE);
    near(q.overshoot, 37.232610492659, 1e-11);
    near(q.y_max, 1.372326104927, 1e-12);
    let q = Step::second(0.3, -3.0).exact(40.0, Band::FIVE);
    near(q.overshoot, 37.232610492659, 1e-11);
    near(q.y_max, -4.116978314782, 4e-12);
    near(q.peak_time, 3.293283941915, 1e-11);
    let first = Step::new(1.0, &[2.0, 1.0]).exact(40.0, Band::FIVE);
    assert_eq!(first.overshoot, Ok(0.0));
    // UC-05 и UC-06 (М-K-099)
    near(Step::uc05(0.2).exact(40.0, Band::FIVE).overshoot, 24.205928317, 1e-8);
    near(Step::uc06().exact(40.0, Band::FIVE).overshoot, 24.141964872, 1e-8);
    near(Step::uc05(0.1).exact(40.0, Band::FIVE).overshoot, 10.111825525, 1e-8);
    near(Step::uc05(0.4).exact(40.0, Band::FIVE).overshoot, 46.531103388, 1e-8);
}

/// Кривая: 1 всюду, кроме заданных узлов.
fn flat(changes: &[(usize, f64)]) -> Curve {
    let t: Vec<f64> = (0..100).map(f64::from).collect();
    let mut y = vec![1.0; 100];
    y[0] = 0.0;
    for &(i, v) in changes {
        y[i] = v;
    }
    Curve::new(&t, &y).unwrap()
}

fn unit(curve: &Curve, band: Band) -> StepQuality {
    step_quality(curve, Steady::Exact(1.0), band, None)
}

#[test]
fn m_k_091_small_overshoot_keeps_its_digits() {
    // σ = 2⁻²⁰·100 %: разность считается точно
    let x = 1.0 + 1.0 / 1_048_576.0;
    assert_eq!(unit(&flat(&[(5, x)]), Band::FIVE).overshoot, Ok(100.0 / 1_048_576.0));
    let y = 0.1 * x;
    let q = Curve::new(
        flat(&[]).times(),
        &flat(&[(5, x)]).values().iter().map(|v| 0.1 * v).collect::<Vec<_>>(),
    );
    let q = step_quality(&q.unwrap(), Steady::Exact(0.1), Band::FIVE, None);
    let exact = (Dd::from(y) - 0.1.into()) / 0.1.into();
    assert_eq!(q.overshoot, Ok(100.0 * exact.to_f64()));
    // Ниже 10⁻⁶ % — ноль; времени максимума тогда тоже нет.
    let noise = unit(&flat(&[(5, 1.0 + 0.9e-8)]), Band::FIVE);
    assert_eq!((noise.overshoot, noise.peak_time), (Ok(0.0), Err(Missing::NoOvershoot)));
    let seen = unit(&flat(&[(5, 1.0 + 1.1e-8)]), Band::FIVE);
    assert!(seen.overshoot.unwrap() > 1e-6);
    near(seen.peak_time, 5.0, 0.51);
}

#[test]
fn m_k_092_peak_time() {
    near(Step::second(0.3, 1.0).exact(40.0, Band::FIVE).peak_time, 3.293283941915, 1e-11);
    near(Step::uc05(0.2).exact(40.0, Band::FIVE).peak_time, 2.411374823510, 1e-10);
    near(Step::uc06().exact(40.0, Band::FIVE).peak_time, 3.687657426980, 1e-10);
    let first = Step::new(1.0, &[2.0, 1.0]).exact(40.0, Band::FIVE);
    assert_eq!(first.peak_time, Err(Missing::NoOvershoot));
    // парабола y = 1 + 0,5 − (t − 5,3)²/50 по неравным шагам: вершина точна
    let t = [0.0, 1.0, 2.0, 3.0, 4.5, 5.0, 7.0, 8.0, 9.0, 10.0, 11.0];
    let y = t.map(|t| 1.5 - (t - 5.3) * (t - 5.3) / 50.0);
    let p = Profile::new(&Curve::new(&t, &y).unwrap(), 1.0, None).unwrap();
    assert!((p.first_peak(0.0).unwrap().time - 5.3).abs() < 1e-14);
    assert_eq!(p.first_peak(0.0).unwrap().value, y[5]);
    assert!(p.first_peak(0.5).is_none());
    // плато: вершина — середина между равными узлами
    let flat_top = unit(&flat(&[(5, 1.2), (6, 1.2)]), Band::FIVE);
    near(flat_top.peak_time, 5.5, 0.0);
}

#[test]
fn m_k_093_rise_time() {
    let ln9 = 4.394449154672;
    near(Step::new(1.0, &[2.0, 1.0]).exact(40.0, Band::FIVE).rise_time, ln9, 1e-11);
    let s = Step::second(0.3, 1.0);
    near(s.exact(40.0, Band::FIVE).rise_time, 1.321339979566, 1e-11);
    let curve = s.curve(40.0, 1000);
    let model = s.model();
    let p = Profile::new(&curve, 1.0, Some(&model)).unwrap();
    near(p.first_rise(0.1).ok_or(Missing::LevelNotReached), 0.472643873764, 1e-11);
    near(p.first_rise(0.9).ok_or(Missing::LevelNotReached), 1.793983853330, 1e-11);
    // первый переход, а не последний; линейная интерполяция: 0,1 и 0,9 на [0; 1]
    near(unit(&flat(&[(7, 0.0), (8, 0.0)]), Band::FIVE).rise_time, 0.8, 1e-15);
    // скачок в t = 0: первый узел уже выше 90 %
    assert_eq!(unit(&flat(&[(0, 1.0)]), Band::FIVE).rise_time, Ok(0.0));
    near(unit(&flat(&[(0, 0.5)]), Band::FIVE).rise_time, 0.8, 1e-15);
    // 90 % не достигнуто
    let t: Vec<f64> = (0..100).map(f64::from).collect();
    let low = Curve::new(&t, &[0.89; 100]).unwrap();
    assert_eq!(unit(&low, Band::new(0.2)).rise_time, Err(Missing::LevelNotReached));
}

#[test]
fn m_k_094_settling_time() {
    let first = Step::new(1.0, &[2.0, 1.0]);
    near(first.exact(40.0, Band::FIVE).settling_time, 5.991464547108, 1e-11);
    near(first.exact(40.0, Band::TWO).settling_time, 7.824046010856, 1e-11);
    let second = Step::second(0.3, 1.0);
    near(second.exact(40.0, Band::FIVE).settling_time, 10.137094743, DIGITS);
    near(second.exact(40.0, Band::TWO).settling_time, 11.230081468, DIGITS);
    near(Step::uc05(0.2).exact(40.0, Band::FIVE).settling_time, 4.997525857360, 1e-10);
    near(Step::uc06().exact(40.0, Band::FIVE).settling_time, 7.703823852738, 1e-10);
    for (share, time) in [(0.10, 4.115626571), (0.15, 3.788018608), (0.40, 7.138295219)] {
        near(Step::uc05(share).exact(40.0, Band::FIVE).settling_time, time, 1e-8);
    }
    // всегда внутри полосы — ноль, и колебаний нет
    let inside = unit(&flat(&[(0, 1.0), (9, 1.04)]), Band::FIVE);
    assert_eq!((inside.settling_time, inside.oscillations), (Ok(0.0), Ok(0)));
    // ровно на границе полосы — ещё внутри
    assert_eq!(unit(&flat(&[(0, 1.05), (9, 0.95)]), Band::FIVE).settling_time, Ok(0.0));
    // выход вверх и вниз: линейная интерполяция до своей границы
    near(unit(&flat(&[(20, 1.25)]), Band::FIVE).settling_time, 20.8, 1e-13);
    near(unit(&flat(&[(20, 0.75)]), Band::FIVE).settling_time, 20.8, 1e-13);
}

#[test]
fn m_k_094_nodes_against_model() {
    // tolerances.md, пример 9: ошибки сетки 40 с, 1001 точка
    let s = Step::uc05(0.2);
    let (nodes, model) = (s.by_nodes(40.0, Steady::Exact(s.limit)), s.exact(40.0, Band::FIVE));
    assert_eq!((nodes.method, model.method), (Method::Nodes, Method::Model));
    let gap = |f: fn(&StepQuality) -> Indicator| f(&nodes).unwrap() - f(&model).unwrap();
    assert!((gap(|q| q.overshoot) + 0.0041).abs() < 1e-4);
    assert!((gap(|q| q.settling_time) + 5.4e-5).abs() < 1e-6);
    assert!((gap(|q| q.peak_time).abs() - 2.5e-4).abs() < 1e-5);
}

#[test]
fn m_k_094_peaks_between_nodes_are_not_lost() {
    // Шаг 1 с при периоде 6,6 с: узлы проходят мимо вершины 1,0522.
    let s = Step::second(0.3, 1.0);
    let curve = s.curve(40.0, 40);
    let model = s.model();
    let exact = Steady::Exact(1.0);
    let by_nodes = step_quality(&curve, exact, Band::FIVE, None);
    let by_model = step_quality(&curve, exact, Band::FIVE, Some(&model));
    near(by_model.settling_time, 10.137094743, DIGITS);
    near(by_model.overshoot, 37.232610492659, 1e-11);
    assert_eq!(by_model.oscillations, Ok(2));
    assert!((by_nodes.settling_time.unwrap() - 10.137).abs() > 0.05);
}

#[test]
fn m_k_094_coarse_grid_with_a_model_equals_the_fine_one() {
    // Вершины и впадины — по обе стороны от узлов, y∞ обоих знаков. Время
    // последнего выхода задают то верх полосы, то низ.
    let (mut below, mut above) = (0, 0);
    for zeta in [0.1, 0.15, 0.2, 0.25, 0.3] {
        for k in [1.0, -2.0] {
            let s = Step::second(zeta, k);
            let model = s.model();
            let of = |intervals, band| {
                step_quality(&s.curve(60.0, intervals), Steady::Exact(k), band, Some(&model))
            };
            for band in [Band::FIVE, Band::TWO, Band::new(0.1)] {
                let fine = of(3000, band);
                for intervals in 40..76 {
                    let q = of(intervals, band);
                    let same = |a: Indicator, b: Indicator| near(a, b.unwrap(), 1e-12);
                    same(q.overshoot.map(|x| x / 100.0), fine.overshoot.map(|x| x / 100.0));
                    same(q.y_max, fine.y_max);
                    same(q.settling_time, fine.settling_time);
                    near(q.peak_time, fine.peak_time.unwrap(), 1e-9);
                    same(q.rise_time, fine.rise_time);
                    assert_eq!((q.oscillations, q.method), (fine.oscillations, Method::Model));
                }
                let end = s.at(fine.settling_time.unwrap()).0 / k;
                *(if end < 1.0 { &mut below } else { &mut above }) += 1;
            }
        }
    }
    assert!(below > 5 && above > 5, "{below} {above}");
}

#[test]
fn m_k_094_summit_never_leaves_the_higher_side() {
    // Две вершины между узлами: 1,05 при t ≈ 1,1 и 0,95 при t ≈ 1,8. Вторая
    // ниже самого узла t = 1, и деление не должно уйти к ней.
    let knots = [
        (0.0, 0.5, 0.0),
        (1.0, 1.0, 1.0),
        (1.1, 1.05, 0.0),
        (1.4, 0.2, 0.0),
        (1.8, 0.95, 0.0),
        (2.0, 0.9, -0.5),
        (3.0, 0.0, 0.0),
    ];
    let curve = |t: f64| {
        let i = knots.windows(2).position(|w| t <= w[1].0)?;
        let ((t0, y0, s0), (t1, y1, s1)) = (knots[i], knots[i + 1]);
        let (h, x) = (t1 - t0, (t - t0) / (t1 - t0));
        // кубика Эрмита
        let (d, c2) = (y1 - y0, 3.0 * (y1 - y0) - h * (2.0 * s0 + s1));
        let c3 = h * (s0 + s1) - 2.0 * d;
        Some((y0 + x * (h * s0 + x * (c2 + x * c3)), s0 + x * (2.0 * c2 + 3.0 * x * c3) / h))
    };
    for (mirror, s) in [(false, 1.0), (false, -1.0), (true, 1.0), (true, -1.0)] {
        // зеркало по времени и по знаку
        let at = |t: f64| {
            let (y, dy) = curve(if mirror { 3.0 - t } else { t })?;
            Some((s * y, if mirror { -s * dy } else { s * dy }))
        };
        let model = ModelFn::new(at, vec![]);
        let end = |t: f64| {
            let (y, dy) = at(t).unwrap();
            (t, s * y, s * dy)
        };
        let top = |a, b| curve::summit(&model, end(a), end(b), s).unwrap();
        let (t, y) = top(1.0, 2.0).unwrap();
        assert!((t - if mirror { 1.9 } else { 1.1 }).abs() < 1e-7, "{t}");
        assert!((y - s * 1.05).abs() < 1e-14, "{y}");
        // монотонный отрезок и вершина ровно на конце: внутри ничего нет
        let (a, b) = if mirror { (1.9, 2.6) } else { (0.4, 1.1) };
        assert_eq!(top(a, b), None);
        let (a, b) = if mirror { (2.1, 2.9) } else { (0.1, 0.9) };
        assert_eq!(top(a, b), None);
    }
}

#[test]
fn m_k_094_model_refusal_returns_to_nodes() {
    let s = Step::uc05(0.2);
    let curve = s.curve(40.0, 1000);
    let steady = Steady::Exact(s.limit);
    let by_nodes = step_quality(&curve, steady, Band::FIVE, None);
    // отказ всюду, у вершины, только на пересечении полосы; нечисло
    let never = |_: f64| None;
    let peak = |t: f64| (!(2.0..3.0).contains(&t)).then(|| s.at(t));
    let exit = |t: f64| (!(4.97..5.0).contains(&t)).then(|| s.at(t));
    let nan = |t: f64| Some((s.at(t).0, if t > 2.0 { f64::NAN } else { s.at(t).1 }));
    let inf =
        |t: f64| Some((if t > 4.97 && t < 5.0 { f64::INFINITY } else { s.at(t).0 }, s.at(t).1));
    let models: [&dyn Fn(f64) -> Option<(f64, f64)>; 5] = [&never, &peak, &exit, &nan, &inf];
    for model in models {
        let model = ModelFn::new(model, vec![]);
        assert_eq!(step_quality(&curve, steady, Band::FIVE, Some(&model)), by_nodes);
    }
    // отказ в момент шага интегратора
    let gap = |t: f64| (t != 0.05).then(|| s.at(t));
    let model = ModelFn::new(gap, vec![0.01, 0.05]);
    assert_eq!(step_quality(&curve, steady, Band::FIVE, Some(&model)), by_nodes);
}

#[test]
fn m_k_095_settled_table() {
    // строка таблицы: опора, последний индекс, дрейф, tр
    let row = |s: &Step, y_inf: f64| {
        let curve = s.curve(10.0, 1000);
        let p = Profile::new(&curve, y_inf, None).unwrap();
        let exit = p.last_exit(0.05);
        (exit.node.unwrap(), curve.drift(y_inf).unwrap(), p.settled(0.05, Basis::Tail), exit.time)
    };
    let (a, b) = (Step::uc05(0.4), Step::uc06());
    let tail = |s: &Step| s.curve(10.0, 1000).tail_mean().unwrap();
    for (s, y, index, drift, status, time) in [
        (&a, a.limit, 713, 0.002507, Ok(()), Some(7.138283)),
        (&a, tail(&a), 846, 0.017744, Err(Missing::Drift), None),
        (&b, 1.0, 770, 0.002502, Ok(()), Some(7.703813)),
        (&b, tail(&b), 802, 0.009122, Ok(()), Some(8.029653)),
    ] {
        let got = row(s, y);
        assert_eq!((got.0, got.2), (index, status));
        assert!((got.1 - drift).abs() < 1e-6, "{}", got.1);
        assert!(time.is_none_or(|t| (got.3 - t).abs() < 1e-6), "{}", got.3);
    }
    near(b.by_nodes(10.0, Steady::Tail).y_inf, 1.011732, 1e-6);
    let model = a.model();
    let q = step_quality(&a.curve(10.0, 1000), Steady::Tail, Band::FIVE, Some(&model));
    assert_eq!((q.y_inf, q.method), (Err(Missing::Drift), Method::Model));
    // сетка 40 с
    near(a.by_nodes(40.0, Steady::Exact(a.limit)).settling_time, 7.137957, 1e-6);
    assert_eq!(a.by_nodes(40.0, Steady::Tail).settled, Ok(()));
}

#[test]
fn m_k_095_not_settled() {
    let t: Vec<f64> = (0..=1000).map(|k| f64::from(k) * 0.03).collect();
    let y: Vec<f64> = t.iter().map(|t| exp(0.2 * t)).collect();
    let q = step_quality(&Curve::new(&t, &y).unwrap(), Steady::Tail, Band::FIVE, None);
    assert_eq!((q.settled, q.settling_time), (Err(Missing::LateExit), Err(Missing::LateExit)));
    assert_eq!((q.y_inf, q.overshoot), (Err(Missing::LateExit), Err(Missing::LateExit)));
    assert_eq!((q.basis, q.oscillations), (Some(Basis::Tail), Err(Missing::LateExit)));
    // звено 1-го порядка на [0; 3]: 90 % не пройдено, вершины ещё могло не быть
    let q = Step::new(1.0, &[2.0, 1.0]).exact(3.0, Band::FIVE);
    assert_eq!(q.settled, Err(Missing::LateExit));
    assert_eq!((q.y_inf, q.rise_time), (Ok(1.0), Err(Missing::LevelNotReached)));
    assert_eq!((q.peak_time, q.overshoot), (Err(Missing::LateExit), Err(Missing::LateExit)));
    assert!(!q.by_window && q.y_max == Err(Missing::LateExit));
    // последние 10 % узлов: из 100 — номера 90…99
    assert_eq!(unit(&flat(&[(90, 1.2)]), Band::FIVE).settled, Err(Missing::LateExit));
    assert_eq!(unit(&flat(&[(99, 1.2)]), Band::FIVE).settled, Err(Missing::LateExit));
    // номер 89 — раньше; но дрейф среднего узлов 90…94 нулевой
    assert_eq!(unit(&flat(&[(89, 1.2)]), Band::FIVE).settled, Ok(()));
}

#[test]
fn m_k_095_short_window_does_not_invent_overshoot() {
    // ζ = 0,3: σ = 37,23 %. Окно 2 с кончается до вершины: σ было бы 2 %.
    let s = Step::second(0.3, 1.0);
    let q = s.exact(2.0, Band::FIVE);
    assert!(s.at(2.0).0 > 1.01);
    let edge = Missing::MaximumAtEdge;
    assert_eq!((q.overshoot, q.y_max, q.peak_time), (Err(edge), Err(edge), Err(edge)));
    near(q.rise_time, 1.321339979566, 1e-11);
    // окно 4 с: вершина пройдена, числа верны, хотя процесс не установился
    let q = s.exact(4.0, Band::FIVE);
    assert_eq!((q.settled, q.settling_time), (Err(Missing::LateExit), Err(Missing::LateExit)));
    near(q.overshoot, 37.232610492659, 1e-11);
    near(q.peak_time, 3.293283941915, 1e-11);
    assert!(q.by_window && !s.exact(40.0, Band::FIVE).by_window);
    // нарастающие колебания: вершина была, но наибольшее — на краю
    let t: Vec<f64> = (0..=1000).map(|k| f64::from(k) * 0.02).collect();
    let y: Vec<f64> = t.iter().map(|&t| 1.0 - exp(0.05 * t) * cos(t)).collect();
    let rising = Curve::new(&t[..=400], &y[..=400]).unwrap();
    let q = step_quality(&rising, Steady::Exact(1.0), Band::FIVE, None);
    assert!(q.peak_time.is_ok() && q.overshoot.is_ok());
    let rising = Curve::new(&t[..=465], &y[..=465]).unwrap();
    let q = step_quality(&rising, Steady::Exact(1.0), Band::FIVE, None);
    assert!(q.peak_time.is_ok());
    assert_eq!(q.overshoot, Err(Missing::MaximumAtEdge));
}

#[test]
fn m_k_095_window_ends_before_the_peak() {
    // ζ = 0,6, ωₙ = 0,3: за 10 с кривая вошла в полосу и проходит y∞ на пути к
    // вершине 1,0948. По первым двум условиям процесс «установился».
    let s = Step::new(0.09, &[1.0, 0.36, 0.09]);
    let short = [
        s.exact(10.0, Band::FIVE),
        s.by_nodes(10.0, Steady::Exact(1.0)),
        s.exact(10.0, Band::new(0.07)),
    ];
    for q in short {
        assert_eq!(q.settled, Err(Missing::Departing), "{q:?}");
        assert_eq!(q.settling_time, Err(Missing::Departing));
        assert_eq!(
            (q.overshoot, q.y_max),
            (Err(Missing::MaximumAtEdge), Err(Missing::MaximumAtEdge))
        );
    }
    let q = s.exact(120.0, Band::FIVE);
    near(q.overshoot, 9.478022482, 1e-6);
    near(q.settling_time, 17.430, 1e-3);
    near(q.peak_time, 13.090, 1e-3);
    assert_eq!((q.settled, q.oscillations), (Ok(()), Ok(1)));
    // кривая уходит от y∞, но из полосы не выйдет; возвращается — тоже можно
    let end = |a: f64, b: f64| unit(&flat(&[(98, a), (99, b)]), Band::FIVE).settled;
    // наклон 0,003 за шаг: за 0,1 окна — 0,0297
    assert_eq!((end(1.0, 1.003), end(1.0, 0.997)), (Ok(()), Ok(())));
    assert_eq!(
        (end(1.0, 1.005), end(1.0, 0.995)),
        (Err(Missing::Departing), Err(Missing::Departing))
    );
    assert_eq!((end(1.045, 1.04), end(0.955, 0.96)), (Ok(()), Ok(())));
    // хвостовая опора: правила нет
    let q = step_quality(&flat(&[(98, 1.0), (99, 1.005)]), Steady::Tail, Band::FIVE, None);
    assert_eq!(q.settled, Ok(()));
}

#[test]
fn m_k_095_departure_does_not_depend_on_units() {
    // Окно 10 с, последние 0,2 с кривая уходит со скоростью s: порог полосы 5 %
    // — 0,2s + 0,1·10·s = 0,05, то есть s = 0,041(6).
    for (scale, start) in [(1.0, 0.0), (-100.0, 1000.0), (0.01, -50.0)] {
        for (s, expected) in [(0.041, Ok(())), (0.0423, Err(Missing::Departing))] {
            let at = |t: f64| {
                let past = t - start - 9.8;
                let u = if past > 0.0 { (1.0 + s * past, s) } else { (1.0, 0.0) };
                Some((scale * u.0, scale * u.1))
            };
            let t: Vec<f64> = (0..=100).map(|k| start + 0.1 * f64::from(k)).collect();
            let y: Vec<f64> = t.iter().map(|&t| at(t).unwrap().0).collect();
            let curve = Curve::new(&t, &y).unwrap();
            let model = ModelFn::new(at, vec![]);
            for model in [None, Some(&model as &dyn Model)] {
                let q = step_quality(&curve, Steady::Exact(scale), Band::FIVE, model);
                assert_eq!(q.settled, expected, "{scale} {s} {:?}", q.method);
            }
        }
    }
}

#[test]
fn m_k_091_uc05_on_two_windows() {
    for (share, sigma) in [(0.1, 10.112), (0.2, 24.206), (0.3, 36.255), (0.4, 46.531)] {
        for end in [10.0, 40.0] {
            near(Step::uc05(share).exact(end, Band::FIVE).overshoot, sigma, 5e-4);
        }
    }
}

#[test]
fn m_k_095_tail_is_shown_without_indicators() {
    // UC-05, K = 0,4·Kкр, 10 с: чисел нет, а среднее и дрейф — на экране
    let s = Step::uc05(0.4);
    let q = s.by_nodes(10.0, Steady::Tail);
    assert_eq!((q.y_inf, q.overshoot), (Err(Missing::Drift), Err(Missing::Drift)));
    let tail = q.tail.unwrap();
    assert!((tail.mean - 0.790895).abs() < 1e-6 && !tail.deviates);
    near(tail.drift, 0.017744, 1e-6);
    // при точной опоре дрейф — от неё
    near(s.exact(10.0, Band::FIVE).tail.unwrap().drift, 0.002507, 1e-6);
    let q = step_quality(&s.curve(10.0, 1000), Steady::Absent(Missing::Unstable), Band::FIVE, None);
    near(q.tail.unwrap().drift, 0.017744, 1e-6);
    // негодная кривая хвоста не имеет
    let short = Curve::new(&[0.0, 1.0], &[0.0, 1.0]).unwrap();
    assert!(unit(&short, Band::FIVE).tail.is_none());
}

#[test]
fn m_k_092_maximum_at_the_edge() {
    // Φ = (1,6p + 1)/(p + 1): σ = 60 % в t = 0, вершины внутри окна нет
    let t: Vec<f64> = (0..=1000).map(|k| f64::from(k) * 0.02).collect();
    let y: Vec<f64> = t.iter().map(|&t| 1.0 + 0.6 * exp(-t)).collect();
    let q = unit(&Curve::new(&t, &y).unwrap(), Band::FIVE);
    near(q.overshoot, 60.0, 1e-12);
    assert_eq!((q.y_max, q.peak_time), (Ok(1.6), Err(Missing::MaximumAtEdge)));
    // пока не установилось, вершина может быть впереди
    let q = unit(&Curve::new(&t[..=100], &y[..=100]).unwrap(), Band::FIVE);
    assert_eq!((q.overshoot, q.y_max), (Err(Missing::LateExit), Err(Missing::LateExit)));
}

#[test]
fn m_k_091_tail_noise_is_not_an_overshoot() {
    // Хвостовая опора, звено 1-го порядка T = 1, окно 6 с: последний узел выше
    // среднего хвоста на 0,04 %. Это ошибка опоры.
    let q = Step::new(1.0, &[1.0, 1.0]).by_nodes(6.0, Steady::Tail);
    assert_eq!((q.settled, q.overshoot), (Ok(()), Ok(0.0)), "{q:?}");
    assert_eq!(q.peak_time, Err(Missing::NoOvershoot));
    assert!((q.y_max.unwrap() - 0.99752).abs() < 1e-5);
    // Пройденный максимум 0,4 % считается, край 0,8 % — нет; 3 % — уже вершина
    let tail = |c: &[(usize, f64)]| step_quality(&flat(c), Steady::Tail, Band::FIVE, None);
    let q = tail(&[(20, 1.004), (99, 1.008)]);
    let y_inf = q.y_inf.unwrap();
    near(q.overshoot, 100.0 * (1.004 / y_inf - 1.0), 1e-12);
    // yмакс — наибольшее значение самой кривой
    assert_eq!((q.y_max, q.peak_time.unwrap().round()), (Ok(1.008), 20.0));
    let q = tail(&[(20, 1.004), (99, 1.03)]);
    assert_eq!(q.settled, Ok(()));
    assert_eq!((q.overshoot, q.y_max), (Err(Missing::MaximumAtEdge), Err(Missing::MaximumAtEdge)));
}

#[test]
fn m_k_094_spike_between_nodes() {
    // y = 1 − e^(−t) + 2,5·(e^(−300t) − e^(−2000t)): выброс 1,52 короче шага 0,04
    let at = |t: f64| {
        let (a, b, c) = (exp(-t), exp(-300.0 * t), exp(-2000.0 * t));
        Some((1.0 - a + 2.5 * (b - c), a + 2.5 * (2000.0 * c - 300.0 * b)))
    };
    let t: Vec<f64> = (0..=1000).map(|k| f64::from(k) * 0.04).collect();
    let y: Vec<f64> = t.iter().map(|&t| at(t).unwrap().0).collect();
    let curve = Curve::new(&t, &y).unwrap();
    // шаги интегратора: растут в 1,5 раза; лишние — вне окна и на узлах
    let mut steps = vec![-1.0, 0.0];
    steps.extend((0..40).map(|k| 1e-5 * crate::math::pow(1.5, f64::from(k))));
    let model = ModelFn::new(at, steps);
    let q = step_quality(&curve, Steady::Exact(1.0), Band::FIVE, Some(&model));
    near(q.overshoot, 52.15, 0.01);
    near(q.rise_time, 2.7e-4, 1e-5);
    let (y, slope) = at(q.peak_time.unwrap()).unwrap();
    assert!(slope.abs() < 1e-9 && Ok(y) == q.y_max);
    // узлы решают хвост и правило 10 %: статус и tр прежние
    near(q.settling_time, crate::math::ln(20.0), 1e-11);
    assert_eq!((q.method, q.oscillations), (Method::Model, Ok(1)));
}

#[test]
fn m_k_090_steady_error_and_zero_limit() {
    near(steady_error(1.0, 0.802915201343), 19.7084798657, 1e-9);
    assert_eq!((steady_error(-2.0, -1.0), steady_error(2.0, 3.0)), (Ok(-50.0), Ok(-50.0)));
    assert_eq!(steady_error(0.0, 1.0), Err(Missing::ZeroReference));
    assert_eq!(steady_error(1e-300, 1e300), Err(Missing::NotFinite));
    // возмущение в астатической системе: y∞ = 0 известен, нормировать не на что
    let t: Vec<f64> = (0..=1000).map(|k| f64::from(k) * 0.04).collect();
    let y: Vec<f64> = t.iter().map(|&t| exp(-t) - exp(-2.0 * t)).collect();
    let curve = Curve::new(&t, &y).unwrap();
    let q = step_quality(&curve, Steady::Exact(0.0), Band::FIVE, None);
    assert_eq!(
        (q.y_inf, q.overshoot, q.settled),
        (Ok(0.0), Err(Missing::NearZero), Err(Missing::NearZero))
    );
    assert!(q.tail.is_some());
    // хвост близ нуля — не точный ноль
    let q = step_quality(&curve, Steady::Tail, Band::FIVE, None);
    assert_eq!(q.y_inf, Err(Missing::NearZero));
}

#[test]
fn m_k_096_oscillations() {
    let second = Step::second(0.3, 1.0);
    assert_eq!(second.exact(40.0, Band::FIVE).oscillations, Ok(2));
    assert_eq!(second.exact(40.0, Band::TWO).oscillations, Ok(2));
    assert_eq!(Step::new(1.0, &[2.0, 1.0]).exact(40.0, Band::FIVE).oscillations, Ok(0));
    assert_eq!(Step::uc05(0.1).exact(40.0, Band::FIVE).oscillations, Ok(1));
    assert_eq!(Step::uc05(0.4).exact(40.0, Band::FIVE).oscillations, Ok(2));
    // ровно на уровне не считается
    let q = unit(&flat(&[(5, 1.05), (10, 1.06), (20, 0.5)]), Band::FIVE);
    assert_eq!(q.oscillations, Ok(1));
}

#[test]
fn m_k_091_to_096_equal_values() {
    let profile = |c: &[(usize, f64)]| Profile::new(&flat(c), 1.0, None).unwrap();
    // равные максимумы: берётся первый, край окна ни при чём
    let (top, at_end) = profile(&[(5, 1.25), (99, 1.25)]).maximum();
    assert_eq!((top.time, at_end), (5.0, false));
    assert!(profile(&[(5, 1.2), (99, 1.25)]).maximum().1);
    // плато — одна вершина
    let p = profile(&[(5, 1.25), (6, 1.25)]);
    assert_eq!(p.oscillations(0.05, 90.0), 1);
    // вершина ровно на пороге не считается
    assert_eq!((p.first_peak(0.25), p.first_peak(0.24).unwrap().excess), (None, 0.25));
    // вершина ровно в момент границы — уже не раньше неё
    let p = profile(&[(5, 1.25)]);
    assert_eq!((p.oscillations(0.05, 5.0), p.oscillations(0.05, 5.1)), (0, 1));
    // дрейф ровно 0,2 полосы допустим
    let shifted: Vec<(usize, f64)> = (90..95).map(|i| (i, 1.125)).collect();
    let p = profile(&shifted);
    assert_eq!(flat(&shifted).drift(1.0), Ok(0.125));
    let settled = |band| p.settled(band, Basis::Exact);
    assert_eq!((settled(0.625), settled(0.6)), (Ok(()), Err(Missing::Drift)));
}

#[test]
fn m_k_097_refusals() {
    let short = Curve::new(&[0.0, 1.0, 2.0], &[0.0, 1.0, 1.0]).unwrap();
    assert_eq!(unit(&short, Band::FIVE).y_inf, Err(Missing::TooFewPoints));
    let nine: Vec<f64> = (0..9).map(f64::from).collect();
    assert_eq!(Curve::new(&nine, &nine).unwrap().check(), Err(Missing::TooFewPoints));
    let t: Vec<f64> = (0..10).map(f64::from).collect();
    assert_eq!(Curve::new(&t, &t).unwrap().check(), Ok(()));
    let zero = step_quality(&Curve::new(&t, &[0.0; 10]).unwrap(), Steady::Tail, Band::FIVE, None);
    assert_eq!((zero.y_inf, zero.settled), (Err(Missing::NearZero), Err(Missing::NearZero)));
    let level = |y| {
        step_quality(&Curve::new(&t, &[1.0; 10]).unwrap(), Steady::Exact(y), Band::FIVE, None).y_inf
    };
    assert_eq!((level(0.0), level(-0.99e-9)), (Ok(0.0), Ok(-0.99e-9)));
    assert_eq!((level(1e-9), level(f64::NAN)), (Ok(1e-9), Err(Missing::NotFinite)));
    let sigma = |y| {
        step_quality(&Curve::new(&t, &[y; 10]).unwrap(), Steady::Exact(y), Band::FIVE, None)
            .overshoot
    };
    assert_eq!((sigma(0.99e-9), sigma(1e-9)), (Err(Missing::NearZero), Ok(0.0)));
    // повтор времени в середине
    let repeat = [0.0, 1.0, 2.0, 3.0, 4.0, 4.0, 6.0, 7.0, 8.0, 9.0];
    assert_eq!(Curve::new(&repeat, &t).unwrap().check(), Err(Missing::TimeNotIncreasing));
    for bad in [f64::NAN, f64::INFINITY] {
        let mut x = t.clone();
        x[4] = bad;
        assert_eq!(Curve::new(&x, &t).unwrap().check(), Err(Missing::NotFinite));
        assert_eq!(Curve::new(&t, &x).unwrap().tail_mean(), Err(Missing::NotFinite));
    }
    // y/y∞ вне f64
    let huge = Curve::new(&t, &[1e305; 10]).unwrap();
    let q = step_quality(&huge, Steady::Exact(1e-8), Band::FIVE, None);
    assert_eq!(q.y_inf, Err(Missing::NotFinite));
    // неустойчивая система и прерванный счёт: причина у каждого показателя
    for reason in [Missing::Unstable, Missing::Interrupted] {
        let q = step_quality(&huge, Steady::Absent(reason), Band::FIVE, None);
        assert_eq!([q.y_inf, q.y_max, q.overshoot, q.peak_time], [Err(reason); 4]);
        assert_eq!([q.rise_time, q.settling_time], [Err(reason); 2]);
        assert_eq!((q.settled, q.oscillations, q.basis), (Err(reason), Err(reason), None));
    }
}

#[test]
fn reasons_are_distinct() {
    for (i, a) in Missing::ALL.iter().enumerate() {
        assert_eq!(*a as usize, i);
    }
}

#[test]
fn m_k_122_band_changes_only_its_own_numbers() {
    let s = Step::uc06();
    let same = |q: StepQuality| (q.y_inf, q.y_max, q.overshoot, q.peak_time, q.rise_time);
    let of = |end, steady, band| step_quality(&s.curve(end, 1000), steady, band, None);
    for steady in [Steady::Exact(1.0), Steady::Tail] {
        for end in [3.0, 10.0, 40.0] {
            assert_eq!(same(of(end, steady, Band::FIVE)), same(of(end, steady, Band::TWO)));
        }
    }
    // хвост 10 с: дрейф 0,0091 годится для 5 % и не годится для 2 %
    let q = of(10.0, Steady::Tail, Band::TWO);
    assert!(q.y_inf.is_ok());
    assert_eq!(q.settling_time, Err(Missing::Drift));
    for bad in [0.0, 1.0, -0.05, 2.0, f64::NAN] {
        assert_eq!(Band::new(bad), Band::default());
    }
    assert_eq!((Band::new(0.02), Band::new(0.5).value()), (Band::TWO, 0.5));
}

#[test]
fn m_k_098_integrals() {
    let t: Vec<f64> = (0..=2000).map(|k| f64::from(k) * 0.0015).collect();
    let e: Vec<f64> = t.iter().map(|&t| exp(-t)).collect();
    let q = integrals_of_record(&t, &e).unwrap();
    near(q.i1, 0.950213109797, 5e-13);
    near(q.i2, 0.498760997982, 5e-13);
    assert_eq!((q.horizon, q.source), (3.0, IntegralSource::Record));
    let q = compat::integrals(0.0015, &e[1..]);
    near(q.i1, 0.9495004500983294, 1e-14);
    near(q.i2, 0.4980128570462107, 1e-14);
    assert_eq!((q.horizon, q.source), (3.0, IntegralSource::Rectangles));
    let q = integrals_of_state(0.950212931632, 0.498760623912, 3.0);
    assert_eq!((q.i1, q.horizon, q.source), (Ok(0.950212931632), 3.0, IntegralSource::States));
    assert_eq!(integrals_of_state(1.0, f64::INFINITY, 3.0).i2, Err(Missing::NotFinite));
}

#[test]
fn m_k_098_square_does_not_overflow() {
    let e = 2e154;
    let q = compat::integrals(0.001, &[-e]);
    near(q.i2, 4e305, 1e290);
    let q = integrals_of_record(&[0.0, 0.001], &[e, -e]).unwrap();
    near(q.i2, 4e305, 1e290);
    let q = compat::integrals(1.0, &[e]);
    assert_eq!((q.i1, q.i2), (Ok(e), Err(Missing::NotFinite)));
}

#[test]
fn m_k_098_jump_uses_both_limits() {
    // e = 1 до t = 0,55 и 0 после: точно 0,55. По одним узлам вышло бы 0,5 + h/2.
    let t = [0.0, 0.5, 0.55, 0.55, 0.6, 1.0];
    let e = [1.0, 1.0, 1.0, 0.0, 0.0, 0.0];
    near(integrals_of_record(&t, &e).unwrap().i1, 0.55, 1e-16);
    let of = |t: &[f64], e: &[f64]| integrals_of_record(t, e).unwrap().i1;
    assert_eq!(of(&[0.0], &[1.0]), Err(Missing::TooFewPoints));
    assert_eq!(of(&[], &[]), Err(Missing::TooFewPoints));
    assert_eq!(of(&[1.0, 1.0], &[1.0, 1.0]), Err(Missing::TimeNotIncreasing));
    assert_eq!(of(&[0.0, 2.0, 1.0], &[1.0; 3]), Err(Missing::TimeNotIncreasing));
    assert_eq!(of(&[0.0, 1.0], &[1.0, f64::NAN]), Err(Missing::NotFinite));
    assert_eq!(of(&[0.0, f64::INFINITY], &[1.0, 1.0]), Err(Missing::NotFinite));
    assert_eq!(integrals_of_record(&t, &e[1..]), Err(Error::LengthMismatch));
}

#[test]
fn m_k_099_second_order_formula() {
    for (zeta, sigma) in [
        (0.2, 52.662059933030),
        (0.3, 37.232610492659),
        (0.5, 16.303353482158),
        (0.5_f64.sqrt(), 4.321391826377),
    ] {
        let formula = 100.0 * exp(-core::f64::consts::PI * zeta / (1.0 - zeta * zeta).sqrt());
        near(Ok(formula), sigma, 2e-11);
        near(Step::second(zeta, 1.0).exact(60.0, Band::FIVE).overshoot, sigma, 2e-11);
    }
}

// ------------------------------------------------------------ корни

fn points(z: &[(f64, f64)]) -> Vec<RootPoint> {
    z.iter().map(|&(re, im)| RootPoint::simple(re, im, 1e-15)).collect()
}

#[test]
fn m_k_110_stability_and_eta() {
    let q = root_quality(&points(&[(-1., 0.), (-3., 0.), (-0.5, 2.), (-0.5, -2.)])).unwrap();
    assert_eq!((q.stability, q.eta.unwrap().value), (Ok(Stability::Stable), 0.5));
    assert_eq!(q.counts, Counts { left: 4, axis: 0, right: 0 });
    let q = root_quality(&points(&[(0.3, 1.), (0.3, -1.), (-2., 0.5)])).unwrap();
    assert_eq!((q.stability, q.eta.unwrap().value), (Ok(Stability::Unstable(2)), -0.3));
    let q = root_quality(&points(&[(0.0, 1.), (0.0, -1.), (-2., 0.0)])).unwrap();
    assert_eq!(q.stability, Ok(Stability::Boundary));
    // на границе η — ровно 0 без знака, а не шум Re
    assert_eq!(q.eta.unwrap().value.to_bits(), 0);
    for re in [1e-17, -3e-18] {
        let eta = root_quality(&points(&[(re, 2.), (re, -2.), (-1., 0.0)])).unwrap().eta.unwrap();
        assert_eq!((eta.value.to_bits(), eta.error), (0, 1e-15 + re.abs()));
    }
    // правый корень есть: η — его, хотя на оси тоже стоит пара
    let eta = root_quality(&points(&[(0.3, 0.), (0.0, 1.), (0.0, -1.)])).unwrap().eta.unwrap();
    assert_eq!(eta.value, -0.3);
    let cubic: Vec<_> = roots_of(&[1.0, 3.0, 3.0, 5.0]).iter().map(|z| (z.re, z.im)).collect();
    near(root_quality(&points(&cubic)).unwrap().eta.map(|x| x.value), 0.206299474016, 1e-12);
    let k = 0.920576734708;
    let uc06: Vec<_> = roots_of(&[0.2701, 1.1, 1.0, k]).iter().map(|z| (z.re, z.im)).collect();
    let q = root_quality(&points(&uc06)).unwrap();
    near(q.eta.map(|x| x.value), 0.407708104401, 1e-11);
    near(q.mu.map(|x| x.value), 2.301097073728, 1e-11);
    near(q.psi.map(|x| x.value), 0.934814437800, 1e-11);
}

#[test]
fn m_k_110_radius_multiplicity_and_mark() {
    let root = |re, im, radius, multiplicity, doubtful| RootPoint {
        z: Complex::new(re, im),
        radius,
        multiplicity,
        doubtful,
    };
    // Круг накрывает ось: класс «на оси», а не «слева».
    let q =
        root_quality(&[root(-0.5e-3, 1.0, 1e-3, 2, true), root(-5.0, 0.0, 0.0, 3, false)]).unwrap();
    assert_eq!(q.counts, Counts { left: 3, axis: 2, right: 0 });
    assert_eq!(q.stability, Ok(Stability::Boundary));
    let eta = q.eta.unwrap();
    // на границе η = 0, а погрешность — от неё
    assert_eq!((eta.value, eta.doubtful), (0.0, true));
    assert!((eta.error - 1.5e-3).abs() < 1e-18);
    // |re| = r — ещё на оси
    assert_eq!(root(-1e-3, 1.0, 1e-3, 1, false).side(), RootSide::Axis);
    assert_eq!(root(1e-3, 1.0, 1e-3, 1, false).side(), RootSide::Axis);
    assert_eq!(root(1.1e-3, 1.0, 1e-3, 1, false).side(), RootSide::Right);
    // Корень с меткой колеблется слабее: μ не выше 3,29, а у первого — не ниже
    // 3,17. Наибольшим может быть любой.
    let q =
        root_quality(&[root(-0.5, 2.0, 0.1, 1, false), root(-1.0, 3.2, 0.02, 1, true)]).unwrap();
    assert!(q.mu.unwrap().doubtful);
    let q =
        root_quality(&[root(-0.5, 2.0, 0.1, 1, false), root(-1.0, 3.0, 0.02, 1, true)]).unwrap();
    assert!(!q.mu.unwrap().doubtful);
    // метка у корня, который на η не влияет
    let q =
        root_quality(&[root(-1.0, 0.0, 0.01, 1, false), root(-5.0, 1.0, 0.5, 1, true)]).unwrap();
    assert!(!q.eta.unwrap().doubtful && q.mu.unwrap().doubtful);
    // верхняя граница корня с меткой — между границами самого правого
    let q = root_quality(&[root(-1.0, 0.0, 0.3, 1, false), root(-1.1, 1.0, 0.2, 1, true)]).unwrap();
    assert!(q.eta.unwrap().doubtful);
    // а здесь круги перекрываются, и он может оказаться правее
    let q =
        root_quality(&[root(-1.0, 0.0, 0.01, 1, false), root(-1.2, 1.0, 0.5, 1, true)]).unwrap();
    let eta = q.eta.unwrap();
    assert!(eta.doubtful && (eta.error - 0.3).abs() < 1e-15);
}

#[test]
fn m_k_111_oscillation_index() {
    let mu = |z: &[(f64, f64)]| root_quality(&points(z)).unwrap().mu.map(|x| x.value);
    assert_eq!(mu(&[(-1., 0.), (-3., 0.), (-0.5, 2.), (-0.5, -2.)]), Ok(4.0));
    assert_eq!(mu(&[(0.3, 1.), (0.3, -1.), (-2., 0.5)]), Ok(0.25));
    assert_eq!(mu(&[(-1., 0.), (-2., 0.)]), Ok(0.0));
    assert_eq!(mu(&[(0.3, 1.), (0.3, -1.)]), Err(Missing::NoLeftRoots));
    assert_eq!(mu(&[(0.0, 1.), (0.0, -1.)]), Err(Missing::NoLeftRoots));
    assert_eq!(mu(&[]), Err(Missing::NoRoots));
    let cubic: Vec<_> = roots_of(&[1.0, 3.0, 3.0, 5.0]).iter().map(|z| (z.re, z.im)).collect();
    near(mu(&cubic), 6.663757353510, 1e-11);
    let k = 0.2 * (1.5571 * 2.27 / 0.316017 - 1.0);
    let uc05 = roots_of(&[0.316017, 1.5571, 2.27, 1.0 + k]);
    near(mu(&uc05.iter().map(|z| (z.re, z.im)).collect::<Vec<_>>()), 2.401430944, 1e-9);
    // погрешность: 2/0,5 при r = 0,1 лежит между 1,9/0,6 и 2,1/0,4
    let q = root_quality(&[RootPoint::simple(-0.5, 2.0, 0.1)]).unwrap();
    assert!((q.mu.unwrap().error - 1.25).abs() < 1e-14);
    // у отделённого вещественного корня её нет, у группы — есть
    let real = RootPoint::simple(-1.0, 0.0, 0.1);
    let group = RootPoint { multiplicity: 2, ..real };
    let error = |r| root_quality(&[r]).unwrap().mu.unwrap().error;
    assert_eq!(error(real), 0.0);
    assert!((error(group) - 0.1 / 0.9).abs() < 1e-15);
    assert!((error(RootPoint { doubtful: true, ..real }) - 0.1 / 0.9).abs() < 1e-15);
}

#[test]
fn m_k_112_damping() {
    for (mu, psi) in [
        (4.0, 0.792120423649),
        (6.663757353510, 0.610499165078),
        (2.340359508027, 0.931758982027),
        (1.0, 0.998132557268),
        (2.301097073728, 0.934814437800),
        (1e-4, 1.0),
        (0.0, 1.0),
    ] {
        near(Ok(damping(mu)), psi, 1e-12);
    }
    // μ → ∞: ψ ≈ 2π/μ без потери разрядов
    near(Ok(damping(1e12)), 6.283185307159847e-12, 1e-26);
    let psi = |re, im, r| root_quality(&[RootPoint::simple(re, im, r)]).unwrap().psi;
    assert_eq!(psi(-1.0, 0.0, 0.0), Err(Missing::NoOscillation));
    assert_eq!(psi(1.0, 1.0, 0.0), Err(Missing::NoLeftRoots));
    let x = psi(-0.5, 2.0, 0.1).unwrap();
    // μ от 2,75 до 5,25; ψ(2,75) − ψ(4) < ψ(4) − ψ(5,25)
    assert!(
        (x.error - (damping(2.75) - damping(4.0)).max(damping(4.0) - damping(5.25))).abs() < 1e-15
    );
    // погрешность μ равна самой μ: 1/2 при r = 1/2
    let x = psi(-2.0, 1.0, 0.5).unwrap();
    assert_eq!(
        (x.value, x.error),
        (damping(0.5), (1.0 - damping(0.5)).max(damping(0.5) - damping(1.0)))
    );
    // μ неотличима от нуля: ψ — от своего значения до единицы
    let x = root_quality(&[RootPoint { multiplicity: 2, ..RootPoint::simple(-1.0, 1.0, 0.9) }]);
    let x = x.unwrap().psi.unwrap();
    let error = (1.0 - x.value).max(x.value - damping(1.0 + 18.0));
    assert!((x.error - error).abs() < 1e-14);
}

#[test]
fn bad_root_records_are_refused() {
    let good = RootPoint::simple(-1.0, 0.0, 0.1);
    for (bad, e) in [
        (RootPoint { multiplicity: 0, ..good }, Error::OutOfDomain),
        (RootPoint { radius: -0.1, ..good }, Error::OutOfDomain),
        (RootPoint { radius: f64::NAN, ..good }, Error::NotFinite),
        (RootPoint::simple(f64::NAN, 0.0, 0.0), Error::NotFinite),
        (RootPoint::simple(0.0, f64::INFINITY, 0.0), Error::NotFinite),
    ] {
        assert_eq!(root_quality(&[good, bad]), Err(e));
        let nodes = [LocusNode { value: 0.0, roots: vec![bad] }];
        assert_eq!(compat::critical(&nodes), Err(e));
        assert_eq!(critical(&nodes, |_| Err::<NodePoly, _>(Error::Delay), &()), Err(e));
    }
}

// ------------------------------------------------------------ Kкр

/// Семейство многочленов по параметру.
type Family = fn(f64) -> Vec<f64>;

fn nodes_of(family: Family, values: &[f64]) -> Vec<LocusNode> {
    let node = |&value: &f64| {
        let c = family(value);
        let c = &c[c.iter().position(|x| *x != 0.0).unwrap()..];
        let root = |z: Complex| {
            let im = if z.im.abs() < 1e-9 { 0.0 } else { z.im };
            RootPoint::simple(z.re, im, 1e-13 * (1.0 + z.abs()))
        };
        LocusNode { value, roots: roots_of(c).into_iter().map(root).collect() }
    };
    values.iter().map(node).collect()
}

fn system(family: Family) -> impl Fn(f64) -> Result<NodePoly, Error> {
    move |x| Ok(NodePoly::Poly((&Poly::new(family(x))?).into()))
}

fn steps(from: i32, to: i32) -> Vec<f64> {
    (from..=to).map(f64::from).collect()
}

fn refined(family: Family, values: &[f64]) -> Critical {
    critical(&nodes_of(family, values), system(family), &()).unwrap()
}

fn uc05(k: f64) -> Vec<f64> {
    vec![0.316017, 1.5571, 2.27, 1.0 + k]
}

const fn count(right: usize, axis: usize) -> RootCount {
    RootCount { right, axis }
}

#[test]
fn m_k_021_assignment_is_optimal() {
    /// Наименьшая сумма перебором.
    fn best(rows: usize, columns: usize, cost: &dyn Fn(usize, usize) -> f64) -> f64 {
        fn go(i: usize, rows: usize, used: &mut [bool], cost: &dyn Fn(usize, usize) -> f64) -> f64 {
            if i == rows {
                return 0.0;
            }
            let mut least = f64::INFINITY;
            for j in 0..used.len() {
                if !used[j] {
                    used[j] = true;
                    least = least.min(cost(i, j) + go(i + 1, rows, used, cost));
                    used[j] = false;
                }
            }
            least
        }
        go(0, rows, &mut vec![false; columns], cost)
    }
    let mut seed = 1_u64;
    for round in 0..3000_usize {
        let (rows, columns) = (1 + round % 5, 1 + round % 5 + round % 3);
        let table: Vec<f64> = (0..rows * columns)
            .map(|_| {
                seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                // мелкие целые: много равных стоимостей и столкновений
                (seed >> 60) as f64
            })
            .collect();
        let cost = |i: usize, j: usize| table[i * columns + j];
        let map = critical::assign(rows, columns, cost);
        let mut taken = map.clone();
        taken.sort_unstable();
        taken.dedup();
        assert_eq!((map.len(), taken.len()), (rows, rows));
        let sum: f64 = map.iter().enumerate().map(|(i, &j)| cost(i, j)).sum();
        assert_eq!(sum, best(rows, columns, &cost), "{table:?}");
    }
}

#[test]
fn m_k_021_branches_follow_the_nearest_roots() {
    // Масштаб любой: квадраты расстояний не переполняются и не исчезают.
    for scale in [1.0, 1e200, 1e-200] {
        let set = |z: &[(f64, f64)]| -> Vec<RootPoint> {
            z.iter().map(|z| RootPoint::simple(z.0 * scale, z.1 * scale, 0.0)).collect()
        };
        // ближайший к −1 и к −1,3 — один и тот же −1,2
        let a = set(&[(-1.0, 0.0), (-1.3, 0.0), (0.5, 3.0), (0.5, -3.0)]);
        let b = set(&[(0.6, -3.1), (-1.2, 0.0), (-0.7, 0.0), (0.6, 3.1)]);
        let want = [(0, 2), (1, 1), (2, 3), (3, 0)].map(|(i, j)| (a[i], b[j]));
        assert_eq!(follow(&a, &b), want);
        // порядок меняется: пары — у меньшего набора
        assert_eq!(follow(&a[..2], &b), want[..2]);
        let mut back = follow(&b, &a[..2]);
        back.sort_by(|x, y| y.1.z.re.total_cmp(&x.1.z.re));
        assert_eq!(back, [(b[2], a[0]), (b[1], a[1])]);
    }
    let zero = [RootPoint { multiplicity: 2, ..RootPoint::simple(0.0, 0.0, 0.0) }];
    assert_eq!(follow(&zero, &zero).len(), 2);
}

#[test]
fn m_k_114_only_conjugate_pairs_are_joined() {
    let event = |value, omega, direction, nodes| Crossing {
        value,
        omega,
        direction,
        before: count(0, 0),
        after: count(0, 0),
        nodes,
    };
    let base = event(100.0, 2.0, Direction::Right, (3, 4));
    let joined = |other: Crossing| {
        let mut all = vec![base, other];
        compat::pair(&mut all);
        all.len() == 1
    };
    assert!(joined(base) && joined(event(100.0 + 5e-8, 2.0, Direction::Right, (3, 4))));
    for other in [
        event(100.0 + 2e-7, 2.0, Direction::Right, (3, 4)),
        event(100.0, 2.1, Direction::Right, (3, 4)),
        event(100.0, 2.0, Direction::Left, (3, 4)),
        event(100.0, 2.0, Direction::Right, (3, 5)),
    ] {
        assert!(!joined(other), "{other:?}");
    }
    // две совпавшие пары — два события; у вещественных корней пар нет
    let mut four = vec![base; 4];
    compat::pair(&mut four);
    assert_eq!(four.len(), 2);
    let mut zeros = vec![event(1.0, 0.0, Direction::Right, (0, 1)); 2];
    compat::pair(&mut zeros);
    assert_eq!(zeros.len(), 2);
}

/// Две пары, |z| = 1 и 2: первая уходит вправо при 2,3, вторая влево при 2,7.
fn opposite_pairs(a: f64) -> Vec<f64> {
    let (s1, s2) = (0.05 * (a - 2.3), -0.05 * (a - 2.7));
    let mut c = vec![1.0, 1.5];
    for (s, w) in [(s1, 1.0), (s2, 2.0)] {
        let mut next = vec![0.0; c.len() + 2];
        for (j, x) in c.iter().enumerate() {
            next[j] += x;
            next[j + 1] -= 2.0 * s * x;
            next[j + 2] += w * w * x;
        }
        c = next;
    }
    c
}

#[test]
fn m_k_114_opposite_crossings_inside_one_step() {
    // На концах шага [2; 3] правых корней поровну: по два.
    for values in [steps(0, 5), vec![2.0, 3.0]] {
        let q = refined(opposite_pairs, &values);
        let [a, b] = q.events[..] else { panic!("{q:?}") };
        assert!((a.value - 2.3).abs() < 1e-13 && (b.value - 2.7).abs() < 1e-13, "{q:?}");
        assert!((a.omega - 1.0).abs() < 1e-13 && (b.omega - 2.0).abs() < 1e-13);
        assert_eq!((a.before, a.after, b.after), (count(2, 0), count(4, 0), count(2, 0)));
        assert!(q.unresolved.is_empty());
    }
}

#[test]
fn m_k_113_repeated_nodes() {
    // шаг сетки меньше ULP: соседние узлы совпали
    let values = [1.0, 1.0, 5.0, 12.0, 12.0];
    let (a, b) = (refined(uc05, &values), refined(uc05, &[1.0, 5.0, 12.0]));
    assert_eq!(a.first().unwrap().value, b.first().unwrap().value);
    assert_eq!((a.events.len(), a.unresolved.len()), (1, 0));
    let nodes = |v: &[f64]| compat::critical(&nodes_of(uc05, v)).unwrap();
    let (a, b) = (nodes(&values), nodes(&[1.0, 5.0, 12.0]));
    assert_eq!(a.first().unwrap().value, b.first().unwrap().value);
    assert_eq!((a.events.len(), a.unresolved.len()), (1, 0));
}

#[test]
fn m_k_113_uc05() {
    let q = compat::critical(&nodes_of(uc05, &steps(1, 12))).unwrap();
    let c = q.first().unwrap();
    assert!((c.value - 10.189582440688).abs() < 1e-11, "{}", c.value);
    assert!((c.omega - 2.680115430022).abs() < 1e-11, "{}", c.omega);
    assert_eq!((c.direction, c.nodes, q.events.len()), (Direction::Right, (9, 10), 1));
    assert_eq!((c.before, c.after), (count(0, 0), count(2, 0)));
    assert_eq!(c.boundary(), Some(Boundary::Destabilizes));

    let q = refined(uc05, &steps(1, 12));
    let c = q.first().unwrap();
    assert!((c.value - 10.184_895_116_401_966).abs() <= 2.0 * U * 10.2, "{}", c.value);
    assert!((c.omega - 2.680141389571).abs() < 1e-12, "{}", c.omega);
    assert_eq!((c.before, c.after, c.nodes), (count(0, 0), count(2, 0), (9, 10)));
    assert_eq!((c.boundary(), q.events.len()), (Some(Boundary::Destabilizes), 1));
    assert!(q.unresolved.is_empty());
    // другая сетка — те же биты
    let other = refined(uc05, &[0.0, 7.0, 10.0, 13.5]);
    assert!((other.first().unwrap().value - c.value).abs() <= 2.0 * U * 10.2);
}

/// Кубика с A = 1 − A при старшем: система возвращается к устойчивости.
fn stabilizing(a: f64) -> Vec<f64> {
    // p³ + Ap² + 2p + 4: устойчива при A > 2
    vec![1.0, a, 2.0, 4.0]
}

#[test]
fn m_k_113_stabilizing_direction() {
    for q in [
        refined(stabilizing, &steps(0, 4)),
        compat::critical(&nodes_of(stabilizing, &steps(0, 4))).unwrap(),
    ] {
        let c = q.first().unwrap();
        assert!((c.value - 2.0).abs() < 0.05);
        assert_eq!((c.direction, c.boundary()), (Direction::Left, Some(Boundary::Stabilizes)));
        assert_eq!((c.before, c.after), (count(2, 0), count(0, 0)));
    }
    // граница ровно в узле 2: ω = √2
    let c = refined(stabilizing, &steps(0, 4)).first().unwrap();
    assert_eq!(c.value, 2.0);
    assert!((c.omega - 2.0_f64.sqrt()).abs() < 1e-15);
}

/// W = −1/((p − 2)(p − 1)), параметр — усиление.
fn right_branch(a: f64) -> Vec<f64> {
    vec![1.0, -3.0, 2.0 - a]
}

#[test]
fn m_k_113_branch_event_is_not_a_boundary() {
    for values in [steps(1, 3), vec![1.0, 3.5]] {
        for q in [
            refined(right_branch, &values),
            compat::critical(&nodes_of(right_branch, &values)).unwrap(),
        ] {
            let c = q.first().unwrap();
            assert!((c.value - 2.0).abs() < 0.6, "{}", c.value);
            assert_eq!((c.omega, c.direction), (0.0, Direction::Left));
            assert_eq!((c.before.right, c.after.right), (2, 1));
            assert_eq!((c.boundary(), q.events.len()), (None, 1));
        }
        assert_eq!(refined(right_branch, &values).first().unwrap().value, 2.0);
    }
}

fn cube(a: f64) -> Vec<f64> {
    vec![1.0, 3.0, 3.0, 1.0 + a]
}

#[test]
fn m_k_114_crossing_exactly_in_a_node() {
    let q = refined(cube, &steps(1, 12));
    let c = q.first().unwrap();
    assert_eq!((q.events.len(), c.value, c.nodes), (1, 8.0, (6, 8)));
    assert!((c.omega - 3.0_f64.sqrt()).abs() < 1e-15);
    assert_eq!((c.before, c.after), (count(0, 0), count(2, 0)));
    let q = compat::critical(&nodes_of(cube, &steps(1, 12))).unwrap();
    let c = q.first().unwrap();
    assert_eq!((q.events.len(), c.value, c.direction), (1, 8.0, Direction::Right));
    assert!((c.omega - 3.0_f64.sqrt()).abs() < 1e-12);
}

#[test]
fn m_k_114_no_crossing_and_empty_grids() {
    fn stable(a: f64) -> Vec<f64> {
        vec![1.0, 3.0, 2.0 + a]
    }
    for values in [steps(0, 9), vec![1.0], vec![]] {
        for q in [refined(stable, &values), compat::critical(&nodes_of(stable, &values)).unwrap()] {
            assert_eq!((q.first(), &q), (Err(Missing::NoCrossing), &Critical::default()));
        }
    }
    let unordered = nodes_of(stable, &[1.0, 0.0]);
    assert_eq!(compat::critical(&unordered), Err(Error::OutOfDomain));
    let infinite = [LocusNode { value: f64::INFINITY, roots: vec![] }];
    assert_eq!(compat::critical(&infinite), Err(Error::NotFinite));
}

/// Пара ±jω с ω² = 4 и действительной частью −(A − 2)(A − 5)/10·знак.
fn window(a: f64) -> Vec<f64> {
    let s = -(a - 2.0) * (a - 5.0) / 10.0;
    // (p² − 2sp + 4)(p + 3): неустойчива на (2; 5)
    vec![1.0, 3.0 - 2.0 * s, 4.0 - 6.0 * s, 12.0]
}

#[test]
fn m_k_114_several_crossings() {
    for q in [
        refined(window, &steps(0, 7)),
        compat::critical(&nodes_of(window, &steps(0, 7))).unwrap(),
        refined(window, &[0.0, 1.5, 3.3, 6.1]),
    ] {
        let [a, b] = q.events[..] else { panic!("{q:?}") };
        assert!((a.value - 2.0).abs() < 0.3 && (b.value - 5.0).abs() < 0.4, "{q:?}");
        assert_eq!((a.direction, b.direction), (Direction::Right, Direction::Left));
        assert_eq!((a.after, b.before), (count(2, 0), count(2, 0)));
        assert_eq!(a.boundary(), Some(Boundary::Destabilizes));
        assert_eq!(b.boundary(), Some(Boundary::Stabilizes));
        assert!((a.omega - 2.0).abs() < 0.1 && (b.omega - 2.0).abs() < 0.1);
    }
    let q = refined(window, &[0.0, 1.5, 3.3, 6.1]);
    assert!((q.events[0].value - 2.0).abs() < 1e-15 && (q.events[1].value - 5.0).abs() < 1e-15);
    assert!(q.events.iter().all(|e| (e.omega - 2.0).abs() < 1e-14));
}

#[test]
fn m_k_113_rounding_noise_is_one_crossing() {
    // (p² − 2s₁p + 1)(p² − 2s₂p + 4)(p + 1,5). У A = 0,6948 на расстоянии десятков
    // ULP точный счёт по округлённым коэффициентам — то 0, то 2.
    fn noisy(a: f64) -> Vec<f64> {
        let mut c = vec![1.0, 1.5];
        for (at, k, w) in [
            (5.754100936818389, 0.038593456642972555, 1.0),
            (0.6947625354042927, 0.030891825992445825, 2.0),
        ] {
            let mut next = vec![0.0; c.len() + 2];
            for (j, x) in c.iter().enumerate() {
                next[j] += x;
                next[j + 1] -= 2.0 * k * (a - at) * x;
                next[j + 2] += w * w * x;
            }
            c = next;
        }
        c
    }
    for nodes in 4..12 {
        let grid: Vec<f64> = (0..=nodes).map(|n| 10.0 * f64::from(n) / f64::from(nodes)).collect();
        let q = refined(noisy, &grid);
        let [a, b] = q.events[..] else { panic!("{q:?}") };
        assert!((a.value - 0.6947625354042927).abs() < 1e-14, "{a:?}");
        assert!((b.value - 5.754100936818389).abs() < 1e-13, "{b:?}");
        assert_eq!((a.direction, a.before, a.after), (Direction::Right, count(0, 0), count(2, 0)));
        assert_eq!((b.direction, b.before, b.after), (Direction::Right, count(2, 0), count(4, 0)));
        assert!(q.unresolved.is_empty());
    }
}

#[test]
fn m_k_113_noise_width() {
    // 2p² − 4k(A − 3)p + 18: корни ±3j, скорость Re — k. B_M = 2·9 + 18 = 36,
    // |D_p| = 12, n = 2: ширина 8·3·u·36/12/k = 72u/k.
    let poly =
        |a: f64, k: f64| Bounded::from(&Poly::new(vec![2.0, -4.0 * k * (a - 3.0), 18.0]).unwrap());
    for k in [0.25, -2.0] {
        let around = (poly(2.5, k), poly(3.5, k));
        let width = critical::noise_width(&poly(3.0, k), (&around.0, &around.1), 0.5, 3.0);
        assert!((width - 72.0 * U / k.abs()).abs() < 1e-6 * width, "{width}");
    }
}

#[test]
fn m_k_113_flushed_constant_is_one_crossing() {
    // D = p + (A + 2) с мажорантой 4: |A + 2| ≤ 4·2⁻⁴⁹ — ноль по М-B-003, и на
    // этом отрезке корень стоит на оси. Пересечение всё равно одно.
    let bounded = |a: f64| {
        let d = Poly::new(vec![Dd::ONE, Dd::from_sum(a, 2.0)]).unwrap();
        Ok::<_, Error>(NodePoly::Poly(Bounded::new(d, Poly::new(vec![1.0, 4.0]).unwrap())?))
    };
    let node =
        |value: f64| LocusNode { value, roots: vec![RootPoint::simple(-2.0 - value, 0.0, 1e-13)] };
    let q = critical(&[-3.0, -1.7].map(node), bounded, &()).unwrap();
    let [e] = q.events[..] else { panic!("{q:?}") };
    assert_eq!((e.omega, e.direction), (0.0, Direction::Left));
    assert!((e.value + 2.0).abs() < 1e-15, "{e:?}");
    assert_eq!((e.before, e.after), (count(1, 0), count(0, 0)));
}

#[test]
fn m_k_113_any_time_scale() {
    // UC-05 с временем в микросекундах и в сутках: Kкр прежний, ω — в масштабе.
    for scale in [1e-6, 1e5] {
        let family = |k: f64| {
            let c = uc05(k);
            vec![c[0], c[1] * scale, c[2] * scale * scale, c[3] * scale * scale * scale]
        };
        let nodes: Vec<LocusNode> = nodes_of(uc05, &steps(8, 12))
            .into_iter()
            .map(|n| {
                let root = |r: &RootPoint| {
                    RootPoint::simple(r.z.re * scale, r.z.im * scale, r.radius * scale)
                };
                LocusNode { value: n.value, roots: n.roots.iter().map(root).collect() }
            })
            .collect();
        let system = |k: f64| Ok::<_, Error>(NodePoly::Poly((&Poly::new(family(k))?).into()));
        let q = critical(&nodes, system, &()).unwrap();
        let [e] = q.events[..] else { panic!("{q:?}") };
        assert!((e.value - 10.184_895_116_401_966).abs() < 1e-13, "{e:?}");
        assert!((e.omega / scale - 2.680141389571).abs() < 1e-12, "{e:?}");
        assert!(q.unresolved.is_empty());
    }
}

#[test]
fn m_k_113_close_crossings_stay_apart() {
    // Два перехода вправо на расстоянии 10⁻⁸ — в 10⁵ раз шире шумовой полосы.
    fn close(a: f64) -> Vec<f64> {
        let mut c = vec![1.0, 1.5];
        for (at, w) in [(2.3, 1.0), (2.3 + 1e-8, 2.0)] {
            let mut next = vec![0.0; c.len() + 2];
            for (j, x) in c.iter().enumerate() {
                next[j] += x;
                next[j + 1] -= 0.1 * (a - at) * x;
                next[j + 2] += w * w * x;
            }
            c = next;
        }
        c
    }
    let q = refined(close, &steps(0, 5));
    let [a, b] = q.events[..] else { panic!("{q:?}") };
    assert!((a.value - 2.3).abs() < 1e-12 && (b.value - a.value - 1e-8).abs() < 1e-12, "{q:?}");
    assert_eq!((a.after, b.after), (count(2, 0), count(4, 0)));
    assert!((a.omega - 1.0).abs() < 1e-7 && (b.omega - 2.0).abs() < 1e-7, "{q:?}");
}

#[test]
fn m_k_114_near_miss_is_told_from_a_touch() {
    // Re = −(0,002 + 0,1·(A − 2,5)²): ветвь повернула у самой оси. По узлам
    // пересечение возможно, но вершина уточнена, и до оси она не дошла.
    fn miss(a: f64) -> Vec<f64> {
        let s = -(0.002 + 0.1 * (a - 2.5) * (a - 2.5));
        vec![1.0, 3.0 - 2.0 * s, 4.0 - 6.0 * s, 12.0]
    }
    let q = refined(miss, &steps(0, 5));
    assert_eq!((q.first(), q.unresolved.len()), (Err(Missing::NoCrossing), 0));
    assert!(q.events.is_empty());
}

#[test]
fn m_k_114_turning_branch() {
    // Re = ∓(c + 0,1·(A − v)²): расстояние до оси — парабола с вершиной v
    let turn = |x: [f64; 3], v: f64, c: f64, side: f64| {
        let node = |value: f64| {
            let re = side * (c + 0.1 * (value - v) * (value - v));
            LocusNode { value, roots: vec![RootPoint::simple(re, 1.0, 1e-9)] }
        };
        let nodes = x.map(node);
        let link = |i: usize| (nodes[i].roots[0], nodes[i + 1].roots[0]);
        critical::turning(&nodes, &link(0), &link(1))
    };
    let close = |x: Option<f64>, v: f64| x.is_some_and(|x| (x - v).abs() < 1e-12);
    for side in [-1.0, 1.0] {
        // за осью; ближе десятой доли узла; дальше неё
        assert!(close(turn([1.0, 2.0, 4.0], 2.5, -0.01, side), 2.5));
        assert!(close(turn([1.0, 3.0, 4.0], 2.5, -0.01, side), 2.5));
        assert!(close(turn([1.0, 2.0, 4.0], 2.5, 0.0027, side), 2.5));
        assert_eq!(turn([1.0, 2.0, 4.0], 2.5, 0.0029, side), None);
        // узел не ближе к оси, чем соседи
        assert_eq!(turn([1.0, 2.0, 4.0], 4.5, -0.01, side), None);
        assert_eq!(turn([2.0, 3.0, 4.0], 1.0, 0.01, side), None);
        // два ближних узла равны: поворот приписан первому из них
        assert_eq!(turn([2.0, 3.0, 4.0], 2.5, -0.01, side), None);
        assert!(close(turn([1.0, 2.0, 3.0], 2.5, -0.01, side), 2.5));
        // узлы совпали
        assert_eq!(turn([2.0, 2.0, 4.0], 2.5, -0.01, side), None);
        assert_eq!(turn([1.0, 2.0, 2.0], 2.5, -0.01, side), None);
    }
    // корень на оси или на другой стороне — это событие, а не поворот
    let root = |re| RootPoint::simple(re, 1.0, 1e-9);
    let nodes = [0.0, 1.0, 2.0].map(|value| LocusNode { value, roots: vec![] });
    let of = |a, b, c| critical::turning(&nodes, &(root(a), root(b)), &(root(b), root(c)));
    assert!(of(-0.9, -0.1, -0.1).is_some());
    for (a, b, c) in [(-0.9, 0.1, -0.1), (-0.9, -0.1, 0.1), (0.0, 0.0, 0.0), (0.9, -0.1, -0.1)] {
        assert_eq!(of(a, b, c), None);
    }
}

#[test]
fn m_k_114_pair_of_crossings_inside_one_step() {
    // Узлы 1, 6: в них система устойчива, между ними — нет.
    let values = [0.0, 1.0, 6.0, 7.0];
    let q = refined(window, &values);
    assert_eq!(q.events.len(), 2, "{q:?}");
    assert!((q.events[0].value - 2.0).abs() < 1e-15 && (q.events[1].value - 5.0).abs() < 1e-15);
    // по узлам виден только поворот ветви: ответ «не определено», а не «нет»
    let q = compat::critical(&nodes_of(window, &values)).unwrap();
    assert_eq!((q.events.len(), q.first()), (0, Err(Missing::Unresolved)));
    assert_eq!(q.unresolved, [(1, 2)]);
}

/// Касание: Re = −(A − 3)²/10, ω = 2.
fn touch(a: f64) -> Vec<f64> {
    let s = -(a - 3.0) * (a - 3.0) / 10.0;
    vec![1.0, 3.0 - 2.0 * s, 4.0 - 6.0 * s, 12.0]
}

#[test]
fn m_k_114_touch_is_not_critical() {
    for q in
        [refined(touch, &steps(0, 6)), compat::critical(&nodes_of(touch, &steps(0, 6))).unwrap()]
    {
        let [e] = q.events[..] else { panic!("{q:?}") };
        assert_eq!((e.value, e.direction, e.boundary()), (3.0, Direction::Touch, None));
        assert!((e.omega - 2.0).abs() < 1e-7, "{e:?}");
        assert_eq!((e.before, e.after), (count(0, 0), count(0, 0)));
        assert_eq!(q.first(), Err(Missing::NoCrossing));
    }
    // касание между узлами: не найдено, но и не объявлено, что его нет
    let values = [0.0, 2.5, 5.0, 7.5];
    let q = compat::critical(&nodes_of(touch, &values)).unwrap();
    assert_eq!((q.first(), q.unresolved), (Err(Missing::Unresolved), vec![(1, 2)]));
    // вершина левее ближнего узла — шаг перед ним
    let q = compat::critical(&nodes_of(touch, &[0.0, 1.6, 3.4, 5.0])).unwrap();
    assert_eq!(q.unresolved, [(1, 2)]);
}

/// Общий множитель p есть при всех A: корень в нуле стоит на оси всегда.
fn standing(a: f64) -> Vec<f64> {
    let mut c = cube(a);
    c.push(0.0);
    c
}

#[test]
fn m_k_114_standing_zero_root() {
    let q = refined(standing, &[1.0, 5.0, 10.0]);
    let [e] = q.events[..] else { panic!("{q:?}") };
    assert!((e.value - 8.0).abs() < 1e-14 && (e.omega - 3.0_f64.sqrt()).abs() < 1e-14);
    assert_eq!((e.before, e.after), (count(0, 1), count(2, 1)));
    // система и до события не была асимптотически устойчива
    assert_eq!((e.direction, e.boundary()), (Direction::Right, None));
    let q = compat::critical(&nodes_of(standing, &[1.0, 5.0, 10.0])).unwrap();
    assert_eq!((q.events.len(), q.events[0].before), (1, count(0, 1)));
}

#[test]
fn m_k_114_undamped_pair_makes_no_false_events() {
    // (p² + 9)·((p + 1)³ + A): пара ±3j стоит на оси при всех A
    fn undamped(a: f64) -> Vec<f64> {
        let c = cube(a);
        vec![c[0], c[1], c[2] + 9.0 * c[0], c[3] + 9.0 * c[1], 9.0 * c[2], 9.0 * c[3]]
    }
    let grid = [1.0, 5.0, 10.0];
    let q = compat::critical(&nodes_of(undamped, &grid)).unwrap();
    let [e] = q.events[..] else { panic!("{q:?}") };
    assert!((e.value - 8.0).abs() < 0.3 && (e.omega - 3.0_f64.sqrt()).abs() < 0.05, "{e:?}");
    assert_eq!((e.before, e.after, e.boundary()), (count(0, 2), count(2, 2), None));
    // Точный счёт по округлённым коэффициентам видит у пары случайную сторону:
    // ложных событий быть не должно. Сгущать сетку тоже бесполезно.
    let q = refined(undamped, &grid);
    assert_eq!((q.events.len(), q.first()), (0, Err(Missing::UndampedPair)));
    assert_eq!((&q.undamped[..], q.unresolved.len()), (&[(0, 1), (1, 2)][..], 0));
    // p² + A: частота зависит от A, но пара стоит на оси при всех A > 0
    fn conservative(a: f64) -> Vec<f64> {
        vec![1.0, 0.0, a]
    }
    let q = refined(conservative, &grid);
    assert_eq!((q.events.len(), q.first()), (0, Err(Missing::UndampedPair)));
    let q = refined(conservative, &[-1.5, 1.0, 2.0]);
    let [e] = q.events[..] else { panic!("{q:?}") };
    assert_eq!((e.omega, e.direction), (0.0, Direction::OnAxis));
    // деление кончается на 2⁻¹⁰⁴ от шага
    assert!(e.value.abs() < 1e-30, "{e:?}");
    assert_eq!((e.before, e.after), (count(1, 0), count(0, 2)));
}

#[test]
fn m_k_114_root_on_the_axis_at_the_edge() {
    // p(p + 1)(p + 2) + A: при A = 0 корень в нуле, это не Kкр
    fn integrator(a: f64) -> Vec<f64> {
        vec![1.0, 3.0, 2.0, a]
    }
    for q in [
        refined(integrator, &steps(0, 8)),
        compat::critical(&nodes_of(integrator, &steps(0, 8))).unwrap(),
    ] {
        let [edge, c] = q.events[..] else { panic!("{q:?}") };
        assert_eq!((edge.value, edge.omega, edge.direction), (0.0, 0.0, Direction::OnAxis));
        assert_eq!((edge.before, edge.after), (count(0, 1), count(0, 0)));
        assert_eq!(q.first(), Ok(c));
        assert!((c.value - 6.0).abs() < 1e-9 && (c.omega - 2.0_f64.sqrt()).abs() < 1e-9);
    }
    // край справа
    for q in [
        refined(integrator, &steps(2, 6)),
        compat::critical(&nodes_of(integrator, &steps(2, 6))).unwrap(),
    ] {
        let [edge] = q.events[..] else { panic!("{q:?}") };
        assert_eq!((edge.value, edge.direction, edge.after), (6.0, Direction::OnAxis, count(0, 2)));
        assert_eq!(
            (edge.boundary(), q.first()),
            (Some(Boundary::Destabilizes), Err(Missing::BoundaryAtEdge))
        );
    }
}

#[test]
fn m_k_113_root_through_infinity() {
    // Старший коэффициент 1 − A: корень уходит в −∞ и возвращается из +∞.
    fn lead(a: f64) -> Vec<f64> {
        vec![1.0 - a, 3.0, 2.0]
    }
    let q = refined(lead, &[0.0, 0.7, 1.4, 2.0]);
    let [e] = escapes(&q)[..] else { panic!("{q:?}") };
    assert!((e.0 - 1.0).abs() < 1e-14, "{e:?}");
    // Уменьшать шаг незачем: корня на оси нет при любом
    assert_eq!((e.1, q.events.len(), q.unresolved.len()), ((1, 2), 0, 0));
    assert_eq!(q.first(), Err(Missing::NoCrossing));
    // До A = 1 оба корня слева, после — один справа
    let e = q.escapes[0];
    assert_eq!((e.before, e.after), (count(0, 0), count(1, 0)));
    assert_eq!(e.boundary(), Some(Boundary::Destabilizes));
}

/// Уходы корня через бесконечность: значение и узлы.
fn escapes(q: &Critical) -> Vec<(f64, (usize, usize))> {
    q.escapes.iter().map(|e| (e.value, e.nodes)).collect()
}

#[test]
fn m_k_113_degenerate_values() {
    // p + A(p + 2) + 1, вырождена при A = −1: так CONTROL отвечает MSG-011
    fn lead(a: f64) -> Vec<f64> {
        vec![1.0 + a, 2.0 * a + 1.0]
    }
    let family = |zero: bool| {
        move |x: f64| {
            if (x + 1.0).abs() > 1e-10 {
                system(lead)(x)
            } else if zero {
                Ok(NodePoly::Poly((&Poly::new(vec![0.0, 0.0])?).into()))
            } else {
                Ok(NodePoly::Degenerate(Degeneracy::Declared))
            }
        }
    };
    let nodes = nodes_of(lead, &[-3.0, -1.7, -0.8, -0.2, 0.4]);
    for zero in [false, true] {
        let q = critical(&nodes, family(zero), &()).unwrap();
        assert_eq!(q.unresolved, [(1, 2)]);
        // пересечение A = −0,5 от вырождения не страдает
        let [e] = q.events[..] else { panic!("{q:?}") };
        assert!((e.value + 0.5).abs() < 1e-15 && e.omega == 0.0);
        assert_eq!(e.boundary(), Some(Boundary::Stabilizes));
    }
    // вырожден сам узел: корней в нём нет
    let mut nodes = nodes_of(lead, &[-3.0, -1.7, -0.8]);
    nodes[1] = LocusNode { value: -1.0, roots: vec![] };
    let q = critical(&nodes, family(false), &()).unwrap();
    assert_eq!((q.unresolved, q.events.len()), (vec![(0, 1), (1, 2)], 0));
}

#[test]
fn m_k_113_order_grows_after_the_first_node() {
    // Постоянная времени A: при A = 0 порядок на единицу ниже.
    fn lag(a: f64) -> Vec<f64> {
        vec![a, 1.0 + 2.0 * a, 2.0 + a, 4.0]
    }
    let values: Vec<f64> = (0..=20).map(|k| f64::from(k) * 0.1).collect();
    let nodes = nodes_of(lag, &values);
    assert_eq!((nodes[0].roots.len(), nodes[1].roots.len()), (2, 3));
    // Гурвиц: (1 + 2A)(2 + A) − 4A = 2A² + A + 2 > 0 — границы нет
    for q in [refined(lag, &values), compat::critical(&nodes).unwrap()] {
        assert_eq!(q.first(), Err(Missing::NoCrossing), "{q:?}");
    }
    // новая ветвь сама переходит ось: корень (Ap − 1 + A) из +∞ через ноль
    fn fresh(a: f64) -> Vec<f64> {
        vec![a, 3.0 * a - 1.0, 2.0 * (a - 1.0)]
    }
    let nodes = nodes_of(fresh, &[0.0, 0.6, 1.3, 2.0]);
    let q = compat::critical(&nodes).unwrap();
    let c = q.first().unwrap();
    assert!((c.value - 1.0).abs() < 0.2 && c.omega == 0.0, "{q:?}");
    assert_eq!((c.nodes, c.before.right, c.after.right), ((1, 2), 1, 0));
}

#[test]
fn m_k_113_slow_pair_beside_a_fast_root() {
    // (100p + 1)³(0,001p + 1) + A: пара медленнее быстрого корня в 6·10⁴ раз
    fn slow(a: f64) -> Vec<f64> {
        vec![1000.0, 1_000_030.0, 30_000.3, 300.001, 1.0 + a]
    }
    // (10p + 1)³(0,0001p + 1) + A
    fn faster(a: f64) -> Vec<f64> {
        vec![0.1, 1000.03, 300.003, 30.0001, 1.0 + a]
    }
    let c = refined(slow, &steps(0, 12)).first().unwrap();
    assert!((c.value - 7.999760009599).abs() < 1e-9, "{c:?}");
    assert!((c.omega - 0.017320277141).abs() < 1e-11, "{c:?}");
    let c = refined(faster, &steps(0, 12)).first().unwrap();
    assert!((c.value - 7.99976).abs() < 1e-4 && (c.omega - 0.1732).abs() < 1e-3, "{c:?}");
    // медленный вещественный корень переходит через ноль рядом с быстрым
    fn zero(a: f64) -> Vec<f64> {
        vec![0.001, 1.0, a - 5.5]
    }
    let c = refined(zero, &steps(0, 12)).first().unwrap();
    assert_eq!((c.value, c.omega, c.direction), (5.5, 0.0, Direction::Left));
}

#[test]
fn m_k_113_two_close_frequencies() {
    // две пары с частотами 2 и 2,01 переходят ось при одном A = 1
    fn close(a: f64) -> Vec<f64> {
        let s = a - 1.0;
        let (u, v) = ([1.0, -2.0 * s, s * s + 4.0], [1.0, -2.0 * s, s * s + 4.0401]);
        let mut c = vec![0.0; 5];
        for (i, x) in u.iter().enumerate() {
            for (j, y) in v.iter().enumerate() {
                c[i + j] += x * y;
            }
        }
        c
    }
    let q = refined(close, &[0.0, 0.6, 1.3, 2.0]);
    let [a, b] = q.events[..] else { panic!("{q:?}") };
    assert!((a.omega - 2.0).abs() < 1e-6 && (b.omega - 2.01).abs() < 1e-6, "{q:?}");
}

#[test]
fn m_k_114_boundary_at_the_edge() {
    // граница A = 8 — последний или первый узел сетки
    for grid in [steps(0, 8), steps(8, 12)] {
        for q in [refined(cube, &grid), compat::critical(&nodes_of(cube, &grid)).unwrap()] {
            assert_eq!(q.first(), Err(Missing::BoundaryAtEdge));
            let e = q.edge().unwrap_or_else(|| panic!("{q:?}"));
            assert!((e.value - 8.0).abs() < 1e-14 && (e.omega - 3.0_f64.sqrt()).abs() < 1e-9);
            // в первом узле не видно, что слева система устойчива
            let known = (grid[0] < 8.0).then_some(Boundary::Destabilizes);
            assert_eq!(e.boundary(), known);
        }
    }
    // корень в нуле при A = 0 границей диапазона не считается
    fn integrator(a: f64) -> Vec<f64> {
        vec![1.0, 3.0, 2.0, a]
    }
    let q = refined(integrator, &steps(0, 5));
    assert_eq!((q.events.len(), q.edge(), q.first()), (1, None, Err(Missing::NoCrossing)));
    // а при A = 2 — считается
    fn shifted(a: f64) -> Vec<f64> {
        vec![1.0, 3.0, 2.0, a - 2.0]
    }
    let e = refined(shifted, &steps(2, 7)).edge().unwrap();
    assert_eq!((e.value, e.omega, e.boundary()), (2.0, 0.0, Some(Boundary::Stabilizes)));
    // система неустойчива с обеих сторон: граница не всей системы
    let q = refined(right_branch, &steps(2, 5));
    assert_eq!((q.edge(), q.first()), (None, Err(Missing::NoCrossing)));
}

#[test]
fn m_k_114_opposite_crossings_on_a_coarse_grid() {
    // p³(0,02p + 1)² + A(p + 1)²
    fn triple(a: f64) -> Vec<f64> {
        vec![0.0004, 0.04, 1.0, a, 2.0 * a, a]
    }
    // (0,06p − 1)(2p + 1)(p + 1) + A(8p + 1)(0,4p + 1)
    fn lead(a: f64) -> Vec<f64> {
        vec![0.12, -1.82 + 3.2 * a, -2.94 + 8.4 * a, a - 1.0]
    }
    let q = refined(triple, &[0.0, 100.0, 200.0]);
    let c = q.first().unwrap();
    // тройной нуль при A = 0 — одно событие, без пары с ω = 10⁻¹⁰⁰
    assert_eq!((q.events.len(), q.events[0].omega), (3, 0.0), "{q:#?}");
    assert!((c.value - 0.5433).abs() < 1e-3, "{q:?}");
    let all: Vec<f64> = q.events.iter().filter(|e| e.is_critical()).map(|e| e.value).collect();
    assert!(all.len() == 2 && (all[1] - 92.04).abs() < 0.01, "{all:?}");
    let grid: Vec<f64> = (0..=10).map(|k| 5.0 * f64::from(k)).collect();
    let q = refined(lead, &grid);
    let near = |x: f64| q.events.iter().any(|e| e.is_critical() && (e.value - x).abs() < 1e-3);
    assert!(near(0.364) && near(0.559), "{q:?}");
    assert!(q.unresolved.is_empty(), "{q:?}");
}

#[test]
fn m_k_114_broken_branches_are_not_turns() {
    // Кубика p³ + a₁p² + a₂p + A на сетке из четырёх узлов: два вещественных
    // корня внутри шага сходятся в пару, и ход ветви имеет излом. Пересечение
    // одно, предупреждений нет.
    fn cubic(a: f64) -> Vec<f64> {
        vec![1.0, 2.7951971864884713, 3.823357230038113, a]
    }
    let limit = 2.7951971864884713 * 3.823357230038113;
    let step = limit / 0.35669318219261087 / 3.0;
    let grid: Vec<f64> = (0..=3).map(|k| 0.01 + step * f64::from(k)).collect();
    let q = refined(cubic, &grid);
    assert!((q.first().unwrap().value - limit).abs() < 1e-13, "{q:?}");
    assert!(q.unresolved.is_empty());
}

#[test]
fn m_k_114_crossings_in_both_nodes_are_not_a_standing_pair() {
    // пара на оси при A = 2 и A = 5 — в соседних узлах, а между ними справа
    let q = refined(window, &[-1.0, 2.0, 5.0, 8.0]);
    assert!(q.undamped.is_empty() && q.unresolved.is_empty(), "{q:?}");
    let [a, b] = q.events[..] else { panic!("{q:?}") };
    assert!((a.value - 2.0).abs() < 1e-14 && (b.value - 5.0).abs() < 1e-14);
    assert_eq!((a.direction, b.direction), (Direction::Right, Direction::Left));
}

#[test]
fn m_k_114_root_passes_infinity_and_zero_in_one_step() {
    // D = P + A·Q, степени равны. При A = 0,2868 старший коэффициент — ноль, и
    // корень уходит из −∞ в +∞; при A = 0,5797 он проходит через ноль. На концах
    // шага оба корня слева, и смещение малое: по корням ничего не заметно.
    fn round(a: f64) -> Vec<f64> {
        vec![
            1.0 - 3.486786406475927 * a,
            3.7551876035323706 - 10.740688568021959 * a,
            2.801469765146497 - 4.832640617645789 * a,
        ]
    }
    for grid in [steps(0, 3), vec![0.0, 5.0, 10.0, 50.0, 100.0]] {
        let q = refined(round, &grid);
        let [e] = q.events[..] else { panic!("{q:?}") };
        assert!((e.value - 0.579697517).abs() < 1e-9 && e.omega == 0.0, "{e:?}");
        assert_eq!((e.direction, e.boundary()), (Direction::Left, Some(Boundary::Stabilizes)));
        // уход через бесконечность — не событие на оси
        let [e] = escapes(&q)[..] else { panic!("{q:?}") };
        assert!((e.0 - 1.0 / 3.486_786_406_475_927).abs() < 1e-14 && e.1 == (0, 1), "{e:?}");
        assert_eq!((q.unresolved.len(), q.undamped.len()), (0, 0));
        // Kкр найден и назван: уход корня ему не мешает (R-4.3c-22)
        assert_eq!(q.first().unwrap().value, q.events[0].value);
    }
}

#[test]
fn m_k_114_unseen_round_trip_in_a_later_step() {
    // (1 − 2A)p + 1 − 2,2A: при A = 1/2,2 корень проходит через ноль, при A = 0,5 —
    // через бесконечность. В узлах 0 и 1 он равен −1 и −1,2: смещение малое, и
    // выдаёт шаг только знак коэффициентов.
    fn single(a: f64) -> Vec<f64> {
        vec![1.0 - 2.0 * a, 1.0 - 2.2 * a]
    }
    // то же с формальными нулями: старший коэффициент и корень p = 0
    fn padded(a: f64) -> Vec<f64> {
        vec![0.0, 1.0 - 2.0 * a, 1.0 - 2.2 * a, 0.0]
    }
    for family in [single as Family, padded] {
        let q = refined(family, &steps(-2, 4));
        let [e] = q.events[..] else { panic!("{q:?}") };
        assert!((e.value - 1.0 / 2.2).abs() < 1e-15 && e.omega == 0.0, "{e:?}");
        assert_eq!((e.nodes, e.direction, q.unresolved.len()), ((2, 3), Direction::Right, 0));
        let [e] = escapes(&q)[..] else { panic!("{q:?}") };
        assert!((e.0 - 0.5).abs() < 1e-14 && e.1 == (2, 3), "{e:?}");
    }
}

#[test]
fn m_k_114_hole_beside_a_crossing_is_reported() {
    // Внутри шага (1; 6) система выродилась у второго пересечения: первое
    // найдено, но список неполон.
    let hole = |a: f64| {
        if (4.9..5.1).contains(&a) {
            Ok::<_, Error>(NodePoly::Degenerate(Degeneracy::Declared))
        } else {
            system(window)(a)
        }
    };
    let q = critical(&nodes_of(window, &[0.0, 1.0, 6.0, 7.0]), hole, &()).unwrap();
    assert!(q.events.iter().any(|e| (e.value - 2.0).abs() < 1e-15), "{q:?}");
    assert_eq!((&q.unresolved[..], q.first()), (&[(1, 2)][..], Err(Missing::Unresolved)));
}

#[test]
fn m_k_113_pair_near_the_axis_is_not_crossing() {
    // (p² + 2·10⁻⁵p + 1)((p + 1)³ + A): у оси стоит пара ω = 1, а при A = 8 её
    // пересекает другая, ω = √3
    fn near(a: f64) -> Vec<f64> {
        let (b, d) = ([1.0, 2e-5, 1.0], [1.0, 3.0, 3.0, 1.0 + a]);
        let mut c = vec![0.0; 6];
        for (i, x) in b.iter().enumerate() {
            for (j, y) in d.iter().enumerate() {
                c[i + j] += x * y;
            }
        }
        c
    }
    let q = refined(near, &[5.5, 6.5, 7.5, 8.5, 9.5]);
    let [e] = q.events[..] else { panic!("{q:?}") };
    assert!((e.value - 8.0).abs() < 1e-13 && (e.omega - 3.0_f64.sqrt()).abs() < 1e-13, "{e:?}");
}

#[test]
fn m_k_114_undamped_pair_leaves_through_infinity() {
    // (1 − 0,4A)p² + 1 + A: при A = 2,5 пара ±jω уходит в бесконечность и
    // возвращается вещественной. Частоты у этого события нет.
    fn away(a: f64) -> Vec<f64> {
        vec![1.0 - 0.4 * a, 0.0, 1.0 + a]
    }
    let q = refined(away, &steps(0, 5));
    assert!(q.events.is_empty(), "{q:?}");
    // до ухода пара стоит на оси и в части шага (2; 3)
    assert_eq!((&q.undamped[..], q.unresolved.len()), (&[(0, 1), (1, 2), (2, 3)][..], 0));
    let [e] = escapes(&q)[..] else { panic!("{q:?}") };
    assert!((e.0 - 2.5).abs() < 1e-14 && e.1 == (2, 3), "{e:?}");
}

/// K (М-K-020): 0, 400 значений от 10⁻³ до 10³ и ровно 1.
fn gain_grid() -> Vec<f64> {
    let mut k: Vec<f64> = (0..400).map(|j| exp10(-3.0 + 6.0 * f64::from(j) / 399.0)).collect();
    k.extend([0.0, 1.0]);
    k.sort_by(f64::total_cmp);
    k
}

#[test]
fn m_k_022_locus_by_gain() {
    // 1/(p(p + 1)(p + 2)): K = 6, ω = √2, дальше неустойчива
    fn triple(k: f64) -> Vec<f64> {
        vec![1.0, 3.0, 2.0, k]
    }
    let q = refined(triple, &gain_grid());
    let c = q.first().unwrap();
    assert!((c.value - 6.0).abs() < 1e-14 && (c.omega - 2.0_f64.sqrt()).abs() < 1e-15, "{c:?}");
    assert_eq!((c.direction, c.before, c.after), (Direction::Right, count(0, 0), count(2, 0)));
    assert_eq!(c.boundary(), Some(Boundary::Destabilizes));
    // Нуль при K = 0 — начало годографа, а не событие; лишних событий нет.
    assert_eq!((q.events.len(), q.events[0].direction), (2, Direction::OnAxis));
    // −1/((p − 2)(p − 1)): K = 2, ω = 0, ветвь влево, но система неустойчива
    let q = refined(right_branch, &gain_grid());
    let [c] = q.events[..] else { panic!("{q:?}") };
    assert!((c.value - 2.0).abs() < 1e-15 && c.omega == 0.0, "{c:?}");
    assert_eq!((c.direction, c.before, c.after), (Direction::Left, count(2, 0), count(1, 0)));
    assert_eq!(c.boundary(), None);
    // «дальше устойчива»: p³ + Kp² + 2p + 4 при K = 2
    let c = refined(stabilizing, &gain_grid()).first().unwrap();
    assert!((c.value - 2.0).abs() < 1e-14);
    assert_eq!((c.direction, c.boundary()), (Direction::Left, Some(Boundary::Stabilizes)));
    // 1/((p + 1)(p + 2)): пересечений нет
    let q = refined(|k| vec![1.0, 3.0, 2.0 + k], &gain_grid());
    assert_eq!((q.first(), q.events.len()), (Err(Missing::NoCrossing), 0));
}

#[test]
fn m_k_114_first_respects_earlier_gaps() {
    let event = |value: f64, nodes| Crossing {
        value,
        omega: 1.0,
        direction: Direction::Right,
        before: count(0, 0),
        after: count(2, 0),
        nodes,
    };
    let found = event(3.5, (3, 4));
    let of = |unresolved: &[(usize, usize)], undamped: &[(usize, usize)]| {
        Critical {
            events: vec![found],
            unresolved: unresolved.to_vec(),
            undamped: undamped.to_vec(),
            escapes: Vec::new(),
        }
        .first()
    };
    assert_eq!(of(&[], &[]), Ok(found));
    // нерешённый шаг раньше или тот же — первым пересечение не назвать
    assert_eq!(of(&[(1, 2)], &[]), Err(Missing::Unresolved));
    assert_eq!(of(&[(3, 4)], &[]), Err(Missing::Unresolved));
    assert_eq!(of(&[(4, 5)], &[(4, 5)]), Ok(found));
    assert_eq!(of(&[], &[(0, 1)]), Err(Missing::UndampedPair));
    assert_eq!(of(&[(4, 5)], &[(0, 1)]), Err(Missing::UndampedPair));
}

#[test]
fn m_k_113_two_pairs_at_one_value() {
    // (p² + (1 − A)p + 1)(p² + (1 − A)p + 4)(p + 5)
    fn both(a: f64) -> Vec<f64> {
        let s = 1.0 - a;
        let q = [1.0, 2.0 * s, s * s + 5.0, 5.0 * s, 4.0];
        let mut c = vec![0.0; 6];
        for (i, x) in q.iter().enumerate() {
            c[i] += x;
            c[i + 1] += 5.0 * x;
        }
        c
    }
    for q in [
        refined(both, &[0.0, 0.6, 1.3, 2.0]),
        compat::critical(&nodes_of(both, &[0.0, 0.6, 1.3, 2.0])).unwrap(),
    ] {
        let [a, b] = q.events[..] else { panic!("{q:?}") };
        assert!((a.value - 1.0).abs() < 0.02 && (b.value - 1.0).abs() < 0.02);
        assert!(a.omega < b.omega && (a.omega - 1.0).abs() < 0.05 && (b.omega - 2.0).abs() < 0.05);
    }
}

#[test]
fn m_k_113_errors_and_cancel() {
    let nodes = nodes_of(uc05, &steps(9, 12));
    let refuse = |x: f64| if x > 10.0 { Err(Error::RangeLow) } else { system(uc05)(x) };
    assert_eq!(critical(&nodes, refuse, &()), Err(Error::RangeLow));
    struct Yes;
    impl Cancel for Yes {
        fn is_cancelled(&self) -> bool {
            true
        }
    }
    assert_eq!(critical(&nodes, system(uc05), &Yes), Err(Error::Cancelled));
    // и там, где пересечений нет вовсе
    let calm = nodes_of(cube, &steps(1, 4));
    assert_eq!(critical(&calm, system(cube), &Yes), Err(Error::Cancelled));
}

/// Поиск по корням `core::roots`, как в программе.
fn found(family: impl Fn(f64) -> Vec<f64> + Sync, values: &[f64]) -> Critical {
    let system = |x: f64| Ok::<_, Error>(Bounded::from(&Poly::new(family(x))?));
    let node = |&x: &f64| LocusNode::new(x, &find(&system(x).unwrap(), &()).unwrap());
    let nodes: Vec<_> = values.iter().map(node).collect();
    critical(&nodes, |x| system(x).map(NodePoly::Poly), &()).unwrap()
}

/// Произведение многочленов.
fn product(factors: &[Vec<f64>]) -> Vec<f64> {
    factors.iter().fold(vec![1.0], |p, f| {
        let mut c = vec![0.0; p.len() + f.len() - 1];
        for (i, x) in p.iter().enumerate() {
            for (j, y) in f.iter().enumerate() {
                c[i + j] += x * y;
            }
        }
        c
    })
}

#[test]
fn m_k_095_no_overshoot_before_the_curve_arrives() {
    // ζ = 0,3, ωₙ = 0,1, окно 10 с: y дошёл до 0,38; σ = 37,23 % — впереди
    let s = Step::new(0.01, &[1.0, 0.06, 0.01]);
    let q = s.exact(10.0, Band::FIVE);
    assert_eq!((q.overshoot, q.y_max), (Err(Missing::LateExit), Err(Missing::LateExit)));
    assert_eq!((q.peak_time, q.by_window), (Err(Missing::LateExit), false));
    // y∞ пройдено, вершина впереди (tм = 32,9 с); вершина пройдена
    let q = s.exact(30.0, Band::FIVE);
    assert_eq!(q.overshoot, Err(Missing::MaximumAtEdge));
    let q = s.exact(40.0, Band::FIVE);
    assert!(q.settled.is_err() && q.by_window);
    near(q.overshoot, 37.232610492659, 1e-10);
}

#[test]
fn m_k_114_standing_pair_beside_a_double_zero() {
    // (Tp + 1)(p² + A): пара ±j√A стоит на оси при A > 0, а при A = 0 — двойной нуль
    for t in [0.7, 0.3, 0.1, 0.5, 1.17] {
        let standing = |a: f64| vec![t, 1.0, t * a, a];
        for q in [found(standing, &steps(0, 5)), found(standing, &steps(-3, 4))] {
            assert!(!q.events.iter().any(|e| e.is_critical()), "{t} {q:?}");
            assert_eq!((q.first(), q.unresolved.len()), (Err(Missing::UndampedPair), 0));
        }
    }
    // Двойной нуль при A = −1 — внутри шага: часть шага до него разобрана, пара
    // стоит на остальной, а у самого нуля ничего не определить.
    let q = found(|a| vec![0.3, 1.0, 0.3 * (1.0 + a), 1.0 + a], &[-3.2, -1.7, -0.2, 1.3]);
    assert!(q.events.is_empty(), "{q:?}");
    assert_eq!((&q.undamped[..], &q.unresolved[..]), (&[(1, 2), (2, 3)][..], &[(1, 2)][..]));
}

#[test]
fn m_k_114_slowly_damped_pair_is_not_standing() {
    // (p² − 2sp + 4)(p + 3), s = 10⁻⁵(A − 2): в узле A = 2 пара на оси, но через неё
    // она проходит
    fn slow(a: f64) -> Vec<f64> {
        let s = 1e-5 * (a - 2.0);
        vec![1.0, 3.0 - 2.0 * s, 4.0 - 6.0 * s, 12.0]
    }
    for q in [refined(slow, &steps(0, 5)), found(slow, &steps(0, 5))] {
        let [e] = q.events[..] else { panic!("{q:?}") };
        assert!((e.value - 2.0).abs() < 1e-9 && e.direction == Direction::Right, "{e:?}");
        assert!(q.undamped.is_empty() && q.first() == Ok(e));
    }
}

#[test]
fn m_k_114_zero_gain_inside_a_step() {
    // (p + 1,5)(p + 2,5)(p + 4) + A(20p² + 15p + 100), узлы −5, −3, …, 15
    fn gain(a: f64) -> Vec<f64> {
        vec![1.0, 8.0 + 20.0 * a, 19.75 + 15.0 * a, 15.0 + 100.0 * a]
    }
    let values: Vec<f64> = (0..11).map(|k| -5.0 + 2.0 * f64::from(k)).collect();
    for q in [refined(gain, &values), found(gain, &values)] {
        let [a, b, c] = q.events[..] else { panic!("{q:?}") };
        for (e, value) in [(a, -11.0 / 15.0), (b, -0.65), (c, -0.15)] {
            assert!((e.value - value).abs() < 1e-14 && e.nodes == (2, 3), "{e:?}");
        }
        assert_eq!((q.first(), q.unresolved.len()), (Ok(a), 0));
    }
    // Q в сотни раз больше P: у A = 0 корни уходят от Q к P и возвращаются на
    // отрезке в 0,01 шага. Без узла A = 0 находилось только первое событие.
    let far = |a: f64| {
        let p = [1.0, 0.121, -0.107, -0.0646, -0.0174, -0.00247];
        let q = [0.0, 7.71, -8.55, -85.2, -173.0, -139.0];
        p.iter().zip(q).map(|(p, q)| p + a * q).collect()
    };
    let grid = |n: i32| -> Vec<f64> {
        (0..=2 * n).map(|k| -0.382 + 0.666 * f64::from(k - n / 2) / f64::from(n)).collect()
    };
    let (q, dense) = (found(far, &[-1.05, -0.382, 0.284, 0.95]), found(far, &grid(400)));
    let values = |q: &Critical| q.events.iter().map(|e| e.value).collect::<Vec<_>>();
    assert_eq!(q.events.len(), 3, "{q:?}");
    for (a, b) in values(&q).into_iter().zip(values(&dense)) {
        assert!((a - b).abs() < 1e-14, "{q:?} {dense:?}");
    }
}

#[test]
fn m_k_113_zero_and_pair_at_one_value_go_their_own_ways() {
    // p³ + p + 1 + A(p + 2): при A = −0,5 вещественный корень уходит через ноль
    // влево, а пара ω = √0,5 — вправо
    fn both(a: f64) -> Vec<f64> {
        vec![1.0, 0.0, 1.0 + a, 1.0 + 2.0 * a]
    }
    for q in [refined(both, &[-0.95, -0.7, -0.2, 0.3]), found(both, &[-0.95, -0.7, -0.2, 0.3])] {
        let [zero, pair] = q.events[..] else { panic!("{q:?}") };
        assert!((zero.value + 0.5).abs() < 1e-15 && zero.value == pair.value, "{q:?}");
        assert_eq!((zero.omega, zero.direction), (0.0, Direction::Left));
        assert!((pair.omega - 0.5_f64.sqrt()).abs() < 1e-14);
        assert_eq!(
            (pair.direction, pair.before, pair.after),
            (Direction::Right, count(1, 0), count(2, 0))
        );
    }
    // (p + 1)³ и −A через ноль при A = 1: направление одно, пары нет
    let q = found(|a| vec![1.0, 3.0, 3.0, 1.0 - a], &steps(-3, 4));
    let [e] = q.events[..] else { panic!("{q:?}") };
    assert_eq!((e.value, e.omega, e.direction), (1.0, 0.0, Direction::Right));
}

#[test]
fn m_k_114_high_order_has_its_first_crossing() {
    // Цепи из 12 и 20 инерций: у A = 0 корни срослись в плотную группу и расходятся
    // как A^(1/n). Пересечение одно, предупреждений нет.
    let lags = [0.4, 0.73, 0.96, 1.3, 2.0, 2.1, 2.2, 2.29, 2.3, 2.5, 2.5, 2.6];
    let chain = |lags: &[f64]| product(&lags.iter().map(|&t| vec![t, 1.0]).collect::<Vec<_>>());
    let grid: Vec<f64> = (0..=40).map(|k| 0.1 * f64::from(k)).collect();
    let fine: Vec<f64> = (0..=400).map(|k| 0.01 * f64::from(k)).collect();
    let equal = crate::math::pow(1.0 / cos(core::f64::consts::PI / 20.0), 20.0);
    for (d, value) in [(chain(&lags), None), (chain(&[1.0; 20]), Some(equal))] {
        let family = |a: f64| {
            let mut c = d.clone();
            c[d.len() - 1] += a;
            c
        };
        let (q, exact) = (found(family, &grid), found(family, &fine));
        let c = q.first().unwrap_or_else(|e| panic!("{e:?} {q:?}"));
        assert!((q.events.len(), q.unresolved.len()) == (1, 0), "{q:?}");
        assert!((c.value - exact.first().unwrap().value).abs() < 1e-9 * c.value);
        assert!(value.is_none_or(|v: f64| (c.value - v).abs() < 1e-9), "{c:?} {value:?}");
    }
}

#[test]
fn m_k_114_two_branches_cross_in_opposite_ways() {
    // Пара ω = 2 уходит вправо при A = 2,3, пара ω = 3 — влево при A = 2,6: в узлах
    // 2 и 3 число правых корней одно и то же
    fn swap(a: f64) -> Vec<f64> {
        let (s, t) = (0.4 * (a - 2.3), -0.4 * (a - 2.6));
        product(&[vec![1.0, -2.0 * s, 4.0], vec![1.0, -2.0 * t, 9.0]])
    }
    let q = refined(swap, &steps(0, 5));
    let [a, b] = q.events[..] else { panic!("{q:?}") };
    assert!((a.value - 2.3).abs() < 1e-13 && (b.value - 2.6).abs() < 1e-13, "{q:?}");
    assert_eq!((a.direction, b.direction), (Direction::Right, Direction::Left));
    assert!((a.omega - 2.0).abs() < 1e-12 && (b.omega - 3.0).abs() < 1e-12);
}

#[test]
fn m_k_114_narrow_window_among_other_branches() {
    // Пара заходит за ось на отрезке уже 0,2 шага, её частота меняется, а рядом
    // стоят две другие пары. Вершину надо искать на своей ветви. При `skew` ≠ 0
    // Re — не парабола, и одного приближения мало.
    for (top, center, skew, slope) in [
        (1e-3, 2.5, 0.0, 0.5),
        (1e-4, 2.6, 0.08, 0.5),
        (1e-4, 2.4, -0.08, 0.0),
        (1e-7, 2.55, 0.05, 0.0),
        (1e-9, 2.3, -0.06, 0.0),
        (1e-9, 2.7, 0.06, 0.02),
    ] {
        let re = |a: f64| {
            let x = a - center;
            top - 0.1 * x * x - skew * x * x * x - 0.05 * x * x * x * x
        };
        let narrow = |a: f64| {
            let (s, w) = (re(a), 2.0 + slope * (a - 2.5));
            let still = |w: f64| vec![1.0, 0.6, 0.09 + w * w];
            product(&[vec![1.0, -2.0 * s, s * s + w * w], still(2.3), still(1.7)])
        };
        let q = found(narrow, &steps(0, 5));
        let [a, b] = q.events[..] else { panic!("{top} {skew} {q:?}") };
        assert!(a.value < center && b.value > center && b.value - a.value < 0.21, "{q:?}");
        assert!(re(a.value).abs() < 1e-14 && re(b.value).abs() < 1e-14, "{q:?}");
        assert_eq!(
            (a.direction, b.direction, q.unresolved.len()),
            (Direction::Right, Direction::Left, 0)
        );
        // такая же ветвь, не дошедшая до оси
        let short = |a: f64| {
            let (s, w) = (re(a) - 2.0 * top, 2.0 + slope * (a - 2.5));
            vec![1.0, -2.0 * s, s * s + w * w]
        };
        let q = found(short, &steps(0, 5));
        assert!(q.events.is_empty() && q.first() == Err(Missing::NoCrossing), "{top} {skew} {q:?}");
    }
}

/// Пара −0,3 ± j√5 и ветвь с Re = top − x²·(c + skew·x + steep·x²), x = A − center, ω = 2.
fn shoulder(top: f64, center: f64, skew: f64, c: f64, a: f64) -> Vec<f64> {
    let (x, steep) = (a - center, skew * skew / c / 3.0 + 0.02);
    let s = top - x * x * (c + x * (skew + x * steep));
    product(&[vec![1.0, -2.0 * s, s * s + 4.0], vec![1.0, 0.6, 5.09]])
}

#[test]
fn m_k_114_shoulder_beside_a_narrow_window() {
    // BUG-020: рядом с вершиной у Re пологое плечо, и две параболы подряд принимали его
    // за вершину. Первая строка — запуск main 346c891, задание 163234359172
    for (depth, center, skew, c) in [
        (-8.439849777547439, 2.641832753166695, 0.10050285163944184, 0.022315652383314278),
        (-6.029408025374405, 2.375075787089192, -0.1294745980435991, 0.0255744221975938),
        (-6.790429447109719, 2.6288575945325796, 0.08660550783503601, 0.02054864373872692),
        (-7.204961741971815, 2.6260661941148253, 0.11537834236945602, 0.020439249320720547),
        (-6.572776583067314, 2.6271707620697637, 0.12368652179412407, 0.02104708358618717),
        (-3.824157339761414, 2.5817686137141056, 0.0559706000605078, 0.031461622207267156),
    ] {
        let top = exp10(depth);
        let q = found(|a| shoulder(top, center, skew, c, a), &steps(0, 5));
        let [a, b] = q.events[..] else { panic!("{depth} {center} {q:?}") };
        assert!(a.value < center && b.value > center, "{q:?}");
        // окно: x²·c ≈ top
        let width = 2.0 * (top / c).sqrt();
        assert!(((b.value - a.value) / width - 1.0).abs() < 0.2, "{width} {q:?}");
        assert_eq!((a.after, b.after), (count(2, 0), count(0, 0)));
        // та же ветвь, не дошедшая до оси, пересечением не объявлена
        let q = found(|a| shoulder(-top, center, skew, c, a), &steps(0, 5));
        assert!(q.events.is_empty() && q.first() == Err(Missing::NoCrossing), "{q:?}");
    }
}

#[test]
fn m_k_114_edge_needs_stability_on_one_side() {
    // граница на краю — смена «на оси» ↔ «не на оси» всей системы
    let event = |before, after| Critical {
        events: vec![Crossing {
            value: 1.0,
            omega: 2.0,
            direction: Direction::OnAxis,
            before,
            after,
            nodes: (0, 1),
        }],
        ..Critical::default()
    };
    assert!(event(count(0, 2), count(2, 0)).edge().is_some());
    assert!(event(count(0, 0), count(0, 2)).edge().is_some());
    // p² + Ap + 1: при A = 0 на оси пара ω = 1. Это граница и в нуле
    // параметра: исключение — только нулевой корень.
    let q = found(|a| vec![1.0, a, 1.0], &steps(0, 3));
    let e = q.edge().unwrap_or_else(|| panic!("{q:?}"));
    assert!(
        e.value == 0.0
            && (e.omega - 1.0).abs() < 1e-15
            && q.first() == Err(Missing::BoundaryAtEdge)
    );
    // пара стоит на оси по обе стороны: это не граница
    assert!(event(count(0, 2), count(0, 4)).edge().is_none());
}

/// Пара ±jω у многочлена второй степени: в самом событии средний коэффициент — шум
/// со случайным знаком. За смену знака всего многочлена он сойти не должен, иначе
/// частота названа нулём (seed 153, 685 и 4878 сверки `locus`).
#[test]
fn m_k_113_noise_of_a_middle_coefficient_is_not_a_sign_change() {
    const LOOPS: [[[f64; 3]; 2]; 3] = [
        [
            [1.0, 4.431746423903952, 4.818846977800314],
            [-2.4575676748179784, -1.0889458260827922, -18.009556872918488],
        ],
        [
            [1.0, 0.7253029626573573, 0.26587035516466273],
            [0.7220681356211394, -0.24933411324399335, 0.26587035516466273],
        ],
        [
            [1.0, 3.531788683197421, 1.5295520598999046],
            [-0.5912332179888271, -0.008143951676379093, -1.4240373119743526],
        ],
    ];
    fn at(i: usize, a: f64) -> Vec<f64> {
        let [p, q] = LOOPS[i];
        (0..3).map(|k| p[k] + a * q[k]).collect()
    }
    let cases: [(Family, Vec<f64>, f64, f64); 3] = [
        (|a| at(0, a), steps(0, 10), 4.069758400972105, 2.7580733142794918),
        (|a| at(1, a), steps(0, 5), 2.9089600023867987, 0.5789645753981058),
        (|a| at(2, a), vec![0.0, 5.0, 50.0, 500.0], 433.67014240041516, 1.5530711286243746),
    ];
    for (family, grid, value, omega) in cases {
        let q = refined(family, &grid);
        let near = |e: &&Crossing| (e.value - value).abs() < 1e-12 * value;
        let found: Vec<_> = q.events.iter().filter(near).collect();
        let [e] = found[..] else { panic!("{q:?}") };
        assert!((e.omega - omega).abs() < 1e-14, "{e:?}");
    }
}

/// Осмотр шагов: где корень мог дойти до оси и сколько стоит полный поиск. М-K-114,
/// R-4.3c-16, R-4.3c-18.
#[test]
fn m_k_114_survey_marks_every_step_with_an_event() {
    // p² + 2ζp + 1, пара уходит вправо и возвращается: ζ(A) = (A − 5,1)² − 0,04
    fn window(a: f64) -> Vec<f64> {
        vec![1.0, (a - 5.1) * (a - 5.1) - 0.04, 1.0]
    }
    let grid: Vec<f64> = (0..=100).map(|k| f64::from(k) / 10.0).collect();
    let nodes = nodes_of(window, &grid);
    let views = survey(&nodes, &()).unwrap();
    assert_eq!(views.len(), 100);
    let marked: Vec<usize> = (0..100).filter(|&k| views[k].event).collect();
    // события — при 4,9 и 5,3; на полной сетке и на оставленных узлах они одни
    assert!(marked.iter().all(|k| (45..57).contains(k)), "{marked:?}");
    let full = critical(&nodes, system(window), &()).unwrap();
    assert_eq!(full.events.len(), 2, "{full:?}");
    let kept: Vec<LocusNode> = nodes
        .iter()
        .enumerate()
        .filter(|(k, _)| {
            *k % 50 == 0 || marked.contains(k) || (*k > 0 && marked.contains(&(k - 1)))
        })
        .map(|(_, n)| n.clone())
        .collect();
    let some = critical(&kept, system(window), &()).unwrap();
    let values = |q: &Critical| q.events.iter().map(|e| (e.value, e.omega)).collect::<Vec<_>>();
    for (a, b) in values(&some).iter().zip(values(&full)) {
        assert!((a.0 - b.0).abs() < 1e-12 && (a.1 - b.1).abs() < 1e-12, "{a:?} {b:?}");
    }
    assert_eq!(some.events.len(), 2);
    // Встречные пересечения в одном шаге: число правых корней прежнее, шаг отмечен
    let pair = |re: f64, im: f64| RootPoint::simple(re, im, 0.0);
    let opposite = |x: f64, y: f64| vec![pair(x, 1.0), pair(x, -1.0), pair(y, 9.0), pair(y, -9.0)];
    let nodes = [
        LocusNode { value: 0.0, roots: opposite(-0.1, 0.1) },
        LocusNode { value: 1.0, roots: opposite(0.1, -0.1) },
        LocusNode { value: 2.0, roots: opposite(0.1, -0.1) },
    ];
    let views = survey(&nodes, &()).unwrap();
    assert_eq!([views[0].event, views[1].event], [true, false]);
    // Порядок вырос — корень пришёл из бесконечности
    let nodes = [(0.0, vec![pair(-1.0, 0.0)]), (1.0, vec![pair(-1.0, 0.0), pair(-90.0, 0.0)])]
        .map(|(value, roots)| LocusNode { value, roots });
    assert!(survey(&nodes, &()).unwrap()[0].event);
    // Цена: спокойный корень — ничего, грубый — решение, дрожащий и накрывший ось —
    // несколько на шаг
    let cost = |of: fn(usize) -> RootPoint| -> usize {
        let node = |k: usize| LocusNode { value: k as f64, roots: vec![of(k)] };
        let nodes: Vec<LocusNode> = (0..101).map(node).collect();
        survey(&nodes, &()).unwrap().iter().map(|v| v.solves).sum()
    };
    assert_eq!(cost(|_| RootPoint::simple(-1.0, 0.0, 1e-13)), 0);
    assert_eq!(cost(|_| RootPoint::simple(-1.0, 0.0, 1e-6)), 100);
    let shaking = cost(|k| RootPoint::simple(-1.0 - 1e-5 * (k % 2) as f64, 0.0, 1e-13));
    assert!((50..=200).contains(&shaking), "{shaking}");
    assert!(cost(|_| RootPoint::simple(-1.0, 0.0, 2.0)) >= 500);
    // Нулевой корень интегратора стоит точно: разбирать нечего
    assert_eq!(cost(|_| RootPoint::simple(0.0, 0.0, 0.0)), 0);
    // Отмена
    struct Stop;
    impl Cancel for Stop {
        fn is_cancelled(&self) -> bool {
            true
        }
    }
    assert_eq!(survey(&nodes_of(window, &grid), &Stop), Err(Error::Cancelled));
}

/// Пара, у которой Re — кривая `s(A)`, рядом с парой −0,3 ± j√5.
fn beside(s: f64, omega: f64) -> Vec<f64> {
    let (b, d, e, f) = (-2.0 * s, s * s + omega * omega, 0.6, 5.09);
    vec![1.0, b + e, d + b * e + f, d * e + b * f, d * f]
}

/// Несимметричная вершина у оси: выше неё на 10^depth, корни в узлах — свои.
fn narrow([depth, center, skew, slope, c]: [f64; 5]) -> Critical {
    let system = move |a: f64| {
        let x = a - center;
        let s = exp10(depth) - x * x * (c + x * (skew + x * (skew * skew / c / 3.0 + 0.02)));
        let all = beside(s, 2.0 + slope * (a - 2.5));
        Ok::<_, Error>(NodePoly::Poly((&Poly::new(all)?).into()))
    };
    let node = |k: i32| {
        let NodePoly::Poly(d) = system(f64::from(k)).unwrap() else { panic!() };
        LocusNode::new(f64::from(k), &find(&d, &()).unwrap())
    };
    critical(&(0..6).map(node).collect::<Vec<_>>(), system, &()).unwrap()
}

/// Два пересечения внутри шага терялись молча: «критического A нет» без предупреждения.
/// BUG-010.
#[test]
fn m_k_114_crossings_of_a_narrow_turn_are_not_lost() {
    for x in [
        // одно удачное предсказание параболы вдали от вершины
        [
            -4.430_477_698_257_298,
            2.614_675_896_637_054,
            0.144_109_475_655_671_25,
            0.0,
            0.024_355_181_923_423_19,
        ],
        [
            -8.260_733_755_841_756,
            2.620_005_034_806_519_4,
            0.146_214_125_849_634_97,
            -0.011_677_707_220_533_518,
            0.027_240_865_934_353_525,
        ],
        [
            -5.405_263_792_196_174,
            2.630_729_563_391_404_3,
            0.129_242_377_317_850_52,
            0.005_624_862_773_341_288,
            0.024_477_996_626_003_01,
        ],
        [
            -8.395_662_963_005_151,
            2.351_589_293_735_168,
            -0.146_049_788_256_730_32,
            -0.011_912_886_463_132_821,
            0.032_619_516_138_880_47,
        ],
        // чужая пара ближе к прямой между узлами, чем своя
        [
            -4.392_076_931_339_912,
            2.539_448_716_640_922,
            -0.221_763_012_957_703_8,
            0.311_917_263_008_293_37,
            0.000_271_464_274_388_327_6,
        ],
        // за шаг корень прошёл от −15,7 до оси и обратно до −7,9
        [
            -2.053_820_223_006_274_8,
            2.541_819_154_281_500_7,
            -0.593_334_595_750_674_2,
            -0.087_587_027_620_214_2,
            0.000_645_707_339_971_197_3,
        ],
    ] {
        let q = narrow(x);
        assert_eq!((q.events.len(), q.unresolved.len()), (2, 0), "{x:?} {q:?}");
        let [a, b] = q.events[..] else { panic!("{q:?}") };
        assert_eq!((a.direction, b.direction), (Direction::Right, Direction::Left));
        assert!(a.value < x[1] && x[1] < b.value, "{q:?}");
        assert_eq!((a.after, b.after), (count(2, 0), count(0, 0)));
    }
}

/// При A = 0 порядок ниже: один корень ушёл через бесконечность, и пары ему в шаге нет.
/// Другой за тот же шаг прошёл через ноль. По местам корней этого не видно, и терялось
/// молча даже на сетке от −10 до 10 с шагом 1. BUG-010.
#[test]
fn m_k_114_order_drops_at_a_node() {
    fn plain(a: f64) -> Vec<f64> {
        vec![0.05 * a, 0.05 - 0.4 * a, -0.4 - a]
    }
    // то же с интегратором
    fn padded(a: f64) -> Vec<f64> {
        [plain(a), vec![0.0]].concat()
    }
    // здесь корень идёт к нулю так медленно, что скорость его не выдаёт
    fn slow(a: f64) -> Vec<f64> {
        let (p, q) = ([0.0, 0.0182, 0.1482, 0.13], [0.003_783, 0.060_825, 0.239_55, 0.15]);
        p.iter().zip(q).map(|(p, q)| p - a * q).collect()
    }
    for (family, step, want) in [
        (plain as Family, 1.0, -0.4),
        (padded, 1.0, -0.4),
        (plain, 0.8, -0.4),
        (slow, 2.0, 13.0 / 15.0),
    ] {
        // как в сборке схемы: старший коэффициент положителен, и при A < 0 знак меняет весь
        // многочлен
        let poly = |a: f64| -> Result<Bounded, Error> {
            let c = family(a);
            let c = &c[c.iter().position(|x| *x != 0.0).unwrap()..];
            Ok((&Poly::new(c.iter().map(|x| x * c[0].signum()).collect())?).into())
        };
        let node = |k: i32| {
            let a = step * f64::from(k);
            LocusNode::new(a, &find(&poly(a).unwrap(), &()).unwrap())
        };
        let nodes: Vec<LocusNode> = (-5..=5).map(node).collect();
        let q = critical(&nodes, |a| poly(a).map(NodePoly::Poly), &()).unwrap();
        let mut zero = q.events.iter().filter(|e| (e.value - want).abs() < 1e-12);
        let e = zero.next().unwrap_or_else(|| panic!("{step} {q:?}"));
        assert_eq!((e.omega, e.is_critical()), (0.0, true), "{e:?}");
        assert!(q.escapes.iter().any(|e| e.value.abs() < 1e-12), "{q:?}");
        assert!(q.unresolved.is_empty(), "{q:?}");
    }
}

/// Поиск на сетке `values` так, как его зовёт программа: корни ищет [`find`], старший
/// коэффициент положителен.
fn assembled(family: impl Fn(f64) -> Vec<f64> + Sync, values: &[f64]) -> Critical {
    let poly = |a: f64| -> Result<Bounded, Error> {
        let c = family(a);
        let c = &c[c.iter().position(|x| *x != 0.0).unwrap()..];
        Ok((&Poly::new(c.iter().map(|x| x * c[0].signum()).collect())?).into())
    };
    let node = |&a: &f64| LocusNode::new(a, &find(&poly(a).unwrap(), &()).unwrap());
    let nodes: Vec<LocusNode> = values.iter().map(node).collect();
    critical(&nodes, |a| poly(a).map(NodePoly::Poly), &()).unwrap()
}

/// W = K/p² со скоростной связью G = A/(Tp + 1): при A = 0 пара стоит на оси, и с неё
/// сетка начинается. Ответ — «граница на краю», какой бы стороной пару ни округлило.
/// BUG-014.
#[test]
fn m_k_114_a_pair_on_the_axis_at_the_edge() {
    for (k, r, t) in [
        (4.0, 2.48, 0.99),
        (8.15, 0.28, 1.02),
        (6.5, 1.8, 0.055),
        (1.5, 1.99, 0.12),
        (0.668, 2.15, 0.096),
        (7.7, 0.269, 0.977),
    ] {
        for (from, to) in [(0.0, 2.0), (-2.0, 0.0)] {
            for steps in [1, 10, 400] {
                // демпфирование растёт от нуля внутрь сетки
                let family = |a: f64| vec![t, 1.0 + r * a.abs(), r * k * t, r * k];
                let at = |i: i32| from + (to - from) * f64::from(i) / f64::from(steps);
                let values: Vec<f64> = (0..=steps).map(at).collect();
                let q = assembled(family, &values);
                let place = format!("{k} {r} {t} [{from}; {to}] {steps}: {q:?}");
                assert_eq!(q.first(), Err(Missing::BoundaryAtEdge), "{place}");
                let e = q.edge().unwrap();
                assert!(e.value == 0.0 && (e.omega - (r * k).sqrt()).abs() < 1e-12, "{place}");
                assert_eq!((q.events.len(), q.escapes.len()), (1, 0), "{place}");
                assert_eq!((q.unresolved.len(), q.undamped.len()), (0, 0), "{place}");
                // в узле пара на оси, внутри устойчива
                let (edge, inside) =
                    if from == 0.0 { (e.before, e.after) } else { (e.after, e.before) };
                assert_eq!((edge, inside), (count(0, 2), count(0, 0)), "{place}");
            }
        }
    }
    // Настоящее пересечение дальше от края остаётся, а край — не Kкр: пара уходит вправо
    // при A = 1, а при A = 0 стоит на оси
    let both = |a: f64| vec![1.0, a * (1.0 - a), 4.0];
    let q = assembled(both, &steps(0, 3));
    let e = q.first().unwrap();
    assert!((e.value - 1.0).abs() < 1e-12 && e.direction == Direction::Right, "{q:?}");
    assert_eq!(q.events.len(), 2, "{q:?}");
}

/// То же во внутреннем узле: событие одно, и стоит оно в узле, а не рядом с ним.
/// R-bug010-10.
#[test]
fn m_k_114_a_pair_on_the_axis_at_an_inner_node() {
    let coefficients = [
        (6.75, 2.8, 0.0809),
        (4.0, 2.48, 0.99),
        (8.15, 0.28, 1.02),
        (6.5, 1.8, 0.055),
        (0.668, 2.15, 0.096),
    ];
    let grids: [(i32, f64); 3] = [(5, 1.0), (100, 0.01), (1, 0.7)];
    for (k, g, t) in coefficients {
        for (half, step) in grids {
            let values: Vec<f64> = (-half..=half).map(|i| f64::from(i) * step).collect();
            // K/p² и R = A со скоростной связью: при A = 0 двойной нуль, корни сходятся к
            // нему с вещественной оси и расходятся парой влево
            let zero = |a: f64| vec![t, 1.0 + g * a, a * k * t, a * k];
            // K/p² и связь A/(Tp + 1): пара ±jω проходит ось справа налево
            let pair = |a: f64| vec![t, 1.0 + g * a, g * k * t, g * k];
            // пара выходит на ось и возвращается
            let touch = |a: f64| vec![t, 1.0 + g * a.abs(), g * k * t, g * k];
            let check = |q: Critical, omega: f64, way, before, after| {
                let [e] = q.events[..] else { panic!("{k} {g} {t} {half}: {q:?}") };
                assert!(e.value == 0.0 && (e.omega - omega).abs() < 1e-12, "{k} {g} {t} {e:?}");
                assert_eq!((e.direction, e.before, e.after), (way, before, after), "{k} {g} {t}");
                assert_eq!((q.unresolved.len(), q.escapes.len()), (0, 0), "{q:?}");
            };
            let omega = (g * k).sqrt();
            check(assembled(zero, &values), 0.0, Direction::Left, count(1, 0), count(0, 0));
            check(assembled(pair, &values), omega, Direction::Left, count(2, 0), count(0, 0));
            // на мелком шаге от касания не отличить два близких перехода: там решает общий
            // поиск
            if step > 0.1 {
                check(assembled(touch, &values), omega, Direction::Touch, count(0, 0), count(0, 0));
            }
        }
    }
}

/// Медленная пара рядом с узлом почти на оси, но пересечение не в нём. Место события —
/// точное, к узлу его не притягивает.
#[test]
fn m_k_114_a_slow_pair_keeps_its_own_place() {
    for shift in [3e-11, 4e-13, -2e-10] {
        // Re = 0,01·(A − 2 − shift)
        let at = 2.0 + shift;
        let family = move |a: f64| {
            let s = 0.01 * (a - at);
            product(&[vec![1.0, -2.0 * s, s * s + 9.0], vec![1.0, 1.5]])
        };
        let q = assembled(family, &steps(0, 4));
        let [e] = q.events[..] else { panic!("{shift}: {q:?}") };
        assert!((e.value - at).abs() < 2e-14, "{shift}: {e:?}");
        assert_eq!((e.before, e.after), (count(0, 0), count(2, 0)));
    }
}

/// W = K/p² и постоянная времени A от нуля: при A = 0 пара стоит на оси, и там же растёт
/// порядок — корень приходит из бесконечности. Граница всё равно на краю. R-bug010-3.
#[test]
fn m_k_114_a_pair_at_the_edge_where_the_order_grows() {
    for family in [
        (|a: f64| vec![a, 1.0, 0.0, 0.791]) as Family,
        |a: f64| vec![a, 1.36, 7.62 * a, 7.62],
        |a: f64| vec![a, 1.0, 0.0, 6.696],
    ] {
        for values in [steps(0, 5), (0..=100).map(|k| 0.05 * f64::from(k)).collect()] {
            let q = assembled(family, &values);
            assert_eq!(q.first(), Err(Missing::BoundaryAtEdge), "{q:?}");
            assert_eq!((q.edge().unwrap().value, q.events.len()), (0.0, 1), "{q:?}");
            assert_eq!((q.unresolved.len(), q.undamped.len()), (0, 0), "{q:?}");
        }
    }
}

/// При A = 0 порядок падает сразу на два: через бесконечность уходит пара. Место события —
/// сам узел, и оно определено.
#[test]
fn m_k_114_the_order_drops_by_two() {
    let q = assembled(|a| vec![-17.0 * a, a, 2.0 * a - 1.1], &steps(-3, 3));
    let [e] = q.escapes[..] else { panic!("{q:?}") };
    assert_eq!((e.value, e.before.right, e.after.right), (0.0, 1, 2));
    let [e] = q.events[..] else { panic!("{q:?}") };
    assert!((e.value - 0.55).abs() < 1e-15 && e.omega == 0.0, "{e:?}");
    assert!(q.unresolved.is_empty(), "{q:?}");
}

/// Старший и свободный коэффициенты меняют знак в одном шаге, а набор знаков на краях
/// сетки тот же: сборка меняет знак всего многочлена. R-bug010-2.
#[test]
fn m_k_114_escape_and_zero_in_one_step() {
    let family = |a: f64| vec![30.0 * a - 16.0, -2.5 - 1.2 * a, 4.4 - 6.0 * a];
    for values in [
        (-5..=5).map(|k| 2.0 * f64::from(k)).collect::<Vec<_>>(),
        (0..=5).map(|k| 2.0 * f64::from(k)).collect(),
        (-10..=10).map(f64::from).collect(),
    ] {
        let q = assembled(family, &values);
        let [e] = q.events[..] else { panic!("{values:?} {q:?}") };
        assert!((e.value - 4.4 / 6.0).abs() < 1e-12 && e.omega == 0.0, "{e:?}");
        let [e] = q.escapes[..] else { panic!("{values:?} {q:?}") };
        assert!((e.value - 16.0 / 30.0).abs() < 1e-12, "{e:?}");
        assert!(q.unresolved.is_empty(), "{q:?}");
    }
    // порядок 1: оба знака меняются вместе, и по знакам не видно ничего
    let first = |a: f64| vec![a - 0.3, 0.7 - a];
    let q = assembled(first, &steps(-2, 3));
    assert_eq!((q.events.len(), q.escapes.len(), q.unresolved.len()), (1, 1, 0), "{q:?}");
}

/// Группа корней: скорости у неё нет, и судить приходится по форме поворота. Коэффициенты
/// двоичные, поэтому пара кратности 2 — точно двойная.
#[test]
fn m_k_114_a_double_pair_turns_at_the_axis() {
    let shape = |top: f64| {
        move |a: f64| {
            let s = top - 0.25 * (a - 2.5) * (a - 2.5);
            let pair: Bounded = (&Poly::new(vec![1.0, -2.0 * s, s * s + 4.0])?).into();
            Ok::<_, Error>(NodePoly::Poly(pair.mul(&pair)?))
        }
    };
    let run = |top: f64| {
        let system = shape(top);
        let node = |k: i32| {
            let NodePoly::Poly(d) = system(f64::from(k)).unwrap() else { panic!() };
            LocusNode::new(f64::from(k), &find(&d, &()).unwrap())
        };
        critical(&(0..6).map(node).collect::<Vec<_>>(), system, &()).unwrap()
    };
    let q = run(0.000_976_562_5);
    assert!(q.events.len() >= 2 || !q.unresolved.is_empty(), "{q:?}");
    let q = run(-0.000_976_562_5);
    assert_eq!((q.events.len(), q.unresolved.len()), (0, 0), "{q:?}");
}
