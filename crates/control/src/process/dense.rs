//! Выход между узлами выдачи: моменты принятых шагов и плотный вывод y и ẏ
//! (М-F-014, М-F-018). Нужен показателям: узкий выброс может целиком лежать
//! внутри одного интервала сетки, и по узлам его не видно.

use tay4_core::ode::{Quartic, Step, resolution};
use tay4_core::{Error, Result};

use crate::process::drive::Drive;
use crate::scheme::Position;
use crate::signal::{Side, Timeline};

/// Накопитель шагов: y без добавки g — линейная функция состояний W.
#[derive(Clone, Debug)]
pub(crate) struct Track {
    /// Номер первого состояния W и множители выхода.
    first: usize,
    weights: Vec<f64>,
    steps: Vec<Quartic>,
    /// Наибольшее число шагов: доля памяти расчёта.
    limit: usize,
    /// Начало окна: шаги предыстории не хранятся.
    from: f64,
}

impl Track {
    pub(crate) fn new((first, weights): (usize, &[f64]), max_bytes: usize, from: f64) -> Self {
        let limit = max_bytes / size_of::<Quartic>();
        Self { first, weights: weights.to_vec(), steps: Vec::new(), limit, from }
    }

    pub(crate) fn push(&mut self, step: &Step<'_>) -> Result<()> {
        if step.end() <= self.from {
            return Ok(());
        }
        if self.steps.len() >= self.limit {
            return Err(Error::HistoryMemory);
        }
        self.steps.try_reserve(1).map_err(|_| Error::HistoryMemory)?;
        self.steps.push(step.combine(self.first, &self.weights));
        Ok(())
    }

    /// Поместится ли ещё столько шагов.
    pub(crate) fn fits(&self, more: usize) -> bool {
        self.steps.len().saturating_add(more) <= self.limit
    }

    pub(crate) fn bytes(&self) -> usize {
        size_of_val(&self.steps[..])
    }

    pub(crate) fn view<'a>(&'a self, line: &'a Timeline, drive: &'a Drive) -> Dense<'a> {
        Dense { track: self, line, drive }
    }
}

/// y(t) и ẏ(t) основного режима в любой момент посчитанной части окна.
///
/// Внутри шага обе функции гладкие, а каждое событие — фронт, приход скачка,
/// переключение N — стоит на границе шага. Поэтому вершины ищут между соседними
/// [`Dense::moments`]: там, где ẏ меняет знак. М-F-014, М-K-094.
#[derive(Clone, Copy, Debug)]
pub struct Dense<'a> {
    track: &'a Track,
    line: &'a Timeline,
    drive: &'a Drive,
}

impl Dense<'_> {
    /// Границы принятых шагов по возрастанию: начало окна, затем конец каждого
    /// шага. Пусто, если счёт ещё не начат. Это не узлы: в среднее хвоста и в
    /// счёт точек они не входят.
    pub fn moments(&self) -> impl Iterator<Item = f64> + '_ {
        let steps = &self.track.steps;
        let first = steps.first().map(|s| s.start.max(self.track.from));
        first.into_iter().chain(steps.iter().map(|s| s.end))
    }

    /// y и ẏ в момент `t`; на границе шага — с нужной стороны, [`Side::At`] —
    /// справа. `None` — момент вне посчитанной части окна.
    ///
    /// Точность y — допуск траектории E_тр. Скорость — производная того же
    /// многочлена, поэтому её нуль — вершина именно этого y; на границах шагов
    /// она равна правой части.
    #[must_use]
    pub fn at(&self, t: f64, side: Side) -> Option<(f64, f64)> {
        let steps = &self.track.steps;
        let (first, last) = (steps.first()?, steps.last()?);
        // Последний шаг вправе не дойти до узла на разрешение по времени.
        let end = last.end + resolution(last.end);
        if !(t >= first.start.max(self.track.from) && t <= end) {
            return None;
        }
        let i = match side {
            Side::Left => steps.partition_point(|s| s.end < t),
            Side::At | Side::Right => steps.partition_point(|s| s.end <= t),
        };
        let step = &steps[i.min(steps.len() - 1)];
        let (g, slope) = self.disturbance(step, t);
        Some((step.value(t) + g, step.rate(t) + slope))
    }

    /// g и ġ на шаге. Фронт стоит на его границе с точностью до разрешения по
    /// времени, поэтому сторону задаёт не сам момент, а точка строго внутри.
    fn disturbance(&self, step: &Quartic, t: f64) -> (f64, f64) {
        let edge = 2.0 * resolution(step.end);
        let inside = if step.end - step.start > 4.0 * edge {
            t.clamp(step.start + edge, step.end - edge)
        } else {
            0.5 * (step.start + step.end)
        };
        let value = |t| self.line.value(Position::InG, t, Side::At);
        if self.drive.is_level() {
            (value(inside), 0.0)
        } else {
            (value(t), self.line.slope(Position::InG, inside, Side::At))
        }
    }
}
