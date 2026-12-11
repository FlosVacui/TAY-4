//! Набросок ядра ТАУ-4 (подэтап 2.3). Не ядро этапа 5: цель — проверить
//! допущения ADR-0001 (одинаковые биты, нет FMA, libm, double-double,
//! рациональная арифметика, скорость).
//!
//! Правила: вся арифметика — IEEE binary64 без FMA; функции — только из
//! крейта `libm` (не из ОС); параллельный счёт собирается в фиксированном
//! порядке.

#![forbid(unsafe_code)]

pub mod cplx;
pub mod dd;
pub mod es;
pub mod freq;
pub mod horner;
pub mod poly;
pub mod process;
pub mod roots;
pub mod routh;
pub mod suite;

/// Положительный контроль для scripts/check_fma.py: явный FMA. При цели
/// с аппаратным FMA детектор обязан его найти.
#[cfg(feature = "fma-canary")]
#[inline(never)]
pub fn mul_add_canary(a: f64, b: f64, c: f64) -> f64 {
    a.mul_add(b, c)
}

/// Генератор псевдослучайных чисел SplitMix64 (одинаков на всех ОС).
#[derive(Clone)]
pub struct SplitMix(pub u64);

impl SplitMix {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Равномерно в [0; 1) с 53 битами.
    pub fn unit(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / 9007199254740992.0)
    }
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }
}

/// SHA-256 в шестнадцатеричном виде.
pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(data);
    let mut s = String::with_capacity(64);
    for b in h.iter() {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

pub fn push_f64(out: &mut Vec<u8>, x: f64) {
    out.extend_from_slice(&x.to_le_bytes());
}
