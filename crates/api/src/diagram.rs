//! Модель диаграммы: что нарисовать, без цветов, слов и пикселей (ADR-0004,
//! раздел 4). Когда появится `tay4-figure` (ADR-0002), типы переедут туда:
//! они общие для всех программ ТАУ-3.

use serde::{Deserialize, Serialize};

use crate::number::{Unit, Value};

/// Номер столбца в `Envelope.columns`.
pub type Col = u32;

/// Буква вместо числа.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Letter {
    /// A.
    A,
    /// B.
    B,
    /// C: только воздействия.
    C,
    /// D: только воздействия.
    D,
}

/// Вид диаграммы.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum DiagramKind {
    /// Корневой годограф по A.
    RootLocus,
    /// Критерий Найквиста.
    Nyquist,
    /// ЛАЧХ и ЛФЧХ разомкнутой системы.
    Bode,
    /// АЧХ замкнутой системы.
    Magnitude,
    /// Процесс регулирования.
    Process,
    /// Кривые ошибки поиска минимума.
    MinimumError,
    /// Нули и полюсы.
    PoleZero,
    /// Корневой годограф по K.
    RootLocusK,
    /// Диаграмма Николса.
    Nichols,
    /// Описывающая функция N(a).
    DescribingFunction,
    /// Гармоническая линеаризация: W(jω) и −1/N(a).
    Harmonic,
    /// Фазовый портрет.
    PhasePortrait,
    /// D-разбиение по A и B.
    DPartition2,
    /// D-разбиение по одной букве.
    DPartition1,
    /// ЛАЧХ и ЛФЧХ замкнутой системы.
    ClosedBode,
    /// Функции чувствительности.
    Sensitivity,
    /// Весовая функция и переходная характеристика.
    Weight,
    /// Переходная характеристика по корням.
    StepByRoots,
}

/// Величина. Обозначение и название — в словаре.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Quantity {
    /// Частота ω.
    Omega,
    /// Действительная часть.
    Re,
    /// Мнимая часть.
    Im,
    /// Модуль |W|.
    Modulus,
    /// Модуль в децибелах, L.
    Decibel,
    /// Фаза φ.
    Phase,
    /// Время t.
    Time,
    /// Сигнал схемы: какой именно, говорит роль и номер кривой.
    Signal,
    /// Производная сигнала.
    Derivative,
    /// Ошибка e.
    Error,
    /// Амплитуда a на входе нелинейности.
    Amplitude,
    /// Буква A.
    LetterA,
    /// Буква B.
    LetterB,
    /// Коэффициент усиления K.
    Gain,
    /// Номер.
    Number,
    /// Номер критерия поиска минимума.
    Criterion,
    /// Номер варианта по обходу сетки.
    Variant,
    /// Число правых корней.
    RightRoots,
    /// Коэффициент многочлена.
    Coefficient,
    /// Степень p.
    Power,
    /// Погрешность корня: точный корень не дальше неё (М-C-017).
    RootError,
    /// Кратность корня.
    Multiplicity,
    /// Определитель Гурвица Δₖ.
    Determinant,
    /// Степень устойчивости η.
    StabilityDegree,
    /// Интеграл ошибки I₁.
    Integral1,
    /// Интеграл ошибки I₂.
    Integral2,
    /// Время регулирования.
    SettlingTime,
    /// Наибольшее значение процесса.
    Maximum,
    /// Коэффициент гармонической линеаризации N.
    HarmonicGain,
    /// Каким расчётом получена область.
    Method,
    /// Начало участка области.
    ZoneFrom,
    /// Конец участка.
    ZoneTo,
    /// Что на участке.
    ZoneState,
}

/// Масштаб оси.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Scale {
    /// Линейный.
    Linear,
    /// Десятичный логарифм. В столбцах и области — сами значения, не их lg.
    Log10,
}

/// Правило делений оси.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum TickRule {
    /// Ряд 1–2–5 (М-H-002).
    Nice125,
    /// Целые степени десяти, внутри декады — 2 и 5, если помещаются.
    Decades,
    /// Кратные 90°, при тесноте — 180°, при просторе — 45°.
    Phase,
}

/// Ось.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Axis {
    /// Что отложено.
    pub quantity: Quantity,
    /// В чём.
    pub unit: Unit,
    /// Масштаб.
    pub scale: Scale,
    /// Деления.
    pub ticks: TickRule,
}

/// Отрезок оси.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Range {
    /// Левый или нижний край.
    pub from: f64,
    /// Правый или верхний край, больше левого.
    pub to: f64,
}

/// Видимая область: ось x и столько осей y, сколько у диаграммы.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Viewport {
    /// По x.
    pub x: Range,
    /// По каждой оси y.
    pub y: Vec<Range>,
}

/// Роль кривой: вместе с номером задаёт стиль.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum CurveRole {
    /// Главная.
    Main,
    /// Вторая на той же диаграмме.
    Second,
    /// Ветвь годографа.
    Branch,
    /// Асимптота или вспомогательная линия.
    Asymptote,
}

/// Соединять ли точки.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Join {
    /// Ломаной.
    Line,
    /// Только точки.
    None,
}

/// Почему участок особый.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum PointCode {
    /// Переполнение.
    Overflow,
    /// Полюс на этой частоте.
    Pole,
    /// Нулевой модуль: логарифма и фазы нет.
    ZeroModulus,
    /// Система при этом значении не собирается.
    NotAssembled,
    /// Корни не сошлись.
    NoConvergence,
    /// Фазе нельзя верить: модуль в пределах погрешности.
    PhaseUnreliable,
    /// Модулю нельзя верить.
    ModulusUnreliable,
    /// Корней нет: D — константа.
    NoRoots,
    /// Значение не определено: числитель или знаменатель меньше ошибки счёта.
    Undetermined,
    /// Этого числа ещё нет: его расчёт не подключён.
    Unavailable,
    /// Разрыв между частями одной кривой: это не точка.
    Gap,
}

/// Особый участок кривой, номера точек включительно.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PointRun {
    /// Первая точка.
    pub from: u32,
    /// Последняя точка.
    pub to: u32,
    /// Причина.
    pub code: PointCode,
    /// `true` — значений нет (в столбце NaN), `false` — есть, но сомнительны.
    pub empty: bool,
}

/// Какая из двух точек скачка — узел сетки выдачи.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum JumpNode {
    /// Левый предел.
    Left,
    /// Правый предел.
    Right,
    /// Ни одна: скачок между узлами.
    None,
}

/// Скачок: точки `at` и `at + 1` с одной абсциссой.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Jump {
    /// Номер точки с левым пределом.
    pub at: u32,
    /// Узел сетки.
    pub node: JumpNode,
}

/// При каком значении буквы построено.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Subject {
    /// Буква.
    pub letter: Letter,
    /// Значение точным текстом с точкой.
    pub text: String,
}

/// Параметр вдоль кривой: ω на Найквисте, A на годографе.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Param {
    /// Величина.
    pub quantity: Quantity,
    /// Столбец.
    pub col: Col,
}

/// Кривая. NaN в столбцах бывает только внутри участка с `empty: true`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Curve {
    /// Постоянное имя внутри вида: `y`, `openL`, `variant-3-0`.
    pub id: String,
    /// Роль.
    pub role: CurveRole,
    /// Номер оси y: 0 или 1.
    pub axis: u32,
    /// Столбец x.
    pub x: Col,
    /// Столбец y.
    pub y: Col,
    /// Параметр вдоль кривой.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub param: Option<Param>,
    /// Соединение.
    pub join: Join,
    /// Особые участки по возрастанию, без наложения.
    pub runs: Vec<PointRun>,
    /// Скачки по возрастанию.
    pub jumps: Vec<Jump>,
    /// При каких A, B построена.
    pub subject: Vec<Subject>,
}

/// Что отмечено точкой.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum MarkKind {
    /// Корень характеристического многочлена.
    Root,
    /// Нуль.
    Zero,
    /// Полюс.
    Pole,
    /// Заданная частота ω.
    Frequency,
    /// Частота среза.
    GainCrossover,
    /// Частота перехода фазы.
    PhaseCrossover,
    /// Резонанс.
    Resonance,
    /// Граница полосы пропускания.
    Bandwidth,
    /// Первый максимум процесса.
    Peak,
    /// Вход в полосу: конец времени регулирования.
    Settling,
    /// Переход через мнимую ось.
    Critical,
    /// Устойчивое автоколебание.
    StableCycle,
    /// Неустойчивое автоколебание.
    UnstableCycle,
    /// Автоколебание, устойчивость которого не определена.
    DoubtfulCycle,
    /// Текущие значения A, B.
    Current,
    /// Начало траектории.
    Start,
}

/// Отметка.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Mark {
    /// Что это.
    pub kind: MarkKind,
    /// Абсцисса.
    pub x: f64,
    /// Ордината.
    pub y: f64,
    /// Номер оси y.
    pub axis: u32,
    /// Имя кривой, если отметка на ней.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub curve: Option<String>,
    /// Величина и её обозначение для подписи.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub value: Option<MarkValue>,
    /// При каких A, B.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<Vec<Subject>>"))]
    pub subject: Vec<Subject>,
}

/// Число у отметки.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MarkValue {
    /// Величина.
    pub quantity: Quantity,
    /// Значение.
    pub value: Value,
}

/// Опорная линия. Координаты — в единицах осей.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Guide {
    /// Точка −1.
    CriticalPoint,
    /// Критическая точка диаграммы Николса: (фаза; 0 дБ).
    CriticalLevel {
        /// Фаза −180° + 360°k.
        phase: f64,
    },
    /// Единичная окружность.
    UnitCircle,
    /// Горизонталь: 0 дБ, −180°, установившееся значение.
    Level {
        /// Номер оси y.
        axis: u32,
        /// Ордината.
        y: f64,
    },
    /// Полоса ±5 % вокруг установившегося значения.
    Band {
        /// Номер оси y.
        axis: u32,
        /// Низ.
        from: f64,
        /// Верх.
        to: f64,
    },
    /// Вертикаль: мнимая ось, время регулирования.
    Vertical {
        /// Абсцисса.
        x: f64,
    },
    /// Дуга запаса по фазе от −180° до точки среза, градусы.
    MarginArc {
        /// Фаза на частоте среза.
        phase: f64,
    },
}

/// Соотношение осей.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Frame {
    /// Оси независимы.
    Plain,
    /// Равный масштаб: Найквист, корни.
    Equal,
}

/// Правило зума (М-H-011, М-H-012).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Zoom {
    /// Без ограничений.
    Free,
    /// Время: x от 0 до 50 (процесс).
    Process,
    /// Обе оси от 0 до 50 (АЧХ).
    NonNegative,
    /// Только по вертикали: окно частот задаёт настройка (ЛАЧХ и ЛФЧХ).
    Levels,
    /// Запрещён.
    None,
}

/// Диаграмма.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Diagram {
    /// Вид.
    pub kind: DiagramKind,
    /// Соотношение осей.
    pub frame: Frame,
    /// Ось x.
    pub x: Axis,
    /// Одна или две оси y: у ЛАЧХ L слева, φ справа.
    pub y: Vec<Axis>,
    /// Кривые.
    pub curves: Vec<Curve>,
    /// Отметки.
    pub marks: Vec<Mark>,
    /// Опорные линии.
    pub guides: Vec<Guide>,
    /// Исходная область: её подобрало ядро.
    pub home: Viewport,
    /// Правило зума.
    pub zoom: Zoom,
}
