//! Что процессу нужно знать о воздействии сверх его значений: постоянно ли оно
//! между фронтами, как быстро меняется и как велики его слагаемые (М-F-006,
//! М-F-013, М-F-015).

use tay4_core::math::exp;

use crate::signal::Signal;

/// Показатель, после которого 1 − e^(−x) в f64 — ровно единица.
const SETTLED: f64 = 38.0;

/// Закон воздействия между фронтами.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Drive {
    /// Постоянно: уровень меняется только на фронте.
    Level,
    /// a₀ + a₁t + a₂t², в том числе с ограничением.
    Square([f64; 3]),
    /// Наклон a с момента t₁.
    Ramp { slope: f64, start: f64 },
    /// a(1 − e^(−bt)).
    Rise { a: f64, b: f64 },
    /// Три гармоники (A, ω, φ).
    Waves([[f64; 3]; 3]),
}

impl Drive {
    pub(crate) fn new(signal: &Signal) -> Self {
        let p = signal.params().map(|s| s.value());
        match signal.kind() {
            1 if p[1] != 0.0 || p[2] != 0.0 => Self::Square([p[0], p[1], p[2]]),
            2 if p[0] != 0.0 && p[1] != 0.0 => Self::Rise { a: p[0], b: p[1] },
            3 => Self::Waves([[p[0], p[1], p[2]], [p[3], p[4], p[5]], [p[6], p[7], p[8]]]),
            7 => Self::Ramp { slope: p[0], start: p[1] },
            _ => Self::Level,
        }
    }

    pub(crate) fn is_level(&self) -> bool {
        matches!(self, Self::Level)
    }

    /// Момент, с которого экспонента типа 2 в f64 уже неотличима от постоянной.
    /// Дальше она шаг не ограничивает.
    pub(crate) fn settled(&self) -> f64 {
        match self {
            Self::Rise { b, .. } if *b > 0.0 => SETTLED / b,
            _ => f64::INFINITY,
        }
    }

    /// Наибольшая частота закона после момента `t`, рад/с; ноль — многочлен.
    /// М-F-013.
    pub(crate) fn omega(&self, t: f64) -> f64 {
        match self {
            Self::Waves(w) => w.iter().filter(|w| w[0] != 0.0).fold(0.0, |a, w| a.max(w[1].abs())),
            Self::Rise { b, .. } if t < self.settled() => b.abs(),
            _ => 0.0,
        }
    }

    /// Граница |i⁽ⁿ⁾| на [t0; t1] для части, которая не многочлен: n = 5 — для
    /// самого воздействия, n = 6 — для его скорости. М-F-015.
    pub(crate) fn bound(&self, n: i32, t0: f64, t1: f64) -> f64 {
        let power = |x: f64| (0..n).fold(1.0, |a, _| a * x.abs());
        match self {
            Self::Waves(w) => w.iter().map(|w| w[0].abs() * power(w[1])).sum(),
            Self::Rise { a, b } if t0 < self.settled() => {
                a.abs() * power(*b) * exp(-b * t0).max(exp(-b * t1))
            }
            _ => 0.0,
        }
    }

    /// Сумма модулей слагаемых в момент `t`: по ней считается округление.
    /// `level` — текущее значение. М-F-015, `tolerances.md`, 5.1.
    pub(crate) fn size(&self, t: f64, level: f64) -> f64 {
        match self {
            Self::Level => level.abs(),
            Self::Square([a, b, c]) => a.abs() + (b.abs() + c.abs() * t) * t,
            Self::Ramp { slope, start } => slope.abs() * (t + start.abs()),
            Self::Rise { a, b } => a.abs() * (1.0 + exp(-b * t)),
            Self::Waves(w) => w.iter().map(|w| w[0].abs() * phase(w, t)).sum(),
        }
    }

    /// То же для скорости.
    pub(crate) fn slope_size(&self, t: f64) -> f64 {
        match self {
            Self::Level => 0.0,
            Self::Square([_, b, c]) => b.abs() + 2.0 * c.abs() * t,
            Self::Ramp { slope, .. } => slope.abs(),
            Self::Rise { a, b } => (a * b).abs() * exp(-b * t),
            Self::Waves(w) => w.iter().map(|w| (w[0] * w[1]).abs() * phase(w, t)).sum(),
        }
    }
}

fn phase(w: &[f64; 3], t: f64) -> f64 {
    1.0 + w[1].abs() * t + w[2].abs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheme::Position::InF;
    use crate::testing::process;

    fn drive(kind: u8, p: &[&str]) -> Drive {
        let m = process(&[(crate::Position::W, 3, &["1", "1"]), (InF, kind, p)]).unwrap();
        Drive::new(m.signal(InF).unwrap())
    }

    #[test]
    fn kinds_and_frequencies() {
        for (kind, p) in [
            (1, &["3"][..]),
            (2, &["0", "1"]),
            (2, &["1", "0"]),
            (4, &["1", "2"]),
            (5, &["1", "2"]),
            (6, &["1", "2"]),
            (8, &["1", "2"]),
            (9, &["1", "2", "3"]),
            (10, &["1", "2", "3"]),
        ] {
            let d = drive(kind, p);
            assert!(d.is_level(), "{kind} {p:?}");
            assert_eq!((d.omega(0.0), d.bound(5, 0.0, 1.0), d.slope_size(1.0)), (0.0, 0.0, 0.0));
            assert_eq!((d.size(1.0, -7.0), d.settled()), (7.0, f64::INFINITY));
        }
        // Частота — наибольшая среди гармоник с ненулевой амплитудой
        let d = drive(3, &["1", "2", "0.5", "0", "90", "0", "-3", "-5", "1"]);
        assert_eq!((d.is_level(), d.omega(1e9)), (false, 5.0));
        assert_eq!(
            (d.bound(5, 0.0, 9.0), d.bound(6, 0.0, 9.0)),
            (32.0 + 3.0 * 3125.0, 64.0 + 3.0 * 15625.0)
        );
        assert_eq!(d.size(2.0, 0.0), 1.0 * (1.0 + 4.0 + 0.5) + 3.0 * (1.0 + 10.0 + 1.0));
        assert_eq!(d.slope_size(2.0), 2.0 * 5.5 + 15.0 * 12.0);
        let d = drive(1, &["-1", "2", "-3"]);
        assert_eq!((d.size(3.0, 0.0), d.slope_size(3.0), d.omega(0.0)), (34.0, 20.0, 0.0));
        assert!(!drive(1, &["1", "0", "1"]).is_level() && !drive(1, &["1", "1"]).is_level());
        let d = drive(7, &["-2", "3"]);
        assert_eq!((d.size(4.0, 0.0), d.slope_size(4.0), d.bound(5, 0.0, 9.0)), (14.0, 2.0, 0.0));
    }

    #[test]
    fn exponent_settles() {
        let d = drive(2, &["-2", "4"]);
        assert_eq!((d.settled(), d.omega(0.0), d.omega(9.5)), (9.5, 4.0, 0.0));
        // Дальше 1 − e^(−bt) в f64 — ровно единица
        assert_eq!(-tay4_core::math::expm1(-SETTLED), 1.0);
        assert_eq!((d.bound(5, 0.0, 1.0), d.bound(5, 9.5, 10.0)), (2048.0, 0.0));
        assert_eq!((d.size(0.0, 0.0), d.slope_size(0.0)), (4.0, 8.0));
        // Растущая экспонента не устанавливается; граница — по правому концу
        let d = drive(2, &["1", "-1"]);
        assert_eq!((d.settled(), d.omega(99.0)), (f64::INFINITY, 1.0));
        assert_eq!(d.bound(5, 0.0, 2.0), exp(2.0));
        assert_eq!((d.size(2.0, 0.0), d.slope_size(2.0)), (1.0 + exp(2.0), exp(2.0)));
    }
}
