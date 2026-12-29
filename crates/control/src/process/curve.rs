//! Готовая кривая: столбцы t и значение, скачки — парой точек (ADR-0004,
//! «Скачок»; М-F-019).

use tay4_core::ode::{Kind, Trajectory};

/// Относительная разница сторон, ниже которой скачка нет: точность чтения
/// истории и допуск интегратора (М-F-013).
const SAME: f64 = 1e-8;
/// То же для значений около нуля.
const SAME_ABS: f64 = 1e-11;

/// Какая из двух точек скачка — узел сетки выдачи. ADR-0004.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JumpNode {
    /// Правая: скачок в узле.
    Right,
    /// Ни одна: скачок между узлами. Показатели обе точки пропускают.
    None,
}

/// Скачок: точка `at` — предел слева, `at + 1` — справа, абсцисса общая.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Jump {
    /// Номер левой точки.
    pub at: usize,
    /// Узел сетки.
    pub node: JumpNode,
}

/// Кривые с общими точками. Время не убывает; равные соседние времена — только у
/// скачка.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve {
    /// Время, с.
    pub t: Vec<f64>,
    /// Значения: по столбцу на величину, длина — как у `t`.
    pub columns: Vec<Vec<f64>>,
    /// Скачки по порядку: в каждом меняется хотя бы одна величина.
    pub jumps: Vec<Jump>,
}

impl Curve {
    /// Столбцы `columns` траектории вместе со скачками. Значение до начала опыта
    /// в кривую не входит: она начинается с правого предела в первом узле.
    /// Стороны, которые различает только погрешность счёта, скачком не считаются.
    /// Номера, которого в траектории нет, в ответе тоже нет: столбец пуст.
    #[must_use]
    pub fn new(trajectory: &Trajectory, columns: &[usize]) -> Self {
        let mut out = Self { columns: vec![Vec::new(); columns.len()], ..Self::default() };
        let Some(&first) = trajectory.times().first() else { return out };
        let events = trajectory.events.iter();
        let mut events = events.filter(|e| e.kind != Kind::Start && e.t > first).peekable();
        for (k, &t) in trajectory.times().iter().enumerate() {
            while let Some(event) = events.next_if(|e| e.t <= t) {
                let (at, left, mut right) = (event.t, &event.left, &event.right);
                // Несколько событий в один момент — один скачок.
                while let Some(last) = events.next_if(|e| e.t == at) {
                    right = &last.right;
                }
                if columns.iter().any(|&c| is_jump(left.get(c), right.get(c))) {
                    let node = if at < t { JumpNode::None } else { JumpNode::Right };
                    out.jumps.push(Jump { at: out.t.len(), node });
                    out.push(at, left, columns);
                    if at < t {
                        out.push(at, right, columns);
                    }
                }
            }
            out.push(t, trajectory.row(k).unwrap_or(&[]), columns);
        }
        out
    }

    fn push(&mut self, t: f64, row: &[f64], columns: &[usize]) {
        self.t.push(t);
        for (to, &c) in self.columns.iter_mut().zip(columns) {
            to.extend(row.get(c));
        }
    }

    /// Значения величины номер `i`; пусто, если её нет.
    #[must_use]
    pub fn column(&self, i: usize) -> &[f64] {
        self.columns.get(i).map_or(&[], Vec::as_slice)
    }
}

fn is_jump(left: Option<&f64>, right: Option<&f64>) -> bool {
    let (Some(left), Some(right)) = (left, right) else { return false };
    (left - right).abs() > SAME * left.abs().max(right.abs()) + SAME_ABS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sides_within_the_error_are_not_a_jump() {
        let jump = |a: f64, b: f64| is_jump(Some(&a), Some(&b));
        assert!(!jump(1.0, 1.0 + 0.9e-8) && jump(1.0, 1.0 + 1.1e-8));
        assert!(!jump(0.0, 0.9e-11) && jump(0.0, 1.1e-11));
        assert!(jump(-1.0, 1.0) && !jump(1e6, 1e6 + 1e-3));
        assert!(!is_jump(None, Some(&1.0)) && !is_jump(Some(&1.0), None));
    }
}
