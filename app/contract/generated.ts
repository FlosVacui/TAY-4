// Создано из crates/api (cargo test -p tay4-api --features ts --test contract).
// Руками не правится: см. docs/architecture/dev-setup.md.
/* eslint-disable */

/**
 * Подстановка в текст сообщения.
 */
export type ArgValue = number | string;

/**
 * Ось.
 */
export type Axis = { 
/**
 * Что отложено.
 */
quantity: Quantity, 
/**
 * В чём.
 */
unit: Unit, 
/**
 * Масштаб.
 */
scale: Scale, 
/**
 * Деления.
 */
ticks: TickRule, };

/**
 * Полоса установления.
 */
export type Band = "five" | "two";

/**
 * Порядок блоков R и N.
 */
export type BlockOrder = "R" | "N";

/**
 * Режим расчёта.
 */
export type CalcMode = "main" | "compat11";

/**
 * «Параметры счёта» и пределы.
 */
export type CalcParams = { 
/**
 * Режим.
 */
mode: CalcMode, 
/**
 * Порядок дроби Паде.
 */
pade: number, 
/**
 * Шаг счёта S текстом.
 */
step: string, 
/**
 * Число знаков в таблицах.
 */
digits: number, 
/**
 * Предел истории процесса, мегабайт (ADR-0003, раздел 5).
 */
historyMb: number, };

/**
 * Клетка таблицы.
 */
export type Cell = { "t": "value", 
/**
 * Значение.
 */
value: Value, 
/**
 * Пометка к числу.
 */
code?: CellCode, 
/**
 * Клетка Рауса: близость корней к мнимой оси.
 */
near?: NearAxis, } | { "t": "code", 
/**
 * Какой.
 */
code: CellCode, 
/**
 * Почему: у «В» — причина вырождения.
 */
reason?: Problem, } | { "t": "empty", 
/**
 * Причина.
 */
reason: Problem, } | { "t": "blank", };

/**
 * Клетка без числа.
 */
export type CellCode = "border" | "degenerate" | "stable" | "unstable" | "best" | "doubtful" | "byFormula" | "byLaw" | "cyclePresent" | "cycleUnstable" | "cycleAbsent" | "cycleAbsentPartly" | "cycleAbsentAtNodes" | "cycleBorder" | "cycleUnknown" | "cycleUndetermined";

/**
 * Кусок долгого счёта: только прибавка к `begin`.
 */
export type Chunk = { 
/**
 * Новые кривые: варианты минимума. Столбцы новой кривой — в обёртке.
 */
curves?: Array<Curve>, 
/**
 * Новые точки.
 */
points?: Array<ChunkPoints>, 
/**
 * Новые строки.
 */
rows?: Array<ChunkRows>, 
/**
 * Исходная область выросла.
 */
home?: Viewport, };

/**
 * Новые точки кривой. Столбцы — в обёртке куска.
 */
export type ChunkPoints = { 
/**
 * Имя кривой.
 */
curve: string, 
/**
 * Номер первой новой точки.
 */
from: number, 
/**
 * Столбец x.
 */
x: number, 
/**
 * Столбец y.
 */
y: number, 
/**
 * Столбец параметра.
 */
param?: number, 
/**
 * Особые участки, номера — от начала кривой.
 */
runs?: Array<PointRun>, 
/**
 * Скачки, номера — от начала кривой.
 */
jumps?: Array<Jump>, };

/**
 * Новые строки таблицы.
 */
export type ChunkRows = { 
/**
 * Таблица.
 */
table: TableKind, 
/**
 * Номер первой новой строки.
 */
from: number, 
/**
 * Строки.
 */
rows: Array<Row>, };

/**
 * Столбец таблицы.
 */
export type ColumnSpec = { 
/**
 * Величина столбца.
 */
quantity: Quantity, 
/**
 * Единица.
 */
unit: Unit, 
/**
 * Значение в заголовке: у Рауса по двум буквам столбцы — значения A, а
 * строки — значения B (FR-RTH-002).
 */
value?: Value, 
/**
 * Та же буква точным текстом: «Принять» у клетки берёт её отсюда и из
 * строки.
 */
subject?: Array<Subject>, };

/**
 * Величина под курсором.
 */
export type CursorPart = { 
/**
 * Какая.
 */
quantity: Quantity, 
/**
 * Единица.
 */
unit: Unit, 
/**
 * Значение из столбца.
 */
n: number, };

/**
 * То же готовой строкой.
 */
export type CursorText = { 
/**
 * Какая.
 */
quantity: Quantity, 
/**
 * Единица.
 */
unit: Unit, 
/**
 * Шесть значащих цифр (М-H-017).
 */
text: string, };

/**
 * Кривая. NaN в столбцах бывает только внутри участка с `empty: true`.
 */
export type Curve = { 
/**
 * Постоянное имя внутри вида: `y`, `openL`, `variant-3-0`.
 */
id: string, 
/**
 * Роль.
 */
role: CurveRole, 
/**
 * Номер оси y: 0 или 1.
 */
axis: number, 
/**
 * Столбец x.
 */
x: number, 
/**
 * Столбец y.
 */
y: number, 
/**
 * Параметр вдоль кривой.
 */
param?: Param, 
/**
 * Соединение.
 */
join: Join, 
/**
 * Особые участки по возрастанию, без наложения.
 */
runs: Array<PointRun>, 
/**
 * Скачки по возрастанию.
 */
jumps: Array<Jump>, 
/**
 * При каких A, B построена.
 */
subject: Array<Subject>, };

/**
 * Роль кривой: вместе с номером задаёт стиль.
 */
export type CurveRole = "main" | "second" | "branch" | "asymptote";

/**
 * Строка панели гармонической линеаризации. FR-ANL-006.
 */
export type CycleKind = "stable" | "unstable" | "undetermined" | "method" | "process";

/**
 * Окно частот ЛАЧХ: четыре декады, правый край — 10, 100 или 1000 рад/с
 * (FR-FRQ-014).
 */
export type Decades = { 
/**
 * Порядок левого края: −2 — это 0,01 рад/с.
 */
from: number, 
/**
 * Порядок правого края.
 */
to: number, };

/**
 * Десятичный знак CSV: при запятой разделитель «;», при точке — «,».
 */
export type DecimalSign = "comma" | "dot";

/**
 * Диаграмма.
 */
export type Diagram = { 
/**
 * Вид.
 */
kind: DiagramKind, 
/**
 * Соотношение осей.
 */
frame: Frame, 
/**
 * Ось x.
 */
x: Axis, 
/**
 * Одна или две оси y: у ЛАЧХ L слева, φ справа.
 */
y: Array<Axis>, 
/**
 * Кривые.
 */
curves: Array<Curve>, 
/**
 * Отметки.
 */
marks: Array<Mark>, 
/**
 * Опорные линии.
 */
guides: Array<Guide>, 
/**
 * Исходная область: её подобрало ядро.
 */
home: Viewport, 
/**
 * Правило зума.
 */
zoom: Zoom, };

/**
 * Вид диаграммы.
 */
export type DiagramKind = "rootLocus" | "nyquist" | "bode" | "magnitude" | "process" | "minimumError" | "poleZero" | "rootLocusK" | "nichols" | "describingFunction" | "harmonic" | "phasePortrait" | "dPartition2" | "dPartition1" | "closedBode" | "sensitivity" | "weight" | "stepByRoots";

/**
 * Направление оси: от него зависит, сколько места нужно подписи (М-H-002).
 */
export type Direction = "x" | "y";

/**
 * Запись звена: одна на пару «позиция, тип».
 */
export type ElementData = { 
/**
 * Позиция.
 */
position: Position, 
/**
 * Номер типа.
 */
type: number, 
/**
 * Работает в расчёте.
 */
selected: boolean, 
/**
 * Параметры текстом до последнего непустого.
 */
params: Array<string>, 
/**
 * Формула типа 21.
 */
formula?: string, 
/**
 * Незнакомые поля.
 */
unknown?: Array<ExtraField>, };

/**
 * Выбранное звено позиции.
 */
export type ElementInput = { 
/**
 * Позиция.
 */
position: Position, 
/**
 * Номер типа, как в файле варианта.
 */
type: number, 
/**
 * Параметры текстом, по порядку типа.
 */
params: Array<string>, 
/**
 * Формула типа 21.
 */
formula?: string, };

/**
 * Обёртка сообщения: описание, столбцы чисел и готовые файлы.
 */
export type Envelope<M> = { 
/**
 * Описание, JSON. В нём — номера столбцов.
 */
meta: M, 
/**
 * Столбцы чисел.
 */
columns: Float64Array[], 
/**
 * Готовые файлы: SVG, PDF, PNG, CSV, таблицы, варианты.
 */
blobs: Uint8Array[], };

/**
 * Незнакомое поле файла: программа его не толкует, но возвращает дословно.
 */
export type ExtraField = { 
/**
 * Имя.
 */
name: string, 
/**
 * Текст значения JSON, как в файле.
 */
raw: string, };

/**
 * Точка поля.
 */
export type FieldPoint = { 
/**
 * Вправо от левого края.
 */
x: number, 
/**
 * Вниз от верхнего.
 */
y: number, };

/**
 * Прямоугольник поля.
 */
export type FieldRect = { 
/**
 * Левый край.
 */
x: number, 
/**
 * Верхний край.
 */
y: number, 
/**
 * Ширина.
 */
width: number, 
/**
 * Высота.
 */
height: number, };

/**
 * Что допустимо в поле.
 */
export type FieldRule = { 
/**
 * Какие буквы можно ввести вместо числа.
 */
letters: LetterRule, 
/**
 * Требование к числу.
 */
number: NumberRule, 
/**
 * Пустое поле: `true` — допустимо и хранится пустым.
 */
empty: boolean, };

/**
 * Принятое поле: строка для файла и число.
 */
export type FieldValue = { 
/**
 * Что хранить: нормализованная запись с точкой, буква или пусто.
 */
stored: string, 
/**
 * Число; у буквы и пустого поля — 0.
 */
number: number, };

/**
 * Кривая поля.
 */
export type FigureCurve = { 
/**
 * Стиль.
 */
style: FigureStyle, 
/**
 * Фон: один из сотен вариантов перебора.
 */
quiet: boolean, 
/**
 * Столбец x₀, y₀, x₁, y₁…; разрыв — пара NaN.
 */
line: number, 
/**
 * Столбец мест маркеров.
 */
markers: number, };

/**
 * Формат файла рисунка.
 */
export type FigureFormat = "svg" | "pdf" | "png";

/**
 * Опорная линия.
 */
export type FigureGuide = { 
/**
 * Вид.
 */
kind: FigureGuideKind, 
/**
 * Столбец точек; у критической точки — одна.
 */
line: number, 
/**
 * Замкнута.
 */
closed: boolean, };

/**
 * Вид опорной линии.
 */
export type FigureGuideKind = "criticalPoint" | "unitCircle" | "marginArc" | "level" | "band" | "vertical" | "leader" | "axis";

/**
 * Подпись поля: место нашёл `placeLabels`.
 */
export type FigureLabel = { 
/**
 * Начало строки на линии шрифта.
 */
at: FieldPoint, 
/**
 * Готовый текст.
 */
text: Array<LabelPart>, };

/**
 * Разметка листа, точки от его левого верхнего угла.
 */
export type FigureLayout = { 
/**
 * Кегль чисел и подписей: с ним расставляются и подписи поля.
 */
font: number, 
/**
 * Место поля.
 */
field: FieldRect, 
/**
 * Легенда под полем.
 */
legend: Array<FigureLegendRow>, };

/**
 * Строка легенды.
 */
export type FigureLegendRow = { 
/**
 * Номер подписи в запросе.
 */
item: number, 
/**
 * Первая строка подписи: перед ней образец линии.
 */
first: boolean, 
/**
 * Начало строки.
 */
at: FieldPoint, 
/**
 * Текст строки: длинная подпись перенесена по словам.
 */
text: Array<LabelPart>, };

/**
 * Отметка поля.
 */
export type FigureMark = { 
/**
 * Что это.
 */
kind: MarkKind, 
/**
 * Номер стиля серии.
 */
index: number, 
/**
 * Место.
 */
at: FieldPoint, };

/**
 * Рисунок: готовое поле, лист и стили.
 */
export type FigureRequest = { 
/**
 * Форматы: по файлу на каждый, в порядке списка.
 */
formats: Array<FigureFormat>, 
/**
 * Ширина листа, мм.
 */
widthMm: number, 
/**
 * Высота листа, мм.
 */
heightMm: number, 
/**
 * Ответ `figureLayout` для этих размеров.
 */
layout: FigureLayout, 
/**
 * Рисовать сетку.
 */
grid: boolean, 
/**
 * Деления оси x.
 */
xTicks: Array<FigureTick>, 
/**
 * Деления каждой оси y: слева, затем справа.
 */
yTicks: Array<Array<FigureTick>>, 
/**
 * Названия осей x, y и второй y.
 */
axisNames: Array<Array<LabelPart>>, 
/**
 * Кривые: первая — поверх остальных.
 */
curves: Array<FigureCurve>, 
/**
 * Опорные линии.
 */
guides: Array<FigureGuide>, 
/**
 * Отметки.
 */
marks: Array<FigureMark>, 
/**
 * Подписи поля.
 */
labels: Array<FigureLabel>, 
/**
 * Образцы к подписям легенды, в порядке `figureLayout`.
 */
legend: Array<FigureSample>, };

/**
 * Образец в легенде.
 */
export type FigureSample = { 
/**
 * Стиль кривой.
 */
style: FigureStyle, 
/**
 * Есть ли у кривой линия: узлы и полюсы — только точки.
 */
line: boolean, 
/**
 * Точки кривой нарисованы отметками этого вида: полюсы — крестами.
 */
mark?: MarkKind, };

/**
 * Стиль кривой: штрих, толщину и маркер даёт печать (3.4, разделы 4 и 10).
 */
export type FigureStyle = { 
/**
 * 0…8: ноль — у текущей серии. У кривых семейства номера свои, не те, что у
 * снимков: цвета, который отличает семейство в окне, на бумаге нет.
 */
index: number, 
/**
 * Закреплённая: тоньше.
 */
held: boolean, 
/**
 * Вторая кривая той же серии: φ на ЛАЧХ.
 */
second: boolean, };

/**
 * Деление оси.
 */
export type FigureTick = { 
/**
 * Место на поле, точек.
 */
at: number, 
/**
 * Готовое число; у промежуточного деления — пусто.
 */
label: string, };

/**
 * Формат файла варианта.
 */
export type FileFormat = "v3" | "control2" | "vrt";

/**
 * Кривая для вписывания: столбцы обёртки и ось.
 */
export type FitCurve = { 
/**
 * Столбец x.
 */
x: number, 
/**
 * Столбец y.
 */
y: number, 
/**
 * Номер оси y.
 */
axis: number, };

/**
 * Что за формула.
 */
export type FormulaId = "linkW" | "linkR" | "linkH" | "linkG" | "open" | "closed" | "characteristic" | "stepResponse";

/**
 * Вид записи.
 */
export type FormulaStyle = "text" | "latex" | "mathcad";

/**
 * Соотношение осей.
 */
export type Frame = "plain" | "equal";

/**
 * Ядро → окно. На каждую задачу — ровно одно завершающее событие: `done`,
 * `cancelled` или `failed`.
 */
export type FromCore = { "t": "ready", version: Version, } | { "t": "progress", id: number, done: number, total: number, } | { "t": "begin", id: number, frame: Envelope<StudyResult>, } | { "t": "chunk", id: number, part: Envelope<Chunk>, } | { "t": "done", id: number, 
/**
 * Счёт без ожидания в очереди, мс.
 */
coreMs: number, result: Envelope<StudyResult>, } | { "t": "cancelled", id: number, result?: Envelope<StudyResult>, } | { "t": "failed", id: number, problem: Problem, result?: Envelope<StudyResult>, };

/**
 * Опорная линия. Координаты — в единицах осей.
 */
export type Guide = { "kind": "criticalPoint" } | { "kind": "criticalLevel", 
/**
 * Фаза −180° + 360°k.
 */
phase: number, } | { "kind": "unitCircle" } | { "kind": "level", 
/**
 * Номер оси y.
 */
axis: number, 
/**
 * Ордината.
 */
y: number, } | { "kind": "band", 
/**
 * Номер оси y.
 */
axis: number, 
/**
 * Низ.
 */
from: number, 
/**
 * Верх.
 */
to: number, } | { "kind": "vertical", 
/**
 * Абсцисса.
 */
x: number, } | { "kind": "marginArc", 
/**
 * Фаза на частоте среза.
 */
phase: number, };

/**
 * Показатель. Либо `value`, либо `reason`: молчаливого «нет» не бывает
 * (NFR-ACC-004).
 */
export type Indicator = { 
/**
 * Какой.
 */
id: IndicatorId, 
/**
 * Значение.
 */
value: Value | null, 
/**
 * Почему его нет.
 */
reason?: Problem, 
/**
 * Место на диаграмме.
 */
at?: PlotPlace, 
/**
 * Опора или источник.
 */
source?: IndicatorSource, };

/**
 * Показатели одной кривой или системы.
 */
export type IndicatorGroup = { 
/**
 * При каких A, B.
 */
subject: Array<Subject>, 
/**
 * Гармоническая линеаризация: что за строка.
 */
cycle?: CycleKind, 
/**
 * Показатели, порядок — как на экране.
 */
items: Array<Indicator>, };

/**
 * Показатель качества.
 */
export type IndicatorId = "gainCrossover" | "phaseAtCrossover" | "phaseMargin" | "phaseCrossover" | "gainMargin" | "zeroGain" | "peakModulus" | "peakLevel" | "resonancePeak" | "resonanceFrequency" | "bandwidth" | "steadyState" | "maximum" | "overshoot" | "peakTime" | "riseTime" | "settlingTime" | "oscillations" | "steadyError" | "integral1" | "integral2" | "stabilityDegree" | "oscillationIndex" | "damping" | "rightRoots" | "criticalA" | "criticalGain" | "criticalFrequency" | "cycleAmplitude" | "cycleFrequency" | "cycleMean" | "sensitivityPeak" | "sensitivityFrequency" | "sensitivityLevel" | "complementaryPeak" | "complementaryLevel" | "complementaryFrequency" | "gainMarginBound" | "phaseMarginBound" | "stepEnd" | "weightArea" | "weightPeak" | "weightPeakTime" | "portraitScale" | "cycleInput" | "cycleDistortion" | "gainPeak" | "gainPeakAmplitude" | "stepAtZero" | "stepDeviation" | "stepDeviationTime";

/**
 * Откуда взято значение: опора y∞, источник интегралов.
 */
export type IndicatorSource = "exactLimit" | "tail" | "states" | "archive";

/**
 * Запрос расчёта.
 */
export type JobRequest = { 
/**
 * Система.
 */
system: SystemInput, 
/**
 * Параметры счёта.
 */
calc: CalcParams, 
/**
 * Что считать.
 */
study: Study, 
/**
 * Черновик: ползунок ещё движется. Кривая N с порогами или полиномом не
 * проверяется вторым расчётом, и её показатели не публикуются (М-F-016).
 */
draft?: boolean, };

/**
 * Соединять ли точки.
 */
export type Join = "line" | "none";

/**
 * Скачок: точки `at` и `at + 1` с одной абсциссой.
 */
export type Jump = { 
/**
 * Номер точки с левым пределом.
 */
at: number, 
/**
 * Узел сетки.
 */
node: JumpNode, };

/**
 * Какая из двух точек скачка — узел сетки выдачи.
 */
export type JumpNode = "left" | "right" | "none";

/**
 * Строка полосы пояснений: номер и текст подписи. Отсчёт — от того же угла поля.
 */
export type LabelEntry = { 
/**
 * Чья.
 */
id: string, 
/**
 * Номер.
 */
number: number, 
/**
 * Начало номера на линии шрифта.
 */
numberAt: FieldPoint, 
/**
 * Начало текста.
 */
at: FieldPoint, };

/**
 * Кегль и вид индексов — те же, какими подпись рисуют. Шрифт один: Noto Sans.
 */
export type LabelFont = { 
/**
 * Кегль.
 */
size: number, 
/**
 * Кегль индекса.
 */
script: number, 
/**
 * На сколько нижний индекс ниже строки.
 */
sub: number, 
/**
 * На сколько верхний — выше.
 */
sup: number, };

/**
 * Отступы, логические точки.
 */
export type LabelGaps = { 
/**
 * От подписи до края поля.
 */
edge: number, 
/**
 * Между подписями.
 */
text: number, 
/**
 * До чужой линии и чужого маркера.
 */
data: number, 
/**
 * До края своей отметки.
 */
own: number, 
/**
 * Подложка по горизонтали: столько же от текста до выноски.
 */
padX: number, 
/**
 * Подложка по вертикали.
 */
padY: number, 
/**
 * От выноски до своей отметки.
 */
leader: number, 
/**
 * Горизонтальное плечо выноски.
 */
shoulder: number, 
/**
 * Наибольшая длина выноски вместе с плечом.
 */
reach: number, };

/**
 * Прорежённая ломаная.
 */
export type LabelLine = { 
/**
 * Столбец обёртки: x₀, y₀, x₁, y₁…; пара NaN — разрыв.
 */
col: number, 
/**
 * Чья.
 */
kind: LabelLineKind, };

/**
 * Чья линия.
 */
export type LabelLineKind = "data" | "guide";

/**
 * Нарисованные отметки одного размера.
 */
export type LabelMarkers = { 
/**
 * Столбец обёртки: x₀, y₀, x₁, y₁…; нечисловая точка пропускается.
 */
col: number, 
/**
 * Радиус вместе с обводкой.
 */
radius: number, };

/**
 * Подпись, которая не вошла.
 */
export type LabelMissed = { 
/**
 * Чья.
 */
id: string, 
/**
 * Почему.
 */
reason: LabelReason, 
/**
 * Без неё рисунок неполон: приоритет 1 или 2.
 */
required: boolean, };

/**
 * Часть подписи с одним начертанием.
 */
export type LabelPart = { 
/**
 * Готовый текст.
 */
text: string, 
/**
 * Начертание.
 */
style: LabelStyle, };

/**
 * Место подписи.
 */
export type LabelPlace = { 
/**
 * Чья.
 */
id: string, 
/**
 * Начало строки на линии шрифта.
 */
at: FieldPoint, 
/**
 * Подложка.
 */
rect: FieldRect, 
/**
 * Выноска: от отметки к подписи, две или три точки. Пусто — не нужна.
 */
leader: Array<FieldPoint>, 
/**
 * Вместо текста стоит этот номер, текст — в полосе пояснений.
 */
number?: number, };

/**
 * Расстановка: каждая подпись запроса — в `placed` или в `missed`.
 */
export type LabelPlacement = { 
/**
 * Вошли, в порядке очереди.
 */
placed: Array<LabelPlace>, 
/**
 * Не вошли.
 */
missed: Array<LabelMissed>, 
/**
 * Полоса пояснений, если включена.
 */
strip?: LabelStripPlace, };

/**
 * Почему подпись не вошла.
 */
export type LabelReason = "outside" | "moving" | "tooLong" | "noRoom" | "stripFull" | "repeated";

/**
 * Что расставить.
 */
export type LabelRequest = { 
/**
 * Ширина поля.
 */
width: number, 
/**
 * Высота поля.
 */
height: number, 
/**
 * Кегль.
 */
font: LabelFont, 
/**
 * Отступы.
 */
gaps: LabelGaps, 
/**
 * Прорежённые ломаные.
 */
lines: Array<LabelLine>, 
/**
 * Все нарисованные отметки, со своими у подписей.
 */
markers: Array<LabelMarkers>, 
/**
 * Вертикали сетки.
 */
gridX: Array<number>, 
/**
 * Горизонтали сетки.
 */
gridY: Array<number>, 
/**
 * Занятые места: шкалы, предупреждения, область пользователя.
 */
busy: Array<FieldRect>, 
/**
 * Подписи.
 */
labels: Array<LabelSpec>, 
/**
 * Идёт жест: только приоритеты 1 и 2 и только вплотную.
 */
moving: boolean, 
/**
 * Полоса пояснений.
 */
strip: LabelStrip, };

/**
 * Свободная сторона экстремума.
 */
export type LabelSide = "above" | "below";

/**
 * Подпись, которой нужно место.
 */
export type LabelSpec = { 
/**
 * Имя для ответа; у каждой подписи своё.
 */
id: string, 
/**
 * 1 — критическое место, 2 — выбор пользователя, 3 — сравнение, 4 — прочее.
 * Подписи 1 и 2 обязательны.
 */
priority: number, 
/**
 * Относится к активному курсору.
 */
active?: boolean, 
/**
 * Принадлежит выбранной серии.
 */
selected?: boolean, 
/**
 * Номер серии в легенде.
 */
series: number, 
/**
 * Номер точки вдоль серии.
 */
point: number, 
/**
 * Общее имя подписей об одном и том же: частота сетки у каждой серии. Из
 * них на поле встаёт одна.
 */
event?: string, 
/**
 * Что подписано.
 */
at: FieldPoint, 
/**
 * Радиус своей отметки; отметки нет — 0.
 */
radius: number, 
/**
 * С какой стороны свободно; нет — не экстремум.
 */
free?: LabelSide, 
/**
 * Готовый текст.
 */
text: Array<LabelPart>, };

/**
 * Полоса нумерованных пояснений под полем.
 */
export type LabelStrip = { "kind": "off", } | { "kind": "auto", } | { "kind": "fixed", 
/**
 * Высота.
 */
height: number, };

/**
 * Полоса пояснений: лежит под полем, вплотную.
 */
export type LabelStripPlace = { 
/**
 * Высота.
 */
height: number, 
/**
 * Записи по номерам.
 */
entries: Array<LabelEntry>, };

/**
 * Начертание части подписи.
 */
export type LabelStyle = "normal" | "sub" | "sup" | "italic";

/**
 * Очередь задачи (ADR-0003, раздел 3, п. 8).
 */
export type Lane = "fast" | "long";

/**
 * Язык интерфейса.
 */
export type Lang = "ru" | "en";

/**
 * Буква вместо числа.
 */
export type Letter = "A" | "B" | "C" | "D";

/**
 * Буквы, допустимые в поле.
 */
export type LetterRule = "none" | "ab" | "abcd";

/**
 * Значения букв текстом; нет буквы — 0.
 */
export type Letters = { 
/**
 * A.
 */
A?: string, 
/**
 * B.
 */
B?: string, 
/**
 * C.
 */
C?: string, 
/**
 * D.
 */
D?: string, };

/**
 * Отметка.
 */
export type Mark = { 
/**
 * Что это.
 */
kind: MarkKind, 
/**
 * Абсцисса.
 */
x: number, 
/**
 * Ордината.
 */
y: number, 
/**
 * Номер оси y.
 */
axis: number, 
/**
 * Имя кривой, если отметка на ней.
 */
curve?: string, 
/**
 * Величина и её обозначение для подписи.
 */
value?: MarkValue, 
/**
 * При каких A, B.
 */
subject?: Array<Subject>, };

/**
 * Что отмечено точкой.
 */
export type MarkKind = "root" | "zero" | "pole" | "frequency" | "gainCrossover" | "phaseCrossover" | "resonance" | "bandwidth" | "peak" | "settling" | "critical" | "stableCycle" | "unstableCycle" | "doubtfulCycle" | "current" | "start";

/**
 * Число у отметки.
 */
export type MarkValue = { 
/**
 * Величина.
 */
quantity: Quantity, 
/**
 * Значение.
 */
value: Value, };

/**
 * Узел формулы.
 */
export type MathNode = { "t": "frac", 
/**
 * Числитель.
 */
num: MathNode, 
/**
 * Знаменатель.
 */
den: MathNode, } | { "t": "pow", 
/**
 * Основание.
 */
base: MathNode, 
/**
 * Показатель.
 */
exp: MathNode, } | { "t": "sub", 
/**
 * Обозначение.
 */
base: MathNode, 
/**
 * Индекс.
 */
index: MathNode, } | { "t": "sym", 
/**
 * Знаки Юникода: `K`, `τ`, `sin`.
 */
text: string, } | { "t": "num", 
/**
 * Например, `0.73`.
 */
text: string, } | { "t": "mul", 
/**
 * Множители.
 */
items: Array<MathNode>, } | { "t": "call", 
/**
 * Имя: латинские буквы.
 */
name: string, 
/**
 * Аргумент.
 */
arg: MathNode, } | { "t": "sum", 
/**
 * Слагаемые.
 */
items: Array<Term>, };

/**
 * Номер записи каталога сообщений
 * (`docs/requirements/fr/output-shell.md`, «Каталог сообщений»).
 */
export type MsgCode = "MSG-001" | "MSG-002" | "MSG-003" | "MSG-004" | "MSG-005" | "MSG-006" | "MSG-007" | "MSG-008" | "MSG-009" | "MSG-010" | "MSG-011" | "MSG-012" | "MSG-013" | "MSG-014" | "MSG-015" | "MSG-016" | "MSG-017" | "MSG-018" | "MSG-019" | "MSG-020" | "MSG-021" | "MSG-022" | "MSG-023" | "MSG-024" | "MSG-025" | "MSG-026" | "MSG-027" | "MSG-028" | "MSG-029" | "MSG-030" | "MSG-031" | "MSG-032" | "MSG-033" | "MSG-034" | "MSG-035" | "MSG-036" | "MSG-037" | "MSG-038" | "MSG-039" | "MSG-040" | "MSG-041" | "MSG-042" | "MSG-043" | "MSG-044" | "MSG-045" | "MSG-046" | "MSG-047" | "MSG-048" | "MSG-049" | "MSG-050" | "MSG-051" | "MSG-052" | "MSG-053" | "MSG-054" | "MSG-055" | "MSG-056" | "MSG-057" | "MSG-058" | "MSG-059" | "MSG-060" | "MSG-061" | "MSG-062" | "MSG-063" | "MSG-064" | "MSG-065" | "MSG-066" | "MSG-067" | "MSG-068" | "MSG-069" | "MSG-070" | "MSG-071" | "MSG-072" | "MSG-073" | "MSG-074";

/**
 * Формула с именем.
 */
export type NamedFormula = { 
/**
 * Имя.
 */
id: FormulaId, 
/**
 * Дерево.
 */
node: MathNode, };

/**
 * Близость корней к мнимой оси (М-D-009): звёздочка клетки Рауса.
 */
export type NearAxis = "exact" | "noise" | "away" | "unresolved";

/**
 * Один показатель во всех узлах.
 */
export type NodeColumn = { 
/**
 * Какой.
 */
id: IndicatorId, 
/**
 * Единица и число знаков: само число — в столбце. Пусто (NaN) — причина в `notes`.
 */
unit: Unit, 
/**
 * Как писать число.
 */
format: NumberFormat, 
/**
 * Столбец значений.
 */
col: number, 
/**
 * Участки с причиной или пометкой, по возрастанию. У пустого числа причина есть
 * всегда (NFR-ACC-004).
 */
notes?: Array<NodeNote>, };

/**
 * Диапазон с числом узлов.
 */
export type NodeGrid = { 
/**
 * От.
 */
from: string, 
/**
 * До; пусто — удвоенный модуль значения буквы, у нуля — 1 (FR-ANL-008).
 */
to: string, 
/**
 * Узлов.
 */
nodes: number, };

/**
 * Показатели во всех узлах годографа, столбцами. Узел выбранной точки — тот, у
 * которого значение параметра равно её параметру.
 */
export type NodeIndicators = { 
/**
 * Параметр: буква A или усиление K.
 */
quantity: Quantity, 
/**
 * Столбец значений параметра, по узлам.
 */
at: number, 
/**
 * Показатели, порядок — как на экране.
 */
items: Array<NodeColumn>, };

/**
 * Почему в узлах `from`…`to` числа нет или что о нём надо сказать.
 */
export type NodeNote = { 
/**
 * Первый узел участка.
 */
from: number, 
/**
 * Последний, включительно.
 */
to: number, 
/**
 * Причина.
 */
reason: Problem, };

/**
 * Сколько цифр показывать. Выбирает ядро.
 */
export type NumberFormat = { "kind": "significant", 
/**
 * Сколько: 1…17.
 */
digits: number, } | { "kind": "fixed", 
/**
 * Сколько: 0…17.
 */
digits: number, } | { "kind": "shortest" };

/**
 * Требование к числу в поле.
 */
export type NumberRule = { "kind": "any" } | { "kind": "positive" } | { "kind": "nonNegative" } | { "kind": "integer", 
/**
 * Наименьшее.
 */
min: number, 
/**
 * Наибольшее.
 */
max: number, };

/**
 * Точка размыкания.
 */
export type OpenAt = "h" | "x";

/**
 * Параметр вдоль кривой: ω на Найквисте, A на годографе.
 */
export type Param = { 
/**
 * Величина.
 */
quantity: Quantity, 
/**
 * Столбец.
 */
col: number, };

/**
 * Место, где возникла причина: звено, поле, знак.
 */
export type Place = { 
/**
 * Позиция схемы.
 */
position?: Position, 
/**
 * Номер типа звена.
 */
type?: number, 
/**
 * Номер параметра звена, с нуля.
 */
param?: number, 
/**
 * Имя поля настроек.
 */
field?: string, 
/**
 * Номер знака в тексте, с единицы.
 */
char?: number, 
/**
 * Строка файла варианта, с единицы.
 */
line?: number, 
/**
 * Знак в этой строке, с единицы.
 */
column?: number, 
/**
 * Поле файла: указатель RFC 6901, `/elements/0/params/1`.
 */
path?: string, 
/**
 * Узел сетки: при каких A и B отказала сборка.
 */
node?: Array<Subject>, };

/**
 * Куда поставить курсор по щелчку на показателе.
 */
export type PlotPlace = { 
/**
 * Диаграмма.
 */
diagram: DiagramKind, 
/**
 * Абсцисса.
 */
x: number, 
/**
 * Ордината.
 */
y: number, };

/**
 * Почему участок особый.
 */
export type PointCode = "overflow" | "pole" | "zeroModulus" | "notAssembled" | "noConvergence" | "phaseUnreliable" | "modulusUnreliable" | "noRoots" | "undetermined" | "unavailable" | "gap";

/**
 * Особый участок кривой, номера точек включительно.
 */
export type PointRun = { 
/**
 * Первая точка.
 */
from: number, 
/**
 * Последняя точка.
 */
to: number, 
/**
 * Причина.
 */
code: PointCode, 
/**
 * `true` — значений нет (в столбце NaN), `false` — есть, но сомнительны.
 */
empty: boolean, };

/**
 * Позиция схемы: четыре звена, нелинейность и четыре входа.
 */
export type Position = "W" | "R" | "H" | "G" | "N" | "f" | "g" | "v" | "z";

/**
 * Очерёдность внутри очереди.
 */
export type Priority = "active" | "visible" | "held" | "detached";

/**
 * Сообщение без слов: код, причина, место и подстановки.
 */
export type Problem = { 
/**
 * Запись каталога. У отказа поля ввода её нет (М-V-013): есть причина и
 * место.
 */
msg?: MsgCode, 
/**
 * Уточнение.
 */
reason?: ReasonCode, 
/**
 * Где это.
 */
at?: Place, 
/**
 * Подстановки.
 */
args: Record<string, ArgValue>, 
/**
 * Важность.
 */
severity: Severity, };

/**
 * Пройденный путь процесса: по нему «Продолжить» восстанавливает расчёт
 * (ADR-0003, раздел 5).
 */
export type ProcessPath = { 
/**
 * Левая граница исходного окна точным текстом.
 */
from: string, 
/**
 * Правая граница.
 */
to: string, 
/**
 * Сколько раз окно сдвигалось.
 */
shifts: number, 
/**
 * Сколько узлов выдачи пройдено.
 */
nodes: number, };

/**
 * Величина. Обозначение и название — в словаре.
 */
export type Quantity = "omega" | "re" | "im" | "modulus" | "decibel" | "phase" | "time" | "signal" | "derivative" | "error" | "amplitude" | "letterA" | "letterB" | "gain" | "number" | "criterion" | "variant" | "rightRoots" | "coefficient" | "power" | "rootError" | "multiplicity" | "determinant" | "stabilityDegree" | "integral1" | "integral2" | "settlingTime" | "maximum" | "harmonicGain" | "method" | "zoneFrom" | "zoneTo" | "zoneState";

/**
 * Отрезок оси.
 */
export type Range = { 
/**
 * Левый или нижний край.
 */
from: number, 
/**
 * Правый или верхний край, больше левого.
 */
to: number, };

/**
 * Уточнение к сообщению: почему отказ или почему значения нет.
 */
export type ReasonCode = "overflow" | "coefficientRange" | "divisionByZero" | "notANumber" | "degreeTooHigh" | "padeOrder" | "badStep" | "axisTooNarrow" | "outOfDomain" | "unexpectedChar" | "incomplete" | "letterNotAllowed" | "notPositive" | "negative" | "notInteger" | "outOfRange" | "emptyRange" | "noGainCrossover" | "noPhaseCrossover" | "noResonance" | "notSettled" | "unstable" | "noOvershoot" | "noCriticalValue" | "notDefined" | "pole" | "zeroModulus" | "noConvergence" | "notAssembled" | "stepLimit" | "memoryLimit" | "stepAccuracy" | "tooManySwitches" | "switchLimit" | "slidingMode" | "unstableStep" | "padeUsed" | "interrupted" | "coreStopped" | "coreDisabled" | "startTimeout" | "contractMismatch" | "notReady" | "badRequest" | "fileError" | "locked" | "typeChanged" | "formulaEmpty" | "formulaTooLong" | "formulaBadCharacter" | "formulaExtraParenthesis" | "formulaUnclosedParenthesis" | "formulaMissingOperator" | "formulaMissingExpression" | "formulaUnknownName" | "formulaBadNumber" | "formulaBadExponent" | "formulaExponentTooLarge" | "formulaPowerOfPower" | "formulaExpWithoutParenthesis" | "formulaTooDeep" | "formulaDivisionByZero" | "formulaNumberTooLarge" | "formulaNumberTooSmall" | "formulaDegreeTooHigh" | "formulaIntermediateDegree" | "formulaPadeDegree" | "formulaBadExpArgument" | "formulaNestedExp" | "formulaNegativeDelay" | "formulaDelayMismatch" | "loopZeroCharacteristic" | "loopDegenerate" | "loopDegenerateLinks" | "loopNonlinear" | "axisUnresolved" | "nodesZeroCharacteristic" | "nodesDegenerateLoop" | "hurwitzRounding" | "etaUnavailable" | "partitionNodes" | "boundaryUnresolvedAt" | "cellsUnresolved" | "curvePole" | "curveZero" | "curveUndetermined" | "curveOverflow" | "phaseDoubtful" | "modulusDoubtful" | "moreRuns" | "curveCut" | "markSkipped" | "phaseTooFast" | "gridTooCoarse" | "phaseClipped" | "eventOutside" | "peakSearchLimited" | "unwrappedPhase" | "searchIncomplete" | "searchUntrusted" | "searchInterval" | "belowUnity" | "aboveUnity" | "onlyInJump" | "untrusted" | "zeroAtOrigin" | "poleAtOrigin" | "unbounded" | "peakAtEdge" | "noBandwidth" | "peakNotProven" | "rootsNotSeparated" | "rootsDoubtful" | "noRootsAtAll" | "mapPoles" | "mapZeros" | "mapRoots" | "noOscillation" | "noLeftRoots" | "rootDoubtful" | "systemStable" | "systemUnstable" | "systemOnBorder" | "axisCrossed" | "axisTouched" | "axisHeld" | "moreEvents" | "criticalAtEdge" | "criticalUnresolved" | "criticalUnresolvedAt" | "settlingRequired" | "searchStep" | "variantsCounted" | "searchStoppedAt" | "variantsSkipped" | "skipOnThreshold" | "skipNoRoots" | "skipOutOfRange" | "skipNonlinearLoop" | "skipDelayBelowStep" | "skipStepLimit" | "skipMemory" | "skipStepAccuracy" | "skipSwitches" | "skipEvent" | "skipSliding" | "skipUnstableStep" | "skipOverflow" | "skipOther" | "onlyAmongCounted" | "searchTryCompat" | "commonHorizon" | "longestHorizon" | "ownHorizons" | "bestAtEdge" | "bestIsClose" | "bestSensitive" | "bestUnchecked" | "variantSensitive" | "variantUnchecked" | "variantsStepUnchecked" | "variantsShortPulse" | "variantsRounding" | "curvesShown" | "noSuchVariant" | "variantShown" | "variantUnstable" | "variantUncounted" | "rootEscapes" | "loopEscapes" | "zeroNotAssembled" | "stepTooCoarse" | "searchThinned" | "searchTooCostly" | "undampedPair" | "undampedAt" | "processOverflow" | "windowLimited" | "windowGuessed" | "stepUnchecked" | "shortPulse" | "curveSensitive" | "curveUnchecked" | "curveUnreliable" | "curveDraft" | "curveRounding" | "byWindow" | "tailUnsettled" | "tailDeviates" | "nearZeroSteady" | "levelNotReached" | "maximumAtEdge" | "zeroReference" | "noInputLimit" | "noCycle" | "cycleForced" | "cycleRepeats" | "cycleLasts" | "cycleJitters" | "cycleTooFew" | "cycleChanging" | "cycleLinear" | "cycleLossless" | "onBoundary" | "feedbackNotUnit" | "weightNonlinear" | "gainPeakAtEdge" | "harmonicNotIncluded" | "harmonicUndefined" | "harmonicShifted" | "harmonicOtherScheme" | "harmonicZeroInput" | "cyclesAbsent" | "cyclesUndetermined" | "cyclesPartly" | "cyclesChecked" | "cyclesTouch" | "cyclesAtThreshold" | "cyclesContinuum" | "cyclesBudget" | "cyclesMany" | "cycleUnstablePlant" | "cycleOtherMode" | "cycleNoChange" | "cycleNoCount" | "cycleCrowded" | "cycleApproximate" | "cycleMeasureUseless" | "pinLimit" | "pinRepeated" | "cycleProcessLong" | "cycleAroundZero" | "cycleMethodOnly" | "cycleCompared" | "cycleOnlyProcess" | "cycleUnresolved" | "cycleShiftedInput" | "cycleNotReached" | "regionLetterInLaw" | "regionNoLetter" | "regionGainPositive" | "regionLeast" | "regionLeastFound" | "regionLeastUnclear" | "regionUnstable" | "regionUnstableStart" | "regionAbsent" | "regionNotFound" | "regionUndetermined" | "regionLimits" | "regionZeroInput" | "stepNonlinear" | "stepDelay" | "stepImproper" | "stepClosePoles" | "stepApproximate" | "stepUnfit" | "stepUndetermined" | "pointsOnlyProcess" | "pointsNoError" | "portraitWindow" | "trackFailed" | "trackSensitive" | "trackUnchecked" | "gainMeaning" | "too_large" | "not_json" | "too_deep" | "duplicate_key" | "not_variant" | "version_not_integer" | "version_newer" | "version_unsupported" | "bad_title" | "bad_order" | "bad_random_seed" | "bad_letters" | "unknown_letter" | "bad_letter_value" | "no_records" | "too_many_records" | "record_not_object" | "record_short" | "record_bad_name" | "record_bad_letter" | "record_type_not_number" | "record_type_not_integer" | "record_type_range" | "record_bad_sel" | "record_bad_selected" | "record_params_not_strings" | "record_too_many_params" | "record_param_long" | "record_param_not_number" | "record_formula_not_string" | "record_formula_long" | "record_formula_extra" | "not_selected" | "many_selected" | "unknown_too_large" | "bad_snapshots" | "bad_snapshot" | "several_selected" | "repeated_type" | "tail_ignored" | "lines_ignored" | "truncated" | "utf8_bom" | "fields_ignored" | "unknown_kept" | "more_warnings" | "loss_title" | "loss_order" | "loss_letters" | "loss_seed" | "loss_unknown" | "loss_snapshots" | "loss_snapshots_large" | "loss_snapshots_bad" | "note_new_type" | "note_many_records" | "io_error" | "file_read_only" | "file_no_access" | "file_no_space" | "file_busy" | "file_not_found" | "file_not_regular" | "file_name_too_long" | "folder_unavailable" | "disk_silent" | "backup_failed" | "own_edit_kept" | "draft_not_kept" | "snapshots_not_kept" | "snapshots_not_fit" | "files_skipped" | "settings_elsewhere" | "pictureCopied" | "clipboardFailed" | "legendTooLong" | "saving" | "curvesSaved";

/**
 * По чему ищется область автоколебаний.
 */
export type RegionBy = "K" | "A" | "B";

/**
 * Что новая задача делает с прежней того же ключа (ADR-0003, раздел 3).
 */
export type Replace = "cancel" | "latest" | "queue";

/**
 * Чьи многочлены в «Таблице корней».
 */
export type RootsOf = "closed" | "openH" | "openX";

/**
 * Строка таблицы.
 */
export type Row = { 
/**
 * Клетки: столько же, сколько столбцов.
 */
cells: Array<Cell>, 
/**
 * При каких A, B: «Принять» берёт значения отсюда.
 */
subject?: Array<Subject>, };

/**
 * Как выбирается формат записи.
 */
export type SaveRule = "keep" | "exact";

/**
 * Масштаб оси.
 */
export type Scale = "linear" | "log10";

/**
 * Важность сообщения.
 */
export type Severity = "error" | "warning" | "info";

/**
 * Вторая кривая процесса (FR-PRC-002).
 */
export type Signal = "y" | "f" | "g" | "h" | "u" | "v" | "x" | "z";

/**
 * Что известно о ползунке: положение или значение.
 */
export type SliderAt = { "by": "position", 
/**
 * Деление ползунка.
 */
position: number, } | { "by": "value", 
/**
 * Текст поля.
 */
text: string, };

/**
 * Снимок: система и её параметры счёта.
 */
export type SnapshotData = { 
/**
 * Номер стиля кривой, с единицы.
 */
slot: number, 
/**
 * Семейство; нет — закреплён вручную.
 */
family?: SnapshotFamily, 
/**
 * Порядок R и N.
 */
order: BlockOrder | null, 
/**
 * Зерно.
 */
randomSeed: number | null, 
/**
 * Значения букв.
 */
letters: Letters, 
/**
 * Параметры счёта.
 */
params: SnapshotParams, 
/**
 * Окно процесса, сдвинутое «Продолжить».
 */
resume?: ProcessPath, 
/**
 * Записи звеньев.
 */
elements: Array<ElementData>, 
/**
 * Незнакомые поля снимка.
 */
unknown?: Array<ExtraField>, };

/**
 * Семейство, к которому относится снимок.
 */
export type SnapshotFamily = { 
/**
 * Что ввели: «от, до, шаг».
 */
range: StepGrid, 
/**
 * Значение A последней кривой.
 */
last: string, };

/**
 * Параметры счёта, от которых зависит кривая: у снимка они свои.
 */
export type SnapshotParams = { 
/**
 * Режим.
 */
mode: CalcMode, 
/**
 * Порядок дроби Паде.
 */
pade: number, 
/**
 * Шаг счёта кривых.
 */
step: string, 
/**
 * Точка размыкания Найквиста.
 */
openNyquist: OpenAt, 
/**
 * Точка размыкания ЛАЧХ.
 */
openBode: OpenAt, 
/**
 * Точка размыкания исследования «Система».
 */
openSystem: OpenAt, 
/**
 * Длительность процесса; пусто — подбирает ядро.
 */
timeTo: string, 
/**
 * Диапазон A годографа.
 */
locusA: StepGrid, };

/**
 * Устойчивость замкнутой системы.
 */
export type StabilityState = "stable" | "border" | "unstable" | "unknown";

/**
 * Установившееся значение закреплённой кривой (R-5.8-6). Модели у неё нет:
 * точный предел приходит вместе с точками, иначе показатели берут хвост и
 * помечаются `source: tail`.
 */
export type SteadyRef = { "kind": "exact", 
/**
 * y∞.
 */
value: number, } | { "kind": "tail" };

/**
 * Диапазон с шагом.
 */
export type StepGrid = { 
/**
 * От.
 */
from: string, 
/**
 * До.
 */
to: string, 
/**
 * Шаг.
 */
step: string, };

/**
 * Что считать.
 */
export type Study = { "kind": "summary", } | { "kind": "transferFunctions", 
/**
 * Точка размыкания Wраз.
 */
open: OpenAt, } | { "kind": "rootLocus", 
/**
 * Диапазон A.
 */
a: StepGrid, } | { "kind": "rootTable", 
/**
 * Чьи многочлены.
 */
of: RootsOf, } | { "kind": "routhGrid", 
/**
 * Диапазон A; нет — A не задана. Без букв таблица — одна клетка.
 */
a?: StepGrid, 
/**
 * Диапазон B; нет — B не задана.
 */
b?: StepGrid, } | { "kind": "hurwitz", } | { "kind": "nyquist", 
/**
 * Точка размыкания.
 */
open: OpenAt, 
/**
 * Отметки ω; нет — без отметок.
 */
marks?: StepGrid, 
/**
 * Добавить кривую Попова.
 */
popov: boolean, } | { "kind": "bode", 
/**
 * Точка размыкания.
 */
open: OpenAt, 
/**
 * Частоты; нет — подбирает ядро.
 */
decades?: Decades, } | { "kind": "magnitude", 
/**
 * Логарифмическая ось ω.
 */
log: boolean, } | { "kind": "freqTable", 
/**
 * Точка размыкания.
 */
open: OpenAt, } | { "kind": "process", 
/**
 * Левая граница окна; нет — подбирает ядро.
 */
from?: string, 
/**
 * Правая граница окна.
 */
to?: string, 
/**
 * Вторая кривая.
 */
second?: Signal, 
/**
 * Полоса установления для показателей.
 */
band: Band, 
/**
 * Продолжить пройденный путь.
 */
resume?: ProcessPath, } | { "kind": "minimum", 
/**
 * Диапазон A.
 */
a: StepGrid, 
/**
 * Диапазон B.
 */
b?: StepGrid, 
/**
 * Заданное время регулирования; пусто или 0 — не задано.
 */
settling: string, 
/**
 * Номер варианта, чью кривую показать вместе с лучшими. На итог не влияет.
 */
show?: number, } | { "kind": "poleZero", 
/**
 * Точка размыкания: та же, что у Найквиста (FR-ANL-002).
 */
open: OpenAt, } | { "kind": "rootLocusK", 
/**
 * Точка размыкания: та же, что у Найквиста.
 */
open: OpenAt, } | { "kind": "nichols", 
/**
 * Точка размыкания.
 */
open: OpenAt, } | { "kind": "describingFunction", } | { "kind": "harmonic", 
/**
 * Правая граница окна процесса для сравнения; нет — 50 с.
 */
to?: string, } | { "kind": "cycleRegion", 
/**
 * Что меняется.
 */
by: RegionBy, 
/**
 * Начало отрезка.
 */
from: string, 
/**
 * Конец.
 */
to: string, } | { "kind": "phasePortrait", } | { "kind": "dPartition2", 
/**
 * Диапазон A.
 */
a: NodeGrid, 
/**
 * Диапазон B.
 */
b: NodeGrid, } | { "kind": "dPartition1", 
/**
 * Буква.
 */
letter: Letter, 
/**
 * Диапазон.
 */
range: NodeGrid, } | { "kind": "closedBode", } | { "kind": "sensitivity", 
/**
 * Точка размыкания.
 */
open: OpenAt, } | { "kind": "weight", } | { "kind": "stepByRoots", } | { "kind": "curveIndicators", 
/**
 * Какой диаграмме принадлежит.
 */
diagram: DiagramKind, 
/**
 * Полоса.
 */
band: Band, 
/**
 * Опора: y∞, с которым кривая посчитана.
 */
steady: SteadyRef, } | { "kind": "figure" } & FigureRequest | { "kind": "curvesCsv", 
/**
 * Диаграммы. Номера столбцов у них общие.
 */
diagrams: Array<Diagram>, 
/**
 * Имя серии каждой диаграммы.
 */
series: Array<string>, 
/**
 * Названия кривых каждой диаграммы, по порядку.
 */
names: Array<Array<string>>, 
/**
 * Заголовок: серия, кривая, параметр, x, y, код.
 */
header: Array<string>, 
/**
 * Десятичный знак и разделитель.
 */
decimal: DecimalSign, } | { "kind": "tableText", 
/**
 * Таблица.
 */
table: Table, 
/**
 * Язык заголовков.
 */
lang: Lang, };

/**
 * Результат расчёта.
 */
export type StudyResult = { 
/**
 * Сводка: только у `summary`.
 */
summary?: Summary, 
/**
 * Диаграммы.
 */
diagrams: Array<Diagram>, 
/**
 * Таблицы.
 */
tables: Array<Table>, 
/**
 * Показатели.
 */
indicators: Array<IndicatorGroup>, 
/**
 * Показатели во всех узлах годографа: у выбранной точки показывают их.
 * FR-ROO-009.
 */
nodes?: NodeIndicators, 
/**
 * Замечания: «запаздывание заменено дробью Паде».
 */
notes: Array<Problem>, 
/**
 * Формулы.
 */
formulas: Array<NamedFormula>, 
/**
 * При каких A и B посчитано. У кривых и таблиц — своё, рядом с ними.
 */
subject?: Array<Subject>, 
/**
 * `false` — прервано, показана готовая часть.
 */
complete: boolean, 
/**
 * Путь процесса для «Продолжить».
 */
path?: ProcessPath, };

/**
 * При каком значении буквы построено.
 */
export type Subject = { 
/**
 * Буква.
 */
letter: Letter, 
/**
 * Значение точным текстом с точкой.
 */
text: string, };

/**
 * Сводка по системе: строка состояния и значки схемы.
 */
export type Summary = { 
/**
 * Порядок характеристического многочлена; 0 — система не собрана.
 */
order: number, 
/**
 * Порядок дроби Паде, который вошёл в порядок системы; нет — запаздывания
 * нет.
 */
pade?: number, 
/**
 * Устойчивость.
 */
state: StabilityState, 
/**
 * Правых корней.
 */
right: number, 
/**
 * Метка NL: нелинейность включена.
 */
nonlinear: boolean, 
/**
 * Метка NG: есть отрицательный параметр.
 */
negative: boolean, 
/**
 * Позиции с запаздыванием.
 */
delayed: Array<Position>, 
/**
 * Ошибки сборки: у каждой `at.position` — место на схеме.
 */
problems: Array<Problem>, };

/**
 * Ответ быстрой функции: метка та же, что у запроса, или `refused`.
 */
export type SyncReply = { "kind": "ticks", 
/**
 * Деления.
 */
ticks: Array<TickText>, } | { "kind": "formatNumber", 
/**
 * Строки без единиц.
 */
texts: Array<string>, } | { "kind": "cursorText", 
/**
 * Части.
 */
parts: Array<CursorText>, } | { "kind": "applyView", 
/**
 * Нет — область не меняется.
 */
view: Viewport | null, 
/**
 * Нужно ли досчитать процесс (М-H-011, п. 9).
 */
recalc: boolean, } | { "kind": "fit", 
/**
 * Область.
 */
view: Viewport, } | { "kind": "placeLabels", 
/**
 * Кто где и кто не вошёл.
 */
placement: LabelPlacement, } | { "kind": "figureLayout", 
/**
 * Поле, кегль и легенда.
 */
layout: FigureLayout, } | { "kind": "checkField", 
/**
 * Что хранить и чему равно.
 */
value: FieldValue, } | { "kind": "checkFormula", } | { "kind": "slider", 
/**
 * Положение.
 */
position: number, 
/**
 * Значение текстом для файла.
 */
text: string, 
/**
 * Значение вне отрезка: первое движение перенесёт его на край (MSG-055).
 */
outside: boolean, } | { "kind": "sliderRange", 
/**
 * «От».
 */
from: string, 
/**
 * «До».
 */
to: string, } | { "kind": "familyValues", 
/**
 * Значения A точным текстом.
 */
texts: Array<string>, } | { "kind": "reducedForm", 
/**
 * Формула.
 */
node: MathNode, 
/**
 * Степень числителя.
 */
num: number, 
/**
 * Степень знаменателя.
 */
den: number, 
/**
 * Запаздывание.
 */
delay: Value | null, 
/**
 * Почему звено не годится своей позиции: показать его можно, а система с
 * ним не соберётся.
 */
refusal?: Problem, } | { "kind": "trialBuild", 
/**
 * Причина отказа.
 */
problem: Problem | null, } | { "kind": "formulaText", 
/**
 * Строка.
 */
text: string, } | { "kind": "lane", 
/**
 * Какая.
 */
lane: Lane, } | { "kind": "parseVariant", 
/**
 * Вариант.
 */
variant: VariantData, 
/**
 * Формат — по содержимому, а не по имени.
 */
format: FileFormat, 
/**
 * Предупреждения: не больше двадцати, дальше — их число.
 */
warnings: Array<Problem>, } | { "kind": "writeVariant", 
/**
 * Содержимое файла, UTF-8.
 */
text: string, 
/**
 * В каком формате.
 */
format: FileFormat, 
/**
 * Писать не в тот же файл, а в новый `<имя>.json` рядом.
 */
newJson: boolean, 
/**
 * Прежний файл сначала скопировать в `.bak`.
 */
backup: boolean, 
/**
 * Чего формат не хранит.
 */
losses: Array<Problem>, 
/**
 * Чего не прочтёт CONTROL 1.1.
 */
notes: Array<Problem>, } | { "kind": "refused", 
/**
 * Причина.
 */
problem: Problem, };

/**
 * Запрос быстрой функции.
 */
export type SyncRequest = { "kind": "ticks", 
/**
 * Видимый отрезок.
 */
range: Range, 
/**
 * Масштаб оси.
 */
scale: Scale, 
/**
 * Правило.
 */
rule: TickRule, 
/**
 * Направление.
 */
direction: Direction, 
/**
 * Длина оси в логических точках.
 */
size: number, 
/**
 * Язык.
 */
lang: Lang, } | { "kind": "formatNumber", 
/**
 * Величины.
 */
values: Array<Value>, 
/**
 * Язык.
 */
lang: Lang, } | { "kind": "cursorText", 
/**
 * Величины точки по порядку показа.
 */
parts: Array<CursorPart>, 
/**
 * Язык.
 */
lang: Lang, } | { "kind": "applyView", 
/**
 * Нынешняя область.
 */
view: Viewport, 
/**
 * Что сделать.
 */
action: ViewAction, 
/**
 * Правило диаграммы.
 */
zoom: Zoom, 
/**
 * Масштаб оси x.
 */
xScale: Scale, 
/**
 * До какой абсциссы посчитано: процесс за ней досчитывается.
 */
horizon?: number, } | { "kind": "fit", 
/**
 * Кривые.
 */
curves: Array<FitCurve>, 
/**
 * Осей y.
 */
axes: number, 
/**
 * Масштаб оси x.
 */
xScale: Scale, 
/**
 * Показать единичную окружность.
 */
unitCircle: boolean, 
/**
 * Ширина поля к высоте при равном масштабе.
 */
ratio?: number, } | { "kind": "placeLabels", 
/**
 * Поле, подписи и отступы.
 */
request: LabelRequest, } | { "kind": "figureLayout", 
/**
 * Ширина листа, мм.
 */
widthMm: number, 
/**
 * Высота листа, мм.
 */
heightMm: number, 
/**
 * Числа каждой оси y: под самое длинное отводится место.
 */
yLabels: Array<Array<string>>, 
/**
 * Подписи легенды.
 */
legend: Array<Array<LabelPart>>, } | { "kind": "checkField", 
/**
 * Что набрано.
 */
draft: string, 
/**
 * Что допустимо.
 */
rule: FieldRule, } | { "kind": "checkFormula", 
/**
 * Текст.
 */
text: string, 
/**
 * Буквы.
 */
letters: Letters, } | { "kind": "slider", 
/**
 * «От» текстом.
 */
from: string, 
/**
 * «До» текстом.
 */
to: string, 
/**
 * Что известно.
 */
at: SliderAt, } | { "kind": "sliderRange", 
/**
 * Значение параметра текстом.
 */
value: string, } | { "kind": "familyValues", 
/**
 * Диапазон.
 */
a: StepGrid, } | { "kind": "reducedForm", 
/**
 * Звено W, R, H или G.
 */
element: ElementInput, 
/**
 * Буквы.
 */
letters: Letters, } | { "kind": "trialBuild", 
/**
 * Система.
 */
system: SystemInput, 
/**
 * Порядок Паде: от него зависит предел порядка системы.
 */
pade: number, 
/**
 * Точка размыкания, у которой нужен ненулевой числитель; нет — не важен.
 */
open?: OpenAt, 
/**
 * N и воздействия, значения которых меняет ползунок: их проверяет
 * сборка для процесса.
 */
blocks?: Array<Position>, } | { "kind": "parseVariant", 
/**
 * Имя файла: важно только расширение.
 */
name: string, } | { "kind": "writeVariant", 
/**
 * Вариант.
 */
variant: VariantData, 
/**
 * Формат.
 */
format: FileFormat, 
/**
 * Имя файла: важно только расширение.
 */
name: string, 
/**
 * Правило выбора формата.
 */
rule: SaveRule, } | { "kind": "formulaText", 
/**
 * Дерево.
 */
node: MathNode, 
/**
 * Вид записи.
 */
style: FormulaStyle, 
/**
 * Язык чисел.
 */
lang: Lang, } | { "kind": "lane", 
/**
 * Запрос.
 */
request: JobRequest, };

/**
 * Система: девять выбранных звеньев, порядок, буквы, зерно.
 */
export type SystemInput = { 
/**
 * Порядок R и N.
 */
order: BlockOrder, 
/**
 * По одному звену на позицию.
 */
elements: Array<ElementInput>, 
/**
 * Буквы.
 */
letters: Letters, 
/**
 * Зерно случайного воздействия.
 */
randomSeed: number, };

/**
 * Таблица.
 */
export type Table = { 
/**
 * Вид.
 */
kind: TableKind, 
/**
 * Столбцы.
 */
columns: Array<ColumnSpec>, 
/**
 * Строки.
 */
rows: Array<Row>, 
/**
 * Что стоит над таблицей: при каких A, B и диапазонах построена.
 */
preamble: Array<Subject>, };

/**
 * Вид таблицы.
 */
export type TableKind = "roots" | "zeros" | "routh" | "hurwitz" | "frequencies" | "minimum" | "cycleRegion";

/**
 * Слагаемое со знаком.
 */
export type Term = { 
/**
 * `true` — вычитается.
 */
minus: boolean, 
/**
 * Само слагаемое.
 */
node: MathNode, };

/**
 * Правило делений оси.
 */
export type TickRule = "nice125" | "decades" | "phase";

/**
 * Деление оси.
 */
export type TickText = { 
/**
 * Место на оси, в её единицах.
 */
at: number, 
/**
 * Готовая подпись; у промежуточного деления — пусто.
 */
label: string, };

/**
 * Окно → ядро.
 */
export type ToCore = { "t": "start", 
/**
 * Растёт в пределах порта.
 */
id: number, 
/**
 * Вид: `freq.nyquist`.
 */
place: string, 
/**
 * Кривая семейства.
 */
part?: string, priority: Priority, replace: Replace, request: Envelope<JobRequest>, } | { "t": "priority", id: number, priority: Priority, } | { "t": "cancel", id: number, } | { "t": "cancelPlace", place: string, };

/**
 * Единица величины. Текст единицы — в словаре.
 */
export type Unit = "none" | "radPerS" | "perS" | "dB" | "deg" | "rad" | "s" | "percent";

/**
 * Величина: число, порядок сверх f64, единица и формат. Равна n·10^exp10.
 */
export type Value = { 
/**
 * Конечное число.
 */
n: number, 
/**
 * Десятичный порядок для чисел вне f64: определители Гурвица доходят до
 * 10⁸⁴³ (М-D-012).
 */
exp10?: number, 
/**
 * Единица.
 */
unit: Unit, 
/**
 * Запись.
 */
format: NumberFormat, };

/**
 * Вариант целиком: то, что лежит в файле.
 */
export type VariantData = { 
/**
 * Название; пусто — не задано.
 */
title: string, 
/**
 * Порядок R и N; `null` — в файле его нет, действует настройка программы.
 */
order: BlockOrder | null, 
/**
 * Зерно; `null` — не задано, считается нулём.
 */
randomSeed: number | null, 
/**
 * Значения букв.
 */
letters: Letters, 
/**
 * Записи в порядке файла.
 */
elements: Array<ElementData>, 
/**
 * Снимки: закреплённые варианты в порядке закрепления.
 */
snapshots?: Array<SnapshotData>, 
/**
 * Незнакомые поля корня.
 */
unknown?: Array<ExtraField>, };

/**
 * Версия контракта и программы.
 */
export type Version = { 
/**
 * Хеш `generated.ts`.
 */
hash: string, 
/**
 * Версия ядра.
 */
core: string, };

/**
 * Действие над областью. Точка — в единицах осей.
 */
export type ViewAction = { "kind": "set", 
/**
 * Новая область; концы можно дать в любом порядке.
 */
view: Viewport, } | { "kind": "wheel", 
/**
 * Точка под курсором по x.
 */
x: number, 
/**
 * То же по каждой оси y.
 */
y: Array<number>, 
/**
 * Делений; больше нуля — к себе.
 */
steps: number, } | { "kind": "pan", 
/**
 * Откуда, x.
 */
fromX: number, 
/**
 * Куда, x.
 */
toX: number, 
/**
 * Откуда по каждой оси y.
 */
fromY: Array<number>, 
/**
 * Куда.
 */
toY: Array<number>, };

/**
 * Видимая область: ось x и столько осей y, сколько у диаграммы.
 */
export type Viewport = { 
/**
 * По x.
 */
x: Range, 
/**
 * По каждой оси y.
 */
y: Array<Range>, };

/**
 * Правило зума (М-H-011, М-H-012).
 */
export type Zoom = "free" | "process" | "nonNegative" | "levels" | "none";
