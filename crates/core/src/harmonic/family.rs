//! Существование автоколебаний вдоль параметра: области по постоянной времени,
//! наименьшее усиление (М-K-042, ДЗ-2).

use super::describing::Describing;
use super::search::{Plant, Search};
use super::{Verdict, cycles};
use crate::cancel::Cancel;
use crate::error::{Error, Result};
use crate::freq::Channel;

/// Участок параметра.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    /// Начало.
    pub from: f64,
    /// Конец.
    pub to: f64,
    /// Что на нём.
    pub state: State,
}

/// Что известно о системах участка.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    /// Автоколебания есть в обоих концах и во всех узлах между ними, шаг узлов
    /// не больше 1/64 диапазона. Между узлами доказательства нет.
    Present,
    /// Автоколебаний нет ни при одном значении участка: доказано.
    Absent,
    /// В узлах автоколебаний нет, но для промежуточных значений доказательства
    /// нет: канал зависит от параметра не линейно.
    AbsentAtNodes,
    /// Не определено: граница области или место, где поиск не дал ответа.
    Unknown,
}

/// Наименьшая доля диапазона, до которой делится участок у границы.
const FINEST: f64 = 1e-10;
/// Наибольший шаг узлов, на котором наличие считается сплошным.
const COARSEST: f64 = 1.0 / 64.0;

/// Нет ли автоколебаний ни у одной системы, стороны которой — смесь сторон двух
/// каналов: D = (1 − s)·D₁ + s·D₂, B так же, 0 ≤ s ≤ 1. `false` — не доказано.
///
/// # Errors
/// [`Error::OutOfDomain`] — `up_to` не положителен; [`Error::Cancelled`].
pub fn absent_between(
    first: &Channel,
    second: &Channel,
    law: &Describing,
    up_to: f64,
    cancel: &dyn Cancel,
) -> Result<bool> {
    if !(up_to > 0.0 && up_to.is_finite()) {
        return Err(Error::OutOfDomain);
    }
    let mut search = Search::new(Plant::Between(first, second), law, true, cancel);
    Ok(search.run(up_to)?.is_some())
}

/// Узел семейства.
struct Node {
    at: f64,
    channel: Channel,
    verdict: Verdict,
}

/// Участки параметра [from; to], на которых автоколебания есть и на которых их
/// нет. `channel` строит канал по значению параметра.
///
/// Отсутствие доказывается для всего участка, если коэффициенты канала зависят
/// от параметра линейно (постоянная времени одного звена, усиление): это
/// проверяется по узлам. Граница области уточняется до 10⁻¹⁰ диапазона.
///
/// # Errors
/// Отказы `channel`; [`Error::OutOfDomain`] — диапазон пуст или `up_to` не
/// положителен; [`Error::Cancelled`].
pub fn existence<E: From<Error>>(
    from: f64,
    to: f64,
    channel: impl Fn(f64) -> core::result::Result<Channel, E>,
    law: &Describing,
    up_to: f64,
    cancel: &dyn Cancel,
) -> core::result::Result<Vec<Stretch>, E> {
    if !(from < to && from.is_finite() && to.is_finite()) {
        return Err(Error::OutOfDomain.into());
    }
    let node = |at: f64| -> core::result::Result<Node, E> {
        let channel = channel(at)?;
        let verdict = cycles(&channel, law, up_to, cancel)?.verdict();
        Ok(Node { at, channel, verdict })
    };
    let (first, last) = (node(from)?, node(to)?);
    // линейная зависимость видна по трём внутренним точкам
    let mut linear = true;
    for s in [0.25, 0.5, 0.75] {
        let at = from + s * (to - from);
        let s = (at - from) / (to - from);
        linear &= first.channel.mixes_to(&last.channel, s, &channel(at)?);
    }
    let mut out: Vec<Stretch> = Vec::new();
    let mut work = vec![(first, last)];
    while let Some((a, b)) = work.pop() {
        let share = (b.at - a.at) / (to - from);
        let same = |v: Verdict| a.verdict == v && b.verdict == v;
        let state = if same(Verdict::Present) && share <= COARSEST {
            Some(State::Present)
        } else if !same(Verdict::Absent) {
            (share <= FINEST).then_some(State::Unknown)
        } else if linear {
            let absent = absent_between(&a.channel, &b.channel, law, up_to, cancel)?;
            absent.then_some(State::Absent).or((share <= FINEST).then_some(State::Unknown))
        } else {
            (share <= COARSEST).then_some(State::AbsentAtNodes)
        };
        let middle = 0.5 * (a.at + b.at);
        let state = state.or((middle <= a.at || middle >= b.at).then_some(State::Unknown));
        if let Some(state) = state {
            match out.last_mut().filter(|s| s.state == state) {
                Some(s) => s.to = b.at,
                None => out.push(Stretch { from: a.at, to: b.at, state }),
            }
            continue;
        }
        let m = node(middle)?;
        let copy = Node { at: m.at, channel: m.channel.clone(), verdict: m.verdict };
        work.push((m, b));
        work.push((a, copy));
    }
    Ok(out)
}
