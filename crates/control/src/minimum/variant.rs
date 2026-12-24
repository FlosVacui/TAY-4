//! Один вариант перебора: сборка, время регулирования, процесс, интегралы.
//! М-G-004…М-G-007, М-G-009.

use tay4_core::ode::{Event, Options, Sink, Trajectory};
use tay4_core::poly::RBig;

use crate::error::LoopReason;
use crate::process::curve::Curve;
use crate::process::error::Halt;

/// Почему вариант пропущен. В число просчитанных и в лучшие он не входит.
/// М-G-009.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Skip {
    /// «Неустойчив»: есть корень правее −0,03. М-G-004.
    Unstable,
    /// «На пороге»: −0,03 внутри погрешности корней. М-G-004.
    OnThreshold,
    /// «Корни не посчитаны». ОМ-G-5.
    NoRoots,
    /// «Узел вне диапазона»: значение буквы не представимо в f64. М-G-002.
    NodeOutOfRange,
    /// «Вырождение петли», MSG-011 в узле.
    DegenerateLoop(LoopReason),
    /// «Запаздывание G меньше разрешения шага», MSG-072; только режим 1.1.
    DelayBelowStep,
    /// Отказ процесса.
    Process(Halt),
}

/// Оценки варианта и границы их ошибок. М-G-007, М-G-008.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scores {
    /// I₁ = ∫|e|dt, I₂ = ∫e²dt и tрег, с.
    pub values: [f64; 3],
    /// Граница ошибки каждой; у tрег — ноль. Основной режим — допуск ПД-25,
    /// режим 1.1 — ошибка правых прямоугольников h·TV по отсчётам, без ошибки
    /// траектории РК4: для неё нужен второй счёт.
    pub errors: [f64; 3],
}

/// Предупреждения о варианте, который посчитан.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Marks {
    /// Режим 1.1: корни не найдены, шаг РК4 не проверен. М-F-011.
    pub(crate) step_unchecked: bool,
    /// Режим 1.1: импульс короче шага, площадь не сохранена. М-F-011.
    pub(crate) short_pulse: bool,
    /// Большие воздействия вычитаются: точность y хуже допуска. М-F-010.
    pub(crate) rounding: bool,
}

/// Вариант перебора.
#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    /// Номер обхода m = j·(n_A + 1) + i. М-G-002.
    pub number: u64,
    /// Номера узлов по A и по B.
    pub index: [usize; 2],
    /// Значения A и B; буквы нет — ноль, узел вне диапазона — NaN.
    pub letters: [f64; 2],
    /// Оценки или причина пропуска.
    pub outcome: Result<Scores, Skip>,
    /// Кривая e(t), если заказана и вариант посчитан. Её нет и у посчитанного, если
    /// скачки не поместились в память. М-G-010.
    pub curve: Option<Curve>,
}

/// Приёмник процесса варианта. Столбцы: e, y.
pub(crate) struct Trace {
    top_y: f64,
    top_e: f64,
    /// Полные вариации |e| и e² по отсчётам.
    variation: [f64; 2],
    last: Option<f64>,
    pub(crate) curve: Option<Trajectory>,
}

impl Trace {
    /// `curve` — предел памяти событий кривой, байт; `None` — кривая не нужна.
    pub(crate) fn new(curve: Option<usize>) -> Self {
        let curve = curve.map(Trajectory::with_log_limit);
        Self { top_y: 0.0, top_e: 0.0, variation: [0.0; 2], last: None, curve }
    }

    /// Передать кривой. Не поместилась — вариант остаётся без кривой: на числа она не
    /// влияет.
    fn draw(&mut self, f: impl FnOnce(&mut Trajectory) -> tay4_core::Result<()>) {
        if self.curve.as_mut().is_some_and(|c| f(c).is_err()) {
            self.curve = None;
        }
    }

    /// Границы ошибок I₁ и I₂ на горизонте `t`. М-G-008, ПД-25.
    pub(crate) fn errors(&self, t: f64, compat_step: Option<f64>) -> [f64; 3] {
        if let Some(h) = compat_step {
            return [h * self.variation[0], h * self.variation[1], 0.0];
        }
        let Options { rtol, atol, .. } = Options::default();
        let trajectory = 100.0 * (rtol * self.top_y + atol);
        let first = t * trajectory;
        [first, 2.0 * first * self.top_e, 0.0]
    }
}

impl Sink for Trace {
    fn begin(&mut self, nodes: usize, width: usize) -> tay4_core::Result<()> {
        self.draw(|c| c.begin(nodes, width));
        Ok(())
    }

    fn node(&mut self, t: f64, row: &[f64]) -> tay4_core::Result<()> {
        if let &[e, y] = row {
            let size = e.abs();
            self.top_e = self.top_e.max(size);
            self.top_y = self.top_y.max(y.abs());
            if let Some(last) = self.last.replace(size) {
                self.variation[0] += (size - last).abs();
                // |e₁² − e₂²| без квадратов: они могут переполниться
                self.variation[1] += (size - last).abs() * (size + last);
            }
        }
        self.draw(|c| c.node(t, row));
        Ok(())
    }

    fn event(&mut self, event: Event) -> tay4_core::Result<()> {
        self.draw(|c| c.event(event));
        Ok(())
    }
}

/// Число выходных интервалов N = 20/Step; Step — один из пяти. М-G-005.
pub(crate) fn intervals(step: &RBig) -> usize {
    let n = if *step > RBig::ZERO { RBig::from(20) / step } else { RBig::ZERO };
    usize::try_from(&n.round()).unwrap_or(0)
}
