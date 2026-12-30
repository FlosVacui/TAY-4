//! Счёт процесса: запуск, отмена, продолжение, интегралы (М-F-017, М-F-019).

use tay4_core::cancel::Cancel;
use tay4_core::nonlin::Memory;
use tay4_core::ode::compat::{RightSums, Rk4, delay_steps, rk4_factor, rk4_is_unstable};
use tay4_core::ode::{
    Dopri5, Event, Options, Sink, Stats, Step, Trajectory, WithIntegrals, output_ring, resolution,
};
use tay4_core::poly::RBig;
use tay4_core::{Complex, ETA, Error};

use crate::calc::Mode;
use crate::error::BadElement;
use crate::process::ProcessModel;
use crate::process::dense::{Dense, Track};
use crate::process::error::{Halt, ProcessError, Result};
use crate::process::flow::{Flow, Phase};
use crate::process::sampled::Grid11;
use crate::process::twin::{Check, Samples, Sensitivity, Solver, each, flow, flow_mut};
use crate::process::window::{Grid, Pole, lattice};
use crate::random::{MAX_STEPS, TooManySteps};
use crate::scheme::Position;

/// Выдаваемая величина. М-F-005, М-F-018.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Quantity {
    /// Выход схемы y.
    Y,
    /// Задание f.
    F,
    /// Возмущение g.
    G,
    /// Выход главной обратной связи h.
    H,
    /// Вход объекта u.
    U,
    /// Воздействие v.
    V,
    /// Выход первого блока прямой цепи x.
    X,
    /// Помеха z.
    Z,
    /// Ошибка e = f − y.
    Error,
    /// Скорость выхода ẏ: из правой части, не разностью. На скачке y у неё две
    /// стороны.
    Rate,
    /// Вход нелинейности N, ξ.
    Drive,
}

impl Quantity {
    /// Восемь сигналов схемы в порядке списка «Выберите функцию». FR-PRC-004.
    pub const SIGNALS: [Self; 8] =
        [Self::Y, Self::F, Self::G, Self::H, Self::U, Self::V, Self::X, Self::Z];

    /// Номер среди сигналов схемы.
    pub(crate) fn wire(self) -> usize {
        Self::SIGNALS.iter().position(|q| *q == self).unwrap_or(0)
    }
}

/// Настройки расчёта. Исходные — окно процесса: выдаётся y, начало нулевое.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Режим.
    pub mode: Mode,
    /// Столбцы выдачи.
    pub outputs: Vec<Quantity>,
    /// Начальное состояние звеньев в порядке G, H, R, W; `None` — нулевое.
    /// М-F-003, М-F-004.
    pub start: Option<Vec<f64>>,
    /// Считать I₁ и I₂. М-F-017.
    pub integrals: bool,
    /// Хранить y и ẏ между узлами: [`Process::dense`]. Для этого отводится
    /// четверть памяти `options.max_bytes`, истории остаётся три четверти. В
    /// режиме 1.1 не действует: там показатели считаются по узлам. М-F-014.
    pub dense: bool,
    /// Корни характеристического многочлена ([`crate::process::poles`]) — для
    /// проверки шага РК4. `None` — неизвестны: проверка не делается, и
    /// [`Process::step_check`] об этом говорит. М-F-011.
    pub poles: Option<Vec<Pole>>,
    /// Проверять чувствительность кривой после частых переключений и у полинома
    /// (N типа 7): [`Process::sensitivity`]. Такой расчёт идёт дважды, второй раз — с
    /// допусками вдесятеро строже. Поиску минимума проверка не нужна. М-F-016.
    pub verify: bool,
    /// Допуски интегратора и пределы шагов, памяти, переключений. Исходные —
    /// М-F-013, М-F-016; менять их стоит только проверкам. При счёте в несколько
    /// потоков вызывающий делит память (`max_bytes`) сам: предел — на один
    /// расчёт. Режим 1.1 берёт отсюда только предел шагов.
    pub options: Options,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Main,
            outputs: vec![Quantity::Y],
            start: None,
            integrals: false,
            dense: false,
            poles: None,
            verify: true,
            options: Options::default(),
        }
    }
}

/// Посчитанное окно.
#[derive(Clone, Debug)]
pub struct Settled {
    /// Процесс: замечания, счётчики, продолжение.
    pub process: Process,
    /// Узлы и события.
    pub out: Trajectory,
    /// Чем кончился счёт; при отказе в `out` — готовая часть.
    pub end: Result<()>,
}

/// Посчитать окно так, чтобы кривая была в допуске траектории.
///
/// Если проверка нашла расхождение больше допуска, хотя бы и невидимое, а чисел f64
/// хватает, окно считается заново с допуском меньше во столько раз, во сколько велика
/// ошибка. [`Process::sensitivity`] после этого говорит о том, чего исправить нельзя. Вызывающему, который показывает
/// точки по мере счёта, — [`Process::run`], а потом [`Process::finer`]. М-F-016.
///
/// # Errors
/// Процесс не начался или прерван. Остальные отказы — в [`Settled::end`].
pub fn settle(
    model: &ProcessModel,
    grid: &Grid,
    settings: &Settings,
    cancel: &impl Cancel,
) -> Result<Settled> {
    let go = |settings: &Settings| {
        let mut process = Process::new(model, grid, settings)?;
        let mut out = Trajectory::new();
        let end = process.run(cancel, &mut out);
        if end == Err(ProcessError::Cancelled) {
            return Err(ProcessError::Cancelled);
        }
        Ok(Settled { process, out, end })
    };
    let first = go(settings)?;
    let Some(options) = first.process.finer().filter(|_| first.end.is_ok()) else {
        return Ok(first);
    };
    let second = go(&Settings { options, ..settings.clone() })?;
    // Предел шагов у строгого расчёта мог кончиться раньше: тогда остаётся первый
    Ok(if second.end.is_ok() { second } else { first })
}

/// Проверен ли шаг РК4. М-F-011.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepCheck {
    /// Основной режим: шаг выбирает интегратор.
    NotNeeded,
    /// Все моды линейной системы шаг не раскачивает.
    Passed,
    /// Корни не переданы. Расходящаяся кривая может быть ошибкой метода: это
    /// обязано попасть в замечания ответа.
    NoPoles,
    /// N включена или есть запаздывание: корни устойчивость шага не доказывают, и о
    /// точности кривой режим 1.1 не судит (ограничение метода, М-F-016).
    /// Проверяет сгущение шага.
    NotProvable,
}

/// Чем считается процесс.
#[derive(Clone, Debug)]
enum Engine {
    Main(Solver),
    Compat(Box<Rk4<Grid11>>),
}

/// На чём остановился счёт.
#[derive(Clone, Debug, PartialEq)]
enum Stage {
    /// Окно не досчитано: остались узлы.
    Running,
    /// Узлы выданы, идёт проверка чувствительности; внутри — чем кончился счёт.
    Checking(Result<()>),
    /// Окно готово.
    Done,
    /// Отказ: продолжать нельзя.
    Failed(ProcessError),
}

/// Расчёт процесса.
///
/// Хранит полный снимок: состояние звеньев, историю запаздываний, память N,
/// календарь воздействий, шаг интегратора. Копия — независимый расчёт. Поэтому
/// продолжение после отмены или сдвиг окна дают те же биты, что один счёт с теми
/// же узлами (М-F-019).
#[derive(Clone, Debug)]
pub struct Process {
    model: ProcessModel,
    engine: Engine,
    grid: Grid,
    /// Узлы текущего вызова вместе с предысторией и число выданных.
    nodes: Vec<f64>,
    done: usize,
    /// Раньше этого времени узлы и события — предыстория: их не выдают.
    from: f64,
    width: usize,
    sums: Option<RightSums>,
    track: Option<Track>,
    /// Шаг в f64 — для прямоугольников.
    h: f64,
    check: StepCheck,
    /// Входы, у которых импульс короче шага РК4.
    short: Vec<Position>,
    verify: bool,
    /// Снимок для проверки этого окна уже снят: после отмены он тот же.
    prepared: bool,
    twin: Option<Check>,
    stage: Stage,
}

impl Process {
    /// Новый расчёт на окне `grid` от начала опыта t = 0. При левой границе
    /// больше нуля сначала считается предыстория (`f_process.md`, раздел 3).
    ///
    /// Счёт не начинается: его ведёт [`Process::run`].
    ///
    /// В режиме 1.1 узлы — кратные шага h_в от нуля. Если левая граница окна ему
    /// не кратна, выдаются узлы k·h_в внутри окна.
    ///
    /// # Errors
    /// MSG-014, MSG-072, «неустойчивость шага РК4» и «ресурс шагов» до старта;
    /// [`ProcessError::Misuse`] — длина начального состояния;
    /// «переполнение» — коэффициент звена вне f64.
    pub fn new(model: &ProcessModel, grid: &Grid, settings: &Settings) -> Result<Self> {
        let start = match &settings.start {
            Some(y) if y.len() != model.order() => return Err(ProcessError::Misuse),
            Some(y) => y.clone(),
            None => vec![0.0; model.order()],
        };
        let fail = |e| ProcessError::core(e, 0.0);
        let line = model.signals().timeline(0.0)?;
        let h = grid.step();
        let mut outputs = settings.outputs.clone();
        let mut check = StepCheck::NotNeeded;
        let mut sums = None;
        let mut short = Vec::new();
        let mut weights = None;
        let part = if settings.dense { settings.options.max_bytes / 4 } else { 0 };
        let engine = if settings.mode == Mode::Compat11 {
            let steps = compat_delays(model, &h)?;
            check = check_step(model, &h, settings.poles.as_deref())?;
            short = short_pulses(model, &h);
            if settings.integrals {
                // Ошибка в правом конце шага — последним столбцом.
                outputs.push(Quantity::Error);
                sums = Some(RightSums::default());
            }
            let system = Grid11::new(model, line, &h, steps, outputs).map_err(fail)??;
            let step = h.to_f64().value();
            let memory = model.nonlinearity().initial_memory();
            Engine::Compat(Box::new(Rk4::new(system, 0.0, step, &start, memory).map_err(fail)?))
        } else {
            let longest = model.delays().iter().max();
            // Отказ бывает один: τ/h не помещается — хотя бы и в 64 бита.
            output_ring(longest.unwrap_or(&RBig::ZERO), &h)
                .map_err(|_| ProcessError::DelayTooLong)?;
            let max_bytes = settings.options.max_bytes - part;
            let options = Options { max_bytes, ..settings.options };
            let flow = Flow::new(model, line, outputs).map_err(fail)?;
            if settings.dense {
                let (first, out) = flow.output_weights();
                weights = Some((first, out.to_vec()));
            }
            let phase = flow.initial();
            if settings.integrals {
                let y = WithIntegrals::<Flow>::initial(&start);
                let system = WithIntegrals::new(flow);
                let s = Dopri5::new(system, 0.0, &y, phase, options).map_err(fail)?;
                Engine::Main(Solver::Integrals(Box::new(s)))
            } else {
                let s = Dopri5::new(flow, 0.0, &start, phase, options).map_err(fail)?;
                Engine::Main(Solver::Main(Box::new(s)))
            }
        };
        let (nodes, from) = first_nodes(grid, settings)?;
        let track = weights.map(|(first, out)| Track::new((first, &out), part, from));
        room(track.as_ref(), grid, 0.0)?;
        Ok(Self {
            model: model.clone(),
            engine,
            grid: grid.clone(),
            nodes,
            done: 0,
            from,
            width: settings.outputs.len(),
            sums,
            track,
            h: h.to_f64().value(),
            check,
            short,
            verify: settings.verify,
            prepared: false,
            twin: None,
            stage: Stage::Running,
        })
    }

    /// Вести счёт до конца окна. Узлы и события уходят в `out` по мере счёта;
    /// `()` — приёмник, которому нужны только состояние и интегралы.
    ///
    /// После [`ProcessError::Cancelled`] повторный вызов продолжает с того же
    /// места, биты те же. У готового окна вызов ничего не делает.
    ///
    /// # Errors
    /// MSG-065 с причиной: выданная часть верна и остаётся. После отказа
    /// продолжать нельзя — вызов возвращает ту же причину.
    pub fn run(&mut self, cancel: &impl Cancel, out: &mut impl Sink) -> Result<()> {
        let end = match &self.stage {
            Stage::Running => self.advance(cancel, out),
            Stage::Checking(end) => end.clone(),
            Stage::Done => return Ok(()),
            Stage::Failed(e) => return Err(e.clone()),
        };
        if end == Err(ProcessError::Cancelled) {
            return end;
        }
        self.stage = Stage::Checking(end.clone());
        self.check_twin(end.is_err(), cancel)?;
        self.stage = match &end {
            Ok(()) => Stage::Done,
            Err(e) => Stage::Failed(e.clone()),
        };
        end
    }

    /// «Продолжить»: после отмены — остаток окна, после конца окна — следующее
    /// такой же ширины. Календарь воздействий и генератор прежние (О-8). Общий
    /// узел двух окон второй раз не выдаётся. М-F-019, FR-PRC-016.
    ///
    /// # Errors
    /// [`ProcessError::OtherVariant`] — `model` не тот, с которым счёт начат;
    /// остальное — как у [`Process::run`].
    pub fn resume(
        &mut self,
        model: &ProcessModel,
        cancel: &impl Cancel,
        out: &mut impl Sink,
    ) -> Result<()> {
        if *model != self.model {
            return Err(ProcessError::OtherVariant);
        }
        if self.stage == Stage::Done {
            let grid = self.grid.next()?;
            room(self.track.as_ref(), &grid, self.time())?;
            self.nodes = if self.is_compat() {
                // Узлы — кратные шага и в следующем окне, сразу за последним.
                let first = multiples(&self.grid)?.1 + 1;
                lattice(&RBig::ZERO, &grid.step(), first, multiples(&grid)?.1)?.to_vec()
            } else {
                grid.nodes()[1..].to_vec()
            };
            self.done = 0;
            self.prepared = false;
            self.grid = grid;
            self.stage = Stage::Running;
        }
        self.run(cancel, out)
    }

    /// Система, с которой счёт начат: по ней и по концу окна считается точный
    /// предел y∞ (М-K-090).
    #[must_use]
    pub fn model(&self) -> &ProcessModel {
        &self.model
    }

    /// y и ẏ между узлами вместе с моментами принятых шагов: всё, что посчитано
    /// от начала первого окна. `None` — не заказаны ([`Settings::dense`]) или
    /// режим 1.1. М-F-014, М-K-094.
    #[must_use]
    pub fn dense(&self) -> Option<Dense<'_>> {
        let Engine::Main(solver) = &self.engine else { return None };
        let (line, drive) = flow(solver).disturbance();
        self.track.as_ref().map(|t| t.view(line, drive))
    }

    /// Текущее окно: после [`Process::resume`] — сдвинутое.
    #[must_use]
    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    /// Время последней принятой точки, с.
    #[must_use]
    pub fn time(&self) -> f64 {
        match &self.engine {
            Engine::Main(solver) => each!(solver, s => s.time()),
            Engine::Compat(s) => s.time(),
        }
    }

    /// Состояния звеньев в порядке G, H, R, W. М-F-004.
    #[must_use]
    pub fn state(&self) -> &[f64] {
        let all = match &self.engine {
            Engine::Main(solver) => each!(solver, s => s.state()),
            Engine::Compat(s) => s.state(),
        };
        &all[..self.model.order()]
    }

    /// Окно досчитано до конца?
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.stage == Stage::Done
    }

    /// Проверен ли шаг РК4. М-F-011.
    #[must_use]
    pub fn step_check(&self) -> StepCheck {
        self.check
    }

    /// Входы, у которых импульс типа 9 короче шага РК4: метод 1.1 видит его в
    /// одной-двух стадиях или не видит вовсе, и площадь не сохраняется. Это обязано
    /// попасть в замечания ответа. В основном режиме список пуст: там площадь
    /// точна. М-F-011.
    #[must_use]
    pub fn short_pulses(&self) -> &[Position] {
        &self.short
    }

    /// Кривая чувствительна к данным: переключения, полином N или запасные шаги
    /// интегратора ([`Stats::coarse`]) увели её от расчёта с допусками вдесятеро строже,
    /// и это видно в пяти значащих цифрах. Сдвиг входа на 10⁻¹² способен изменить y во
    /// втором знаке. Это обязано попасть в замечания ответа, а числа, взятые с кривой, —
    /// не публиковаться. `None` — расхождения нет или его не видно, проверять нечего,
    /// проверка не заказана или режим 1.1. М-F-016.
    #[must_use]
    pub fn sensitivity(&self) -> Option<Sensitivity> {
        let Some(twin) = &self.twin else {
            // Без порогов и полинома двойника нет: после запасного шага кривая не
            // проверена, и об этом надо сказать.
            let Engine::Main(solver) = &self.engine else { return None };
            let from = each!(solver, s => s.coarse_from()).filter(|_| self.verify)?;
            return Some(Sensitivity { from, error: None });
        };
        twin.found()
    }

    /// Настройки, с которыми кривая уложится в допуск траектории:
    /// их берёт [`settle`]. `None` — и так уложилась, шаг держит запаздывание, а не
    /// допуск, или чисел f64 не хватит.
    /// М-F-016.
    #[must_use]
    pub fn finer(&self) -> Option<Options> {
        let Engine::Main(solver) = &self.engine else { return None };
        self.twin.as_ref()?.finer(each!(solver, s => s.options()))
    }

    /// Точность y, если её ограничивает округление: большие воздействия
    /// вычитаются, и 4u·Σ больше допуска траектории. Σ — наибольшая сумма модулей
    /// слагаемых y и ошибки. Это обязано попасть в замечания ответа. `None` —
    /// точность обычная или режим 1.1. М-F-010.
    #[must_use]
    pub fn rounding_error(&self) -> Option<f64> {
        let [terms, y] = match &self.engine {
            Engine::Main(solver) => each!(solver, s => s.sizes()),
            Engine::Compat(_) => return None,
        };
        let options = Options::default();
        let tolerance = 100.0 * (options.rtol * y + options.atol);
        let error = 2.0 * f64::EPSILON * terms;
        (error > tolerance).then_some(error)
    }

    /// I₁ и I₂ от начала опыта до [`Process::time`]; `None` — не заказаны.
    /// Основной режим — состояния интегратора, режим 1.1 — правые прямоугольники.
    /// М-F-017, М-G-007.
    ///
    /// # Errors
    /// «Переполнение» — истинный интеграл больше наибольшего f64.
    pub fn integrals(&self) -> Result<Option<(f64, f64)>> {
        match &self.engine {
            Engine::Main(Solver::Integrals(s)) => WithIntegrals::<Flow>::integrals(s.state())
                .map(Some)
                .map_err(|e| ProcessError::core(e, s.time())),
            _ => Ok(self.sums.map(|s| (s.i1, s.i2))),
        }
    }

    /// Счётчики интегратора; у РК4 их нет.
    #[must_use]
    pub fn stats(&self) -> Option<Stats> {
        match &self.engine {
            Engine::Main(solver) => Some(each!(solver, s => s.stats())),
            Engine::Compat(_) => None,
        }
    }

    /// Сколько байт занимает снимок для «Продолжить», без модели и календаря.
    #[must_use]
    pub fn snapshot_bytes(&self) -> usize {
        let engine = match &self.engine {
            Engine::Main(solver) => each!(solver, s => s.snapshot_bytes()),
            Engine::Compat(s) => s.snapshot_bytes(),
        };
        let steps = self.track.as_ref().map_or(0, Track::bytes);
        let twin = self.twin.as_ref().map_or(0, Check::bytes);
        size_of::<Self>() + engine + size_of_val(&self.nodes[..]) + steps + twin
    }

    fn is_compat(&self) -> bool {
        matches!(self.engine, Engine::Compat(_))
    }

    fn advance(&mut self, cancel: &impl Cancel, out: &mut impl Sink) -> Result<()> {
        let Some(&end) = self.nodes.last() else { return Ok(()) };
        self.check_fronts(end)?;
        self.draw_calendar(end + 4.0 * resolution(end), cancel)?;
        if let Engine::Main(solver) = &self.engine
            && self.verify
            && !self.prepared
        {
            self.prepared = true;
            match &mut self.twin {
                Some(twin) => twin.next(solver, end),
                None => self.twin = Check::new(solver, end),
            }
        }
        let mut sink = Window {
            out,
            from: self.from,
            width: self.width,
            done: &mut self.done,
            hidden: self.nodes.partition_point(|&t| t < self.from),
            sums: self.sums.as_mut(),
            track: self.track.as_mut(),
            samples: self.twin.as_mut().map(|t| &mut t.own),
            h: self.h,
        };
        let rest = &self.nodes[*sink.done..];
        let end = match &mut self.engine {
            Engine::Main(solver) => each!(solver, s => s.run(rest, cancel, &mut sink)),
            Engine::Compat(s) => s.run(rest, cancel, &mut sink),
        };
        end.map_err(|e| ProcessError::core(e, self.time()))?;
        // Переполнение интеграла — тоже отказ, а не бесконечность в ответе.
        self.integrals().map(|_| ())
    }

    /// Проверка вторым расчётом: у закона с порогами и у полинома — всегда.
    fn check_twin(&mut self, halted: bool, cancel: &impl Cancel) -> Result<()> {
        let Engine::Main(solver) = &self.engine else { return Ok(()) };
        match self.twin.as_mut().filter(|t| t.is_needed()) {
            Some(twin) => twin
                .run(solver, halted, cancel)
                .map_err(|e| ProcessError::core(e, each!(solver, s => s.time()))),
            None => Ok(()),
        }
    }

    /// Не слишком ли часты фронты периодических воздействий. Предел тот же, что в
    /// режиме 1.1, — миллион на окно и вход: каждый фронт — конец шага, и больше
    /// двух миллионов не поместилось бы в память. А если на одно разрешение по
    /// времени приходится больше одного фронта, они сольются, и сигнал станет
    /// другим. Режим 1.1 проверяет себя сам. М-F-006, М-F-013.
    fn check_fronts(&self, end: f64) -> Result<()> {
        if self.is_compat() {
            return Ok(());
        }
        for position in Position::SIGNALS {
            let Some(s) = self.model.signal(position) else { continue };
            let step = match s.kind() {
                8 => 0.5 * s.params()[1].value(),
                10 => s.params()[1].value(),
                _ => continue,
            };
            let start = self.nodes.first().copied().unwrap_or(0.0);
            if step <= resolution(end) || (end - start) / step > MAX_STEPS as f64 {
                let element = BadElement { position, kind: s.kind(), param: Some(1) };
                return Err(ProcessError::TooManyEdges(TooManySteps { element }));
            }
        }
        Ok(())
    }

    /// Довести календарь воздействий до `until`. Миллион ступеней — это около
    /// секунды, поэтому он идёт частями, а между ними — опрос отмены.
    fn draw_calendar(&mut self, until: f64, cancel: &impl Cancel) -> Result<()> {
        let from = self.time();
        // У типа 5 ступень в среднем вдвое короче τ: за часть — до тысячи ступеней
        // на вход.
        let random = Position::SIGNALS.iter().filter_map(|p| self.model.signal(*p));
        let random = random.filter(|s| s.kind() == 5).map(|s| s.params()[0].value());
        let part = 500.0 * random.fold(f64::INFINITY, f64::min);
        let mut t = from;
        while t < until {
            t = (t + part).max(t.next_up()).min(until);
            loop {
                if cancel.is_cancelled() {
                    return Err(ProcessError::Cancelled);
                }
                let ready = match &mut self.engine {
                    Engine::Main(solver) => {
                        if let Some(twin) = &mut self.twin {
                            flow_mut(twin.solver_mut()).timeline_mut().extend(t)?;
                        }
                        flow_mut(solver).timeline_mut().extend(t).map(|()| true)
                    }
                    Engine::Compat(s) => s.system_mut().extend(t),
                };
                if ready? {
                    break;
                }
            }
        }
        Ok(())
    }
}

/// На каждый интервал сетки приходится хотя бы один шаг, а плотный вывод хранит
/// их все. Не поместятся — отказ сразу, а не после долгого счёта. М-F-019.
fn room(track: Option<&Track>, grid: &Grid, at: f64) -> Result<()> {
    if track.is_none_or(|t| t.fits(grid.intervals())) {
        Ok(())
    } else {
        Err(ProcessError::Halted { halt: Halt::Memory, at })
    }
}

/// Узлы нового расчёта вместе с предысторией и начало выдачи.
fn first_nodes(grid: &Grid, settings: &Settings) -> Result<(Vec<f64>, f64)> {
    let zero = RBig::ZERO;
    if settings.mode == Mode::Compat11 {
        let (first, last) = multiples(grid)?;
        if last as u64 > settings.options.max_steps {
            return Err(ProcessError::Halted { halt: Halt::StepBudget, at: 0.0 });
        }
        let nodes = lattice(&zero, &grid.step(), 0, last)?.to_vec();
        let from = nodes[first];
        return Ok((nodes, from));
    }
    let from = grid.nodes()[0];
    if *grid.from() == zero {
        return Ok((grid.nodes().to_vec(), from));
    }
    // Предыстория узлов не требует: счёт от сетки выдачи не зависит.
    Ok(([&[0.0], grid.nodes()].concat(), from))
}

/// Первый и последний номер узла k·h_в внутри окна.
fn multiples(grid: &Grid) -> Result<(usize, usize)> {
    let h = grid.step();
    let first = usize::try_from(&(grid.from() / &h).ceil()).ok();
    let last = usize::try_from(&(grid.to() / &h).floor()).ok();
    match first.zip(last) {
        Some((a, b)) if a <= b => Ok((a, b)),
        _ => Err(ProcessError::Halted { halt: Halt::StepBudget, at: 0.0 }),
    }
}

/// Запаздывания W, R, H, G в шагах 1.1. М-F-012.
fn compat_delays(model: &ProcessModel, h: &RBig) -> Result<[usize; 4]> {
    let mut steps = [0; 4];
    for (d, tau) in steps.iter_mut().zip(model.delays()) {
        *d = delay_steps(tau, h).map_err(|_| ProcessError::DelayTooLong)?;
    }
    let looped = !model.nonlinearity().is_linear() && model.loop_gain().abs() > ETA.into();
    if looped && steps[3] == 0 {
        return Err(ProcessError::DelayBelowStep);
    }
    Ok(steps)
}

/// Входы с импульсом короче шага. М-F-006, М-F-011.
fn short_pulses(model: &ProcessModel, h: &RBig) -> Vec<Position> {
    let short = |p: &Position| {
        let pulse = model.signal(*p).filter(|s| s.kind() == 9);
        pulse.is_some_and(|s| s.params()[0].value() != 0.0 && s.params()[1].exact() < *h)
    };
    Position::SIGNALS.into_iter().filter(short).collect()
}

/// Не раскачивает ли шаг устойчивую моду. М-F-011.
fn check_step(model: &ProcessModel, h: &RBig, poles: Option<&[Pole]>) -> Result<StepCheck> {
    let delayed = model.delays().iter().any(|t| *t != RBig::ZERO);
    if delayed || !model.nonlinearity().is_linear() {
        return Ok(StepCheck::NotProvable);
    }
    let Some(poles) = poles else { return Ok(StepCheck::NoPoles) };
    let h = h.to_f64().value();
    for p in poles {
        if is_unstable(p, h).map_err(|e| ProcessError::core(e, 0.0))? {
            return Err(ProcessError::Halted { halt: Halt::Rk4Unstable, at: 0.0 });
        }
    }
    Ok(StepCheck::Passed)
}

/// Подтверждено ли |R₄(hλ)| > 1 для любого λ из круга корня.
fn is_unstable(pole: &Pole, h: f64) -> core::result::Result<bool, Error> {
    let Pole { value, radius } = *pole;
    // Корень, неотличимый от мнимой оси, — нейтральная мода.
    let re = if value.re > 0.0 && value.re <= radius { 0.0 } else { value.re };
    let mode = Complex::new(re, value.im);
    if !rk4_is_unstable(mode, h)? {
        return Ok(false);
    }
    // |R₄′| ≤ Σ|z|ᵏ/k!: сдвиг корня внутри круга множитель до единицы не доводит.
    let r = h * radius;
    let far = h * mode.abs() + r;
    let slope = 1.0 + far * (1.0 + far / 2.0 * (1.0 + far / 3.0));
    let size = rk4_factor(Complex::new(h * mode.re, h * mode.im)).abs();
    Ok(radius == 0.0 || size - slope * r > 1.0)
}

/// Приёмник окна: отсекает предысторию и служебный столбец, копит прямоугольники.
struct Window<'a, S> {
    out: &'a mut S,
    from: f64,
    width: usize,
    done: &'a mut usize,
    /// Узлов предыстории.
    hidden: usize,
    sums: Option<&'a mut RightSums>,
    track: Option<&'a mut Track>,
    samples: Option<&'a mut Samples>,
    h: f64,
}

impl<S: Sink> Sink for Window<'_, S> {
    fn begin(&mut self, nodes: usize, _: usize) -> tay4_core::Result<()> {
        let hidden = self.hidden.saturating_sub(*self.done);
        self.out.begin(nodes.saturating_sub(hidden), self.width)
    }

    fn node(&mut self, t: f64, row: &[f64]) -> tay4_core::Result<()> {
        if let Some(sums) = &mut self.sums {
            // Точка t = 0 в сумму не входит (М-G-007).
            if t > 0.0 {
                sums.add(self.h, row[self.width])?;
            }
        }
        if t >= self.from {
            self.out.node(t, &row[..self.width])?;
        }
        *self.done += 1;
        if let Some(samples) = &mut self.samples {
            samples.given(t);
        }
        Ok(())
    }

    fn step(&mut self, step: &Step<'_>) -> tay4_core::Result<()> {
        // Сначала внешний приёмник: если откажет он, шаг не принят и здесь.
        self.out.step(step)?;
        self.track.as_mut().map_or(Ok(()), |t| t.push(step))?;
        if let Some(samples) = &mut self.samples {
            samples.pass(step);
        }
        Ok(())
    }

    fn event(&mut self, mut event: Event) -> tay4_core::Result<()> {
        if let Some(samples) = &mut self.samples {
            samples.count(&event);
        }
        if event.t < self.from {
            return Ok(());
        }
        event.left.truncate(self.width);
        event.right.truncate(self.width);
        self.out.event(event)
    }
}

/// Проверка на этапе сборки: расчёт можно отдать другому потоку.
const _: fn() = || {
    fn shared<T: Send + Sync>() {}
    shared::<Process>();
    shared::<(Phase, Memory, Position)>();
};
