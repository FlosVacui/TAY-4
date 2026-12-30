//! Проверка чувствительности: та же схема с допусками вдесятеро строже.
//!
//! Интегратор держит в допуске ошибку одного шага. Дальше она растёт так, как велит
//! сама схема, и по кривой этого не видно. Быстро растёт она в двух случаях: у закона с
//! порогами каждое переключение сдвигает моменты следующих, а у полинома наклон при
//! большом входе не ограничен. Поэтому расчёт с таким законом всегда повторяется, и
//! кривые сравниваются (М-F-016). На запасных шагах точность держит округление времени
//! (М-F-013), и это видно там же.

use tay4_core::ode::{Dopri5, Event, Kind, Options, Sink, Step, WithIntegrals};
use tay4_core::{Error, Result};

use crate::process::flow::Flow;
use crate::scheme::Position;
use crate::signal::Side;

/// Столько пересечений порогов N — уже частые переключения. С этого момента кривая не
/// проверена, если повторять расчёт бесполезно.
const MANY: u32 = 100;
/// Моментов сравнения на окно.
const POINTS: usize = 256;
/// Во сколько раз строже допуски двойника.
const TIGHTER: f64 = 0.1;
/// Предел переключений двойника. Дальше кривая не проверена.
const MAX_SWITCHES: u32 = 150_000;
/// Шагов у двойника — не больше `SHARE` от основного расчёта и ещё `SPARE`. Порядок
/// метода пятый, и обычно хватает 10^(1/5) ≈ 1,6. Кому не хватило, дальше не проверен.
const SHARE: u64 = 3;
const SPARE: u64 = 10_000;
/// Запас при пересчёте с меньшим допуском: ошибка ему пропорциональна, но не ровно.
const RESERVE: f64 = 5.0;
/// Наименьший rtol, при котором ошибка ещё убывает вместе с допуском: дальше её
/// держит округление f64.
const FINEST: f64 = 1e-14;
/// Двойник сделал больше шагов хотя бы на эту долю, не считая тех, что держит
/// запаздывание или период, — значит, шаг держит допуск. Меньше — его держат сетка или
/// события, и пересчёт повторил бы то же.
const HELD: f64 = 1e-3;

/// Какая разность видна, доля наибольшего |y|. Показатели пишутся пятью цифрами, и
/// половина единицы пятой — 5·10⁻⁶. Запас впятеро: сама ошибка бывает больше разности
/// двух расчётов, на эталонах — до 2,7 раза.
const VISIBLE: f64 = 1e-6;

/// С какого момента кривая расходится с проверочной. Расхождение, которого в пяти
/// значащих цифрах не видно, сюда не попадает. М-F-016.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sensitivity {
    /// До этого момента кривая гарантирована: в нём разность y впервые больше допуска
    /// траектории или проверка остановилась, с.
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

/// С какой разности о ней надо сказать: она больше допуска и её видно в пяти цифрах.
/// Допуск частых переключений κ = max(100; 3n) сюда не входит: до 333 переключений он
/// меньше видимого, а дальше скрыл бы ошибку в показанных цифрах. М-F-016.
fn noticed(top: f64) -> f64 {
    allowed(top).max(VISIBLE * top)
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
    marks: Vec<Mark>,
    /// Конец последнего принятого шага.
    last: Mark,
    /// Последний выданный узел: им кончается готовая часть, если счёт остановился раньше
    /// конца окна.
    node: Option<Mark>,
    /// Ещё один момент сравнения — такой узел основного расчёта.
    extra: Option<f64>,
    /// Пересечений порогов и переключений скачком с начала расчёта.
    crossings: u32,
    switches: u32,
    /// Когда переключения стали частыми.
    many_at: f64,
}

/// y в моменте сравнения.
#[derive(Clone, Copy, Debug, Default)]
struct Mark {
    t: f64,
    value: f64,
    /// Наибольший |y| от начала расчёта до шага, в котором лежит момент.
    top: f64,
}

impl Samples {
    fn new((first, weights): (usize, &[f64]), from: f64, to: f64) -> Self {
        Self {
            first,
            weights: weights.to_vec(),
            from,
            to,
            marks: Vec::with_capacity(POINTS),
            last: Mark::default(),
            node: None,
            extra: None,
            crossings: 0,
            switches: 0,
            many_at: 0.0,
        }
    }

    fn moment(&self, i: usize) -> f64 {
        self.from + (self.to - self.from) * (i + 1) as f64 / POINTS as f64
    }

    pub(crate) fn pass(&mut self, step: &Step<'_>) {
        // Моменты сравнения бывают не на каждом шаге, а многочлен — дороже самого конца
        let mut line = None;
        let mut value =
            |t: f64| line.get_or_insert_with(|| step.combine(self.first, &self.weights)).value(t);
        let top = step.sizes()[1];
        while self.marks.len() < POINTS && self.moment(self.marks.len()) <= step.end() {
            let t = self.moment(self.marks.len());
            self.marks.push(Mark { t, value: value(t), top });
        }
        if let Some(t) = self.extra.filter(|&t| t <= step.end()) {
            self.node = Some(Mark { t, value: value(t), top });
            self.extra = None;
        }
        let value = step.combine_end(self.first, &self.weights);
        self.last = Mark { t: step.end(), value, top };
    }

    /// Выдан узел `t`.
    pub(crate) fn given(&mut self, t: f64) {
        self.node = Some(self.last).filter(|m| m.t == t);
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
    /// Шагов сделано основным расчётом до этого окна.
    before: u64,
    /// Что показал основной расчёт на этом окне и что — двойник.
    pub(crate) own: Samples,
    twin: Samples,
    found: Option<Sensitivity>,
    /// Первый момент, где разность больше допуска траектории, хотя бы и невидимая.
    left: Option<f64>,
    /// Наибольшая разность y, в том числе невидимая.
    worst: f64,
    /// Во сколько раз ошибка больше допуска траектории при κ = 100 — наибольшее по
    /// моментам: до него и доводит пересчёт.
    excess: f64,
    /// Меньший допуск меняет шаги, а не только двоичные знаки.
    held: bool,
}

impl Check {
    /// Проверка нужна там, где у N есть пороги или нет предела у наклона.
    pub(crate) fn new(solver: &Solver, to: f64) -> Option<Self> {
        let flow = flow(solver);
        if !flow.has_thresholds() && !flow.is_curved() {
            return None;
        }
        let from = each!(solver, s => s.time());
        let own = Samples::new(flow.output_weights(), from, to);
        let twin = own.clone();
        let (found, left, worst, excess, held) = (None, None, 0.0, 0.0, false);
        let (before, solver) = (steps(solver), solver.clone());
        Some(Self { solver, runs: false, before, own, twin, found, left, worst, excess, held })
    }

    /// Следующее окно до `to`. Двойник, если он уже есть, продолжает сам себя:
    /// иначе накопленная разность пропала бы.
    pub(crate) fn next(&mut self, solver: &Solver, to: f64) {
        let from = each!(solver, s => s.time());
        self.before = steps(solver);
        if !self.runs {
            self.solver = solver.clone();
        }
        for all in [&mut self.own, &mut self.twin] {
            all.marks.clear();
            all.node = None;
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
    /// пропорциональна допуску шага. Расхождение, которого не видно, тоже повод: оно
    /// исправимо. `None` — кривая и так в допуске, разность неизвестна, шаг держит не
    /// допуск или чисел f64 не хватит. М-F-016.
    pub(crate) fn finer(&self, now: &Options) -> Option<Options> {
        if self.excess <= 1.0 || !self.held || !self.is_needed() {
            return None;
        }
        let share = 1.0 / (RESERVE * self.excess);
        let options = Options { rtol: now.rtol * share, atol: now.atol * share, ..*now };
        (options.rtol >= FINEST).then_some(options)
    }

    /// Нужен ли двойник после основного расчёта: кривую, которая уже не проверена,
    /// дальше проверять нечем.
    pub(crate) fn is_needed(&self) -> bool {
        self.found.is_none_or(|f| f.error.is_some())
    }

    /// Довести двойника до времени основного расчёта `main` и сравнить. `halted` —
    /// основной расчёт остановился раньше конца окна.
    ///
    /// Ошибка в момент t сравнивается с допуском по наибольшему |y| **до** t. По всему
    /// окну нельзя: рост в его конце спрятал бы ошибку, которая была раньше. У кривой,
    /// которая ушла в бесконечность, сравнивается и последний выданный узел: после
    /// последнего из равномерных моментов она успевает вырасти.
    ///
    /// # Errors
    /// Только отмена: остальные отказы двойника — тоже ответ.
    pub(crate) fn run(
        &mut self,
        main: &Solver,
        halted: bool,
        cancel: &impl tay4_core::cancel::Cancel,
    ) -> Result<()> {
        if self.own.switches > MAX_SWITCHES {
            // Двойник до конца не дойдёт: считать его незачем
            self.found = self.unchecked(self.left.unwrap_or(self.own.many_at));
            return Ok(());
        }
        let (end, all) = (each!(main, s => s.time()), steps(main));
        let limit = SHARE.saturating_mul(all - self.before).saturating_add(SPARE);
        let factor = if self.runs { 1.0 } else { TIGHTER };
        if !self.runs {
            flow_mut(&mut self.solver).nudge();
        }
        self.runs = true;
        let halfway = self.own.marks.last().map_or(self.own.from, |m| m.t);
        self.own.node = self.own.node.filter(|m| halted && m.t > halfway);
        // После отмены двойник продолжает: пройденный узел второй раз не нужен
        if self.twin.node.is_none() {
            self.twin.extra = self.own.node.map(|m| m.t);
        }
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
        self.held = free(&self.solver) as f64 > free(main) as f64 + HELD * all as f64;
        let (line, _) = flow(&self.solver).disturbance();
        let mut seen = self.found.is_some();
        let uniform = self.own.marks.iter().zip(&self.twin.marks);
        for (a, b) in uniform.chain(self.own.node.iter().zip(&self.twin.node)) {
            let apart = (a.value - b.value).abs();
            self.worst = self.worst.max(apart);
            let y = (a.value + line.value(Position::InG, a.t, Side::At)).abs();
            let top = y.max(a.top);
            self.excess = self.excess.max(apart / allowed(top));
            if apart > allowed(top) && self.left.is_none() {
                self.left = Some(a.t);
            }
            seen |= apart > noticed(top);
        }
        let left = self.left;
        // Процесс уходит в бесконечность: двойник останавливается там же, и это не
        // расхождение, если моменты сравнения он прошёл все
        let passed = self.twin.marks.len() >= self.own.marks.len() && self.twin.extra.is_none();
        let same_end = halted && passed;
        let result = if same_end { Ok(()) } else { result };
        self.found = match result {
            Ok(()) => {
                left.filter(|_| seen).map(|from| Sensitivity { from, error: Some(self.worst) })
            }
            Err(_) => self.unchecked(left.unwrap_or_else(|| each!(&self.solver, s => s.time()))),
        };
        Ok(())
    }

    /// Кривая не проверена после `from`. Расчёт, который сам остановился там же, дальше
    /// ничего и не показал: о нём говорит причина остановки.
    fn unchecked(&self, from: f64) -> Option<Sensitivity> {
        let mut shown = self.own.node.iter().chain(self.own.marks.last());
        let shown = self.found.is_some() || shown.any(|m| m.t > from);
        shown.then_some(Sensitivity { from, error: None })
    }

    pub(crate) fn bytes(&self) -> usize {
        let samples = size_of_val(&self.own.marks[..]) + size_of_val(&self.twin.marks[..]);
        each!(&self.solver, s => s.snapshot_bytes()) + samples
    }
}

/// Шаги с начала расчёта, вместе с отклонёнными.
fn steps(solver: &Solver) -> u64 {
    let stats = each!(solver, s => s.stats());
    stats.accepted + stats.rejected
}

/// Из них те, длину которых держал не запаздывание и не период.
fn free(solver: &Solver) -> u64 {
    steps(solver) - each!(solver, s => s.stats()).capped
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
