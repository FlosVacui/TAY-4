//! Запрос расчёта (ADR-0004, раздел 2). Запрос самодостаточен: в нём вся
//! система. Числа, которые ввёл человек, — текст: сетки считаются по точной
//! десятичной записи (О-16). Неизвестное поле — отказ.

use serde::{Deserialize, Serialize};

use crate::diagram::{Diagram, DiagramKind, Letter, Viewport};
use crate::number::{Lang, Unit};
use crate::problem::Position;
use crate::reply::{ProcessPath, Table};

/// Порядок блоков R и N.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum BlockOrder {
    /// Сначала R, затем N.
    R,
    /// Сначала N, затем R.
    N,
}

/// Точка размыкания.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum OpenAt {
    /// Точка h.
    H,
    /// Точка x.
    X,
}

/// Выбранное звено позиции.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ElementInput {
    /// Позиция.
    pub position: Position,
    /// Номер типа, как в файле варианта.
    #[serde(rename = "type")]
    pub kind: u32,
    /// Параметры текстом, по порядку типа.
    pub params: Vec<String>,
    /// Формула типа 21.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub formula: Option<String>,
}

/// Значения букв текстом; нет буквы — 0.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct Letters {
    /// A.
    #[serde(rename = "A", default, skip_serializing_if = "Option::is_none")]
    pub a: Option<String>,
    /// B.
    #[serde(rename = "B", default, skip_serializing_if = "Option::is_none")]
    pub b: Option<String>,
    /// C.
    #[serde(rename = "C", default, skip_serializing_if = "Option::is_none")]
    pub c: Option<String>,
    /// D.
    #[serde(rename = "D", default, skip_serializing_if = "Option::is_none")]
    pub d: Option<String>,
}

/// Система: девять выбранных звеньев, порядок, буквы, зерно.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SystemInput {
    /// Порядок R и N.
    pub order: BlockOrder,
    /// По одному звену на позицию.
    pub elements: Vec<ElementInput>,
    /// Буквы.
    pub letters: Letters,
    /// Зерно случайного воздействия.
    pub random_seed: u32,
}

/// Режим расчёта.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum CalcMode {
    /// Основной.
    Main,
    /// Методы CONTROL 1.1.
    Compat11,
}

/// «Параметры счёта» и пределы.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CalcParams {
    /// Режим.
    pub mode: CalcMode,
    /// Порядок дроби Паде.
    pub pade: u32,
    /// Шаг счёта S текстом.
    pub step: String,
    /// Число знаков в таблицах.
    pub digits: u32,
    /// Предел истории процесса, мегабайт (ADR-0003, раздел 5).
    pub history_mb: u32,
}

/// Диапазон с шагом.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StepGrid {
    /// От.
    pub from: String,
    /// До.
    pub to: String,
    /// Шаг.
    pub step: String,
}

/// Диапазон с числом узлов.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NodeGrid {
    /// От.
    pub from: String,
    /// До; пусто — удвоенный модуль значения буквы, у нуля — 1 (FR-ANL-008).
    pub to: String,
    /// Узлов.
    pub nodes: u32,
}

/// Чьи многочлены в «Таблице корней».
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum RootsOf {
    /// Замкнутой системы.
    Closed,
    /// Разомкнутой в точке h.
    OpenH,
    /// Разомкнутой в точке x.
    OpenX,
}

/// Вторая кривая процесса (FR-PRC-002).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Signal {
    /// Выход y.
    Y,
    /// Задание f.
    F,
    /// Возмущение g.
    G,
    /// Точка h.
    H,
    /// Точка u.
    U,
    /// Воздействие v.
    V,
    /// Точка x.
    X,
    /// Помеха z.
    Z,
}

/// Окно частот ЛАЧХ: четыре декады, правый край — 10, 100 или 1000 рад/с
/// (FR-FRQ-014).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Decades {
    /// Порядок левого края: −2 — это 0,01 рад/с.
    pub from: i32,
    /// Порядок правого края.
    pub to: i32,
}

/// По чему ищется область автоколебаний.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum RegionBy {
    /// Усиление линейной части, во сколько раз против схемы.
    K,
    /// Буква A.
    A,
    /// Буква B.
    B,
}

/// Полоса установления.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Band {
    /// ±5 %.
    Five,
    /// ±2 %.
    Two,
}

/// Установившееся значение закреплённой кривой (R-5.8-6). Модели у неё нет:
/// точный предел приходит вместе с точками, иначе показатели берут хвост и
/// помечаются `source: tail`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum SteadyRef {
    /// Точный предел Φ(0).
    Exact {
        /// y∞.
        value: f64,
    },
    /// Предела нет или он неизвестен: опора — хвост кривой.
    Tail,
}

/// Что считать.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Study {
    /// Порядок, устойчивость, метки NL и NG, ошибки сборки.
    Summary {},
    /// Передаточные функции (FR-SCH-026).
    TransferFunctions {
        /// Точка размыкания Wраз.
        open: OpenAt,
    },
    /// Корневой годограф по A.
    RootLocus {
        /// Диапазон A.
        a: StepGrid,
    },
    /// Таблица корней.
    RootTable {
        /// Чьи многочлены.
        of: RootsOf,
    },
    /// Критерий Рауса на сетке A×B.
    RouthGrid {
        /// Диапазон A; нет — A не задана. Без букв таблица — одна клетка.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        a: Option<StepGrid>,
        /// Диапазон B; нет — B не задана.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        b: Option<StepGrid>,
    },
    /// Определители Гурвица.
    Hurwitz {},
    /// Критерий Найквиста.
    Nyquist {
        /// Точка размыкания.
        open: OpenAt,
        /// Отметки ω; нет — без отметок.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        marks: Option<StepGrid>,
        /// Добавить кривую Попова.
        popov: bool,
    },
    /// ЛАЧХ и ЛФЧХ.
    Bode {
        /// Точка размыкания.
        open: OpenAt,
        /// Частоты; нет — подбирает ядро.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        decades: Option<Decades>,
    },
    /// АЧХ замкнутой системы.
    Magnitude {
        /// Логарифмическая ось ω.
        log: bool,
    },
    /// Таблица частот.
    FreqTable {
        /// Точка размыкания.
        open: OpenAt,
    },
    /// Процесс регулирования.
    Process {
        /// Левая граница окна; нет — подбирает ядро.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        from: Option<String>,
        /// Правая граница окна.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        to: Option<String>,
        /// Вторая кривая.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        second: Option<Signal>,
        /// Полоса установления для показателей.
        band: Band,
        /// Продолжить пройденный путь.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        resume: Option<ProcessPath>,
    },
    /// Поиск минимума.
    Minimum {
        /// Диапазон A.
        a: StepGrid,
        /// Диапазон B.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        b: Option<StepGrid>,
        /// Заданное время регулирования; пусто или 0 — не задано.
        settling: String,
        /// Номер варианта, чью кривую показать вместе с лучшими. На итог не влияет.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        show: Option<u32>,
    },
    /// Нули и полюсы.
    PoleZero {
        /// Точка размыкания: та же, что у Найквиста (FR-ANL-002).
        open: OpenAt,
    },
    /// Корневой годограф по K.
    RootLocusK {
        /// Точка размыкания: та же, что у Найквиста.
        open: OpenAt,
    },
    /// Диаграмма Николса.
    Nichols {
        /// Точка размыкания.
        open: OpenAt,
    },
    /// Описывающая функция.
    DescribingFunction {},
    /// Гармоническая линеаризация.
    Harmonic {
        /// Правая граница окна процесса для сравнения; нет — 50 с.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        to: Option<String>,
    },
    /// Область автоколебаний по усилению или букве (FR-ANL-006).
    CycleRegion {
        /// Что меняется.
        by: RegionBy,
        /// Начало отрезка.
        from: String,
        /// Конец.
        to: String,
    },
    /// Фазовый портрет.
    PhasePortrait {},
    /// D-разбиение по A и B.
    DPartition2 {
        /// Диапазон A.
        a: NodeGrid,
        /// Диапазон B.
        b: NodeGrid,
    },
    /// D-разбиение по одной букве.
    DPartition1 {
        /// Буква.
        letter: Letter,
        /// Диапазон.
        range: NodeGrid,
    },
    /// ЛАЧХ и ЛФЧХ замкнутой системы.
    ClosedBode {},
    /// Функции чувствительности.
    Sensitivity {
        /// Точка размыкания.
        open: OpenAt,
    },
    /// Весовая функция и переходная характеристика.
    Weight {},
    /// Переходная характеристика по корням.
    StepByRoots {},
    /// Показатели готовой кривой без модели (FR-QLT-001). Точки — в столбцах
    /// 0 (x) и 1 (y).
    CurveIndicators {
        /// Какой диаграмме принадлежит.
        diagram: DiagramKind,
        /// Полоса.
        band: Band,
        /// Опора: y∞, с которым кривая посчитана.
        steady: SteadyRef,
    },
    /// Рисунок в файл.
    Figure(Box<FigureRequest>),
    /// Кривые в CSV (FR-OUT-020).
    CurvesCsv {
        /// Диаграммы: текущая и закреплённые.
        diagrams: Vec<Diagram>,
        /// Десятичный знак и разделитель.
        decimal: DecimalSign,
    },
    /// Таблица текстом `Control.tab`.
    TableText {
        /// Таблица.
        table: Box<Table>,
        /// Язык заголовков.
        lang: Lang,
    },
}

/// Десятичный знак CSV: при запятой разделитель «;», при точке — «,».
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum DecimalSign {
    /// Запятая.
    Comma,
    /// Точка.
    Dot,
}

/// Формат файла рисунка.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum FigureFormat {
    /// SVG.
    Svg,
    /// PDF.
    Pdf,
    /// PNG.
    Png,
}

/// Рисунок: модель, область, размер и готовые подписи (ADR-0004, раздел 6).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FigureRequest {
    /// Текущая диаграмма.
    pub diagram: Diagram,
    /// Закреплённые.
    pub held: Vec<Diagram>,
    /// Видимая область.
    pub view: Viewport,
    /// Ширина, мм.
    pub width_mm: f64,
    /// Высота, мм.
    pub height_mm: f64,
    /// Форматы: по файлу на каждый, в порядке списка.
    pub formats: Vec<FigureFormat>,
    /// Язык чисел.
    pub lang: Lang,
    /// Подписи: ядро слов не знает.
    pub labels: Vec<FigureLabel>,
}

/// Подпись для рисунка: ключ — что подписывается, текст — разметкой `ω_{с}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FigureLabel {
    /// Ось, единица или кривая: `x`, `y0`, `curve:openL`.
    pub key: String,
    /// Готовый текст.
    pub text: String,
    /// Единица оси.
    pub unit: Unit,
}

/// Запрос расчёта.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JobRequest {
    /// Система.
    pub system: SystemInput,
    /// Параметры счёта.
    pub calc: CalcParams,
    /// Что считать.
    pub study: Study,
    /// Черновик: ползунок ещё движется. Кривая N с порогами или полиномом не
    /// проверяется вторым расчётом, и её показатели не публикуются (М-F-016).
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(optional, as = "Option<bool>"))]
    pub draft: bool,
}

/// Очередь задачи (ADR-0003, раздел 3, п. 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Lane {
    /// Быстрая: до трёх задач сразу.
    Fast,
    /// Долгая: одна задача.
    Long,
}
