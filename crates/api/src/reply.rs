//! Ответ расчёта: диаграммы, таблицы, показатели, формулы (ADR-0004,
//! разделы 3 и 5).

use serde::{Deserialize, Serialize};

use crate::diagram::{
    Col, Curve, Diagram, DiagramKind, Jump, PointRun, Quantity, Subject, Viewport,
};
use crate::formula::MathNode;
use crate::number::{NumberFormat, Unit, Value};
use crate::problem::Problem;

/// Пройденный путь процесса: по нему «Продолжить» восстанавливает расчёт
/// (ADR-0003, раздел 5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProcessPath {
    /// Левая граница исходного окна точным текстом.
    pub from: String,
    /// Правая граница.
    pub to: String,
    /// Сколько раз окно сдвигалось.
    pub shifts: u32,
    /// Сколько узлов выдачи пройдено.
    pub nodes: u32,
}

/// Устойчивость замкнутой системы.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum StabilityState {
    /// Все корни слева.
    Stable,
    /// Корни на мнимой оси, правых нет.
    Border,
    /// Есть правые корни.
    Unstable,
    /// Не определена: система не собрана.
    Unknown,
}

/// Сводка по системе: строка состояния и значки схемы.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Summary {
    /// Порядок характеристического многочлена; 0 — система не собрана.
    pub order: u32,
    /// Порядок дроби Паде, который вошёл в порядок системы; нет — запаздывания
    /// нет.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub pade: Option<u32>,
    /// Устойчивость.
    pub state: StabilityState,
    /// Правых корней.
    pub right: u32,
    /// Метка NL: нелинейность включена.
    pub nonlinear: bool,
    /// Метка NG: есть отрицательный параметр.
    pub negative: bool,
    /// Позиции с запаздыванием.
    pub delayed: Vec<crate::problem::Position>,
    /// Ошибки сборки: у каждой `at.position` — место на схеме.
    pub problems: Vec<Problem>,
}

/// Что за формула.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum FormulaId {
    /// W(p).
    LinkW,
    /// R(p).
    LinkR,
    /// H(p).
    LinkH,
    /// G(p).
    LinkG,
    /// Разомкнутая система.
    Open,
    /// Замкнутая система Φ(p).
    Closed,
    /// Характеристический многочлен D(p).
    Characteristic,
    /// Переходная характеристика h(t) по корням.
    StepResponse,
}

/// Формула с именем.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NamedFormula {
    /// Имя.
    pub id: FormulaId,
    /// Дерево.
    pub node: MathNode,
}

/// Показатель качества.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum IndicatorId {
    /// Частота среза ωс.
    GainCrossover,
    /// Фаза на частоте среза.
    PhaseAtCrossover,
    /// Запас по фазе γ.
    PhaseMargin,
    /// Частота перехода фазы ω180.
    PhaseCrossover,
    /// Запас по модулю Gm.
    GainMargin,
    /// Модуль Φ в нуле.
    ZeroGain,
    /// Наибольший модуль замкнутой системы.
    PeakModulus,
    /// Он же, дБ.
    PeakLevel,
    /// Показатель колебательности M.
    ResonancePeak,
    /// Резонансная частота.
    ResonanceFrequency,
    /// Полоса пропускания.
    Bandwidth,
    /// Установившееся значение.
    SteadyState,
    /// Наибольшее значение.
    Maximum,
    /// Перерегулирование σ.
    Overshoot,
    /// Время первого максимума.
    PeakTime,
    /// Время нарастания.
    RiseTime,
    /// Время регулирования.
    SettlingTime,
    /// Число колебаний до входа в полосу.
    Oscillations,
    /// Статическая ошибка ε.
    SteadyError,
    /// Интеграл ошибки I₁.
    Integral1,
    /// Интеграл ошибки I₂.
    Integral2,
    /// Степень устойчивости η.
    StabilityDegree,
    /// Степень колебательности μ.
    OscillationIndex,
    /// Степень затухания ψ.
    Damping,
    /// Число корней замкнутой системы справа от мнимой оси.
    RightRoots,
    /// Критическое значение буквы A.
    CriticalA,
    /// Критический множитель усиления Kкр: годограф по K.
    CriticalGain,
    /// Критическая частота.
    CriticalFrequency,
    /// Амплитуда автоколебаний.
    CycleAmplitude,
    /// Частота автоколебаний.
    CycleFrequency,
    /// Середина размаха автоколебаний, если она не ноль.
    CycleMean,
    /// Ms — наибольший модуль функции чувствительности S.
    SensitivityPeak,
    /// Частота Ms.
    SensitivityFrequency,
    /// Ms, дБ.
    SensitivityLevel,
    /// Mt — наибольший модуль функции T.
    ComplementaryPeak,
    /// Mt, дБ.
    ComplementaryLevel,
    /// Частота Mt.
    ComplementaryFrequency,
    /// Нижняя оценка запаса по модулю по Ms.
    GainMarginBound,
    /// Нижняя оценка запаса по фазе по Ms.
    PhaseMarginBound,
    /// Переходная функция в конце окна.
    StepEnd,
    /// Площадь под весовой функцией.
    WeightArea,
    /// Наибольшее |w|.
    WeightPeak,
    /// Когда |w| наибольший.
    WeightPeakTime,
    /// Масштаб начальных состояний портрета u.
    PortraitScale,
    /// Амплитуда на входе нелинейности: решение гармонического баланса.
    CycleInput,
    /// Доля высших гармоник на входе нелинейности: мера точности метода.
    CycleDistortion,
    /// Наибольшее Re N(a).
    GainPeak,
    /// При какой амплитуде.
    GainPeakAmplitude,
    /// h(0) по формуле: должно быть 0.
    StepAtZero,
    /// Наибольшая разница формулы с численной кривой.
    StepDeviation,
    /// Когда она.
    StepDeviationTime,
}

/// Откуда взято значение: опора y∞, источник интегралов.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum IndicatorSource {
    /// Точный предел Φ(0).
    ExactLimit,
    /// Хвост кривой.
    Tail,
    /// Интеграл по состояниям процесса.
    States,
    /// Прямоугольники по точкам, как в 1.1.
    Archive,
}

/// Куда поставить курсор по щелчку на показателе.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlotPlace {
    /// Диаграмма.
    pub diagram: DiagramKind,
    /// Абсцисса.
    pub x: f64,
    /// Ордината.
    pub y: f64,
}

/// Показатель. Либо `value`, либо `reason`: молчаливого «нет» не бывает
/// (NFR-ACC-004).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Indicator {
    /// Какой.
    pub id: IndicatorId,
    /// Значение.
    pub value: Option<Value>,
    /// Почему его нет.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reason: Option<Problem>,
    /// Место на диаграмме.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub at: Option<PlotPlace>,
    /// Опора или источник.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub source: Option<IndicatorSource>,
}

/// Показатели одной кривой или системы.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IndicatorGroup {
    /// При каких A, B.
    pub subject: Vec<Subject>,
    /// Гармоническая линеаризация: что за строка.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub cycle: Option<CycleKind>,
    /// Показатели, порядок — как на экране.
    pub items: Vec<Indicator>,
}

/// Показатели во всех узлах годографа, столбцами. Узел выбранной точки — тот, у
/// которого значение параметра равно её параметру.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NodeIndicators {
    /// Параметр: буква A или усиление K.
    pub quantity: Quantity,
    /// Столбец значений параметра, по узлам.
    pub at: Col,
    /// Показатели, порядок — как на экране.
    pub items: Vec<NodeColumn>,
}

/// Один показатель во всех узлах.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NodeColumn {
    /// Какой.
    pub id: IndicatorId,
    /// Единица и число знаков: само число — в столбце. Пусто (NaN) — причина в `notes`.
    pub unit: Unit,
    /// Как писать число.
    pub format: NumberFormat,
    /// Столбец значений.
    pub col: Col,
    /// Участки с причиной или пометкой, по возрастанию. У пустого числа причина есть
    /// всегда (NFR-ACC-004).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<NodeNote>>"))]
    pub notes: Vec<NodeNote>,
}

/// Почему в узлах `from`…`to` числа нет или что о нём надо сказать.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NodeNote {
    /// Первый узел участка.
    pub from: u32,
    /// Последний, включительно.
    pub to: u32,
    /// Причина.
    pub reason: Problem,
}

/// Строка панели гармонической линеаризации. FR-ANL-006.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum CycleKind {
    /// Устойчивое автоколебание.
    Stable,
    /// Неустойчивое.
    Unstable,
    /// Устойчивость не определена: причина — у амплитуды.
    Undetermined,
    /// Решений нет: вывод метода.
    Method,
    /// Процесс той же схемы, для сравнения.
    Process,
}

/// Вид таблицы.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum TableKind {
    /// Таблица корней: знаменатель.
    Roots,
    /// Таблица корней: числитель.
    Zeros,
    /// Таблица Рауса A×B.
    Routh,
    /// Определители Гурвица.
    Hurwitz,
    /// Таблица частот.
    Frequencies,
    /// Результаты поиска минимума.
    Minimum,
    /// Область автоколебаний по усилению или букве.
    CycleRegion,
}

/// Столбец таблицы.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ColumnSpec {
    /// Величина столбца.
    pub quantity: Quantity,
    /// Единица.
    pub unit: Unit,
    /// Значение в заголовке: у Рауса по двум буквам столбцы — значения A, а
    /// строки — значения B (FR-RTH-002).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub value: Option<Value>,
    /// Та же буква точным текстом: «Принять» у клетки берёт её отсюда и из
    /// строки.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<Subject>>"))]
    pub subject: Vec<Subject>,
}

/// Близость корней к мнимой оси (М-D-009): звёздочка клетки Рауса.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum NearAxis {
    /// Есть корни точно на оси: звёздочка.
    Exact,
    /// Корень в полосе шума ввода: звёздочка.
    Noise,
    /// Все корни вне полосы.
    Away,
    /// Не определена: корней нет или их точности не хватило.
    Unresolved,
}

/// Клетка без числа.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum CellCode {
    /// Правых корней нет, но корни на оси или рядом: « 0*» (FR-RTH-003).
    Border,
    /// Петля вырождена, корней не посчитать: «В» (FR-RTH-004).
    Degenerate,
    /// Устойчива.
    Stable,
    /// Неустойчива.
    Unstable,
    /// Лучший вариант по критерию.
    Best,
    /// «?»: точность корня снижена (FR-ROO-014).
    Doubtful,
    /// Область по классической формуле, без полосы реле.
    ByFormula,
    /// Область по закону N процесса, с полосой реле δ.
    ByLaw,
    /// Автоколебания есть: проверено в точках.
    CyclePresent,
    /// Есть только неустойчивое решение: проверено в точках.
    CycleUnstable,
    /// Нет: доказано на всём участке.
    CycleAbsent,
    /// Нет: на части участка проверено только в точках.
    CycleAbsentPartly,
    /// Нет в проверенных точках.
    CycleAbsentAtNodes,
    /// Граница области.
    CycleBorder,
    /// Не определено: границу уточнить не удалось.
    CycleUnknown,
    /// Метод ответа не даёт: причина — в клетке.
    CycleUndetermined,
}

/// Клетка таблицы.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "t", rename_all = "camelCase", deny_unknown_fields)]
pub enum Cell {
    /// Число.
    Value {
        /// Значение.
        value: Value,
        /// Пометка к числу.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        code: Option<CellCode>,
        /// Клетка Рауса: близость корней к мнимой оси.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        near: Option<NearAxis>,
    },
    /// Знак вместо числа.
    Code {
        /// Какой.
        code: CellCode,
        /// Почему: у «В» — причина вырождения.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        reason: Option<Problem>,
    },
    /// Значения нет, и вот почему.
    Empty {
        /// Причина.
        reason: Problem,
    },
    /// Клетке здесь нечего показывать: Im вещественного корня, корень у
    /// свободного члена.
    Blank {},
}

/// Строка таблицы.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Row {
    /// Клетки: столько же, сколько столбцов.
    pub cells: Vec<Cell>,
    /// При каких A, B: «Принять» берёт значения отсюда.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<Subject>>"))]
    pub subject: Vec<Subject>,
}

/// Таблица.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Table {
    /// Вид.
    pub kind: TableKind,
    /// Столбцы.
    pub columns: Vec<ColumnSpec>,
    /// Строки.
    pub rows: Vec<Row>,
    /// Что стоит над таблицей: при каких A, B и диапазонах построена.
    pub preamble: Vec<Subject>,
}

/// Результат расчёта.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudyResult {
    /// Сводка: только у `summary`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub summary: Option<Summary>,
    /// Диаграммы.
    pub diagrams: Vec<Diagram>,
    /// Таблицы.
    pub tables: Vec<Table>,
    /// Показатели.
    pub indicators: Vec<IndicatorGroup>,
    /// Показатели во всех узлах годографа: у выбранной точки показывают их.
    /// FR-ROO-009.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub nodes: Option<NodeIndicators>,
    /// Замечания: «запаздывание заменено дробью Паде».
    pub notes: Vec<Problem>,
    /// Формулы.
    pub formulas: Vec<NamedFormula>,
    /// При каких A и B посчитано. У кривых и таблиц — своё, рядом с ними.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<Subject>>"))]
    pub subject: Vec<Subject>,
    /// `false` — прервано, показана готовая часть.
    pub complete: bool,
    /// Путь процесса для «Продолжить».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub path: Option<ProcessPath>,
}

/// Новые точки кривой. Столбцы — в обёртке куска.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChunkPoints {
    /// Имя кривой.
    pub curve: String,
    /// Номер первой новой точки.
    pub from: u32,
    /// Столбец x.
    pub x: Col,
    /// Столбец y.
    pub y: Col,
    /// Столбец параметра.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub param: Option<Col>,
    /// Особые участки, номера — от начала кривой.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<PointRun>>"))]
    pub runs: Vec<PointRun>,
    /// Скачки, номера — от начала кривой.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<Jump>>"))]
    pub jumps: Vec<Jump>,
}

/// Новые строки таблицы.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChunkRows {
    /// Таблица.
    pub table: TableKind,
    /// Номер первой новой строки.
    pub from: u32,
    /// Строки.
    pub rows: Vec<Row>,
}

/// Кусок долгого счёта: только прибавка к `begin`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Chunk {
    /// Новые кривые: варианты минимума. Столбцы новой кривой — в обёртке.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<Curve>>"))]
    pub curves: Vec<Curve>,
    /// Новые точки.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<ChunkPoints>>"))]
    pub points: Vec<ChunkPoints>,
    /// Новые строки.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<ChunkRows>>"))]
    pub rows: Vec<ChunkRows>,
    /// Исходная область выросла.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub home: Option<Viewport>,
}
