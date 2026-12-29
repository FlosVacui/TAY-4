//! История сигналов для точного запаздывания: метод шагов (М-F-010).
//!
//! Участок хранит значения каждого сигнала в пяти узлах θ = 0, ¼, ½, ¾, 1.
//! Разрывы сигнала записаны отдельно, со своим порядком: 0 — скачок значения,
//! k — скачок k-й производной. Читатель запаздывания помнит, какой разрыв уже
//! пришёл, а какой ещё нет, и зажимает время запроса между ними. Поэтому
//! округление t − τ не может вернуть значение с чужой стороны скачка.

use std::collections::VecDeque;

use super::Delay;
use crate::error::{Error, Result};
use crate::poly::RBig;

/// Наименьшая ёмкость кольца выходных интервалов. М-F-010.
pub const RING_MIN: u64 = 1024;
/// Наибольшая ёмкость кольца выходных интервалов. М-F-010.
pub const RING_MAX: u64 = 2_000_000;

/// Старший порядок разрыва, на котором шаг ещё делится. Скачок k-й производной
/// входа — это скачок (k + 1)-й производной состояния; пятому порядку метода
/// мешают порядки производной состояния до пятого.
pub(super) const MAX_LEVEL: u8 = 4;

/// Целое, ближайшее к num/den; при равенстве — чётное. М-F-002.
///
/// Дроби точные: ни порог половины, ни сама величина не округляются.
///
/// # Errors
/// [`Error::DivisionByZero`] при den = 0; [`Error::OutOfDomain`], если отношение
/// отрицательно или больше 2⁶⁴ − 1.
pub fn round_ratio(num: &RBig, den: &RBig) -> Result<u64> {
    if den.is_zero() {
        return Err(Error::DivisionByZero);
    }
    let q = num / den;
    if q < RBig::ZERO {
        return Err(Error::OutOfDomain);
    }
    let floor = q.floor();
    let twice = (q - RBig::from(floor.clone())) * RBig::from(2);
    let low = u64::try_from(&floor).map_err(|_| Error::OutOfDomain)?;
    let up = twice > RBig::ONE || (twice == RBig::ONE && low % 2 == 1);
    low.checked_add(up.into()).ok_or(Error::OutOfDomain)
}

/// Ёмкость кольца выходных интервалов C_h = max(1024, D + 2),
/// D = RoundEven(max τ/h_в). М-F-010.
///
/// Проверка до выделения памяти: сама история [`super::Dopri5`] ограничена
/// байтами ([`super::Options::max_bytes`]).
///
/// # Errors
/// [`Error::DelayTooLong`], если C_h > 2 000 000; ошибки [`round_ratio`].
pub fn output_ring(max_tau: &RBig, step: &RBig) -> Result<u64> {
    let d = round_ratio(max_tau, step)?;
    let ring = d.saturating_add(2).max(RING_MIN);
    if ring > RING_MAX { Err(Error::DelayTooLong) } else { Ok(ring) }
}

/// Очередь разрывов одного сигнала.
#[derive(Clone, Debug, Default)]
struct Breaks {
    /// Номер первого хранимого разрыва.
    base: usize,
    list: VecDeque<(f64, u8)>,
}

/// Состояние чтения одного запаздывающего входа.
#[derive(Clone, Debug)]
pub(super) struct Reader {
    pub(super) delay: Delay,
    /// Участок, с которого начинается поиск.
    cursor: usize,
    /// Первый ещё не пришедший разрыв.
    next: usize,
    /// Момент последнего пришедшего разрыва.
    lo: f64,
    /// Пришло ли начало истории: до него сигнал равен нулю.
    started: bool,
}

impl Reader {
    pub(super) fn new(delay: Delay) -> Self {
        Self { delay, cursor: 0, next: 0, lo: 0.0, started: false }
    }
}

#[derive(Clone, Debug)]
pub(super) struct History {
    stride: usize,
    /// Номер первого хранимого участка.
    base: usize,
    /// Участки подряд: t0, t1, пять значений каждого сигнала.
    data: VecDeque<f64>,
    breaks: Vec<Breaks>,
    max_bytes: usize,
}

impl History {
    pub(super) fn new(signals: usize, max_bytes: usize) -> Self {
        Self {
            stride: 2 + 5 * signals,
            base: 0,
            data: VecDeque::new(),
            breaks: vec![Breaks::default(); signals],
            max_bytes,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.data.len() / self.stride
    }

    /// Память участков и разрывов.
    pub(super) fn bytes(&self) -> usize {
        self.data.len() * size_of::<f64>()
            + self.breaks.iter().map(|b| b.list.len() * size_of::<(f64, u8)>()).sum::<usize>()
    }

    /// Номер за последним участком.
    fn end(&self) -> usize {
        self.base + self.len()
    }

    fn field(&self, segment: usize, i: usize) -> f64 {
        self.data[(segment - self.base) * self.stride + i]
    }

    /// Записать участок [t0; t1]; `values` — по пять чисел на сигнал.
    pub(super) fn push(&mut self, t0: f64, t1: f64, values: &[f64]) -> Result<()> {
        if (self.data.len() + self.stride) * size_of::<f64>() > self.max_bytes {
            return Err(Error::HistoryMemory);
        }
        self.data.try_reserve(self.stride).map_err(|_| Error::HistoryMemory)?;
        self.data.extend([t0, t1]);
        self.data.extend(values);
        Ok(())
    }

    /// Записать разрыв сигнала; разрывы выше [`MAX_LEVEL`] шаг не делят.
    pub(super) fn push_break(&mut self, signal: usize, t: f64, level: u8) -> Result<()> {
        if level <= MAX_LEVEL {
            let list = &mut self.breaks[signal].list;
            list.try_reserve(1).map_err(|_| Error::HistoryMemory)?;
            list.push_back((t, level));
        }
        Ok(())
    }

    fn pending(&self, r: &Reader) -> Option<(f64, u8)> {
        let b = &self.breaks[r.delay.signal];
        b.list.get(r.next - b.base).copied()
    }

    /// Момент прихода ближайшего разрыва.
    pub(super) fn arrival(&self, r: &Reader) -> Option<f64> {
        self.pending(r).map(|(t, _)| t + r.delay.tau)
    }

    /// Принять разрывы, пришедшие не позже `until`; наименьший порядок из них.
    pub(super) fn arrive(&self, r: &mut Reader, until: f64) -> Option<u8> {
        let mut level = None;
        while let Some((t, k)) = self.pending(r) {
            if t + r.delay.tau > until {
                break;
            }
            level = Some(level.map_or(k, |l: u8| l.min(k)));
            r.lo = t;
            r.started = true;
            r.next += 1;
        }
        if level.is_some() {
            while r.cursor + 1 < self.end() && self.field(r.cursor, 1) <= r.lo {
                r.cursor += 1;
            }
        }
        level
    }

    /// Подвинуть читателя: запросов раньше `t` больше не будет.
    pub(super) fn advance(&self, r: &mut Reader, t: f64) {
        if !r.started {
            return;
        }
        let hi = self.pending(r).map_or(f64::INFINITY, |(t, _)| t);
        let s = t - r.delay.tau;
        while r.cursor + 1 < self.end() {
            let t1 = self.field(r.cursor, 1);
            if t1 > s || t1 >= hi {
                break;
            }
            r.cursor += 1;
        }
    }

    /// Освободить участки и разрывы, которые не нужны ни одному читателю.
    pub(super) fn prune(&mut self, readers: &[Reader]) {
        let first = readers.iter().map(|r| r.cursor).min().unwrap_or(self.base);
        self.data.drain(..(first - self.base) * self.stride);
        self.base = first;
        for (s, b) in self.breaks.iter_mut().enumerate() {
            let used = readers.iter().filter(|r| r.delay.signal == s).map(|r| r.next).min();
            let keep = used.unwrap_or(b.base + b.list.len());
            b.list.drain(..keep - b.base);
            b.base = keep;
        }
    }

    /// Первый участок не раньше `from`, который кончается не раньше `s`; иначе —
    /// последний. Обычно он рядом, но крутой сигнал записан тысячами участков, и один
    /// шаг проходит их все: перебор стоил бы квадрат их числа.
    fn segment_at(&self, from: usize, s: f64) -> usize {
        const NEAR: usize = 8;
        let last = self.end() - 1;
        let mut i = from;
        while i < last && s > self.field(i, 1) {
            i += 1;
            if i - from == NEAR {
                let (mut lo, mut hi) = (i, last);
                while lo < hi {
                    let m = lo + (hi - lo) / 2;
                    (lo, hi) = if s > self.field(m, 1) { (m + 1, hi) } else { (lo, m) };
                }
                return lo;
            }
        }
        i
    }

    /// Значение запаздывающего входа в момент `t`. Сторона у разрыва следует из
    /// того, пришёл он или нет.
    pub(super) fn read(&self, r: &Reader, t: f64) -> f64 {
        let last = self.end();
        if !r.started || r.cursor >= last {
            return 0.0;
        }
        let hi = self.pending(r).map_or(self.field(last - 1, 1), |(t, _)| t);
        let s = (t - r.delay.tau).max(r.lo).min(hi);
        let i = self.segment_at(r.cursor, s);
        let (t0, t1) = (self.field(i, 0), self.field(i, 1));
        let at = 2 + 5 * r.delay.signal;
        let v = [0, 1, 2, 3, 4].map(|j| self.field(i, at + j));
        // Выход реле между переключениями: считать нечего.
        if v.iter().all(|x| *x == v[0]) {
            return v[0];
        }
        interpolate(|j| v[j], (s - t0) / (t1 - t0))
    }

    /// Границы участков истории, которые читатель проходит внутри (t0; t1).
    pub(super) fn joints(&self, r: &Reader, t0: f64, t1: f64, out: &mut Vec<f64>) {
        if !r.started {
            return;
        }
        for i in r.cursor..self.end() {
            let t = self.field(i, 1) + r.delay.tau;
            if t >= t1 {
                break;
            }
            if t > t0 {
                out.push(t);
            }
        }
    }
}

/// Веса Лагранжа пяти равноотстоящих узлов в точке x — для заранее известных
/// точек. Для произвольных — [`interpolate`]: она точнее рядом с узлом.
pub(super) const fn lagrange(x: f64) -> [f64; 5] {
    let mut out = [1.0; 5];
    let mut j = 0;
    while j < 5 {
        let mut m = 0;
        while m < 5 {
            if m != j {
                out[j] *= (4.0 * x - m as f64) / (j as f64 - m as f64);
            }
            m += 1;
        }
        j += 1;
    }
    out
}

/// Многочлен Лагранжа по пяти равноотстоящим узлам, барицентрическая форма.
pub(super) fn interpolate(value: impl Fn(usize) -> f64, theta: f64) -> f64 {
    const W: [f64; 5] = [1.0, -4.0, 6.0, -4.0, 1.0];
    let x = 4.0 * theta;
    let (mut num, mut den) = (0.0, 0.0);
    for (j, w) in W.into_iter().enumerate() {
        let d = x - j as f64;
        // Ближе этого частное w/d могло бы переполниться.
        if d.abs() < 1e-290 {
            return value(j);
        }
        let q = w / d;
        num += q * value(j);
        den += q;
    }
    num / den
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(x: f64) -> RBig {
        RBig::try_from(x).unwrap()
    }

    fn ratio(a: i64, b: u64) -> RBig {
        RBig::from_parts(a.into(), b.into())
    }

    #[test]
    fn m_f_002_rounding_half_to_even() {
        let r = |a, b, c, d| round_ratio(&ratio(a, b), &ratio(c, d)).unwrap();
        // Десятичные операнды точны: 0,35/0,1 = 3,5 → 4; 0,25/0,1 = 2,5 → 2.
        assert_eq!(r(35, 100, 1, 10), 4);
        assert_eq!(r(1035 - 1000, 100, 1, 10), 4);
        assert_eq!(r(25, 100, 1, 10), 2);
        assert_eq!((r(0, 1, 1, 10), r(5, 100, 1, 10), r(15, 100, 1, 10)), (0, 0, 2));
        assert_eq!((r(249, 1000, 1, 10), r(251, 1000, 1, 10)), (2, 3));
        // 0,35 в f64 меньше 0,35: половины уже нет.
        assert_eq!(round_ratio(&q(0.35), &q(0.1)).unwrap(), 3);
        assert_eq!(round_ratio(&q(1.0), &q(0.0)), Err(Error::DivisionByZero));
        assert_eq!(round_ratio(&q(-1.0), &q(1.0)), Err(Error::OutOfDomain));
        assert_eq!(round_ratio(&q(1e300), &q(1.0)), Err(Error::OutOfDomain));
        let top = RBig::from(u64::MAX);
        assert_eq!(round_ratio(&top, &RBig::ONE).unwrap(), u64::MAX);
        assert_eq!(round_ratio(&(top + ratio(1, 2)), &RBig::ONE), Err(Error::OutOfDomain));
    }

    #[test]
    fn m_f_010_ring_capacity() {
        let ring = |d: u32| output_ring(&RBig::from(d), &RBig::ONE);
        assert_eq!(output_ring(&ratio(35, 1000), &ratio(1, 10)), Ok(1024));
        assert_eq!((ring(1022), ring(1023)), (Ok(1024), Ok(1025)));
        assert_eq!(ring(1_999_998), Ok(2_000_000));
        assert_eq!(ring(1_999_999), Err(Error::DelayTooLong));
        assert_eq!(output_ring(&RBig::from(u64::MAX), &RBig::ONE), Err(Error::DelayTooLong));
    }

    #[test]
    fn m_f_010_interpolant_reproduces_quartics() {
        let f = |x: f64| 2.0 + x * (-3.0 + x * (0.5 + x * (4.0 - 7.0 * x)));
        for i in 0..=64 {
            let x = f64::from(i) / 64.0;
            let v = interpolate(|j| f(j as f64 / 4.0), x);
            assert!((v - f(x)).abs() < 2e-15, "{x}: {v}");
        }
        // Готовые веса дают то же самое.
        for x in [0.125, 0.309_017, 0.69, 0.75] {
            let v: f64 =
                lagrange(x).iter().zip([0.0, 0.25, 0.5, 0.75, 1.0]).map(|(w, t)| w * f(t)).sum();
            assert!((v - f(x)).abs() < 2e-15, "{x}: {v}");
        }
        assert_eq!(lagrange(0.25), [0.0, 1.0, 0.0, 0.0, 0.0].map(|w: f64| w));
        // Узел возвращается ровно, соседнее с ним число — без переполнения.
        assert_eq!(interpolate(|j| [0.1, 0.2, 0.3, 0.7, 0.9][j], 0.75), 0.7);
        assert_eq!(interpolate(|j| [0.1, 0.2, 0.3, 0.7, 0.9][j], 5e-324), 0.1);
    }

    fn filled() -> (History, Reader) {
        // Сигнал 0: на [0; 1] равен t, в t = 1 прыгает на 10 и дальше 10 + t.
        let mut h = History::new(1, 1 << 20);
        h.push_break(0, 0.0, 1).unwrap();
        for (a, b, c) in [(0.0, 0.5, 0.0), (0.5, 1.0, 0.0), (1.0, 1.5, 10.0), (1.5, 2.0, 10.0)] {
            if a == 1.0 {
                h.push_break(0, 1.0, 0).unwrap();
            }
            let v: Vec<f64> = (0..5).map(|j| c + a + (b - a) * f64::from(j) / 4.0).collect();
            h.push(a, b, &v).unwrap();
        }
        (h, Reader::new(Delay { signal: 0, tau: 0.3, direct: false }))
    }

    #[test]
    fn m_f_010_segment_search_equals_a_walk() {
        let mut h = History::new(1, 1 << 20);
        for i in 0..100 {
            // Участки разной длины, есть и пустые
            let end = |i: i32| f64::from(i / 3 * 3) + f64::from(i % 3).min(1.0) * 0.5;
            h.push(end(i), end(i + 1), &[0.0; 5]).unwrap();
        }
        for from in [0, 1, 50, 95, 99] {
            for j in -4..420 {
                let s = f64::from(j) / 4.0;
                let walk = (from..99).find(|&i| s <= h.field(i, 1)).unwrap_or(99);
                assert_eq!(h.segment_at(from, s), walk, "{from} {s}");
            }
        }
    }

    #[test]
    fn m_f_010_one_sided_reads_at_a_jump() {
        let (h, mut r) = filled();
        assert_eq!(h.read(&r, 0.4), 0.0);
        assert_eq!(h.arrival(&r), Some(0.3));
        assert_eq!(h.arrive(&mut r, 0.2), None);
        assert_eq!(h.arrive(&mut r, 0.3), Some(1));
        assert_eq!(h.read(&r, 0.3), 0.0);
        assert!((h.read(&r, 0.9) - 0.6).abs() < 1e-15);
        // До прихода скачка t − τ за ним зажимается слева, после — справа.
        assert_eq!(h.arrival(&r), Some(1.3));
        for t in [1.3, 1.3 + 1e-15] {
            assert_eq!(h.read(&r, t), 1.0);
        }
        h.advance(&mut r, 1.3);
        assert_eq!(h.read(&r, 1.3), 1.0);
        assert_eq!(h.arrive(&mut r, 1.3), Some(0));
        for t in [1.3 - 1e-15, 1.3] {
            assert_eq!(h.read(&r, t), 11.0);
        }
        assert_eq!(h.read(&r, 2.3), 12.0);
        // Дальше последнего участка истории нет.
        assert_eq!(h.read(&r, 9.0), 12.0);
    }

    #[test]
    fn m_f_010_prune_keeps_what_is_needed() {
        let (mut h, mut r) = filled();
        h.prune(std::slice::from_ref(&r));
        assert_eq!(h.len(), 4);
        // Четыре участка по семь чисел и два разрыва по 16 байт.
        assert_eq!(h.bytes(), 4 * 56 + 2 * 16);
        h.arrive(&mut r, 0.3);
        h.advance(&mut r, 1.0);
        h.prune(std::slice::from_ref(&r));
        assert_eq!((h.len(), h.base), (3, 1));
        assert!((h.read(&r, 1.0) - 0.7).abs() < 1e-15);
        h.arrive(&mut r, 1.3);
        h.advance(&mut r, 1.9);
        h.prune(std::slice::from_ref(&r));
        assert_eq!((h.len(), h.breaks[0].base, h.breaks[0].list.len()), (1, 2, 0));
        assert!((h.read(&r, 1.9) - 11.6).abs() < 1e-14);
    }

    #[test]
    fn m_f_010_memory_limit() {
        let mut h = History::new(2, 3 * 12 * 8);
        for i in 0..3 {
            h.push(f64::from(i), f64::from(i + 1), &[0.0; 10]).unwrap();
        }
        assert_eq!(h.push(3.0, 4.0, &[0.0; 10]), Err(Error::HistoryMemory));
        assert_eq!(h.len(), 3);
    }

    #[test]
    fn m_f_010_joints_inside_a_step() {
        let (h, mut r) = filled();
        let mut out = vec![];
        h.joints(&r, 0.0, 9.0, &mut out);
        assert!(out.is_empty());
        h.arrive(&mut r, 0.3);
        h.joints(&r, 0.8, 1.8, &mut out);
        assert_eq!(out, [1.3]);
    }
}
