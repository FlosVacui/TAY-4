//! Вход поиска: сетка, критерии, время регулирования и горизонт.
//! М-G-001…М-G-005.

use tay4_core::Error;
use tay4_core::axis::nice_axis;
use tay4_core::grid::{Grid, GridNumber, LOCUS_LAST};
use tay4_core::ode::Options;

use crate::calc::CalcParams;
use crate::minimum::variant::Skip;
use crate::process::window::Pole;
use crate::scheme::BlockOrder;
use crate::value::NumberText;
use crate::variant::Variant;

/// Поля «от», «до», «шаг» одной буквы. Тексты хранятся как есть: сетка считается
/// по их точным десятичным дробям, а таблица печатает их без изменений (М-G-011).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Range {
    /// «От».
    pub from: NumberText,
    /// «До».
    pub to: NumberText,
    /// «Шаг».
    pub step: NumberText,
}

impl Range {
    /// Узлы по букве. М-G-001, М-G-002.
    pub(crate) fn grid(&self) -> Grid {
        let [from, to, step] = [&self.from, &self.to, &self.step].map(exact);
        Grid::by_step(&from, &to, &step, LOCUS_LAST)
    }
}

/// Точное число поля. Текст уже проверен; порядок ниже −5000 — это ноль и в f64.
fn exact(text: &NumberText) -> GridNumber {
    let value = || GridNumber::try_from(text.number().value());
    let parsed = text.text().parse().or_else(|_: Error| value());
    // Число поля всегда конечно, и до запасного нуля дело не доходит.
    parsed.unwrap_or_default()
}

/// Пределы работы и памяти: на один вариант и на кривые.
///
/// Они заданы числом шагов и байтов, а не временем и не долей общей памяти: иначе
/// ответ зависел бы от машины и числа потоков. Память всего перебора — не больше
/// `max_bytes` на поток.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Внутренних шагов. М-F-013. Вариант на 10⁷ шагов занимает поток обычно до 25 с, у
    /// высоких порядков — до минуты.
    pub max_steps: u64,
    /// Переключений N. М-F-016.
    pub max_switches: u32,
    /// Байтов истории запаздывания; столько же — скачкам кривой. М-F-010.
    pub max_bytes: usize,
    /// Кривых e(t) по ходу перебора. В сетке больше этого кривая есть у каждого k-го
    /// по обходу варианта, k — наименьшее подходящее. Кривые лучших вариантов есть
    /// всегда: [`crate::minimum::Search::best_curves`]. М-G-010.
    pub max_curves: u32,
}

/// Предел памяти скачков у кривой, которую просят отдельно: как в окне процесса.
pub(crate) const ONE_CURVE_BYTES: usize = 256 << 20;

/// Наибольшее число точек кривой: с ним и [`Limits::max_curves`] память всех кривых
/// ограничена — 80 МБ при пределах по умолчанию, обычно 16 МБ.
pub(crate) const MAX_CURVE_POINTS: usize = 10_000;

impl Default for Limits {
    /// 10⁷ шагов и 500 000 переключений, как в окне процесса; 32 МБ; 500 кривых.
    fn default() -> Self {
        let Options { max_steps, max_switches, .. } = Options::default();
        Self { max_steps, max_switches, max_bytes: 32 << 20, max_curves: 500 }
    }
}

/// Что искать.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// Вариант: схема, значения C и D. Значения A и B из него не берутся.
    pub variant: &'a Variant,
    /// Режим, порядок Паде и шаг счёта.
    pub params: &'a CalcParams,
    /// Порядок R и N из настройки: действует, если в варианте он не записан.
    pub order: BlockOrder,
    /// Диапазон A; если A в схеме нет — не читается.
    pub a: &'a Range,
    /// Диапазон B.
    pub b: &'a Range,
    /// Поле «tрег»: пусто или 0 — не задано.
    pub settling: &'a NumberText,
    /// Отдавать кривые e(t), не больше [`Limits::max_curves`]. На числа не влияет.
    /// М-G-010.
    pub curves: bool,
    /// Пределы.
    pub limits: Limits,
}

/// Почему перебор не начинается.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// MSG-006: в схеме нет букв A и B. FR-MIN-001.
    NoLetters,
    /// MSG-015: N включена, а tрег не задано: по корням его не найти. М-G-003.
    NoSettlingTime,
    /// Отрицательное tрег: его обязан отклонить ввод (М-V-007). М-G, раздел 3.
    NegativeSettlingTime,
}

impl Refusal {
    /// Номер сообщения; у отрицательного tрег сообщение даёт поле ввода.
    #[must_use]
    pub const fn message(self) -> Option<&'static str> {
        match self {
            Self::NoLetters => Some("MSG-006"),
            Self::NoSettlingTime => Some("MSG-015"),
            Self::NegativeSettlingTime => None,
        }
    }
}

/// Меньше этого — «не задано». М-G-003.
const UNSET: f64 = 1e-10;
/// Наибольшее время регулирования, с. М-G-003.
pub(crate) const LONGEST: f64 = 50.0;
/// Вычисленный ноль заменяется на это. М-G-004.
const SHORTEST: f64 = 0.1;
/// Правее этого вариант считается неустойчивым. М-G-004.
const UNSTABLE: f64 = -0.03;
/// Правее этого формула по корням не применяется. М-G-004.
const SLOW: f64 = -0.06;

/// Заданное tрег: `None` — не задано, больше 50 — 50. М-G-003.
pub(crate) fn given_time(field: &NumberText) -> Result<Option<f64>, Refusal> {
    let t = field.number().value();
    if t < 0.0 {
        return Err(Refusal::NegativeSettlingTime);
    }
    Ok((t >= UNSET).then(|| t.min(LONGEST)))
}

/// Время регулирования по корням, с. М-G-004.
///
/// `poles` — корни характеристического многочлена с кругами: ответ
/// [`crate::process::poles`]. Круги, которые касаются, образуют компоненту: в ней
/// столько корней, сколько кругов, но отдельный круг может быть пуст. Поэтому
/// нижняя граница наибольшей Re берётся по компонентам.
///
/// # Errors
/// [`Skip::NoRoots`] — корней нет или они нечисловые, [`Skip::Unstable`],
/// [`Skip::OnThreshold`].
pub fn settling_time(poles: &[Pole]) -> Result<f64, Skip> {
    let top = |f: &dyn Fn(&Pole) -> f64| {
        poles.iter().map(f).fold(f64::NEG_INFINITY, |a, x| if x > a || x.is_nan() { x } else { a })
    };
    let max_re = top(&|p| p.value.re);
    let upper = top(&|p| p.value.re + p.radius);
    let lower = lower_bound(poles);
    if !(max_re.is_finite() && upper.is_finite() && lower.is_finite()) {
        return Err(Skip::NoRoots);
    }
    if upper >= UNSTABLE {
        return Err(if lower > UNSTABLE { Skip::Unstable } else { Skip::OnThreshold });
    }
    if upper >= SLOW {
        return Ok(LONGEST);
    }
    // Одно деление и половина к чётному: 30/6,666666666666666 = 4,5 → 4
    let time = (30.0 / max_re.abs()).round_ties_even() / 10.0;
    Ok(if time == 0.0 { SHORTEST } else { time.min(LONGEST) })
}

/// L = max по компонентам кругов от их самого левого края. М-G-004.
fn lower_bound(poles: &[Pole]) -> f64 {
    let touch = |a: &Pole, b: &Pole| (a.value - b.value).abs() <= a.radius + b.radius;
    let mut rest: Vec<&Pole> = poles.iter().collect();
    let mut best = f64::NEG_INFINITY;
    while let Some(first) = rest.pop() {
        let mut component = vec![first];
        let mut next = 0;
        while let Some(&p) = component.get(next) {
            let (near, far): (Vec<&Pole>, _) = rest.into_iter().partition(|q| touch(p, q));
            component.extend(near);
            rest = far;
            next += 1;
        }
        let left = component.iter().map(|p| p.value.re - p.radius).fold(f64::INFINITY, f64::min);
        best = best.max(left);
    }
    best
}

/// Горизонт интегрирования T, с: пять клеток оси 1.1 на отрезке [0; tр]. Он кратен
/// 0,05, и ответ — ближайшее к точному кратному f64: 0,7, а не 5·0,14 =
/// 0,7000000000000001. М-G-005.
///
/// # Errors
/// Отказы [`nice_axis`]; при tр от 0 до 50 их не бывает.
pub fn horizon(settling: f64) -> Result<f64, Error> {
    // Делится целое число: частное округляется один раз
    nice_axis(0.0, settling).map(|axis| (20.0 * axis.top()).round() / 20.0)
}
