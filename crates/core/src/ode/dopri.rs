//! Дорман–Принс 5(4) с событиями и точным запаздыванием (М-F-010, 013…016, 019).

use super::history::{History, Reader, lagrange};
use super::scan::{Cell, Tracker, VALUE_REST, bernstein, fifth_power};
use super::tableau::{self, C, Dense, STAGES};
use super::{
    Cause, Delays, Direction, Event, Events, Kind, Options, Point, Probe, Sink, Step, Surface,
    System, TimeLaw, Unfinished, check_nodes, not_finite,
};
use crate::U;
use crate::cancel::Cancel;
use crate::dd::two_sum;
use crate::error::{Error, Result};
use crate::math;
use crate::poly::RBig;
use core::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2};

/// Отказов подряд до останова «точность шага».
const MAX_REJECTS: u32 = 50;
/// Повторов локализации одного события.
const MAX_LOCALIZE: u32 = 50;
/// Наибольшее округление сигнала истории, доля суммы модулей его слагаемых: в сто
/// раз строже допуска самих слагаемых.
const ROUNDING: f64 = 1e-11;
/// Округление времени в запасном шаге — не больше этой доли размаха сигнала на
/// участке. У крутого сигнала размах убывает вместе с участком, у скачка — нет, и
/// проверка ошибается на нём не меньше чем на 0,27 скачка в истории и на 0,016 у
/// функции события. Поэтому необъявленный скачок истории не пройдёт и здесь. М-F-013.
const STEEP_SIGNAL: f64 = 1.0 / 16.0;
const STEEP_GUARD: f64 = 0.01;
/// На участке короче стольких u·max(1, |t|) дрожание — десятая часть размаха, а крутой
/// сигнал от скачка не отличить. Предел [`STEEP_GUARD`] там снят: скачок сдвинется не
/// больше чем на 3·10⁻¹⁴ с, и если он проходит порог, событие найдётся на своём месте.
const BRIEF: f64 = 256.0;
/// Отказов обычной пробы до запасной, если запасные шаги уже были: сигнал крут, и
/// ждать наименьшей длины каждый раз — сотни проб впустую.
const PATIENCE: u32 = 3;
/// Запасных шагов на окно. Верным расчётам хватало ста тысяч; где их больше, сигнал
/// быстрее разрешения по времени всюду, и до конца окна не дойти.
const MAX_COARSE: u32 = 300_000;
/// Округление времени в допуске координаты — не больше этой доли её размаха.
const BLUR: f64 = 1e-2;
/// Наименьшая первая проба запасного шага, в разрешениях по времени.
const WIDE: f64 = 1e3;
/// Предел участков истории на один шаг.
const MAX_PARTS: usize = 4096;
/// То же после первого запасного шага: сигнал уже крут, через запаздывание каждый
/// участок читается снова, и тысячи участков на шаг растягивали бы счёт на минуты.
const COARSE_PARTS: usize = 64;
/// Наименьшая доля пробы, до которой делится участок истории.
const MIN_PART: f64 = 1.0 / 1_048_576.0;

/// За столько разрешений по времени решение, которое уходит в бесконечность, обязано
/// вырасти вдвое. М-F-016.
const SOON: f64 = 1e3;

/// Столько пересечений подряд, между которыми почти ничего не произошло, — уже
/// скольжение: функция события не ушла дальше [`CROWD_NOISE`] порогов шума, время
/// — дальше [`CROWD_TIME`]·max(1, |t|).
const MAX_CROWDED: u32 = 1000;
const CROWD_NOISE: f64 = 10.0;
const CROWD_TIME: f64 = 1e-6;
/// Пустой размах.
const NOTHING: (f64, f64) = (f64::INFINITY, f64::NEG_INFINITY);
/// Доля величины функции события, меньше которой скрытый шумом выход за границу
/// не проверяется.
const HIDDEN: f64 = 1e-6;
/// Сдвиг координаты в допусках для чувствительности функции события.
const SHIFT: f64 = 1e6;

/// Ширина принятой скобки события относительно max(1, |t|): вчетверо меньше
/// предела 10⁻¹² из М-F-016, чтобы сдвиги многих событий не копились.
const LOCATE: f64 = 2.5e-13;
/// Точность деления скобки и заступ за границу, в долях её предельной ширины.
/// Заступ нужен, чтобы конец шага лежал за границей и после округлений.
const PART: f64 = 0.25;

/// Доли участка истории, в которых интерполянт сверяется сверх середин между
/// узлами. Они иррациональны: синус, у которого в нули попали все девять точек с
/// шагом 1/8, здесь виден.
const EXTRA: [f64; 2] = [0.309_017, FRAC_1_SQRT_2];
/// Точек на участок истории: пять узлов, четыре середины и [`EXTRA`].
const GRID: usize = 11;

/// Проверочные точки участка истории: номер точки и веса узлов в ней.
const CHECKS: [(usize, [f64; 5]); 6] = [
    (1, lagrange(1.0 / 8.0)),
    (3, lagrange(3.0 / 8.0)),
    (5, lagrange(5.0 / 8.0)),
    (7, lagrange(7.0 / 8.0)),
    (9, lagrange(EXTRA[0])),
    (10, lagrange(EXTRA[1])),
];

/// Что дал поиск событий на пробе.
#[derive(Clone, Copy, Debug)]
enum Scan {
    /// Ветвь сохранена.
    Clear,
    /// Первое пересечение.
    Hit(Hit),
    /// Функция события не та, что обещана: шаг надо уменьшить.
    Refine,
}

/// Счётчики работы с начала расчёта.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Принятые шаги.
    pub accepted: u64,
    /// Пробы, отклонённые по точности.
    pub rejected: u64,
    /// Пробы, укороченные до события.
    pub shortened: u64,
    /// Принятые запасные шаги: обычный допуск был меньше округления времени.
    pub coarse: u64,
    /// Принятые шаги, длину которых держал не допуск, а запаздывание или период.
    pub capped: u64,
    /// Наибольшее число участков истории в памяти.
    pub history: usize,
}

/// Найденное на пробе пересечение.
#[derive(Clone, Copy, Debug)]
struct Hit {
    index: usize,
    lo: f64,
    hi: f64,
    cut: bool,
}

/// Рабочие массивы: их содержимое между шагами не нужно.
#[derive(Clone, Debug)]
struct Buffers {
    inc: Vec<f64>,
    y: Vec<f64>,
    delayed: Vec<f64>,
    r: Vec<f64>,
    guards: Vec<f64>,
    /// Порог шума каждой функции события.
    noise: Vec<f64>,
    /// Запаздывания в начале и конце пробы.
    edges: Vec<f64>,
    /// Значения функций событий в одной точке.
    row: Vec<f64>,
    trackers: Vec<Tracker>,
    /// Наименьшее и наибольшее значения функций событий на пробе.
    span: Vec<(f64, f64)>,
    /// Выход за границу ветви, который порог шума скрыл.
    hidden: Vec<f64>,
    out: Vec<f64>,
    joints: Vec<f64>,
    signals: Vec<f64>,
    segments: Vec<(f64, f64)>,
    values: Vec<f64>,
    /// Сигналы в точках участка, по [`GRID`] строк.
    grid: Vec<f64>,
    /// Ещё не разобранные части пробы.
    stack: Vec<(f64, f64)>,
}

/// Расчёт траектории методом Дормана–Принса 5(4).
///
/// Объект хранит полный снимок расчёта: состояние, историю, режим, шаг. Поэтому
/// [`Dopri5::run`] можно вызывать по частям, в том числе после отмены, — биты
/// те же, что при одном вызове (М-F-019). Копия объекта — независимый расчёт.
#[derive(Clone, Debug)]
pub struct Dopri5<S: System> {
    system: S,
    options: Options,
    t: f64,
    y: Vec<f64>,
    /// Остаток компенсированного суммирования состояния.
    carry: Vec<f64>,
    y1: Vec<f64>,
    carry1: Vec<f64>,
    mode: S::Mode,
    /// Стадии подряд; первая — правая часть в принятой точке, если `fresh`.
    k: Vec<f64>,
    fresh: bool,
    started: bool,
    /// Шаг после начала или события ещё не принят.
    unverified: bool,
    /// Момент последнего события или начала расчёта.
    event_at: f64,
    /// Предложенный шаг; 0 — ещё не выбран.
    h: f64,
    readers: Vec<Reader>,
    tau_min: f64,
    history: History,
    /// atol каждой координаты с её множителем.
    units: Vec<f64>,
    /// Наибольший модуль каждой координаты с начала расчёта.
    tops: Vec<f64>,
    /// Каким он был не меньше чем [`SOON`] разрешений назад и на последней отметке.
    marks: [Vec<f64>; 2],
    marked_at: f64,
    /// Идёт запасная проба: к допускам прибавлено округление времени.
    coarse: bool,
    /// Запасных шагов на текущее окно.
    coarse_spent: u32,
    /// Начало первого принятого запасного шага.
    coarse_at: Option<f64>,
    /// Наибольший шаг в текущем режиме: четверть периода.
    quarter: f64,
    /// Доля наибольшего шага, которой хватит проверочному расчёту: см.
    /// [`Dopri5::tighten`].
    share: f64,
    surfaces: Vec<Surface>,
    /// Поверхность уже сработала, режим не изменился: до возврата молчит.
    muted: Vec<bool>,
    switches: u32,
    /// Переключения подряд на одном пороге.
    streak: Streak,
    /// Наибольшие с начала расчёта [`System::sizes`].
    sizes: [f64; 2],
    /// Шагов, потраченных на текущее окно.
    spent: u64,
    /// Пересечений подряд, между которыми почти ничего не произошло.
    crowded: u32,
    crossed_at: f64,
    /// Наименьшее и наибольшее значения функций событий после прошлого
    /// пересечения.
    span: Vec<(f64, f64)>,
    /// Режимы, пройденные без продвижения времени.
    visited: Vec<S::Mode>,
    stats: Stats,
    unfinished: Unfinished,
    buf: Buffers,
}

/// Разрешение по времени около `t`, с: 16u·max(1, |t|) ≈ 1,8·10⁻¹⁵·max(1, |t|).
/// Наименьший обычный шаг; события не дальше него считаются одновременными.
/// М-F-013.
///
/// Импульс короче разрешения пропал бы без следа вместе с площадью: оба фронта
/// применились бы сразу. Система обязана отказать раньше. Площадь более широкого
/// считается по разности фронтов в f64 — ею интегратор и шагает; соседнее событие
/// или узел ближе разрешения сдвигают фронт, и площадь меняется не больше чем на
/// долю разрешения в ширине.
#[must_use]
pub fn resolution(t: f64) -> f64 {
    16.0 * U * t.abs().max(1.0)
}

/// Точка пробы: состояние из плотного вывода, запаздывания из истории.
struct Sampler<'a, M> {
    mode: &'a M,
    readers: &'a [Reader],
    history: &'a History,
    dense: Dense<'a>,
    y: &'a mut [f64],
    delayed: &'a mut [f64],
}

impl<M> Sampler<'_, M> {
    fn at(&mut self, theta: f64) -> Point<'_, M> {
        let t = self.dense.time(theta);
        self.dense.at(theta, self.y);
        read_direct(self.history, self.readers, t, self.delayed);
        Point { t, y: self.y, delayed: self.delayed, mode: self.mode }
    }
}

fn read_all(history: &History, readers: &[Reader], t: f64, out: &mut [f64]) {
    for (o, r) in out.iter_mut().zip(readers) {
        *o = history.read(r, t);
    }
}

/// Только прямые запаздывания: остальные внутри шага не нужны, и ошибка в
/// [`super::Delay::direct`] видна сразу.
fn read_direct(history: &History, readers: &[Reader], t: f64, out: &mut [f64]) {
    for (o, r) in out.iter_mut().zip(readers) {
        *o = if r.delay.direct { history.read(r, t) } else { f64::NAN };
    }
}

impl<S: System> Dopri5<S> {
    /// Новый расчёт из состояния `y` и режима `mode` в момент `t`. До `t`
    /// история нулевая (М-F-003).
    ///
    /// # Errors
    /// [`Error::LengthMismatch`] — длина `y`, номер сигнала или функции события;
    /// [`Error::NotFinite`]; [`Error::Delay`] — запаздывание не больше нуля;
    /// [`Error::OutOfDomain`] — rtol < 0, atol ≤ 0 или не числа, множитель
    /// координаты не больше нуля, отрицательная частота.
    pub fn new(system: S, t: f64, y: &[f64], mode: S::Mode, options: Options) -> Result<Self> {
        let n = system.dim();
        let inputs = system.delays().map_or(&[][..], Delays::inputs);
        let signals = system.delays().map_or(0, Delays::signals);
        if y.len() != n || inputs.iter().any(|d| d.signal >= signals) {
            return Err(Error::LengthMismatch);
        }
        if !t.is_finite() || !y.iter().chain(inputs.iter().map(|d| &d.tau)).all(|v| v.is_finite()) {
            return Err(Error::NotFinite);
        }
        let Options { rtol, atol, .. } = options;
        if !(rtol >= 0.0 && atol > 0.0 && rtol.is_finite() && atol.is_finite()) {
            return Err(Error::OutOfDomain);
        }
        if inputs.iter().any(|d| d.tau <= 0.0) {
            return Err(Error::Delay);
        }
        let mut units = Vec::with_capacity(n);
        for j in 0..n {
            let scale = system.scale(j);
            if !scale.is_finite() {
                return Err(Error::NotFinite);
            }
            if scale <= 0.0 {
                return Err(Error::OutOfDomain);
            }
            units.push(atol * scale);
        }
        let readers: Vec<Reader> = inputs.iter().map(|&d| Reader::new(d)).collect();
        let tau_min = readers.iter().fold(f64::INFINITY, |a, r| a.min(r.delay.tau));
        let guards = system.events().map_or(0, Events::guards);
        let mut new = Self {
            options,
            t,
            y: y.to_vec(),
            carry: vec![0.0; n],
            y1: vec![0.0; n],
            carry1: vec![0.0; n],
            mode,
            k: vec![0.0; STAGES * n],
            fresh: false,
            started: false,
            unverified: true,
            event_at: t,
            h: 0.0,
            tau_min,
            history: History::new(signals, options.max_bytes),
            units,
            tops: y.iter().map(|v| v.abs()).collect(),
            marks: [vec![0.0; n], vec![0.0; n]],
            marked_at: t,
            coarse: false,
            coarse_spent: 0,
            coarse_at: None,
            quarter: f64::INFINITY,
            share: 1.0,
            surfaces: Vec::new(),
            muted: Vec::new(),
            switches: 0,
            streak: Streak::new(),
            sizes: [0.0; 2],
            spent: 0,
            crowded: 0,
            crossed_at: f64::NEG_INFINITY,
            span: vec![NOTHING; guards],
            visited: Vec::new(),
            stats: Stats::default(),
            unfinished: Unfinished::default(),
            buf: Buffers {
                inc: vec![0.0; n],
                y: vec![0.0; n],
                delayed: vec![0.0; readers.len()],
                r: vec![0.0; 4 * n],
                guards: vec![0.0; 5 * guards],
                noise: vec![0.0; guards],
                edges: vec![0.0; 2 * readers.len()],
                row: vec![0.0; guards],
                trackers: Vec::new(),
                span: vec![NOTHING; guards],
                hidden: Vec::new(),
                out: vec![0.0; system.outputs()],
                joints: Vec::new(),
                signals: vec![0.0; signals],
                segments: Vec::new(),
                values: Vec::new(),
                grid: vec![0.0; GRID * signals],
                stack: Vec::new(),
            },
            readers,
            system,
        };
        new.refresh_surfaces()?;
        Ok(new)
    }

    /// Текущее время.
    #[must_use]
    pub fn time(&self) -> f64 {
        self.t
    }

    /// Текущее состояние.
    #[must_use]
    pub fn state(&self) -> &[f64] {
        &self.y
    }

    /// Текущий режим.
    #[must_use]
    pub fn mode(&self) -> &S::Mode {
        &self.mode
    }

    /// Система.
    #[must_use]
    pub fn system(&self) -> &S {
        &self.system
    }

    /// Система с правом правки: дополнить её данными о будущем — например,
    /// календарём воздействий следующего окна (М-F-019). Правая часть и режимы
    /// до [`Dopri5::time`] меняться не должны: счёт этого не проверяет.
    pub fn system_mut(&mut self) -> &mut S {
        &mut self.system
    }

    /// Настройки расчёта.
    #[must_use]
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// Ужесточить допуски в `1/factor` раз и сменить пределы переключений и шагов:
    /// копия расчёта с более строгими допусками показывает его ошибку (М-F-016).
    /// `factor` — от нуля до единицы; иначе ничего не меняется.
    ///
    /// Шаг, который держат запаздывание или период, от допуска не зависит, и копия
    /// повторила бы ту же ошибку. Поэтому наибольший шаг короче в 1/`factor`^⅕ раз:
    /// порядок метода пятый, и ошибка убывает во столько же раз.
    pub fn tighten(&mut self, factor: f64, max_switches: u32, max_steps: u64) {
        if factor > 0.0 && factor <= 1.0 {
            self.options.max_steps = max_steps;
            self.options.rtol *= factor;
            self.options.atol *= factor;
            self.units.iter_mut().for_each(|u| *u *= factor);
            self.options.max_switches = max_switches;
            self.share *= math::exp(0.2 * math::ln(factor));
        }
    }

    /// Наибольший шаг: не длиннее запаздывания и четверти периода. М-F-013.
    fn longest(&self) -> f64 {
        let whole = self.tau_min.min(self.quarter);
        // Короче разрешения времени шаг не бывает
        (self.share * whole).max(whole.min(WIDE * resolution(self.t)))
    }

    /// Наибольшие с начала расчёта [`System::sizes`] по концам принятых шагов.
    #[must_use]
    pub fn sizes(&self) -> [f64; 2] {
        self.sizes
    }

    /// Счётчики работы.
    #[must_use]
    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// Начало первого запасного шага: с этого момента точность держит уже не
    /// допуск, а округление времени. `None` — таких шагов не было. М-F-013.
    #[must_use]
    pub fn coarse_from(&self) -> Option<f64> {
        self.coarse_at
    }

    /// Сколько байт занимает снимок для продолжения — копия этого объекта: сам
    /// объект, массивы, история, пройденные режимы, оставшиеся узлы. Память,
    /// которую держат вне себя режим и система, не входит.
    #[must_use]
    pub fn snapshot_bytes(&self) -> usize {
        let b = &self.buf;
        let numbers =
            [&self.y, &self.carry, &self.y1, &self.carry1, &self.k, &self.units, &self.tops]
                .into_iter()
                .chain([
                    &self.marks[0],
                    &self.marks[1],
                    &b.inc,
                    &b.y,
                    &b.delayed,
                    &b.r,
                    &b.guards,
                    &b.noise,
                    &b.edges,
                    &b.row,
                    &b.out,
                    &b.joints,
                    &b.signals,
                    &b.values,
                    &b.grid,
                ])
                .map(|v| size_of_val(&v[..]))
                .sum::<usize>();
        let rest = [
            size_of_val(&b.segments[..]),
            size_of_val(&b.stack[..]),
            size_of_val(&b.trackers[..]),
            size_of_val(&b.span[..]),
            size_of_val(&b.hidden[..]),
            size_of_val(&self.span[..]),
            size_of_val(&self.readers[..]),
            size_of_val(&self.surfaces[..]),
            size_of_val(&self.muted[..]),
            size_of_val(&self.visited[..]),
            self.history.bytes(),
            self.unfinished.bytes(),
        ];
        size_of::<Self>() + numbers + rest.into_iter().sum::<usize>()
    }

    /// Вести расчёт до последнего из времён `nodes` и дописать узлы и события в
    /// `out`. М-F-013, М-F-019.
    ///
    /// Первый шаг — десятая часть первого интервала. Он и первый шаг после
    /// каждого события проверяются дважды: на половине длины и на всей.
    ///
    /// Узел, равный текущему времени, выдаётся без шага: свежий расчёт начинают
    /// с `nodes[0] = t`, продолжение — со следующего узла. В узле, совпавшем с
    /// событием, выдаётся правый предел. После остановки — только те же
    /// оставшиеся узлы: от сетки зависят биты.
    ///
    /// # Errors
    /// Готовый префикс остаётся в `out`, а расчёт стоит в последней принятой
    /// точке. [`Error::Cancelled`] — можно продолжить вызовом с оставшимися
    /// узлами (начатый шаг считается заново: если останавливать счёт на каждой
    /// пробе, он не продвинется); [`Error::TimeGrid`] — узлы не возрастают, раньше текущего времени
    /// или не те, что остались; [`Error::NotFinite`] — узел не число;
    /// [`Error::StepAccuracy`], [`Error::StepBudget`], [`Error::HistoryMemory`],
    /// [`Error::EventFailure`], [`Error::SwitchBudget`], [`Error::Sliding`], [`Error::RangeHigh`], [`Error::NotFinite`] —
    /// причины М-F-010, 013, 016.
    pub fn run(&mut self, nodes: &[f64], cancel: &impl Cancel, out: &mut impl Sink) -> Result<()> {
        check_nodes(nodes, self.t)?;
        self.unfinished.check(nodes)?;
        let (Some(&first), Some(&last)) = (nodes.first(), nodes.last()) else {
            return Ok(());
        };
        let limit = self.options.max_steps;
        if self.unfinished.0.is_empty() {
            self.spent = 0;
            self.coarse_spent = 0;
            self.switches = 0;
            if !self.readers.is_empty() && !fits(last - self.t, self.tau_min, limit)? {
                return Err(Error::StepBudget);
            }
        }
        out.begin(nodes.len(), self.system.outputs())?;
        if self.h == 0.0 {
            let gap = if first > self.t {
                first - self.t
            } else {
                nodes.get(1).map_or(0.0, |x| x - first)
            };
            self.h = gap / 10.0;
        }
        if !self.started {
            let until = self.t + resolution(self.t);
            self.transition(Cause::Start { until }, None, out)?;
            self.started = true;
            self.settle(out)?;
        }
        let mut done = 0;
        let end = self.walk(nodes, &mut done, cancel, out);
        self.unfinished.0.clear();
        if end.is_err() {
            self.unfinished.0.extend_from_slice(&nodes[done..]);
        }
        end
    }

    /// Узлы по порядку; `done` — сколько выдано.
    fn walk(
        &mut self,
        nodes: &[f64],
        done: &mut usize,
        cancel: &impl Cancel,
        out: &mut impl Sink,
    ) -> Result<()> {
        for &node in nodes {
            while node - self.t > resolution(self.t) {
                if self.spent >= self.options.max_steps {
                    return Err(Error::StepBudget);
                }
                self.advance(node, cancel, out)?;
                self.spent += 1;
            }
            self.emit(node, out)?;
            *done += 1;
        }
        Ok(())
    }

    /// Правая часть в принятой точке; заодно запаздывания справа.
    fn refresh(&mut self) -> Result<()> {
        read_all(&self.history, &self.readers, self.t, &mut self.buf.delayed);
        if !self.fresh {
            let n = self.y.len();
            let at = Point { t: self.t, y: &self.y, delayed: &self.buf.delayed, mode: &self.mode };
            self.system.rhs(&at, &mut self.k[..n]);
            if let Some(e) = not_finite(&self.k[..n]) {
                return Err(e);
            }
            self.fresh = true;
        }
        Ok(())
    }

    /// Выдаваемые величины в принятой точке — в `buf.out`.
    fn outputs(&mut self) -> Result<()> {
        if self.buf.out.is_empty() {
            return Ok(());
        }
        self.refresh()?;
        let at = Point { t: self.t, y: &self.y, delayed: &self.buf.delayed, mode: &self.mode };
        self.system.output(&at, &self.k[..self.y.len()], &mut self.buf.out);
        not_finite(&self.buf.out).map_or(Ok(()), Err)
    }

    fn emit(&mut self, node: f64, out: &mut impl Sink) -> Result<()> {
        self.outputs()?;
        out.node(node, &self.buf.out)
    }

    /// Сигналы истории в принятой точке.
    fn signals(&mut self) -> Result<Vec<f64>> {
        let mut row = vec![0.0; self.buf.signals.len()];
        if let Some(d) = self.system.delays() {
            read_all(&self.history, &self.readers, self.t, &mut self.buf.delayed);
            let at = Point { t: self.t, y: &self.y, delayed: &self.buf.delayed, mode: &self.mode };
            d.record(&at, &mut row);
        }
        not_finite(&row).map_or(Ok(row), Err)
    }

    /// Границы новой ветви и предел шага в ней.
    fn refresh_surfaces(&mut self) -> Result<()> {
        self.surfaces.clear();
        if let Some(e) = self.system.events() {
            e.surfaces(&self.mode, &mut self.surfaces);
        }
        self.muted.clear();
        self.muted.resize(self.surfaces.len(), false);
        if self.surfaces.iter().any(|s| s.guard >= self.buf.row.len()) {
            return Err(Error::LengthMismatch);
        }
        if !self.surfaces.iter().all(|s| s.level.is_finite()) {
            return Err(Error::NotFinite);
        }
        self.quarter = match self.system.time_law(&self.mode) {
            TimeLaw::Polynomial => f64::INFINITY,
            // При ω = 0 — бесконечность: синус постоянен.
            TimeLaw::Harmonic(w) => FRAC_PI_2 / finite_size(w)?,
        };
        Ok(())
    }

    /// Ближайшее известное событие; без него — бесконечность.
    fn known(&self) -> Result<f64> {
        let t = self.system.next_known(&self.mode).unwrap_or(f64::INFINITY);
        if t.is_nan() { Err(Error::NotFinite) } else { Ok(t) }
    }

    fn next_arrival(&self) -> f64 {
        self.readers.iter().filter_map(|r| self.history.arrival(r)).fold(f64::INFINITY, f64::min)
    }

    /// Применить вместе все скачки, наступившие в принятой точке. М-F-016.
    fn settle(&mut self, out: &mut impl Sink) -> Result<()> {
        let until = self.t + resolution(self.t);
        if self.known()? <= until || self.next_arrival() <= until {
            self.transition(Cause::Jump { until }, None, out)?;
            // Система обязана снять применённые события.
            if self.known()? <= until {
                return Err(Error::EventFailure);
            }
        }
        Ok(())
    }

    /// Постоянен ли в текущем режиме сигнал истории.
    fn is_steady(&self, signal: usize) -> bool {
        self.system.delays().is_some_and(|d| d.constant(signal, &self.mode))
    }

    /// Одна дискретная транзакция: левая сторона, смена режима, правая сторона,
    /// разрывы истории, журнал. `crossed` — номер пересечённой поверхности.
    fn transition(
        &mut self,
        cause: Cause,
        crossed: Option<usize>,
        out: &mut impl Sink,
    ) -> Result<()> {
        // Начало истории отмечается всегда: до первой отметки читатель стоит на
        // месте, и пройденные участки не освобождаются.
        let after_start = !matches!(cause, Cause::Start { .. });
        let steady: Vec<bool> =
            (0..self.buf.signals.len()).map(|i| after_start && self.is_steady(i)).collect();
        // Запаздывания слева: приход разрыва сдвигает чтение истории вправо.
        let mut before = vec![0.0; self.readers.len()];
        read_all(&self.history, &self.readers, self.t, &mut before);
        let left_signals =
            if self.started { self.signals()? } else { vec![0.0; self.buf.signals.len()] };
        self.outputs()?;
        let left = self.buf.out.clone();
        // Порядок, с которым пришедший разрыв входит в каждый сигнал.
        let mut levels = vec![u8::MAX; left_signals.len()];
        let mut call = true;
        if let Cause::Jump { until } = cause {
            call = self.known()? <= until;
            for (i, r) in self.readers.iter_mut().enumerate() {
                if let Some(k) = self.history.arrive(r, until) {
                    call |= k == 0;
                    for (s, level) in levels.iter_mut().enumerate() {
                        let passes = self.system.delays().is_none_or(|d| d.passes(i, s));
                        *level = (*level).min(k + u8::from(!passes));
                    }
                }
            }
        }
        let mut counted = false;
        if call {
            read_all(&self.history, &self.readers, self.t, &mut self.buf.delayed);
            let mut next = self.mode.clone();
            let at = Point { t: self.t, y: &self.y, delayed: &self.buf.delayed, mode: &self.mode };
            let left = Point { delayed: &before, ..at };
            counted = self.system.switch(&left, &at, &cause, &mut next);
            self.commit_mode(next, crossed)?;
            levels.fill(1);
        }
        self.fresh = false;
        self.unverified = true;
        self.event_at = self.t;
        let right_signals = self.signals()?;
        for (i, level) in levels.into_iter().enumerate() {
            let jumped = left_signals[i] != right_signals[i];
            if !jumped && steady[i] && self.is_steady(i) {
                // Сигнал постоянен до и после и остался тем же: разрыва нет ни в одной
                // производной.
                // Записанный, он возвращался бы через каждое запаздывание, и у частого
                // реле их число росло бы с каждым переключением.
                continue;
            }
            self.history.push_break(i, self.t, if jumped { 0 } else { level.max(1) })?;
        }
        if call {
            self.outputs()?;
            let right = self.buf.out.clone();
            let kind = match cause {
                Cause::Start { .. } => Kind::Start,
                Cause::Jump { .. } => Kind::Jump,
                Cause::Cross(s) => Kind::Cross(s),
            };
            out.event(Event { t: self.t, kind, counted, left, right })?;
        }
        if counted {
            self.switches += 1;
            self.streak.add(&cause, self.t, self.tau_min);
            if self.switches > self.options.max_switches {
                return Err(if self.streak.slides { Error::Sliding } else { Error::SwitchBudget });
            }
        }
        Ok(())
    }

    fn commit_mode(&mut self, next: S::Mode, crossed: Option<usize>) -> Result<()> {
        let changed = next != self.mode;
        if crossed.is_none() {
            self.visited.clear();
        }
        if changed {
            let old = core::mem::replace(&mut self.mode, next);
            self.visited.push(old);
            // Возврат без продвижения времени: при пересечении — скольжение.
            if self.visited.contains(&self.mode) {
                let crossing = crossed.is_some();
                return Err(if crossing { Error::Sliding } else { Error::EventFailure });
            }
            self.refresh_surfaces()?;
        } else if let Some(i) = crossed {
            self.muted[i] = true;
        }
        Ok(())
    }

    /// Один принятый шаг не дальше `node` и события в его конце.
    fn advance(&mut self, node: f64, cancel: &impl Cancel, out: &mut impl Sink) -> Result<()> {
        let t = self.t;
        let target = node.min(self.known()?).min(self.next_arrival());
        let longest = self.longest();
        let limit = self.h.min(longest);
        // Остаток короче наименьшего шага отдельно не считается.
        let mut t1 = if limit + resolution(t) >= target - t { target } else { t + limit };
        let mut rejects = 0;
        let mut localized = 0;
        let mut at_cut = false;
        let mut reason = Error::StepAccuracy;
        self.coarse = false;
        loop {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let h = t1 - t;
            // Короче наименьшего шага — только ровно до события или узла.
            let exact = t1 == target || localized > 0;
            let over = h <= 0.0 || (h < resolution(t) && !exact) || rejects >= MAX_REJECTS;
            if over || (self.coarse_at.is_some() && !self.coarse && rejects >= PATIENCE) {
                let stuck = reason == Error::StepAccuracy;
                let more = !self.coarse && self.coarse_spent < MAX_COARSE;
                if stuck && more && !self.explodes(true) {
                    // Запасной шаг: проба с начала, к допускам прибавлено округление
                    // времени. Там, где обычный шаг проходит, его нет.
                    self.coarse = true;
                    let limit = limit.max(WIDE * resolution(t)).min(self.tau_min).min(self.quarter);
                    t1 = if limit + resolution(t) >= target - t { target } else { t + limit };
                    (rejects, localized, at_cut) = (0, 0, false);
                    continue;
                }
                if over {
                    let ends = stuck && self.explodes(false);
                    return Err(if ends { Error::RangeHigh } else { reason });
                }
            }
            self.refresh()?;
            let error = match self.check(t1, h) {
                Ok(e) => e,
                Err(e) => {
                    reason = e;
                    f64::INFINITY
                }
            };
            if error > 1.0 {
                if error.is_finite() {
                    reason = Error::StepAccuracy;
                }
                self.stats.rejected += 1;
                rejects += 1;
                localized = 0;
                at_cut = false;
                t1 = t + 0.5 * h;
                continue;
            }
            tableau::dense_coeffs(h, &self.y, &self.y1, &self.k, &mut self.buf.r);
            let width = LOCATE * t1.abs().max(1.0);
            let (hit, modelled) = match self.locate(t1, h, width, at_cut, localized > 0)? {
                Scan::Clear => (None, true),
                Scan::Hit(hit) => (Some(hit), true),
                Scan::Refine => (None, false),
            };
            if let Some(hit) = hit {
                if hit.hi == 0.0 {
                    // Поверхность пройдена уже в начале шага: время не движется.
                    self.cross(hit.index, out)?;
                    return self.settle(out);
                }
                if (1.0 - hit.lo) * h > width {
                    localized += 1;
                    if localized > MAX_LOCALIZE {
                        return Err(Error::EventFailure);
                    }
                    self.stats.shortened += 1;
                    at_cut |= hit.cut;
                    if hit.cut && hit.hi * h < resolution(t) {
                        // Нуль e у самого начала: делить нечего.
                        continue;
                    }
                    // Конец пробы — правый край скобки: за границей, но не дальше
                    // её ширины.
                    let end = t + hit.hi * h + if hit.cut { 0.0 } else { PART * width };
                    t1 = end.min(t1);
                    continue;
                }
            }
            if !modelled || !self.record(t1, h)? {
                self.stats.rejected += 1;
                rejects += 1;
                reason = Error::StepAccuracy;
                localized = 0;
                at_cut = false;
                t1 = t + 0.5 * h;
                continue;
            }
            let dense = Dense { t, t1, h, y0: &self.y, y1: &self.y1, r: &self.buf.r };
            out.step(&Step::new(dense, self.sizes))?;
            let end = Point { t: t1, y: &self.y1, delayed: &self.buf.delayed, mode: &self.mode };
            for (top, x) in self.sizes.iter_mut().zip(self.system.sizes(&end)) {
                *top = top.max(x);
            }
            self.stats.capped += u64::from(h >= 0.999 * longest);
            self.accept(t1, h, error, rejects > 0);
            if let Some(hit) = hit.filter(|h| !h.cut) {
                self.cross(hit.index, out)?;
            }
            return self.settle(out);
        }
    }

    /// Решение уходит в бесконечность за конечное время: координата растёт так,
    /// что умножится за тысячу наименьших шагов. Последней пробе там всё равно,
    /// кончиться переполнением или отказом точности, и причина зависела бы от
    /// сетки выдачи. М-F-016.
    ///
    /// `sure` — координата вдобавок не меньше половины своего наибольшего значения.
    /// Иначе она могла лишь быстро пройти через нуль: сразу за ним рост выглядит так
    /// же.
    ///
    /// Быстро растёт и ограниченное решение, у которого постоянная времени или период
    /// короче разрешения. Но его размах стоит, а у взрыва за то же время удваивается.
    /// Сразу после события размах сравнить не с чем: там скорость обязана расти от
    /// стадии к стадии последней пробы.
    fn explodes(&self, sure: bool) -> bool {
        let soon = SOON * resolution(self.t);
        let calm = self.t - self.event_at >= 3.0 * soon;
        let n = self.y.len();
        (0..n).any(|i| {
            let (y, k, next) = (self.y[i], self.k[i], self.k[n + i]);
            let gains = if calm {
                self.tops[i] >= 2.0 * self.marks[0][i]
            } else {
                k * next > 0.0 && next.abs() >= 1.5 * k.abs()
            };
            let grows = y * k > 0.0 && k.abs() * soon >= y.abs() && gains;
            let large = y.abs() >= 1e12 * self.units[i];
            grows && large && (!sure || y.abs() >= 0.5 * self.tops[i])
        })
    }

    fn cross(&mut self, index: usize, out: &mut impl Sink) -> Result<()> {
        // Скольжение, у которого счётчик дребезга снят ответом `false`.
        let guard = self.surfaces[index].guard;
        let (low, high) = self.span[guard];
        let still = high - low <= CROWD_NOISE * (self.buf.noise[guard] + self.options.atol);
        let soon = self.t - self.crossed_at <= CROWD_TIME * self.t.abs().max(1.0);
        self.crowded = if still && soon { self.crowded + 1 } else { 0 };
        if self.crowded > MAX_CROWDED {
            return Err(Error::Sliding);
        }
        self.crossed_at = self.t;
        self.span.fill(NOTHING);
        self.transition(Cause::Cross(self.surfaces[index]), Some(index), out)
    }

    /// Норма ошибки пробы. У первого шага и у шага после события — ещё и пробы
    /// половинной длины. М-F-013.
    ///
    /// Оценка ошибки пары как функция hλ имеет корни (39 ± j√419)/10: там она
    /// равна нулю при ошибке шага в десятки процентов. Обычный шаг растёт не
    /// больше чем в 5 раз от проверенного, а здесь сравнить её ещё не с чем:
    /// событие возбуждает моду, которая до него стояла. Обе длины в корень одной
    /// моды попасть не могут.
    fn check(&mut self, t1: f64, h: f64) -> Result<f64> {
        if self.unverified && 0.5 * h > resolution(self.t) {
            let half = self.probe(self.t + 0.5 * h, 0.5 * h)?;
            if half > 1.0 {
                return Ok(half);
            }
        }
        self.probe(t1, h)
    }

    /// Стадии пробы и норма ошибки. М-F-013.
    fn probe(&mut self, t1: f64, h: f64) -> Result<f64> {
        let n = self.y.len();
        for (s, &c) in C.iter().enumerate().skip(1) {
            let (done, rest) = self.k.split_at_mut(s * n);
            tableau::increment(s, h, done, &mut self.buf.inc);
            let state = if s < STAGES - 1 {
                for ((o, y), d) in self.buf.y.iter_mut().zip(&self.y).zip(&self.buf.inc) {
                    *o = y + d;
                }
                &self.buf.y
            } else {
                for i in 0..n {
                    let (y, c) = two_sum(self.y[i], self.buf.inc[i] + self.carry[i]);
                    self.y1[i] = y;
                    self.carry1[i] = c;
                }
                &self.y1
            };
            if let Some(e) = not_finite(state) {
                return Err(e);
            }
            let t = if c == 1.0 { t1 } else { self.t + c * h };
            read_all(&self.history, &self.readers, t, &mut self.buf.delayed);
            let at = Point { t, y: state, delayed: &self.buf.delayed, mode: &self.mode };
            self.system.rhs(&at, &mut rest[..n]);
            if let Some(e) = not_finite(&rest[..n]) {
                return Err(e);
            }
        }
        tableau::error_vector(h, &self.k, &mut self.buf.inc);
        let mut worst = 0.0_f64;
        for i in 0..n {
            let size = self.y[i].abs().max(self.y1[i].abs());
            let mut unit = self.units[i] + self.options.rtol * size;
            if self.coarse {
                // Координата известна не точнее, чем время, в которое она взята.
                let rate = self.k[i].abs().max(self.k[(STAGES - 1) * n + i].abs());
                let blur = 4.0 * U * self.t.abs().max(1.0) * rate;
                // Больше — сигнал быстрее времени: на таком шаге верного ответа нет.
                unit += blur.min(BLUR * self.tops[i].max(size));
            }
            let part = self.buf.inc[i].abs();
            if part.is_nan() {
                return Err(Error::RangeHigh);
            }
            if part > 0.0 {
                worst = worst.max(part / unit);
            }
        }
        Ok(worst)
    }

    /// Первое пересечение на пробе. `confirm` — проба уже укорочена до события:
    /// пересечение у самого конца засчитывается без выхода за шум.
    fn locate(
        &mut self,
        t1: f64,
        h: f64,
        width: f64,
        skip_cuts: bool,
        confirm: bool,
    ) -> Result<Scan> {
        // Без поверхностей функции не считаются: что с ними было, неизвестно.
        let unseen = self.surfaces.is_empty();
        self.buf.span.fill(if unseen { (f64::NEG_INFINITY, f64::INFINITY) } else { NOTHING });
        let Some(events) = self.system.events().filter(|_| !unseen) else {
            return Ok(Scan::Clear);
        };
        let (first, last) = self.buf.edges.split_at_mut(self.readers.len());
        read_direct(&self.history, &self.readers, self.t, first);
        read_direct(&self.history, &self.readers, t1, last);
        let edge = |t, y, delayed| Point { t, y, delayed, mode: &self.mode };
        let probe = Probe {
            start: edge(self.t, &self.y[..], &*first),
            end: edge(t1, &self.y1[..], &*last),
            rtol: self.options.rtol,
            atol: self.options.atol,
        };
        for (i, s) in self.surfaces.iter().enumerate() {
            if i == 0 || self.surfaces[i - 1].guard != s.guard {
                self.buf.noise[s.guard] = finite_size(events.noise(s.guard, &probe))?;
            }
        }
        let mut joints = core::mem::take(&mut self.buf.joints);
        joints.clear();
        for r in self.readers.iter().filter(|r| r.delay.direct) {
            self.history.joints(r, self.t, t1, &mut joints);
        }
        joints.sort_unstable_by(f64::total_cmp);
        let mut trackers = core::mem::take(&mut self.buf.trackers);
        trackers.clear();
        for s in &self.surfaces {
            trackers.push(Tracker::new(s.direction == Direction::Cut, self.buf.noise[s.guard]));
        }
        let mut hidden = core::mem::take(&mut self.buf.hidden);
        hidden.clear();
        hidden.resize(self.surfaces.len(), 0.0);
        let mut samples = core::mem::take(&mut self.buf.guards);
        let mut row = core::mem::take(&mut self.buf.row);
        let result = (|| {
            let dense = Dense { t: self.t, t1, h, y0: &self.y, y1: &self.y1, r: &self.buf.r };
            let mut point = Sampler {
                mode: &self.mode,
                readers: &self.readers,
                history: &self.history,
                dense,
                y: &mut self.buf.y,
                delayed: &mut self.buf.delayed,
            };
            let narrow = PART * width / h;
            let ends = joints.iter().map(|t| ((t - self.t) / h).min(1.0)).chain([1.0]);
            let mut a = 0.0;
            for b in ends {
                if b <= a {
                    continue;
                }
                for i in 0..5 {
                    let theta = if i == 4 { b } else { a + 0.25 * (b - a) * i as f64 };
                    events.guard(&point.at(theta), &mut row);
                    for (g, &v) in row.iter().enumerate() {
                        samples[5 * g + i] = v;
                        let (low, high) = &mut self.buf.span[g];
                        (*low, *high) = (low.min(v), high.max(v));
                    }
                }
                let (ta, tb) = (point.dense.time(a), point.dense.time(b));
                let scale = fifth_power(h);
                let model = Model { events, mode: &self.mode, ta, tb, scale };
                events.guard(&point.at(a + EXTRA[0] * (b - a)), &mut row);
                for (i, s) in self.surfaces.iter().enumerate() {
                    if i > 0 && self.surfaces[i - 1].guard == s.guard {
                        continue;
                    }
                    let v: &[f64] = &samples[5 * s.guard..5 * s.guard + 5];
                    let mut slack = self.buf.noise[s.guard] + self.options.atol;
                    if self.coarse {
                        let length = (b - a) * h;
                        let brief = length < BRIEF * U * t1.abs().max(1.0);
                        let share = if brief { f64::INFINITY } else { STEEP_GUARD };
                        slack += time_rounding(v, t1, length, share);
                    }
                    if !model.fits(s.guard, v, row[s.guard], fifth_power(b - a), slack)? {
                        return Ok(Scan::Refine);
                    }
                }
                let mut best: Option<Hit> = None;
                for (index, (s, tracker)) in self.surfaces.iter().zip(&mut trackers).enumerate() {
                    let cut = s.direction == Direction::Cut;
                    if cut && skip_cuts {
                        continue;
                    }
                    let sign = if s.direction == Direction::Down { -1.0 } else { 1.0 };
                    let mut v = [0.0; 5];
                    for (o, x) in v.iter_mut().zip(&samples[5 * s.guard..]) {
                        *o = sign * (x - s.level);
                    }
                    if a == 0.0 && !cut && v[0] > 0.0 && !self.muted[index] {
                        tracker.pending = Some((0.0, 0.0));
                    }
                    if !cut && !self.muted[index] {
                        hidden[index] = v.iter().fold(hidden[index], |a, x| a.max(*x));
                    }
                    let fifth = model.fifth(s.guard)?;
                    // Быстрый отсев: ветвь заведомо не покинута.
                    if !cut && fifth == 0.0 && bernstein(&v).iter().all(|&c| c <= 0.0) {
                        continue;
                    }
                    tracker.walk(Cell { a, b, v }, fifth, narrow, &mut |theta| {
                        events.guard(&point.at(theta), &mut row);
                        Ok(sign * (row[s.guard] - s.level))
                    })?;
                    // Перекрывшиеся скобки — один момент: решает порядок списка.
                    if let Some((lo, hi)) = tracker.found
                        && best.is_none_or(|b| hi <= b.lo)
                    {
                        best = Some(Hit { index, lo, hi, cut });
                    }
                }
                if let Some(hit) = best {
                    return Ok(Scan::Hit(hit));
                }
                a = b;
            }
            if confirm {
                for (index, t) in trackers.iter().enumerate() {
                    let cut = self.surfaces[index].direction == Direction::Cut;
                    if let Some((lo, hi)) = t.pending
                        && !cut
                        && (1.0 - lo) * h <= width
                    {
                        return Ok(Scan::Hit(Hit { index, lo, hi, cut }));
                    }
                }
            }
            Ok(Scan::Clear)
        })();
        self.buf.joints = joints;
        self.buf.guards = samples;
        self.buf.row = row;
        self.buf.trackers = trackers;
        let result = match result {
            Ok(Scan::Clear) => self.excused(t1, &hidden).map(|()| Scan::Clear),
            other => other,
        };
        self.buf.hidden = hidden;
        result
    }

    /// Отказ, если порог шума скрыл выход за границу ветви, который погрешностью
    /// интегратора не объясняется. М-F-015.
    ///
    /// Порог задаёт система, и завышенный молча отменял бы события. Поэтому
    /// скрытый выход сверяется с настоящей чувствительностью g: допуски координат
    /// переносятся на неё разностями. Запас 1000 и доля 10⁻⁶ — чтобы верный порог,
    /// в том числе с округлением больших слагаемых, под отказ не попал.
    fn excused(&mut self, t1: f64, hidden: &[f64]) -> Result<()> {
        let Options { rtol, atol, .. } = self.options;
        let Some(events) = self.system.events() else { return Ok(()) };
        for (s, &over) in self.surfaces.iter().zip(hidden) {
            let (low, high) = self.buf.span[s.guard];
            let size = s.level.abs() + low.abs().max(high.abs());
            let rest = HIDDEN * (atol / 1e-12 + size);
            if over <= rest {
                continue;
            }
            let (n, last) = (self.y1.len(), self.readers.len());
            let mut inputs = [&self.y1[..], &self.buf.edges[last..]].concat();
            let mut row = vec![0.0; self.buf.row.len()];
            let mut value = |v: &[f64]| {
                let (y, delayed) = v.split_at(n);
                events.guard(&Point { t: t1, y, delayed, mode: &self.mode }, &mut row);
                row[s.guard]
            };
            let base = value(&inputs);
            let mut moved = 0.0;
            for i in 0..inputs.len() {
                let x = inputs[i];
                // Не прямое запаздывание: в g не входит.
                if x.is_nan() {
                    continue;
                }
                // Сдвиг много больше допуска, чтобы разность не утонула в
                // округлении g.
                let unit = atol + rtol * x.abs();
                inputs[i] = x + SHIFT * unit;
                moved += (value(&inputs) - base).abs() / SHIFT;
                inputs[i] = x;
            }
            if over > 1e3 * moved + rest || moved.is_nan() {
                return Err(Error::EventFailure);
            }
        }
        Ok(())
    }

    /// Записать сигналы на принятой пробе. `false` — сигнал не описывается
    /// участками допустимой длины, шаг надо уменьшить. М-F-010.
    fn record(&mut self, t1: f64, h: f64) -> Result<bool> {
        let signals = self.buf.signals.len();
        let Some(delays) = self.system.delays().filter(|_| !self.readers.is_empty()) else {
            return Ok(true);
        };
        let mut parts = core::mem::take(&mut self.buf.segments);
        let mut values = core::mem::take(&mut self.buf.values);
        let mut row = core::mem::take(&mut self.buf.signals);
        // Чётные из первых девяти точек — узлы участка, остальные — проверка.
        let mut grid = core::mem::take(&mut self.buf.grid);
        let mut stack = core::mem::take(&mut self.buf.stack);
        parts.clear();
        values.clear();
        stack.clear();
        stack.push((0.0, 1.0));
        let dense = Dense { t: self.t, t1, h, y0: &self.y, y1: &self.y1, r: &self.buf.r };
        let mut point = Sampler {
            mode: &self.mode,
            readers: &self.readers,
            history: &self.history,
            dense,
            y: &mut self.buf.y,
            delayed: &mut self.buf.delayed,
        };
        let mut bad = None;
        let steep = self.coarse || self.coarse_at.is_some();
        let limit = if steep { COARSE_PARTS } else { MAX_PARTS };
        if (0..signals).all(|s| delays.constant(s, &self.mode)) {
            stack.clear();
            delays.record(&point.at(0.0), &mut row);
            bad = not_finite(&row);
            parts.push((point.dense.time(0.0), point.dense.time(1.0)));
            for &s in row.iter() {
                values.extend([s; 5]);
            }
        }
        while let Some((a, b)) = stack.pop() {
            for i in 0..GRID {
                let theta = if i == 8 { b } else { a + (b - a) * part(i) };
                delays.record(&point.at(theta), &mut row);
                grid[i * signals..(i + 1) * signals].copy_from_slice(&row);
            }
            bad = not_finite(&grid);
            if bad.is_some() {
                break;
            }
            let fits = |terms: &[f64]| {
                (0..signals).all(|s| {
                    let v = [0, 1, 2, 3, 4].map(|j| grid[2 * j * signals + s]);
                    let size = v.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
                    let length = h * (b - a);
                    let mut rounding = signal_rounding(&v, terms[s], t1, length);
                    if self.coarse {
                        rounding = rounding.max(time_rounding(&v, t1, length, STEEP_SIGNAL));
                    }
                    let unit = self.options.atol + self.options.rtol * size + rounding;
                    CHECKS.iter().all(|(i, w)| {
                        let p = weighted(w, &v);
                        (p - grid[i * signals + s]).abs() <= unit
                    })
                })
            };
            row.fill(0.0);
            let mut good = fits(&row);
            if !good {
                // Сумма, в которой слагаемые сократились, точнее них не бывает:
                // деление участка этого не лечит.
                delays.terms(&point.at(b), &mut row);
                bad = not_finite(&row);
                if bad.is_some() {
                    break;
                }
                good = fits(&row);
            }
            if good {
                parts.push((point.dense.time(a), point.dense.time(b)));
                for s in 0..signals {
                    values.extend((0..5).map(|j| grid[2 * j * signals + s]));
                }
            } else if b - a <= MIN_PART || parts.len() >= limit {
                break;
            } else {
                let m = 0.5 * (a + b);
                stack.extend([(m, b), (a, m)]);
            }
        }
        let done = parts.last().is_some_and(|p| p.1 == t1);
        let mut result = bad.map_or(Ok(done), Err);
        if result == Ok(true) {
            for (p, v) in parts.iter().zip(values.chunks_exact(5 * signals)) {
                if let Err(e) = self.history.push(p.0, p.1, v) {
                    result = Err(e);
                    break;
                }
            }
        }
        self.buf.segments = parts;
        self.buf.values = values;
        self.buf.signals = row;
        self.buf.grid = grid;
        self.buf.stack = stack;
        result
    }

    fn accept(&mut self, t1: f64, h: f64, error: f64, after_reject: bool) {
        if self.muted.contains(&true) {
            let mut row = vec![0.0; self.buf.row.len()];
            read_all(&self.history, &self.readers, t1, &mut self.buf.delayed);
            let at = Point { t: t1, y: &self.y1, delayed: &self.buf.delayed, mode: &self.mode };
            if let Some(e) = self.system.events() {
                e.guard(&at, &mut row);
            }
            for (m, s) in self.muted.iter_mut().zip(&self.surfaces) {
                let beyond = match s.direction {
                    Direction::Down => row[s.guard] < s.level,
                    _ => row[s.guard] > s.level,
                };
                *m &= beyond;
            }
        }
        let n = self.y.len();
        if self.coarse {
            self.coarse_at.get_or_insert(self.t);
            self.stats.coarse += 1;
            self.coarse_spent += 1;
        }
        if t1 - self.marked_at >= SOON * resolution(t1) {
            self.marks.swap(0, 1);
            self.marks[1].copy_from_slice(&self.tops);
            self.marked_at = t1;
        }
        for (top, y) in self.tops.iter_mut().zip(&self.y1) {
            *top = top.max(y.abs());
        }
        self.k.copy_within((STAGES - 1) * n.., 0);
        self.fresh = true;
        core::mem::swap(&mut self.y, &mut self.y1);
        core::mem::swap(&mut self.carry, &mut self.carry1);
        self.t = t1;
        self.visited.clear();
        self.unverified = false;
        for (all, new) in self.span.iter_mut().zip(&self.buf.span) {
            *all = (all.0.min(new.0), all.1.max(new.1));
        }
        let grow = if error == 0.0 { 5.0 } else { (0.9 * math::pow(error, -0.2)).clamp(0.2, 5.0) };
        self.h = h * if after_reject { grow.min(1.0) } else { grow };
        self.stats.accepted += 1;
        if !self.readers.is_empty() {
            self.stats.history = self.stats.history.max(self.history.len());
            for r in &mut self.readers {
                self.history.advance(r, t1);
            }
            self.history.prune(&self.readers);
        }
    }
}

/// Σ wⱼvⱼ.
fn weighted(w: &[f64; 5], v: &[f64]) -> f64 {
    w.iter().zip(v).fold(0.0, |a, (w, v)| a + w * v)
}

/// Округление сигнала истории на участке длиной `length`: 4u·Σ — самого значения,
/// 16u·t·Δs/Δt — времени, в которое оно взято; `v` — пять узлов участка. Не больше
/// 10⁻¹¹Σ: крутизна необъявленного скачка — не повод его пропустить. М-F-010.
fn signal_rounding(v: &[f64; 5], terms: f64, t: f64, length: f64) -> f64 {
    let time = 16.0 * U * t.abs() * (4.0 * largest_step(v) / length);
    (4.0 * U * terms + time).min(ROUNDING * terms)
}

/// Округление времени на участке в запасном шаге: 16u·t·Δs/Δt, но не больше доли
/// `share` размаха — см. [`STEEP_SIGNAL`]. М-F-013.
fn time_rounding(v: &[f64], t: f64, length: f64, share: f64) -> f64 {
    let step = largest_step(v);
    (16.0 * U * t.abs() * (4.0 * step / length)).min(share * step)
}

/// Наибольшая разность соседних узлов участка.
fn largest_step(v: &[f64]) -> f64 {
    v.windows(2).fold(0.0, |a: f64, w| a.max((w[1] - w[0]).abs()))
}

/// Переключения подряд на одном пороге: по периодам, то есть парам «туда и
/// обратно». М-F-016.
///
/// Закон без гистерезиса возвращает вход на порог с обеих сторон, и переключения
/// сгущаются. У реле с полосой пороги чередуются, а у цикла — установившегося или
/// с дрейфом — соседние периоды почти одинаковы.
#[derive(Clone, Debug)]
struct Streak {
    guard: usize,
    level: f64,
    count: u32,
    /// Конец последнего периода и конец последней длинной серии.
    end: f64,
    mark: f64,
    /// Последние периоды, новый — последним.
    periods: [f64; Streak::ROW],
    /// Переключения сгустились: скольжение.
    slides: bool,
}

impl Streak {
    /// Сколько периодов подряд обязаны укорачиваться.
    const ROW: usize = 6;
    /// Во сколько раз второй из них длиннее последнего. При подходе к скольжению
    /// частота растёт линейно, k-й период ∝ 1/(k − 1/2), и отношение равно 3,7.
    /// Первый не считается: в него попадает пауза до начала переключений.
    const SHRINK: f64 = 2.0;
    /// Столько переключений за время [`CROWD_TIME`] — время почти стоит.
    const STILL: u32 = 24;

    fn new() -> Self {
        Self {
            guard: usize::MAX,
            level: 0.0,
            count: 0,
            end: 0.0,
            mark: 0.0,
            periods: [f64::INFINITY; Self::ROW],
            slides: false,
        }
    }

    /// Учесть переключение в момент `t`; `tau` — наименьшее запаздывание. Цикл,
    /// который держится на запаздывании, чаще него не переключается.
    fn add(&mut self, cause: &Cause, t: f64, tau: f64) {
        let Cause::Cross(s) = cause else {
            *self = Self::new();
            return;
        };
        if self.count == 0 || (self.guard, self.level) != (s.guard, s.level) {
            let start = Self { guard: s.guard, level: s.level, end: t, ..Self::new() };
            *self = Self { mark: t, ..start };
        }
        self.count += 1;
        if self.count.is_multiple_of(2) {
            let last = t - self.end;
            self.end = t;
            self.periods.rotate_left(1);
            self.periods[Self::ROW - 1] = last;
            let known = self.periods[0].is_finite();
            let falls = known && self.periods.windows(2).all(|w| w[1] < w[0]);
            self.slides |= falls && self.periods[1] >= Self::SHRINK * last && last < 2.0 * tau;
        }
        if self.count.is_multiple_of(Self::STILL) {
            let last = t - self.mark;
            self.mark = t;
            let still = last <= CROWD_TIME * t.abs().max(1.0);
            self.slides |= still && last < f64::from(Self::STILL) * tau;
        }
    }
}

/// Доля участка истории, в которой берётся точка номер i.
fn part(i: usize) -> f64 {
    if i < 9 { i as f64 / 8.0 } else { EXTRA[i - 9] }
}

/// Конечное неотрицательное число из метода системы.
fn finite_size(x: f64) -> Result<f64> {
    if !x.is_finite() {
        Err(Error::NotFinite)
    } else if x < 0.0 {
        Err(Error::OutOfDomain)
    } else {
        Ok(x)
    }
}

/// Обещание системы о функциях событий на куске пробы: многочлен 4-й степени и
/// остаток с известной пятой производной.
struct Model<'a, M> {
    events: &'a dyn Events<M>,
    mode: &'a M,
    ta: f64,
    tb: f64,
    /// (длина пробы)⁵: перевод производной по времени в производную по θ.
    scale: f64,
}

impl<M> Model<'_, M> {
    /// Граница |d⁵g/dθ⁵|; бесконечность — граница неизвестна.
    fn fifth(&self, guard: usize) -> Result<f64> {
        let f = self.events.guard_fifth(guard, self.ta, self.tb, self.mode);
        if f.is_nan() {
            Err(Error::NotFinite)
        } else if f < 0.0 {
            Err(Error::OutOfDomain)
        } else {
            Ok(f * self.scale)
        }
    }

    /// Согласуется ли значение `x` в точке [`EXTRA`]`[0]` куска с многочленом по
    /// пяти узлам `v`. `width5` — пятая степень доли куска в пробе.
    fn fits(&self, guard: usize, v: &[f64], x: f64, width5: f64, slack: f64) -> Result<bool> {
        if let Some(e) = not_finite(&[x]).or(not_finite(v)) {
            return Err(e);
        }
        let top = v.iter().fold(x.abs(), |a, b| a.max(b.abs()));
        let rest = self.fifth(guard)? * width5 * VALUE_REST;
        let p = weighted(&CHECKS[4].1, v);
        Ok((p - x).abs() <= rest + slack + 1e-9 * top)
    }
}

/// ⌈length/tau⌉ ≤ limit в точных дробях. М-F-013.
fn fits(length: f64, tau: f64, limit: u64) -> Result<bool> {
    let q = |x: f64| RBig::try_from(x).map_err(|_| Error::NotFinite);
    Ok(q(length)? <= q(tau)? * RBig::from(limit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m_f_010_check_points_between_the_nodes() {
        assert_eq!([0, 1, 4, 8].map(part), [0.0, 0.125, 0.5, 1.0]);
        assert_eq!([9, 10].map(part), EXTRA);
    }

    /// g с заданной границей пятой производной.
    struct Bound(f64);

    impl Events<()> for Bound {
        fn guards(&self) -> usize {
            1
        }
        fn guard(&self, _: &Point<'_, ()>, _: &mut [f64]) {}
        fn guard_fifth(&self, _: usize, _: f64, _: f64, (): &()) -> f64 {
            self.0
        }
        fn noise(&self, _: usize, _: &Probe<'_, ()>) -> f64 {
            0.0
        }
        fn surfaces(&self, (): &(), _: &mut Vec<Surface>) {}
    }

    #[test]
    fn m_f_015_promise_about_a_guard_is_checked() {
        // g = x⁵: g⁽⁵⁾ = 120, отклонение от многочлена по пяти узлам в точке
        // 0,309 — 1,07·10⁻³, граница остатка — 2,96·10⁻⁵ от производной.
        let g = |x: f64| x * x * x * x * x;
        let v = [0.0, 0.25, 0.5, 0.75, 1.0].map(g);
        let fits = |fifth, scale, width5, slack| {
            let model = Model { events: &Bound(fifth), mode: &(), ta: 0.0, tb: 1.0, scale };
            model.fits(0, &v, g(EXTRA[0]), width5, slack)
        };
        assert_eq!(fits(120.0, 1.0, 1.0, 0.0), Ok(true));
        assert_eq!(fits(30.0, 1.0, 1.0, 0.0), Ok(false));
        assert_eq!(fits(0.0, 1.0, 1.0, 0.0), Ok(false));
        // Единицы времени и доля куска входят множителями.
        assert_eq!((fits(30.0, 4.0, 1.0, 0.0), fits(30.0, 1.0, 4.0, 0.0)), (Ok(true), Ok(true)));
        assert_eq!(
            (fits(120.0, 0.25, 1.0, 0.0), fits(120.0, 1.0, 0.25, 0.0)),
            (Ok(false), Ok(false))
        );
        assert_eq!((fits(0.0, 1.0, 1.0, 2e-3), fits(0.0, 1.0, 1.0, 1e-4)), (Ok(true), Ok(false)));
        assert_eq!(fits(f64::INFINITY, 1.0, 1.0, 0.0), Ok(true));
        // Округление самой g — не повод уменьшать шаг, доля 10⁻⁹ — допустима.
        let model = Model { events: &Bound(0.0), mode: &(), ta: 0.0, tb: 1.0, scale: 1.0 };
        let near = |x| model.fits(0, &[1e3; 5], x, 1.0, 0.0);
        assert_eq!((near(1e3 + 5e-7), near(1e3 + 5e-6)), (Ok(true), Ok(false)));
        assert_eq!(near(f64::NAN), Err(Error::NotFinite));
    }

    /// Периоды подряд, у каждого — включение на 0,3 и выключение в конце; `cause` —
    /// чем вызвано переключение с данным номером.
    fn streak(periods: &[f64], tau: f64, cause: impl Fn(usize) -> Cause) -> Streak {
        let (mut s, mut t) = (Streak::new(), 1.0);
        for (k, p) in periods.iter().enumerate() {
            s.add(&cause(2 * k), t + 0.3 * p, tau);
            t += p;
            s.add(&cause(2 * k + 1), t, tau);
        }
        s
    }

    fn at(level: f64) -> Cause {
        Cause::Cross(Surface { id: 0, guard: 0, level, direction: Direction::Up })
    }

    #[test]
    fn m_f_016_chattering_is_recognized() {
        let one = |_| at(0.5);
        let slides = |p: &[f64], tau| streak(p, tau, one).slides;
        // Подход к скольжению: k-й период ∝ 1/(k − 1/2)
        let law: Vec<f64> = (0..12).map(|k| 0.1 / (f64::from(k) + 0.5)).collect();
        assert!(slides(&law[..6], f64::INFINITY) && !slides(&law[..5], f64::INFINITY));
        // Пауза перед началом и медленное укорочение — не скольжение
        assert!(!slides(&[9.0, 0.1, 0.099, 0.098, 0.097, 0.096, 0.095, 0.094], f64::INFINITY));
        assert!(!slides(&[0.1; 40], f64::INFINITY));
        // Чаще запаздывания цикл сам не переключается
        assert!(slides(&law, 0.02) && !slides(&law, 0.004));
        // Время почти стоит: 24 переключения за 10⁻⁶
        assert!(slides(&[4e-8; 12], 1.0) && !slides(&[4e-8; 11], 1.0));
        assert!(!slides(&[2e-7; 12], 1.0) && !slides(&[4e-8; 12], 1e-9));
        // Два порога по очереди, фронт посередине — серия начинается заново
        assert!(!streak(&law, 1.0, |k| at(k as f64 % 2.0)).slides);
        let front = |k| if k == 8 { Cause::Jump { until: 0.0 } } else { at(0.5) };
        assert!(!streak(&law[..7], 1.0, front).slides);
    }
}
