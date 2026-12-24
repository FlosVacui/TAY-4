//! Колебания в конце процесса: установились ли, полуразмах, среднее, частота
//! (R-4.3c-30, R-4.3c-31).
//!
//! Процесс приближается к циклу геометрически: разности размахов соседних периодов
//! убывают в q раз. По двум последним видно, сколько ещё осталось до предела:
//! d·q/(1 − q). Близости двух соседних периодов мало: у медленного затухания она
//! любая, но разности там не убывают, и остаток велик.

use core::f64::consts::PI;

use tay4_core::quality::Model;

/// Колебания, какими они видны в конце кривой.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Swing {
    /// Колебаний в конце окна нет.
    None,
    /// Полных периодов меньше трёх: установились ли, не видно.
    Few,
    /// Ещё меняются: на сколько процентов размах изменился за последний период.
    Changing(f64),
    /// Установились: до предела осталось меньше [`REST`].
    Steady(Cycle),
}

/// Установившиеся колебания.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cycle {
    /// Полуразмах последнего периода.
    pub(super) amplitude: f64,
    /// Середина между его наибольшим и наименьшим значением.
    pub(super) mean: f64,
    pub(super) omega: f64,
    /// Начало последнего периода.
    pub(super) from: f64,
}

/// Сколько размаха может остаться до предела, доля.
const REST: f64 = 0.01;
/// Разности меньше этой доли размаха — ошибка счёта, а не ход процесса: у плотного
/// вывода и у вершины по трём узлам.
const NOISE: [f64; 2] = [1e-7, 1e-5];

/// Период: от подъёма через середину до следующего.
struct Period {
    from: f64,
    to: f64,
    high: f64,
    low: f64,
}

impl Period {
    fn amplitude(&self) -> f64 {
        (self.high - self.low) / 2.0
    }
}

/// Колебания кривой `t`, `y` после момента `since`, с которого воздействия постоянны.
/// `model` — плотный вывод: по нему вершины точнее узлов.
pub(super) fn swing(t: &[f64], y: &[f64], since: f64, model: Option<&dyn Model>) -> Swing {
    let start = t.partition_point(|&v| v < since);
    let (t, y) = (&t[start..], &y[start..]);
    let (Some(&first), Some(&end)) = (t.first(), t.last()) else { return Swing::None };
    // Середина — по последней трети: начало ещё переходное
    let late = t.partition_point(|&v| v < first + (end - first) * 2.0 / 3.0);
    let (low, high) = y[late..]
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
    if high - low <= 1e-6 * high.abs().max(low.abs()) {
        return Swing::None;
    }
    let middle = f64::midpoint(low, high);
    let ups: Vec<usize> = (1..y.len()).filter(|&k| y[k - 1] < middle && y[k] >= middle).collect();
    let at = |k: usize| crossing((t[k - 1], y[k - 1]), (t[k], y[k]), middle, model);
    let periods: Vec<Period> = ups
        .windows(2)
        .map(|w| Period {
            from: at(w[0]),
            to: at(w[1]),
            high: summit(t, y, w[0]..w[1], 1.0, model),
            low: -summit(t, y, w[0]..w[1], -1.0, model),
        })
        .collect();
    let Some(last) = periods.last() else { return Swing::None };
    // Последний подъём давно позади: колебания кончились
    let length = last.to - last.from;
    if end - last.to > 1.5 * length {
        return Swing::None;
    }
    let sizes: Vec<f64> = periods.iter().map(Period::amplitude).collect();
    let [.., a, b, c] = sizes[..] else { return Swing::Few };
    let before = sizes.len().checked_sub(4).map(|i| sizes[i]);
    let left = rest(before, [a, b, c], NOISE[usize::from(model.is_none())]);
    if left > REST || !approaches(&periods, left) {
        return Swing::Changing(100.0 * (c / b - 1.0));
    }
    let mean = f64::midpoint(last.high, last.low);
    Swing::Steady(Cycle { amplitude: c, mean, omega: 2.0 * PI / length, from: last.from })
}

/// Сколько размаха осталось до предела, доля: d·q/(1 − q). q берётся с запасом: если
/// он растёт, то вырастет ещё раз на столько же — так ведёт себя процесс у границы
/// области автоколебаний, где размах задерживается и уходит в ноль.
fn rest(before: Option<f64>, [a, b, c]: [f64; 3], noise: f64) -> f64 {
    let (first, second) = (b - a, c - b);
    if first.abs().max(second.abs()) <= noise * c {
        return 0.0;
    }
    let q = (second / first).abs();
    let old = before.map_or(q, |z| (first / (a - z)).abs());
    let q = if old.is_finite() { q.max(2.0 * q - old) } else { q };
    if q < 1.0 { second.abs() * q / (1.0 - q) / c } else { f64::INFINITY }
}

/// Столько последних периодов обязаны вести к одному пределу.
const CHECKED: usize = 8;

/// Идёт ли к пределу всё, а не только три последних размаха: у неправильных колебаний
/// и у удвоенного периода они бывают близки случайно. Расстояние до предела от периода
/// к периоду не растёт, пока оно больше [`REST`]; длина и середина уже не меняются.
fn approaches(periods: &[Period], left: f64) -> bool {
    let recent = &periods[periods.len().saturating_sub(CHECKED)..];
    let [.., b, c] = recent else { return false };
    let size = c.amplitude();
    let toward = (c.amplitude() - b.amplitude()).signum();
    let limit = size * (1.0 + toward * left);
    let far = |p: &Period| (p.amplitude() - limit).abs() / size;
    let closer = recent.windows(2).all(|w| far(&w[1]) <= REST || far(&w[1]) <= far(&w[0]));
    let length = |p: &Period| p.to - p.from;
    let middle = |p: &Period| f64::midpoint(p.high, p.low);
    closer
        && (length(b) - length(c)).abs() <= 2.0 * REST * length(c)
        && (middle(b) - middle(c)).abs() <= 2.0 * REST * size
}

/// Делений пополам: сотая доля секунды сводится до последних разрядов.
const HALVES: usize = 50;

/// Момент подъёма через `level` между двумя узлами.
fn crossing(
    (mut a, ya): (f64, f64),
    (mut b, yb): (f64, f64),
    level: f64,
    model: Option<&dyn Model>,
) -> f64 {
    let Some(model) = model else { return a + (b - a) * (level - ya) / (yb - ya) };
    for _ in 0..HALVES {
        let m = f64::midpoint(a, b);
        match model.at(m) {
            Some((y, _)) if y < level => a = m,
            Some(_) => b = m,
            None => break,
        }
    }
    b
}

/// Наибольшее `sign`·y на узлах `range`: между узлами — где меняет знак производная, а
/// без модели — вершина параболы по трём узлам.
fn summit(
    t: &[f64],
    y: &[f64],
    range: core::ops::Range<usize>,
    sign: f64,
    model: Option<&dyn Model>,
) -> f64 {
    let best = range.fold(0, |k: usize, i| if k == 0 || sign * y[i] > sign * y[k] { i } else { k });
    let top = sign * y[best];
    if best == 0 || best + 1 >= y.len() {
        return top;
    }
    let (left, right) = (sign * y[best - 1], sign * y[best + 1]);
    let Some(model) = model else {
        let bend = left - 2.0 * top + right;
        let tilt = right - left;
        return if bend < 0.0 { top - tilt * tilt / (8.0 * bend) } else { top };
    };
    let (mut a, mut b, mut found) = (t[best - 1], t[best + 1], top);
    for _ in 0..HALVES {
        let m = f64::midpoint(a, b);
        let Some((y, slope)) = model.at(m) else { break };
        found = found.max(sign * y);
        if sign * slope > 0.0 {
            a = m;
        } else {
            b = m;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use tay4_core::math::{cos, exp, sin};

    use super::*;

    /// Кривая формулой: значение и производная.
    struct Law<F>(F);
    impl<F: Fn(f64) -> (f64, f64)> Model for Law<F> {
        fn at(&self, t: f64) -> Option<(f64, f64)> {
            Some((self.0)(t))
        }
        fn steps(&self) -> &[f64] {
            &[]
        }
    }

    /// m + a(t)·sin ωt на [0; 50] с шагом 0,025; с моделью и по узлам.
    fn both(mean: f64, size: impl Fn(f64) -> (f64, f64), omega: f64) -> [Swing; 2] {
        let t: Vec<f64> = (0..=2000).map(|k| f64::from(k) / 40.0).collect();
        let law = Law(|t: f64| {
            let (a, slope) = size(t);
            let wave = slope * sin(omega * t) + a * omega * cos(omega * t);
            (mean + a * sin(omega * t), wave)
        });
        let y: Vec<f64> = t.iter().map(|&t| (law.0)(t).0).collect();
        [swing(&t, &y, 0.0, Some(&law)), swing(&t, &y, 0.0, None)]
    }

    /// Амплитуда — полуразмах, а середина названа отдельно: у 1 + 2·sin это 2 и 1.
    #[test]
    fn amplitude_is_half_the_swing() {
        for found in both(1.0, |t| (2.0 + 0.5 * exp(-t), -0.5 * exp(-t)), 0.9) {
            let Swing::Steady(c) = found else { panic!("{found:?}") };
            assert!((c.amplitude - 2.0).abs() < 1e-6 && (c.mean - 1.0).abs() < 1e-6, "{c:?}");
            assert!((c.omega - 0.9).abs() < 1e-4, "{c:?}");
        }
    }

    /// Соседние периоды почти равны, а колебания не установились: медленное затухание,
    /// медленный рост, и у самой границы — тоже.
    #[test]
    fn slow_decay_and_growth_are_not_cycles() {
        for rate in [-0.05, -0.01, -1e-3, -1e-4, 1e-4, 1e-3, 0.01, 0.05] {
            for found in both(0.0, |t| (exp(rate * t), rate * exp(rate * t)), 2.6) {
                let Swing::Changing(change) = found else { panic!("{rate}: {found:?}") };
                let want = 100.0 * (exp(rate * 2.0 * PI / 2.6) - 1.0);
                assert!((change / want - 1.0).abs() < 0.02, "{rate}: {change}, а нужно {want}");
            }
        }
    }

    /// Остаток до предела считается верно: порог — на 1 %.
    #[test]
    fn the_rest_is_estimated() {
        // a(t) = 1 + s·e^(−0,1t): за период 2π/2,6 разности убывают в 0,785 раза
        let size = |s: f64| move |t: f64| (1.0 + s * exp(-0.1 * t), -0.1 * s * exp(-0.1 * t));
        // К началу последнего периода остаётся примерно s·e^(−4,8)
        for (s, steady) in [(1.0, true), (-1.0, true), (1.6, false), (-1.6, false)] {
            let [found, _] = both(0.0, size(s), 2.6);
            assert_eq!(matches!(found, Swing::Steady(_)), steady, "{s}: {found:?}");
        }
        // Показатель растёт: размах задержался и вот-вот уйдёт
        let calm = rest(Some(1.040), [1.02, 1.01, 1.005], 0.0);
        let late = rest(Some(1.040), [1.02, 1.01, 1.003], 0.0);
        assert!((calm - 0.005 / 1.005).abs() < 1e-12, "{calm}");
        assert!((late - 0.007 * 9.0 / 1.003).abs() < 1e-12, "{late}");
        assert_eq!(rest(None, [1.0, 1.1, 1.21], 0.0), f64::INFINITY);
    }

    /// Размахи по периодам: у каждого свой, между ними — целые синусоиды.
    fn swings(sizes: &[f64]) -> Swing {
        let t: Vec<f64> = (0..=sizes.len() * 100).map(|k| k as f64 / 100.0).collect();
        let y: Vec<f64> = t
            .iter()
            .map(|&t| sizes[(t as usize).min(sizes.len() - 1)] * sin(2.0 * PI * t))
            .collect();
        swing(&t, &y, 0.0, None)
    }

    /// Три последних размаха похожи случайно, а прежние — нет: найдено счётом случайных
    /// схем с реле типов 4 и 6. Последнее число — неполный период в конце.
    #[test]
    fn irregular_oscillations_are_not_cycles() {
        for sizes in [
            [1.69, 3.31, 2.50, 1.41, 3.00, 1.70, 3.43, 3.40, 3.0],
            [0.6638, 0.6238, 0.6297, 0.6273, 0.6635, 0.6238, 0.6297, 0.6290, 0.6],
            [2.21, 2.08, 2.11, 1.79, 2.03, 2.07, 1.694, 1.70, 1.7],
        ] {
            let found = swings(&sizes);
            assert!(matches!(found, Swing::Changing(_)), "{sizes:?}: {found:?}");
        }
        // Сходится, хотя и через предел: 1 ± 0,1·0,4ᵏ
        let found = swings(&[1.1, 0.96, 1.016, 0.9936, 1.00256, 0.99898, 1.0]);
        assert!(matches!(found, Swing::Steady(_)), "{found:?}");
    }

    #[test]
    fn short_and_finished_oscillations() {
        // Два полных периода — рано судить
        for found in both(0.0, |_| (1.0, 0.0), 0.32) {
            assert_eq!(found, Swing::Few);
        }
        // Колебания кончились на двадцатой секунде
        let stop = |t: f64| (if t < 20.0 { 1.0 } else { 0.0 }, 0.0);
        assert_eq!(both(1.0, stop, 2.6)[1], Swing::None);
        assert_eq!(both(1.0, |_| (0.0, 0.0), 2.6), [Swing::None; 2]);
        // Кривая после последнего изменения воздействий пуста или коротка
        assert_eq!(swing(&[0.0, 1.0], &[0.0, 1.0], 5.0, None), Swing::None);
    }
}
