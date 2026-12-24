//! Два пула потоков: быстрый и долгий (ADR-0003, раздел 3, п. 9). Общий пул
//! `rayon` не используется: он сначала закончил бы перебор минимума и только
//! потом взял бы годограф.

use std::sync::OnceLock;
use std::thread::available_parallelism;

use rayon::{ThreadPool, ThreadPoolBuilder};
use tay4_api::request::Lane;

/// Потоков в пуле очереди на машине с `n` логическими процессорами.
pub(crate) fn threads(lane: Lane, n: usize) -> usize {
    let spare = n.saturating_sub(1).max(1);
    match lane {
        Lane::Fast => spare.min(4),
        Lane::Long => spare,
    }
}

/// Выполнить параллельную часть расчёта в пуле своей очереди. Пул не создался —
/// счёт идёт в текущем потоке: числа от потоков не зависят (ADR-0002).
///
/// Первый потребитель — годограф 5.4; до него пулы держит проверочная задача.
#[cfg_attr(not(feature = "probe"), expect(dead_code, reason = "подключит годограф 5.4"))]
pub(crate) fn install<T: Send>(lane: Lane, work: impl FnOnce() -> T + Send) -> T {
    static FAST: OnceLock<Option<ThreadPool>> = OnceLock::new();
    static LONG: OnceLock<Option<ThreadPool>> = OnceLock::new();
    let cell = match lane {
        Lane::Fast => &FAST,
        Lane::Long => &LONG,
    };
    let pool = cell.get_or_init(|| {
        let n = available_parallelism().map_or(1, usize::from);
        ThreadPoolBuilder::new().num_threads(threads(lane, n)).build().ok()
    });
    match pool {
        Some(pool) => pool.install(work),
        None => work(),
    }
}
