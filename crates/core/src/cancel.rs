//! Отмена долгого счёта (правило 4 ADR-0002).
//!
//! Ядро не знает, кто и как просит остановиться: оно только спрашивает. Опрос —
//! между независимыми частями работы (узел сетки, точка годографа, отрезок
//! времени), поэтому на числа результата отмена не влияет. Прерванный счёт
//! возвращает [`Error::Cancelled`](crate::error::Error::Cancelled), а не часть
//! результата.

use std::sync::atomic::{AtomicBool, Ordering};

/// Источник просьбы об отмене.
pub trait Cancel: Sync {
    /// `true` — счёт пора прекратить. Ответ окончателен: после него источник не
    /// должен возвращаться к `false`, иначе части счёта разойдутся во мнении.
    fn is_cancelled(&self) -> bool;
}

/// Счёт без отмены.
impl Cancel for () {
    fn is_cancelled(&self) -> bool {
        false
    }
}

impl Cancel for AtomicBool {
    fn is_cancelled(&self) -> bool {
        self.load(Ordering::Relaxed)
    }
}

/// Отмена, запоминающая первое «да»: ответ окончателен, и источник больше не
/// спрашивают — ни в других потоках, ни на следующем шаге.
pub(crate) struct Latch<'a> {
    source: &'a dyn Cancel,
    stopped: AtomicBool,
}

impl<'a> Latch<'a> {
    pub(crate) fn new(source: &'a dyn Cancel) -> Self {
        Self { source, stopped: AtomicBool::new(false) }
    }
}

impl Cancel for Latch<'_> {
    fn is_cancelled(&self) -> bool {
        let stopped = self.stopped.load(Ordering::Relaxed) || self.source.is_cancelled();
        if stopped {
            self.stopped.store(true, Ordering::Relaxed);
        }
        stopped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_never_cancels_and_flag_does() {
        assert!(!().is_cancelled());
        let flag = AtomicBool::new(false);
        assert!(!flag.is_cancelled());
        flag.store(true, Ordering::Relaxed);
        assert!(flag.is_cancelled());
    }
}
