//! Мост интерфейса 2.4 к наброску ядра `spikes/core`.
//!
//! Один код для обеих оболочек: Tauri зовёт его командами (IPC), Electron —
//! через WASM (`shell-electron/wasm`) и N-API (`shell-electron/napi`).
//! Схема упрощена: разомкнутая система Wраз = R·W·H, каждый блок задан
//! коэффициентами числителя и знаменателя по убыванию степеней p.

use core_spike::dd::DD;
use core_spike::freq::Rational;
use core_spike::poly;

pub mod svg;

#[cfg(feature = "pdf")]
pub mod pdf;

/// Блок схемы: числитель и знаменатель (индекс 0 — старший коэффициент).
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub num: Vec<f64>,
    pub den: Vec<f64>,
}

/// Ошибка сборки системы (сообщение для строки состояния).
#[derive(Debug, Clone, PartialEq)]
pub struct BuildError(pub String);

fn trim(a: &[f64]) -> Vec<f64> {
    let s = a.iter().position(|&x| x != 0.0).unwrap_or(a.len());
    a[s..].to_vec()
}

/// Разомкнутая система Wраз = Π блоков в double-double.
pub fn open_loop(blocks: &[Block]) -> Result<(Vec<DD>, Vec<DD>), BuildError> {
    let mut num = vec![DD::ONE];
    let mut den = vec![DD::ONE];
    for (i, b) in blocks.iter().enumerate() {
        let n = trim(&b.num);
        let d = trim(&b.den);
        if n.is_empty() || d.is_empty() {
            return Err(BuildError(format!("блок {}: пустой числитель или знаменатель", i + 1)));
        }
        if n.iter().chain(d.iter()).any(|x| !x.is_finite()) {
            return Err(BuildError(format!("блок {}: нечисловой коэффициент", i + 1)));
        }
        num = poly::mul_dd(&num, &poly::to_dd(&n)).map_err(|e| BuildError(format!("{e:?}")))?;
        den = poly::mul_dd(&den, &poly::to_dd(&d)).map_err(|e| BuildError(format!("{e:?}")))?;
    }
    if num.len() > den.len() {
        return Err(BuildError("степень числителя больше степени знаменателя".into()));
    }
    Ok((num, den))
}

/// Подготовленная система: дробь ядра и её порядок.
pub struct System {
    pub rational: Rational,
    pub order: usize,
}

impl System {
    pub fn new(blocks: &[Block]) -> Result<System, BuildError> {
        let (n, d) = open_loop(blocks)?;
        let order = d.len() - 1;
        Ok(System { rational: Rational::new(&n, &d), order })
    }

    /// Частота i из n точек: логарифмическая сетка [wmin; wmax].
    pub fn omega(i: usize, n: usize, wmin: f64, wmax: f64) -> f64 {
        if n < 2 {
            return wmin;
        }
        let a = libm::log10(wmin);
        let b = libm::log10(wmax);
        libm::pow(10.0, a + (b - a) * (i as f64) / ((n - 1) as f64))
    }

    /// Частотные точки: массив 5n чисел — ω, L (дБ), φ (°), U, V подряд.
    pub fn freq(&self, n: usize, wmin: f64, wmax: f64) -> Vec<f64> {
        let mut out = vec![0.0; 5 * n];
        for i in 0..n {
            let w = Self::omega(i, n, wmin, wmax);
            let p = self.rational.point(w);
            out[i] = w;
            out[n + i] = p.l_db;
            out[2 * n + i] = p.phase_deg;
            out[3 * n + i] = p.u;
            out[4 * n + i] = p.v;
        }
        out
    }

    /// Запасы: [ωс, γ (°), ω180, Gm (дБ)]; NaN — пересечения нет на [wmin; wmax].
    /// Пересечения ищутся на сетке из `n` точек и уточняются делением пополам
    /// по lg ω (60 шагов).
    pub fn margins(&self, n: usize, wmin: f64, wmax: f64) -> [f64; 4] {
        let r = &self.rational;
        let l = |w: f64| r.point(w).l_db;
        let ph = |w: f64| r.phase(w) * (180.0 / core::f64::consts::PI);
        let wc = first_crossing(&l, 0.0, n, wmin, wmax);
        let w180 = first_crossing(&ph, -180.0, n, wmin, wmax);
        let gamma = if wc.is_nan() { f64::NAN } else { 180.0 + ph(wc) };
        let gm = if w180.is_nan() { f64::NAN } else { -l(w180) };
        [wc, gamma, w180, gm]
    }
}

fn first_crossing(f: &dyn Fn(f64) -> f64, level: f64, n: usize, wmin: f64, wmax: f64) -> f64 {
    let n = n.max(2);
    let mut w0 = System::omega(0, n, wmin, wmax);
    let mut f0 = f(w0) - level;
    for i in 1..n {
        let w1 = System::omega(i, n, wmin, wmax);
        let f1 = f(w1) - level;
        if f0 == 0.0 {
            return w0;
        }
        if f0.is_finite() && f1.is_finite() && (f0 > 0.0) != (f1 > 0.0) {
            // деление пополам по lg ω
            let (mut a, mut b) = (libm::log10(w0), libm::log10(w1));
            let mut fa = f0;
            for _ in 0..60 {
                let m = 0.5 * (a + b);
                let fm = f(libm::pow(10.0, m)) - level;
                if (fm > 0.0) == (fa > 0.0) {
                    a = m;
                    fa = fm;
                } else {
                    b = m;
                }
            }
            return libm::pow(10.0, 0.5 * (a + b));
        }
        w0 = w1;
        f0 = f1;
    }
    f64::NAN
}

/// Плоский вид схемы для WASM и N-API: [число блоков, (len, коэф…), (len, коэф…), …].
pub fn blocks_from_flat(a: &[f64]) -> Result<Vec<Block>, BuildError> {
    let bad = || BuildError("испорчен плоский массив схемы".into());
    let mut it = a.iter().copied();
    let nb = it.next().ok_or_else(bad)? as usize;
    let take = |it: &mut dyn Iterator<Item = f64>| -> Result<Vec<f64>, BuildError> {
        let len = it.next().ok_or_else(bad)? as usize;
        let v: Vec<f64> = it.take(len).collect();
        if v.len() != len {
            return Err(bad());
        }
        Ok(v)
    };
    let mut out = Vec::with_capacity(nb);
    for _ in 0..nb {
        let num = take(&mut it)?;
        let den = take(&mut it)?;
        out.push(Block { num, den });
    }
    Ok(out)
}

/// Система по умолчанию (как в UC-05): W = 1/((0,37p+1)(0,73p+1)(1,17p+1)), R = 2, H = 1.
pub fn default_blocks() -> Vec<Block> {
    let w_den = poly::to_f64(
        &poly::product(&[poly::lag(0.37), poly::lag(0.73), poly::lag(1.17)]).unwrap(),
    );
    vec![
        Block { num: vec![2.0], den: vec![1.0] },
        Block { num: vec![1.0], den: w_den },
        Block { num: vec![1.0], den: vec![1.0] },
    ]
}

/// Деления оси по М-H-002 (NiceTicks): первое деление, шаг, индексы.
pub fn nice_ticks(a: f64, b: f64, max_ticks: usize) -> (f64, Vec<f64>) {
    let (a, mut b) = (a, b);
    if b <= a {
        b = a + 1f64.max(libm::ldexp(a.abs(), -40));
    }
    let raw = (b - a) / (max_ticks.max(1) as f64);
    let mag = libm::pow(10.0, libm::floor(libm::log10(raw)));
    let f = raw / mag;
    let step = if f <= 1.0 {
        mag
    } else if f <= 2.0 {
        2.0 * mag
    } else if f <= 5.0 {
        5.0 * mag
    } else {
        10.0 * mag
    };
    let eps = 1e-9 + libm::ldexp(a.abs().max(b.abs()), -50) / step;
    let i0 = libm::ceil(a / step - eps) as i64;
    let i1 = libm::floor(b / step + eps) as i64;
    let ticks = (i0..=i1).map(|i| (i as f64) * step).collect();
    (step, ticks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_ticks_control_numbers() {
        // М-H-002: [0,7] → шаг 2, 0 2 4 6; [−3,2] → шаг 1; [0,50] → 10
        let (s, t) = nice_ticks(0.0, 7.0, 5);
        assert_eq!(s, 2.0);
        assert_eq!(t, vec![0.0, 2.0, 4.0, 6.0]);
        assert_eq!(nice_ticks(-3.0, 2.0, 5).0, 1.0);
        assert_eq!(nice_ticks(0.0, 50.0, 5).0, 10.0);
        let (s, t) = nice_ticks(0.0, 0.3, 3);
        assert!((s - 0.1).abs() < 1e-15 && t.len() == 4);
    }

    #[test]
    fn margins_first_order_cube() {
        // W = 8/(p+1)^3: ω180 = √3, |W(j√3)| = 8/8 = 1 → Gm = 0 дБ; ωс = √3
        let b = vec![Block { num: vec![8.0], den: vec![1.0, 3.0, 3.0, 1.0] }];
        let s = System::new(&b).unwrap();
        let m = s.margins(2000, 0.01, 100.0);
        assert!((m[2] - 3f64.sqrt()).abs() < 1e-9, "{m:?}");
        assert!(m[3].abs() < 1e-9, "{m:?}");
    }

    #[test]
    fn flat_roundtrip() {
        let a = [2.0, 1.0, 5.0, 2.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0];
        let b = blocks_from_flat(&a).unwrap();
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].num, vec![5.0]);
        assert_eq!(b[0].den, vec![1.0, 1.0]);
    }
}
