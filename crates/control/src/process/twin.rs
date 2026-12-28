//! Проверка чувствительности: та же схема с допусками вдесятеро строже.
//!
//! Интегратор держит в допуске ошибку одного шага. Дальше она растёт так, как велит
//! сама схема, и по кривой этого не видно. Быстро растёт она в двух случаях: после
//! частых переключений, когда каждое сдвигает моменты следующих, и у полинома, наклон
//! которого при большом входе не ограничен. Такой расчёт повторяется, и кривые
//! сравниваются (М-F-016). Так же проверяется расчёт с запасными шагами: на них
//! точность держит не допуск, а округление времени (М-F-013).

use tay4_core::ode::{Dopri5, Event, Kind, Options, Sink, Step, WithIntegrals};
use tay4_core::{Error, Result};

use crate::process::flow::Flow;
use crate::scheme::Position;
use crate::signal::Side;

/// Столько пересечений порогов N — уже частые переключения. Повтор удваивает
/// работу, поэтому обычным релейным схемам он не достаётся.
const MANY: u32 = 100;
/// Моментов сравнения на окно.
const POINTS: usize = 256;
/// Во сколько раз строже допуски двойника.
const TIGHTER: f64 = 0.1;
/// Пределы переключений и шагов двойника: две-три секунды счёта. Дальше кривая не
/// проверена.
const MAX_SWITCHES: u32 = 150_000;
const MAX_STEPS: u64 = 700_000;
/// Двойнику полинома хватает 10^(1/5) ≈ 1,6 от шагов основного расчёта: порядок
/// метода — пятый. Здесь — с запасом.
const SHARE: u64 = 3;
/// Запас при пересчёте с меньшим допуском: ошибка ему пропорциональна, но не ровно.
const RESERVE: f64 = 5.0;
/// Наименьший rtol, при котором ошибка ещё убывает вместе с допуском: дальше её
/// держит округление f64.
const FINEST: f64 = 1e-14;
/// Двойник сделал больше шагов хотя бы на эту долю — значит, шаг держит допуск.
/// Меньше — его держат запаздывание, сетка или события, и пересчёт повторил бы то же.
const HELD: f64 = 1e-3;

/// С какого момента кривая расходится с проверочной. М-F-016.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sensitivity {
    /// Первый момент, где разность y больше допуска траектории или где проверка
    /// остановилась, с.
    pub from: f64,
    /// Наибольшая разность y. `None` — неизвестна: переключений слишком много, и
    /// дальше `from` кривая не проверена.
    pub error: Option<f64>,
}

/// Допуск траектории E_тр при наибольшем |y| = `top`, κ = 100. ПД-1.
fn allowed(top: f64) -> f64 {
    let Options { rtol, atol, .. } = Options::default();
    100.0 * (rtol * top + atol)
}

/// Интегратор основного режима — с интегралами или без них.
#[derive(Clone, Debug)]
pub(crate) enum Solver {
    Main(Box<Dopri5<Flow>>),
    Integrals(Box<Dopri5<WithIntegrals<Flow>>>),
}

/// Одинаковый вызов для обоих видов.
macro_rules! each {
    ($solver:expr, $s:ident => $body:expr) => {
        match $solver {
            Solver::Main($s) => $body,
            Solver::Integrals($s) => $body,
        }
    };
}
pub(crate) use each;

/// y без воздействия g в равномерных моментах окна: само g у обоих расчётов одно.
#[derive(Clone, Debug)]
pub(crate) struct Samples {
    first: usize,
    weights: Vec<f64>,
    from: f64,
    to: f64,
    values: Vec<f64>,
    /// Наибольший |y| от начала расчёта до шага, в котором лежит момент.
    tops: Vec<f64>,
    /// Пересечений порогов и переключений скачком с начала расчёта.
    crossings: u32,
    switches: u32,
    /// Когда переключения стали частыми.
    many_at: f64,
}

impl Samples {
    fn new((first, weights): (usize, &[f64]), from: f64, to: f64) -> Self {
        Self {
            first,
            weights: weights.to_vec(),
            from,
            to,
            values: Vec::with_capacity(POINTS),
            tops: Vec::with_capacity(POINTS),
            crossings: 0,
            switches: 0,
            many_at: 0.0,
        }
    }

    fn moment(&self, i: usize) -> f64 {
        self.from + (self.to - self.from) * (i + 1) as f64 / POINTS as f64
    }

    pub(crate) fn pass(&mut self, step: &Step<'_>) {
        let mut line = None;
        while self.values.len() < POINTS && self.moment(self.values.len()) <= step.end() {
            let line = line.get_or_insert_with(|| step.combine(self.first, &self.weights));
            self.values.push(line.value(self.moment(self.values.len())));
            self.tops.push(step.sizes()[1]);
        }
    }

    pub(crate) fn count(&mut self, event: &Event) {
        // Нуль ошибки e делит шаг ради I₁, к N он не относится
        let own = |id| id != WithIntegrals::<Flow>::ZERO;
        let crossed = matches!(event.kind, Kind::Cross(s) if own(s.id));
        self.switches = self.switches.saturating_add(u32::from(event.counted));
        if crossed {
            self.crossings = self.crossings.saturating_add(1);
            if self.crossings == MANY {
                self.many_at = event.t;
            }
        }
    }
}

/// Приёмник двойника: кривая не нужна, только моменты сравнения.
impl Sink for &mut Samples {
    fn node(&mut self, _: f64, _: &[f64]) -> Result<()> {
        Ok(())
    }
    fn event(&mut self, event: Event) -> Result<()> {
        self.count(&event);
        Ok(())
    }
    fn step(&mut self, step: &Step<'_>) -> Result<()> {
        self.pass(step);
        Ok(())
    }
}

/// Проверка расчёта: снимок в начале окна, а после частых переключений — двойник.
#[derive(Clone, Debug)]
pub(crate) struct Check {
    /// Двойник или снимок, из которого он получится.
    solver: Solver,
    runs: bool,
    /// Полином: проверка нужна и без переключений.
    curved: bool,
    /// Что показал основной расчёт на этом окне и что — двойник.
    pub(crate) own: Samples,
    twin: Samples,
    found: Option<Sensitivity>,
    /// Во сколько раз ошибка больше допуска траектории — наибольшее по моментам.
    excess: f64,
    /// Меньший допуск меняет шаги, а не только двоичные знаки.
    held: bool,
}

impl Check {
    /// Проверка нужна там, где у N есть пороги или нет предела у наклона.
    pub(crate) fn new(solver: &Solver, to: f64) -> Option<Self> {
        let flow = flow(solver);
        let curved = flow.is_curved();
        if !flow.has_thresholds() && !curved {
            return None;
        }
        let from = each!(solver, s => s.time());
        let own = Samples::new(flow.output_weights(), from, to);
        let twin = own.clone();
        let solver = solver.clone();
        let (found, excess, held) = (None, 0.0, false);
        Some(Self { solver, runs: false, curved, own, twin, found, excess, held })
    }

    /// Следующее окно до `to`. Двойник, если он уже есть, продолжает сам себя:
    /// иначе накопленная разность пропала бы.
    pub(crate) fn next(&mut self, solver: &Solver, to: f64) {
        let from = each!(solver, s => s.time());
        if !self.runs {
            self.solver = solver.clone();
        }
        for all in [&mut self.own, &mut self.twin] {
            all.values.clear();
            all.tops.clear();
            (all.from, all.to) = (from, to);
        }
    }

    pub(crate) fn solver_mut(&mut self) -> &mut Solver {
        &mut self.solver
    }

    pub(crate) fn found(&self) -> Option<Sensitivity> {
        self.found
    }

    /// Настройки, с которыми кривая должна уложиться в допуск траектории: ошибка
    /// пропорциональна допуску шага. `None` — разность неизвестна, шаг держит не допуск
    /// или чисел f64 не хватит. М-F-016.
    pub(crate) fn finer(&self, now: &Options) -> Option<Options> {
        self.found?.error.filter(|_| self.held)?;
        let share = 1.0 / (RESERVE * self.excess);
        let options = Options { rtol: now.rtol * share, atol: now.atol * share, ..*now };
        (options.rtol >= FINEST).then_some(options)
    }

    /// Нужен ли двойник после счёта основного расчёта. `coarse` — в нём были запасные
    /// шаги.
    pub(crate) fn is_needed(&self, coarse: bool) -> bool {
        (self.curved || coarse || self.own.crossings >= MANY)
            && self.found.is_none_or(|f| f.error.is_some())
    }

    /// Довести двойника до `end` — времени основного расчёта — и сравнить.
    /// `steps` — шаги основного расчёта, `halted` — он остановился раньше конца окна,
    /// `coarse` — в нём были запасные шаги.
    ///
    /// Ошибка в момент t сравнивается с допуском по наибольшему |y| **до** t. По всему
    /// окну нельзя: рост в его конце спрятал бы ошибку, которая была раньше.
    ///
    /// # Errors
    /// Только отмена: остальные отказы двойника — тоже ответ.
    pub(crate) fn run(
        &mut self,
        end: f64,
        steps: u64,
        halted: bool,
        coarse: bool,
        cancel: &impl tay4_core::cancel::Cancel,
    ) -> Result<()> {
        if self.own.switches > MAX_SWITCHES {
            // Двойник до конца не дойдёт: считать его незачем
            let from = self.found.map_or(self.own.many_at, |f| f.from);
            self.found = Some(Sensitivity { from, error: None });
            return Ok(());
        }
        // Проверка нужна и без частых переключений
        let whole = self.curved || coarse;
        let limit = if whole { MAX_STEPS.max(SHARE.saturating_mul(steps)) } else { MAX_STEPS };
        let factor = if self.runs { 1.0 } else { TIGHTER };
        self.runs = true;
        each!(&mut self.solver, s => s.tighten(factor, MAX_SWITCHES, limit));
        let mut sink = &mut self.twin;
        let result = if each!(&self.solver, s => s.time()) < end {
            each!(&mut self.solver, s => s.run(&[end], cancel, &mut sink))
        } else {
            Ok(())
        };
        if result == Err(Error::Cancelled) {
            return Err(Error::Cancelled);
        }
        let twin = each!(&self.solver, s => s.stats());
        self.held = (twin.accepted + twin.rejected) as f64 > (1.0 + HELD) * steps as f64;
        let (line, _) = flow(&self.solver).disturbance();
        let mut worst = 0.0_f64;
        let mut from = None;
        for (i, (a, b)) in self.own.values.iter().zip(&self.twin.values).enumerate() {
            let apart = (a - b).abs();
            worst = worst.max(apart);
            let t = self.own.moment(i);
            let y = (a + line.value(Position::InG, t, Side::At)).abs();
            let excess = apart / allowed(y.max(self.own.tops[i]));
            self.excess = self.excess.max(excess);
            if excess > 1.0 && from.is_none() {
                from = Some(t);
            }
        }
        let error = self.found.and_then(|f| f.error).unwrap_or(0.0).max(worst);
        let from = self.found.map(|f| f.from).or(from);
        // Процесс уходит в бесконечность: двойник останавливается там же, и это не
        // расхождение, если моменты сравнения он прошёл все
        let same_end = halted && whole && self.twin.values.len() >= self.own.values.len();
        let result = if same_end { Ok(()) } else { result };
        self.found = match result {
            Ok(()) => from.map(|from| Sensitivity { from, error: Some(error) }),
            Err(_) => {
                let from = from.unwrap_or_else(|| each!(&self.solver, s => s.time()));
                Some(Sensitivity { from, error: None })
            }
        };
        Ok(())
    }

    pub(crate) fn bytes(&self) -> usize {
        let samples = 2 * (size_of_val(&self.own.values[..]) + size_of_val(&self.twin.values[..]));
        each!(&self.solver, s => s.snapshot_bytes()) + samples
    }
}

pub(crate) fn flow(solver: &Solver) -> &Flow {
    match solver {
        Solver::Main(s) => s.system(),
        Solver::Integrals(s) => s.system().inner(),
    }
}

pub(crate) fn flow_mut(solver: &mut Solver) -> &mut Flow {
    match solver {
        Solver::Main(s) => s.system_mut(),
        Solver::Integrals(s) => s.system_mut().inner_mut(),
    }
}
