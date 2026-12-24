//! Ход поиска минимума: одна строка в выводе ошибок, которая переписывается на
//! месте. Только на консоли: в файл или канал не попадает. FR-CLI-019.

use std::sync::{Mutex, PoisonError};

use tay4_control::minimum::{Variant, Watch};

use crate::disk;

/// Куда и как часто пишется строка.
pub(crate) struct Progress<P: Fn(&str) + Sync> {
    total: u64,
    /// Пора ли переписать строку: чаще десяти раз в секунду глаз не видит.
    due: Box<dyn Fn() -> bool + Sync>,
    put: P,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Готово вариантов в текущем проходе.
    done: u64,
    /// То же, когда строку писали в прошлый раз.
    last: u64,
    /// Длина строки на экране, знаков.
    shown: usize,
}

/// Строка хода на консоли; `None` — вывод ошибок не консоль.
pub(crate) fn console(total: u64) -> Option<Progress<fn(&str)>> {
    let pace = disk::Pace::default();
    let put: fn(&str) = disk::overwrite;
    disk::is_console().then(|| Progress::new(total, Box::new(move || pace.is_due()), put))
}

impl<P: Fn(&str) + Sync> Progress<P> {
    fn new(total: u64, due: Box<dyn Fn() -> bool + Sync>, put: P) -> Self {
        Self { total, due, put, state: Mutex::default() }
    }

    /// Переписать строку; хвост прежней закрывается пробелами.
    /// `words` получает число готовых и ответ, не застряло ли оно с прошлого раза.
    fn show(&self, done: Option<u64>, words: impl FnOnce(u64, bool) -> String) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.done = done.unwrap_or(state.done);
        if (self.due)() {
            let line = words(state.done, state.done == state.last);
            state.last = state.done;
            (self.put)(&format!("{line:<w$}", w = state.shown));
            state.shown = line.chars().count();
        }
    }

    /// Убрать строку: дальше на консоль пишут обычные сообщения.
    pub(crate) fn clear(&self) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.shown > 0 {
            (self.put)(&" ".repeat(state.shown));
            (self.put)("");
            state.shown = 0;
        }
    }
}

impl<P: Fn(&str) + Sync> Watch for Progress<P> {
    fn prepared(&self, done: u64) {
        let total = self.total;
        self.show(Some(done), |n, _| format!("Поиск минимума: выбор отрезка, {n} из {total}"));
    }

    fn progress(&self, number: u64, share: f64) {
        let total = self.total;
        // Доля — от 0 до 1
        let percent = (share * 100.0).round();
        self.show(None, |n, is_stuck| {
            // Быстрые варианты сменяются чаще, чем их прочтёшь
            let inside = if is_stuck {
                format!("; вариант {number} — {percent} %")
            } else {
                String::new()
            };
            format!("Поиск минимума: {n} из {total}{inside}")
        });
    }

    fn variant(&self, _: Variant, done: u64) {
        let total = self.total;
        self.show(Some(done), |n, _| format!("Поиск минимума: {n} из {total}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_is_overwritten_and_removed() {
        let out = Mutex::new(Vec::new());
        let put = |s: &str| out.lock().unwrap().push(s.to_owned());
        let p = Progress::new(441, Box::new(|| true), put);
        p.clear();
        p.prepared(12);
        p.show(Some(7), |n, _| format!("{n}"));
        p.progress(9, 0.354);
        p.state.lock().unwrap().done = 8;
        p.progress(10, 0.02);
        p.clear();
        p.clear();
        let first = "Поиск минимума: выбор отрезка, 12 из 441";
        let inside = "Поиск минимума: 7 из 441; вариант 9 — 35 %";
        let next = "Поиск минимума: 8 из 441";
        let want = [
            first.to_owned(),
            format!("7{}", " ".repeat(first.chars().count() - 1)),
            inside.to_owned(),
            format!("{next}{}", " ".repeat(inside.chars().count() - next.chars().count())),
            " ".repeat(next.chars().count()),
            String::new(),
        ];
        assert_eq!(*out.lock().unwrap(), want);
        // Не пора — строки нет, но счёт идёт
        let p = Progress::new(441, Box::new(|| false), |_: &str| panic!());
        p.show(Some(3), |_, _| panic!());
        p.clear();
        assert_eq!(p.state.lock().unwrap().done, 3);
    }
}
