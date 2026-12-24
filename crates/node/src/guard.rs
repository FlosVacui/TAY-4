//! Перехват паники на каждом входе из JS (ADR-0003, раздел 6). Без него паника
//! роняет весь служебный процесс.

use std::panic::{AssertUnwindSafe, catch_unwind, set_hook};
use std::sync::{Mutex, Once, PoisonError};

/// Место последней паники. Ячейка общая: паника в потоке `rayon` всплывает уже
/// в потоке задачи. Две паники разом могут поменяться местами — это журнал.
static PLACE: Mutex<Option<String>> = Mutex::new(None);
static HOOK: Once = Once::new();

/// Выполнить `f`. При панике — место в исходнике: файл и строка, без текста
/// паники (в нём могут быть данные пользователя) и без пути сборки.
pub(crate) fn catch<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    HOOK.call_once(|| {
        set_hook(Box::new(|info| {
            let place = info.location().map_or_else(String::new, |at| {
                let parts: Vec<_> = at.file().split(['/', '\\']).collect();
                format!("{}:{}", parts[parts.len().saturating_sub(3)..].join("/"), at.line())
            });
            *PLACE.lock().unwrap_or_else(PoisonError::into_inner) = Some(place);
        }));
    });
    // Кэшей с незаконченным состоянием здесь пока нет; появятся — их очистит
    // вызывающий, получив отказ.
    catch_unwind(AssertUnwindSafe(f)).map_err(|_| {
        PLACE.lock().unwrap_or_else(PoisonError::into_inner).take().unwrap_or_default()
    })
}
