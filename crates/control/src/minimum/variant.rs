//! Один вариант перебора: сборка, время регулирования, процесс, интегралы.
//! М-G-004…М-G-007, М-G-009.

use tay4_core::ode::{Event, Options, Sink, Trajectory};
use tay4_core::poly::RBig;

use crate::error::LoopReason;
use crate::process::curve::Curve;
use crate::process::error::Halt;
use crate::process::twin::Sensitivity;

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

impl Skip {
    /// Вариант неустойчив: есть корень правее порога или процесс расходится до
    /// переполнения. Лучшим такой быть не может.
    #[must_use]
    pub const fn is_unstable(self) -> bool {
        matches!(self, Self::Unstable | Self::Process(Halt::Overflow))
    }

    /// Системы в узле нет: 1 + K = 0. Мгновенная петля через N сюда не входит:
    /// система есть, но счёт её не разрешает.
    #[must_use]
    pub const fn is_degenerate(self) -> bool {
        matches!(self, Self::DegenerateLoop(reason) if !matches!(reason, LoopReason::NonlinearLoop))
    }

    /// Причина — в счёте, а не в варианте: каким он был бы, неизвестно, и лучший мог
    /// оказаться среди таких.
    #[must_use]
    pub const fn is_uncounted(self) -> bool {
        !self.is_unstable() && !self.is_degenerate()
    }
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
    /// Отрезок [0; T], на котором посчитаны I₁ и I₂, — T, с. В основном режиме он
    /// один на весь перебор, в режиме 1.1 — свой у каждого варианта. М-G-005.
    pub horizon: f64,
}

/// Предупреждения о варианте, который посчитан.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Marks {
    /// Режим 1.1: корни не найдены, шаг РК4 не проверен. М-F-011.
    pub(crate) step_unchecked: bool,
    /// Режим 1.1: импульс короче шага, площадь не сохранена. М-F-011.
    pub(crate) short_pulse: bool,
    /// Большие воздействия вычитаются: точность y хуже допуска. М-F-010.
    pub(crate) rounding: bool,
    /// Второй расчёт разошёлся с этим; у непроверенного варианта — `None`. М-F-016.
    pub(crate) sensitivity: Option<Sensitivity>,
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
    /// вариант не попал в [`crate::minimum::Limits::max_curves`] или точек слишком
    /// много: тогда её даёт [`crate::minimum::Search::curve`]. М-G-010.
    pub curve: Option<Curve>,
}

/// Приёмник процесса варианта. Столбцы: e, y.
pub(crate) struct Trace<'a> {
    top_y: f64,
    top_e: f64,
    /// Полные вариации |e| и e² по отсчётам.
    variation: [f64; 2],
    last: Option<f64>,
    curve: Option<Trajectory>,
    /// Конец отрезка и доля пути, о которой пора сообщить.
    end: f64,
    next: f64,
    tell: &'a dyn Fn(f64),
}

impl<'a> Trace<'a> {
    /// `curve` — предел памяти событий кривой, байт; `None` — кривая не нужна.
    /// `tell` получает пройденную долю отрезка [0; `end`], не чаще ста раз.
    pub(crate) fn new(curve: Option<usize>, end: f64, tell: &'a dyn Fn(f64)) -> Self {
        let curve = curve.map(Trajectory::with_log_limit);
        let variation = [0.0; 2];
        Self { top_y: 0.0, top_e: 0.0, variation, last: None, curve, end, next: 0.01, tell }
    }

    /// Кривая e(t).
    pub(crate) fn curve(self) -> Option<Curve> {
        self.curve.map(|t| Curve::new(&t, &[0]))
    }

    /// Передать кривой. Не поместилась — вариант остаётся без кривой: на числа она не
    /// влияет.
    fn draw(&mut self, f: impl FnOnce(&mut Trajectory) -> tay4_core::Result<()>) {
        if self.curve.as_mut().is_some_and(|c| f(c).is_err()) {
            self.curve = None;
        }
    }

    /// Границы ошибок I₁ и I₂. М-G-008, ПД-25.
    pub(crate) fn errors(&self, compat_step: Option<f64>) -> [f64; 3] {
        if let Some(h) = compat_step {
            return [h * self.variation[0], h * self.variation[1], 0.0];
        }
        let Options { rtol, atol, .. } = Options::default();
        let trajectory = 100.0 * (rtol * self.top_y + atol);
        let first = self.end * trajectory;
        [first, 2.0 * first * self.top_e, 0.0]
    }
}

impl Sink for Trace<'_> {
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
        let share = t / self.end;
        if share >= self.next {
            (self.tell)(share);
            self.next = share + 0.01;
        }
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
