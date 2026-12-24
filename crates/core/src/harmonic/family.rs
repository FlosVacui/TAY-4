//! Существование автоколебаний вдоль параметра: области по постоянной времени,
//! наименьшее усиление (М-K-042, ДЗ-2).

use super::Verdict;
use super::describing::Describing;
use super::search::{Plant, Search};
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
    /// Автоколебания есть во всех проверенных точках, шаг не больше 1/64
    /// диапазона. Между точками доказательства нет.
    Present,
    /// Автоколебаний нет ни при одном значении участка: доказано.
    Absent,
    /// Автоколебаний нет во всех проверенных точках, шаг не больше 1/64
    /// диапазона, но для промежуточных значений доказательства нет.
    AbsentAtNodes,
    /// Не определено: граница области (участок не шире 10⁻¹⁰ диапазона), место,
    /// где поиск не дал ответа, или остаток после исчерпания бюджета.
    Unknown,
}

/// Наименьшая доля диапазона, до которой делится участок с разными ответами на
/// концах.
const FINEST: f64 = 1e-10;
/// Наибольший шаг проверенных точек.
const COARSEST: f64 = 1.0 / 64.0;
/// Столько раз подряд участок без автоколебаний делится дальше
/// [`COARSEST`] ради доказательства: у самой границы нужны короткие.
const PATIENCE: u32 = 5;
/// Предел счёта на весь диапазон.
struct Limits {
    /// Проверенных точек.
    nodes: usize,
    /// Проверок прямоугольника во всех поисках вместе.
    work: usize,
}

/// 64 крупных участка и по 34 деления на границу; объём счёта — секунды.
const LIMITS: Limits = Limits { nodes: 400, work: 1_000_000 };
/// Столько точек границам не отдаётся: ими делится весь диапазон на 64 части.
const RESERVE: usize = 64;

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
    Ok(prove(first, second, law, up_to, cancel)?.0)
}

/// [`absent_between`] и число истраченных проверок.
fn prove(
    first: &Channel,
    second: &Channel,
    law: &Describing,
    up_to: f64,
    cancel: &dyn Cancel,
) -> Result<(bool, usize)> {
    // у одного конца сокращён общий множитель p: смесь концов — не то семейство.
    // В линейном семействе он сокращается при одном значении параметра, не больше
    if first.shape() != second.shape() {
        return Ok((false, 0));
    }
    let mut search = Search::new(Plant::Between(first, second), law, true, cancel);
    let proven = search.run(up_to)?.is_some();
    Ok((proven, search.spent()))
}

/// Проверенная точка семейства.
#[derive(Clone)]
struct Node {
    at: f64,
    channel: Channel,
    verdict: Verdict,
}

/// Участок в работе.
struct Piece {
    a: Node,
    b: Node,
    /// Сколько раз подряд отсутствие на нём и на его родителях не доказалось.
    failures: u32,
}

/// Участки параметра [from; to], на которых автоколебания есть и на которых их
/// нет. `channel` строит канал по значению параметра. М-K-042.
///
/// Отсутствие доказывается для всего участка, если коэффициенты канала зависят
/// от параметра линейно (постоянная времени одного звена, усиление): это
/// проверяется по точкам. До 10⁻¹⁰ диапазона делится только участок, у которого
/// ответы на концах разные; с одинаковыми ответами — до 1/64 и чуть дальше, если
/// не хватило доказательства. Границы уточняются первыми: они дёшевы и важнее
/// доказательства между ними. Число точек и объём счёта ограничены: остаток —
/// [`State::Unknown`].
///
/// # Errors
/// Отказы `channel`; [`Error::OutOfDomain`] — диапазон пуст или `up_to` не
/// положителен; [`Error::Cancelled`] — отмена опрашивается и внутри поисков.
pub fn existence<E: From<Error>>(
    from: f64,
    to: f64,
    channel: impl Fn(f64) -> core::result::Result<Channel, E>,
    law: &Describing,
    up_to: f64,
    cancel: &dyn Cancel,
) -> core::result::Result<Vec<Stretch>, E> {
    sweep((from, to), channel, law, up_to, &LIMITS, cancel)
}

/// [`existence`] с пределами счёта.
fn sweep<E: From<Error>>(
    (from, to): (f64, f64),
    channel: impl Fn(f64) -> core::result::Result<Channel, E>,
    law: &Describing,
    up_to: f64,
    limits: &Limits,
    cancel: &dyn Cancel,
) -> core::result::Result<Vec<Stretch>, E> {
    if !(from < to && from.is_finite() && to.is_finite() && up_to > 0.0) {
        return Err(Error::OutOfDomain.into());
    }
    let (mut nodes, mut work) = (2, 0);
    let node = |at: f64, work: &mut usize| -> core::result::Result<Node, E> {
        let channel = channel(at)?;
        let mut search = Search::new(Plant::One(&channel), law, false, cancel);
        let checked = search.run(up_to)?.unwrap_or((0.0, 0.0));
        *work += search.spent();
        let verdict = search.finish(checked).verdict();
        Ok(Node { at, channel, verdict })
    };
    let (first, last) = (node(from, &mut work)?, node(to, &mut work)?);
    // линейная зависимость видна по трём внутренним точкам
    let mut linear = true;
    for s in [0.25, 0.5, 0.75] {
        let at = from + s * (to - from);
        let s = (at - from) / (to - from);
        linear &= first.channel.mixes_to(&last.channel, s, &channel(at)?);
    }
    let mut out: Vec<Stretch> = Vec::new();
    let mut queue = vec![Piece { a: first, b: last, failures: 0 }];
    // Сначала границы, пока на них не ушла половина объёма и не тронут запас
    // точек; потом самый длинный участок: если бюджет кончится, грубая картина
    // уже есть
    loop {
        let borders = nodes + RESERVE < limits.nodes && work < limits.work / 2;
        let rank = |p: &Piece| (borders && p.a.verdict != p.b.verdict, p.b.at - p.a.at);
        let order = |&i: &usize, &j: &usize| {
            let (x, y) = (rank(&queue[i]), rank(&queue[j]));
            x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)).then(j.cmp(&i))
        };
        let Some(next) = (0..queue.len()).max_by(order) else { break };
        if cancel.is_cancelled() {
            return Err(Error::Cancelled.into());
        }
        let Piece { a, b, mut failures } = queue.swap_remove(next);
        let share = (b.at - a.at) / (to - from);
        let middle = 0.5 * (a.at + b.at);
        let spent =
            nodes >= limits.nodes || work >= limits.work || middle <= a.at || middle >= b.at;
        let coarse = share <= COARSEST;
        let state = if a.verdict != b.verdict {
            (spent || share <= FINEST).then_some(State::Unknown)
        } else {
            match a.verdict {
                Verdict::Present if coarse => Some(State::Present),
                Verdict::Undetermined if coarse => Some(State::Unknown),
                Verdict::Absent => {
                    let mut proven = false;
                    if linear && work < limits.work {
                        let used;
                        (proven, used) = prove(&a.channel, &b.channel, law, up_to, cancel)?;
                        work += used;
                    }
                    failures += 1;
                    if proven {
                        Some(State::Absent)
                    } else if coarse && (spent || !linear || failures > PATIENCE) {
                        Some(State::AbsentAtNodes)
                    } else {
                        spent.then_some(State::Unknown)
                    }
                }
                _ => spent.then_some(State::Unknown),
            }
        };
        if let Some(state) = state {
            out.push(Stretch { from: a.at, to: b.at, state });
            continue;
        }
        let m = node(middle, &mut work)?;
        nodes += 1;
        // у крупного участка счёт неудач ещё не начат
        let failures = if coarse { failures } else { 0 };
        queue.push(Piece { a, b: m.clone(), failures });
        queue.push(Piece { a: m, b, failures });
    }
    out.sort_by(|x, y| x.from.total_cmp(&y.from));
    let mut merged: Vec<Stretch> = Vec::new();
    for s in out {
        match merged.last_mut().filter(|last| last.state == s.state) {
            Some(last) => last.to = s.to,
            None => merged.push(s),
        }
    }
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use core::cell::Cell;
    use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    use super::*;
    use crate::Poly;
    use crate::freq::Term;
    use crate::nonlin::{MAX_PARAMS, Nonlinearity};
    use crate::poly::Bounded;

    fn channel(num: &[f64], den: &[f64]) -> Channel {
        let side = |c: &[f64]| {
            let p = Bounded::from(&Poly::new(c.to_vec()).unwrap());
            [Term::new(vec![p], 0.0.into()).unwrap()]
        };
        Channel::new(&side(num), &side(den)).unwrap()
    }

    fn law(kind: u8, p: &[f64]) -> Describing {
        let mut all = [0.0; MAX_PARAMS];
        all[..p.len()].copy_from_slice(p);
        Describing::classical(&Nonlinearity::new(kind, all).unwrap()).unwrap()
    }

    /// Идеальное реле с полосой процесса.
    fn relay() -> Describing {
        let mut p = [0.0; MAX_PARAMS];
        p[0] = 1.0;
        Describing::new(&Nonlinearity::new(3, p).unwrap()).unwrap()
    }

    /// Участки, число построенных каналов.
    fn count(
        of: impl Fn(f64) -> Channel,
        law: &Describing,
        limits: &Limits,
    ) -> (Vec<Stretch>, usize) {
        let calls = Cell::new(0);
        let build = |x: f64| -> Result<Channel> {
            calls.set(calls.get() + 1);
            Ok(of(x))
        };
        let r = sweep((0.0, 1.0), build, law, 1e3, limits, &()).unwrap();
        assert_eq!((r[0].from, r[r.len() - 1].to), (0.0, 1.0));
        assert!(r.windows(2).all(|w| w[0].to == w[1].from && w[0].state != w[1].state));
        (r, calls.get())
    }

    /// Ответ «не определено» на обоих концах не делится мельче 1/64: искать там
    /// нечего (R-5.6b-1).
    #[test]
    fn m_k_042_equal_unknown_ends_are_not_refined() {
        // интегратор и реле с полосой: решение неотличимо от порога при любом K
        let of = |x: f64| channel(&[1.0 + x], &[1.0, 0.0]);
        let (r, calls) = count(of, &relay(), &LIMITS);
        assert_eq!(r, [Stretch { from: 0.0, to: 1.0, state: State::Unknown }]);
        assert_eq!(calls, 2 + 3 + 63);
    }

    /// Усиление скачет через границу много раз: счёт кончается на пределе точек,
    /// остаток — «не определено».
    #[test]
    fn m_k_042_limits_stop_the_sweep() {
        let zone = law(5, &[2.1, 1.8, 1.8]);
        // (p + 1)³, K_min = 8·π·1,8/(2·2,1)
        let least = 8.0 * core::f64::consts::PI * 1.8 / 4.2;
        let jumps = |x: f64| {
            let up = ((x * 1000.0) as u32).is_multiple_of(2);
            channel(&[least * if up { 1.5 } else { 0.5 }], &[1.0, 3.0, 3.0, 1.0])
        };
        let (r, calls) = count(jumps, &zone, &LIMITS);
        assert!(calls <= LIMITS.nodes + 3 && calls > LIMITS.nodes / 2, "{calls}");
        assert!(r.iter().any(|s| s.state == State::Unknown && s.to - s.from > 1e-9), "{r:?}");
        // то же у предела объёма: одна граница, но счёта нет
        let ramp = |x: f64| channel(&[least * (0.5 + x)], &[1.0, 3.0, 3.0, 1.0]);
        let (r, full) = count(ramp, &zone, &LIMITS);
        assert_eq!(
            r.iter().map(|s| s.state).collect::<Vec<_>>(),
            [State::Absent, State::Unknown, State::Present]
        );
        assert!((r[2].from - 0.5).abs() < 1e-9, "{r:?}");
        let (r, calls) = count(ramp, &zone, &Limits { nodes: 400, work: 1 });
        assert_eq!(r, [Stretch { from: 0.0, to: 1.0, state: State::Unknown }]);
        assert!(calls == 5 && full > 30, "{full}");
    }

    /// ДЗ-2, усиление на 10⁻⁹ меньше наименьшего по всем τ: автоколебаний нет, но
    /// у τ* = √(T₁T₂) доказать это нечем. Деление сдаётся через пять шагов и
    /// говорит, что проверены только точки.
    #[test]
    fn dz_2_unproven_absence_is_named() {
        let of = |x: f64| {
            let tau = 1.0 + 2.0 * x;
            let least = |t: f64| {
                let (a1, a2, a3) = (3.7 + t, 3.3 + 3.7 * t, 3.3 * t);
                (a2 * a1 / a3 - 1.0) * core::f64::consts::PI * 1.8 / 4.2
            };
            let k = least(3.3_f64.sqrt()) * (1.0 - 1e-9);
            channel(&[k], &[3.3 * tau, 3.3 + 3.7 * tau, 3.7 + tau, 1.0])
        };
        let (r, calls) = count(of, &law(5, &[2.1, 1.8, 1.8]), &LIMITS);
        let states: Vec<_> = r.iter().map(|s| s.state).collect();
        assert_eq!(states, [State::Absent, State::AbsentAtNodes, State::Absent], "{r:?}");
        let star = 0.5 * (3.3_f64.sqrt() - 1.0);
        assert!(r[1].from < star && star < r[1].to && r[1].to - r[1].from < 0.02, "{r:?}");
        // 68 крупных и не больше 31 на каждый из двух соседних участков
        assert!(calls <= 68 + 2 * 31, "{calls}");
    }

    /// Объём кончается на доказательствах, а граница всё равно найдена: она
    /// уточняется первой (R-5.6b-10). Цикл у неё стоит на пороге включения,
    /// a = 1,8, ω = 0,264096: K = 0,137126080236 (mpmath).
    #[test]
    fn m_k_042_borders_come_first() {
        let of = |x: f64| {
            let k = 0.1 + 0.5 * x;
            channel(&[3.0 * k, k], &[1.5, 1.0, 0.0, 0.0])
        };
        let limits = Limits { nodes: 400, work: 60_000 };
        let (r, _) = count(of, &law(5, &[2.1, 1.5, 1.8]), &limits);
        let border = (0.137_126_080_236 - 0.1) / 0.5;
        let i = r.iter().position(|s| s.from <= border && border <= s.to).unwrap();
        assert_eq!(r[i].state, State::Unknown, "{r:?}");
        assert!(r[i].to - r[i].from < 1e-3, "{r:?}");
        assert_eq!(r[i - 1].state, State::Present);
        assert!(matches!(r[i + 1].state, State::Absent | State::AbsentAtNodes), "{r:?}");
    }

    /// Границ много: они не съедают точки, нужные для грубой картины.
    #[test]
    fn m_k_042_borders_leave_the_coarse_picture() {
        let zone = law(5, &[2.1, 1.8, 1.8]);
        let least = 8.0 * core::f64::consts::PI * 1.8 / 4.2;
        let jumps = |x: f64| {
            // до 0,3 ответ меняется часто, дальше его нет
            let up = x < 0.3 && ((x * 1000.0) as u32).is_multiple_of(2);
            channel(&[least * if up { 1.5 } else { 0.5 }], &[1.0, 3.0, 3.0, 1.0])
        };
        let limits = Limits { nodes: 150, ..LIMITS };
        let (r, _) = count(jumps, &zone, &limits);
        let tail = r.last().unwrap();
        assert!(tail.state == State::AbsentAtNodes && tail.from < 0.35, "{r:?}");
    }

    /// То же с объёмом: на границы уходит не больше половины.
    #[test]
    fn m_k_042_borders_leave_half_of_the_work() {
        let zone = law(5, &[2.1, 1.8, 1.8]);
        let least = 8.0 * core::f64::consts::PI * 1.8 / 4.2;
        let jumps = |x: f64| {
            let up = x < 0.3 && ((x * 1000.0) as u32).is_multiple_of(2);
            channel(&[least * if up { 1.5 } else { 0.5 }], &[1.0, 3.0, 3.0, 1.0])
        };
        for work in [5_000, 10_000] {
            let (r, _) = count(jumps, &zone, &Limits { nodes: 100_000, work });
            let tail = r.last().unwrap();
            assert!(tail.state == State::AbsentAtNodes && tail.from < 0.35, "{r:?}");
        }
    }

    /// Исчерпан объём, а «нет» только на концах крупного участка: это не
    /// «проверено в точках», а «не определено».
    #[test]
    fn m_k_042_wide_unchecked_absence_is_unknown() {
        let zone = law(5, &[2.1, 1.8, 1.8]);
        let weak = |x: f64| channel(&[1.0 + x], &[1.0, 3.0, 3.0, 1.0]);
        let (r, calls) = count(weak, &zone, &Limits { nodes: 400, work: 1 });
        assert_eq!(r, [Stretch { from: 0.0, to: 1.0, state: State::Unknown }]);
        assert_eq!(calls, 5);
        assert_eq!(count(weak, &zone, &LIMITS).0[0].state, State::Absent);
    }

    /// У одного из каналов сокращён множитель p: смесь — не то семейство, и
    /// доказательство не начинается (R-5.6b-15).
    #[test]
    fn m_k_042_a_cancelled_factor_stops_the_proof() {
        let zone = law(5, &[2.1, 1.8, 1.8]);
        let whole = channel(&[1.0, 0.5], &[1.0, 3.0, 3.0, 1.0, 0.0]);
        let other = channel(&[2.0, 0.5], &[1.0, 3.0, 3.0, 1.0, 0.0]);
        let cancelled = channel(&[1.0], &[1.0, 3.0, 3.0, 1.0]);
        assert_eq!(cancelled.shape(), [(1, 3, 0), (1, 0, 0)]);
        assert_eq!(whole.shape(), [(1, 4, 1), (1, 1, 0)]);
        for (a, b) in [(&whole, &cancelled), (&cancelled, &whole)] {
            assert_eq!(prove(a, b, &zone, 1e3, &()).unwrap(), (false, 0));
        }
        assert!(prove(&whole, &other, &zone, 1e3, &()).unwrap().1 > 0);
        assert!(prove(&cancelled, &cancelled, &zone, 1e3, &()).unwrap().0);
    }

    #[test]
    fn m_k_042_sweep_obeys_cancellation() {
        /// Отмена на девятом канале.
        struct After<'a>(&'a AtomicUsize);
        impl Cancel for After<'_> {
            fn is_cancelled(&self) -> bool {
                self.0.load(Relaxed) > 8
            }
        }
        let calls = AtomicUsize::new(0);
        let build = |_: f64| -> Result<Channel> {
            calls.fetch_add(1, Relaxed);
            Ok(channel(&[2.0], &[1.0, 0.0]))
        };
        let r = existence(0.0, 1.0, build, &relay(), 1e3, &After(&calls));
        assert_eq!(r, Err(Error::Cancelled));
        assert_eq!(calls.load(Relaxed), 9);
    }
}
