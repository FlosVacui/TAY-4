//! Итог перебора: лучшие варианты, пропуски, сообщение. М-G-008, М-G-009.

use crate::error::LoopReason;
use crate::minimum::plan::LONGEST;
use crate::minimum::search::SearchError;
use crate::minimum::variant::{Marks, Scores, Skip};
use crate::process::twin::Sensitivity;

/// Что осталось от варианта после счёта.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Record {
    pub(crate) letters: [f64; 2],
    pub(crate) outcome: Result<Scores, Skip>,
    pub(crate) marks: Marks,
    /// Кривая отдана следящему.
    pub(crate) drawn: bool,
}

/// Кривые, отданные по ходу перебора. М-G-010.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Curves {
    /// Сколько отдано.
    pub given: u64,
    /// Кривая — у каждого `every`-го по обходу варианта; ноль — ни у одного.
    pub every: u64,
}

/// Самый медленный вариант: он задал отрезок, на котором посчитаны все. М-G-005.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slowest {
    /// Номер обхода; при равных отрезках — наименьший.
    pub number: u64,
    /// Номера узлов по A и по B.
    pub index: [usize; 2],
    /// Значения A и B.
    pub letters: [f64; 2],
    /// Отрезок [0; T] — T, с.
    pub horizon: f64,
}

/// Край диапазона буквы.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum End {
    /// Первый узел.
    First,
    /// Последний узел.
    Last,
}

/// Второй по порядку вариант того же критерия.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rival {
    /// Номер обхода.
    pub number: u64,
    /// Значение критерия.
    pub value: f64,
    /// Разность не больше суммы границ ошибок: какой из двух лучше, счёт не
    /// различает. Победителя это не меняет. М-G-008, ПД-25.
    pub close: bool,
}

/// Лучший вариант по одному критерию. М-G-008.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Best {
    /// Номер обхода.
    pub number: u64,
    /// Номера узлов по A и по B.
    pub index: [usize; 2],
    /// Значения A и B.
    pub letters: [f64; 2],
    /// Оценки варианта.
    pub scores: Scores,
    /// На краю диапазона A и B: настоящий минимум может лежать за ним. `None` —
    /// внутри или узел по этой букве один.
    pub edge: [Option<End>; 2],
    /// Следующий вариант; `None` — посчитан один.
    pub rival: Option<Rival>,
    /// Второй расчёт с кривой этого варианта разошёлся: оценкам верить нельзя. Каждый
    /// вариант так не проверяется, поэтому лучшим мог оказаться и другой. `None` —
    /// расхождения нет, перебор ещё не закончен или режим 1.1. М-F-016.
    pub sensitivity: Option<Sensitivity>,
}

/// Сколько вариантов пропущено по одной причине.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkipCount {
    /// Причина.
    pub reason: Skip,
    /// Сколько.
    pub count: u64,
    /// Наименьший номер обхода.
    pub first: u64,
}

/// Сколько посчитанных вариантов требуют замечания в ответе.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    /// Режим 1.1: шаг РК4 не проверен — корни не найдены. М-F-011.
    pub step_unchecked: u64,
    /// Режим 1.1: импульс короче шага, площадь не сохранена. М-F-011.
    pub short_pulses: u64,
    /// Большие воздействия вычитаются: точность y хуже допуска. М-F-010.
    pub rounding: u64,
}

/// Итог перебора.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// Последние номера узлов n_A и n_B. М-G-001.
    pub last_index: [usize; 2],
    /// Вариантов в сетке.
    pub total: u64,
    /// Просчитано вариантов: Count. М-G-009.
    pub count: u64,
    /// Критериев: 2 или 3. М-G-003.
    pub criteria: usize,
    /// Лучшие по I₁, I₂ и tрег; при двух критериях третьего нет. Они — среди
    /// посчитанных: см. [`Report::only_among_counted`].
    pub best: [Option<Best>; 3],
    /// Пропуски по причинам, по порядку первого появления.
    pub skipped: Vec<SkipCount>,
    /// Наименьший и наибольший отрезок T среди посчитанных вариантов, с. Разные
    /// бывают только в режиме 1.1 при трёх критериях: тогда I₁ и I₂ вариантов
    /// посчитаны на разных отрезках. М-G-005.
    pub horizons: Option<[f64; 2]>,
    /// Вариант, который задал общий отрезок: основной режим, три критерия. Другого
    /// отрезка можно добиться, задав tрег. М-G-005.
    pub slowest: Option<Slowest>,
    /// Первый по обходу вариант, которому наибольшего отрезка, 50 с, мало или едва
    /// хватает: значения A и B. У него tрег по корням упёрлось в предел, и конец
    /// процесса в I₁ и I₂ мог не войти. Только при трёх критериях. М-G-004, М-G-005.
    pub cut: Option<[f64; 2]>,
    /// Кривые по ходу перебора; `None` — не заказаны.
    pub curves: Option<Curves>,
    /// Замечания о посчитанных вариантах.
    pub notes: Notes,
    /// Ошибка, которая прервала перебор, и номер её варианта. Варианты после него
    /// в итог не входят, сколько бы их ни успели посчитать другие потоки.
    pub failure: Option<(u64, SearchError)>,
    /// Последний завершённый вариант — номера узлов по A и по B: для строки
    /// «Счет прерван на варианте…». М-G-009.
    pub last_done: Option<[usize; 2]>,
    /// Перебрана вся сетка.
    pub complete: bool,
}

impl Report {
    /// Номер итогового сообщения. MSG-016 — таблица есть; иначе — почему её нет:
    /// MSG-015 или, если все узлы пропущены по одной причине о петле R и G,
    /// MSG-011 и MSG-072. Сообщение ошибки, прервавшей перебор, — отдельно, в
    /// [`Report::failure`]. М-G-009, FR-MIN-012.
    #[must_use]
    pub fn message(&self) -> &'static str {
        let all = |f: fn(&Skip) -> bool| self.complete && self.skipped.iter().all(|s| f(&s.reason));
        if self.count > 0 {
            "MSG-016"
        } else if all(|r| matches!(r, Skip::DegenerateLoop(_))) {
            "MSG-011"
        } else if all(|r| *r == Skip::DelayBelowStep) {
            "MSG-072"
        } else {
            "MSG-015"
        }
    }

    /// Сколько вариантов пропущено не потому, что они плохи, а потому, что счёт не
    /// удался: [`Skip::is_uncounted`].
    #[must_use]
    pub fn uncounted(&self) -> u64 {
        self.skipped.iter().filter(|s| s.reason.is_uncounted()).map(|s| s.count).sum()
    }

    /// Лучшие — только среди посчитанных: среди остальных может быть лучший вариант.
    /// Так бывает, если часть вариантов посчитать не удалось или перебор не закончен.
    #[must_use]
    pub fn only_among_counted(&self) -> bool {
        !self.complete || self.uncounted() > 0
    }

    /// Причина для MSG-011: первая по обходу.
    #[must_use]
    pub fn loop_reason(&self) -> Option<LoopReason> {
        self.skipped.iter().find_map(|s| match s.reason {
            Skip::DegenerateLoop(reason) => Some(reason),
            _ => None,
        })
    }
}

/// Накопитель итога. Сложение двух вариантов не зависит от порядка: лучшие — это
/// две наименьшие пары (значение, номер). М-G-008.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tally {
    pub(crate) count: u64,
    /// По критерию — лучший и второй.
    top: [[Option<(u64, Record, Scores)>; 2]; 3],
    skipped: Vec<SkipCount>,
    horizons: Option<[f64; 2]>,
    /// Номер и буквы первого варианта с tрег на пределе.
    cut: Option<(u64, [f64; 2])>,
    notes: Notes,
    last: Option<u64>,
    /// Отдано кривых.
    pub(crate) curves: u64,
}

impl Tally {
    pub(crate) fn add(&mut self, number: u64, record: Record) {
        let scores = match record.outcome {
            Ok(scores) => scores,
            Err(reason) => {
                self.skip(reason, number);
                return;
            }
        };
        self.count += 1;
        self.last = self.last.max(Some(number));
        let t = scores.horizon;
        self.horizons = Some(self.horizons.map_or([t; 2], |[a, b]| [a.min(t), b.max(t)]));
        if scores.values[2] >= LONGEST && self.cut.is_none_or(|c| number < c.0) {
            self.cut = Some((number, record.letters));
        }
        self.curves += u64::from(record.drawn);
        self.notes.step_unchecked += u64::from(record.marks.step_unchecked);
        self.notes.short_pulses += u64::from(record.marks.short_pulse);
        self.notes.rounding += u64::from(record.marks.rounding);
        for (k, top) in self.top.iter_mut().enumerate() {
            let key = |x: &(u64, Record, Scores)| (x.2.values[k], x.0);
            let new = (number, record, scores);
            let before = |old: &Option<(u64, Record, Scores)>| {
                old.as_ref().is_none_or(|old| key(&new) < key(old))
            };
            if before(&top[0]) {
                *top = [Some(new), top[0]];
            } else if before(&top[1]) {
                top[1] = Some(new);
            }
        }
    }

    fn skip(&mut self, reason: Skip, number: u64) {
        if let Some(same) = self.skipped.iter_mut().find(|s| s.reason == reason) {
            same.count += 1;
            same.first = same.first.min(number);
        } else {
            self.skipped.push(SkipCount { reason, count: 1, first: number });
        }
    }

    /// Итог; `last_index` — n_A и n_B.
    pub(crate) fn report(
        mut self,
        last_index: [usize; 2],
        criteria: usize,
        failure: Option<(u64, SearchError)>,
        complete: bool,
    ) -> Report {
        self.skipped.sort_by_key(|s| s.first);
        let place = |number| place(number, last_index[0]);
        let best = |k: usize| {
            let [first, second] = self.top[..criteria].get(k)?;
            let (number, record, scores) = (*first)?;
            let index = place(number);
            let rival = second.map(|(number, _, other)| {
                let (a, b) = (scores.values[k], other.values[k]);
                Rival { number, value: b, close: b - a <= scores.errors[k] + other.errors[k] }
            });
            let edge = [0, 1].map(|q: usize| match (index[q], last_index[q]) {
                (_, 0) => None,
                (0, _) => Some(End::First),
                (i, last) => (i == last).then_some(End::Last),
            });
            let letters = record.letters;
            Some(Best { number, index, letters, scores, edge, rival, sensitivity: None })
        };
        Report {
            last_index,
            total: total(last_index),
            count: self.count,
            criteria,
            best: [best(0), best(1), best(2)],
            skipped: self.skipped.clone(),
            horizons: self.horizons,
            slowest: None,
            cut: self.cut.filter(|_| criteria == 3).map(|c| c.1),
            curves: None,
            notes: self.notes,
            failure,
            last_done: self.last.map(place),
            complete,
        }
    }
}

/// Номера узлов по A и B из номера обхода: внутренний цикл — по A. М-G-002.
pub(crate) fn place(number: u64, last_a: usize) -> [usize; 2] {
    let row = last_a as u64 + 1;
    // Оба не больше 10 000: приведение точно.
    [(number % row) as usize, (number / row) as usize]
}

/// Вариантов в сетке: не больше 10 001².
pub(crate) fn total([a, b]: [usize; 2]) -> u64 {
    (a as u64 + 1) * (b as u64 + 1)
}
